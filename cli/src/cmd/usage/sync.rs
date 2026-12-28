//! 额度在 Team 的设备之间同步（docs/dev/usage.md「额度同步」）。Team 给的账号，哪台设备查到了额度就往那个 Team 的同步服务器上放一份
//! （密文，服务器解不开），别的设备拿过来：没登录这个账号、没装这个工具的设备，列表、用量表、App、手机上一样看得到。
//!
//! - 放：登录着这个账号的设备，手里最近查到的（`usage_cached`：cca 查的、Claude Code 自己查的都算）比服务器上的新就放。cca 刚查完的
//!   马上放（`push_kick`），没放成的隔一会儿再试（AGAIN），平时对一遍时也补
//! - 拿：隔几分钟对一遍（`sync_kick`，presence.rs 的 `records_kick` 起，和模型检测的结果、账号风控的记录一起），记进
//!   ~/.cca/presence/team.<编号>.usage.json（App 看着它）；`cca usage` 要查这台设备上没登录的账号时先拿一次（`pull`）
//! - 用：usage.rs 的 `usage_latest` 在手里的和同步来的里面取新的
//!
//! 一个账号在一台服务器上只有一份（`keys`，和记下的 API key、模型检测的结论放在一处，编号不一样），谁查到的新就是谁的。
//! 不是 Team 给的（这台设备自己的官方账号、第三方 API 账号）不同步。

use super::{
    cell_text, groups_add, usage_cached, usage_entry, usage_row, usage_table_lines, weeks_add, weeks_file, weeks_record_at, Cached,
};
use crate::cmd::arity;
use crate::cmd::fingerprint::limit::{account_dir, env_secs};
use crate::cmd::gui::login_code;
use crate::cmd::hub::{hub_of, hubs, Hub};
use crate::cmd::keyshare::{blob_ad, blob_open, blob_seal, is_num, keys_get, keys_put, team_keys, Kept};
use crate::cmd::presence::{flock, flock_within, presence_aid, spawn_background, PRESENCE_DIR};
use crate::cmd::remote::{clean, machine_name, status_kick};
use crate::core::base::{CFG, RO};
use crate::core::model::{acct_id, parse_key};
use crate::core::policy::policy_sources;
use crate::core::team::load_team;
use crate::core::tool::{t, tools, Tool, Using};
use crate::dict;
use crate::out;
use crate::py::fs::{self, load_quiet, save_json};
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::time::{monotonic, sleep, time};
use crate::py::zlib::{compress, decompress_limited};
use crate::py::{exit, json, R};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// 服务器上那一份的编号、密钥、认证的标签
const LABEL: &str = "cca-usage-v1";
/// 明文补齐到它的整数倍：服务器看不出额度有几项
const PAD: usize = 1024;
/// 一份的明文最多这么大：服务器一份只收 8192 个 base64 字符（MAX_KEY_BLOB）。真的额度压缩以后 1 KB 上下
const MAX: usize = 6144;
/// 解压以后最多这么大
const MAX_JSON: usize = 64 * 1024;
/// 离上一轮不到这么久不再对（几处都会来起；App 开着账号页时一分钟来一次，要比它短）。CCA_USAGE_SYNC 只给测试用（AGAIN 也用它）
const GAP: f64 = 45.0;
/// 刚查到的没放成时在后台接着试：每一次先隔这么久
const AGAIN: [f64; 4] = [5.0, 20.0, 60.0, 300.0];
/// 一个请求最多等多久（秒）
const TIMEOUT: i64 = 15;
/// `cca usage` 等别的设备刚查的最多等多久（和各账号的查询同时进行）
const PULL_WAIT: f64 = 5.0;
/// 刚拿过、刚对过的不到这么久不再拿（一次刷新三种工具各跑一条 cca usage）
const PULL_GAP: f64 = 10.0;
/// 刚查到的要放时，等正在跑的那一轮最多这么久
const TURN_WAIT: f64 = 60.0;
/// 差不到这么多秒的算一样新：别的设备什么时候查的是照「放了多久」倒推的，每次算出来有一两秒出入
const SAME: f64 = 2.0;
/// 额度里的一段文字（模型名、分组的说明）最多几个字；嵌套最多几层
const TEXT_MAX: usize = 400;
const DEPTH: usize = 12;
/// PRESENCE_DIR 里（各台服务器的是 team.<编号>.usage.json）：{"version": 1, "accounts": {"工具:账号目录名": Rec}}
const FILE: &str = "usage.json";
/// PRESENCE_DIR 里：{"tried": 上一轮什么时候开始的, "synced": 上次每台服务器都问到、放上去了的那一轮什么时候开始的, "failed": 上一轮没成的
/// Team, "pulled": 上次只拿不放（pull）是什么时候}。查「怎么没同步」看它
const STATE: &str = "usage-sync.json";
const TIERS: [&str; 4] = ["entry", "standard", "advanced", "premium"];

