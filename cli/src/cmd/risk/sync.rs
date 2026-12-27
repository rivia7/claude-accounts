//! Team 服务器端到端加密双通道同步（服务器全程只见密文，零明文泄露）：
//! 1. **实时信标通道（扩展 `presence` `/v1/report` 与 `/v1/view`）**：
//!    - 标签 `cca-risk-beacon-v1`，由 `team_keys(salt, BEACON_LABEL)` 派生加密与认证密钥，认证附加数据 `(BEACON_LABEL, aid, fp)`；
//!    - 明文 256 字节空格补齐：`{"v":1,"at":…,"cc":…,"tz":…,"asn":…,"node":…,"ip_th":…,"net_th":…,"repo_th":…}`；
//!    - 旧版未升级 `team-server` 在 `parse_units` 中自动忽略 `units[aid].beacon`，升级后的服务器在 `/v1/view` 原样返回。
//! 2. **14 天轨迹与 30 天封号墓碑通道（零服务端改动复用 `/v1/ledger`）**：
//!    - 标签 `cca-risk-v1`，账号槽摘要 `presence_aid(salt, "cca-risk-v1:<tool>", email)`，墓碑共享槽摘要 `presence_aid(salt, "cca-risk-tomb-v1", "")`；
//!    - 墓碑槽里 `tombstones` 是正式的封号记录，`late` 是账号移出或删除以后补的标记（只给 Claude 墓碑那一页统计）：另放一处，因为 4.1.21 及以前的
//!      cca 不认 `late` 这个标记，放在一起的话会照正式的拦下还在用这个账号的设备。标记了 30 天以上的正式记录也只剩统计用，一样放在 `late` 里，
//!      传到满一年（CEMETERY_TTL）：很久以后才升级、才加入的设备也收得到；`marks` 是人标的套餐、来源（marks.rs）；
//!    - zlib 压缩 + 4 字节大端长度 + 1024 字节零填充，每台设备只写自己的槽位、读取其他成员设备的槽位并写入 `~/.cca/risk/team.<tid>.remote.json`；
//!    - 服务器一次最多回 512 KB 的密文（照问的先后，墓碑槽在最前面），设备、账号多的 Team 一次回不完：剩下的在同一轮里接着要（`fetch_rest`）；
//!    - 什么时候同步：标记、撤销以后马上一次（`changed`）；开着会话时上报进程隔几分钟一次，会话结束、`cca risk`、`cca ls` 也顺带一次
//!      （`sync_kick`）；没开着会话的，App 定时查设备、查用量时和后台的启动器顺带一次（`sync_poll`）。

use super::digest::{ensure_risk_dir, ip_digests, risk_dir};
use super::marks;
use super::settings::RiskSettings;
use super::store::{
    account_team_hub, is_late, load_local, marked_by, slot_key, tomb_is_unbanned, withdrawn_from, CEMETERY_TTL, PAST_KEYS,
    TOMBSTONE_TTL, TRAJECTORY_TTL,
};
use crate::cmd::hub::{hubs, route, Hub};
use crate::cmd::keyshare::{blob_ad, blob_open, blob_seal, is_num, team_keys};
use crate::cmd::presence::{flock_within, presence_aid, presence_off_reason, presence_post, spawn_background};
use crate::cmd::usage::dicts;
use crate::core::base::{CFG, RO};
use crate::core::model::{acct_id, is_api, parse_key};
use crate::core::policy::policy_sources;
use crate::core::tool::{tools, Tool, Using};
use crate::dict;
use crate::py::fs::{load_quiet, save_json};
use crate::py::obj::{Dict, List, V};
use crate::py::time::time;
use crate::py::zlib::{compress, decompress_limited};
use crate::py::{json, path, text, R};

pub const BEACON_LABEL: &str = "cca-risk-beacon-v1";
pub const RISK_LEDGER_LABEL: &str = "cca-risk-v1";
pub const TOMB_SLOT_TOOL: &str = "cca-risk-tomb-v1";
const BEACON_PAD: usize = 256;
const LEDGER_PAD: usize = 1024;
const LEDGER_MAX_PLAIN: usize = 256 * 1024;
/// `~/.cca/risk` 里：上一轮是什么时候开始的（tried）、最近一次都成了是什么时候（synced）
const STATE_FILE: &str = "sync.json";
const SYNC_GAP: f64 = 30.0;
/// App、后台的启动器顺带的（`sync_poll`）隔这么久：和上报进程差不多一样勤（fingerprint::sync::EVERY）
const POLL_GAP: f64 = 170.0;
/// 刚改过东西的（force）等正在跑的那一轮最多这么久
const TURN_WAIT: f64 = 60.0;

