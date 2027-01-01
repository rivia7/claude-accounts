//! 定时任务存在哪、长什么样（docs/dev/schedule.md「存在哪」）：`~/.cca/remote/schedule/tasks.json`（600，目录 700）。读、改、写都拿着
//! 同一个目录里的 `lock`（[`locked`]）：后台的启动器记到点、起会话的进程记再试、`cca schedule` 改任务，三处都会写。
//! 整个目录在 `CCA_DIR_PRIVATE` 里：会话里的模型改得了它的话，就能给自己留一句以后没人看着时再执行的话

use super::super::far::clean;
use super::super::template::{self, Template};
use super::super::{local, peers};
use super::when::{moment, When};
use super::{flag, num, text};
use crate::cmd::presence::flock;
use crate::dict;
use crate::py::fs;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::rand::token_hex;
use crate::py::R;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

/// 最多几个任务
pub const MAX: usize = 32;
pub const NAME_MAX: usize = 40;
/// 交给会话的那句话最多几个字、多少字节（手机上写的也是：远程管理的一次请求放得下它）
pub const PROMPT_MAX: usize = 4000;
pub const PROMPT_BYTES: usize = 12_000;
/// 那句话里这两种写法换成上一次做完的时间，这两种换成那以后的提交（[`expand`]）
const LAST: [&str; 2] = ["{上次}", "{last}"];
const COMMITS: [&str; 2] = ["{新提交}", "{commits}"];
/// 话里写了 `{新提交}`、文件夹却不在 git 仓库里（加任务时、跑的时候都这么说）
pub const NO_COMMITS: &str = "这个文件夹不在 git 仓库里，或者还没有提交过：没有 {新提交} 可看";

/// 最多记着几个没起来的账号
const TRIED_MAX: usize = 64;

/// 到点了没起成、过一会儿再试的那一次
#[derive(Clone, Debug, PartialEq)]
pub struct Retry {
    /// 该跑的是哪一次
    pub due: f64,
    /// 什么时候再试；试到什么时候为止
    pub at: f64,
    pub until: f64,
    /// 为什么没起成：原因码，给人看的一句，和那一句里说的是哪个账号（账号表的键；没说是空的：手机上看不看得到照它，phone.rs）
    pub code: String,
    pub text: String,
    pub who: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    /// 8 个小写十六进制字符
    pub id: String,
    pub name: String,
    /// 从哪个现成的任务来的（preset.rs 的编号；自己写的是空的）
    pub preset: String,
    /// 交给会话的话，原样（只换 `{上次}`、`{新提交}`）
    pub prompt: String,
    /// 会话模板的编号
    pub template: String,
    /// 在哪个文件夹里做：模板没写文件夹的才有（绝对路径），模板写了的是空的
    pub dir: String,
    pub when: When,
    /// 指定的账号的编号（`acct_id`：改别名不变）；空的是自动挑（pick.rs）
    pub account: String,
    /// 在单独的分支里做（自己的 worktree，做完提交到那个分支）
    pub branch: bool,
    pub on: bool,
    /// 在哪台手机上建的（空的：在这台机器上）
    pub by: String,
    /// 最后一次改它的时候
    pub at: f64,
    /// 算到哪一次了：这个时间以前该跑的都处理过了（跑了、跳过了、不补了）
    pub done: f64,
    pub retry: Option<Retry>,
    /// 上一次开始成功以后试过、没起来的账号（`acct_id`，早的在前）：再挑的时候排到后面（pick.rs 的 `Auto`），不然每次试的都是同样几个
    pub tried: Vec<String>,
    /// 上一次做完的那次：什么时候开始的（还没有是 0），仓库那时在哪个提交上（不在 git 仓库里是空的）。运行的记录只留最近几次，
    /// 所以这里也记着（run.rs 每次起的时候照记录更新）
    pub last: f64,
    pub head: String,
}

pub fn dir() -> String {
    path::join(&local::dir(), "schedule")
}

/// 目录（700，是自己的）：没有就建
pub fn ensure_dir() -> std::io::Result<String> {
    local::ensure_dir()?;
    let d = dir();
    fs::makedirs_mode(&d, 0o700)?;
    let m = std::fs::symlink_metadata(&d)?;
    // SAFETY: geteuid 没有参数、不会失败
    if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } {
        return Err(std::io::Error::other(format!("{d} 不是自己的目录")));
    }
    if m.mode() & 0o777 != 0o700 {
        fs::chmod(&d, 0o700)?;
    }
    Ok(d)
}

fn file() -> String {
    path::join(&dir(), "tasks.json")
}

/// 起这个任务的进程（run.rs 的 `start`）一直拿着它的锁：一个任务一次只起一个，也看得出它还在不在（record.rs 的 `starting`）
pub fn start_lock(id: &str) -> String {
    path::join(&dir(), &format!("{id}.start"))
}

