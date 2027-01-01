//! 每一次运行的记录（docs/dev/schedule.md「存在哪」）：`~/.cca/remote/schedule/runs/<编号>.json`（600），一次一份，一个任务留最近的 [`KEEP`] 份。
//! 起会话的进程（run.rs）先写下「在启动」，会话的宿主（job.rs）接着写做得怎么样，两边都拿着 `runs/lock` 读、改、写（[`change`]）。
//! 读的时候（[`load`]）记录还停在没完、会话却已经不在了的（电脑关过机、宿主被强行结束），当它中途断了；这一步不写回去。
//! 「在启动」归起它的进程定：一个账号没起来，宿主写下原因、结束，状态不动，起它的进程接着换下一个，或者说没开始

use super::super::local::{self, Asked};
use super::super::peers;
use super::{branch, flag, num, task, text};
use crate::cmd::presence::flock;
use crate::dict;
use crate::py::fs;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::rand::token_hex;
use crate::py::shutil::getmtime;
use crate::py::time::time;
use crate::py::R;
use std::os::unix::fs::OpenOptionsExt;

/// 一个任务留最近的几次
pub const KEEP: usize = 12;
/// 最后那条回复最多记几个字
pub const SAID_MAX: usize = 16_000;
/// 做到哪一步了：在启动（挑账号、检查出口）、在做、在等你、做完了、没做成、没开始
pub const STATES: [&str; 6] = ["starting", "working", "ask", "done", "failed", "skipped"];

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// 16 个小写十六进制字符
    pub id: String,
    pub task: String,
    /// 任务那时的名字
    pub name: String,
    /// 该什么时候跑（手动跑的是 0）、实际什么时候开始的
    pub due: f64,
    pub at: f64,
    pub manual: bool,
    /// `STATES` 之一
    pub state: &'static str,
    /// 工具起来了、开始做了，各是什么时候（还没有是 0）
    pub up: f64,
    pub began: f64,
    /// 会话结束了（没起成的：放弃了）：什么时候；还开着是 None
    pub over: Option<f64>,
    /// 宿主写的是第几次变化：晚到的旧结果不盖掉新的
    pub seq: i64,
    /// 没做成、没开始的原因码
    pub code: String,
    /// 没做成、没开始的原因，在等你的那一句；和那一句里说的是哪个账号（账号表的键，协作的队员的是 `工具:键`；没说是空的：看不到那个账号的手机上不照
    /// 原话说，phone.rs）
    pub text: String,
    pub who: String,
    /// 做完过一次了：后来有人接着用着、会话才没了的，还是做完了
    pub ok: bool,
    /// 这次交给会话的话（`{上次}` 换过的）
    pub prompt: String,
    pub tool: String,
    /// 用了哪个账号：账号表的键、那时的名字、套餐，和为什么挑它
    pub key: String,
    pub account: String,
    pub plan: String,
    pub why: String,
    /// 会话的编号（会话宿主的）；会话记录里的编号（Claude Code 的 session_id 这些：续接用）
    pub sid: String,
    pub session: String,
    /// 它当领队的那次协作（编号；没有是空的）：收拾时用
    pub swarm: String,
    /// 在哪个文件夹里做的；开始时仓库在哪个提交上（不在 git 仓库里是空的）
    pub dir: String,
    pub base: String,
    /// 单独的分支里做的（`dir` 是它的 worktree）：仓库、分支、开始时仓库在哪个分支上、分支上最后一个提交（全的编号）、改了几个文件
    pub repo: String,
    pub branch: String,
    pub onto: String,
    pub commit: String,
    pub files: i64,
    /// 改动没收好（没提交成、停在别的分支上）的原因，还在哪里；收好了是空的
    pub loose: String,
    /// 你怎么处理它的改动的：`merged` 合进去了，`dropped` 不要了，`gone` 分支不知怎么没有了；还没处理是空的
    pub fate: String,
    /// 最后那条回复（最多 [`SAID_MAX`] 个字）
    pub said: String,
}

