//! 一次协作的记录：`~/.cca/swarm/<编号>/swarm.json`（目录 700、文件 600；不含密钥）。开协作时 bash 的 `cmd_swarm` 经
//! `swarm-new` 写下（圈定的账号、上限、领队、起队员用的环境），之后 MCP 服务开队员、结束队员时改（`locked`：拿着锁读了再写），
//! 队员的宿主照它看领队还在不在（`lead_gone`）。

use crate::core::base::CCA_HOME;
use crate::dict;
use crate::py::fs;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::R;
use std::os::unix::fs::MetadataExt;

/// 圈定的一个账号
#[derive(Clone, Debug, PartialEq)]
pub struct Allowed {
    pub tool: String,
    /// 账号表的键
    pub key: String,
    /// 账号的身份（`acct_id`：按邮箱，改别名不变）
    pub id: String,
}

/// 领队：哪个账号，和起它的那个 cca（bash）的进程号、启动时间（MCP 服务往上找得到它的才是领队的；它不在了协作就结束）
#[derive(Clone, Debug, PartialEq)]
pub struct Lead {
    pub tool: String,
    pub key: String,
    pub pid: i64,
    pub start: i64,
}

/// 开过的一个队员
#[derive(Clone, Debug, PartialEq)]
pub struct WorkerRec {
    pub name: String,
    pub tool: String,
    pub key: String,
    /// 宿主的会话编号（32 个十六进制字符）
    pub sid: String,
    /// 它干活的文件夹（git worktree；不在 git 仓库里时是领队的文件夹）
    pub dir: String,
    /// 它的分支（不在 git 仓库里时是空的）
    pub branch: String,
    /// Claude Code 的会话编号（`--session-id`）：找它的会话记录用；别的工具是空的（宿主记着通知带来的）
    pub session: String,
    /// 领队给的模型（没给是空的：照那个工具自己的默认）、判别器给这件活归的类（看板、判别器的历史用）
    pub model: String,
    pub kind: String,
    pub since: f64,
    /// 领队结束了它（`swarm_stop`）：名额空出来，记录留着
    pub stopped: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Swarm {
    pub id: String,
    /// 领队起的文件夹
    pub dir: String,
    /// git 仓库的顶层（不在 git 仓库里是空的：队员和领队用同一个文件夹）
    pub repo: String,
    /// 开协作时仓库的提交（队员的分支从它开）
    pub base: String,
    pub allow: Vec<Allowed>,
    /// 同时最多几个队员
    pub max: usize,
    pub lead: Lead,
    /// 起队员用的环境（领队的 cca 那时的 `KEEP_ENV` 那几个：MCP 服务的环境 Codex 给的不全）
    pub env: Vec<(String, String)>,
    pub since: f64,
    /// 领队退出了（`swarm-end`）：队员的宿主看到就结束
    pub ended: bool,
    pub workers: Vec<WorkerRec>,
}

/// 队员默认最多几个、最多能设几个（docs/dev/swarm.md「定下来的」后面那一段）
pub const MAX_DEFAULT: usize = 4;
pub const MAX_LIMIT: usize = 8;
/// 起队员的环境除了 remote/launch.rs 的 `KEEP_ENV` 再留这几个：在定时任务的会话里（schedule.rs 的 `INSIDE`：队员也安排不了以后的事），
/// 别的只给测试（队员的宿主多久看一眼领队、程序退出后留多久、多久没开始做算停住了、停着多久算做完，会话限流覆盖）
pub const SWARM_KEEP: &[&str] = &[
    crate::cmd::remote::SCHEDULE_INSIDE,
    "CCA_SWARM_CHECK",
    "CCA_SWARM_LINGER",
    "CCA_SWARM_STUCK",
    "CCA_SWARM_QUIET",
    "CCA_SESSION_LIMIT",
    "CCA_RISK",
];

pub fn root() -> String {
    path::join(&CCA_HOME, "swarm")
}

/// `~/.cca/swarm`（700）：没有就建（判别器的历史放在这里）
pub fn ensure_root() -> std::io::Result<()> {
    fs::makedirs_mode(&root(), 0o700)
}

pub fn dir_of(id: &str) -> String {
    path::join(&root(), id)
}

fn file_of(id: &str) -> String {
    path::join(&dir_of(id), "swarm.json")
}

/// 协作的目录（700、是自己的）：没有就建
pub fn ensure_dir(id: &str) -> std::io::Result<String> {
    let d = dir_of(id);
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

fn s(d: &Dict, k: &str) -> String {
    d.str(k).map(|x| x.to_string()).unwrap_or_default()
}

impl Swarm {
    pub fn to_dict(&self) -> Dict {
        let allow = List::new();
        for a in &self.allow {
            allow.push(dict! { "tool" => a.tool.as_str(), "key" => a.key.as_str(), "id" => a.id.as_str() });
        }
        let workers = List::new();
        for w in &self.workers {
            workers.push(dict! {
                "name" => w.name.as_str(), "tool" => w.tool.as_str(), "key" => w.key.as_str(), "sid" => w.sid.as_str(),
                "dir" => w.dir.as_str(), "branch" => w.branch.as_str(), "session" => w.session.as_str(), "since" => w.since,
                "stopped" => w.stopped, "model" => w.model.as_str(), "kind" => w.kind.as_str()
            });
        }
        let env = Dict::new();
        for (k, v) in &self.env {
            env.set(k.as_str(), v.as_str());
        }
        dict! {
            "v" => 1, "id" => self.id.as_str(), "dir" => self.dir.as_str(), "repo" => self.repo.as_str(), "base" => self.base.as_str(),
            "allow" => allow, "max" => self.max as i64,
            "lead" => dict! { "tool" => self.lead.tool.as_str(), "key" => self.lead.key.as_str(), "pid" => self.lead.pid, "start" => self.lead.start },
            "env" => env, "since" => self.since, "ended" => self.ended, "workers" => workers
        }
    }

    pub fn from_dict(d: &Dict) -> Option<Swarm> {
        if d.get("v").and_then(|v| v.as_int()) != Some(1) {
            return None;
        }
        let id = s(d, "id");
        if !crate::cmd::remote::SwarmTag::id_ok(&id) {
            return None;
        }
        let lead = d.dict("lead")?;
        let list = |k: &str| d.list(k).map(|l| l.items()).unwrap_or_default();
        let allow = list("allow")
            .iter()
            .filter_map(|a| a.as_dict())
            .map(|a| Allowed { tool: s(&a, "tool"), key: s(&a, "key"), id: s(&a, "id") })
            .collect();
        let workers = list("workers")
            .iter()
            .filter_map(|w| w.as_dict())
            .map(|w| WorkerRec {
                name: s(&w, "name"),
                tool: s(&w, "tool"),
                key: s(&w, "key"),
                sid: s(&w, "sid"),
                dir: s(&w, "dir"),
                branch: s(&w, "branch"),
                session: s(&w, "session"),
                model: s(&w, "model"),
                kind: s(&w, "kind"),
                since: w.get("since").and_then(|v| v.as_num()).unwrap_or(0.0),
                stopped: w.get("stopped").and_then(|v| v.as_bool()).unwrap_or(false),
            })
            .collect();
        let env = d
            .dict("env")
            .map(|e| e.items().into_iter().filter_map(|(k, v)| Some((k.to_string(), v.as_str()?.to_string()))).collect())
            .unwrap_or_default();
        Some(Swarm {
            id,
            dir: s(d, "dir"),
            repo: s(d, "repo"),
            base: s(d, "base"),
            allow,
            max: d.get("max").and_then(|v| v.as_int()).map_or(MAX_DEFAULT, |m| (m.max(1) as usize).min(MAX_LIMIT)),
            lead: Lead {
                tool: s(&lead, "tool"),
                key: s(&lead, "key"),
                pid: lead.get("pid").and_then(|v| v.as_int()).unwrap_or(0),
                start: lead.get("start").and_then(|v| v.as_int()).unwrap_or(0),
            },
            env,
            since: d.get("since").and_then(|v| v.as_num()).unwrap_or(0.0),
            ended: d.get("ended").and_then(|v| v.as_bool()).unwrap_or(false),
            workers,
        })
    }

    /// 用户同意的那几样（编号、圈定的账号、上限）的摘要：领队的 MCP 服务的参数里带着它（模型改不了自己的启动参数），每次用记录
    /// 都核对，记录被改过（圈进了别的账号、调大了上限）就不认
    pub fn seal(&self) -> String {
        let mut text = format!("cca-swarm-v1\n{}\n{}\n", self.id, self.max);
        for a in &self.allow {
            text.push_str(&format!("{}\t{}\n", a.tool, a.id));
        }
        crate::py::hash::sha256_hex(text)[..16].to_string()
    }

    /// 还算数的队员（没被领队结束的）
    pub fn live(&self) -> impl Iterator<Item = &WorkerRec> {
        self.workers.iter().filter(|w| !w.stopped)
    }

    pub fn worker(&self, name: &str) -> Option<&WorkerRec> {
        self.workers.iter().rev().find(|w| w.name == name)
    }
}

pub fn load(id: &str) -> Option<Swarm> {
    fs::load_quiet(&file_of(id)).and_then(|v| v.as_dict()).and_then(|d| Swarm::from_dict(&d))
}

pub fn save(s: &Swarm) -> R<()> {
    ensure_dir(&s.id)?;
    fs::save_json(&file_of(&s.id), &V::Dict(s.to_dict()), Some(0o600), false)
}

/// 拿着这次协作的锁读、改、写（几个 MCP 调用、`swarm-end` 可能同时改）。没有这次协作是 None
pub fn locked<T>(id: &str, f: impl FnOnce(&mut Swarm) -> T) -> Option<T> {
    let d = ensure_dir(id).ok()?;
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path::join(&d, "lock")).ok()?;
    crate::cmd::presence::flock(&lock, libc::LOCK_EX);
    let mut s = load(id)?;
    let before = s.clone();
    let out = f(&mut s);
    if s != before && save(&s).is_err() {
        return None;
    }
    Some(out)
}

/// 这台机器上记着的协作（按开始的先后）
pub fn all() -> Vec<Swarm> {
    let mut out: Vec<Swarm> = fs::listdir_sorted(&root()).unwrap_or_default().iter().filter_map(|id| load(id)).collect();
    out.sort_by(|a, b| a.since.total_cmp(&b.since));
    out
}

/// 领队还在不在：确实不在了（记录没了、领队退出时记下了结束、它的进程没了或者进程号换了人）才是 true；读不了、问不到的当它还在
/// （队员的宿主照它结束自己：不能因为一时没问到就把队员都结束了）
pub fn lead_gone(id: &str) -> bool {
    // 记录是整个换掉的（`save_json` 先写别处再改名）：没有就是被清掉了
    let raw = match std::fs::read(file_of(id)) {
        Ok(b) => b,
        Err(e) => return e.kind() == std::io::ErrorKind::NotFound,
    };
    let Some(s) = crate::py::json::loads_file_bytes(&raw).ok().and_then(|v| v.as_dict()).and_then(|d| Swarm::from_dict(&d)) else {
        return false;
    };
    s.ended || !lead_alive(&s.lead)
}

/// 协作已经结束了（没有记录的不算）：队员的宿主刚起来时看一眼，叫大家收场时它的 socket 还没有，那一声没听到
pub fn over(id: &str) -> bool {
    load(id).is_some_and(|s| s.ended)
}

/// 领队的 cca 还在：进程在，启动时间对得上（问不到启动时间的当它在）
pub fn lead_alive(l: &Lead) -> bool {
    if l.pid <= 1 {
        return false;
    }
    // SAFETY: 只是问这个进程在不在（信号 0）
    if unsafe { libc::kill(l.pid as libc::pid_t, 0) } != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
        return false;
    }
    let starts = crate::cmd::session::proc_starts(&[l.pid]);
    starts.get(&l.pid).is_none_or(|s| (s - l.start).abs() <= 1)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    pub fn sample() -> Swarm {
        Swarm {
            id: "0123456789abcdef".into(),
            dir: "/repo".into(),
            repo: "/repo".into(),
            base: "abc123".into(),
            allow: vec![Allowed { tool: "codex".into(), key: "乙(b@example.com)".into(), id: "b-example-com".into() }],
            max: 4,
            lead: Lead { tool: "claude".into(), key: "甲(a@example.com)".into(), pid: 4242, start: 1794000000 },
            env: vec![("HOME".into(), "/home/u".into())],
            since: 1794000000.5,
            ended: false,
            workers: vec![WorkerRec {
                name: "w1".into(),
                tool: "codex".into(),
                key: "乙(b@example.com)".into(),
                sid: "0123456789abcdef0123456789abcdef".into(),
                dir: "/repo/.cca-swarm/01234567-w1".into(),
                branch: "swarm/01234567/w1".into(),
                session: String::new(),
                model: "gpt-6.2-sol".into(),
                kind: "code".into(),
                since: 1794000001.0,
                stopped: false,
            }],
        }
    }