/// 任务的文件现在的样子（变了就是改过）
pub fn stamp() -> peers::Stamp {
    peers::stamp_of(&file())
}

impl Retry {
    fn to_dict(&self) -> Dict {
        dict! {
            "due" => self.due, "at" => self.at, "until" => self.until, "code" => self.code.as_str(), "text" => self.text.as_str(),
            "who" => self.who.as_str()
        }
    }

    fn from_dict(d: &Dict) -> Retry {
        let (due, at, until) = (num(d, "due"), num(d, "at"), num(d, "until"));
        Retry { due, at, until, code: text(d, "code"), text: text(d, "text"), who: text(d, "who") }
    }
}

impl Task {
    fn to_dict(&self) -> Dict {
        dict! {
            "id" => self.id.as_str(), "name" => self.name.as_str(), "preset" => self.preset.as_str(), "prompt" => self.prompt.as_str(),
            "template" => self.template.as_str(), "dir" => self.dir.as_str(), "when" => self.when.to_dict(),
            "account" => self.account.as_str(), "branch" => self.branch, "on" => self.on, "by" => self.by.as_str(), "at" => self.at,
            "done" => self.done, "retry" => self.retry.as_ref().map_or(V::None, |r| V::Dict(r.to_dict())),
            "tried" => self.tried.iter().map(|x| V::from(x.as_str())).collect::<Vec<V>>(), "last" => self.last,
            "head" => self.head.as_str()
        }
    }

    /// 存着的一项；样子不对的是 None
    fn from_dict(d: &Dict) -> Option<Task> {
        let t = Task {
            id: text(d, "id"),
            name: text(d, "name"),
            preset: text(d, "preset"),
            prompt: text(d, "prompt"),
            template: text(d, "template"),
            dir: text(d, "dir"),
            when: When::from_dict(&d.dict("when")?)?,
            account: text(d, "account"),
            branch: flag(d, "branch"),
            on: flag(d, "on"),
            by: text(d, "by"),
            at: num(d, "at"),
            done: num(d, "done"),
            retry: d.dict("retry").map(|r| Retry::from_dict(&r)),
            tried: d.list("tried").map(|l| l.strs().iter().map(|x| x.to_string()).collect()).unwrap_or_default(),
            last: num(d, "last"),
            head: text(d, "head"),
        };
        let ok = peers::lower_hex(&t.id, 8)
            && !t.name.is_empty()
            && !t.prompt.is_empty()
            && peers::lower_hex(&t.template, 8)
            && (t.dir.is_empty() || t.dir.starts_with('/'));
        ok.then_some(t)
    }

    /// 它的模板（删掉了是 None）
    pub fn template(&self) -> Option<Template> {
        template::load().into_iter().find(|t| t.id == self.template)
    }

    /// 从现在起算新的一轮：以前该跑的不补（新建、打开、改了时间）
    pub fn restart(&mut self, now: f64) {
        self.done = now;
        self.retry = None;
        self.tried.clear();
    }

    /// 这个账号没起来
    pub fn failed_with(&mut self, id: &str) {
        self.tried.retain(|x| x != id);
        self.tried.push(id.to_string());
        let over = self.tried.len().saturating_sub(TRIED_MAX);
        self.tried.drain(..over);
    }

    /// 现在该跑哪一次：最近该跑的那一次还没处理过，或者等着再试的到点了。不该跑是 None
    pub fn due(&self, now: f64) -> Option<f64> {
        if !self.on {
            return None;
        }
        let last = self.when.last(now);
        if last > self.done && last <= now {
            return Some(last); // 等着再试的那一次也不用再试了：新的一次到点了
        }
        self.retry.as_ref().filter(|r| now >= r.at).map(|r| r.due)
    }

    /// 下一次什么时候该看它（再试的，或者下一次到点）；关着的是 None
    pub fn next(&self, now: f64) -> Option<f64> {
        if !self.on {
            return None;
        }
        let next = self.when.next(now);
        Some(self.retry.as_ref().map_or(next, |r| next.min(r.at.max(now))))
    }

    /// 这台机器的钟往回拨过（记着的比现在还晚）：照现在算，不然要一直等到那个时候。改了的要写回去（[`load_mended`]）：不写的话每次读都从
    /// 那时的现在算起，永远到不了点
    fn sane(&mut self, now: f64) {
        if self.done > now + 60.0 {
            self.done = now;
        }
        if self.last > now + 60.0 {
            self.last = 0.0;
        }
        if self.retry.as_ref().is_some_and(|r| r.due > now + 60.0) {
            self.retry = None;
        }
    }

