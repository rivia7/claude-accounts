//! 官方账号的会话并发与新建频率限制：
//! - 单账号同时存活会话上限：默认 10 个（按账号目录里存活的 `cli-<pid>.json` 合并未落地的无头预占计数；满额拒绝新开，不杀已有会话）
//! - 双层滑动时间窗口新建限流：
//!   - 单账号：两次新建间隔 >= 3 秒，60 秒内最多 3 个
//!   - 全局（跨工具、跨官方账号）：10 秒突发最多 4 个，60 秒内最多 12 个
//! - 平滑等待：触碰新建频率窗口但所需等待 <= 3.5 秒时自动等待后放行，超过才拒绝并提示剩余等待秒数
//! - 适用范围：Claude Code、Codex、Antigravity 三种工具的官方账号（第三方 API 账号不限）
//! - 能调（`KNOBS`：单账号同时运行几个、两次至少隔几秒、单账号和所有官方账号新建的频率，0 是不限）：`cca session-limits`、Mac App 的设置、
//!   手机的远程管理改 config.json 的 `session_limits`（默认的不写），以后启动的会话照新的算（已经开着的不受影响）
//! - 无头会话两阶段预占（远程启动、多账号协作队员）：宿主拉起前按 `sid` 预占名额，拉起失败立即回滚，内层 `cca` 的 `session-open --sid`
//!   消费预占并写 `cli-<pid>.json`，不重复扣减窗口、不触发自身 3 秒间隔。

use super::{cli_alive, cli_mark_pid, proc_starts, run_mark};
use crate::cmd::arity;
use crate::cmd::presence::flock;
use crate::cmd::remote::local as remote_local;
use crate::core::base::{Lock, CCA_HOME, CFG};
use crate::core::ctx::cfg_save;
use crate::core::model::{acct_id, cfg_load, is_api, name_of};
use crate::core::tool::Tool;
use crate::py::fs::{self, load_quiet, save_json};
use crate::py::hash;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::proc::getenv;
use crate::py::text;
use crate::py::time::{monotonic, sleep};
use crate::py::{exit, R};
use crate::{dict, out};
use std::collections::BTreeMap;
use std::os::unix::fs::OpenOptionsExt;

/// 单账号并发会话已满时的退出码（`session-check`、`session-open`）
pub const EXIT_LIMIT: i32 = 2;
/// 新建频率窗口受限时的退出码（`session-check`、`session-open`）
pub const EXIT_RATE: i32 = 3;

const STATE_FILE: &str = "session-limit.json";
const LOCK_FILE: &str = "session-limit.lock";

/// 用户能调的一项（`cca session-limits`、Mac App 的设置、手机的远程管理；config.json 的 `session_limits`：`{"max": 5, …}`，默认的不写）。
/// 0 是不限（gap 是不用隔）；时间窗口多长（60 秒、10 秒）不能调
pub struct Knob {
    /// config.json、命令、`_gui state` 里的名字
    pub key: &'static str,
    /// 没设时的（和 `SessionLimits::default` 的同一个数：测试核对）
    pub default: i64,
    /// 能设的最大的（最小是 0）
    pub max: i64,
    /// App、手机的选择栏里给的几个（别的值在终端里设，App、手机照样显示）
    pub choices: &'static [i64],
}

/// 能调的几项，先后是终端、App、手机上列的先后
pub const KNOBS: [Knob; 5] = [
    Knob { key: "max", default: 10, max: 99, choices: &[0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 30, 50] },
    Knob { key: "gap", default: 3, max: 60, choices: &[0, 1, 2, 3, 5, 10, 15, 30] },
    Knob { key: "acct", default: 3, max: 99, choices: &[0, 1, 2, 3, 4, 5, 6, 8, 10, 15, 20] },
    Knob { key: "burst", default: 4, max: 99, choices: &[0, 2, 3, 4, 5, 6, 8, 10, 15, 20] },
    Knob { key: "global", default: 12, max: 999, choices: &[0, 4, 6, 8, 10, 12, 15, 20, 30, 50, 100] },
];

/// config.json 里的这一项
const CFG_KEY: &str = "session_limits";

/// 名字是 key 的那一项
pub fn knob(key: &str) -> Option<&'static Knob> {
    KNOBS.iter().find(|k| k.key == key)
}

/// 设置里这一项（config.json 的 session_limits）：没设、不像样的（不是整数、不在 0～max）是默认的
pub fn knob_in(c: &Dict, k: &Knob) -> i64 {
    let v = c.dict(CFG_KEY).and_then(|d| d.get(k.key));
    v.and_then(|v| v.as_int()).filter(|n| (0..=k.max).contains(n)).unwrap_or(k.default)
}