/// 同步来的一份额度
#[derive(Clone, Debug)]
struct Rec {
    /// 什么时候查的（照这台设备的钟）
    at: f64,
    /// 放上去的那台设备自己记的时间：只拿来认是不是同一份
    raw: f64,
    /// 哪台设备查的；这台设备自己放上去的是空的
    by: String,
    /// 那台设备登录的是哪个账号（who_tag）
    who: String,
    /// 那台设备上看到的套餐、档位：这台设备没登录时照它显示
    plan: String,
    tier: &'static str,
    rl: Dict,
}

impl Rec {
    /// 服务器上的一份（明文 {"v": 1, "at": 什么时候查的, "sent": 什么时候放的, "by", "who", "plan", "tier", "usage"}，at、sent 照那台设备的钟）。
    /// 什么时候查的照「查完多久放的、放了多久了」倒推：两台设备的钟差多少都不要紧。这台设备自己放的、服务器没说放了多久的照原来记的
    fn of_wire(d: &Dict, kept: &Kept, now: f64) -> Option<Rec> {
        if !d.get("v").is_some_and(|v| v.py_eq(&V::Int(1))) {
            return None;
        }
        let (raw, sent) = (secs(d, "at")?, secs(d, "sent")?);
        let at = match kept.age.filter(|_| !kept.me) {
            Some(age) => now - age - (sent - raw).max(0.0),
            None => raw.min(now),
        };
        let by = if kept.me {
            String::new()
        } else {
            Some(word(d, "by")).filter(|b| !b.is_empty()).unwrap_or_else(|| "别的设备".into())
        };
        let V::Dict(rl) = tidy(d.get("usage")?, DEPTH)? else { return None };
        (at > 0.0).then(|| Rec { at, raw, by, who: word(d, "who"), plan: word(d, "plan"), tier: tier_of(d), rl })
    }

    /// 存在这台设备上的那一份（FILE）
    fn of_file(d: &Dict) -> Option<Rec> {
        Some(Rec {
            at: secs(d, "at")?,
            raw: secs(d, "raw")?,
            by: word(d, "by"),
            who: word(d, "who"),
            plan: word(d, "plan"),
            tier: tier_of(d),
            rl: d.dict("utilization")?,
        })
    }

    fn to_file(&self) -> Dict {
        dict! {
            "at" => self.at, "raw" => self.raw, "by" => self.by.as_str(), "who" => self.who.as_str(), "plan" => self.plan.as_str(),
            "tier" => self.tier, "utilization" => &self.rl,
        }
    }

    fn cached(&self) -> Cached {
        Cached { at: self.at, rl: self.rl.clone(), by: self.by.clone(), plan: self.plan.clone(), tier: self.tier }
    }

    /// 列表、用量表、App 的接口都用得了它吗：写坏了的不记，不然这台设备上的 cca ls、_gui state 整个出错。key 是当前工具的账号
    fn usable(&self, key: &str, now: f64) -> bool {
        let all = || -> R<()> {
            let mut row = usage_row(key, self.plan.as_str())?;
            (row.source, row.at, row.by, row.rl) = ("cache", Some(self.at), self.by.clone(), self.rl.clone());
            usage_entry(&row, now)?;
            usage_table_lines(std::slice::from_ref(&row), now, "80", false, &[])?;
            cell_text(Some(&self.cached()), now)?;
            weeks_add(&mut Vec::new(), &self.rl, self.at)?;
            groups_add(&mut Vec::new(), &self.rl, self.at)?;
            Ok(())
        };
        all().is_ok()
    }
}

/// 正的、有限的秒数
fn secs(d: &Dict, k: &str) -> Option<f64> {
    d.get(k).filter(is_num).and_then(|v| v.as_num()).filter(|x| x.is_finite() && *x > 0.0)
}

/// 别的设备写的一个短名字（设备、套餐）
fn word(d: &Dict, k: &str) -> String {
    d.str(k).map(|s| clean(&s, 48)).unwrap_or_default()
}

fn tier_of(d: &Dict) -> &'static str {
    d.str("tier").and_then(|s| TIERS.iter().copied().find(|t| *t == &*s)).unwrap_or("")
}

/// 别的设备放上来的额度里的文字都过一道 `clean`（去掉控制字符、限制长度）：终端、App、手机上都要显示。套得太深的不要
fn tidy(v: V, depth: usize) -> Option<V> {
    Some(match v {
        V::Str(s) => V::from(clean(&s, TEXT_MAX)),
        V::List(l) if depth > 0 => V::from(l.items().into_iter().map(|x| tidy(x, depth - 1)).collect::<Option<Vec<V>>>()?),
        V::Dict(d) if depth > 0 => {
            let out = Dict::new();
            for (k, x) in d.items() {
                out.set(clean(&k, TEXT_MAX), tidy(x, depth - 1)?);
            }
            V::Dict(out)
        }
        V::List(_) | V::Dict(_) => return None,
        other => other,
    })
}

