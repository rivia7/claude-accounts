//! 本机风控状态文件（`~/.cca/risk/local.json` 与 `team.<tid>.remote.json`，权限 0600，受 `CCA_DIR_PRIVATE` 保护）：
//! - `exits`：近 14 天出口检测环形缓冲（`ip_h`、`net_h`、可选 Team 盐摘要 `ip_th`/`net_th`、`cc`、`tz`、`asn`、`node`、`trust`、`tags`）
//! - `runs`：近 14 天会话活跃环形缓冲（`at`、`end`、`repo_h`、可选 `repo_th`、`cc`、`ip_h`、`print`）
//! - `suspects`：自动从结构化报错中识别出的「疑似封禁」记录（待用户一键确认立墓碑或 `unban` 消除）
//! - `tombstones`：脱敏封号墓碑（支持 `cca rm` 删号后照常防连坐，支持跨 Team 设备 LWW 同步与 `unban` 撤销）：30 天内防连坐，一共留一年（CEMETERY_TTL，Claude 墓碑那一页统计用）。
//!   账号移出或删除以后才补的标记（`late`，[`mark_left_banned`]）只给那一页统计，不防连坐
//! - `muted`：用户确认过的「在此仓库不再问同仓切号接力」豁免记录
//! - `marks`：人标的套餐、来源，人选的是哪个 Team 给的（Claude 墓碑那一页用，marks.rs）
//! - `withdrawn`：以前传给过一个 Team、人又改成不是它给的那些封号记录（[`follow_team`]）

use super::digest::{account_digest, ensure_risk_dir, hmac16, ip_digests, local_salt, risk_dir, workspace_digest};
use super::marks::{give, Ident};
use crate::cmd::hub::{hub_of, hubs, Hub};
use crate::cmd::presence::flock;
use crate::cmd::usage::dicts;
use crate::core::base::{CCA_HOME, CFG, RO};
use crate::core::model::{acct_id, is_api, label_of, node_of, parse_key};
use crate::core::policy::policy_sources;
use crate::core::tool::Tool;
use crate::dict;
use crate::py::fs::{load_quiet, save_json};
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::time::time;
use crate::py::R;
use std::collections::HashSet;

pub const LOCAL_FILE: &str = "local.json";
pub const LOCK_FILE: &str = "risk.lock";
pub const TRAJECTORY_TTL: f64 = 14.0 * 86400.0;
pub const TOMBSTONE_TTL: f64 = 30.0 * 86400.0;
/// 封号记录在这台设备上留这么久：过了 TOMBSTONE_TTL 只给 Claude 墓碑那一页算用了多久（cemetery.rs），不再拦，只传给给它的那个 Team
pub const CEMETERY_TTL: f64 = 365.0 * 86400.0;
pub const EXITS_MAX: usize = 64;
pub const RUNS_MAX: usize = 128;
pub const MUTED_MAX: usize = 64;
pub const CEMETERY_MAX: usize = 256;
/// 封号记录里另记的那几样（cemetery::past_of）：它从什么时候用到什么时候、花了多少、什么套餐。只传给给它的那个 Team（记录的 team，sync.rs）
pub const PAST_KEYS: [&str; 6] = ["born_at", "last_at", "usd_micro", "requests", "plan", "plan_tier"];

pub fn slot_key(tool_name: &str, id: &str) -> String {
    format!("{tool_name}:{id}")
}

pub fn account_team_hub(tool: &Tool, key: &str, v: &V) -> Option<Hub> {
    if is_api(v) {
        return None;
    }
    let all = hubs().ok()?;
    hub_of(&all, &policy_sources(tool), key, v).cloned()
}

pub fn load_local() -> Dict {
    let p = path::join(&risk_dir(), LOCAL_FILE);
    match load_quiet(&p).and_then(|v| v.as_dict()) {
        Some(d) if d.get("v").and_then(|v| v.as_int()) == Some(1) => d,
        _ => empty_local(),
    }
}

pub fn empty_local() -> Dict {
    dict! {
        "v" => 1,
        "exits" => Dict::new(),
        "runs" => Dict::new(),
        "suspects" => Dict::new(),
        "tombstones" => List::new(),
        "muted" => List::new(),
    }
}

/// 经 Team 收到的（`team.<tid>.remote.json`），照 hubs 的先后一台一份；还没收到过的是空的
pub fn remote_docs(hubs: &[Hub]) -> Vec<Dict> {
    let one = |h: &Hub| load_quiet(&path::join(&risk_dir(), &h.kind.file("remote.json")))?.as_dict();
    hubs.iter().map(|h| one(h).unwrap_or_default()).collect()
}

/// 持有 `risk.lock` 读改写 `local.json`；`CCA_RO=1` 或 `~/.cca/config.json` 不存在时直接跳过不写盘
pub fn mutate_local<F>(f: F) -> R<Dict>
where
    F: FnOnce(&Dict, f64),
{
    if *RO || !path::isfile(&CFG) {
        let d = load_local();
        f(&d, time());
        return Ok(d);
    }
    ensure_risk_dir()?;
    let lock_path = path::join(&risk_dir(), LOCK_FILE);
    let lock = std::fs::OpenOptions::new().append(true).create(true).open(&lock_path)?;
    if !flock(&lock, libc::LOCK_EX) {
        return Err(std::io::Error::last_os_error().into());
    }
    let now = time();
    let d = load_local();
    f(&d, now);
    prune_local(&d, now);
    let p = path::join(&risk_dir(), LOCAL_FILE);
    save_json(&p, &V::Dict(d.clone()), Some(0o600), true)?;
    Ok(d)
}