/// 按时间窗口算的那几项的窗口多长（秒）
fn window(k: &Knob, lim: &SessionLimits) -> Option<f64> {
    match k.key {
        "acct" => Some(lim.acct_window_secs),
        "burst" => Some(lim.global_burst_secs),
        "global" => Some(lim.global_window_secs),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SessionLimits {
    pub max_per_account: usize,
    pub acct_window_secs: f64,
    pub acct_window_max: usize,
    pub acct_min_gap_secs: f64,
    pub global_window_secs: f64,
    pub global_window_max: usize,
    pub global_burst_secs: f64,
    pub global_burst_max: usize,
    pub smooth_wait_max: f64,
    pub reserve_ttl_secs: f64,
}

impl Default for SessionLimits {
    fn default() -> Self {
        Self {
            max_per_account: 10,
            acct_window_secs: 60.0,
            acct_window_max: 3,
            acct_min_gap_secs: 3.0,
            global_window_secs: 60.0,
            global_window_max: 12,
            global_burst_secs: 10.0,
            global_burst_max: 4,
            smooth_wait_max: 3.5,
            reserve_ttl_secs: 20.0,
        }
    }
}

impl SessionLimits {
    /// 生效的限制：config.json 的 `session_limits`（`KNOBS`，没设、不像样的照默认）；`CCA_SESSION_LIMIT` 只给测试用，在它上面再改
    /// （`off` 关掉，或逗号分隔覆盖单项，如 `max=2,gap=1,acct_win=60:2,smooth=0`）。单元测试里不读这台机器上真的 config.json
    pub fn current() -> Option<Self> {
        let base = if cfg!(test) {
            Self::default()
        } else {
            Self::from_cfg(&load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default())
        };
        Self::apply_spec(base, getenv("CCA_SESSION_LIMIT").as_deref())
    }

    /// 设置里的（config.json 的 `session_limits`）：没设的项照默认；时间窗口多长不能调
    pub fn from_cfg(c: &Dict) -> Self {
        let mut lim = Self::default();
        for k in &KNOBS {
            let v = knob_in(c, k);
            match k.key {
                "max" => lim.max_per_account = v as usize,
                "gap" => lim.acct_min_gap_secs = v as f64,
                "acct" => lim.acct_window_max = v as usize,
                "burst" => lim.global_burst_max = v as usize,
                "global" => lim.global_window_max = v as usize,
                _ => {}
            }
        }
        lim
    }

    /// 测试的写法（`CCA_SESSION_LIMIT`），从默认的改起
    #[cfg(test)]
    pub fn parse_spec(spec: Option<&str>) -> Option<Self> {
        Self::apply_spec(Self::default(), spec)
    }

    fn apply_spec(base: Self, spec: Option<&str>) -> Option<Self> {
        let Some(raw) = spec.map(str::trim).filter(|s| !s.is_empty()) else {
            return Some(base);
        };
        if matches!(raw, "off" | "0") {
            return None;
        }
        let mut lim = base;
        let parse_win = |val: &str| -> Option<(f64, usize)> {
            let (s, _, m) = text::partition(val, ":");
            let secs = text::to_float(s).filter(|&v| v >= 0.0)?;
            let max = m.parse::<usize>().ok()?;
            Some((secs, max))
        };
        for item in raw.split(',') {
            let (k, _, v) = text::partition(item.trim(), "=");
            let (k, v) = (k.trim(), v.trim());
            match k {
                // 0 是不限（和设置里的一样）
                "max" => {
                    if let Ok(n) = v.parse::<usize>() {
                        lim.max_per_account = n;
                    }
                }
                "gap" => {
                    if let Some(secs) = text::to_float(v).filter(|&x| x >= 0.0) {
                        lim.acct_min_gap_secs = secs;
                    }
                }
                "acct_win" => {
                    if let Some((secs, max)) = parse_win(v) {
                        lim.acct_window_secs = secs;
                        lim.acct_window_max = max;
                    }
                }
                "burst" => {
                    if let Some((secs, max)) = parse_win(v) {
                        lim.global_burst_secs = secs;
                        lim.global_burst_max = max;
                    }
                }
                "global_win" => {
                    if let Some((secs, max)) = parse_win(v) {
                        lim.global_window_secs = secs;
                        lim.global_window_max = max;
                    }
                }
                "smooth" => {
                    if let Some(secs) = text::to_float(v).filter(|&x| x >= 0.0) {
                        lim.smooth_wait_max = secs;
                    }
                }
                "reserve_ttl" => {
                    if let Some(secs) = text::to_float(v).filter(|&x| x > 0.0) {
                        lim.reserve_ttl_secs = secs;
                    }
                }
                _ => {}
            }
        }
        Some(lim)
    }
}

/// 命中的新建频率限制维度
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RateScope {
    AccountGap,
    AccountWindow,
    GlobalBurst,
    GlobalWindow,
}

/// 会话启动被拦截的原因
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SessionBlock {
    AccountFull { count: usize, max: usize },
    RateLimited { scope: RateScope, wait_secs: f64 },
}

fn fmt_secs(s: f64) -> String {
    let r = (s * 10.0).round() / 10.0;
    if (r - r.round()).abs() < 1e-6 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r:.1}")
    }
}

impl SessionBlock {
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::AccountFull { .. } => EXIT_LIMIT,
            Self::RateLimited { .. } => EXIT_RATE,
        }
    }

    pub fn message(&self, key: &str, lim: &SessionLimits) -> String {
        let who = name_of(key);
        let who = if who.is_empty() { key } else { who.as_str() };
        match *self {
            Self::AccountFull { count, max } => {
                format!("{who} 已有 {count} 个在运行的会话（单账号上限 {max} 个），请先结束几个再试")
            }
            // 只说碰到的那一条（别的几条可能设成了不限）
            Self::RateLimited { scope, wait_secs } => {
                let secs = (wait_secs.ceil() as i64).max(1);
                let why = match scope {
                    RateScope::AccountGap => {
                        format!("{who} 启动会话太快（同一账号两次至少隔 {} 秒）", fmt_secs(lim.acct_min_gap_secs))
                    }
                    RateScope::AccountWindow => format!(
                        "{who} 短时间内启动会话太频繁（单账号 {} 秒内最多 {} 个）",
                        fmt_secs(lim.acct_window_secs),
                        lim.acct_window_max
                    ),
                    RateScope::GlobalBurst => format!(
                        "短时间内启动的会话太多（所有官方账号 {} 秒内最多 {} 个）",
                        fmt_secs(lim.global_burst_secs),
                        lim.global_burst_max
                    ),
                    RateScope::GlobalWindow => format!(
                        "短时间内启动的会话太多（所有官方账号 {} 秒内最多 {} 个）",
                        fmt_secs(lim.global_window_secs),
                        lim.global_window_max
                    ),
                };
                format!("{why}，请等 {secs} 秒后再试")
            }
        }
    }
}

/// 指定工具下这个账号的目录
pub fn adir_of(tool: &Tool, key: &str) -> String {
    path::join_all(&[&tool.sroot, "accounts", &acct_id(key, tool)])
}

fn is_limited_in_table(table: &Dict, tool: &Tool, key: &str) -> bool {
    if let Some(v) = table.get(key) {
        return !is_api(&v);
    }
    let want = acct_id(key, tool);
    for (k, v) in table.items() {
        if acct_id(&k, tool) == want {
            return !is_api(&v);
        }
    }
    true
}