/// 生成当前设备在该账号上的实时加密信标（供 `presence_scan` 附在 `units[aid].beacon` 上；无出口记录或关了风控时返回 `None`，保证旧测试零字节差异）
pub fn build_account_beacon(salt: &str, fp: &str, aid: &str, tool_name: &str, id: &str, adir_path: &str) -> Option<Dict> {
    if RiskSettings::current().env_off || salt.is_empty() || fp.is_empty() || aid.is_empty() {
        return None;
    }
    let health_path = path::join(adir_path, "health.json");
    let h = load_quiet(&health_path).and_then(|v| v.as_dict())?;
    let ip = h.str("ip").map(|s| s.to_string()).unwrap_or_default();
    if ip.is_empty() {
        return None;
    }
    let (ip_th, net_th) = ip_digests(salt, &ip)?;
    let cc = h.str("country").map(|s| s.to_uppercase()).unwrap_or_default();
    let tz = h.str("timezone").map(|s| s.to_string()).unwrap_or_default();
    let asn = h.str("org").map(|s| text::head(&s, 48).to_string()).unwrap_or_default();
    let node = h.str("node").map(|s| text::head(&s, 32).to_string()).unwrap_or_default();

    // 最近一次活跃会话的 Team 仓库摘要（若有）
    let sk = slot_key(tool_name, id);
    let repo_th = load_local()
        .dict("runs")
        .and_then(|r| r.list(&sk))
        .and_then(|l| l.items().last().cloned())
        .and_then(|x| x.as_dict())
        .and_then(|x| x.str("repo_th").map(|s| s.to_string()))
        .unwrap_or_default();

    let plain_doc = dict! {
        "v" => 1,
        "at" => time().trunc() as i64,
        "cc" => cc,
        "tz" => tz,
        "asn" => asn,
        "node" => node,
        "ip_th" => ip_th,
        "net_th" => net_th,
        "repo_th" => repo_th,
    };
    seal_beacon(salt, aid, fp, &plain_doc).ok()
}

pub fn seal_beacon(salt: &str, aid: &str, fp: &str, doc: &Dict) -> R<Dict> {
    let keys = team_keys(salt, BEACON_LABEL)?;
    let ad = blob_ad(&[BEACON_LABEL, aid, fp])?;
    let mut pt = json::dumps(&V::Dict(doc.clone()), json::Fmt::new().compact()).into_bytes();
    let padded = pt.len().div_ceil(BEACON_PAD) * BEACON_PAD;
    pt.resize(padded.max(BEACON_PAD), b' ');
    Ok(blob_seal(&keys, &ad, &pt))
}

pub fn open_beacon(salt: &str, aid: &str, fp: &str, blob: &V) -> Option<Dict> {
    let keys = team_keys(salt, BEACON_LABEL).ok()?;
    let ad = blob_ad(&[BEACON_LABEL, aid, fp]).ok()?;
    let pt = blob_open(&keys, &ad, blob)?;
    let d = std::str::from_utf8(&pt).ok().and_then(|t| json::loads(t).ok()).and_then(|v| v.as_dict())?;
    (d.get("v").and_then(|v| v.as_int()) == Some(1)).then_some(d)
}

pub fn seal_ledger_doc(salt: &str, aid: &str, fp: &str, doc: &Dict) -> R<Dict> {
    let keys = team_keys(salt, RISK_LEDGER_LABEL)?;
    let ad = blob_ad(&[RISK_LEDGER_LABEL, aid, fp])?;
    let raw = json::dumps(&V::Dict(doc.clone()), json::Fmt::new().compact()).into_bytes();
    let z = compress(&raw, 6);
    let mut pt = Vec::with_capacity(4 + z.len());
    pt.extend_from_slice(&(z.len() as u32).to_be_bytes());
    pt.extend_from_slice(&z);
    let padded = pt.len().div_ceil(LEDGER_PAD) * LEDGER_PAD;
    pt.resize(padded.max(LEDGER_PAD), 0);
    Ok(blob_seal(&keys, &ad, &pt))
}

pub fn open_ledger_doc(salt: &str, aid: &str, fp: &str, blob: &V) -> Option<Dict> {
    let keys = team_keys(salt, RISK_LEDGER_LABEL).ok()?;
    let ad = blob_ad(&[RISK_LEDGER_LABEL, aid, fp]).ok()?;
    let pt = blob_open(&keys, &ad, blob)?;
    if pt.len() < 4 {
        return None;
    }
    let zlen = u32::from_be_bytes([pt[0], pt[1], pt[2], pt[3]]) as usize;
    if zlen == 0 || 4 + zlen > pt.len() {
        return None;
    }
    let (raw, more) = decompress_limited(&pt[4..4 + zlen], LEDGER_MAX_PLAIN)?;
    if more {
        return None;
    }
    let d = std::str::from_utf8(&raw).ok().and_then(|t| json::loads(t).ok()).and_then(|v| v.as_dict())?;
    (d.get("v").and_then(|v| v.as_int()) == Some(1)).then_some(d)
}

