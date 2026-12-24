//! 多久检测一次（docs/dev/fingerprint.md「多久检测一次」）。一个账号：
//! - 自动：每天 6 点、18 点（这台设备的本地时间，AUTO_HOURS）以后各查一次，这半天里查过（自动、主动都算）的就不再查；哪台设备先有空
//!   哪台查（`cca _fp-auto`：上报进程、查用量、会话结束时 auto_kick 隔一会儿在后台起它）。没检测成的，这半天里隔一阵再试，最多再试
//!   3 次（AUTO_AGAIN）。只查官方账号：第三方 API 账号按用量付费，只在用户点了才查；
//! - 主动（cca fingerprint、App、手机上的「检测模型」）：上次查完 2 小时以内不再查（MANUAL_GAP）。
//!
//! 登录了这个账号的各台设备共用一份：经 Team 的同步服务器（keys，每个账号一份密文 \`Rec\`：上次查的时间、哪台设备、自动还是主动、
//! 结论的摘要，正在查时还有哪台设备占着）；不经 Team 的账号只看这台设备的（账号目录的 fingerprint.json）。占（\`claim\`，fp-sample
//! 开始时）：写上自己的名字，等一会儿（SETTLE）再看，最后写的那台查——几台同时来时只有一台查；占着的过了 CLAIM_FOR 不算数（那台设备
//! 没查完就关了）。只有查出结论的才算（\`counts\`：至少一个系列有结论；没登录、没检测成的不算也不存，别的设备接着查）。
//! 这里只在要检测的时候问服务器；平时隔几分钟和它对一遍（拿别的设备的结论、补传这台没传成的）是 sync.rs。
//!
//! 谁来查（`member_of`）：Team 给的账号只在那个 Team 的管理员设备上（建 Team 的那台、别的管理员）查，成员设备上不查（`Gate::Admin`），
//! 结论照样经服务器拿过来；不是 Team 给的（这台设备自己的官方账号、第三方 API 账号）照常。同一个 Team 里一次只有一台设备在查：lease.rs。

use super::clean;
use super::report::{result_file, summary_of};
use crate::cmd::arity;
use crate::cmd::cost::COST_BATCH;
use crate::cmd::hub::{hub_of, hubs, route, Hub};
use crate::cmd::keyshare::{blob_ad, blob_open, blob_seal, team_keys, Keys, KEYSHARE_PAD};
use crate::cmd::presence::{flock, presence_aid, presence_post, spawn_background};
use crate::core::base::{CCA_HOME, CFG, SELF_PATH};
use crate::core::model::{is_api, parse_key};
use crate::core::policy::policy_sources;
use crate::core::team::{grant_name, load_team, Role};
use crate::core::tool::{t, tools, Tool, Using};
use crate::dict;
use crate::out;
use crate::py::fs;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::proc::{Cmd as Proc, In, Out};
use crate::py::time::{localtime, mktime, sleep, strftime_local, time};
use crate::py::R;
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::io::AsRawFd;

/// 主动检测：上次查完多久以后才能再查（CCA_FP_GAP 只给测试用）
pub const MANUAL_GAP: f64 = 2.0 * 3600.0;
/// 自动检测：每天这几个钟点以后各查一次（本地时间）
pub const AUTO_HOURS: [i32; 2] = [6, 18];
/// 占着的最多算多久：一次检测最长的时间（两个系列 × 3 道 × SESSION_MAX）再留点余量
pub const CLAIM_FOR: f64 = 30.0 * 60.0;
/// 占的时候写完等这么久再看一眼（CCA_FP_SETTLE 只给测试用）
pub(super) const SETTLE: f64 = 4.0;
/// 服务器上那一份的编号、密钥、认证的标签
pub(super) const LABEL: &str = "cca-fp-v1";
/// fp-auto：这半天还有没查成的（别的设备占着、没检测成的等着再试）时，隔多久再来
const AUTO_RETRY: f64 = 30.0 * 60.0;
/// 自动检测没检测成（网断了、工具出错、电脑睡着了……）的账号，这半天里隔多久再试：头一次没成隔第一个数，再没成隔第二个……用完了这半天
/// 不再试，等下一个钟点。每试一次都要问几道题、占额度：这台设备上一个账号半天里最多试 1 + 3 次
const AUTO_AGAIN: [f64; 3] = [AUTO_RETRY, 2.0 * 3600.0, 4.0 * 3600.0];
/// 电脑醒来不到这么久，先不起自动检测：睡着的 Mac 隔一阵自己醒来几秒到几分钟就又睡了，在那里面开始的一道题都答不完，白问。
/// CCA_FP_AWAKE 只给测试用
const AWAKE_FIRST: f64 = 5.0 * 60.0;
/// ~/.cca/fingerprint 里：fp-auto 上次的情况 {"slot": 这半天从什么时候起, "settled": 查完了没有, "tried": 上次来的时间,
/// "missed": 这半天里没检测成的 {"工具:账号目录名": Missed}}
const AUTO_FILE: &str = "auto.json";
/// ~/.cca/fingerprint 里：看到别的设备正在查的账号 {"工具:账号目录名": {"by", "at", "until", "kind"}}（_gui state 照它说「正在查」）
const CLAIMS_FILE: &str = "claims.json";
/// 账号目录里：这台设备正在查这个账号时 fp-sample 拿着它的锁，里面是 {"at", "kind", "by"}
pub const LOCK: &str = "fingerprint.lock";

pub(super) fn env_secs(name: &str, default: f64) -> f64 {
    std::env::var(name).ok().and_then(|s| s.parse::<f64>().ok()).filter(|s| *s >= 0.0).unwrap_or(default)
}

pub fn gap() -> f64 {
    env_secs("CCA_FP_GAP", MANUAL_GAP)
}

/// ~/.cca/fingerprint 里的一个文件
pub(super) fn fp_file(name: &str) -> String {
    path::join_all(&[&CCA_HOME, "fingerprint", name])
}

/// 这半天从什么时候起：now 以前最近的一个 AUTO_HOURS 钟点
pub fn slot_start(now: f64) -> f64 {
    let tm = localtime(now);
    for h in AUTO_HOURS.iter().rev() {
        let s = mktime(tm.year, tm.mon, tm.mday, *h, 0, 0, -1);
        if s <= now {
            return s;
        }
    }
    mktime(tm.year, tm.mon, tm.mday - 1, AUTO_HOURS[AUTO_HOURS.len() - 1], 0, 0, -1)
}

/// 上次查（算数的那一次）：什么时候（没有过是 0）、哪台设备、auto | manual
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Last {
    pub at: f64,
    pub by: String,
    pub kind: String,
}