    #[test]
    fn round_trip() {
        let s = sample();
        assert_eq!(Swarm::from_dict(&s.to_dict()), Some(s.clone()));
        // 上限超出范围的收拢，版本不对、编号不对的不认
        let d = s.to_dict();
        d.set("max", 99);
        assert_eq!(Swarm::from_dict(&d).map(|x| x.max), Some(MAX_LIMIT));
        let d = s.to_dict();
        d.set("v", 2);
        assert_eq!(Swarm::from_dict(&d), None);
        let d = s.to_dict();
        d.set("id", "../x");
        assert_eq!(Swarm::from_dict(&d), None);
        assert_eq!(s.worker("w1").map(|w| w.branch.as_str()), Some("swarm/01234567/w1"));
        assert_eq!(s.live().count(), 1);
    }

    #[test]
    fn lead_liveness() {
        // 自己这个进程：在；进程号对、启动时间差得远：换了人；没有的进程号：不在
        let me = i64::from(std::process::id());
        let start = crate::cmd::session::proc_starts(&[me]).get(&me).copied().unwrap_or(0);
        assert!(lead_alive(&Lead { tool: "claude".into(), key: String::new(), pid: me, start }));
        if start != 0 {
            assert!(!lead_alive(&Lead { tool: "claude".into(), key: String::new(), pid: me, start: start - 100 }));
        }
        assert!(!lead_alive(&Lead { tool: "claude".into(), key: String::new(), pid: 0, start }));
    }
}