/// 启动前与 `coffee_check` 并行查询该账号所属 Team 服务器的实时在线设备状态（上限 `timeout_secs` 秒，默认 3 秒）。
/// 返回字典：`{"team": bool, "reachable": bool, "note"?: str, "peers": [{"fp","name","state","idle_age","since_age","beacon"?}]}`
pub fn fetch_online_view(tool: &Tool, key: &str, v: &V, timeout_secs: i64) -> Dict {
    let out = dict! { "team" => false, "reachable" => true, "peers" => List::new() };
    if is_api(v) {
        return out;
    }
    if let Some(reason) = presence_off_reason() {
        // 如果该账号是 Team 分配的却关掉了 presence，标注未能核实其他设备
        if policy_sources(tool).has(&parse_key(key).1.to_lowercase()) {
            out.set("team", true);
            out.set("reachable", false);
            out.set("note", format!("没查其他设备是否在用这个账号：{reason}"));
        }
        return out;
    }
    let Some(hub) = account_team_hub(tool, key, v) else {
        return out;
    };
    out.set("team", true);
    let email = parse_key(key).1.to_lowercase();
    let salt = hub.cfg.at("salt").py_str();
    let my_fp = hub.cfg.at("fp").py_str();
    let Ok(aid) = presence_aid(&salt, tool.name, &email) else {
        out.set("reachable", false);
        out.set("note", "没查到其他设备是否在用这个账号：Team 的配置有问题");
        return out;
    };
    let payload = dict! { "accounts" => List::from_vec(vec![V::from(aid.as_str())]) };
    let Ok((code, resp)) = presence_post(&hub.cfg, "view", &payload, timeout_secs.max(1)) else {
        out.set("reachable", false);
        out.set("note", "没查到其他设备是否在用这个账号：连不上 Team 的服务器");
        return out;
    };
    if code != 200 {
        out.set("reachable", false);
        out.set("note", "没查到其他设备是否在用这个账号：Team 的服务器出错");
        return out;
    }
    let peers = List::new();
    if let Some(rows) = resp.dict("accounts").and_then(|a| a.list(&aid)) {
        for r in rows.items() {
            let Some(rd) = r.as_dict() else { continue };
            let fp = rd.str("fp").map(|s| s.to_string()).unwrap_or_default();
            if fp.is_empty() || fp == my_fp {
                continue;
            }
            let st = rd.str("state").map(|s| s.to_string()).unwrap_or_default();
            let entry = dict! {
                "fp" => fp.as_str(),
                "name" => rd.str("name").map(|s| s.to_string()).unwrap_or_else(|| "其他设备".into()),
                "state" => st,
                "cli" => rd.get("cli").and_then(|x| x.as_int()).unwrap_or(0),
                "app" => matches!(rd.get("app"), Some(V::Bool(true))),
                "since_age" => rd.get("since_age").unwrap_or(V::None),
                "idle_age" => rd.get("idle_age").unwrap_or(V::None),
                "used_age" => rd.get("used_age").unwrap_or(V::None),
            };
            if let Some(b_raw) = rd.get("beacon") {
                if let Some(b_dec) = open_beacon(&salt, &aid, &fp, &b_raw) {
                    entry.set("beacon", b_dec);
                }
            }
            peers.push(entry);
        }
    }
    out.set("peers", peers);
    out
}

/// 后台触发一次风控轨迹与墓碑的 Team `/v1/ledger` 同步（静默，不阻塞前台）
pub fn sync_kick() {
    kick(Some(SYNC_GAP));
}

/// 同上，App 定时查设备、查用量，后台的启动器顺带的：只开着 App、没开着会话的设备，别的设备标记的也几分钟里就收得到
pub fn sync_poll() {
    kick(Some(POLL_GAP));
}

/// 刚改过封号记录、标记：不管刚同步过没有，马上同步一次；手机上的也重新放一次
pub fn changed() {
    kick(None);
    crate::cmd::remote::status_kick();
}

/// gap：离上一轮不到这么久就不起；None 是照样起
fn kick(gap: Option<f64>) {
    // 先看隔了多久：多半是还不到时候，不用读各个 Team 的配置
    if *RO || gap.is_some_and(|gap| (0.0..gap).contains(&(time() - tried(&sync_state())))) {
        return;
    }
    if RiskSettings::current().env_off || hubs().unwrap_or_default().is_empty() {
        return;
    }
    let args: &[&str] = if gap.is_none() { &["_risk-sync", "force"] } else { &["_risk-sync"] };
    spawn_background(args);
}

fn sync_state() -> Dict {
    load_quiet(&path::join(&risk_dir(), STATE_FILE)).and_then(|v| v.as_dict()).unwrap_or_else(|| dict! { "v" => 1 })
}

fn tried(st: &Dict) -> f64 {
    st.get("tried").filter(is_num).and_then(|t| t.as_num()).unwrap_or(0.0)
}

/// 执行一轮跨设备 `/v1/ledger` 轨迹与封号墓碑同步
pub fn sync_now(force: bool, timeout: i64) -> R<bool> {
    let asked = time();
    if *RO || !path::isfile(&CFG) || presence_off_reason().is_some() {
        return Ok(false);
    }
    let hs = hubs()?;
    if hs.is_empty() {
        return Ok(false);
    }
    ensure_risk_dir()?;
    let lock_path = path::join(&risk_dir(), "sync.lock");
    let lock = std::fs::OpenOptions::new().append(true).create(true).open(&lock_path)?;
    // 同时只跑一轮。别的一轮正在跑：平时就算了；刚改过东西的（force）等它跑完，不然那一轮读完以后才改的要到下一次才传得出去
    if !flock_within(&lock, if force { TURN_WAIT } else { 0.0 })? {
        return Ok(false);
    }
    let now = time();
    let st_path = path::join(&risk_dir(), STATE_FILE);
    let st = sync_state();
    // 刚跑过的不再跑；force 的只有等的时候别处又起过一轮才不跑：那一轮是在改完以后开始读的，已经带上了
    let recent = if force { asked } else { now - SYNC_GAP };
    if (recent..=now).contains(&tried(&st)) {
        return Ok(false);
    }
    st.set("tried", now);
    let _ = save_json(&st_path, &V::Dict(st.clone()), Some(0o600), true);

    // 标记的时候说不出是哪个 Team 给的，现在说得出来了的：先补上，这一轮就传
    if let Err(e) = super::cemetery::settle_teams() {
        e.swallowed();
    }
    let local = load_local();
    let mut any_changed = false;
    let mut all_ok = true;
    for h in &hs {
        match sync_one_hub(h, &local, now, timeout) {
            Ok(ch) => any_changed |= ch,
            Err(_) => all_ok = false,
        }
    }
    if all_ok {
        st.set("synced", now);
    }
    let _ = save_json(&st_path, &V::Dict(st), Some(0o600), true);
    if any_changed {
        crate::cmd::remote::status_kick();
    }
    Ok(all_ok)
}