impl Last {
    fn of(d: &Dict, at: &str) -> Last {
        Last {
            at: d.get(at).and_then(|v| v.as_num()).unwrap_or(0.0),
            by: d.str("by").map(|s| s.to_string()).unwrap_or_default(),
            kind: d.str("kind").map(|s| s.to_string()).unwrap_or_default(),
        }
    }

    fn newer(self, o: &Last) -> Last {
        if o.at > self.at {
            o.clone()
        } else {
            self
        }
    }
}

/// 正在查的那台设备占着的
#[derive(Clone, Debug, PartialEq)]
pub struct Claim {
    pub by: String,
    pub at: f64,
    pub until: f64,
    pub kind: String,
}

impl Claim {
    fn of(d: &Dict) -> Option<Claim> {
        let num = |k: &str| d.get(k).and_then(|v| v.as_num());
        Some(Claim {
            by: d.str("by").map(|s| s.to_string()).unwrap_or_default(),
            at: num("at")?,
            until: num("until")?,
            kind: d.str("kind").map(|s| s.to_string()).unwrap_or_default(),
        })
    }

    pub(super) fn to_v(&self) -> V {
        V::Dict(dict! { "by" => self.by.as_str(), "at" => self.at, "until" => self.until, "kind" => self.kind.as_str() })
    }
}

/// 一次检测算不算数：至少一个系列有结论（没登录、没检测成的不算：换一台设备可能就查得成）
pub fn counts(models: &List) -> bool {
    models.items().iter().filter_map(V::as_dict).any(|m| !matches!(m.str("verdict").as_deref(), Some("login" | "failed") | None))
}

/// 该不该查
#[derive(Clone, Debug, PartialEq)]
pub enum Gate {
    Go,
    /// 主动检测：上次查完还不到 2 小时，next 以后可以再查
    Recent {
        last: Last,
        next: f64,
    },
    /// 自动检测：这半天查过了
    Done {
        last: Last,
    },
    /// 正在查：别的设备（here：这台设备上另一个检测；queued：它还在排队，queue.rs）
    Busy {
        by: String,
        since: f64,
        here: bool,
        queued: bool,
    },
    /// Team 给的账号，这台设备是那个 Team 的成员（team 是 Team 的名字）：只在管理员设备上查，这里不查。fresh：这半天的结论已经有了
    /// （管理员设备查过、拿过来了；fp-auto 照它定这半天还要不要再来拿）
    Admin {
        team: String,
        fresh: bool,
    },
    /// 连不上这台设备所在的 Team（team 是名字）的服务器：不知道那个 Team 里别的设备是不是正在查，不查（lease.rs）
    Offline {
        team: String,
    },
}

/// kind 是 auto | manual；claim 是服务器上占着的（mine：是这台设备自己的，上次没查完就停了）
pub fn decide(kind: &str, last: &Last, claim: Option<&Claim>, mine: bool, now: f64) -> Gate {
    if let Some(c) = claim.filter(|c| c.until > now && !mine) {
        return Gate::Busy { by: c.by.clone(), since: c.at, here: false, queued: false };
    }
    if kind == "auto" {
        if last.at >= slot_start(now) {
            return Gate::Done { last: last.clone() };
        }
    } else if last.at > 0.0 && now - last.at < gap() {
        return Gate::Recent { last: last.clone(), next: last.at + gap() };
    }
    Gate::Go
}

/// 时刻：今天的只说几点几分，别的天带上日期
fn clock(at: f64, now: f64) -> String {
    let fmt = if strftime_local("%Y%m%d", at) == strftime_local("%Y%m%d", now) { "%H:%M" } else { "%m-%d %H:%M" };
    strftime_local(fmt, at)
}

impl Gate {
    /// 跳过的原因（fp-render 的 skip_text、PROTOCOL 3.6 的 skipped.why）
    pub fn why(&self) -> &'static str {
        match self {
            Gate::Go => "",
            Gate::Recent { .. } => "recent",
            Gate::Done { .. } => "done",
            Gate::Busy { .. } => "busy",
            Gate::Admin { .. } => "admin",
            Gate::Offline { .. } => "offline",
        }
    }

    /// 给人看的说法（一行）
    pub fn text(&self, now: f64) -> String {
        let at_by = |l: &Last| {
            let place = if l.by.is_empty() { String::new() } else { format!("在 {} 上", l.by) };
            format!("{} {place}检测过", clock(l.at, now))
        };
        match self {
            Gate::Go => String::new(),
            Gate::Recent { last, next } => format!("{}，{} 以后可以再检测", at_by(last), clock(*next, now)),
            Gate::Done { last } => at_by(last),
            Gate::Busy { here: true, queued: true, .. } => "这个账号在排队等着检测".to_string(),
            Gate::Busy { here: true, .. } => "这个账号正在检测".to_string(),
            Gate::Busy { by, .. } if by.is_empty() => "这个账号正在别的设备上检测".to_string(),
            Gate::Busy { by, .. } => format!("{by} 正在检测这个账号"),
            Gate::Admin { team, .. } => format!("这个账号是「{team}」给的，只在 Team 的管理员设备上检测"),
            Gate::Offline { team } => format!("连不上「{team}」的同步服务器，不知道别的设备是不是正在检测：不检测"),
        }
    }
}

// --- 这台设备上的 --------------------------------------------------------------------------------------------------------

/// 存着的结论（fingerprint.json）和它的上次检测
pub(super) fn local(tool: &Tool, key: &str) -> (Last, Option<Dict>) {
    match fs::load_quiet(&result_file(tool, key)).and_then(|v| v.as_dict()) {
        Some(d) if d.get("models").is_some_and(|m| m.is_list()) => (Last::of(&d, "checked_epoch"), Some(d)),
        _ => (Last::default(), None),
    }
}

fn lock_path(tool: &Tool, key: &str) -> String {
    path::join(&path::dirname(&result_file(tool, key)), LOCK)
}

/// 这台设备上正在查这个账号（fp-sample 拿着账号目录里 LOCK 的锁，排着队的也算）：它写的 {"at", "kind", "by", "queued"}（排着队时
/// queued 是 true、at 是开始排队的时间）。只读、不建文件
pub fn running_here(tool: &Tool, key: &str) -> Option<Dict> {
    let p = lock_path(tool, key);
    let f = std::fs::File::open(&p).ok()?;
    // SAFETY: f 开着，fd 有效
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) } == 0 {
        return None;
    }
    Some(fs::load_quiet(&p).and_then(|v| v.as_dict()).unwrap_or_default())
}

/// 看到的别的设备正在查的（CLAIMS_FILE；过了 until 的不算）。只读
pub fn running_elsewhere(tool: &Tool, key: &str, now: f64) -> Option<Claim> {
    let j = fs::load_quiet(&fp_file(CLAIMS_FILE))?.as_dict()?;
    let c = Claim::of(&j.dict(&slot_of(tool, key))?)?;
    (c.until > now).then_some(c)
}