/// 过期的、太多的去掉：每个列表都是新的在后面，留最后 max 条
pub fn prune_local(d: &Dict, now: f64) {
    let last = |mut kept: Vec<V>, max: usize| kept.split_off(kept.len().saturating_sub(max));
    // 什么时候的（at 给）在 cut 以后的那些
    let recent = |l: List, cut: f64, max: usize, at: fn(&Dict) -> Option<V>| {
        let mut kept = l.items();
        kept.retain(|e| e.as_dict().and_then(|x| at(&x)).and_then(|t| t.as_num()).is_some_and(|t| t >= cut));
        last(kept, max)
    };
    // 一条都没有的不留空的
    let put = |d: &Dict, k: &str, kept: Vec<V>| {
        if kept.is_empty() {
            d.pop(k);
        } else {
            d.set(k, List::from_vec(kept));
        }
    };
    let slots = |name: &str, max: usize, at: fn(&Dict) -> Option<V>| {
        let Some(all) = d.dict(name) else { return };
        for (k, v) in all.items() {
            if let Some(l) = v.as_list() {
                put(&all, &k, recent(l, now - TRAJECTORY_TTL, max, at));
            }
        }
    };
    slots("exits", EXITS_MAX, |x| x.get("at"));
    slots("runs", RUNS_MAX, |x| x.get("end").or_else(|| x.get("at")));
    if let Some(l) = d.list("tombstones") {
        d.set("tombstones", List::from_vec(recent(l, now - CEMETERY_TTL, CEMETERY_MAX, |x| x.get("banned_at"))));
    }
    if let Some(l) = d.list("muted") {
        d.set("muted", List::from_vec(last(l.items(), MUTED_MAX)));
    }
    if let Some(l) = d.list("withdrawn") {
        put(d, "withdrawn", recent(l, now - CEMETERY_TTL, CEMETERY_MAX, |x| x.get("at")));
    }
    super::marks::prune(d);
}

/// 记录一次出口检测结果（`preflight` / `cca check` 写完 `health.json` 时顺手记录）
pub fn record_exit_from_health(tool: &Tool, key: &str, v: &V, health: &Dict) -> R<()> {
    if *RO || is_api(v) || !path::isdir(&CCA_HOME) {
        return Ok(());
    }
    let ip = health.str("ip").map(|s| s.to_string()).unwrap_or_default();
    if ip.is_empty() {
        return Ok(());
    }
    let lsalt = local_salt();
    let Some((ip_h, net_h)) = ip_digests(&lsalt, &ip) else {
        return Ok(());
    };
    let team_hub = account_team_hub(tool, key, v);
    let team_dig = team_hub.as_ref().and_then(|h| ip_digests(&h.cfg.at("salt").py_str(), &ip));
    let cc = health.str("country").map(|s| s.to_uppercase()).unwrap_or_default();
    let tz = health.str("timezone").map(|s| s.to_string()).unwrap_or_default();
    let asn = health.str("org").map(|s| s.to_string()).unwrap_or_default();
    let node = node_of(v).to_string();
    let trust = health.get("trust").and_then(|t| t.as_num());
    let tags = health.list("tags").unwrap_or_default();
    let sk = slot_key(tool.name, &acct_id(key, tool));

    mutate_local(|d, now| {
        let exits = d.setdefault("exits", Dict::new()).as_dict().expect("dict");
        let list = exits.setdefault(&sk, List::new()).as_list().expect("list");
        let items = list.items();
        if let Some(last) = items.last().and_then(|x| x.as_dict()) {
            let same = last.str("ip_h").as_deref() == Some(ip_h.as_str())
                && last.str("cc").as_deref() == Some(cc.as_str())
                && last.str("node").as_deref() == Some(node.as_str());
            if same && last.get("at").and_then(|t| t.as_num()).is_some_and(|t| now - t < 1800.0) {
                last.set("at", now);
                return;
            }
        }
        let rec = dict! {
            "at" => now,
            "ip_h" => ip_h,
            "net_h" => net_h,
            "cc" => cc,
            "tz" => tz,
            "asn" => asn,
            "node" => node,
            "tags" => tags,
        };
        if let Some(t) = trust {
            rec.set("trust", t);
        }
        if let Some((ith, nth)) = team_dig {
            rec.set("ip_th", ith);
            rec.set("net_th", nth);
        }
        list.push(rec);
    })?;
    Ok(())
}

/// 记录会话开始或结束
pub fn record_session_run(tool: &Tool, key: &str, v: &V, cwd: &str, is_print: bool, is_end: bool) -> R<()> {
    if *RO || is_api(v) || !path::isdir(&CCA_HOME) {
        return Ok(());
    }
    let lsalt = local_salt();
    let repo_h = workspace_digest(&lsalt, cwd).map(|(h, _)| h).unwrap_or_default();
    let team_hub = account_team_hub(tool, key, v);
    let repo_th = team_hub.as_ref().and_then(|h| workspace_digest(&h.cfg.at("salt").py_str(), cwd).map(|(x, _)| x));
    let sk = slot_key(tool.name, &acct_id(key, tool));
    let h_opt = crate::cmd::gui::health_view(key, v, time());
    let cc = h_opt.as_ref().and_then(|h| h.str("country").map(|s| s.to_uppercase())).unwrap_or_default();
    let ip_h =
        h_opt.as_ref().and_then(|h| h.str("ip")).and_then(|ip| ip_digests(&lsalt, &ip).map(|(ih, _)| ih)).unwrap_or_default();

    mutate_local(|d, now| {
        let runs = d.setdefault("runs", Dict::new()).as_dict().expect("dict");
        let list = runs.setdefault(&sk, List::new()).as_list().expect("list");
        if is_end {
            let items = list.items();
            for item in items.iter().rev() {
                if let Some(rec) = item.as_dict() {
                    if rec.str("repo_h").as_deref() == Some(repo_h.as_str()) && rec.get("end").is_none() {
                        rec.set("end", now);
                        return;
                    }
                }
            }
        }
        let rec = dict! {
            "at" => now,
            "repo_h" => repo_h,
            "cc" => cc,
            "ip_h" => ip_h,
            "print" => is_print,
        };
        if is_end {
            rec.set("end", now);
        }
        if let Some(rth) = repo_th {
            rec.set("repo_th", rth);
        }
        list.push(rec);
    })?;
    Ok(())
}