fn sync_one_hub(hub: &Hub, local: &Dict, now: f64, timeout: i64) -> R<bool> {
    let salt = hub.cfg.at("salt").py_str();
    let my_fp = hub.cfg.at("fp").py_str();
    let tomb_aid = presence_aid(&salt, TOMB_SLOT_TOOL, "")?;

    // 收集归属这台 Team 服务器的官方账号：(aid, tool_name, email, sk)
    let mut items: Vec<(String, &'static str, String, String)> = Vec::new();
    for tool in tools() {
        if tool.kind != crate::core::tool::Kind::Claude && !path::exists(&tool.table) {
            continue;
        }
        let Some(V::Dict(table)) = load_quiet(&tool.table) else { continue };
        let _u = Using::tool(tool);
        let src = policy_sources(tool);
        for (k, v) in table.items() {
            if route(&src, &k, &v) != Some(hub.kind) {
                continue;
            }
            let email = parse_key(&k).1.to_lowercase();
            let slot_tool = format!("{RISK_LEDGER_LABEL}:{}", tool.name);
            let aid = presence_aid(&salt, &slot_tool, &email)?;
            let sk = slot_key(tool.name, &acct_id(&k, tool));
            items.push((aid, tool.name, email, sk));
        }
    }
    // 最多 63 个账号 + 1 个墓碑槽 = 64（对齐服务器的 MAX_ACCOUNTS）。这个 Team 给的账号都不在账号表里了的设备也同步墓碑槽：封号记录、标记照样有
    items.truncate(63);

    let put = Dict::new();
    let get = List::new();
    let remote_path = path::join(&risk_dir(), &hub.kind.file("remote.json"));
    let before = load_quiet(&remote_path).and_then(|p| p.as_dict());

    // 1) 本机墓碑槽（含 unban 时间戳，供全队 LWW 合并），人标的套餐、来源另放一个列表
    let tomb_doc = tomb_doc(local, &hub.kind.team(), now);
    let marked = marks::outgoing(local, before.as_ref(), &hub.kind.team(), now);
    if !marked.is_empty() {
        tomb_doc.set("marks", marked);
    }
    put.set(tomb_aid.as_str(), seal_ledger_doc(&salt, &tomb_aid, &my_fp, &tomb_doc)?);
    get.push(V::from(tomb_aid.as_str()));

    // 2) 各账号近 14 天轨迹槽（仅发 Team 盐摘要 + 国家/时区/ASN/节点/时间戳）
    let cut_traj = now - TRAJECTORY_TTL;
    for (aid, _, _, sk) in &items {
        let exits_out = List::new();
        if let Some(el) = local.dict("exits").and_then(|e| e.list(sk)) {
            for e in el.items() {
                if let Some(ed) = e.as_dict() {
                    if ed.get("at").and_then(|t| t.as_num()).is_some_and(|t| t >= cut_traj) {
                        exits_out.push(dict! {
                            "at" => ed.get("at").unwrap_or(V::Int(0)),
                            "cc" => ed.str("cc").map(|s| s.to_string()).unwrap_or_default(),
                            "tz" => ed.str("tz").map(|s| s.to_string()).unwrap_or_default(),
                            "asn" => ed.str("asn").map(|s| s.to_string()).unwrap_or_default(),
                            "node" => ed.str("node").map(|s| s.to_string()).unwrap_or_default(),
                            "ip_th" => ed.str("ip_th").map(|s| s.to_string()).unwrap_or_default(),
                            "net_th" => ed.str("net_th").map(|s| s.to_string()).unwrap_or_default(),
                        });
                    }
                }
            }
        }
        let runs_out = List::new();
        if let Some(rl) = local.dict("runs").and_then(|r| r.list(sk)) {
            for r in rl.items() {
                if let Some(rd) = r.as_dict() {
                    let end_or_at = rd.get("end").or_else(|| rd.get("at")).and_then(|t| t.as_num()).unwrap_or(0.0);
                    if end_or_at >= cut_traj {
                        let d = dict! {
                            "at" => rd.get("at").unwrap_or(V::Int(0)),
                            "cc" => rd.str("cc").map(|s| s.to_string()).unwrap_or_default(),
                            "repo_th" => rd.str("repo_th").map(|s| s.to_string()).unwrap_or_default(),
                        };
                        if let Some(end) = rd.get("end") {
                            d.set("end", end);
                        }
                        runs_out.push(d);
                    }
                }
            }
        }
        let acc_doc = dict! { "v" => 1, "at" => now.trunc() as i64, "exits" => exits_out, "runs" => runs_out };
        put.set(aid.as_str(), seal_ledger_doc(&salt, aid, &my_fp, &acc_doc)?);
        get.push(V::from(aid.as_str()));
    }

    let req = dict! { "put" => put, "get" => get, "have" => Dict::new() };
    let (code, resp) = presence_post(&hub.cfg, "ledger", &req, timeout)?;
    if code != 200 {
        return Err(crate::py::Fail::Value(format!("ledger sync HTTP {code}")));
    }

    // 解析其他设备传回的轨迹与墓碑（/v1/ledger 返回在 "cost" 字典下）
    let remote_accounts = Dict::new();
    let remote_tombs = List::new();
    let mut slots: Vec<Dict> = Vec::new();
    if let Some(accts) = resp.dict("cost").or_else(|| resp.dict("accounts")) {
        fetch_rest(&accts, |req| {
            let (code, more) = presence_post(&hub.cfg, "ledger", &req, timeout).ok()?;
            more.dict("cost").filter(|_| code == 200)
        });
        for (_, _, dec) in from_others(&accts, &salt, &tomb_aid, &[]) {
            for tb in tombs_in(&dec) {
                remote_tombs.push(tb);
            }
            slots.push(dec);
        }
        let last = before.as_ref().and_then(|b| b.dict("accounts")).unwrap_or_default();
        for (aid, tool_name, email, _) in &items {
            let key = format!("{tool_name}:{email}");
            let devs = List::new();
            for (fp, name, dec) in from_others(&accts, &salt, aid, &dicts(&last, &key)) {
                // 它哪个时刻传的（at）不留：每传一次都变，下面就看不出别的变没变
                devs.push(dict! {
                    "fp" => fp,
                    "name" => name,
                    "exits" => dec.list("exits").unwrap_or_default(),
                    "runs" => dec.list("runs").unwrap_or_default(),
                });
            }
            if !devs.is_empty() {
                remote_accounts.set(key, devs);
            }
        }
    }

    keep_aged(&remote_tombs, before.as_ref().and_then(|p| p.list("tombstones")), now);
    let new_doc = dict! { "v" => 1, "accounts" => remote_accounts, "tombstones" => remote_tombs };
    let marked = marks::incoming(&slots, before.as_ref(), now);
    if !marked.is_empty() {
        new_doc.set("marks", marked);
    }
    // 和上一次收到的一样就不重写：App 看着这个文件，改写一次就重读一次；手机上的也不用重新放
    let same = before.is_some_and(|b| {
        b.pop("synced_at");
        V::Dict(b).py_eq(&V::Dict(new_doc.clone()))
    });
    if !same {
        new_doc.set("synced_at", now.trunc() as i64);
        save_json(&remote_path, &V::Dict(new_doc), Some(0o600), true)?;
    }
    Ok(!same)
}

/// 服务器回的一个槽里别的设备的那几行（这台设备自己的、移除了的不要）
fn rows_of(accts: &Dict, aid: &str) -> Vec<Dict> {
    let on = |row: &Dict, k: &str| matches!(row.get(k), Some(V::Bool(true)));
    let mut rows = dicts(accts, aid);
    rows.retain(|row| !on(row, "me") && !on(row, "revoked"));
    rows
}

/// 一次回不完的，那几行只有认证码、没有内容（blob）：接着要，直到都有了。已经拿到的带着认证码（have），服务器不再回、也就不占地方。
/// accts 是头一次回的 {槽: 各台设备的一行}，要到的填进去；ask 发一个请求，没成是 None：要到多少算多少
fn fetch_rest(accts: &Dict, mut ask: impl FnMut(Dict) -> Option<Dict>) {
    let mut left = usize::MAX;
    loop {
        let (get, have) = (List::new(), Dict::new());
        let mut short = 0;
        for aid in accts.keys() {
            let (held, bare): (Vec<Dict>, Vec<Dict>) = rows_of(accts, &aid).into_iter().partition(|row| row.truthy("blob"));
            if bare.is_empty() {
                continue;
            }
            short += bare.len();
            get.push(&*aid);
            have.set(aid, Dict::from_pairs(held.iter().filter_map(|row| Some((row.str("fp")?, row.get("tag")?)))));
        }
        // 都有了；或者上一次一份也没多要到（照理不会：一份最多 96 KB），不再要
        if short == 0 || short >= left {
            return;
        }
        left = short;
        let Some(more) = ask(dict! { "get" => get, "have" => have }) else { return };
        for aid in more.keys() {
            let held = dicts(accts, &aid);
            let filled = dicts(&more, &aid).into_iter().map(|row| {
                let had = held.iter().find(|x| x.truthy("blob") && x.str("fp") == row.str("fp"));
                V::Dict(had.filter(|_| !row.truthy("blob")).cloned().unwrap_or(row))
            });
            accts.set(aid, List::from_vec(filled.collect()));
        }
    }
}

/// 别的设备放在一个槽（aid）里的：(设备指纹, 设备名, 解开的明文)。这一轮没要到内容的照上一次收到的（last：remote.json 里的那几台）。
/// 照指纹排：服务器把刚传过的设备排在前面，照它的先后存的话，谁都没有变化也会当成变了（sync_one_hub 的 same）
fn from_others(accts: &Dict, salt: &str, aid: &str, last: &[Dict]) -> Vec<(String, String, Dict)> {
    let one = |row: Dict| {
        let fp = row.str("fp").map(|s| s.to_string()).unwrap_or_default();
        let name = row.str("name").map(|s| s.to_string()).unwrap_or_else(|| "其他设备".into());
        let dec = match row.get("blob").filter(V::truthy) {
            Some(blob) => open_ledger_doc(salt, aid, &fp, &blob)?,
            None => last.iter().find(|x| x.str("fp").as_deref() == Some(&fp))?.clone(),
        };
        Some((fp, name, dec))
    };
    let mut all: Vec<_> = rows_of(accts, aid).into_iter().filter_map(one).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

/// 给一个 Team（team 是它的编号）的墓碑槽的明文。只有脱敏字段和 Team 盐摘要，没有本机盐摘要。
/// - 正式的，30 天以内标记、撤销的（以前收到它的设备还留着：keep_aged）给每一个 Team：都要拦；
/// - 只剩统计用的（补标记的、标记了 30 天以上的）放在 `late` 里（为什么见文件开头），只给给它的那个 Team，这台设备留多久就传多久。
///
/// 人改过是哪个 Team 给的（withdrawn_from），告诉原来那个 Team 的设备别再留着
fn tomb_doc(local: &Dict, team: &str, now: f64) -> Dict {
    let (tombs, late) = (List::new(), List::new());
    let mut ids: Vec<String> = Vec::new();
    for tb in dicts(local, "tombstones") {
        let since = |k: &str, ttl: f64| tb.get(k).and_then(|t| t.as_num()).is_some_and(|t| t >= now - ttl);
        let recent = since("banned_at", TOMBSTONE_TTL) || since("unbanned_at", TOMBSTONE_TTL);
        let ours = tb.str("team").as_deref() == Some(team);
        let aside = is_late(&tb) || !recent;
        if aside && !(ours && since("banned_at", CEMETERY_TTL)) {
            continue;
        }
        ids.extend(tb.str("id").map(|id| id.to_string()));
        let text = |k: &str| tb.str(k).map(|s| s.to_string()).unwrap_or_default();
        let wire = dict! {
            "id" => text("id"),
            "tool" => text("tool"),
            "acct_th" => text("acct_th"),
            "hint" => text("hint"),
            "banned_at" => tb.get("banned_at").unwrap_or(V::Int(0)),
            "by" => marked_by(&tb, true),
        };
        // 用了多久、花了多少、什么套餐只传给给它的那个 Team（折合金额也是这样：cmd/hub.rs 的 route）
        for k in PAST_KEYS.iter().filter(|_| ours).chain(&["unbanned_at"]) {
            if let Some(v) = tb.get(k) {
                wire.set(*k, v);
            }
        }
        if aside {
            late.push(wire);
            continue;
        }
        for k in ["ip_ths", "net_ths", "nodes", "repo_ths"] {
            wire.set(k, tb.list(k).unwrap_or_default());
        }
        tombs.push(wire);
    }
    // 时间写成很早以前：哪一版 cca 都当它过期了，不列出来，只照编号把以前收到的那一条扔掉（keep_aged）；别的设备自己标记的不受影响
    for (tool, id) in withdrawn_from(local, team).into_iter().filter(|(_, id)| !ids.contains(id)) {
        late.push(dict! { "id" => id, "tool" => tool, "banned_at" => 1, "unbanned_at" => 1 });
    }
    let doc = dict! { "v" => 1, "at" => now.trunc() as i64, "tombstones" => tombs };
    if !late.is_empty() {
        doc.set("late", late);
    }
    doc
}

/// 别的设备的墓碑槽里的封号记录。只给统计用的（`late` 里的）和正式的存在一起，记着 late
fn tombs_in(doc: &Dict) -> Vec<V> {
    let list = |k: &str| doc.list(k).map(|l| l.items()).unwrap_or_default();
    let late = list("late");
    for tb in late.iter().filter_map(V::as_dict) {
        tb.set("late", true);
    }
    [list("tombstones"), late].concat()
}

/// 过了 TOMBSTONE_TTL 的封号记录不一定还有设备在传（标记它的设备不在 Team 里了、是 4.1.24 及以前的 cca）：以前收到的（prev）接着留到
/// CEMETERY_TTL，各台设备上的 Claude 墓碑才一样（只给那一页统计，不再拦：store.rs 的 all_active_tombstones 只看 30 天以内的）。撤销了的不留；
/// 这一次又传来的（撤销的、换了 Team 的）照传来的
fn keep_aged(fresh: &List, prev: Option<List>, now: f64) {
    let ids: Vec<String> = fresh.items().iter().filter_map(|x| x.as_dict()?.str("id").map(|s| s.to_string())).collect();
    for tb in prev.map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict) {
        let at = tb.get("banned_at").and_then(|t| t.as_num()).unwrap_or(0.0);
        let aged = (now - CEMETERY_TTL..now - TOMBSTONE_TTL).contains(&at);
        if aged && !tomb_is_unbanned(&tb) && !ids.iter().any(|i| Some(i.as_str()) == tb.str("id").as_deref()) {
            fresh.push(tb);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aged_records_stay_until_they_are_revoked() {
        let now = 1_800_000_000.0;
        let day = 86400.0;
        let tb = |id: &str, days: f64| dict! { "id" => id, "banned_at" => now - days * day };
        let ids =
            |l: &List| -> Vec<String> { l.items().iter().map(|x| x.as_dict().unwrap().str("id").unwrap().to_string()).collect() };
        let gone = tb("ee", 50.0);
        gone.set("unbanned_at", now - 40.0 * day);
        let prev = List::from_vec([tb("aa", 31.0), tb("bb", 29.0), tb("cc", 364.0), tb("dd", 366.0), gone].map(V::Dict).to_vec());
        let fresh = List::new();
        keep_aged(&fresh, Some(prev.clone()), now);
        assert_eq!(ids(&fresh), ["aa", "cc"], "30 天以内的照这一次传来的，一年以前的、撤销了的不留");
        // 以前封的，这一次说撤销了：照传来的，不接着留原来那一条
        let revoked = tb("aa", 31.0);
        revoked.set("unbanned_at", now - day);
        let fresh = List::from_vec(vec![V::Dict(revoked)]);
        keep_aged(&fresh, Some(prev), now);
        assert_eq!(ids(&fresh), ["aa", "cc"]);
        assert!(tomb_is_unbanned(&fresh.items()[0].as_dict().unwrap()));
    }

    #[test]
    fn records_for_the_numbers_travel_apart() {
        let now = 1_800_000_000.0;
        let day = 86400.0;
        let tb = |id: &str, team: &str, days: f64, more: &Dict| {
            let d = dict! {
                "id" => id, "tool" => "claude", "acct_h" => "0011", "acct_th" => "2233", "hint" => "老号", "by" => "mini", "team" => team,
                "banned_at" => now - days * day, "requests" => 7,
            };
            d.update(more);
            V::Dict(d)
        };
        let nodes = dict! { "nodes" => vec![V::from("US-A")] };
        let late = dict! { "late" => true };
        let undone = |days: f64| dict! { "late" => true, "unbanned_at" => now - days * day };
        let local = dict! {
            "tombstones" => vec![
                tb("aa", "t1", 1.0, &nodes),
                tb("bb", "t1", 2.0, &late),
                tb("cc", "t2", 2.0, &late),
                tb("dd", "", 2.0, &late),
                tb("ee", "t1", 31.0, &late),
                tb("ff", "t1", 40.0, &undone(1.0)),
                tb("gg", "t1", 100.0, &nodes),
                tb("hh", "t2", 100.0, &nodes),
                tb("ii", "t2", 3.0, &nodes),
                tb("jj", "t1", 366.0, &late),
                tb("kk", "t1", 200.0, &undone(90.0)),
            ],
            // 以前是 t1 的、人改成别的 Team 的；aa 又改回来了
            "withdrawn" => vec![
                V::Dict(dict! { "team" => "t1", "tool" => "claude", "id" => "cc", "at" => now }),
                V::Dict(dict! { "team" => "t1", "tool" => "claude", "id" => "aa", "at" => now }),
                V::Dict(dict! { "team" => "t2", "tool" => "claude", "id" => "bb", "at" => now }),
            ],
        };
        let doc = tomb_doc(&local, "t1", now);
        let ids = |v: &[V]| -> String {
            v.iter().map(|x| x.as_dict().unwrap().str("id").unwrap().to_string()).collect::<Vec<_>>().join(" ")
        };
        let list = |k: &str| doc.list(k).unwrap().items();
        // 只剩统计用的（补标记的、标记了 30 天以上的）不和正式的放在一起（旧的 cca 只看 tombstones，会照正式的拦），也只给给它的那个 Team，
        // 传到满一年
        assert_eq!((ids(&list("tombstones")), ids(&list("late"))), ("aa ii".to_string(), "bb ee ff gg kk cc".to_string()));
        let one = list("late")[0].as_dict().unwrap();
        assert_eq!((one.str("acct_th").as_deref(), one.get("requests").and_then(|v| v.as_int())), (Some("2233"), Some(7)));
        for no in ["acct_h", "team", "nodes", "late"] {
            assert!(one.get(no).is_none(), "{no}");
        }
        let theirs = list("tombstones")[1].as_dict().unwrap();
        assert!(theirs.get("requests").is_none() && theirs.get("nodes").is_some(), "别的 Team 给的：照样拦，花了多少不传");
        assert!(
            tomb_doc(&dict! { "tombstones" => vec![tb("aa", "t1", 1.0, &nodes)] }, "t9", now).list("late").is_none(),
            "没有的不写"
        );
        // 收到的一头：放在一起，记着只给统计用
        let got = tombs_in(&doc);
        assert_eq!(ids(&got), "aa ii bb ee ff gg kk cc");
        let flags: Vec<bool> = got.iter().map(|x| is_late(&x.as_dict().unwrap())).collect();
        assert_eq!(flags, [false, false, true, true, true, true, true, true]);
        // 不再是这个 Team 的那一条：以前收到的不接着留，自己也当它早就过期了
        let fresh = List::from_vec(got);
        keep_aged(&fresh, Some(List::from_vec(vec![tb("cc", "t1", 50.0, &late), tb("zz", "t1", 50.0, &late)])), now);
        assert_eq!(ids(&fresh.items()), "aa ii bb ee ff gg kk cc zz");
        let gone = fresh.items()[7].as_dict().unwrap();
        assert!(tomb_is_unbanned(&gone) && gone.get("banned_at").and_then(|v| v.as_num()).unwrap() < now - CEMETERY_TTL);
    }

    #[test]
    fn other_devices_come_in_the_same_order() {
        let (salt, aid) = ("00112233445566778899aabbccddeeff", "abcdef0123456789abcdef0123456789");
        let row = |fp: &str, more: &Dict| {
            let d = dict! { "fp" => fp, "name" => fp.to_uppercase(), "blob" => seal_ledger_doc(salt, aid, fp, &dict! { "v" => 1 }).unwrap() };
            d.update(more);
            V::Dict(d)
        };
        let none = Dict::new();
        let (a, b) = (row("aa", &none), row("bb", &none));
        // 自己的、移除了的、没带内容的、解不开的不算
        let rest = [
            row("cc", &dict! { "me" => true }),
            row("dd", &dict! { "revoked" => true }),
            row("ee", &dict! { "blob" => V::None }),
            V::Dict(dict! { "fp" => "ff" }),
        ];
        let seen = |rows: Vec<V>| -> Vec<(String, String)> {
            let accts = dict! { aid => rows };
            from_others(&accts, salt, aid, &[]).into_iter().map(|(fp, name, _)| (fp, name)).collect()
        };
        let want = [("aa".to_string(), "AA".to_string()), ("bb".to_string(), "BB".to_string())];
        assert_eq!(seen([vec![a.clone(), b.clone()], rest.to_vec()].concat()), want);
        assert_eq!(seen([rest.to_vec(), vec![b, a]].concat()), want, "谁刚传过不影响先后");
        assert!(seen(Vec::new()).is_empty() && from_others(&none, salt, aid, &[]).is_empty());
        // 这一轮没要到内容的：照上一次收到的，上一次也没有的还是没有
        let last = [dict! { "fp" => "ee", "runs" => vec![V::from(7)] }, dict! { "fp" => "gone" }];
        let got = from_others(&dict! { aid => rest.to_vec() }, salt, aid, &last);
        assert_eq!((got.len(), got[0].0.as_str(), got[0].2.list("runs").unwrap().len()), (1, "ee", 1));
    }

    #[test]
    fn what_did_not_fit_is_asked_for_in_the_same_round() {
        // 三个槽、八份别的设备的内容。照服务器的规矩回（server/store/sync.rs 的 cost_sync）：照问的先后给，一次最多 room 份；自己的、
        // 带着认证码来问的不给
        let slots = [("s1", vec!["me", "a", "b"]), ("s2", vec!["a", "b", "c"]), ("s3", vec!["a", "me", "b", "c"])];
        let reply = |req: &Dict, mut room: usize| -> Dict {
            let out = Dict::new();
            for aid in req.list("get").unwrap().strs() {
                let had = req.dict("have").and_then(|h| h.dict(&aid)).unwrap_or_default();
                let rows = &slots.iter().find(|(id, _)| **id == *aid).unwrap().1;
                let one = |fp: &&str| {
                    let row = dict! { "fp" => *fp, "me" => *fp == "me", "tag" => format!("{aid} {fp}") };
                    if *fp != "me" && had.str(fp) != row.str("tag") && room > 0 {
                        row.set("blob", row.at("tag"));
                        room -= 1;
                    }
                    V::Dict(row)
                };
                out.set(aid.clone(), rows.iter().map(one).collect::<Vec<V>>());
            }
            out
        };
        let first = || reply(&dict! { "get" => vec![V::from("s1"), V::from("s2"), V::from("s3")] }, 3);
        // 有内容的那几份（每一份的内容就是它自己的认证码）
        let held = |accts: &Dict| -> Vec<String> {
            let rows = slots.iter().flat_map(|(aid, _)| dicts(accts, aid));
            rows.filter_map(|row| Some((row.str("blob")?, row.str("tag")?))).map(|(b, _)| b.to_string()).collect()
        };
        let accts = first();
        assert_eq!(held(&accts), ["s1 a", "s1 b", "s2 a"]);
        let mut asked = Vec::new();
        fetch_rest(&accts, |req| {
            asked.push(format!(
                "{} {}",
                req.list("get").unwrap().strs().join(","),
                req.dict("have").unwrap().dict("s2").map_or(0, |h| h.len())
            ));
            Some(reply(&req, 3))
        });
        assert_eq!(held(&accts), ["s1 a", "s1 b", "s2 a", "s2 b", "s2 c", "s3 a", "s3 b", "s3 c"]);
        assert_eq!(asked, ["s2,s3 1", "s3 0"], "都有了的槽不再问，拿到过的带着认证码");
        fetch_rest(&accts, |_| panic!("都有了，不再要"));
        // 没要成、一份也没多给的：拿到的都留着，不一直要下去
        for more in [None, Some(0)] {
            let (accts, mut n) = (first(), 0);
            fetch_rest(&accts, |req| {
                n += 1;
                more.map(|room| reply(&req, room))
            });
            assert_eq!((held(&accts).len(), n), (3, 1));
        }
        // 要的时候有一台设备又传了一次（认证码变了）、新的这一份没轮到给：先用已经拿到的
        let accts = first();
        fetch_rest(&accts, |req| {
            let more = reply(&req, 3);
            if let Some(row) = dicts(&more, "s2").first() {
                row.set("tag", "new");
            }
            Some(more)
        });
        assert_eq!((held(&accts).len(), dicts(&accts, "s2")[0].str("blob").as_deref()), (8, Some("s2 a")));
    }

    #[test]
    fn beacon_and_ledger_roundtrip_and_reject_tamper() {
        let salt = "00112233445566778899aabbccddeeff";
        let aid = "abcdef0123456789abcdef0123456789";
        let fp = "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        let doc = dict! { "v" => 1, "cc" => "US", "node" => "US-A", "ip_th" => "1122334455667788" };

        let b = seal_beacon(salt, aid, fp, &doc).unwrap();
        let dec = open_beacon(salt, aid, fp, &V::Dict(b.clone())).unwrap();
        assert_eq!(dec.str("cc").as_deref(), Some("US"));
        assert!(open_beacon(salt, aid, "SHA256:BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB", &V::Dict(b)).is_none());

        let l = seal_ledger_doc(salt, aid, fp, &doc).unwrap();
        let ldec = open_ledger_doc(salt, aid, fp, &V::Dict(l.clone())).unwrap();
        assert_eq!(ldec.str("node").as_deref(), Some("US-A"));
        assert!(open_ledger_doc(salt, "00000000000000000000000000000000", fp, &V::Dict(l)).is_none());
    }
}