fn slot_of(tool: &Tool, key: &str) -> String {
    format!("{}:{}", tool.name, path::basename(&path::dirname(&result_file(tool, key))))
}

/// 记下看到的别的设备正在查：(工具, 账号, 占着的；None：没有别的设备在查，去掉)，几个一起记；顺手去掉过了时候的。App 看着这个文件
/// （PROTOCOL 1）：没变就不写。变了是 true
pub(super) fn note_claims(list: &[(&Tool, &str, Option<&Claim>)]) -> bool {
    let file = fp_file(CLAIMS_FILE);
    // 检测、后台的同步（sync.rs）都会改它：一次一个（开不了锁文件的——~/.cca/fingerprint 还没有——照写）
    let lock = std::fs::OpenOptions::new().append(true).create(true).open(fp_file("claims.lock")).ok();
    lock.as_ref().map(|f| flock(f, libc::LOCK_EX));
    let j = fs::load_quiet(&file).and_then(|v| v.as_dict()).unwrap_or_default();
    let text = |j: &Dict| json::dumps(&V::Dict(j.clone()), json::LINE);
    let was = text(&j);
    let now = time();
    for (k, v) in j.items() {
        if v.as_dict().and_then(|d| Claim::of(&d)).is_none_or(|c| c.until <= now) {
            j.pop(&k);
        }
    }
    for (tool, key, claim) in list {
        let slot = slot_of(tool, key);
        match claim {
            Some(c) => j.set(slot.as_str(), c.to_v()),
            None => {
                j.pop(&slot);
            }
        }
    }
    text(&j) != was && fs::save_json(&file, &V::Dict(j), Some(0o600), false).is_ok()
}

fn note_claim(tool: &Tool, key: &str, claim: Option<&Claim>) {
    note_claims(&[(tool, key, claim)]);
}

/// 别的设备查的结论比这台设备上的新：写进 fingerprint.json（不带打分细节）。没在这台设备上登录过的账号也写：它的账号页、手机上照样看得到。
/// 这台设备刚查完、存下了更新的不写（问服务器要一会儿，写之前再看一眼）。写了是 true
pub(super) fn import(tool: &Tool, key: &str, rec: &Rec) -> bool {
    let Some(r) = &rec.result else { return false };
    let file = result_file(tool, key);
    if local(tool, key).0.at >= rec.last.at || !account_dir(tool, key, &path::dirname(&file)) {
        return false;
    }
    let doc = dict! {
        "version" => 1, "tool" => tool.name, "checked_epoch" => rec.last.at, "by" => rec.last.by.as_str(),
        "kind" => rec.last.kind.as_str(),
        "data" => dict! { "built_at" => r.get("data_built_at").unwrap_or(V::None) },
        "models" => r.get("models").unwrap_or_else(|| V::List(List::new())),
    };
    fs::save_json(&file, &V::Dict(doc), Some(0o600), false).is_ok()
}

/// 账号目录在不在；还没有（没在这台设备上登录过）的建出来，只给自己看。问服务器的那一会儿里账号删掉了（不在账号表里了）、cca restore
/// 过了（没有 config.json）的不建：删掉的目录别又冒出来
fn account_dir(tool: &Tool, key: &str, dir: &str) -> bool {
    let listed = || fs::load_quiet(&tool.table).and_then(|v| v.as_dict()).is_some_and(|table| table.has(key));
    path::isdir(dir) || (path::isfile(&CFG) && listed() && fs::makedirs_mode(dir, 0o700).is_ok())
}

/// _gui state（PROTOCOL 2.2）、给手机的：主动检测要等到什么时候（上次检测后 MANUAL_GAP；已经能查是 None）。只读
pub fn next_manual(checked: f64, now: f64) -> Option<f64> {
    (checked > 0.0 && now - checked < gap()).then(|| checked + gap())
}

/// _gui state 的 fingerprint_busy（PROTOCOL 2.2）：正在检测这个账号（这台设备上的、看到的别的设备上的；这台设备上排着队的带
/// queued），没有是 None。只读
pub fn busy_view(tool: &Tool, key: &str, now: f64) -> Option<Dict> {
    if let Some(r) = running_here(tool, key) {
        let since = r.get("at").and_then(|x| x.as_num()).unwrap_or(now);
        let d = dict! { "by" => r.str("by").map(|s| s.to_string()).unwrap_or_default(), "since" => since, "here" => true };
        // 还在排队（queue.rs：这台设备上一次只检测一个账号）
        if r.truthy("queued") {
            d.set("queued", true);
            // 排到了这台设备、在等同一个 Team 里别的设备检测完（lease.rs）：等的是哪台
            if let Some(w) = r.str("wait_by").filter(|w| !w.is_empty()) {
                d.set("wait_by", &*w);
            }
        }
        return Some(d);
    }
    running_elsewhere(tool, key, now).map(|c| dict! { "by" => c.by.as_str(), "since" => c.at, "here" => false })
}

// --- 经 Team 共用的 ------------------------------------------------------------------------------------------------------

/// 服务器上的那一份（明文）：{"v": 1, "at", "by", "kind", "result": 结论的摘要（summary_of）| null, "claim": Claim | null}
#[derive(Clone, Debug, Default)]
pub(super) struct Rec {
    pub(super) last: Last,
    pub(super) result: Option<Dict>,
    pub(super) claim: Option<Claim>,
}

impl Rec {
    fn of(d: &Dict) -> Option<Rec> {
        if !d.get("v").is_some_and(|v| v.py_eq(&V::Int(1))) {
            return None;
        }
        Some(Rec { last: Last::of(d, "at"), result: d.dict("result"), claim: d.dict("claim").and_then(|c| Claim::of(&c)) })
    }

    fn to_dict(&self) -> Dict {
        dict! {
            "v" => 1, "at" => self.last.at, "by" => self.last.by.as_str(), "kind" => self.last.kind.as_str(),
            "result" => self.result.clone().map_or(V::None, V::Dict),
            "claim" => self.claim.as_ref().map_or(V::None, Claim::to_v),
        }
    }
}

/// 经 Team 共用的账号：走哪台服务器（route 给的那个 Team），这个账号在上面的编号和密钥（Team 共用的：只由盐派生，服务器解不开）
pub(super) struct Shared<'a> {
    pub(super) hub: &'a Hub,
    pub(super) aid: String,
    pub(super) keys: Keys,
}

fn shared<'a>(hubs: &'a [Hub], tool: &'static Tool, key: &str, v: &V) -> Option<Shared<'a>> {
    let _using = Using::tool(tool);
    shared_by(hubs, &policy_sources(tool), tool, key, v)
}