/// 标记「疑似封禁」（结构化报错命中后写入，等待用户确认立碑或 `unban` 消除）
pub fn record_suspect_ban(tool: &Tool, key: &str, code: &str, detail: &str) -> R<bool> {
    if *RO || !path::isdir(&CCA_HOME) {
        return Ok(false);
    }
    let sk = slot_key(tool.name, &acct_id(key, tool));
    // 如果已经有正式生效中的墓碑，不重复标疑似
    let cur = load_local();
    if active_tombstone_for(&cur, tool, key).is_some() {
        return Ok(false);
    }
    mutate_local(|d, now| {
        let suspects = d.setdefault("suspects", Dict::new()).as_dict().expect("dict");
        suspects.set(
            sk.as_str(),
            dict! {
                "at" => now,
                "code" => code,
                "detail" => detail,
            },
        );
    })?;
    crate::cmd::remote::status_kick();
    Ok(true)
}

/// 立下 30 天脱敏封号墓碑（`cca [codex|agy] risk banned <账号>` 或确认疑似封禁），并采集曾用出口摘要、近期仓库摘要与关联邻居快照。
/// past 是它用了多久、花了多少、什么套餐（cemetery::past_of，PAST_KEYS 那几样）；疑似封禁时看到的原因也记下（只在这台设备上，不经 Team 传）
pub fn mark_account_banned(
    tool: &Tool,
    key: &str,
    v: &V,
    neighbors: &[(String, String, f64)], // (local_acct_h, team_acct_h, probability)
    past: &Dict,
) -> R<String> {
    let lsalt = local_salt();
    let id = acct_id(key, tool);
    let email = parse_key(key).1.to_lowercase();
    let ident_str = if email.is_empty() { id.as_str() } else { email.as_str() };
    let acct_h = account_digest(&lsalt, tool.name, ident_str).unwrap_or_else(|| id.clone());
    let team_hub = account_team_hub(tool, key, v);
    let tsalt = team_hub.as_ref().map(|h| h.cfg.at("salt").py_str());
    let acct_th = tsalt.as_deref().and_then(|s| account_digest(s, tool.name, ident_str));
    let tomb_id =
        hmac16(tsalt.as_deref().unwrap_or(&lsalt), "tomb", &format!("{}:{ident_str}", tool.name)).unwrap_or_else(|| acct_h.clone());
    let sk = slot_key(tool.name, &id);
    let node = node_of(v).to_string();
    let dev_name = crate::cmd::remote::machine_name();
    // 脱敏标签提示（只留别名前缀或邮箱首尾掩码，绝不落完整邮箱）
    let hint = masked_account_hint(key);

    // 顺带把当前 `health.json` 的出口也收进来
    let cur_health = crate::cmd::gui::health_view(key, v, time());
    let cur_ip = cur_health.as_ref().and_then(|h| h.str("ip").map(|s| s.to_string()));

    mutate_local(|d, now| {
        let suspect = d.dict("suspects").and_then(|s| s.pop(&sk)).and_then(|v| v.as_dict());
        let mut ip_hs: Vec<String> = Vec::new();
        let mut net_hs: Vec<String> = Vec::new();
        let mut ip_ths: Vec<String> = Vec::new();
        let mut net_ths: Vec<String> = Vec::new();
        let mut nodes: Vec<String> = Vec::new();
        let mut repo_hs: Vec<String> = Vec::new();
        let mut repo_ths: Vec<String> = Vec::new();

        let push_uniq = |vec: &mut Vec<String>, s: String| {
            if !s.is_empty() && !vec.contains(&s) {
                vec.push(s);
            }
        };
        if !node.is_empty() {
            push_uniq(&mut nodes, node.clone());
        }
        if let Some(ip) = &cur_ip {
            if let Some((ih, nh)) = ip_digests(&lsalt, ip) {
                push_uniq(&mut ip_hs, ih);
                push_uniq(&mut net_hs, nh);
            }
            if let Some(s) = tsalt.as_deref() {
                if let Some((ith, nth)) = ip_digests(s, ip) {
                    push_uniq(&mut ip_ths, ith);
                    push_uniq(&mut net_ths, nth);
                }
            }
        }
        if let Some(exits) = d.dict("exits").and_then(|e| e.list(&sk)) {
            for item in exits.items() {
                if let Some(x) = item.as_dict() {
                    push_uniq(&mut ip_hs, x.str("ip_h").map(|s| s.to_string()).unwrap_or_default());
                    push_uniq(&mut net_hs, x.str("net_h").map(|s| s.to_string()).unwrap_or_default());
                    push_uniq(&mut ip_ths, x.str("ip_th").map(|s| s.to_string()).unwrap_or_default());
                    push_uniq(&mut net_ths, x.str("net_th").map(|s| s.to_string()).unwrap_or_default());
                    push_uniq(&mut nodes, x.str("node").map(|s| s.to_string()).unwrap_or_default());
                }
            }
        }
        if let Some(runs) = d.dict("runs").and_then(|r| r.list(&sk)) {
            for item in runs.items() {
                if let Some(x) = item.as_dict() {
                    // 死号近期（7 天内）活跃过的仓库全部记入隔离保护名单
                    let recent =
                        x.get("end").or_else(|| x.get("at")).and_then(|t| t.as_num()).is_some_and(|t| now - t <= 7.0 * 86400.0);
                    if recent {
                        push_uniq(&mut repo_hs, x.str("repo_h").map(|s| s.to_string()).unwrap_or_default());
                        push_uniq(&mut repo_ths, x.str("repo_th").map(|s| s.to_string()).unwrap_or_default());
                    }
                }
            }
        }
        let nb_list = List::new();
        for (lh, th, p) in neighbors {
            if *p >= 0.15 {
                let nd = dict! { "acct_h" => lh.as_str(), "p" => (*p * 1000.0).round() / 1000.0 };
                if !th.is_empty() {
                    nd.set("acct_th", th.as_str());
                }
                nb_list.push(nd);
            }
        }

        let tomb = dict! {
            "id" => tomb_id.as_str(),
            "tool" => tool.name,
            "acct_h" => acct_h.as_str(),
            "hint" => hint.as_str(),
            "banned_at" => now,
            "by" => dev_name.as_str(),
            "ip_hs" => str_vec_to_list(&ip_hs),
            "net_hs" => str_vec_to_list(&net_hs),
            "ip_ths" => str_vec_to_list(&ip_ths),
            "net_ths" => str_vec_to_list(&net_ths),
            "nodes" => str_vec_to_list(&nodes),
            "repo_hs" => str_vec_to_list(&repo_hs),
            "repo_ths" => str_vec_to_list(&repo_ths),
            "neighbors" => nb_list,
        };
        if let Some(ath) = &acct_th {
            tomb.set("acct_th", ath.as_str());
        }
        if let Some(h) = &team_hub {
            tomb.set("team", h.kind.team()); // 哪个 Team 给的：只记在这台设备上
        }
        tomb.update(past);
        if let Some(why) = suspect.and_then(|s| s.str("detail")).filter(|s| !s.is_empty()) {
            tomb.set("reason_detail", why);
        }

        // 不在账号表里的时候补标记过的，有了正式的这一条就不要了：留着的话「撤销」要点两次
        for old in dicts(d, "tombstones") {
            if is_late(&old) && !tomb_is_unbanned(&old) && old.str("acct_h").as_deref() == Some(acct_h.as_str()) {
                old.set("unbanned_at", now);
            }
        }
        put_tomb(d, tomb);
    })?;
    super::sync::changed();
    Ok(tomb_id)
}