/// 这个账号受不受会话并发与频率限制：三种工具的官方账号都受限，第三方 API 账号不限
pub fn is_limited_account(tool: &Tool, key: &str) -> bool {
    let table = match tool.tab() {
        Some(t) => t,
        None => match load_quiet(&tool.table).and_then(|v| v.as_dict()) {
            Some(t) => t,
            None => return true,
        },
    };
    is_limited_in_table(&table, tool, key)
}

/// 无头会话（远程启动、多账号协作队员）的两阶段预占记录
#[derive(Clone, Debug, PartialEq)]
pub struct Reservation {
    pub sid: String,
    pub tag: String,
    pub at: f64,
    pub spawned: bool,
}

/// 跨进程持久化的双层滑动时间窗口状态（`~/.cca/session-limit.json`）
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowState {
    pub global: Vec<f64>,
    pub accts: BTreeMap<String, Vec<f64>>,
    pub reserved: Vec<Reservation>,
}

impl WindowState {
    pub fn load(file: &str) -> Self {
        let Some(d) = load_quiet(file).and_then(|v| v.as_dict()) else {
            return Self::default();
        };
        if d.get("v").and_then(|v| v.as_int()) != Some(1) {
            return Self::default();
        }
        let nums = |l: Option<List>| -> Vec<f64> {
            l.map(|list| list.items().into_iter().filter_map(|v| v.as_num()).filter(|x| x.is_finite()).collect())
                .unwrap_or_default()
        };
        let global = nums(d.list("global"));
        let mut accts = BTreeMap::new();
        if let Some(ad) = d.dict("accts") {
            for (k, v) in ad.items() {
                let vec = nums(v.as_list());
                if !vec.is_empty() {
                    accts.insert(k.to_string(), vec);
                }
            }
        }
        let mut reserved = Vec::new();
        if let Some(rl) = d.list("reserved") {
            for item in rl.items() {
                let Some(rd) = item.as_dict() else { continue };
                let (Some(sid), Some(tag), Some(at)) = (
                    rd.str("sid").filter(|s| !s.is_empty()),
                    rd.str("tag").filter(|s| !s.is_empty()),
                    rd.get("at").and_then(|v| v.as_num()).filter(|x| x.is_finite()),
                ) else {
                    continue;
                };
                let spawned = rd.get("spawned").and_then(|v| v.as_bool()).unwrap_or(false);
                reserved.push(Reservation { sid: sid.to_string(), tag: tag.to_string(), at, spawned });
            }
        }
        Self { global, accts, reserved }
    }

    pub fn save(&self, file: &str) {
        let g = List::from_vec(self.global.iter().map(|&t| V::Float(t)).collect());
        let accts = Dict::new();
        for (k, v) in &self.accts {
            if !v.is_empty() {
                accts.set(k.as_str(), List::from_vec(v.iter().map(|&t| V::Float(t)).collect()));
            }
        }
        let res = List::new();
        for r in &self.reserved {
            res.push(dict! { "sid" => r.sid.as_str(), "tag" => r.tag.as_str(), "at" => r.at, "spawned" => r.spawned });
        }
        let doc = dict! { "v" => 1, "global" => g, "accts" => accts, "reserved" => res };
        let _ = save_json(file, &V::Dict(doc), Some(0o600), true);
    }

    /// 清理超出时间窗口的旧记录与重启前的单调时钟残留；已拉起但宿主已经退出的无头预占（或自然到期的预占）转入正式时间窗口并释放并发槽位
    pub fn prune(&mut self, now: f64, lim: &SessionLimits, remote_dir: Option<&str>) -> bool {
        let before = (self.global.len(), self.accts.len(), self.reserved.len());
        let g_keep = lim.global_window_secs.max(lim.global_burst_secs);
        let a_keep = lim.acct_window_secs.max(lim.acct_min_gap_secs);
        let r_keep = lim.reserve_ttl_secs.max(1.0);
        let valid = |t: f64, keep: f64| t.is_finite() && t <= now + 0.001 && (keep <= 0.0 || now - t < keep);

        let mut finished_commits: Vec<(String, f64)> = Vec::new();
        self.reserved.retain(|r| {
            if !r.at.is_finite() || r.at > now + 0.001 {
                return false;
            }
            if r.spawned {
                if let Some(rd) = remote_dir {
                    let sock = format!("{}.sock", remote_local::short(&r.sid));
                    if matches!(remote_local::ask_status(rd, &sock), remote_local::Asked::Gone) {
                        finished_commits.push((r.tag.clone(), r.at));
                        return false;
                    }
                }
            }
            if now - r.at < r_keep {
                true
            } else {
                finished_commits.push((r.tag.clone(), r.at));
                false
            }
        });
        for (tag, at) in finished_commits {
            self.commit_at(&tag, at);
        }

        if g_keep > 0.0 {
            self.global.retain(|&t| valid(t, g_keep));
        } else {
            self.global.clear();
        }
        self.global.sort_by(f64::total_cmp);

        if a_keep > 0.0 {
            for vec in self.accts.values_mut() {
                vec.retain(|&t| valid(t, a_keep));
                vec.sort_by(f64::total_cmp);
            }
            self.accts.retain(|_, v| !v.is_empty());
        } else {
            self.accts.clear();
        }

        before != (self.global.len(), self.accts.len(), self.reserved.len())
    }

    pub fn commit_at(&mut self, tag: &str, at: f64) {
        let g_pos = self.global.partition_point(|&x| x <= at);
        self.global.insert(g_pos, at);
        let q = self.accts.entry(tag.to_string()).or_default();
        let a_pos = q.partition_point(|&x| x <= at);
        q.insert(a_pos, at);
    }