/// `shared`，src 是这种工具的 policy_sources（一次问很多账号的只读一次）
pub(super) fn shared_by<'a>(hubs: &'a [Hub], src: &Dict, tool: &Tool, key: &str, v: &V) -> Option<Shared<'a>> {
    let h = hub_of(hubs, src, key, v)?;
    let salt = h.salt();
    let aid = presence_aid(&salt, &format!("{LABEL}:{}", tool.name), &parse_key(key).1).ok()?;
    let keys = team_keys(&salt, LABEL).ok()?;
    Some(Shared { hub: h, aid, keys })
}

fn seal(s: &Shared, rec: &Rec) -> Option<Dict> {
    let mut pt = json::dumps(&V::Dict(rec.to_dict()), json::Fmt::new().utf8().compact()).into_bytes();
    let pad = (KEYSHARE_PAD - pt.len() % KEYSHARE_PAD) % KEYSHARE_PAD;
    pt.extend(std::iter::repeat_n(b' ', pad));
    Some(blob_seal(&s.keys, &blob_ad(&[LABEL, &s.aid]).ok()?, &pt))
}

fn open(s: &Shared, blob: &V) -> Option<Rec> {
    let pt = blob_open(&s.keys, &blob_ad(&[LABEL, &s.aid]).ok()?, blob)?;
    Rec::of(&json::loads(std::str::from_utf8(&pt).ok()?.trim_end()).ok()?.as_dict()?)
}

/// 服务器上的一份：解开的记录（解不开、没有是 None）、最后写的是不是这台设备。记录里占着的（claim）总是最后写的那台的（写的时候
/// 要么写上自己占着、要么不占），所以 me 就是「占着的是这台设备自己」
pub(super) struct Got {
    pub(super) rec: Option<Rec>,
    pub(super) me: bool,
}

/// 问一台服务器上这几个账号的（aid → Got；一次最多 COST_BATCH 个，多了服务器不收，分几次问），和这台设备在上面叫什么。有一次联不上、
/// 不认是 None
pub(super) fn fetch(hub: &Hub, list: &[&Shared], timeout: i64) -> Option<(HashMap<String, Got>, String)> {
    let (mut out, mut me) = (HashMap::new(), String::new());
    for batch in list.chunks(COST_BATCH) {
        let get: Vec<V> = batch.iter().map(|s| V::from(s.aid.as_str())).collect();
        let (code, r) = presence_post(&hub.cfg, "keys", &dict! { "get" => get }, timeout).ok()?;
        let keys = r.dict("keys").filter(|_| code == 200)?;
        for s in batch {
            if let Some(e) = keys.dict(&s.aid) {
                let rec = open(s, &e.get("blob").unwrap_or(V::None));
                out.insert(s.aid.clone(), Got { rec, me: matches!(e.get("me"), Some(V::Bool(true))) });
            }
        }
        me = r.str("me_name").map(|n| n.to_string()).unwrap_or_default();
    }
    Some((out, me))
}

pub(super) fn put(s: &Shared, rec: &Rec, timeout: i64) -> bool {
    put_all(s.hub, &[(s, rec)], timeout)
}

/// 往一台服务器上放几个账号的（分几次同 fetch）；都放上去了是 true
pub(super) fn put_all(hub: &Hub, list: &[(&Shared, &Rec)], timeout: i64) -> bool {
    list.chunks(COST_BATCH).all(|batch| {
        let puts = Dict::new();
        for (s, rec) in batch {
            let Some(blob) = seal(s, rec) else { return false };
            puts.set(s.aid.as_str(), blob);
        }
        matches!(presence_post(&hub.cfg, "keys", &dict! { "put" => puts }, timeout), Ok((200, _)))
    })
}

/// 这台设备的名字（不经 Team 的账号记这个）
pub(super) fn here() -> String {
    crate::cmd::remote::machine_name()
}

/// 谁来查（这个文件开头）：Team 给的账号只在那个 Team 的管理员设备上（建 Team 的那台、team.json 里 coadmin 的别的管理员）查。
/// 这台设备是那个 Team 的成员时是 Team 的名字；能在这台设备上查（是管理员；不是 Team 给的：这台设备自己的官方账号、第三方 API 账号）
/// 是 None。src 是这个账号那个工具的 policy_sources（_gui state 手里有）。只读本机的文件，不联网；设备统计关着也照样（不看 hubs）
pub fn member_of(src: &Dict, key: &str, v: &V) -> Option<String> {
    let tid = route(src, key, v)?.team();
    match load_team(&tid) {
        Some(t) if t.role == Role::Admin || t.coadmin() => None,
        Some(t) => Some(t.name),
        None => Some(grant_name(&tid).unwrap_or_else(|| "Team".to_string())),
    }
}

/// member_of，现读这个工具的 policy_sources
pub fn member_here(tool: &'static Tool, key: &str, v: &V) -> Option<String> {
    let _using = Using::tool(tool);
    member_of(&policy_sources(tool), key, v)
}

/// 不用占住时记结论写的设备名（sample.rs：套餐不含、一道题都不问的）：经 Team 共用的账号是 Team 里登记的（同 claim），别的、
/// 服务器联不上时是这台设备的名字
pub fn device_name(tool: &'static Tool, key: &str, v: &V) -> String {
    let hs = hubs().unwrap_or_default();
    shared(&hs, tool, key, v)
        .and_then(|s| fetch(s.hub, &[&s], 8))
        .map(|(_, me)| me)
        .filter(|me| !me.is_empty())
        .unwrap_or_else(here)
}

/// 服务器上的和这台设备上的比：别的设备查的新就拿过来（import），返回合起来的上次检测
fn merge(tool: &Tool, key: &str, mine: Last, rec: Option<&Rec>) -> Last {
    match rec {
        Some(r) if r.last.at > mine.at => {
            import(tool, key, r);
            mine.newer(&r.last)
        }
        _ => mine,
    }
}

// --- fp-sample：占住 -----------------------------------------------------------------------------------------------------

/// 占着这个账号（fp-sample 拿着到它结束）：账号目录里 LOCK 的锁、检测的共享锁（clean::run_lock，占住以后才有），记结论时写的设备名
pub struct Held {
    lock: Option<std::fs::File>,
    pub run: Option<std::fs::File>,
    pub by: String,
    kind: String,
    /// 开始排队的时间（排着队时 LOCK 里的 at）
    since: f64,
}

impl Held {
    /// 排到了、隔够了，开始问：LOCK 里换成开始的时间（不再排着队）
    pub fn start(&mut self) {
        let rec = dict! { "at" => time(), "kind" => self.kind.as_str(), "by" => self.by.as_str() };
        note_lock(self.lock.as_mut(), &rec);
    }