    /// 做的是新提交的事：没有新提交就没有要做的（run.rs 不起它）
    pub fn wants_commits(&self) -> bool {
        wants_commits(&self.prompt)
    }
}

/// 话里写了 `{新提交}`
pub fn wants_commits(prompt: &str) -> bool {
    COMMITS.iter().any(|k| prompt.contains(k))
}

/// 存着的任务，原样
fn read() -> Vec<Task> {
    let list = fs::load_quiet(&file()).and_then(|j| j.as_dict()).and_then(|j| j.list("tasks"));
    let mut out: Vec<Task> = Vec::new();
    for v in list.map(|l| l.items()).unwrap_or_default() {
        if let Some(t) = v.as_dict().and_then(|d| Task::from_dict(&d)) {
            if out.len() < MAX && !out.iter().any(|o| o.id == t.id) {
                out.push(t);
            }
        }
    }
    out
}

fn mended(mut all: Vec<Task>) -> Vec<Task> {
    let now = crate::py::time::time();
    all.iter_mut().for_each(|t| t.sane(now));
    all
}

/// 存着的任务，照加的先后（样子不对的那一项不算；同一个编号的只认头一个）
pub fn load() -> Vec<Task> {
    mended(read())
}

/// 同上；钟往回拨过的，改好的写回去（后台的启动器看到点没有时用）
pub fn load_mended() -> Vec<Task> {
    let raw = read();
    let all = mended(raw.clone());
    if all != raw {
        if let Err(e) = locked(|_| Ok(())) {
            e.swallowed();
        }
    }
    all
}

/// 拿着锁读、改、写。f 说了不行（Err）就不写
pub fn locked<T>(f: impl FnOnce(&mut Vec<Task>) -> R<T>) -> R<T> {
    let d = ensure_dir()?;
    let lock = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(path::join(&d, "lock"))?;
    flock(&lock, libc::LOCK_EX);
    let before = read();
    let mut all = mended(before.clone());
    let out = f(&mut all)?;
    if all != before {
        let list = List::new();
        for t in &all {
            list.push(t.to_dict());
        }
        fs::save_json(&file(), &V::Dict(dict! { "v" => 1, "tasks" => list }), Some(0o600), false)?;
    }
    Ok(out)
}

/// 改一个任务（没有它了是 None）
pub fn change<T>(id: &str, f: impl FnOnce(&mut Task) -> T) -> Option<T> {
    match locked(|all| Ok(all.iter_mut().find(|t| t.id == id).map(f))) {
        Ok(x) => x,
        Err(e) => {
            e.swallowed();
            None
        }
    }
}

/// 新的编号
pub fn new_id(all: &[Task]) -> String {
    loop {
        let id = token_hex(4);
        if !all.iter().any(|t| t.id == id) {
            return id;
        }
    }
}

/// 写给会话的话清理过的样子：换行、制表符留着，别的控制字符去掉，两头的空白去掉。空的、太长的是 Err（说清楚）
pub fn tidy_prompt(s: &str) -> Result<String, String> {
    let s: String = s.replace("\r\n", "\n").chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control()).collect();
    let s = s.trim();
    if s.is_empty() {
        return Err("要写一句交给会话的话".into());
    }
    if s.chars().count() > PROMPT_MAX || s.len() > PROMPT_BYTES {
        return Err(format!("交给会话的话太长了：最多 {PROMPT_MAX} 个字（长的写进文件，让它去读那个文件）"));
    }
    Ok(s.to_string())
}

/// 任务的名字：清理过、有、不太长
pub fn tidy_name(s: &str) -> Result<String, String> {
    let s = clean(s.trim(), usize::MAX);
    if s.is_empty() || s.chars().count() > NAME_MAX {
        return Err(format!("任务的名字要有，最长 {NAME_MAX} 个字"));
    }
    Ok(s)
}

/// 交给会话的样子：`{上次}` 换成 last（上一次做完的那次是什么时候开始的）的本地时间，`{新提交}` 换成 commits（`旧的..新的`）
pub fn expand(prompt: &str, last: f64, commits: &str) -> String {
    let at = crate::py::time::strftime_local("%Y-%m-%d %H:%M", last);
    let s = LAST.iter().fold(prompt.to_string(), |s, k| s.replace(k, &at));
    COMMITS.iter().fold(s, |s, k| s.replace(k, commits))
}