/// 记下一条封号记录，换掉同一个编号的
fn put_tomb(d: &Dict, tomb: Dict) {
    let id = tomb.str("id");
    let mut kept = d.list("tombstones").map(|l| l.items()).unwrap_or_default();
    kept.retain(|e| e.as_dict().and_then(|x| x.str("id")) != id);
    kept.push(V::Dict(tomb));
    d.set("tombstones", List::from_vec(kept));
}

/// 给已经不在账号表里的账号补一条封号记录（`cca risk banned <邮箱>`；key 是「别名(邮箱)」或者邮箱，team 是给过它的 Team 的编号）。
/// 只给 Claude 墓碑那一页统计用：是哪天封的不知道，它用过的出口、项目现在多半是别的账号在用，拦下来只会误伤。所以记着 `late`
/// （[`all_active_tombstones`] 不给），不记出口、项目、关联的账号，编号也和正式的那一条不一样：几台设备合起来时谁也不盖掉谁。
/// 返回传不传给那个 Team 的设备：没说是哪个、这台设备已经不在它里面的，只留在这台设备上
pub fn mark_left_banned(tool: &Tool, key: &str, team: Option<&str>, past: &Dict) -> R<bool> {
    let lsalt = local_salt();
    let ident = parse_key(key).1.to_lowercase();
    let acct_h = account_digest(&lsalt, tool.name, &ident).unwrap_or_else(|| acct_id(key, tool));
    let hub = hubs()?.into_iter().find(|h| Some(h.kind.team().as_str()) == team);
    let tsalt = hub.as_ref().map(Hub::salt).filter(|s| !s.is_empty());
    let id =
        hmac16(tsalt.as_deref().unwrap_or(&lsalt), "late", &format!("{}:{ident}", tool.name)).unwrap_or_else(|| acct_h.clone());
    let hint = masked_account_hint(key);
    let by = crate::cmd::remote::machine_name();
    mutate_local(|d, now| {
        let tomb = dict! {
            "id" => id.as_str(),
            "tool" => tool.name,
            "acct_h" => acct_h.as_str(),
            "hint" => hint.as_str(),
            "banned_at" => now,
            "by" => by.as_str(),
            "late" => true,
        };
        if let Some((h, s)) = hub.as_ref().zip(tsalt.as_deref()) {
            tomb.set("team", h.kind.team());
            if let Some(ath) = account_digest(s, tool.name, &ident) {
                tomb.set("acct_th", ath);
            }
        }
        tomb.update(past);
        put_tomb(d, tomb);
    })?;
    super::sync::changed();
    Ok(tsalt.is_some())
}