    /// 计算当前新建一个 `tag` 账号的会话还需等待多少秒（0.0 表示立即放行）以及命中的限制维度
    pub fn wait_detail(&self, tag: &str, now: f64, lim: &SessionLimits) -> (f64, RateScope) {
        let mut all_g = self.global.clone();
        for r in &self.reserved {
            if r.at <= now + 0.001 {
                all_g.push(r.at);
            }
        }
        all_g.sort_by(f64::total_cmp);

        let mut wait = 0.0_f64;
        let mut scope = RateScope::GlobalWindow;

        if lim.global_window_secs > 0.0 && lim.global_window_max > 0 {
            let win: Vec<f64> = all_g.iter().copied().filter(|&t| now - t < lim.global_window_secs).collect();
            if win.len() >= lim.global_window_max {
                let idx = win.len() - lim.global_window_max;
                let w = (win[idx] + lim.global_window_secs) - now;
                if w > wait {
                    wait = w;
                    scope = RateScope::GlobalWindow;
                }
            }
        }

        if lim.global_burst_secs > 0.0 && lim.global_burst_max > 0 {
            let burst: Vec<f64> = all_g.iter().copied().filter(|&t| now - t < lim.global_burst_secs).collect();
            if burst.len() >= lim.global_burst_max {
                let idx = burst.len() - lim.global_burst_max;
                let w = (burst[idx] + lim.global_burst_secs) - now;
                if w > wait {
                    wait = w;
                    scope = RateScope::GlobalBurst;
                }
            }
        }

        let mut all_a = self.accts.get(tag).cloned().unwrap_or_default();
        for r in &self.reserved {
            if r.tag == tag && r.at <= now + 0.001 {
                all_a.push(r.at);
            }
        }
        if all_a.is_empty() {
            return (wait.max(0.0), scope);
        }
        all_a.sort_by(f64::total_cmp);

        if lim.acct_min_gap_secs > 0.0 {
            if let Some(&last) = all_a.last() {
                if now - last < lim.acct_min_gap_secs {
                    let w = (last + lim.acct_min_gap_secs) - now;
                    if w > wait {
                        wait = w;
                        scope = RateScope::AccountGap;
                    }
                }
            }
        }

        if lim.acct_window_secs > 0.0 && lim.acct_window_max > 0 {
            let recent: Vec<f64> = all_a.iter().copied().filter(|&t| now - t < lim.acct_window_secs).collect();
            if recent.len() >= lim.acct_window_max {
                let idx = recent.len() - lim.acct_window_max;
                let w = (recent[idx] + lim.acct_window_secs) - now;
                if w > wait {
                    wait = w;
                    scope = RateScope::AccountWindow;
                }
            }
        }

        (wait.max(0.0), scope)
    }
}

struct FileGuard(std::fs::File);

impl FileGuard {
    fn acquire(root: &str) -> Option<Self> {
        let _ = fs::makedirs_mode(root, 0o700);
        let p = path::join(root, LOCK_FILE);
        let f = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(p).ok()?;
        flock(&f, libc::LOCK_EX).then_some(Self(f))
    }
}

impl Drop for FileGuard {
    fn drop(&mut self) {
        let _ = flock(&self.0, libc::LOCK_UN);
    }
}

/// 统计指定账号目录下当前仍然存活的 `cli-<pid>.json` 会话数（排除 `exclude_pid`）
pub fn count_live_marks_at(acct_dir: &str, tool_name: &str, aid: &str, exclude_pid: Option<i64>) -> usize {
    let Ok(names) = fs::listdir_sorted(acct_dir) else {
        return 0;
    };
    let mut entries: Vec<(i64, Dict)> = Vec::new();
    for n in names {
        let Some(p) = cli_mark_pid(&n) else { continue };
        if exclude_pid == Some(p) {
            continue;
        }
        let Some(j) = load_quiet(&path::join(acct_dir, &n)).and_then(|v| v.as_dict()) else {
            continue;
        };
        if run_mark(&j, tool_name, aid, p) && j.get("started").is_some_and(|s| s.is_int()) {
            match entries.iter_mut().find(|(x, _)| *x == p) {
                Some(slot) => slot.1 = j,
                None => entries.push((p, j)),
            }
        }
    }
    if entries.is_empty() {
        return 0;
    }
    let pids: Vec<i64> = entries.iter().map(|(p, _)| *p).collect();
    let starts = proc_starts(&pids);
    entries
        .into_iter()
        .filter(|(p, j)| j.get("started").and_then(|s| s.as_int()).is_some_and(|st| cli_alive(*p, st, &starts)))
        .count()
}