/// 等着再试的给人看的一句：`03:00 那次还没开始：额度都不够了，今天 03:20 再试`
pub fn retry_text(r: &Retry, now: f64) -> String {
    format!("{} 那次还没开始：{}，{} 再试", moment(r.due, now), r.text, moment(r.at, now))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub mod tests {
    use super::*;
    use crate::py::time::mktime;

    pub fn task(times: &[u16]) -> Task {
        Task {
            id: "0a1b2c3d".into(),
            name: "整理代码".into(),
            preset: String::new(),
            prompt: "/simplify {上次} 以来的提交".into(),
            template: "00000001".into(),
            dir: "/w".into(),
            when: When::new(0b111_1111, times.to_vec()).unwrap(),
            account: String::new(),
            branch: true,
            on: true,
            by: String::new(),
            at: 0.0,
            done: 0.0,
            retry: None,
            tried: Vec::new(),
            last: 0.0,
            head: String::new(),
        }
    }

    fn at(d: i32, h: i32, mi: i32) -> f64 {
        mktime(2027, 1, d, h, mi, 0, -1)
    }

    #[test]
    fn when_it_is_due() {
        let mut t = task(&[180]);
        t.restart(at(1, 2, 0));
        assert_eq!(t.due(at(1, 2, 59)), None);
        assert_eq!(t.due(at(1, 3, 0)), Some(at(1, 3, 0)));
        // 睡了两天才醒：只有最近的那一次
        assert_eq!(t.due(at(3, 8, 0)), Some(at(3, 3, 0)));
        // 处理过了就等下一天的
        t.done = at(3, 3, 0);
        assert_eq!(t.due(at(3, 8, 0)), None);
        assert_eq!(t.next(at(3, 8, 0)), Some(at(4, 3, 0)));
        // 等着再试：到点才再试；新的一次到点了就不管旧的了
        let (due, again, until) = (at(3, 3, 0), at(3, 3, 20), at(3, 6, 0));
        t.retry = Some(Retry { due, at: again, until, code: "quota".into(), text: "额度不够".into(), who: String::new() });
        assert_eq!(t.due(at(3, 3, 10)), None);
        assert_eq!(t.next(at(3, 3, 10)), Some(at(3, 3, 20)));
        assert_eq!(t.due(at(3, 3, 20)), Some(at(3, 3, 0)));
        assert_eq!(t.due(at(4, 3, 0)), Some(at(4, 3, 0)));
        // 关着的什么时候都不跑
        t.on = false;
        assert_eq!((t.due(at(9, 3, 0)), t.next(at(9, 3, 0))), (None, None));
        // 新建的、刚打开的不补以前的
        t.on = true;
        t.restart(at(9, 12, 0));
        assert_eq!(t.due(at(9, 12, 0)), None);
    }

    #[test]
    fn a_clock_set_back() {
        let mut t = task(&[180]);
        (t.done, t.last) = (at(9, 3, 0), at(9, 3, 0));
        t.sane(at(2, 0, 0));
        assert_eq!((t.due(at(2, 3, 0)), t.last), (Some(at(2, 3, 0)), 0.0));
        // 好好的不动
        let was = t.clone();
        t.sane(at(2, 0, 1));
        assert_eq!(t, was);
    }

    #[test]
    fn kept_and_read_back() {
        let mut t = task(&[180, 750]);
        t.retry = Some(Retry {
            due: 1.0,
            at: 2.0,
            until: 3.0,
            code: "quota".into(),
            text: "额度不够".into(),
            who: "甲(a@example.com)".into(),
        });
        (t.last, t.head) = (5.0, "a".repeat(40));
        for id in ["alice", "bob", "alice"] {
            t.failed_with(id);
        }
        assert_eq!(t.tried, ["bob", "alice"], "早的在前");
        assert_eq!(Task::from_dict(&t.to_dict()), Some(t.clone()));
        for (k, v) in [("id", "xyz"), ("name", ""), ("prompt", ""), ("template", "../x"), ("dir", "rel")] {
            let d = t.to_dict();
            d.set(k, v);
            assert_eq!(Task::from_dict(&d), None, "{k}");
        }
    }

    #[test]
    fn what_goes_to_the_session() {
        assert_eq!(tidy_prompt("  a\r\nb\x1b[201~\tc \n").unwrap(), "a\nb[201~\tc");
        assert!(tidy_prompt(" \n").is_err());
        assert!(tidy_prompt(&"字".repeat(PROMPT_MAX + 1)).is_err());
        let t = at(1, 3, 5);
        assert_eq!(expand("看 {上次} 以来的，{last}", t, ""), "看 2027-01-01 03:05 以来的，2027-01-01 03:05");
        assert_eq!(
            expand("/code-review high {新提交}，{commits}", t, "aaaaaaa..bbbbbbb"),
            "/code-review high aaaaaaa..bbbbbbb，aaaaaaa..bbbbbbb"
        );
        let mut x = task(&[180]);
        assert!(!x.wants_commits());
        x.prompt = "/simplify {新提交}".into();
        assert!(x.wants_commits());
        assert!(tidy_name("").is_err());
        assert_eq!(tidy_name(" 整理 ").unwrap(), "整理");
    }
}
