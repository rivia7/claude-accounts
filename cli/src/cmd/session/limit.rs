//! 官方账号的会话并发与新建频率限制：
//! - 分两组（`Who`），各照各的数、各算各的：Claude 的账号一组，ChatGPT、Gemini 的账号一组。Claude 的默认比另一组严（维护者 2026-12-25 要的）；
//!   下面写的是 Claude 默认的，括号里是 ChatGPT、Gemini 的
//! - 单账号同时存活会话上限：5 个（10 个），按账号目录里存活的 `cli-<pid>.json` 合并未落地的无头预占计数；满额拒绝新开，不杀已有会话
//! - 双层滑动时间窗口新建限流：
//!   - 单账号：两次新建间隔 >= 5 秒（3 秒），60 秒内最多 2 个（3 个）
//!   - 这一组的所有官方账号：10 秒突发最多 2 个（4 个），60 秒内最多 6 个（12 个）
//! - 平滑等待：触碰新建频率窗口但所需等待不超过默认的间隔再加半秒（5.5 秒，另一组 3.5 秒）时自动等待后放行，超过才拒绝并提示剩余等待秒数
//! - 并行评审的进程（`CCA_REVIEWER`）没人等着：碰到新建频率的限制就排队，最多等 `REVIEWER_WAIT` 秒，不因为它没评成
//! - 适用范围：Claude Code、Codex、Antigravity 三种工具的官方账号（第三方 API 账号不限）
//! - 能调（`KNOBS`：每组五项，单账号同时运行几个、两次至少隔几秒、单账号和这一组所有账号新建的频率，0 是不限）：`cca session-limits`、Mac App 的设置、
//!   手机的远程管理改 config.json 的 `session_limits`（默认的不写），以后启动的会话照新的算（已经开着的不受影响）
//! - 无头会话两阶段预占（远程启动、多账号协作队员）：宿主拉起前按 `sid` 预占名额，拉起失败立即回滚，内层 `cca` 的 `session-open --sid`
//!   消费预占并写 `cli-<pid>.json`，不重复扣减窗口、不触发自身的间隔。

use super::{cli_alive, cli_mark_pid, proc_starts, run_mark};
use crate::cmd::arity;
use crate::cmd::presence::flock;
use crate::cmd::remote::local as remote_local;
use crate::core::base::{Lock, CCA_HOME, CFG};
use crate::core::ctx::cfg_save;
use crate::core::model::{acct_id, cfg_load, is_api, name_of, table_quiet};
use crate::core::tool::{tools, Kind, Tool};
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

/// 照哪一组的限制：Claude 的账号一组，ChatGPT、Gemini 的账号一组。各设各的，这一组所有账号加起来的那两项也各算各的
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Claude,
    Others,
}

impl Who {
    /// 这种工具的账号在哪一组
    pub fn of(tool: &Tool) -> Self {
        match tool.kind {
            Kind::Claude => Self::Claude,
            Kind::Codex | Kind::Agy => Self::Others,
        }
    }

    /// 给人看的叫法（说账号写模型的名字）：「Claude」「ChatGPT、Gemini」
    fn label(self) -> String {
        let names: Vec<&str> = tools().iter().filter(|t| Self::of(t) == self).map(|t| t.label).collect();
        names.join("、")
    }
}

/// 限制的是什么：两组一样的五项
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// 单账号同时运行的会话最多几个
    Max,
    /// 同一账号两次启动至少隔几秒
    Gap,
    /// 单账号 `ACCT_WINDOW` 秒内最多启动几个
    Acct,
    /// 这一组的所有账号 `BURST_WINDOW` 秒内最多启动几个
    Burst,
    /// 这一组的所有账号 `GLOBAL_WINDOW` 秒内最多启动几个
    Global,
}

/// 时间窗口多长（秒）：不能调
const ACCT_WINDOW: f64 = 60.0;
const BURST_WINDOW: f64 = 10.0;
const GLOBAL_WINDOW: f64 = 60.0;

/// 并行评审的进程碰到新建频率的限制时最多等多久（秒）：比最长的窗口长，前面排着一两个也等得到。评审那头等它起来的时间另加上这么久
/// （review/agent.rs 的 `START_WAIT`）
pub const REVIEWER_WAIT: f64 = 90.0;

/// 用户能调的一项（`cca session-limits`、Mac App 的设置、手机的远程管理；config.json 的 `session_limits`：`{"claude_max": 3, …}`，默认的不写）。
/// 0 是不限（间隔是不用隔）
pub struct Knob {
    /// config.json、命令、`_gui state` 里的名字（Claude 的前面加 `claude_`）
    pub key: &'static str,
    pub who: Who,
    pub what: What,
    /// 没设时的
    pub default: i64,
    /// 能设的最大的（最小是 0）
    pub max: i64,
    /// App、手机的选择栏里给的几个（别的值在终端里设，App、手机照样显示）
    pub choices: &'static [i64],
}