    /// 排到了这台设备，在等同一个 Team 里别的设备检测完（lease.rs）：LOCK 里记上等的是哪台（还算排着队）
    pub fn waiting(&mut self, by: &str) {
        let rec =
            dict! { "at" => self.since, "kind" => self.kind.as_str(), "by" => self.by.as_str(), "queued" => true, "wait_by" => by };
        note_lock(self.lock.as_mut(), &rec);
    }
}

impl Drop for Held {
    /// 放开锁以前清空 LOCK：App 看着账号目录里的这个文件，变了就重新读 state（不再说正在检测、排着队）
    fn drop(&mut self) {
        if let Some(f) = self.lock.as_mut() {
            let _ = f.set_len(0);
        }
    }
}

/// LOCK 里写上这一份（从头写）
fn note_lock(f: Option<&mut std::fs::File>, rec: &Dict) {
    use std::io::{Seek, SeekFrom};
    let Some(f) = f else { return };
    let _ = f.set_len(0);
    let _ = f.seek(SeekFrom::Start(0));
    let _ = f.write_all(json::dumps(&V::Dict(rec.clone()), json::LINE).as_bytes());
}

/// 拿账号目录里 LOCK 的锁：别的检测拿着是 Err。_gui state、fp-gate 偶尔拿一下共享锁看有没有在查，所以多试几次；开不了文件的不锁
fn lock_account(tool: &Tool, key: &str) -> Result<Option<std::fs::File>, Gate> {
    let opened = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(lock_path(tool, key));
    let Ok(f) = opened else { return Ok(None) };
    for _ in 0..20 {
        // SAFETY: f 开着，fd 有效
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(Some(f));
        }
        sleep(0.05);
    }
    let rec = fs::load_quiet(&lock_path(tool, key)).and_then(|v| v.as_dict()).unwrap_or_default();
    let since = rec.get("at").and_then(|x| x.as_num()).unwrap_or_else(time);
    Err(Gate::Busy { by: here(), since, here: true, queued: rec.truthy("queued") })
}

/// fp-sample 一开始：拿住账号目录里 LOCK 的锁（这台设备上同一个账号一次只有一个检测在查它，排着队的也算），写上排着队（queue.rs）。
/// 别的检测拿着是 Err
pub fn hold(tool: &Tool, key: &str, kind: &str) -> Result<Held, Gate> {
    let mut lock = lock_account(tool, key)?;
    let by = here();
    let since = time();
    note_lock(lock.as_mut(), &dict! { "at" => since, "kind" => kind, "by" => by.as_str(), "queued" => true });
    Ok(Held { lock, run: None, by, kind: kind.to_string(), since })
}

/// 排到了以后占住这个账号：Team 里一次只有一台设备查（见这个文件开头）。不该查（排队的时候别的设备查过了、正在查，这台设备成了
/// 成员……）时 Err。这个账号的那一份问不到时照这台设备上的查（这时已经拿着 lease.rs 的那一份：同一个 Team 里别的设备不在查）
pub fn claim(tool: &'static Tool, key: &str, v: &V, held: &mut Held) -> Result<(), Gate> {
    // 排着队的时候这台设备在 Team 里的角色可能变了
    if let Some(team) = member_here(tool, key, v) {
        return Err(Gate::Admin { team, fresh: false });
    }
    let now = time();
    let kind = held.kind.clone();
    let kind = kind.as_str();
    let (mine, doc) = local(tool, key);
    let hs = hubs().unwrap_or_default();
    let mut by = here();
    let fetched = shared(&hs, tool, key, v).and_then(|s| fetch(s.hub, &[&s], 8).map(|f| (s, f)));
    match fetched {
        Some((s, (got, me_name))) => {
            if !me_name.is_empty() {
                by = me_name;
            }
            let g0 = got.get(&s.aid);
            let rec = g0.and_then(|g| g.rec.clone());
            let mine_at = mine.at;
            let last = merge(tool, key, mine, rec.as_ref());
            let claim0 = rec.as_ref().and_then(|r| r.claim.clone());
            let g = decide(kind, &last, claim0.as_ref(), g0.is_some_and(|g| g.me), now);
            if g != Gate::Go {
                note_claim(tool, key, if matches!(g, Gate::Busy { .. }) { claim0.as_ref() } else { None });
                return Err(g);
            }
            // 放上去的结论：两边新的那一份
            let result = match &rec {
                Some(r) if r.last.at >= mine_at && r.result.is_some() => r.result.clone(),
                _ => doc.as_ref().map(summary_dict),
            };
            let c = Claim { by: by.clone(), at: now, until: now + CLAIM_FOR, kind: kind.to_string() };
            if put(&s, &Rec { last: last.clone(), result, claim: Some(c) }, 8) {
                sleep(env_secs("CCA_FP_SETTLE", SETTLE));
                // 等的这一会儿里别的设备也来占了（最后写的是它）：让它查
                if let Some((got, _)) = fetch(s.hub, &[&s], 8) {
                    if let Some(g) = got.get(&s.aid).filter(|g| !g.me) {
                        let r = g.rec.clone().unwrap_or_default();
                        let g2 = decide(kind, &r.last.clone().newer(&last), r.claim.as_ref(), false, time());
                        if g2 != Gate::Go {
                            note_claim(tool, key, if matches!(g2, Gate::Busy { .. }) { r.claim.as_ref() } else { None });
                            return Err(g2);
                        }
                    }
                }
            }
        }
        None => {
            let g = decide(kind, &mine, None, false, now);
            if g != Gate::Go {
                return Err(g);
            }
        }
    }
    held.by = by;
    held.run = clean::run_lock(false);
    Ok(())
}

/// summary_of 的那一份（字典）
pub(super) fn summary_dict(doc: &Dict) -> Dict {
    summary_of(doc).as_dict().unwrap_or_default()
}

// --- 查完了：放上去 ------------------------------------------------------------------------------------------------------

/// 存好结论以后（report.rs 的 settle）：经 Team 共用的账号把这次的结论放上去、放开占着的，没放成的在后台接着放（sync.rs，不让检测的
/// 命令等）；doc 是 None（这次不算数、被打断了）时只放开（是这台设备占着的话）
pub fn finish(tool: &'static Tool, key: &str, v: &V, by: &str, kind: &str, doc: Option<&Dict>) {
    note_claim(tool, key, None);
    let hs = hubs().unwrap_or_default();
    let Some(s) = shared(&hs, tool, key, v) else { return };
    if let Some(d) = doc {
        let last = Last { at: d.get("checked_epoch").and_then(|x| x.as_num()).unwrap_or(0.0), by: by.into(), kind: kind.into() };
        if !put(&s, &Rec { last, result: Some(summary_dict(d)), claim: None }, 8) {
            super::sync::retry_kick();
        }
        return;
    }
    // 这次不算数：放开占着的（最后写的还是这台设备时，占着的就是它自己的）
    if let Some((got, _)) = fetch(s.hub, &[&s], 8) {
        if let Some(mut r) = got.get(&s.aid).filter(|g| g.me).and_then(|g| g.rec.clone()) {
            if r.claim.take().is_some() {
                put(&s, &r, 8);
            }
        }
    }
}