impl Run {
    pub fn new(t: &task::Task, due: Option<f64>, now: f64) -> Run {
        Run {
            id: token_hex(8),
            task: t.id.clone(),
            name: t.name.clone(),
            due: due.unwrap_or(0.0),
            at: now,
            manual: due.is_none(),
            state: "starting",
            up: 0.0,
            began: 0.0,
            over: None,
            seq: 0,
            code: String::new(),
            text: String::new(),
            who: String::new(),
            ok: false,
            prompt: String::new(),
            tool: String::new(),
            key: String::new(),
            account: String::new(),
            plan: String::new(),
            why: String::new(),
            sid: String::new(),
            session: String::new(),
            swarm: String::new(),
            dir: String::new(),
            base: String::new(),
            repo: String::new(),
            branch: String::new(),
            onto: String::new(),
            commit: String::new(),
            files: 0,
            loose: String::new(),
            fate: String::new(),
            said: String::new(),
        }
    }

    pub fn to_dict(&self) -> Dict {
        dict! {
            "v" => 1, "id" => self.id.as_str(), "task" => self.task.as_str(), "name" => self.name.as_str(), "due" => self.due,
            "at" => self.at, "manual" => self.manual, "state" => self.state, "up" => self.up, "began" => self.began,
            "over" => self.over, "seq" => self.seq, "code" => self.code.as_str(), "text" => self.text.as_str(),
            "who" => self.who.as_str(), "ok" => self.ok, "prompt" => self.prompt.as_str(), "tool" => self.tool.as_str(),
            "key" => self.key.as_str(), "account" => self.account.as_str(), "plan" => self.plan.as_str(), "why" => self.why.as_str(),
            "sid" => self.sid.as_str(), "session" => self.session.as_str(), "swarm" => self.swarm.as_str(),
            "dir" => self.dir.as_str(), "base" => self.base.as_str(), "repo" => self.repo.as_str(), "branch" => self.branch.as_str(),
            "onto" => self.onto.as_str(), "commit" => self.commit.as_str(), "files" => self.files, "loose" => self.loose.as_str(),
            "fate" => self.fate.as_str(), "said" => self.said.as_str()
        }
    }

    fn from_dict(d: &Dict) -> Option<Run> {
        let state = d.str("state")?;
        let r = Run {
            id: text(d, "id"),
            task: text(d, "task"),
            name: text(d, "name"),
            due: num(d, "due"),
            at: num(d, "at"),
            manual: flag(d, "manual"),
            state: STATES.iter().find(|s| **s == &*state)?,
            up: num(d, "up"),
            began: num(d, "began"),
            over: d.get("over").and_then(|v| v.as_num()).filter(|n| n.is_finite()),
            seq: d.get("seq").and_then(|v| v.as_int()).unwrap_or(0),
            code: text(d, "code"),
            text: text(d, "text"),
            who: text(d, "who"),
            ok: flag(d, "ok"),
            prompt: text(d, "prompt"),
            tool: text(d, "tool"),
            key: text(d, "key"),
            account: text(d, "account"),
            plan: text(d, "plan"),
            why: text(d, "why"),
            sid: text(d, "sid"),
            session: text(d, "session"),
            swarm: text(d, "swarm"),
            dir: text(d, "dir"),
            base: text(d, "base"),
            repo: text(d, "repo"),
            branch: text(d, "branch"),
            onto: text(d, "onto"),
            commit: text(d, "commit"),
            files: d.get("files").and_then(|v| v.as_int()).unwrap_or(0),
            loose: text(d, "loose"),
            fate: text(d, "fate"),
            said: text(d, "said"),
        };
        (id_ok(&r.id) && peers::lower_hex(&r.task, 8)).then_some(r)
    }

    /// 会话还开着（在启动的也算：一个账号没起来、正要换下一个时，`over` 是上一个的）
    pub fn live(&self) -> bool {
        self.over.is_none() || self.state == "starting"
    }