const fn row(key: &'static str, who: Who, what: What, default: i64) -> Knob {
    let (max, choices): (i64, &'static [i64]) = match what {
        What::Max => (99, &[0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 30, 50]),
        What::Gap => (60, &[0, 1, 2, 3, 5, 10, 15, 30]),
        What::Acct => (99, &[0, 1, 2, 3, 4, 5, 6, 8, 10, 15, 20]),
        What::Burst => (99, &[0, 1, 2, 3, 4, 5, 6, 8, 10, 15, 20]),
        What::Global => (999, &[0, 2, 3, 4, 6, 8, 10, 12, 15, 20, 30, 50, 100]),
    };
    Knob { key, who, what, default, max, choices }
}

/// 能调的几项和默认的数，先后是终端、App、手机上列的先后。Claude 的每一项都比另一组严（测试核对）
pub const KNOBS: [Knob; 10] = [
    row("claude_max", Who::Claude, What::Max, 5),
    row("claude_gap", Who::Claude, What::Gap, 5),
    row("claude_acct", Who::Claude, What::Acct, 2),
    row("claude_burst", Who::Claude, What::Burst, 2),
    row("claude_global", Who::Claude, What::Global, 6),
    row("max", Who::Others, What::Max, 10),
    row("gap", Who::Others, What::Gap, 3),
    row("acct", Who::Others, What::Acct, 3),
    row("burst", Who::Others, What::Burst, 4),
    row("global", Who::Others, What::Global, 12),
];

/// config.json 里的这一项
const CFG_KEY: &str = "session_limits";

/// 名字是 key 的那一项
pub fn knob(key: &str) -> Option<&'static Knob> {
    KNOBS.iter().find(|k| k.key == key)
}

/// 这一组的这一项
fn knob_of(who: Who, what: What) -> &'static Knob {
    KNOBS.iter().find(|k| k.who == who && k.what == what).expect("两组都有这五项")
}

/// 设置里写着的（d 是 config.json 的 session_limits）：没写、不像样的（不是整数、不在 0～max）是 None
fn written(d: &Dict, k: &Knob) -> Option<i64> {
    d.get(k.key).and_then(|v| v.as_int()).filter(|n| (0..=k.max).contains(n))
}

/// 这一项现在的：没设的是默认的。4.1.18 及以前只有不带 `claude_` 的那五项、三种工具一起用：那时改过的 Claude 也照旧用它，到 `put` 把 Claude 的
/// 写下来为止
fn value_in(d: &Dict, k: &Knob) -> i64 {
    let shared = || if k.who == Who::Claude { written(d, knob_of(Who::Others, k.what)) } else { None };
    written(d, k).or_else(shared).unwrap_or(k.default)
}

/// 设置里这一项（c 是整份 config.json）
pub fn knob_in(c: &Dict, k: &Knob) -> i64 {
    value_in(&c.dict(CFG_KEY).unwrap_or_default(), k)
}

/// 把这一项设成 v：默认的不写。ChatGPT、Gemini 的写着时 Claude 的同一项也总写着（默认的也写）：不写的话读起来是以前三种工具一起用的那一份
fn put(d: &Dict, k: &Knob, v: i64) {
    let (ck, ok) = (knob_of(Who::Claude, k.what), knob_of(Who::Others, k.what));
    let now = |x: &Knob| if x.key == k.key { v } else { value_in(d, x) };
    let (claude, others) = (now(ck), now(ok));
    let set = |x: &Knob, v: i64, keep: bool| {
        if keep {
            d.set(x.key, v);
        } else {
            d.pop(x.key);
        }
    };
    let tuned = others != ok.default;
    set(ok, others, tuned);
    set(ck, claude, tuned || claude != ck.default);
}