/// 人改了一个账号是哪个 Team 给的（marks.rs 的 set_team）：它的封号记录跟着改成 team（编号、照它的盐算的摘要）的，None 是哪个都不是，以后只传给
/// 那一个（sync.rs 的 tomb_doc）。以前传给过别的 Team 的另记一笔，好告诉那边的设备别再留着
pub fn follow_team(d: &Dict, tool: &str, who: &Ident, team: Option<&(String, String)>, now: f64) {
    let to = team.map_or("", |(tid, _)| tid.as_str());
    let mut gone = d.list("withdrawn").map(|l| l.items()).unwrap_or_default();
    for tb in dicts(d, "tombstones") {
        let from = tb.str("team").map(|t| t.to_string()).unwrap_or_default();
        if tb.str("tool").as_deref() != Some(tool) || !who.is(&tb) || from == to {
            continue;
        }
        let id = tb.at("id");
        gone.retain(|g| !g.as_dict().is_some_and(|g| g.at("id").py_eq(&id) && [&*from, to].contains(&&*g.at("team").py_str())));
        if !from.is_empty() {
            gone.push(V::Dict(dict! { "team" => from, "tool" => tool, "id" => id, "at" => now }));
        }
        give(&tb, team);
    }
    if !gone.is_empty() || d.has("withdrawn") {
        d.set("withdrawn", List::from_vec(gone));
    }
}

/// 以前传给过 team（编号）、现在不是它的了的那些封号记录：(工具, 记录编号)
pub fn withdrawn_from(d: &Dict, team: &str) -> Vec<(String, String)> {
    let one = |g: &V| {
        let g = g.as_dict().filter(|g| g.str("team").as_deref() == Some(team))?;
        Some((g.str("tool")?.to_string(), g.str("id")?.to_string()))
    };
    d.list("withdrawn").map(|l| l.items()).unwrap_or_default().iter().filter_map(one).collect()
}

/// 账号移出或删除以后才补的标记（mark_left_banned），和别的设备传来的只给统计用的：只算进统计，不拦别的账号、不算风险分
pub fn is_late(tb: &Dict) -> bool {
    matches!(tb.get("late"), Some(V::Bool(true)))
}

/// `cca risk unban` 后面写的是哪个账号（账号表的键、目录名、别名、邮箱都认）；不是账号的（记录编号）：None
pub fn account_key(tool: &Tool, target: &str) -> Option<String> {
    let same = |k: &str| {
        k == target
            || acct_id(k, tool) == target
            || crate::core::model::name_of(k) == target
            || parse_key(k).1.eq_ignore_ascii_case(target)
    };
    tool.tab().unwrap_or_default().keys().into_iter().find(|k| same(k)).map(|k| k.to_string())
}

/// 撤销封号墓碑或消除疑似封禁标记（`cca [codex|agy] risk unban <账号或墓碑编号>`）。left：target 说的是哪个不在账号表里了的账号（邮箱，
/// cemetery::left_named 认出来的）
pub fn unban_account_or_tomb(tool: &Tool, target: &str, left: Option<&str>) -> R<bool> {
    let lsalt = local_salt();
    let table = tool.tab().unwrap_or_default();
    let resolved_key = account_key(tool, target);
    let mut target_acct_h = left.and_then(|email| account_digest(&lsalt, tool.name, email));
    let mut target_acct_th = None;
    let mut target_sk = None;
    if let Some(k) = &resolved_key {
        let id = acct_id(k, tool);
        let email = parse_key(k).1.to_lowercase();
        let ident = if email.is_empty() { id.as_str() } else { email.as_str() };
        target_acct_h = account_digest(&lsalt, tool.name, ident);
        if let Some(h) = account_team_hub(tool, k, &table.at(k)) {
            target_acct_th = account_digest(&h.cfg.at("salt").py_str(), tool.name, ident);
        }
        target_sk = Some(slot_key(tool.name, &id));
    }
    let by_id = target_acct_h.is_none(); // 写的是账号的，别拿它去对记录编号的开头
    let mut hit = false;
    mutate_local(|d, now| {
        if let Some(sk) = &target_sk {
            if let Some(s) = d.dict("suspects") {
                if s.pop(sk).is_some() {
                    hit = true;
                }
            }
        }
        if let Some(tombs) = d.list("tombstones") {
            for item in tombs.items() {
                if let Some(tb) = item.as_dict() {
                    if tb.str("tool").as_deref() != Some(tool.name) {
                        continue;
                    }
                    let id_match = by_id && tb.str("id").is_some_and(|id| id.starts_with(target));
                    let ah_match = target_acct_h.as_deref().is_some_and(|h| tb.str("acct_h").as_deref() == Some(h));
                    let ath_match = target_acct_th.as_deref().is_some_and(|h| tb.str("acct_th").as_deref() == Some(h));
                    if (id_match || ah_match || ath_match) && !tomb_is_unbanned(&tb) {
                        tb.set("unbanned_at", now);
                        hit = true;
                    }
                }
            }
        }
    })?;
    if hit {
        super::sync::changed();
    }
    Ok(hit)
}