pub enum AcquireMode<'a> {
    /// 只读预检（`session-check`）：不睡、不写文件，超过并发上限或等待超过 `smooth_wait_max` 才提前拦下
    CheckOnly,
    /// 无头宿主拉起前按 `sid` 预占名额
    ReserveSid(&'a str),
    /// 终端或无头内层 `cca` 正式登记（可带已预占的 `sid`），通过后在锁内执行 `on_admit` 写 `cli-<pid>.json`
    CommitNow { sid: Option<&'a str>, exclude_pid: Option<i64> },
}

/// 在 `limit_root` 的文件锁保护下执行并发上限与双层滑动窗口判定（支持 `<= smooth_wait_max` 平滑等待后复查）
pub fn acquire_at<F>(
    limit_root: &str,
    acct_dir: &str,
    tool_name: &str,
    aid: &str,
    lim: &SessionLimits,
    mode: AcquireMode<'_>,
    on_admit: F,
) -> Result<(), SessionBlock>
where
    F: FnOnce(),
{
    let tag = hash::sha256_hex(format!("cca-session-limit/v1\0{tool_name}\0{aid}").as_bytes())[..16].to_string();
    let state_file = path::join(limit_root, STATE_FILE);
    let remote_dir = path::join(limit_root, "remote");

    if matches!(mode, AcquireMode::CheckOnly) {
        let now = monotonic();
        let mut state = WindowState::load(&state_file);
        state.prune(now, lim, Some(&remote_dir));
        let live = count_live_marks_at(acct_dir, tool_name, aid, None);
        let pending = state.reserved.iter().filter(|r| r.tag == tag).count();
        let active = live + pending;
        if lim.max_per_account > 0 && active >= lim.max_per_account {
            return Err(SessionBlock::AccountFull { count: active, max: lim.max_per_account });
        }
        let (wait, scope) = state.wait_detail(&tag, now, lim);
        if wait > lim.smooth_wait_max {
            return Err(SessionBlock::RateLimited { scope, wait_secs: wait });
        }
        on_admit();
        return Ok(());
    }

    let (want_sid, exclude_pid) = match mode {
        AcquireMode::CommitNow { sid, exclude_pid } => (sid.filter(|s| !s.is_empty()), exclude_pid),
        AcquireMode::ReserveSid(_) | AcquireMode::CheckOnly => (None, None),
    };

    let start_mono = monotonic();
    loop {
        let guard = FileGuard::acquire(limit_root);
        let now = monotonic();
        let mut state = WindowState::load(&state_file);
        let pruned = state.prune(now, lim, Some(&remote_dir));

        let matched_res = want_sid.and_then(|s| state.reserved.iter().position(|r| r.sid == s && r.tag == tag));
        let live = count_live_marks_at(acct_dir, tool_name, aid, exclude_pid);
        let other_reserved = state.reserved.iter().enumerate().filter(|(idx, r)| r.tag == tag && Some(*idx) != matched_res).count();
        let active = live + other_reserved;
        if lim.max_per_account > 0 && active >= lim.max_per_account {
            if pruned && guard.is_some() {
                state.save(&state_file);
            }
            return Err(SessionBlock::AccountFull { count: active, max: lim.max_per_account });
        }

        if let Some(idx) = matched_res {
            let r = state.reserved.remove(idx);
            state.commit_at(&r.tag, r.at);
            on_admit();
            if guard.is_some() {
                state.save(&state_file);
            }
            return Ok(());
        }

        let (wait, scope) = state.wait_detail(&tag, now, lim);
        if wait <= 0.0 {
            match mode {
                AcquireMode::ReserveSid(s) => {
                    state.reserved.push(Reservation { sid: s.to_string(), tag: tag.clone(), at: now, spawned: false });
                }
                AcquireMode::CommitNow { .. } => {
                    state.commit_at(&tag, now);
                }
                AcquireMode::CheckOnly => {}
            }
            on_admit();
            if guard.is_some() {
                state.save(&state_file);
            }
            return Ok(());
        }

        let elapsed = (now - start_mono).max(0.0);
        if lim.smooth_wait_max > 0.0 && elapsed + wait <= lim.smooth_wait_max + 0.05 {
            if pruned && guard.is_some() {
                state.save(&state_file);
            }
            let budget = (lim.smooth_wait_max + 0.05 - elapsed).max(0.01);
            let sleep_for = (wait + 0.02).min(budget);
            drop(guard);
            sleep(sleep_for);
            continue;
        }

        if pruned && guard.is_some() {
            state.save(&state_file);
        }
        return Err(SessionBlock::RateLimited { scope, wait_secs: wait });
    }
}

/// 标记无头会话宿主已就绪（若内层未消费该预占且宿主随后退出，`prune` 会立即释放其并发槽位并记入时间窗口）
pub fn confirm_at(limit_root: &str, sid: &str) {
    if sid.is_empty() {
        return;
    }
    let Some(_guard) = FileGuard::acquire(limit_root) else {
        return;
    };
    let state_file = path::join(limit_root, STATE_FILE);
    let mut state = WindowState::load(&state_file);
    let mut changed = false;
    for r in &mut state.reserved {
        if r.sid == sid && !r.spawned {
            r.spawned = true;
            changed = true;
        }
    }
    if changed {
        state.save(&state_file);
    }
}

/// 回滚无头会话预占（拉起失败时调用，不占新建窗口配额）
pub fn cancel_at(limit_root: &str, sid: &str) {
    if sid.is_empty() {
        return;
    }
    let Some(_guard) = FileGuard::acquire(limit_root) else {
        return;
    };
    let state_file = path::join(limit_root, STATE_FILE);
    let mut state = WindowState::load(&state_file);
    let before = state.reserved.len();
    state.reserved.retain(|r| r.sid != sid);
    if state.reserved.len() != before {
        state.save(&state_file);
    }
}

/// 只读预检，返回结构化拦截原因与生效的配置
pub fn precheck_block(tool: &Tool, key: &str) -> Result<(), (SessionBlock, SessionLimits)> {
    let Some(lim) = SessionLimits::current() else {
        return Ok(());
    };
    if !is_limited_account(tool, key) {
        return Ok(());
    }
    let aid = acct_id(key, tool);
    let acct_dir = adir_of(tool, key);
    acquire_at(&CCA_HOME, &acct_dir, tool.name, &aid, &lim, AcquireMode::CheckOnly, || {}).map_err(|b| (b, lim))
}

/// 无头会话（远程启动、多账号协作队员）拉起前预占名额
pub fn reserve_headless(tool: &Tool, key: &str, sid: &str) -> Result<(), (SessionBlock, SessionLimits)> {
    let Some(lim) = SessionLimits::current() else {
        return Ok(());
    };
    if !is_limited_account(tool, key) {
        return Ok(());
    }
    let aid = acct_id(key, tool);
    let acct_dir = adir_of(tool, key);
    acquire_at(&CCA_HOME, &acct_dir, tool.name, &aid, &lim, AcquireMode::ReserveSid(sid), || {}).map_err(|b| (b, lim))
}

/// 无头会话宿主拉起就绪后标记（宿主提前退出时可立即释放并发槽位）
pub fn confirm_headless(sid: &str) {
    if SessionLimits::current().is_none() {
        return;
    }
    confirm_at(&CCA_HOME, sid);
}

/// 无头会话拉起失败时回滚预占
pub fn cancel_headless(sid: &str) {
    if SessionLimits::current().is_none() {
        return;
    }
    cancel_at(&CCA_HOME, sid);
}

/// _gui state 的 config.session_limits（PROTOCOL 2.2）、手机上那台电脑的一栏（remote/status.rs 的 host_of）：每一项现在的、默认的、
/// 能设的最大的（最小是 0：不限）、选择栏里给的几个；按时间窗口算的那几项另有窗口多长（`window`，秒）
pub fn doc(c: &Dict) -> Dict {
    let d = Dict::new();
    let lim = SessionLimits::default();
    for k in &KNOBS {
        let choices: Vec<V> = k.choices.iter().map(|n| V::Int(*n)).collect();
        let one = dict! { "value" => knob_in(c, k), "default" => k.default, "max" => k.max, "choices" => V::List(List::from_vec(choices)) };
        if let Some(w) = window(k, &lim) {
            one.set("window", w.round() as i64);
        }
        d.set(k.key, one);
    }
    d
}

/// 一项设成 v 是什么样（终端里列的、改完说的那一句）
fn describe(k: &Knob, v: i64) -> String {
    let w = window(k, &SessionLimits::default()).map(fmt_secs).unwrap_or_default();
    match (k.key, v) {
        ("max", 0) => "单账号同时运行的会话不限个数".into(),
        ("max", n) => format!("单账号同时运行的会话最多 {n} 个"),
        ("gap", 0) => "同一账号两次启动会话不用隔".into(),
        ("gap", n) => format!("同一账号两次启动会话至少隔 {n} 秒"),
        ("acct", 0) => format!("单账号 {w} 秒内启动的会话不限个数"),
        ("acct", n) => format!("单账号 {w} 秒内最多启动 {n} 个会话"),
        (_, 0) => format!("所有官方账号 {w} 秒内启动的会话不限个数"),
        (_, n) => format!("所有官方账号 {w} 秒内最多启动 {n} 个会话"),
    }
}

/// 认得的写法：0～max 的整数（0 是不限），off、不限 也是 0，default 是默认的
fn parse_value(k: &Knob, s: &str) -> Option<i64> {
    match s {
        "default" => return Some(k.default),
        "off" | "不限" => return Some(0),
        _ => {}
    }
    if s.is_empty() || s.len() > 3 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<i64>().ok().filter(|n| (0..=k.max).contains(n))
}

/// `session-limits status|default|项 值`（bash 的 `cca session-limits`）。status：列出每一项现在是多少、怎么改。default：全部改回默认的；
/// 项 值：改这一项（值是 default 时改回默认的）。改 config.json（拿着锁读了再写整份；默认的不写，全是默认的就去掉这一项），手机上那台
/// 电脑的一栏跟着变，打印改完的那一句；本来就是的只说一句。不认得的：打印能设哪些，退出码 3
pub fn cmd_session_limits(args: &[String]) -> R<()> {
    arity("session-limits", args, 1, 2)?;
    if args.len() == 1 && args[0] == "status" {
        let c = load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default();
        out!("官方账号的会话限制（第三方 API 账号不限；以后启动的会话照它算，开着的不受影响）：");
        for k in &KNOBS {
            let v = knob_in(&c, k);
            let tail = if v == k.default { "（默认）" } else { "" };
            out!("  {:<7} {}{tail}", k.key, describe(k, v));
        }
        out!("改：cca session-limits 项 数（0 是不限），改回默认：cca session-limits 项 default，全部改回默认：cca session-limits default");
        return Ok(());
    }
    let want: Option<Vec<(&Knob, i64)>> = match args {
        [all] if all == "default" => Some(KNOBS.iter().map(|k| (k, k.default)).collect()),
        [key, val] => knob(key).and_then(|k| Some(vec![(k, parse_value(k, val)?)])),
        _ => None,
    };
    let Some(want) = want else {
        let items: Vec<String> = KNOBS.iter().map(|k| format!("{}（0～{}）", k.key, k.max)).collect();
        out!("项是 {}，数是整数，0 是不限；改回默认用 default", items.join("、"));
        return exit(3);
    };
    let changed: Vec<(&Knob, i64)> = {
        let _lock = Lock::acquire()?;
        let c = cfg_load()?;
        let all = c.dict(CFG_KEY).unwrap_or_default();
        let mut changed = Vec::new();
        for (k, v) in &want {
            if knob_in(&c, k) != *v {
                changed.push((*k, *v));
            }
            if *v == k.default {
                all.pop(k.key);
            } else {
                all.set(k.key, *v);
            }
        }
        if all.is_empty() {
            c.pop(CFG_KEY);
        } else {
            c.set(CFG_KEY, V::Dict(all));
        }
        cfg_save(&c)?;
        changed
    };
    if changed.is_empty() {
        match want.as_slice() {
            [(k, v)] => out!("本来就是：{}", describe(k, *v)),
            _ => out!("本来就都是默认的"),
        }
        return Ok(());
    }
    crate::cmd::remote::status_kick(); // 手机上那台电脑的一栏跟着变（remote/status.rs）
    let said: Vec<String> = changed.iter().map(|(k, v)| describe(k, *v)).collect();
    let head = match want.as_slice() {
        [(k, v)] if *v == k.default => "已改回默认",
        [_] => "已改好",
        _ => "已全部改回默认",
    };
    out!("{head}：{}", said.join("；"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knobs_from_settings() {
        assert_eq!(
            SessionLimits::from_cfg(&Dict::new()),
            SessionLimits::default(),
            "KNOBS 的默认和 SessionLimits::default 是同几个数"
        );
        for k in &KNOBS {
            assert!(k.choices.contains(&k.default) && k.choices.contains(&0), "{}：选项里有默认的和不限", k.key);
            assert!(k.choices.iter().all(|n| (0..=k.max).contains(n)) && k.choices.windows(2).all(|w| w[0] < w[1]), "{}", k.key);
        }
        let c = |v: V| dict! { "session_limits" => v };
        let set = c(V::Dict(dict! { "max" => 0, "gap" => 5, "acct" => 7, "burst" => V::from("9"), "global" => 1000 }));
        let lim = SessionLimits::from_cfg(&set);
        assert_eq!((lim.max_per_account, lim.acct_min_gap_secs, lim.acct_window_max), (0, 5.0, 7));
        assert_eq!((lim.global_burst_max, lim.global_window_max), (4, 12), "不像样的（字符串、超出范围）照默认");
        assert_eq!(SessionLimits::from_cfg(&c(V::from("x"))), SessionLimits::default());
        assert_eq!(SessionLimits::current(), Some(SessionLimits::default()), "单元测试里不读真的 config.json");
        let tuned = SessionLimits::apply_spec(lim, Some("gap=1")).unwrap();
        assert_eq!((tuned.max_per_account, tuned.acct_min_gap_secs), (0, 1.0), "测试的写法在设置上面再改");
        assert_eq!(SessionLimits::parse_spec(Some("max=0")).unwrap().max_per_account, 0, "0 是不限");

        let d = doc(&set);
        let one = |k: &str| d.dict(k).unwrap();
        let keys: Vec<String> = d.keys().iter().map(|k| k.to_string()).collect();
        assert_eq!(keys, ["max", "gap", "acct", "burst", "global"], "照 KNOBS 的先后");
        assert_eq!(one("max").get("value").and_then(|v| v.as_int()), Some(0));
        assert_eq!(one("burst").get("value").and_then(|v| v.as_int()), Some(4));
        assert_eq!(one("global").get("default").and_then(|v| v.as_int()), Some(12));
        assert_eq!(one("burst").get("window").and_then(|v| v.as_int()), Some(10));
        assert_eq!(one("acct").get("window").and_then(|v| v.as_int()), Some(60));
        assert!(one("max").get("window").is_none() && one("gap").get("window").is_none());

        let mx = knob("max").unwrap();
        assert_eq!(parse_value(mx, "5"), Some(5));
        assert_eq!(parse_value(mx, "default"), Some(10));
        assert_eq!(parse_value(mx, "off"), Some(0));
        assert_eq!(parse_value(mx, "不限"), Some(0));
        for bad in ["", "-1", "100", "1.5", "５", "1000", "x"] {
            assert_eq!(parse_value(mx, bad), None, "{bad}");
        }
        assert!(knob("smooth").is_none(), "平滑等待、窗口长短不能调");
        assert_eq!(describe(mx, 0), "单账号同时运行的会话不限个数");
        assert_eq!(describe(knob("burst").unwrap(), 6), "所有官方账号 10 秒内最多启动 6 个会话");
    }

    #[test]
    fn block_messages_name_the_limit_hit() {
        let lim = SessionLimits::default();
        let rate = |scope| SessionBlock::RateLimited { scope, wait_secs: 2.2 }.message("me@example.com", &lim);
        assert!(
            rate(RateScope::AccountGap).contains("同一账号两次至少隔 3 秒")
                && rate(RateScope::AccountGap).ends_with("请等 3 秒后再试")
        );
        assert!(rate(RateScope::AccountWindow).contains("单账号 60 秒内最多 3 个"));
        assert!(rate(RateScope::GlobalBurst).contains("所有官方账号 10 秒内最多 4 个"));
        assert!(rate(RateScope::GlobalWindow).contains("所有官方账号 60 秒内最多 12 个"));
        let full = SessionBlock::AccountFull { count: 10, max: 10 }.message("me@example.com", &lim);
        assert!(full.contains("已有 10 个在运行的会话（单账号上限 10 个）"), "{full}");
    }

    #[test]
    fn zero_max_means_no_cap() {
        let root = std::env::temp_dir().join(format!("cca-sesslim-cap0-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let acct = root.join("acct");
        std::fs::create_dir_all(&acct).unwrap();
        let (root, acct) = (root.to_str().unwrap().to_string(), acct.to_str().unwrap().to_string());
        let lim = SessionLimits {
            max_per_account: 0,
            ..SessionLimits::parse_spec(Some("gap=0,acct_win=0:0,burst=0:0,global_win=0:0,smooth=0")).unwrap()
        };
        for i in 0..3 {
            let sid = format!("sid{i}");
            assert!(acquire_at(&root, &acct, "claude", "a1", &lim, AcquireMode::ReserveSid(&sid), || {}).is_ok(), "第 {i} 个");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn default_limits_and_test_spec_parsing() {
        let def = SessionLimits::parse_spec(None).unwrap();
        assert_eq!(def.max_per_account, 10);
        assert_eq!((def.acct_window_secs, def.acct_window_max, def.acct_min_gap_secs), (60.0, 3, 3.0));
        assert_eq!((def.global_burst_secs, def.global_burst_max), (10.0, 4));
        assert_eq!((def.global_window_secs, def.global_window_max), (60.0, 12));
        assert_eq!(def.smooth_wait_max, 3.5);

        assert!(SessionLimits::parse_spec(Some("off")).is_none());
        assert!(SessionLimits::parse_spec(Some("0")).is_none());

        let custom = SessionLimits::parse_spec(Some("max=2,gap=1.5,acct_win=30:2,burst=5:3,global_win=45:6,smooth=0.5")).unwrap();
        assert_eq!(custom.max_per_account, 2);
        assert_eq!(custom.acct_min_gap_secs, 1.5);
        assert_eq!((custom.acct_window_secs, custom.acct_window_max), (30.0, 2));
        assert_eq!((custom.global_burst_secs, custom.global_burst_max), (5.0, 3));
        assert_eq!((custom.global_window_secs, custom.global_window_max), (45.0, 6));
        assert_eq!(custom.smooth_wait_max, 0.5);
    }

    #[test]
    fn dual_sliding_window_enforces_account_and_global_limits() {
        let lim = SessionLimits::default();
        let mut st = WindowState::default();

        // 1. 单账号 3s 间隔与 60s 内最多 3 次
        assert_eq!(st.wait_detail("a1", 100.0, &lim).0, 0.0);
        st.commit_at("a1", 100.0);
        let (w_gap, sc_gap) = st.wait_detail("a1", 101.2, &lim);
        assert!((w_gap - 1.8).abs() < 1e-6 && sc_gap == RateScope::AccountGap);
        assert_eq!(st.wait_detail("a2", 101.2, &lim).0, 0.0, "另一个账号不受单账号间隔影响");

        st.commit_at("a1", 103.5);
        st.commit_at("a1", 107.0);
        // 110.5 时已满足 3s 间隔，但 60s 内已有 3 次（100.0, 103.5, 107.0），需等到 160.0
        let (w_aw, sc_aw) = st.wait_detail("a1", 110.5, &lim);
        assert!((w_aw - 49.5).abs() < 1e-6 && sc_aw == RateScope::AccountWindow);
        assert_eq!(st.wait_detail("a1", 160.1, &lim).0, 0.0, "滑出 60s 窗口后恢复");

        // 2. 全局 10s 突发上限 4 个
        let mut st_b = WindowState::default();
        for (i, tag) in ["b1", "b2", "b3", "b4"].iter().enumerate() {
            let t = 200.0 + (i as f64) * 0.2;
            assert_eq!(st_b.wait_detail(tag, t, &lim).0, 0.0);
            st_b.commit_at(tag, t);
        }
        let (w_gb, sc_gb) = st_b.wait_detail("b5", 201.0, &lim);
        assert!((w_gb - 9.0).abs() < 1e-6 && sc_gb == RateScope::GlobalBurst);
        assert_eq!(st_b.wait_detail("b5", 210.1, &lim).0, 0.0);

        // 3. 全局 60s 窗口上限 12 个（每 4s 起一个不同账号，避开 10s 突发）
        let mut st_g = WindowState::default();
        for i in 0..12 {
            let t = 300.0 + (i as f64) * 4.0; // 300..344
            let tag = format!("g{i}");
            assert_eq!(st_g.wait_detail(&tag, t, &lim).0, 0.0);
            st_g.commit_at(&tag, t);
        }
        let (w_gw, sc_gw) = st_g.wait_detail("g12", 348.0, &lim);
        assert!((w_gw - 12.0).abs() < 1e-6 && sc_gw == RateScope::GlobalWindow);
        assert_eq!(st_g.wait_detail("g12", 360.1, &lim).0, 0.0);
    }

    #[test]
    fn two_phase_headless_reservation_commits_or_rolls_back_and_enforces_cap() {
        let root = std::env::temp_dir().join(format!("cca-sesslim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lim_dir = root.join("cca");
        let acct_dir = lim_dir.join("accounts").join("alice-123456");
        std::fs::create_dir_all(&acct_dir).unwrap();
        let (lim_s, acct_s) = (lim_dir.to_str().unwrap(), acct_dir.to_str().unwrap());

        let lim = SessionLimits {
            max_per_account: 2,
            acct_window_secs: 60.0,
            acct_window_max: 2,
            acct_min_gap_secs: 0.25,
            global_window_secs: 60.0,
            global_window_max: 12,
            global_burst_secs: 10.0,
            global_burst_max: 4,
            smooth_wait_max: 0.4,
            reserve_ttl_secs: 20.0,
        };

        let me = i64::from(std::process::id());
        let started = proc_starts(&[me]).get(&me).copied().expect("问得到当前测试进程启动时间");
        let write_mark = |pid: i64| {
            let j = dict! {
                "v" => 1, "tool" => "claude", "id" => "alice-123456",
                "pid" => pid, "started" => started, "since" => 1.0
            };
            save_json(&path::join(acct_s, &format!("cli-{pid}.json")), &V::Dict(j), Some(0o600), true).unwrap();
        };

        // 预占 sid1 但模拟拉起失败回滚：不应消耗 60s 内仅有的 2 个名额，也不应触发 0.25s 间隔
        let sid1 = "11111111111111111111111111111111";
        acquire_at(lim_s, acct_s, "claude", "alice-123456", &lim, AcquireMode::ReserveSid(sid1), || {}).unwrap();
        cancel_at(lim_s, sid1);

        // 预占 sid2 成功，紧接着内层 cca 调用 CommitNow(Some(sid2))：消费预占并写 cli-<me>.json，不触发自身间隔
        let sid2 = "22222222222222222222222222222222";
        acquire_at(lim_s, acct_s, "claude", "alice-123456", &lim, AcquireMode::ReserveSid(sid2), || {}).unwrap();
        acquire_at(
            lim_s,
            acct_s,
            "claude",
            "alice-123456",
            &lim,
            AcquireMode::CommitNow { sid: Some(sid2), exclude_pid: Some(me) },
            || write_mark(me),
        )
        .unwrap();

        // 紧接着再起第 2 个（预占 sid3）：差 0.25s 间隔，在 smooth_wait_max=0.4s 内自动平滑等待放行
        let sid3 = "33333333333333333333333333333333";
        let t0 = monotonic();
        acquire_at(lim_s, acct_s, "claude", "alice-123456", &lim, AcquireMode::ReserveSid(sid3), || {}).unwrap();
        assert!(monotonic() - t0 >= 0.2, "触发平滑等待后通过");

        // 此时已有 1 个存活的 cli-<me>.json + 1 个未落地的预占 sid3 = 2 个，达到 max_per_account=2，再起第 3 个应报 AccountFull
        let err = acquire_at(lim_s, acct_s, "claude", "alice-123456", &lim, AcquireMode::CheckOnly, || {}).unwrap_err();
        assert_eq!(err, SessionBlock::AccountFull { count: 2, max: 2 });

        // 回滚 sid3 后并发腾出 1 槽，但 60s 内已有 1 次成功，再试一次消耗第 2 次窗口配额，第 3 次因窗口需等 ~60s > smooth(0.4s) 立即回 RateLimited
        cancel_at(lim_s, sid3);
        sleep(0.26);
        let sid4 = "44444444444444444444444444444444";
        acquire_at(lim_s, acct_s, "claude", "alice-123456", &lim, AcquireMode::ReserveSid(sid4), || {}).unwrap();
        // 清理 cli-<me>.json 让并发数 < 2，单独测 60s 窗口拦截
        std::fs::remove_file(acct_dir.join(format!("cli-{me}.json"))).unwrap();
        let rate_err = acquire_at(
            lim_s,
            acct_s,
            "claude",
            "alice-123456",
            &lim,
            AcquireMode::CommitNow { sid: None, exclude_pid: None },
            || {},
        )
        .unwrap_err();
        assert!(matches!(rate_err, SessionBlock::RateLimited { scope: RateScope::AccountWindow, .. }), "{rate_err:?}");

        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn api_account_exempt_in_table() {
        let claude = crate::core::tool::claude();
        let tab = dict! {
            "alice@example.com" => "US-A",
            "kimi" => dict! { "base_url" => "https://api.example.com", "model" => "m1", "node" => "", "id" => "kimi" }
        };
        assert!(is_limited_in_table(&tab, claude, "alice@example.com"));
        assert!(!is_limited_in_table(&tab, claude, "kimi"));
    }
}