// --- 这次该查哪些 --------------------------------------------------------------------------------------------------------

/// 一组账号（当前工具或者各工具的）该不该查：问各自走的服务器（一台一次），别的设备查的新的顺手拿过来。(工具, 账号, 结果)。
/// 这台设备在的每个 Team 的服务器都问一遍（顺带问 lease.rs 的那一份）：有一台联不上，该查的也不查（Offline）
fn gates(items: &[(&'static Tool, String, V)], kind: &str) -> Vec<Gate> {
    let now = time();
    let hs = hubs().unwrap_or_default();
    let sh: Vec<Option<Shared>> = items.iter().map(|(tool, key, v)| shared(&hs, tool, key, v)).collect();
    let fleet = super::lease::records(&hs);
    // 一台服务器问一次
    let mut answers: HashMap<String, Got> = HashMap::new();
    let mut offline: Option<String> = None;
    for (h, f) in hs.iter().zip(&fleet) {
        let mut list: Vec<&Shared> = sh.iter().flatten().filter(|s| std::ptr::eq(s.hub, h)).collect();
        list.extend(f.iter());
        if list.is_empty() {
            continue;
        }
        match fetch(h, &list, 8) {
            Some((got, _)) => answers.extend(got),
            None => {
                offline.get_or_insert_with(|| super::lease::team_name(h));
            }
        }
    }
    let mut out = Vec::new();
    let mut busy: Vec<(&Tool, &str, Option<Claim>)> = Vec::new();
    for ((tool, key, v), s) in items.iter().zip(&sh) {
        if let Some(r) = running_here(tool, key) {
            let since = r.get("at").and_then(|x| x.as_num()).unwrap_or(now);
            out.push(Gate::Busy { by: here(), since, here: true, queued: r.truthy("queued") });
            continue;
        }
        let (mine, _) = local(tool, key);
        let got = s.as_ref().and_then(|s| answers.get(&s.aid));
        let rec = got.and_then(|g| g.rec.clone());
        let last = merge(tool, key, mine, rec.as_ref());
        let claim0 = rec.as_ref().and_then(|r| r.claim.clone());
        let g = decide(kind, &last, claim0.as_ref(), got.is_some_and(|g| g.me), now);
        busy.push((*tool, key.as_str(), claim0.filter(|_| matches!(g, Gate::Busy { .. }))));
        // 成员设备不查 Team 给的账号（管理员设备查的结论上面已经拿过来了）；该查的要问得到这台设备在的每个 Team 的服务器
        let g = match (member_here(tool, key, v), &offline) {
            (Some(team), _) => Gate::Admin { team, fresh: last.at >= slot_start(now) },
            (None, Some(team)) if g == Gate::Go => Gate::Offline { team: team.clone() },
            _ => g,
        };
        out.push(g);
    }
    note_claims(&busy.iter().map(|(tool, key, c)| (*tool, *key, c.as_ref())).collect::<Vec<_>>());
    out
}

/// \`py fp-gate manual|auto 账号…\`（当前工具的）：这次该不该查，一个账号一行：go，或者 原因<TAB>说法（recent：2 小时内查过；
/// done：这半天自动查过了；busy：别的设备、这台设备上的另一个检测正在查；admin：Team 给的账号，这台设备是成员；offline：联不上
/// 这台设备在的哪个 Team 的服务器）。顺带把别的设备查的结论拿过来（比这台的新时写进 fingerprint.json）
pub fn cmd_fp_gate(args: &[String]) -> R<()> {
    arity("cmd_fp_gate", args, 1, usize::MAX)?;
    let kind = if args[0] == "auto" { "auto" } else { "manual" };
    let (_, table, _) = crate::core::ctx::ctx()?;
    let tool = t();
    let items: Vec<(&'static Tool, String, V)> =
        args[1..].iter().map(|k| (tool, k.clone(), table.get(k).unwrap_or(V::None))).collect();
    let now = time();
    for g in gates(&items, kind) {
        match g {
            Gate::Go => out!("go"),
            g => out!("{}\t{}", g.why(), g.text(now)),
        }
    }
    Ok(())
}

// --- 自动检测 ------------------------------------------------------------------------------------------------------------

fn auto_state() -> Dict {
    fs::load_quiet(&fp_file(AUTO_FILE)).and_then(|v| v.as_dict()).unwrap_or_default()
}

fn save_auto(slot: f64, settled: bool, tried: f64, missed: &Dict) {
    let _ = fs::makedirs(&path::dirname(&fp_file(AUTO_FILE)));
    let _ = fs::save_json(
        &fp_file(AUTO_FILE),
        &V::Dict(dict! { "slot" => slot, "settled" => settled, "tried" => tried, "missed" => missed.clone() }),
        Some(0o600),
        false,
    );
}

/// 自动检测没检测成的一个账号（auto.json 的 missed）：这半天里试过几次，什么时候再试（None：这半天不再试了）
#[derive(Clone, Debug, PartialEq)]
struct Missed {
    n: usize,
    next: Option<f64>,
}

impl Missed {
    fn of(d: &Dict) -> Missed {
        let n = d.get("n").and_then(|v| v.as_int()).and_then(|n| usize::try_from(n).ok()).unwrap_or(1);
        Missed { n, next: d.get("next").and_then(|v| v.as_num()) }
    }

    fn to_v(&self) -> V {
        V::Dict(dict! { "n" => self.n, "next" => self.next.map_or(V::None, V::from) })
    }

    /// 到时候了没有
    fn due(&self, now: f64) -> bool {
        self.next.is_some_and(|t| t <= now)
    }
}

/// 一个账号这一轮以后：(这半天还要不要再来, 记下的没检测成的)。g 是这一轮完了再看的，asked：这一轮起过它的检测，was：以前记下的
fn after(g: &Gate, asked: bool, was: Option<Missed>, now: f64) -> (bool, Option<Missed>) {
    // 这半天的结论有了（别的设备查的也算）
    if matches!(g, Gate::Done { .. } | Gate::Recent { .. } | Gate::Admin { fresh: true, .. }) {
        return (false, None);
    }
    // 起过检测，还是没有结论：没检测成
    let missed = if asked {
        let n = was.map_or(0, |m| m.n) + 1;
        Some(Missed { n, next: AUTO_AGAIN.get(n - 1).map(|secs| now + secs) })
    } else {
        was
    };
    // 别的设备正在查、联不上 Team 的服务器（过一会儿再来查），成员设备上管理员设备这半天的结论还没拿到（再来拿）；该查的，没到再试的时候
    // 也要再来，不再试了的不用
    (*g != Gate::Go || missed.as_ref().is_none_or(|m| m.next.is_some()), missed)
}

/// 这台电脑醒着多久了（秒）：从上次醒来算，没睡过的从开机算。只有 Mac 会自己醒来一会儿又睡：别的机器不看（无穷大）
#[cfg(target_os = "macos")]
fn awake_for(now: f64) -> f64 {
    let at = |name: &std::ffi::CStr| {
        let mut tv = libc::timeval { tv_sec: 0, tv_usec: 0 };
        let mut len = std::mem::size_of::<libc::timeval>();
        // SAFETY: name 是 C 字符串，tv 是有效的可写内存，len 是它的大小
        let rc = unsafe { libc::sysctlbyname(name.as_ptr(), (&raw mut tv).cast(), &mut len, std::ptr::null_mut(), 0) };
        if rc == 0 {
            tv.tv_sec as f64 + f64::from(tv.tv_usec) / 1e6
        } else {
            0.0
        }
    };
    now - at(c"kern.waketime").max(at(c"kern.boottime"))
}

#[cfg(not(target_os = "macos"))]
fn awake_for(_now: f64) -> f64 {
    f64::INFINITY
}

/// 刚醒来（AWAKE_FIRST 以内；算出来是负的——钟往回拨过——不算）
fn just_woke(now: f64) -> bool {
    (0.0..env_secs("CCA_FP_AWAKE", AWAKE_FIRST)).contains(&awake_for(now))
}

/// 后台的不起：CCA_FP_AUTO=off（回归里默认关着）、还没有 config.json（刚装、cca restore 过了）
pub(super) fn off() -> bool {
    std::env::var("CCA_FP_AUTO").as_deref() == Ok("off") || !path::isfile(&CFG)
}

/// 隔一会儿在后台起一次自动检测（上报进程、查用量、会话结束时调）：这半天查完了、AUTO_RETRY 以内来过、电脑刚醒来时不起。静默
pub fn auto_kick() {
    if off() {
        return;
    }
    let st = auto_state();
    let now = time();
    let num = |k: &str| st.get(k).and_then(|v| v.as_num()).unwrap_or(0.0);
    if (num("slot") == slot_start(now) && st.truthy("settled")) || (0.0..AUTO_RETRY).contains(&(now - num("tried"))) {
        return;
    }
    if !just_woke(now) {
        spawn_background(&["_fp-auto"]);
    }
}

/// `cca _fp-auto`（auto_kick 在后台起的）：补删以前留下的检测会话，再把这半天还没查过的官方账号（这台设备上登录着的）查一遍
/// （一种工具一次 `cca [codex|agy] fingerprint --auto 账号…`）。别的设备占着的过一会儿再来（AUTO_RETRY）；没检测成的记下来，到时候再试
/// （AUTO_AGAIN）。同时只有一个
pub fn cmd_fp_auto(args: &[String]) -> R<()> {
    arity("cmd_fp_auto", args, 0, 0)?;
    let _ = fs::makedirs(&path::dirname(&fp_file(AUTO_FILE)));
    let Ok(lock) = std::fs::OpenOptions::new().append(true).create(true).open(fp_file("auto.lock")) else { return Ok(()) };
    // SAFETY: lock 开着，fd 有效
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Ok(());
    }
    let now = time();
    let slot = slot_start(now);
    // 这半天里没检测成的（上半天的不算了）
    let st = auto_state();
    let same = st.get("slot").and_then(|v| v.as_num()) == Some(slot);
    let missed = st.dict("missed").filter(|_| same).unwrap_or_default();
    save_auto(slot, false, now, &missed);
    clean::sweep();
    let mut items: Vec<(&'static Tool, String, V)> = Vec::new();
    for tool in tools() {
        let Some(table) = fs::load_quiet(&tool.table).and_then(|v| v.as_dict()) else { continue };
        let _using = Using::tool(tool);
        for (k, v) in table.items() {
            if is_api(&v) || tool.email(&k).map_or(true, |e| e.is_empty()) {
                continue; // 第三方 API 账号按用量付费：不自动查；这台设备上没登录的：别的设备查
            }
            items.push((tool, k.to_string(), v));
        }
    }
    let was = |tool: &Tool, key: &str| missed.dict(&slot_of(tool, key)).map(|d| Missed::of(&d));
    let mut gs = gates(&items, "auto");
    // 这一轮查的：该查的，以前没检测成的到了再试的时候
    let asked: Vec<bool> =
        items.iter().zip(&gs).map(|((tool, k, _), g)| *g == Gate::Go && was(tool, k).is_none_or(|m| m.due(now))).collect();
    for tool in tools() {
        let keys: Vec<String> = items
            .iter()
            .zip(&asked)
            .filter(|((t2, _, _), asked)| std::ptr::eq(*t2, tool) && **asked)
            .map(|((_, k, _), _)| k.clone())
            .collect();
        if keys.is_empty() {
            continue;
        }
        let mut argv: Vec<String> = vec![SELF_PATH.to_string()];
        if tool.name != "claude" {
            argv.push(tool.name.to_string());
        }
        argv.extend(["fingerprint".to_string(), "--auto".to_string()]);
        argv.extend(keys);
        let _ = Proc::new(argv).stdin(In::Null).stdout(Out::Null).stderr(Out::Null).timeout(6.0 * 3600.0).run();
    }
    // 查完再看一遍：还是该查的就是没检测成
    if asked.contains(&true) {
        gs = gates(&items, "auto");
    }
    let now = time();
    let mut pending = false;
    for (((tool, k, _), g), asked) in items.iter().zip(&gs).zip(&asked) {
        let (again, m) = after(g, *asked, was(tool, k), now);
        pending |= again;
        match m {
            Some(m) => missed.set(slot_of(tool, k), m.to_v()),
            None => {
                missed.pop(&slot_of(tool, k));
            }
        }
    }
    drop(lock);
    save_auto(slot, !pending, time(), &missed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_six_and_eighteen() {
        let at = |d: i32, h: i32, m: i32| mktime(2026, 12, d, h, m, 0, -1);
        assert_eq!(slot_start(at(5, 12, 30)), at(5, 6, 0));
        assert_eq!(slot_start(at(5, 6, 0)), at(5, 6, 0));
        assert_eq!(slot_start(at(5, 18, 1)), at(5, 18, 0));
        assert_eq!(slot_start(at(5, 5, 59)), at(4, 18, 0));
    }

    /// 自动检测没检测成：隔一阵再试，次数有限，都在这半天里
    #[test]
    fn a_failed_automatic_check_is_tried_again() {
        // 每次来都没检测成：隔半小时、2 小时、4 小时各再试一次，然后这半天不用再来
        let start = mktime(2026, 12, 5, 6, 5, 0, -1);
        let (mut now, mut was, mut tries) = (start, None::<Missed>, Vec::new());
        loop {
            let asked = was.as_ref().is_none_or(|m| m.due(now));
            if asked {
                tries.push((now - start) / 60.0);
            }
            let (again, m) = after(&Gate::Go, asked, was, now);
            was = m;
            if !again {
                break;
            }
            now += AUTO_RETRY;
        }
        assert_eq!(tries, [0.0, 30.0, 150.0, 390.0]);
        assert_eq!(was, Some(Missed { n: 4, next: None }));
        assert_eq!(slot_start(now), slot_start(start), "都在这半天里");

        let admin = |fresh: bool| Gate::Admin { team: "书房组".into(), fresh };
        let busy = Gate::Busy { by: "mini".into(), since: now, here: false, queued: false };
        let offline = Gate::Offline { team: "书房组".into() };
        let failed = |n: usize, next: Option<f64>| Some(Missed { n, next });
        let first = failed(1, Some(now + AUTO_RETRY));
        // 有结论了（这台设备查的、别的设备查的）：不记了，不用再来
        for g in [Gate::Done { last: Last::default() }, admin(true)] {
            assert_eq!(after(&g, true, None, now), (false, None), "{g:?}");
            assert_eq!(after(&g, false, first.clone(), now), (false, None), "{g:?}");
        }
        // 没起过检测的不算次数：别的设备在查、联不上服务器、还没拿到管理员设备的结论，过一会儿再来
        for g in [&busy, &offline, &admin(false)] {
            assert_eq!(after(g, false, None, now), (true, None), "{g:?}");
            assert_eq!(after(g, false, first.clone(), now), (true, first.clone()), "{g:?}");
        }
        // 起过了没有结论，这时别的设备在查、服务器联不上：一样算一次
        for g in [&Gate::Go, &busy, &offline] {
            assert_eq!(after(g, true, None, now), (true, first.clone()), "{g:?}");
        }
        // 开始时别的设备在查、查完了没有结论：轮到这台查
        assert_eq!(after(&Gate::Go, false, None, now), (true, None));
        // 存下、读回来一样；不再试了的到什么时候都不查
        for m in [Missed { n: 1, next: Some(1.5) }, Missed { n: 4, next: None }] {
            assert_eq!(Missed::of(&m.to_v().as_dict().unwrap()), m);
        }
        assert!(!Missed { n: 4, next: None }.due(f64::INFINITY));
        assert!(!first.unwrap().due(now) && failed(1, Some(now)).unwrap().due(now));
    }

    /// 从上次醒来（没睡过的从开机）算，不是从 1970 年算（sysctl 的名字写错了就是）
    #[cfg(target_os = "macos")]
    #[test]
    fn how_long_this_mac_has_been_awake() {
        let secs = awake_for(time());
        assert!((0.0..3650.0 * 86400.0).contains(&secs), "{secs}");
    }

    #[test]
    fn who_gets_to_check() {
        let now = mktime(2026, 12, 5, 12, 0, 0, -1);
        let last = |h: i32| Last { at: mktime(2026, 12, 5, h, 0, 0, -1), by: "mini".into(), kind: "auto".into() };
        // 主动：2 小时一次，自动、主动的都算
        assert_eq!(decide("manual", &Last::default(), None, false, now), Gate::Go);
        assert_eq!(decide("manual", &last(9), None, false, now), Gate::Go);
        assert_eq!(decide("manual", &last(11), None, false, now), Gate::Recent { last: last(11), next: last(13).at });
        // 自动：这半天（6 点起）查过的不再查
        assert_eq!(decide("auto", &last(5), None, false, now), Gate::Go);
        assert_eq!(decide("auto", &last(7), None, false, now), Gate::Done { last: last(7) });
        // 别的设备占着：等它；占着的过时了、是这台自己的：照常
        let c = Claim { by: "mini".into(), at: now - 60.0, until: now + 600.0, kind: "auto".into() };
        assert_eq!(
            decide("manual", &Last::default(), Some(&c), false, now),
            Gate::Busy { by: "mini".into(), since: now - 60.0, here: false, queued: false }
        );
        assert_eq!(decide("manual", &Last::default(), Some(&c), true, now), Gate::Go);
        let old = Claim { until: now - 1.0, ..c };
        assert_eq!(decide("auto", &last(5), Some(&old), false, now), Gate::Go);
        // 说法
        let r = decide("manual", &last(11), None, false, now);
        assert_eq!(r.why(), "recent");
        assert_eq!(r.text(now), "11:00 在 mini 上检测过，13:00 以后可以再检测");
        assert_eq!(Gate::Busy { by: "mini".into(), since: now, here: false, queued: false }.text(now), "mini 正在检测这个账号");
        assert_eq!(Gate::Busy { by: "mini".into(), since: now, here: true, queued: false }.text(now), "这个账号正在检测");
        assert_eq!(Gate::Busy { by: "mini".into(), since: now, here: true, queued: true }.text(now), "这个账号在排队等着检测");
    }

    #[test]
    fn counted_checks() {
        let models = |vs: &[&str]| List::from_vec(vs.iter().map(|v| V::Dict(dict! { "verdict" => *v })).collect());
        assert!(counts(&models(&["ok", "failed"])));
        assert!(counts(&models(&["limit", "login"])));
        assert!(counts(&models(&["unavailable", "unavailable"])));
        assert!(!counts(&models(&["login", "failed"])));
        assert!(!counts(&models(&[])));
    }

    #[test]
    fn records_round_trip() {
        let salt = "ab".repeat(16);
        let s = Shared {
            hub: &Hub {
                kind: crate::cmd::hub::HubKind::Team(crate::cmd::hub::TeamTag::new(&"0".repeat(32)).unwrap()),
                cfg: Dict::new(),
            },
            aid: "0".repeat(32),
            keys: team_keys(&salt, LABEL).unwrap(),
        };
        let rec = Rec {
            last: Last { at: 1.5, by: "mini".into(), kind: "manual".into() },
            result: Some(dict! { "checked_epoch" => 1.5, "models" => List::new() }),
            claim: Some(Claim { by: "air".into(), at: 2.0, until: 3.0, kind: "auto".into() }),
        };
        let blob = seal(&s, &rec).unwrap();
        assert_eq!(blob.str("c").unwrap().len() % 4, 0);
        let back = open(&s, &V::Dict(blob.clone())).unwrap();
        assert_eq!(back.last, rec.last);
        assert_eq!(back.claim, rec.claim);
        // 别的账号的编号解不开
        let other = Shared { aid: "1".repeat(32), ..s };
        assert!(open(&other, &V::Dict(blob)).is_none());
    }
}