/// 编号是 id（或者以它开头）的那条封号记录，和它是哪个 Team 给的（编号，见 [`giver`]）。撤销了的、过了 CEMETERY_TTL 的不算
pub fn record_of(tool: &Tool, id: &str) -> Option<(Dict, Option<String>)> {
    let hubs = hubs().unwrap_or_default();
    let (local, docs) = (load_local(), remote_docs(&hubs));
    let tb = all_archived_tombstones(&local, &docs, tool.name, time())
        .into_iter()
        .find(|tb| tb.str("id").is_some_and(|x| x.starts_with(id)))?;
    let from: Vec<(String, &Dict)> = hubs.iter().map(|h| h.kind.team()).zip(&docs).collect();
    let team = giver(&tb, &local, &from);
    Some((tb, team))
}

/// 一条封号记录说的账号是哪个 Team 给的（编号）；看不出来是 None。docs 是经各个 Team 收到的（编号, 那一份）。
///
/// 30 天以内的记录每个 Team 都传（都要拦：sync.rs 的 tomb_doc），从哪个收到的不等于就是它给的。照先后看：这台设备上记着的；哪个 Team 传来的
/// 带着用了多久、花了多少，或者只给统计用（这两种只传给给它的那个 Team）；只从一个 Team 收到的就算它的
fn giver(tb: &Dict, local: &Dict, docs: &[(String, &Dict)]) -> Option<String> {
    // 没有照 Team 的盐算的摘要：别的设备上它自己的账号，不是哪个 Team 给的
    let th = tb.str("acct_th").filter(|h| !h.is_empty())?;
    let copies = |d: &Dict| -> Vec<Dict> {
        let mut all = dicts(d, "tombstones");
        all.retain(|x| x.str("acct_th").as_deref() == Some(&*th));
        all
    };
    let here = copies(local).iter().chain([tb]).find_map(|x| x.str("team").filter(|t| !t.is_empty()));
    if let Some(tid) = here {
        return Some(tid.to_string());
    }
    let from: Vec<(&String, Vec<Dict>)> =
        docs.iter().map(|(tid, d)| (tid, copies(d))).filter(|(_, list)| !list.is_empty()).collect();
    let sure = from.iter().find(|(_, list)| list.iter().any(|x| told(x) || is_late(x)));
    sure.or(from.first().filter(|_| from.len() == 1)).map(|(tid, _)| tid.to_string())
}

pub fn tomb_is_unbanned(tb: &Dict) -> bool {
    let b = tb.get("banned_at").and_then(|v| v.as_num()).unwrap_or(0.0);
    let u = tb.get("unbanned_at").and_then(|v| v.as_num()).unwrap_or(0.0);
    u >= b && u > 0.0
}

/// 在这台设备上标记的那些封号记录的编号（别的是经 Team 传来的）
pub fn own_tomb_ids(local_doc: &Dict) -> HashSet<String> {
    let own = local_doc.list("tombstones").map(|l| l.items()).unwrap_or_default();
    own.iter().filter_map(|x| x.as_dict()?.str("id").map(|s| s.to_string())).collect()
}

/// 封号记录是在哪台设备上标记的。4.1.21 及以前写的都是「本机」：这台设备上标记的换成它的名字，别的设备传来的不知道是哪台（空的）
pub fn marked_by(tb: &Dict, own: bool) -> String {
    match tb.str("by").filter(|by| !by.is_empty() && &**by != "本机") {
        Some(by) => by.to_string(),
        None if own => crate::cmd::remote::machine_name(),
        None => String::new(),
    }
}

pub fn active_tombstone_for(local_doc: &Dict, tool: &Tool, key: &str) -> Option<Dict> {
    let lsalt = local_salt();
    let id = acct_id(key, tool);
    let email = parse_key(key).1.to_lowercase();
    let ident = if email.is_empty() { id.as_str() } else { email.as_str() };
    let ah = account_digest(&lsalt, tool.name, ident);
    let table_val = tool.tab().and_then(|t| t.get(key)).unwrap_or(V::None);
    let ath = account_team_hub(tool, key, &table_val).and_then(|h| account_digest(&h.cfg.at("salt").py_str(), tool.name, ident));

    all_active_tombstones(local_doc, tool.name, time()).into_iter().find(|tb| {
        (ah.as_deref().is_some_and(|h| tb.str("acct_h").as_deref() == Some(h)))
            || (ath.as_deref().is_some_and(|h| tb.str("acct_th").as_deref() == Some(h)))
    })
}

/// 合并本机与所有已加入 Team 同步回来的有效（30 天内且未 `unban`）墓碑；补标记的（is_late）不算
pub fn all_active_tombstones(local_doc: &Dict, tool_name: &str, now: f64) -> Vec<Dict> {
    let docs = remote_docs(&hubs().unwrap_or_default());
    let mut all = tombstones_within(local_doc, &docs, tool_name, now, TOMBSTONE_TTL);
    all.retain(|tb| !is_late(tb));
    all
}

/// 同上，过了 30 天的、补标记的也要（最多 `CEMETERY_TTL`）：Claude 墓碑那一页统计用（cemetery.rs）。docs 是读好的 remote_docs
pub fn all_archived_tombstones(local_doc: &Dict, docs: &[Dict], tool_name: &str, now: f64) -> Vec<Dict> {
    tombstones_within(local_doc, docs, tool_name, now, CEMETERY_TTL)
}

/// 带着用了多久、花了多少、什么套餐（PAST_KEYS）的那一份：别的设备传来的，只有给这个账号的那个 Team 的带着
fn told(tb: &Dict) -> bool {
    PAST_KEYS.iter().any(|k| tb.has(k))
}