/// 登录的是哪个账号（Tool::who：同一个邮箱在几个工作区里额度各是各的）的摘要，只拿来比一不一样。没登录、看不出来是空的
fn who_tag(salt: &str, key: &str) -> String {
    let Some(who) = t().who(key).ok().and_then(|w| w.as_str().map(|s| s.to_string())).filter(|s| !s.is_empty()) else {
        return String::new();
    };
    presence_aid(salt, &format!("{LABEL}:who:{}", t().name), &who).map(|h| h[..16].to_string()).unwrap_or_default()
}

/// 登录的是不是同一个账号。有一边看不出来的也算（同 usage_pick：没写是谁的缓存照用）
fn same_who(a: &str, b: &str) -> bool {
    a.is_empty() || b.is_empty() || a == b
}

/// 封好的一份：zlib 压缩，前面 4 字节是压缩后的长度，补零到 PAD 的整数倍。放不下（MAX）是 None：那个账号的不同步
fn seal(salt: &str, aid: &str, doc: &Dict) -> Option<Dict> {
    let z = compress(&json::dumps(&V::Dict(doc.clone()), json::Fmt::new().utf8().compact()).into_bytes(), 6);
    let mut pt = (z.len() as u32).to_be_bytes().to_vec();
    pt.extend_from_slice(&z);
    pt.resize(pt.len().div_ceil(PAD) * PAD, 0);
    if pt.len() > MAX {
        return None;
    }
    Some(blob_seal(&team_keys(salt, LABEL).ok()?, &blob_ad(&[LABEL, aid]).ok()?, &pt))
}

fn open(salt: &str, aid: &str, blob: &V) -> Option<Dict> {
    let pt = blob_open(&team_keys(salt, LABEL).ok()?, &blob_ad(&[LABEL, aid]).ok()?, blob)?;
    let len = u32::from_be_bytes(pt.get(..4)?.try_into().ok()?) as usize;
    let (raw, more) = decompress_limited(pt.get(4..4usize.checked_add(len)?)?, MAX_JSON)?;
    json::loads(std::str::from_utf8(&raw).ok().filter(|_| !more)?).ok()?.as_dict()
}

// --- 用 ----------------------------------------------------------------------------------------------------------------------

/// 同步来的额度（各个 Team 的 FILE），一条命令读一次
#[derive(Default)]
pub struct Synced(HashMap<String, (Rec, String)>);

impl Synced {
    pub fn load() -> Synced {
        Synced::of(&hubs().unwrap_or_default())
    }

    /// hubs 是这台设备用得了的同步服务器（退出了的 Team、关着设备统计时不算）。只读
    pub fn of(hubs: &[Hub]) -> Synced {
        let mut out: HashMap<String, (Rec, String)> = HashMap::new();
        for h in hubs {
            for (slot, r) in recs(&path::join(&PRESENCE_DIR, &h.file(FILE))) {
                if out.get(&slot).is_none_or(|(old, _)| r.at > old.at) {
                    out.insert(slot, (r, h.salt()));
                }
            }
        }
        Synced(out)
    }

    /// 当前工具的这个账号的。here：这台设备上登录着它——只认和这台设备登录的是同一个账号的
    pub(super) fn get(&self, key: &str, here: bool) -> Option<Cached> {
        let (r, salt) = self.0.get(&slot(key))?;
        (!here || same_who(&r.who, &who_tag(salt, key))).then(|| r.cached())
    }
}

/// FILE 里这个账号（当前工具的）的位置：按账号目录名，改别名不变
fn slot(key: &str) -> String {
    format!("{}:{}", t().name, acct_id(key, t()))
}

fn recs(file: &str) -> Vec<(String, Rec)> {
    let all = load_quiet(file).and_then(|v| v.as_dict()).and_then(|d| d.dict("accounts")).unwrap_or_default();
    all.items().into_iter().filter_map(|(k, v)| Some((k.to_string(), Rec::of_file(&v.as_dict()?)?))).collect()
}

/// 换掉 FILE 的内容；没变就不写（App 看着它，变了就重读 _gui state）。写了是 true
fn save_recs(file: &str, list: &[(String, Rec)]) -> bool {
    let accounts = Dict::new();
    for (k, r) in list {
        accounts.set(k.as_str(), r.to_file());
    }
    let doc = V::Dict(dict! { "version" => 1, "accounts" => accounts });
    let was = load_quiet(file).map_or_else(String::new, |v| json::dumps(&v, json::LINE));
    if json::dumps(&doc, json::LINE) == was || (list.is_empty() && was.is_empty()) {
        return false;
    }
    save_json(file, &doc, Some(0o600), false).is_ok()
}

// --- 对一遍 --------------------------------------------------------------------------------------------------------------------

/// 要对的一个账号
struct Item<'a> {
    tool: &'static Tool,
    key: String,
    slot: String,
    hub: &'a Hub,
    aid: String,
    /// 这台设备上登录着它时：登录的是哪个账号（who_tag）、手里最近查到的
    who: String,
    here: bool,
    local: Option<Cached>,
}