    /// 在单独的分支里做、改了东西的
    pub fn changed(&self) -> bool {
        self.files > 0 && !self.repo.is_empty() && !self.branch.is_empty()
    }

    /// 改了东西、你还没说怎么处理的
    pub fn waits(&self) -> bool {
        self.changed() && self.fate.is_empty()
    }

    /// 给人看的那一句：没做成的原因、在等什么，改动没收好的也说
    pub fn says(&self) -> String {
        [&*self.text, &*self.loose].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("。")
    }

    /// 又收了一次改动（branch.rs 的 `save`）。后面又有了新的提交的：以前说过怎么处理的是前面那些，重新等你定，不然收拾时当它已经处理过、删掉了。
    /// 提交还是那个、你已经合进去了的，和你那边比不出改了几个文件：还照原来记的
    pub fn gained(&mut self, s: &branch::Saved) {
        self.loose.clone_from(&s.why);
        if s.commit != self.commit {
            self.fate.clear();
        } else if s.files == 0 && !s.commit.is_empty() {
            return;
        }
        (self.commit, self.files) = (s.commit.clone(), s.files);
    }

    /// 会话不在了、记录却没写完的：中途断了。gone 是它什么时候没的
    fn settle(&mut self, gone: f64) {
        self.over = self.over.or(Some(gone));
        let (state, code, text) = match self.state {
            "done" => return,
            "working" | "ask" if self.ok => ("done", "", ""),
            // 没起来，起它的进程也没来得及换下一个：宿主写下的原因留着
            "starting" if !self.code.is_empty() => {
                self.state = "failed";
                return;
            }
            "ask" => ("failed", "unanswered", "在等你，会话先结束了"),
            "starting" => ("failed", "gone", "没启动完就断了（电脑关过机，或者被强行结束）"),
            "working" => ("failed", "gone", "做到一半断了（电脑关过机，或者被强行结束）"),
            _ => return,
        };
        (self.state, self.code, self.text) = (state, code.into(), text.into());
        self.who.clear();
    }
}

/// 运行的编号的样子
pub fn id_ok(id: &str) -> bool {
    peers::lower_hex(id, 16)
}

fn runs() -> String {
    path::join(&task::dir(), "runs")
}

fn file(id: &str) -> String {
    path::join(&runs(), &format!("{id}.json"))
}

/// 这一次的会话里 cca 说的事件写在 `<它>.ev`（kid.rs 的 `fresh_files`、`fail_event`：没起来的原因）
pub fn files_of(id: &str) -> String {
    path::join(&runs(), id)
}

/// 还有没有这一份
pub fn kept(id: &str) -> bool {
    path::exists(&file(id))
}

fn ensure_dir() -> std::io::Result<()> {
    task::ensure_dir()?;
    fs::makedirs_mode(&runs(), 0o700)
}

/// 拿着锁做一样事（宿主、起会话的进程、列表的几处都会写）
fn locked<T>(f: impl FnOnce() -> T) -> Option<T> {
    ensure_dir().ok()?;
    let lock = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(path::join(&runs(), "lock")).ok()?;
    flock(&lock, libc::LOCK_EX);
    Some(f())
}

/// 存着的那一份，原样（不看会话还在不在）
pub fn read(id: &str) -> Option<Run> {
    id_ok(id).then(|| fs::load_quiet(&file(id)))??.as_dict().as_ref().and_then(Run::from_dict)
}

fn save(r: &Run) -> R<()> {
    fs::save_json(&file(&r.id), &V::Dict(r.to_dict()), Some(0o600), false)
}

/// 新的一次：写下来，顺手删掉太旧的。改动还没处理的、单独的文件夹还没收掉的（里面还有东西）留着：没有记录就合不了，也没人收拾了
pub fn add(r: &Run) -> bool {
    let kept = |o: &Run| o.live() || o.waits() || !o.repo.is_empty() && path::isdir(&branch::worktree(&o.repo, &o.id));
    locked(|| {
        let ok = save(r).is_ok();
        let mut all = files(Some(&r.task));
        all.sort_by(|a, b| b.at.total_cmp(&a.at));
        all.iter().skip(KEEP).filter(|o| !kept(o)).for_each(|o| forget(&o.id));
        ok
    })
    .unwrap_or(false)
}