/// 同一条记录又来一份（几个 Team 各传来一份），换不换成它：标记、撤销得更晚的换；一样晚的，带着用了多久、花了多少的换掉没带的
fn supersedes(tb: &Dict, prev: &Dict) -> bool {
    let at = |t: &Dict, k: &str| t.get(k).and_then(|v| v.as_num()).unwrap_or(0.0);
    let stamp = |t: &Dict| at(t, "banned_at").max(at(t, "unbanned_at"));
    stamp(tb) > stamp(prev) || (stamp(tb) == stamp(prev) && told(tb) && !told(prev))
}

fn tombstones_within(local_doc: &Dict, docs: &[Dict], tool_name: &str, now: f64, ttl: f64) -> Vec<Dict> {
    let mut by_id: std::collections::BTreeMap<String, Dict> = std::collections::BTreeMap::new();
    for tb in std::iter::once(local_doc).chain(docs).flat_map(|d| dicts(d, "tombstones")) {
        if tb.str("tool").as_deref() != Some(tool_name) {
            continue;
        }
        let Some(id) = tb.str("id").map(|s| s.to_string()).filter(|s| !s.is_empty()) else { continue };
        let b_at = tb.get("banned_at").and_then(|v| v.as_num()).unwrap_or(0.0);
        if b_at <= 0.0 || now - b_at > ttl {
            continue;
        }
        if by_id.get(&id).is_none_or(|prev| supersedes(&tb, prev)) {
            by_id.insert(id, tb);
        }
    }
    by_id.into_values().filter(|tb| !tomb_is_unbanned(tb)).collect()
}

/// 记录「在此仓库不再问同仓切号接力」豁免
pub fn add_muted_repo(tool_name: &str, repo_h: &str) -> R<()> {
    if repo_h.is_empty() {
        return Ok(());
    }
    mutate_local(|d, now| {
        let muted = d.setdefault("muted", List::new()).as_list().expect("list");
        let exists = muted.items().iter().any(|e| {
            e.as_dict().is_some_and(|x| x.str("tool").as_deref() == Some(tool_name) && x.str("repo_h").as_deref() == Some(repo_h))
        });
        if !exists {
            muted.push(dict! { "tool" => tool_name, "repo_h" => repo_h, "at" => now });
        }
    })?;
    crate::cmd::remote::status_kick();
    Ok(())
}

/// 清除仓库豁免：`target` 为 `None` 或 `"all"` 时清除该工具（`all_tools` 为真时所有工具）的全部豁免，否则按 `repo_h` 前缀匹配
pub fn clear_muted_repos(tool_name: Option<&str>, target: Option<&str>) -> R<usize> {
    let mut removed = 0usize;
    mutate_local(|d, _| {
        let Some(muted) = d.list("muted") else { return };
        let all_targets = target.is_none_or(|t| t == "all" || t.is_empty());
        let mut kept = Vec::new();
        for item in muted.items() {
            let drop_it = item.as_dict().is_some_and(|x| {
                let tool_ok = tool_name.is_none_or(|tn| x.str("tool").as_deref() == Some(tn));
                let repo_ok =
                    all_targets || target.is_some_and(|tg| x.str("repo_h").is_some_and(|rh| &*rh == tg || rh.starts_with(tg)));
                tool_ok && repo_ok
            });
            if drop_it {
                removed += 1;
            } else {
                kept.push(item);
            }
        }
        d.set("muted", List::from_vec(kept));
    })?;
    if removed > 0 {
        crate::cmd::remote::status_kick();
    }
    Ok(removed)
}

pub fn is_repo_muted(local_doc: &Dict, tool_name: &str, repo_h: &str) -> bool {
    if repo_h.is_empty() {
        return false;
    }
    local_doc.list("muted").is_some_and(|l| {
        l.items().iter().any(|e| {
            e.as_dict().is_some_and(|x| x.str("tool").as_deref() == Some(tool_name) && x.str("repo_h").as_deref() == Some(repo_h))
        })
    })
}

fn str_vec_to_list(items: &[String]) -> List {
    List::from_vec(items.iter().map(|s| V::from(s.as_str())).collect())
}