impl Item<'_> {
    /// 同步来的这一份要不要记下（had：已经记着的）。登录着的只要同一个账号的、比手里新的（别的工作区的显示不了，还会把记着的顶掉；退出登录
    /// 以后，下一轮再记）；已经记着的是同一份、更新的不动
    fn wants(&self, r: &Rec, had: Option<&Rec>) -> bool {
        let newer = || self.local.as_ref().is_none_or(|c| c.at + SAME < r.at);
        if self.here && !(same_who(&r.who, &self.who) && newer()) {
            return false;
        }
        had.filter(|h| !self.here || same_who(&h.who, &self.who)).is_none_or(|h| r.at > h.at && (r.raw, &r.by) != (h.raw, &h.by))
    }

    /// 手里的要不要放上去（kept：服务器上有没有一份；got：它解开以后）：服务器上还没有，或者手里的新。解不开的不去盖掉（更新的 cca 换了写法）
    fn gives(&self, kept: bool, got: Option<&Rec>) -> bool {
        let Some(c) = &self.local else { return false };
        match got {
            None => !kept,
            Some(r) if r.by.is_empty() => c.at > r.raw,
            Some(r) => c.at > r.at + SAME,
        }
    }

    /// 手里的那一份（放上去的明文）。me：这台设备在那台服务器上叫什么。这台设备看不出套餐时照服务器上原来那一份（got）的：Antigravity 的登录
    /// 信息里没有，只有开过会话的设备知道
    fn doc(&self, c: &Cached, got: Option<&Rec>, me: &str, now: f64) -> Dict {
        let sub = c.rl.get("plan").filter(|p| p.truthy()).unwrap_or(V::None);
        let mut plan = self.tool.plan(&self.key, &sub).ok().filter(|p| p != "—").unwrap_or_default();
        let mut tier = if plan.is_empty() { "" } else { self.tool.plan_tier(&self.key, &sub).unwrap_or("") };
        if let Some(r) = got.filter(|r| plan.is_empty() && same_who(&r.who, &self.who)) {
            (plan, tier) = (r.plan.clone(), r.tier);
        }
        dict! {
            "v" => 1, "at" => c.at, "sent" => now, "by" => me, "who" => self.who.as_str(), "plan" => plan, "tier" => tier, "usage" => &c.rl,
        }
    }
}

/// 三种工具的账号表里经各个 Team 同步的账号（这台设备上没登录的也要）
fn items(hs: &[Hub]) -> Vec<Item<'_>> {
    let mut out = Vec::new();
    for tool in tools() {
        let Some(table) = load_quiet(&tool.table).and_then(|v| v.as_dict()) else { continue };
        let _using = Using::tool(tool);
        let src = policy_sources(tool);
        for (k, v) in table.items() {
            let Some(hub) = hub_of(hs, &src, &k, &v) else { continue };
            let salt = hub.salt();
            let Ok(aid) = presence_aid(&salt, &format!("{LABEL}:{}", tool.name), &parse_key(&k).1) else { continue };
            let here = here(&k);
            out.push(Item {
                tool,
                slot: slot(&k),
                hub,
                aid,
                who: if here { who_tag(&salt, &k) } else { String::new() },
                here,
                local: if here { usage_cached(&k).ok().flatten() } else { None },
                key: k.to_string(),
            });
        }
    }
    out
}

/// 对一轮：（同步来的有没有变，没问到、没放成的 Team）。put 是假的只拿不放；until（monotonic）以前要问完
fn round(put: bool, until: Option<f64>) -> (bool, Vec<String>) {
    let hs = hubs().unwrap_or_default();
    let all = items(&hs);
    let (mut changed, mut failed) = (false, Vec::new());
    for h in &hs {
        let list: Vec<&Item> = all.iter().filter(|i| std::ptr::eq(i.hub, h)).collect();
        let file = path::join(&PRESENCE_DIR, &h.file(FILE));
        if list.is_empty() {
            if path::exists(&file) {
                changed |= save_recs(&file, &[]); // 这个 Team 不再给账号了
            }
            continue;
        }
        let name = h.cfg.at("name").py_str();
        let timeout = until.map_or(TIMEOUT, |t| (t - monotonic()).ceil().clamp(0.0, TIMEOUT as f64) as i64);
        let aids: Vec<&str> = list.iter().map(|i| i.aid.as_str()).collect();
        let Some((kept, me)) = Some(timeout).filter(|t| *t > 0).and_then(|t| keys_get(&h.cfg, &aids, t)) else {
            failed.push(name);
            continue;
        };
        if !path::isfile(&CFG) || load_team(&h.kind.team()).is_none() {
            continue; // 问的这一会儿里 cca restore 了、退出了这个 Team：别把删掉的文件写回来
        }
        let (now, salt, me) = (time(), h.salt(), if me.is_empty() { machine_name() } else { me });
        let had: HashMap<String, Rec> = recs(&file).into_iter().collect();
        let (mut keep, mut give) = (Vec::new(), Vec::new());
        for i in list {
            let _using = Using::tool(i.tool);
            let had = had.get(&i.slot);
            let there = kept.get(&i.aid);
            let got = there.and_then(|k| Rec::of_wire(&open(&salt, &i.aid, &k.blob)?, k, now));
            let new = got.as_ref().filter(|r| i.wants(r, had) && r.usable(&i.key, now));
            if let Some(r) = new {
                // 每周用量也记上（App 的「每周用量」）：换了登录的账号（别的工作区）的不混在一起记
                let same = i.here || had.is_none_or(|h| same_who(&h.who, &r.who));
                let weeks = weeks_file(&i.key);
                if same && !r.by.is_empty() && account_dir(i.tool, &i.key, &path::dirname(&weeks)) {
                    let _ = weeks_record_at(&weeks, &r.rl, r.at);
                }
            }
            if let Some(r) = new.or(had) {
                keep.push((i.slot.clone(), r.clone()));
            }
            if let Some(c) = i.local.as_ref().filter(|_| put && i.gives(there.is_some(), got.as_ref())) {
                give.extend(seal(&salt, &i.aid, &i.doc(c, got.as_ref(), &me, now)).map(|b| (i.aid.clone(), b)));
            }
        }
        changed |= save_recs(&file, &keep);
        if !give.is_empty() && !keys_put(&h.cfg, &give, TIMEOUT) {
            failed.push(name);
        }
    }
    (changed, failed)
}