fn forget(id: &str) {
    let _ = std::fs::remove_file(file(id));
    let _ = std::fs::remove_file(format!("{}.ev", files_of(id)));
}

/// 不要这一份了（没起成、过一会儿再试的）
pub fn remove(id: &str) {
    locked(|| forget(id));
}

/// 这一次没开始（why 里说的是哪个账号：who）。前一次也是同一个原因没开始的，只留这一次（不然没有新提交的那几天就把做完的几次挤没了）。
/// 返回是不是这样
pub fn skip(id: &str, code: &str, why: &str, who: &str) -> bool {
    locked(|| {
        let Some(mut r) = read(id) else { return false };
        (r.state, r.code, r.text, r.who, r.over) = ("skipped", code.into(), why.into(), who.into(), Some(time()));
        (r.repo, r.branch) = (String::new(), String::new()); // 给它开的分支去掉了
        let _ = save(&r);
        let before = files(Some(&r.task)).into_iter().filter(|o| o.id != r.id && o.at <= r.at).max_by(|a, b| a.at.total_cmp(&b.at));
        let same = before.filter(|o| o.state == "skipped" && o.code == r.code);
        same.iter().for_each(|o| forget(&o.id));
        same.is_some()
    })
    .unwrap_or(false)
}

/// 改一份：f 说要写（true）才写。没有这一份、没写成是 false
pub fn change(id: &str, f: impl FnOnce(&mut Run) -> bool) -> bool {
    locked(|| {
        let Some(mut r) = read(id) else { return false };
        f(&mut r) && save(&r).is_ok()
    })
    .unwrap_or(false)
}

/// 工具要起来了（bash 的 `session_open`：cca 自己的检查都过了）：会话 sid 是这一次运行的才记
pub fn up(id: &str, sid: &str) {
    change(id, |r| {
        if r.sid != sid || r.up > 0.0 {
            return false;
        }
        r.up = time();
        true
    });
}

/// 删掉一个任务的全部记录
pub fn drop_task(task: &str) {
    locked(|| {
        files(Some(task)).iter().for_each(|r| forget(&r.id));
    });
    let _ = std::fs::remove_file(task::start_lock(task));
}

/// 起这个任务的进程还在不在（它一直拿着锁）。只读着打开、试一下，不建文件
pub fn starting(task: &str) -> bool {
    std::fs::File::open(task::start_lock(task)).is_ok_and(|f| !flock(&f, libc::LOCK_SH | libc::LOCK_NB))
}

/// 起这个任务的进程拿到锁以后先做的：别的还停在「在启动」、会话又不在的，是以前断了的，写完它
pub fn tidy(task: &str) {
    for r in files(Some(task)).iter().filter(|r| r.state == "starting" && !up_now(r)) {
        let gone = getmtime(&file(&r.id)).unwrap_or(r.at);
        change(&r.id, |x| {
            x.settle(gone);
            true
        });
    }
}

/// 它的会话还开着
fn up_now(r: &Run) -> bool {
    r.over.is_none() && hosted(&r.sid)
}

fn files(task: Option<&str>) -> Vec<Run> {
    let Ok(names) = fs::listdir_sorted(&runs()) else { return Vec::new() };
    names.iter().filter_map(|n| read(n.strip_suffix(".json")?)).filter(|r| task.is_none_or(|t| r.task == t)).collect()
}