fn masked_account_hint(key: &str) -> String {
    let (alias, email) = parse_key(key);
    if !alias.is_empty() {
        return alias;
    }
    if let Some((user, dom)) = email.split_once('@') {
        let head: String = user.chars().take(2).collect();
        let dom_head: String = dom.chars().take(3).collect();
        return format!("{head}***@{dom_head}…");
    }
    let lbl = label_of(key);
    lbl.chars().take(8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_that_tells_more_wins() {
        let bare = dict! { "id" => "aa", "banned_at" => 100.0 };
        let told = dict! { "id" => "aa", "banned_at" => 100.0, "requests" => 5 };
        assert!(supersedes(&told, &bare) && !supersedes(&bare, &told), "一样晚的留带着花了多少的，不管哪个先来");
        assert!(!supersedes(&told, &told));
        let revoked = dict! { "id" => "aa", "banned_at" => 100.0, "unbanned_at" => 200.0 };
        assert!(supersedes(&revoked, &told) && !supersedes(&told, &revoked), "撤销了的照撤销的");
    }

    #[test]
    fn a_record_is_from_the_team_that_tells_more() {
        let tb = |th: &str, more: &Dict| {
            let d = dict! { "id" => "aa", "tool" => "claude", "acct_th" => th, "banned_at" => 1.0 };
            d.update(more);
            d
        };
        let doc = |list: &[Dict]| dict! { "tombstones" => list.iter().cloned().map(V::Dict).collect::<Vec<V>>() };
        let none = Dict::new();
        let (bare, told, late) =
            (doc(&[tb("h1", &none)]), doc(&[tb("h1", &dict! { "requests" => 5 })]), doc(&[tb("h1", &dict! { "late" => true })]));
        let of = |local: &Dict, docs: [&Dict; 2]| {
            let from: Vec<(String, &Dict)> = ["t1", "t2"].map(String::from).into_iter().zip(docs).collect();
            giver(&tb("h1", &none), local, &from)
        };
        // 两个 Team 都传来了：带着花了多少的、只给统计用的那一份是给它的那个 Team 的，不看哪个先加入
        for more in [&told, &late] {
            assert_eq!((of(&none, [more, &bare]).as_deref(), of(&none, [&bare, more]).as_deref()), (Some("t1"), Some("t2")));
        }
        assert_eq!(of(&none, [&bare, &bare]), None, "看不出来");
        // 只从一个 Team 收到；人改过是哪个 Team 给的以后，留在原来那边的一笔（没有摘要）不算
        let moved = doc(&[dict! { "id" => "aa", "tool" => "claude", "banned_at" => 1, "unbanned_at" => 1 }, tb("h2", &none)]);
        for other in [&none, &moved] {
            assert_eq!((of(&none, [&bare, other]).as_deref(), of(&none, [other, &bare]).as_deref()), (Some("t1"), Some("t2")));
        }
        // 这台设备上记着的在前
        assert_eq!(of(&doc(&[tb("h2", &none), tb("h1", &dict! { "team" => "t9" })]), [&bare, &told]).as_deref(), Some("t9"));
        // 别的设备上它自己的账号：经 Team 收到的，也不是哪个 Team 给的
        let own = tb("", &none);
        assert_eq!(giver(&own, &none, &[("t1".into(), &doc(std::slice::from_ref(&own)))]), None);
    }

    #[test]
    fn records_follow_the_team_a_person_picks() {
        let tb = |id: &str, h: &str, team: &str| {
            let d = dict! { "id" => id, "tool" => "claude", "acct_h" => h, "banned_at" => 1.0 };
            if !team.is_empty() {
                d.set("team", team);
                d.set("acct_th", format!("{team}-{h}"));
            }
            V::Dict(d)
        };
        let d = empty_local();
        d.set("tombstones", vec![tb("aa", "h1", ""), tb("bb", "h1", ""), tb("cc", "h2", "")]);
        let who = Ident::of_record(&dict! { "acct_h" => "h1" });
        let teams = |d: &Dict| -> Vec<String> {
            let list = d.list("tombstones").unwrap().items();
            list.iter()
                .map(|x| x.as_dict().unwrap())
                .map(|x| [x.str("team"), x.str("acct_th")].map(|v| v.map_or("-".into(), |v| v.to_string())).join(" "))
                .collect()
        };
        let to = |t: &str| Some((t.to_string(), format!("{t}-h1")));
        // 原来不知道是哪个的：直接改，没有要告诉的
        follow_team(&d, "claude", &who, to("t1").as_ref(), 5.0);
        assert_eq!(teams(&d), ["t1 t1-h1", "t1 t1-h1", "- -"], "别的账号的不动");
        assert!(!d.has("withdrawn") && withdrawn_from(&d, "t1").is_empty());
        // 换一个：告诉原来那个 Team 的设备
        let two =
            |tid: &str| -> Vec<String> { withdrawn_from(&d, tid).into_iter().map(|(tool, id)| format!("{tool} {id}")).collect() };
        follow_team(&d, "claude", &who, to("t2").as_ref(), 6.0);
        assert_eq!(
            (teams(&d)[0].as_str(), two("t1"), two("t2")),
            ("t2 t2-h1", vec!["claude aa".to_string(), "claude bb".into()], vec![])
        );
        follow_team(&d, "claude", &who, to("t2").as_ref(), 7.0);
        assert_eq!(two("t1").len(), 2, "没变的不再记");
        // 改回来：不用再告诉它
        follow_team(&d, "claude", &who, to("t1").as_ref(), 8.0);
        assert_eq!((two("t1").len(), two("t2").len()), (0, 2));
        // 清掉：只留在这台设备上
        follow_team(&d, "claude", &who, None, 9.0);
        assert_eq!((teams(&d), two("t1").len()), (vec!["- -".to_string(); 3], 2));
        follow_team(&d, "codex", &who, to("t1").as_ref(), 9.0);
        assert_eq!(teams(&d)[0], "- -", "别的工具的");
        // 一年以后不再说
        prune_local(&d, 9.0 + CEMETERY_TTL);
        assert!(d.has("withdrawn"));
        prune_local(&d, 10.0 + CEMETERY_TTL);
        assert!(!d.has("withdrawn"));
    }

    #[test]
    fn a_new_copy_takes_the_place_of_the_old_one() {
        let d = empty_local();
        let tb = |id: &str, at: f64| dict! { "id" => id, "banned_at" => at };
        for (id, at) in [("aa", 1.0), ("bb", 2.0), ("aa", 3.0)] {
            put_tomb(&d, tb(id, at));
        }
        let kept: Vec<(String, f64)> = d
            .list("tombstones")
            .unwrap()
            .items()
            .iter()
            .filter_map(V::as_dict)
            .map(|x| (x.str("id").unwrap().to_string(), x.get("banned_at").and_then(|v| v.as_num()).unwrap()))
            .collect();
        assert_eq!(kept, [("bb".to_string(), 2.0), ("aa".to_string(), 3.0)]);
    }
}