// --- 什么时候对 ------------------------------------------------------------------------------------------------------------------

fn state() -> Dict {
    load_quiet(&path::join(&PRESENCE_DIR, STATE)).and_then(|v| v.as_dict()).unwrap_or_default()
}

fn save_state(st: &Dict) {
    if path::isfile(&CFG) {
        let _ = save_json(&path::join(&PRESENCE_DIR, STATE), &V::Dict(st.clone()), Some(0o600), false);
    }
}

fn at(st: &Dict, k: &str) -> f64 {
    st.get(k).and_then(|v| v.as_num()).unwrap_or(0.0)
}

/// 离上一轮够久了（钟往回拨过的也算）
fn due(st: &Dict, now: f64) -> bool {
    !(0.0..env_secs("CCA_USAGE_SYNC", GAP)).contains(&(now - at(st, "tried")))
}

/// 这条命令已经起过一轮了（push_kick）：records_kick 接着来的不再起第二个进程
static PUSHING: AtomicBool = AtomicBool::new(false);

/// 在后台对一遍（不到时候、这台设备不在哪个 Team 里就不起）。静默
pub fn sync_kick() {
    if *RO || PUSHING.load(Ordering::Relaxed) || !due(&state(), time()) || hubs().unwrap_or_default().is_empty() {
        return;
    }
    spawn_background(&["_usage-sync"]);
}

/// 刚查到了当前工具的这几个账号的额度（cca usage、重置额度）：在后台马上放上去给别的设备。没有 Team 给的就不起。静默
pub fn push_kick(keys: &[&str]) {
    if *RO || keys.is_empty() {
        return;
    }
    let hs = hubs().unwrap_or_default();
    if hs.is_empty() {
        return;
    }
    let (src, table) = (policy_sources(t()), load_quiet(&t().table).and_then(|v| v.as_dict()).unwrap_or_default());
    if keys.iter().any(|k| table.get(k).is_some_and(|v| hub_of(&hs, &src, k, &v).is_some())) {
        PUSHING.store(true, Ordering::Relaxed);
        spawn_background(&["_usage-sync", "push"]);
    }
}

/// py usage-sync：后台的 `cca _usage-sync` 对一遍；push 是刚查到了额度，马上对，没成时隔一会儿再试；下面两样是 cca usage 用的，等到拿完
/// （账号是当前工具的）。没对成、没拿到都不说：下一轮再来
/// - pull 账号…：和查询同时跑，里面有这台设备上没登录的就拿一次
/// - away 工具的命令 账号…：这几个账号这台设备上一个都查不了（没装这个工具：命令是空的；或者都没登录）吗？是就拿一次，退出码 0，各账号
///   查不了的原因一行一个（原因、制表符、说明，和 bash 的 usage_one 记的一样）；查得了的是 1，没装工具、也没有同步来的也是 1（bash 说怎么装）
pub fn cmd_usage_sync(args: &[String]) -> R<()> {
    match args.first().map(String::as_str) {
        Some("pull") => {
            arity("cmd_usage_sync", args, 2, usize::MAX)?;
            if args[1..].iter().any(|k| !here(k)) {
                pull();
            }
        }
        Some("away") => {
            arity("cmd_usage_sync", args, 3, usize::MAX)?;
            return away(args[1].is_empty(), &args[2..]);
        }
        Some("push") => {
            arity("cmd_usage_sync", args, 1, 1)?;
            push();
        }
        _ => {
            arity("cmd_usage_sync", args, 0, 0)?;
            once(None);
        }
    }
    Ok(())
}