/// 运行的记录，新的在前（task：只要这个任务的）
pub fn load(task: Option<&str>) -> Vec<Run> {
    let now = time();
    let mut all = files(task);
    for r in all.iter_mut().filter(|r| r.live()) {
        // 在启动的归起它的进程管：在挑账号、查额度的还没有会话，换账号时上一个会话先没了
        if r.state == "starting" && starting(&r.task) {
            if r.over.is_some() {
                (r.over, r.sid, r.code, r.text) = (None, String::new(), String::new(), String::new());
            }
        } else if !up_now(r) {
            r.settle(getmtime(&file(&r.id)).unwrap_or(now).min(now));
        }
    }
    all.sort_by(|a, b| b.at.total_cmp(&a.at));
    all
}

/// 会话的宿主还在不在（没答的算在：正忙）
pub fn hosted(sid: &str) -> bool {
    peers::hex32(sid) && !matches!(local::ask_status(&local::dir(), &format!("{}.sock", local::short(sid))), Asked::Gone)
}

/// 它的改动怎么处理的（`merged`、`dropped`、`gone`）。r 是看着它定的那一份：这中间又收进了新的改动，就不算
pub fn decide(r: &Run, fate: &str) {
    change(&r.id, |x| {
        let same = x.commit == r.commit;
        if same {
            x.fate = fate.into();
        }
        same
    });
}

/// 上一次做完的那一次：什么时候开始的、仓库那时在哪个提交上（`{上次}`、`{新提交}`）；没有是 None。比现在还晚的不算（钟往回拨过）
pub fn last_done(task: &str) -> Option<(f64, String)> {
    let soon = time() + 60.0;
    let done = |r: &Run| (r.ok || r.state == "done") && r.at <= soon;
    let done = files(Some(task)).into_iter().filter(done).max_by(|a, b| a.at.total_cmp(&b.at));
    done.map(|r| (r.at, r.base))
}

/// 状态给人看的说法
pub fn state_text(r: &Run) -> &'static str {
    match r.state {
        "starting" => "在启动",
        "working" => "在做",
        "ask" => "在等你",
        "done" => "做完了",
        "failed" => "没做成",
        _ => "没开始",
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn run() -> Run {
        Run::new(&task::tests::task(&[180]), Some(1000.0), 1005.0)
    }

    #[test]
    fn kept_and_read_back() {
        let mut r = run();
        assert!(!r.manual && r.live() && id_ok(&r.id));
        assert_eq!(Run::from_dict(&r.to_dict()), Some(r.clone()));
        (r.state, r.over, r.files, r.said) = ("done", Some(1200.0), 3, "改了 3 个文件".into());
        (r.repo, r.branch, r.base, r.commit) = ("/w".into(), "cca-schedule/x".into(), "a".repeat(40), "b".repeat(40));
        (r.onto, r.ok, r.who) = ("main".into(), true, "a(a@example.com)".into());
        assert!(r.waits());
        r.fate = "merged".into();
        assert!(r.changed() && !r.waits());
        assert_eq!(Run::from_dict(&r.to_dict()), Some(r.clone()));
        for (k, v) in [("id", "../../x"), ("task", "x"), ("state", "soon")] {
            let d = r.to_dict();
            d.set(k, v);
            assert_eq!(Run::from_dict(&d), None, "{k}");
        }
    }

    #[test]
    fn a_session_that_went_away() {
        for (state, want, code) in
            [("done", "done", ""), ("ask", "failed", "unanswered"), ("working", "failed", "gone"), ("starting", "failed", "gone")]
        {
            let mut r = run();
            r.state = state;
            r.settle(2000.0);
            assert_eq!((r.state, r.code.as_str(), r.over), (want, code, Some(2000.0)), "{state}");
        }
        // 做完过、有人接着用着的
        for state in ["ask", "working"] {
            let mut r = Run { ok: true, text: "运行：rm".into(), ..run() };
            r.state = state;
            r.settle(2000.0);
            assert_eq!((r.state, r.code.as_str(), r.text.as_str()), ("done", "", ""), "{state}");
        }
    }

    #[test]
    fn hosts() {
        assert!(!hosted("") && !hosted("../x"));
    }
}