/// 按时间窗口算的那几项的窗口多长（秒）
fn window(what: What) -> Option<f64> {
    match what {
        What::Acct => Some(ACCT_WINDOW),
        What::Burst => Some(BURST_WINDOW),
        What::Global => Some(GLOBAL_WINDOW),
        What::Max | What::Gap => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SessionLimits {
    /// 哪一组的
    pub who: Who,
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

impl SessionLimits {
    /// 这一组生效的限制：config.json 的 `session_limits`（`KNOBS`，没设、不像样的照默认）；`CCA_SESSION_LIMIT` 只给测试用，在它上面再改
    /// （`off` 关掉，或逗号分隔覆盖单项，如 `max=2,gap=1,acct_win=60:2,smooth=0`；两组一样）。单元测试里不读这台机器上真的 config.json
    pub fn current(who: Who) -> Option<Self> {
        let base = if cfg!(test) {
            Self::usual(who)
        } else {
            Self::from_cfg(&load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default(), who)
        };
        let lim = Self::apply_spec(base, getenv("CCA_SESSION_LIMIT").as_deref())?;
        Some(if crate::cmd::review::is_reviewer() { lim.patient() } else { lim })
    }

    /// 没人等着的：多等一会儿（`REVIEWER_WAIT`），别的限制一样
    fn patient(self) -> Self {
        Self { smooth_wait_max: self.smooth_wait_max.max(REVIEWER_WAIT), ..self }
    }

    /// 测试里关掉了（`CCA_SESSION_LIMIT=off`）
    fn off() -> bool {
        Self::apply_spec(Self::usual(Who::Others), getenv("CCA_SESSION_LIMIT").as_deref()).is_none()
    }

    /// 这一组默认的
    pub fn usual(who: Who) -> Self {
        Self::from_cfg(&Dict::new(), who)
    }

    /// 设置里的（c 是整份 config.json）：没设的项照默认；时间窗口多长、平滑等待、预占多久不能调
    pub fn from_cfg(c: &Dict, who: Who) -> Self {
        let get = |what| knob_in(c, knob_of(who, what));
        Self {
            who,
            max_per_account: get(What::Max) as usize,
            acct_window_secs: ACCT_WINDOW,
            acct_window_max: get(What::Acct) as usize,
            acct_min_gap_secs: get(What::Gap) as f64,
            global_window_secs: GLOBAL_WINDOW,
            global_window_max: get(What::Global) as usize,
            global_burst_secs: BURST_WINDOW,
            global_burst_max: get(What::Burst) as usize,
            // 默认的间隔再加半秒：紧接着起第二个时等一下就起来，不用人再试一次
            smooth_wait_max: knob_of(who, What::Gap).default as f64 + 0.5,
            reserve_ttl_secs: 20.0,
        }
    }

    /// 测试的写法（`CCA_SESSION_LIMIT`），从默认的改起
    #[cfg(test)]
    pub fn parse_spec(who: Who, spec: Option<&str>) -> Option<Self> {
        Self::apply_spec(Self::usual(who), spec)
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
                        "短时间内启动的会话太多（所有 {} 官方账号 {} 秒内最多 {} 个）",
                        lim.who.label(),
                        fmt_secs(lim.global_burst_secs),
                        lim.global_burst_max
                    ),
                    RateScope::GlobalWindow => format!(
                        "短时间内启动的会话太多（所有 {} 官方账号 {} 秒内最多 {} 个）",
                        lim.who.label(),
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
    table_quiet(tool).is_none_or(|table| is_limited_in_table(&table, tool, key))
}

/// 无头会话（远程启动、多账号协作队员）的两阶段预占记录
#[derive(Clone, Debug, PartialEq)]
pub struct Reservation {
    pub sid: String,
    pub tag: String,
    pub who: Who,
    pub at: f64,
    pub spawned: bool,
}

/// 跨进程持久化的双层滑动时间窗口状态（`~/.cca/session-limit.json`）
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowState {
    /// ChatGPT、Gemini 的所有账号启动的（文件里叫 `global`：4.1.18 及以前 Claude 的也记在这里）
    pub others: Vec<f64>,
    /// Claude 的所有账号启动的
    pub claude: Vec<f64>,
    pub accts: BTreeMap<String, Vec<f64>>,
    pub reserved: Vec<Reservation>,
}

impl WindowState {
    /// 这一组的所有账号启动的
    fn all(&self, who: Who) -> &[f64] {
        match who {
            Who::Claude => &self.claude,
            Who::Others => &self.others,
        }
    }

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
        let (others, claude) = (nums(d.list("global")), nums(d.list("claude")));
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
                let yes = |k: &str| rd.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
                let who = if yes("claude") { Who::Claude } else { Who::Others };
                reserved.push(Reservation { sid: sid.to_string(), tag: tag.to_string(), who, at, spawned: yes("spawned") });
            }
        }
        Self { others, claude, accts, reserved }
    }

    pub fn save(&self, file: &str) {
        let nums = |v: &[f64]| List::from_vec(v.iter().map(|&t| V::Float(t)).collect());
        let accts = Dict::new();
        for (k, v) in &self.accts {
            if !v.is_empty() {
                accts.set(k.as_str(), nums(v));
            }
        }
        let res = List::new();
        for r in &self.reserved {
            let one = dict! { "sid" => r.sid.as_str(), "tag" => r.tag.as_str(), "at" => r.at, "spawned" => r.spawned };
            if r.who == Who::Claude {
                one.set("claude", true);
            }
            res.push(one);
        }
        let doc =
            dict! { "v" => 1, "global" => nums(&self.others), "claude" => nums(&self.claude), "accts" => accts, "reserved" => res };
        let _ = save_json(file, &V::Dict(doc), Some(0o600), true);
    }

    /// 清理超出时间窗口的旧记录与重启前的单调时钟残留；已拉起但宿主已经退出的无头预占（或自然到期的预占）转入正式时间窗口并释放并发槽位
    pub fn prune(&mut self, now: f64, lim: &SessionLimits, remote_dir: Option<&str>) -> bool {
        let sizes = |s: &Self| (s.others.len(), s.claude.len(), s.accts.len(), s.reserved.len());
        let before = sizes(self);
        let g_keep = lim.global_window_secs.max(lim.global_burst_secs);
        let a_keep = lim.acct_window_secs.max(lim.acct_min_gap_secs);
        let r_keep = lim.reserve_ttl_secs.max(1.0);
        let valid = |t: f64, keep: f64| t.is_finite() && t <= now + 0.001 && (keep <= 0.0 || now - t < keep);

        let mut finished_commits: Vec<(String, Who, f64)> = Vec::new();
        self.reserved.retain(|r| {
            if !r.at.is_finite() || r.at > now + 0.001 {
                return false;
            }
            if r.spawned {
                if let Some(rd) = remote_dir {
                    let sock = format!("{}.sock", remote_local::short(&r.sid));
                    if matches!(remote_local::ask_status(rd, &sock), remote_local::Asked::Gone) {
                        finished_commits.push((r.tag.clone(), r.who, r.at));
                        return false;
                    }
                }
            }
            if now - r.at < r_keep {
                true
            } else {
                finished_commits.push((r.tag.clone(), r.who, r.at));
                false
            }
        });
        for (tag, who, at) in finished_commits {
            self.commit_at(&tag, who, at);
        }

        for all in [&mut self.others, &mut self.claude] {
            if g_keep > 0.0 {
                all.retain(|&t| valid(t, g_keep));
            } else {
                all.clear();
            }
            all.sort_by(f64::total_cmp);
        }

        if a_keep > 0.0 {
            for vec in self.accts.values_mut() {
                vec.retain(|&t| valid(t, a_keep));
                vec.sort_by(f64::total_cmp);
            }
            self.accts.retain(|_, v| !v.is_empty());
        } else {
            self.accts.clear();
        }

        before != sizes(self)
    }

    pub fn commit_at(&mut self, tag: &str, who: Who, at: f64) {
        let all = match who {
            Who::Claude => &mut self.claude,
            Who::Others => &mut self.others,
        };
        for q in [all, self.accts.entry(tag.to_string()).or_default()] {
            q.insert(q.partition_point(|&x| x <= at), at);
        }
    }

    /// 计算当前新建一个 `tag` 账号（`lim.who` 那一组的）的会话还需等待多少秒（0.0 表示立即放行）以及命中的限制维度
    pub fn wait_detail(&self, tag: &str, now: f64, lim: &SessionLimits) -> (f64, RateScope) {
        let mut all_g = self.all(lim.who).to_vec();
        for r in &self.reserved {
            if r.who == lim.who && r.at <= now + 0.001 {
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
            state.commit_at(&r.tag, r.who, r.at);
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
                    state.reserved.push(Reservation {
                        sid: s.to_string(),
                        tag: tag.clone(),
                        who: lim.who,
                        at: now,
                        spawned: false,
                    });
                }
                AcquireMode::CommitNow { .. } => {
                    state.commit_at(&tag, lim.who, now);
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
    let Some(lim) = SessionLimits::current(Who::of(tool)) else {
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
    let Some(lim) = SessionLimits::current(Who::of(tool)) else {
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
    if SessionLimits::off() {
        return;
    }
    confirm_at(&CCA_HOME, sid);
}

/// 无头会话拉起失败时回滚预占
pub fn cancel_headless(sid: &str) {
    if SessionLimits::off() {
        return;
    }
    cancel_at(&CCA_HOME, sid);
}

/// _gui state 的 config.session_limits（PROTOCOL 2.2）、手机上那台电脑的一栏（remote/status.rs 的 host_of）：每一项现在的、默认的、
/// 能设的最大的（最小是 0：不限）、选择栏里给的几个；按时间窗口算的那几项另有窗口多长（`window`，秒）
pub fn doc(c: &Dict) -> Dict {
    let d = Dict::new();
    for k in &KNOBS {
        let choices: Vec<V> = k.choices.iter().map(|n| V::Int(*n)).collect();
        let one = dict! { "value" => knob_in(c, k), "default" => k.default, "max" => k.max, "choices" => V::List(List::from_vec(choices)) };
        if let Some(w) = window(k.what) {
            one.set("window", w.round() as i64);
        }
        d.set(k.key, one);
    }
    d
}

/// 一项设成 v 是什么样（终端里列的、改完说的那一句）
fn describe(k: &Knob, v: i64) -> String {
    let (who, w) = (k.who.label(), window(k.what).map(fmt_secs).unwrap_or_default());
    match (k.what, v) {
        (What::Max, 0) => format!("{who} 单账号同时运行的会话不限个数"),
        (What::Max, n) => format!("{who} 单账号同时运行的会话最多 {n} 个"),
        (What::Gap, 0) => format!("{who} 同一账号两次启动会话不用隔"),
        (What::Gap, n) => format!("{who} 同一账号两次启动会话至少隔 {n} 秒"),
        (What::Acct, 0) => format!("{who} 单账号 {w} 秒内启动的会话不限个数"),
        (What::Acct, n) => format!("{who} 单账号 {w} 秒内最多启动 {n} 个会话"),
        (What::Burst | What::Global, 0) => format!("所有 {who} 官方账号 {w} 秒内启动的会话不限个数"),
        (What::Burst | What::Global, n) => format!("所有 {who} 官方账号 {w} 秒内最多启动 {n} 个会话"),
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
            out!("  {:<14} {}{tail}", k.key, describe(k, v));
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
        let items: Vec<String> =
            KNOBS.iter().filter(|k| k.who == Who::Others).map(|k| format!("{}（0～{}）", k.key, k.max)).collect();
        out!("项是 {}，Claude 的前面加 claude_（像 claude_max）；数是整数，0 是不限；改回默认用 default", items.join("、"));
        return exit(3);
    };
    let changed: Vec<(&Knob, i64)> = {
        let _lock = Lock::acquire()?;
        let c = cfg_load()?;
        let all = c.dict(CFG_KEY).unwrap_or_default();
        let mut changed = Vec::new();
        for (k, v) in &want {
            if value_in(&all, k) != *v {
                changed.push((*k, *v));
            }
            put(&all, k, *v);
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

    fn cfg(v: V) -> Dict {
        dict! { "session_limits" => v }
    }

    #[test]
    fn claude_is_stricter() {
        for k in &KNOBS {
            assert!(k.choices.contains(&k.default) && k.choices.contains(&0), "{}：选项里有默认的和不限", k.key);
            assert!(k.choices.iter().all(|n| (0..=k.max).contains(n)) && k.choices.windows(2).all(|w| w[0] < w[1]), "{}", k.key);
            let tighter = |n: &i64| if k.what == What::Gap { *n > k.default } else { (1..k.default).contains(n) };
            assert!(k.choices.iter().any(tighter), "{}：选项里有比默认更严的（只有 0 的话，往小里选就成了不限）", k.key);
            let twin = knob_of(Who::Others, k.what);
            if k.who == Who::Claude {
                assert_eq!(k.key, format!("claude_{}", twin.key));
                let strict = if k.what == What::Gap { k.default > twin.default } else { k.default < twin.default };
                assert!(strict && k.default > 0, "{}：Claude 默认的比 ChatGPT、Gemini 的严", k.key);
            }
        }
        for who in [Who::Claude, Who::Others] {
            let lim = SessionLimits::usual(who);
            assert!(lim.smooth_wait_max > lim.acct_min_gap_secs, "{who:?}：默认的间隔等一下就过去，不用人再试一次");
        }
        let groups: Vec<Who> = tools().iter().map(Who::of).collect();
        assert_eq!(groups, [Who::Claude, Who::Others, Who::Others]);
        assert_eq!((Who::Claude.label(), Who::Others.label()), ("Claude".to_string(), "ChatGPT、Gemini".to_string()));
    }

    #[test]
    fn knobs_from_settings() {
        let set = cfg(V::Dict(dict! {
            "max" => 0, "gap" => 5, "acct" => 7, "burst" => V::from("9"), "global" => 1000,
            "claude_max" => 3, "claude_gap" => 0, "claude_acct" => 100, "claude_burst" => 1, "claude_global" => V::from("x")
        }));
        let lim = SessionLimits::from_cfg(&set, Who::Others);
        assert_eq!((lim.max_per_account, lim.acct_min_gap_secs, lim.acct_window_max), (0, 5.0, 7));
        assert_eq!((lim.global_burst_max, lim.global_window_max), (4, 12), "不像样的（字符串、超出范围）照默认");
        let cl = SessionLimits::from_cfg(&set, Who::Claude);
        assert_eq!((cl.max_per_account, cl.acct_min_gap_secs, cl.global_burst_max), (3, 0.0, 1));
        assert_eq!((cl.acct_window_max, cl.global_window_max), (7, 6), "Claude 的不像样时和没写一样");
        for who in [Who::Claude, Who::Others] {
            assert_eq!(SessionLimits::from_cfg(&cfg(V::from("x")), who), SessionLimits::usual(who));
            assert_eq!(SessionLimits::current(who), Some(SessionLimits::usual(who)), "单元测试里不读真的 config.json");
        }
        let tuned = SessionLimits::apply_spec(lim, Some("gap=1")).unwrap();
        assert_eq!((tuned.max_per_account, tuned.acct_min_gap_secs), (0, 1.0), "测试的写法在设置上面再改");
        assert_eq!(SessionLimits::parse_spec(Who::Claude, Some("max=0")).unwrap().max_per_account, 0, "0 是不限");

        let d = doc(&set);
        let one = |k: &str| d.dict(k).unwrap();
        let keys: Vec<String> = d.keys().iter().map(|k| k.to_string()).collect();
        assert_eq!(keys, KNOBS.iter().map(|k| k.key).collect::<Vec<_>>(), "照 KNOBS 的先后");
        assert_eq!(one("max").get("value").and_then(|v| v.as_int()), Some(0));
        assert_eq!(one("burst").get("value").and_then(|v| v.as_int()), Some(4));
        assert_eq!(one("global").get("default").and_then(|v| v.as_int()), Some(12));
        assert_eq!(one("claude_max").get("value").and_then(|v| v.as_int()), Some(3));
        assert_eq!(one("claude_max").get("default").and_then(|v| v.as_int()), Some(5));
        assert_eq!(one("burst").get("window").and_then(|v| v.as_int()), Some(10));
        assert_eq!(one("claude_acct").get("window").and_then(|v| v.as_int()), Some(60));
        assert!(one("max").get("window").is_none() && one("claude_gap").get("window").is_none());

        let mx = knob("max").unwrap();
        assert_eq!(parse_value(mx, "5"), Some(5));
        assert_eq!(parse_value(mx, "default"), Some(10));
        assert_eq!(parse_value(knob("claude_max").unwrap(), "default"), Some(5));
        assert_eq!(parse_value(mx, "off"), Some(0));
        assert_eq!(parse_value(mx, "不限"), Some(0));
        for bad in ["", "-1", "100", "1.5", "５", "1000", "x"] {
            assert_eq!(parse_value(mx, bad), None, "{bad}");
        }
        assert!(knob("smooth").is_none() && knob("claude_").is_none(), "平滑等待、窗口长短不能调");
        assert_eq!(describe(mx, 0), "ChatGPT、Gemini 单账号同时运行的会话不限个数");
        assert_eq!(describe(knob("claude_max").unwrap(), 5), "Claude 单账号同时运行的会话最多 5 个");
        assert_eq!(describe(knob("claude_gap").unwrap(), 5), "Claude 同一账号两次启动会话至少隔 5 秒");
        assert_eq!(describe(knob("burst").unwrap(), 6), "所有 ChatGPT、Gemini 官方账号 10 秒内最多启动 6 个会话");
        assert_eq!(describe(knob("claude_global").unwrap(), 0), "所有 Claude 官方账号 60 秒内启动的会话不限个数");
    }

    /// 4.1.18 及以前三种工具一起用一份（不带 `claude_` 的那几项）：那时改过的 Claude 照旧用它；新的写法里两组各是各的
    #[test]
    fn settings_from_before_the_split() {
        let both = |d: &Dict, what| (value_in(d, knob_of(Who::Claude, what)), value_in(d, knob_of(Who::Others, what)));
        let text = |d: &Dict| crate::py::json::dumps(&V::Dict(d.clone()), crate::py::json::LINE);
        let set = |d: &Dict, key: &str, v: i64| {
            put(d, knob(key).unwrap(), v);
            text(d)
        };
        let d = dict! { "max" => 8, "gap" => 0 };
        assert_eq!((both(&d, What::Max), both(&d, What::Gap), both(&d, What::Acct)), ((8, 8), (0, 0), (2, 3)));

        // 改 ChatGPT、Gemini 的：Claude 的留着原来的，写下来
        assert_eq!(set(&d, "max", 12), r#"{"max": 12, "gap": 0, "claude_max": 8}"#);
        assert_eq!(set(&d, "gap", 3), r#"{"max": 12, "claude_max": 8, "claude_gap": 0}"#, "改回默认的不写，Claude 的照旧是 0");
        // Claude 的改回默认：另一组改过的时候照样写着，不然读起来又是 12
        assert_eq!(set(&d, "claude_max", 5), r#"{"max": 12, "claude_max": 5, "claude_gap": 0}"#);
        assert_eq!(both(&d, What::Max), (5, 12));
        set(&d, "max", 10);
        assert_eq!(set(&d, "claude_gap", 5), "{}", "都是默认的：什么都不写");

        // 没改过的机器：改一组不动另一组
        assert_eq!(set(&d, "max", 20), r#"{"max": 20, "claude_max": 5}"#);
        assert_eq!(both(&d, What::Max), (5, 20));
        set(&d, "max", 10);
        assert_eq!(set(&d, "claude_max", 10), r#"{"claude_max": 10}"#);
        assert_eq!(both(&d, What::Max), (10, 10));
    }

    #[test]
    fn block_messages_name_the_limit_hit() {
        let said =
            |who, scope| SessionBlock::RateLimited { scope, wait_secs: 2.2 }.message("me@example.com", &SessionLimits::usual(who));
        let rate = |scope| said(Who::Others, scope);
        assert!(
            rate(RateScope::AccountGap).contains("同一账号两次至少隔 3 秒")
                && rate(RateScope::AccountGap).ends_with("请等 3 秒后再试")
        );
        assert!(rate(RateScope::AccountWindow).contains("单账号 60 秒内最多 3 个"));
        assert!(rate(RateScope::GlobalBurst).contains("所有 ChatGPT、Gemini 官方账号 10 秒内最多 4 个"));
        assert!(rate(RateScope::GlobalWindow).contains("所有 ChatGPT、Gemini 官方账号 60 秒内最多 12 个"));
        assert!(said(Who::Claude, RateScope::AccountGap).contains("同一账号两次至少隔 5 秒"));
        assert!(said(Who::Claude, RateScope::GlobalBurst).contains("所有 Claude 官方账号 10 秒内最多 2 个"));
        let full = SessionBlock::AccountFull { count: 5, max: 5 }.message("me@example.com", &SessionLimits::usual(Who::Claude));
        assert!(full.contains("已有 5 个在运行的会话（单账号上限 5 个）"), "{full}");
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
            ..SessionLimits::parse_spec(Who::Claude, Some("gap=0,acct_win=0:0,burst=0:0,global_win=0:0,smooth=0")).unwrap()
        };
        for i in 0..3 {
            let sid = format!("sid{i}");
            assert!(acquire_at(&root, &acct, "claude", "a1", &lim, AcquireMode::ReserveSid(&sid), || {}).is_ok(), "第 {i} 个");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn default_limits_and_test_spec_parsing() {
        let numbers = |lim: SessionLimits| {
            (
                lim.max_per_account,
                lim.acct_min_gap_secs,
                (lim.acct_window_secs, lim.acct_window_max),
                (lim.global_burst_secs, lim.global_burst_max),
                (lim.global_window_secs, lim.global_window_max),
                lim.smooth_wait_max,
            )
        };
        assert_eq!(numbers(SessionLimits::usual(Who::Claude)), (5, 5.0, (60.0, 2), (10.0, 2), (60.0, 6), 5.5));
        assert_eq!(numbers(SessionLimits::usual(Who::Others)), (10, 3.0, (60.0, 3), (10.0, 4), (60.0, 12), 3.5));

        let parse = |spec| SessionLimits::parse_spec(Who::Others, Some(spec));
        assert!(parse("off").is_none());
        assert!(parse("0").is_none());
        assert_eq!(SessionLimits::parse_spec(Who::Claude, None), Some(SessionLimits::usual(Who::Claude)));

        let custom = parse("max=2,gap=1.5,acct_win=30:2,burst=5:3,global_win=45:6,smooth=0.5").unwrap();
        assert_eq!(numbers(custom), (2, 1.5, (30.0, 2), (5.0, 3), (45.0, 6), 0.5));
    }

    /// 并行评审的进程（没人会再试一次）：平常马上拒绝的，它等到能启动为止；别的限制一样
    #[test]
    fn reviewers_wait_for_a_free_slot() {
        for who in [Who::Claude, Who::Others] {
            let usual = SessionLimits::usual(who);
            let patient = usual.patient();
            assert_eq!(SessionLimits { smooth_wait_max: usual.smooth_wait_max, ..patient }, usual);
            let gap = knob_of(who, What::Gap).max as f64;
            for longest in [ACCT_WINDOW, BURST_WINDOW, GLOBAL_WINDOW, gap] {
                assert!(patient.smooth_wait_max > longest, "{who:?}：等得到最长的 {longest} 秒过去");
            }
        }
        let root = std::env::temp_dir().join(format!("cca-sesslim-wait-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let acct = root.join("acct");
        std::fs::create_dir_all(&acct).unwrap();
        let (root, acct) = (root.to_str().unwrap().to_string(), acct.to_str().unwrap().to_string());
        let lim = SessionLimits::parse_spec(Who::Claude, Some("gap=0.4,smooth=0")).unwrap();
        let start = |lim: &SessionLimits| {
            let now = AcquireMode::CommitNow { sid: None, exclude_pid: None };
            acquire_at(&root, &acct, "claude", "a1", lim, now, || {})
        };
        let at = monotonic();
        assert!(start(&lim).is_ok());
        assert!(matches!(start(&lim), Err(SessionBlock::RateLimited { scope: RateScope::AccountGap, .. })));
        assert!(start(&lim.patient()).is_ok() && monotonic() - at >= 0.4, "排到了才启动");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dual_sliding_window_enforces_account_and_global_limits() {
        let lim = SessionLimits::usual(Who::Others);
        let who = lim.who;
        let mut st = WindowState::default();

        // 1. 单账号 3s 间隔与 60s 内最多 3 次
        assert_eq!(st.wait_detail("a1", 100.0, &lim).0, 0.0);
        st.commit_at("a1", who, 100.0);
        let (w_gap, sc_gap) = st.wait_detail("a1", 101.2, &lim);
        assert!((w_gap - 1.8).abs() < 1e-6 && sc_gap == RateScope::AccountGap);
        assert_eq!(st.wait_detail("a2", 101.2, &lim).0, 0.0, "另一个账号不受单账号间隔影响");

        st.commit_at("a1", who, 103.5);
        st.commit_at("a1", who, 107.0);
        // 110.5 时已满足 3s 间隔，但 60s 内已有 3 次（100.0, 103.5, 107.0），需等到 160.0
        let (w_aw, sc_aw) = st.wait_detail("a1", 110.5, &lim);
        assert!((w_aw - 49.5).abs() < 1e-6 && sc_aw == RateScope::AccountWindow);
        assert_eq!(st.wait_detail("a1", 160.1, &lim).0, 0.0, "滑出 60s 窗口后恢复");

        // 2. 全局 10s 突发上限 4 个
        let mut st_b = WindowState::default();
        for (i, tag) in ["b1", "b2", "b3", "b4"].iter().enumerate() {
            let t = 200.0 + (i as f64) * 0.2;
            assert_eq!(st_b.wait_detail(tag, t, &lim).0, 0.0);
            st_b.commit_at(tag, who, t);
        }
        let (w_gb, sc_gb) = st_b.wait_detail("b5", 201.0, &lim);
        assert!((w_gb - 9.0).abs() < 1e-6 && sc_gb == RateScope::GlobalBurst);
        assert_eq!(st_b.wait_detail("b5", 210.1, &lim).0, 0.0);

        // Claude 的另算：ChatGPT、Gemini 的刚起了 4 个，Claude 的照样能起；自己 10s 内起了 2 个以后要等，不占另一组的
        let claude = SessionLimits::usual(Who::Claude);
        for (tag, t) in [("c1", 201.0), ("c2", 201.2)] {
            assert_eq!(st_b.wait_detail(tag, t, &claude).0, 0.0);
            st_b.commit_at(tag, Who::Claude, t);
        }
        let (w_cb, sc_cb) = st_b.wait_detail("c3", 202.0, &claude);
        assert!((w_cb - 9.0).abs() < 1e-6 && sc_cb == RateScope::GlobalBurst);
        let r = Reservation { sid: "s".into(), tag: "c4".into(), who: Who::Claude, at: 212.0, spawned: false };
        st_b.reserved.push(r);
        assert_eq!(st_b.wait_detail("b5", 212.1, &lim).0, 0.0, "Claude 的预占不算在另一组里");
        st_b.commit_at("c3", Who::Claude, 212.0);
        assert!(st_b.wait_detail("c5", 212.1, &claude).0 > 9.0, "自己这一组的预占算");

        // 3. 全局 60s 窗口上限 12 个（每 4s 起一个不同账号，避开 10s 突发）
        let mut st_g = WindowState::default();
        for i in 0..12 {
            let t = 300.0 + (i as f64) * 4.0; // 300..344
            let tag = format!("g{i}");
            assert_eq!(st_g.wait_detail(&tag, t, &lim).0, 0.0);
            st_g.commit_at(&tag, who, t);
        }
        let (w_gw, sc_gw) = st_g.wait_detail("g12", 348.0, &lim);
        assert!((w_gw - 12.0).abs() < 1e-6 && sc_gw == RateScope::GlobalWindow);
        assert_eq!(st_g.wait_detail("g12", 360.1, &lim).0, 0.0);
    }

    #[test]
    fn window_state_keeps_the_groups_apart_on_disk() {
        let file = std::env::temp_dir().join(format!("cca-sesslim-state-{}.json", std::process::id()));
        let file = file.to_str().unwrap();
        let mut st = WindowState::default();
        st.commit_at("a1", Who::Claude, 5.0);
        st.commit_at("a1", Who::Claude, 3.0);
        st.commit_at("b1", Who::Others, 4.0);
        for (tag, who) in [("a1", Who::Claude), ("b1", Who::Others)] {
            st.reserved.push(Reservation { sid: format!("sid-{tag}"), tag: tag.into(), who, at: 6.0, spawned: who == Who::Others });
        }
        st.save(file);
        assert_eq!((WindowState::load(file), &st.claude, &st.others), (st.clone(), &vec![3.0, 5.0], &vec![4.0]));

        // 4.1.18 及以前写的：没有 claude 那一份，都在 global 里
        std::fs::write(
            file,
            r#"{"v":1,"global":[1.0,2.0],"accts":{"a1":[1.0]},"reserved":[{"sid":"s","tag":"a1","at":2.0,"spawned":false}]}"#,
        )
        .unwrap();
        let old = WindowState::load(file);
        assert_eq!((old.others, old.claude, old.reserved[0].who), (vec![1.0, 2.0], vec![], Who::Others));
        std::fs::remove_file(file).unwrap();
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
            who: Who::Claude,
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