/// 这台设备上登录着当前工具的这个账号
fn here(key: &str) -> bool {
    login_code(key).is_ok_and(|c| c == "logged_in")
}

fn away(no_tool: bool, keys: &[String]) -> R<()> {
    let mut why = Vec::new();
    for k in keys {
        why.push(match login_code(k)? {
            _ if no_tool => "noclient\t".to_string(),
            "logged_out" => "login\t".to_string(),
            "email_mismatch" => format!("mismatch\t{}", t().email(k)?),
            _ => return exit(1),
        });
    }
    pull();
    let synced = Synced::load();
    if no_tool && !keys.iter().any(|k| synced.get(k, here(k)).is_some()) {
        return exit(1);
    }
    out!("{}", why.join("\n"));
    Ok(())
}

fn locked(name: &str, wait: f64) -> Option<std::fs::File> {
    let _ = fs::makedirs_mode(&PRESENCE_DIR, 0o700);
    let lock = std::fs::OpenOptions::new().append(true).create(true).open(path::join(&PRESENCE_DIR, name)).ok()?;
    let mine = if wait > 0.0 { flock_within(&lock, wait).unwrap_or(false) } else { flock(&lock, libc::LOCK_EX | libc::LOCK_NB) };
    mine.then_some(lock)
}

/// 对一遍；每台服务器都成了是 true。同时只有一个。asked 是 None（平时的）：刚对过的、别处正在对的不再对；刚查到了额度的（asked 是什么时候）
/// 等正在跑的那一轮跑完，那时以后又有一轮开始了的，它已经带上了
fn once(asked: Option<f64>) -> bool {
    if *RO || !path::isfile(&CFG) {
        return true; // cca restore 过了：别把 ~/.cca 建回来
    }
    let Some(_lock) = locked("usage-sync.lock", if asked.is_some() { TURN_WAIT } else { 0.0 }) else { return false };
    let (st, now) = (state(), time());
    if asked.map_or(!due(&st, now), |from| (from..=now).contains(&at(&st, "tried"))) {
        return at(&st, "synced") >= at(&st, "tried");
    }
    st.set("tried", now);
    save_state(&st);
    let (changed, failed) = round(true, None);
    if failed.is_empty() {
        st.set("synced", now);
        st.pop("failed");
    } else {
        st.set("failed", failed.iter().map(|n| V::from(n.as_str())).collect::<Vec<V>>());
    }
    save_state(&st);
    if changed {
        status_kick(); // 手机上的账号跟着换（App 看着 FILE）
    }
    failed.is_empty()
}

fn push() {
    let asked = time();
    if once(Some(asked)) {
        return;
    }
    // 没放成：隔一会儿再试。在等着再试的只要一个
    let Some(_lock) = locked("usage-retry.lock", 0.0) else { return };
    for wait in AGAIN {
        sleep(env_secs("CCA_USAGE_SYNC", wait));
        // 这一会儿里别处对过一遍、都成了：那一份也放上去了
        if at(&state(), "synced") > asked || once(Some(time())) {
            break;
        }
    }
}

fn pull() {
    if *RO || !path::isfile(&CFG) || hubs().unwrap_or_default().is_empty() {
        return;
    }
    let until = monotonic() + PULL_WAIT;
    let Some(_lock) = locked("usage-sync.lock", PULL_WAIT) else { return };
    let (st, now) = (state(), time());
    if [at(&st, "pulled"), at(&st, "synced")].iter().any(|x| (0.0..PULL_GAP).contains(&(now - x))) {
        return;
    }
    let (changed, failed) = round(false, Some(until));
    if failed.is_empty() {
        st.set("pulled", now);
        save_state(&st);
    }
    if changed {
        status_kick();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::tool::{agy, claude, codex};

    const NOW: f64 = 1_800_000_000.0;
    const SALT: &str = "00112233445566778899aabbccddeeff";

    fn d(text: &str) -> Dict {
        json::loads(text).expect("是 JSON").as_dict().expect("是个对象")
    }

    /// Claude 的一份额度：5 小时 13%、本周 41%
    fn rl() -> Dict {
        d(r#"{"five_hour": {"utilization": 13, "resets_at": "2027-01-15T10:00:00Z"},
              "seven_day": {"utilization": 41, "resets_at": "2027-01-18T10:00:00Z"}}"#)
    }

    fn wire(at: f64, sent: f64) -> Dict {
        dict! { "v" => 1, "at" => at, "sent" => sent, "by" => "mini", "who" => "aa", "plan" => "Max 20x", "tier" => "premium", "usage" => rl() }
    }

    fn kept(me: bool, age: Option<f64>) -> Kept {
        Kept { blob: V::None, me, age }
    }

    fn rec(at: f64, by: &str, who: &str) -> Rec {
        Rec { at, raw: at, by: by.into(), who: who.into(), plan: "Pro".into(), tier: "standard", rl: rl() }
    }

    fn local(at: f64) -> Option<Cached> {
        Some(Cached { at, rl: rl(), ..Cached::default() })
    }

    #[test]
    fn sealed_and_opened() {
        let doc = wire(NOW - 60.0, NOW);
        let aid = presence_aid(SALT, "cca-usage-v1:claude", "Alice@Example.com").unwrap();
        assert_eq!(aid, presence_aid(SALT, "cca-usage-v1:claude", "alice@example.com").unwrap(), "邮箱不分大小写");
        let blob = V::Dict(seal(SALT, &aid, &doc).expect("放得下"));
        let same = |x: Option<Dict>| x.is_some_and(|x| V::Dict(x).py_eq(&V::Dict(doc.clone())));
        assert!(same(open(SALT, &aid, &blob)));
        // 盐不一样（别的 Team）、换了账号的编号：解不开
        assert!(open("ff112233445566778899aabbccddeeff", &aid, &blob).is_none());
        assert!(open(SALT, &presence_aid(SALT, "cca-usage-v1:codex", "alice@example.com").unwrap(), &blob).is_none());
        // 补齐过：服务器看不出额度有几项
        let len = |doc: &Dict| json::dumps(&V::Dict(seal(SALT, &aid, doc).unwrap()), json::LINE).len();
        let more = wire(NOW - 60.0, NOW);
        more.set("usage", d(r#"{"five_hour": {"utilization": 13}}"#));
        assert_eq!(len(&doc), len(&more));
        // 放不下的不放
        let noise: String =
            (0..20_000u32).filter_map(|i| char::from_u32(0x4e00 + i.wrapping_mul(2_654_435_761) % 20_000)).collect();
        more.set("usage", dict! { "x" => noise });
        assert!(seal(SALT, &aid, &more).is_none());
    }

    #[test]
    fn asked_when_by_whose_clock() {
        let read = |doc: &Dict, k: Kept| Rec::of_wire(doc, &k, NOW);
        // 别的设备：查完 30 秒放的，放了 100 秒了。它的钟快一小时、慢一天也一样
        for skew in [0.0, 3600.0, -86_400.0] {
            let r = read(&wire(NOW - 130.0 + skew, NOW - 100.0 + skew), kept(false, Some(100.0))).unwrap();
            assert_eq!((r.at, r.by.as_str(), r.plan.as_str(), r.tier), (NOW - 130.0, "mini", "Max 20x", "premium"));
            assert_eq!(r.raw, NOW - 130.0 + skew, "是不是同一份照它自己记的认");
        }
        // 这台设备自己放的照原来记的，不说是哪台；服务器没说放了多久的也照原来记的，不会比现在还晚
        let mine = read(&wire(NOW - 130.0, NOW - 100.0), kept(true, Some(99.0))).unwrap();
        assert_eq!((mine.at, mine.by.as_str()), (NOW - 130.0, ""));
        assert_eq!(read(&wire(NOW - 130.0, NOW - 100.0), kept(false, None)).unwrap().at, NOW - 130.0);
        assert_eq!(read(&wire(NOW + 500.0, NOW + 500.0), kept(false, None)).unwrap().at, NOW);
        // 名字是空的也说得出是别的设备查的
        let anon = wire(NOW - 130.0, NOW - 100.0);
        anon.set("by", "");
        assert_eq!(read(&anon, kept(false, Some(100.0))).unwrap().by, "别的设备");
        // 不认的：别的写法、没有时间、额度不是一个对象、套得太深
        for (k, v) in [("v", V::Int(2)), ("at", V::from("x")), ("sent", V::Float(f64::NAN)), ("usage", V::from("x"))] {
            let bad = wire(NOW - 130.0, NOW - 100.0);
            bad.set(k, v);
            assert!(read(&bad, kept(false, Some(0.0))).is_none(), "{k}");
        }
        let deep = wire(NOW - 130.0, NOW - 100.0);
        deep.set("usage", (0..DEPTH + 1).fold(Dict::new(), |inner, _| dict! { "x" => inner }));
        assert!(read(&deep, kept(false, Some(0.0))).is_none());
    }

    #[test]
    fn words_from_other_devices_are_cleaned() {
        let doc = wire(NOW - 130.0, NOW - 100.0);
        doc.set("by", format!("mi\x1b[31mni\n{}", "x".repeat(100)));
        doc.set("tier", "root");
        let model = dict! { "display_name" => "Fa\x1b[2Jble\u{202e}", "utilization" => 5 };
        doc.set("usage", dict! { "model_scoped" => vec![V::Dict(model)] });
        let r = Rec::of_wire(&doc, &kept(false, Some(0.0)), NOW).unwrap();
        assert!(r.by.starts_with("mi") && r.by.chars().count() <= 48 && !r.by.chars().any(|c| c.is_control()), "{:?}", r.by);
        assert_eq!(r.tier, "", "没有这一档");
        let name = r.rl.list("model_scoped").unwrap().items()[0].as_dict().unwrap().str("display_name").unwrap().to_string();
        assert!(name.starts_with("Fa") && !name.chars().any(|c| c.is_control() || c == '\u{202e}'), "{name:?}");
    }

    #[test]
    fn what_goes_up_and_what_comes_down() {
        let hub = Hub { kind: crate::cmd::hub::HubKind::Team(crate::cmd::hub::TeamTag::new(SALT).unwrap()), cfg: Dict::new() };
        let item = |here: bool, who: &str, local: Option<Cached>| Item {
            tool: claude(),
            key: "alice@example.com".into(),
            slot: "claude:a".into(),
            hub: &hub,
            aid: String::new(),
            who: who.into(),
            here,
            local,
        };
        // 放：服务器上还没有、比服务器上的新；差一两秒的算一样新；解不开的不盖掉；没登录的没有可放的
        let mine = item(true, "aa", local(NOW));
        assert!(mine.gives(false, None) && !mine.gives(true, None));
        assert!(mine.gives(true, Some(&rec(NOW - 60.0, "mini", "aa"))));
        assert!(!mine.gives(true, Some(&rec(NOW - 1.0, "mini", "aa"))) && !mine.gives(true, Some(&rec(NOW + 60.0, "mini", "aa"))));
        // 自己以前放的：时间是同一只钟记的，差一秒也是新的
        assert!(mine.gives(true, Some(&rec(NOW - 1.0, "", "aa"))) && !mine.gives(true, Some(&rec(NOW, "", "aa"))));
        assert!(!item(true, "aa", None).gives(false, None) && !item(false, "", None).gives(false, None));
        // 收：没登录的都要；登录着的只要同一个账号的、比手里新的；哪一边看不出是谁也收
        let r = rec(NOW, "mini", "aa");
        assert!(item(false, "", None).wants(&r, None) && item(true, "aa", None).wants(&r, None));
        assert!(!item(true, "aa", local(NOW - 1.0)).wants(&r, None) && item(true, "aa", local(NOW - 60.0)).wants(&r, None));
        assert!(!item(true, "bb", None).wants(&r, None), "登录的是另一个账号（别的工作区）");
        assert!(item(true, "", None).wants(&r, None) && item(true, "bb", None).wants(&rec(NOW, "mini", ""), None));
        // 以前没登录时记着的是另一个账号的：不拿它的时间比
        assert!(item(true, "aa", None).wants(&r, Some(&rec(NOW + 60.0, "air", "bb"))));
        assert!(!item(false, "", None).wants(&r, Some(&rec(NOW + 60.0, "air", "bb"))));
        // 已经记着的是同一份：不重写；更旧的不收
        let away = item(false, "", None);
        let had = |at: f64, raw: f64| Rec { at, raw, ..rec(NOW, "mini", "aa") };
        assert!(!away.wants(&r, Some(&had(NOW - 1.0, NOW))), "同一份，倒推出来的时间差了一秒");
        assert!(away.wants(&r, Some(&had(NOW - 60.0, NOW - 60.0))) && !away.wants(&r, Some(&had(NOW + 5.0, NOW + 5.0))));
    }

    #[test]
    fn only_what_every_view_can_show() {
        let ok = |tool, text: &str| {
            let _using = Using::tool(tool);
            Rec { rl: d(text), ..rec(NOW - 60.0, "mini", "") }.usable("alice@example.com", NOW)
        };
        assert!(ok(claude(), "{}") && ok(codex(), "{}") && ok(agy(), "{}"));
        assert!({
            let _using = Using::tool(claude());
            rec(NOW - 60.0, "mini", "").usable("alice@example.com", NOW)
        });
    }

    #[test]
    fn kept_on_this_device() {
        let dir = std::env::temp_dir().join(format!("cca-usage-sync-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("team.x.usage.json").to_str().unwrap().to_string();
        assert!(!save_recs(&file, &[]) && !path::exists(&file), "没有要记的：不建");
        let one = vec![("claude:a".to_string(), rec(NOW, "mini", "aa"))];
        assert!(save_recs(&file, &one) && !save_recs(&file, &one), "没变不重写");
        let back = recs(&file);
        assert_eq!(back.len(), 1);
        let r = &back[0].1;
        assert_eq!((back[0].0.as_str(), r.at, r.raw, r.by.as_str(), r.who.as_str()), ("claude:a", NOW, NOW, "mini", "aa"));
        assert_eq!((r.plan.as_str(), r.tier), ("Pro", "standard"));
        assert!(V::Dict(r.rl.clone()).py_eq(&V::Dict(rl())));
        assert!(save_recs(&file, &[]) && recs(&file).is_empty(), "这个 Team 不再给账号了");
        std::fs::write(&file, "不是 JSON").unwrap();
        assert!(recs(&file).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rounds_are_spaced() {
        let st = |tried: f64| dict! { "tried" => tried };
        assert!(due(&Dict::new(), 1000.0), "还没对过");
        assert!(!due(&st(1000.0), 1000.0 + GAP - 1.0) && due(&st(1000.0), 1000.0 + GAP));
        assert!(due(&st(1000.0), 900.0), "钟往回拨过");
    }
}
