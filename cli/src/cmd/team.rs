//! Team（docs/dev/team.md）：一组设备加一份配置（哪些账号、各走哪个节点、节点的定义），配置由管理员的设备维护、存在这个 Team 的
//! 同步服务器上（cca-core team-server，代码在 cli/src/server/）。这一份是设备这一头的子命令：拿邀请加入、取自己的那一份配置、退出、列出；
//! 管理员的（建 Team、接上服务器、邀请、授权、发布）在 team/admin.rs，线上格式在 team/doc.rs，本机的状态在 core/team.rs。
//!
//! 取回来的配置先验根密钥的签名（照加入时钉住的根公钥）、再认证解密，序号不比手里那一份大的不要，验过了才写进 doc.json。
//! 这一步还只是把配置取到本机：账号表照它对账是下一阶段的事（docs/dev/team.md 的阶段表）。

use super::cost::COST_DIR;
use super::hub::{hex32, host_name, host_of, keygen, name_ok, NAME_BAD};
use super::keyshare::is_num;
use super::login::ios_ssh::key_follow;
use super::presence::{flock, key_at, presence_get, presence_post, PRESENCE_DIR};
use super::router::device_id;
use super::{arity, Cmd};
use crate::core::base::Lock;
use crate::core::ctx::{cfg_save, ctx, team_dropped_open};
use crate::core::model::cfg_load;
use crate::core::model::{acct_id, label_of, parse_key};
use crate::core::team::{
    forget_grants, grants, index_order, index_path, load_team, team_dir, team_doc, team_path, teams, Role, Team, TEAMS_DIR,
};
use crate::core::tool::{tools, Tool};
use crate::py::fs::{self, load_quiet, save_json};
use crate::py::io::read_stdin_text;
use crate::py::obj::{str_list, Dict, V};
use crate::py::time::time;
use crate::py::{exit, json, path, text, Fail, R};
use crate::{dict, out};
use doc::{admins_open, doc_admins_epoch, envelope_open, invite_decode, invite_parts, pub_proof, team_id, AdminList, Invite};

mod admin;
pub mod browserconf;
pub mod commercial;
pub mod doc;
pub mod plans;
pub mod route;
pub use admin::ios::{team_hosts, team_phone, TeamPhone};
pub use admin::password::team_password;

/// 这个模块的子命令
pub const CMDS: &[Cmd] = &[
    Cmd::all("team-join", cmd_team_join),
    Cmd::all("team-sync", cmd_team_sync),
    Cmd::all("team-leave", cmd_team_leave),
    Cmd::all("team-list", cmd_team_list),
    Cmd::all("team-apply", cmd_team_apply),
    Cmd::all("team-dropped", cmd_team_dropped),
    Cmd::all("team-new", admin::cmd_team_new),
    Cmd::all("team-candidates", admin::cmd_team_candidates),
    Cmd::all("team-attach", admin::cmd_team_attach),
    Cmd::all("team-deploy", admin::cmd_team_deploy),
    Cmd::all("team-undeploy", admin::cmd_team_undeploy),
    Cmd::all("team-hosted", admin::cmd_team_hosted),
    Cmd::all("team-invite", admin::cmd_team_invite),
    Cmd::all("team-devices", admin::cmd_team_devices),
    Cmd::all("team-revoke", admin::cmd_team_revoke),
    Cmd::all("team-grant", admin::cmd_team_grant),
    Cmd::all("team-rename", admin::cmd_team_rename),
    Cmd::all("team-import", admin::cmd_team_import),
    Cmd::all("team-config", admin::config::cmd_team_config),
    Cmd::all("team-map", admin::cmd_team_map),
    Cmd::all("team-node-ls", admin::nodes::cmd_team_node_ls),
    Cmd::all("team-node-add", admin::nodes::cmd_team_node_add),
    Cmd::all("team-node-copy", admin::nodes::cmd_team_node_copy),
    Cmd::all("team-node-rm", admin::nodes::cmd_team_node_rm),
    Cmd::all("team-node-install", admin::nodes::cmd_team_node_install),
    Cmd::all("team-node-testconfig", admin::nodes::cmd_team_node_testconfig),
    Cmd::all("team-node-verdict", admin::nodes::cmd_team_node_verdict),
    Cmd::all("team-relay", admin::relay::cmd_team_relay),
    Cmd::all("team-entries", admin::entry::cmd_team_entries),
    Cmd::all("team-alias", admin::cmd_team_alias),
    Cmd::all("team-alias-lock", admin::cmd_team_alias_lock),
    Cmd::all("team-forwarder", admin::cmd_team_forwarder),
    Cmd::all("team-mail", admin::cmd_team_mail),
    Cmd::all("team-password", admin::password::cmd_team_password),
    Cmd::all("team-ios", admin::ios::cmd_team_ios),
    Cmd::all("team-name", admin::cmd_team_name),
    Cmd::all("team-publish", admin::cmd_team_publish),
    Cmd::all("team-admin", admin::cmd_team_admin),
    Cmd::all("team-activate", commercial::cmd_team_activate),
    Cmd::all("team-browser-profile", commercial::cmd_team_browser_profile),
    Cmd::all("team-browser-config", browserconf::cmd_team_browser_config),
    Cmd::all("team-pay", commercial::cmd_team_pay),
    Cmd::all("team-plans", plans::cmd_team_plans),
    Cmd::all("commercial-issue", commercial::cmd_commercial_issue),
];

/// 没成：stdout 是「原因码\t原因」，退出码 1（bash 里成了 FAIL_CODE=team_原因码）
fn fail<T>(code: &str, why: &str) -> R<T> {
    out!("{code}\t{why}");
    exit(1)
}

fn now() -> i64 {
    time().trunc() as i64
}

/// 公钥文件的前两段（ssh-ed25519 AAAA…）
fn pub_line(key: &str) -> R<String> {
    Ok(text::split_ws(&fs::read_text(&format!("{key}.pub"))?).into_iter().take(2).collect::<Vec<_>>().join(" "))
}

/// presence_post 用的配置：拿 key 这把私钥签名（设备的，或者管理员的根密钥）
fn cfg_of(url: &str, pins: &[String], key: String, fp: String) -> Dict {
    dict! { "url" => url, "pins" => str_list(pins), "key" => key, "fp" => fp }
}

/// 服务器有别的地址（入口）时配置里带上它们和记着走哪一个的文件（team/route.rs）；没有入口的 Team 的配置和以前一样
pub(crate) fn routed(cfg: Dict, t: &Team) -> Dict {
    let alt = t.alt();
    if !alt.is_empty() {
        cfg.set("alt", str_list(&alt));
        cfg.set("route", t.path("route.json"));
    }
    cfg
}

/// 这台设备在这个 Team 里的配置（拿它自己的密钥签名）；没接上服务器、密钥不见了是给人看的原因
fn device_cfg(t: &Team) -> R<Result<Dict, String>> {
    if !t.attached() {
        return Ok(Err(format!("「{}」还没有接上同步服务器（cca team attach）", t.name)));
    }
    Ok(match key_at(&t.path("id_ed25519"))? {
        Some((key, fp)) => Ok(routed(cfg_of(&t.url, &t.pins, key, fp), t)),
        None => Err(format!(
            "这台设备在「{}」里的密钥不见了（~/.cca/teams/{}/id_ed25519）：退出以后向管理员要一个新的邀请",
            t.name, t.id
        )),
    })
}

/// 请求没成的原因码和原因（url 是给人看的服务器地址）
fn fault(url: &str, code: i64, j: &Dict) -> (&'static str, String) {
    let err = j.str("error").map(|e| e.to_string()).unwrap_or_default();
    let host = host_of(url);
    match (code, err.as_str()) {
        (0, "pin") => {
            ("pin", "服务器的证书和钉住的指纹对不上（可能有人冒充服务器，也可能服务器换了证书：问一下 Team 的管理员）".into())
        }
        (0, "cert") => ("cert", format!("Team 的同步服务器（{host}）的证书验证不过：不是受信任的机构签的，或者和地址对不上")),
        (0, "sign") => ("sign", "没法用这台设备的密钥签名（ssh-keygen）".into()),
        (0, _) => ("unreachable", format!("连不上 Team 的同步服务器（{host}）")),
        (403, "unknown_device") => ("unknown", "Team 的同步服务器不认这台设备了".into()),
        (403, _) => ("denied", "Team 的同步服务器不认这个签名".into()),
        (404, _) => ("old", format!("{host} 不是 Team 的同步服务器（没有用 --mode team 运行），或者它的版本太旧")),
        (400, "clock") => {
            let gap = j.get("now").filter(is_num).and_then(|n| n.as_num()).map(|n| (time() - n).abs());
            let secs = gap.filter(|g| g.is_finite()).map_or(String::new(), |g| format!(" {:.0} 秒", g.trunc()));
            ("clock", format!("这台设备的时间和服务器差了{secs}：打开系统设置里日期与时间的自动设置"))
        }
        (429, _) => ("busy", "请求太频繁，稍后再试".into()),
        _ => ("server", format!("Team 的同步服务器出错了（HTTP {code}）")),
    }
}

/// 把 Team 记进 index.json（加入的先后；已经在的不动）。这台机器还没有 device_id 时顺便生成、写进 config.json：折合金额的密文里写着它
/// （dv），同一台机器在几台服务器上、退出又加入过都认得出是一台。有路由器的机器同步路由器时就有了（router.rs 的 device_id）；没有路由器的
/// 靠这里（3.5.2 是加入自己的同步服务器时生成的）
fn index_add(tid: &str) -> R<()> {
    let _lk = Lock::acquire()?;
    let c = cfg_load()?;
    if !c.truthy("device_id") {
        device_id(&c);
        cfg_save(&c)?;
    }
    let mut order = index_order();
    if !order.iter().any(|t| t == tid) {
        order.push(tid.to_string());
        save_json(&index_path(), &V::Dict(dict! { "v" => 1, "order" => str_list(&order) }), Some(0o600), true)?;
    }
    Ok(())
}

fn index_remove(tid: &str) -> R<()> {
    let _lk = Lock::acquire()?;
    let had = index_order();
    let order: Vec<String> = had.iter().filter(|t| *t != tid).cloned().collect();
    if order.len() != had.len() {
        save_json(&index_path(), &V::Dict(dict! { "v" => 1, "order" => str_list(&order) }), Some(0o600), true)?;
    }
    Ok(())
}

/// 这个 Team 在本机的文件一次只让一个进程改（同步配置、管理员的命令）：拿着 teams/<编号>/lock 的锁。锁着的时候会联网（最多几十秒），
/// 所以不用全局的那一把（Lock）；同一个进程里别拿两次（flock 按打开的文件算：会等自己）
fn team_lock(tid: &str) -> R<std::fs::File> {
    let f = std::fs::OpenOptions::new().append(true).create(true).open(team_path(tid, "lock"))?;
    if !flock(&f, libc::LOCK_EX) {
        return Err(Fail::Die("锁不上这个 Team 的状态（teams/…/lock）".into()));
    }
    Ok(f)
}

fn save_team(tid: &str, j: &Dict) -> R<()> {
    save_json(&team_path(tid, "team.json"), &V::Dict(j.copy()), Some(0o600), true)
}

/// 本机记着的这个 Team 整个删掉（目录和 index.json 里的那一项）
fn forget(tid: &str) -> R<()> {
    let d = team_dir(tid);
    if path::isdir(&d) {
        fs::rmtree(&d)?;
    }
    drop_synced(tid);
    forget_grants();
    index_remove(tid)
}

/// 经这个 Team 的服务器同步时留在这台设备上的状态文件（presence/、cost/ 里 team.<编号>. 开头的）删掉：退出了、被管理员移除了以后
/// 不再读它们，而 cost 里那一份是解开了的别的设备的折合金额，不该留着
fn drop_synced(tid: &str) {
    let prefix = format!("team.{tid}.");
    for dir in [&*PRESENCE_DIR, &*COST_DIR] {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// 命令里写的是哪个 Team：编号、编号的开头（至少 4 个字符）或者名字；没写时只有一个就是它。找不到、不止一个是给人看的原因
pub(crate) fn find_team(sel: Option<&str>) -> Result<Team, String> {
    let all = teams();
    let Some(sel) = sel.filter(|s| !s.is_empty()) else {
        return match all.len() {
            0 => Err("这台设备还不在任何 Team 里（有邀请链接时运行 cca team join）".into()),
            1 => Ok(all.into_iter().next().expect("刚数过有一个")),
            _ => Err(format!("这台设备在 {} 个 Team 里，要写是哪一个（名字或者编号的开头）：{}", all.len(), names(&all))),
        };
    };
    let hits: Vec<Team> =
        all.iter().filter(|t| t.id == sel || t.name == sel || (sel.len() >= 4 && t.id.starts_with(sel))).cloned().collect();
    match hits.len() {
        1 => Ok(hits.into_iter().next().expect("刚数过有一个")),
        0 if all.is_empty() => Err("这台设备还不在任何 Team 里（有邀请链接时运行 cca team join）".into()),
        0 => Err(format!("没有叫「{sel}」的 Team（有：{}）", names(&all))),
        _ => Err(format!("「{sel}」不止一个 Team，写编号的开头：{}", names(&all))),
    }
}

fn names(all: &[Team]) -> String {
    all.iter().map(|t| format!("{}（{}）", t.name, &t.id[..8])).collect::<Vec<_>>().join("、")
}

// --- Team 的同步服务器（设备统计、记下的 API key、折合金额经它和这个 Team 里别的设备同步：hub.rs 的 hubs()）-------------------------------

/// 各个 Team 的同步服务器在这台设备上的配置：[(Team 的编号, presence_post 用的配置)]。配置比别的服务器的多 "hub": "team"、"team"（编号）、
/// "name"（Team 的名字）、"rev"（team.json 的修改时间：重新加入以后上报进程算新的一路）。接上了服务器、这台设备的密钥在、手里有验过的
/// 配置（盐在里面）、没被管理员移除的才有
pub fn hub_cfgs() -> Vec<(String, Dict)> {
    use std::os::unix::fs::MetadataExt;
    let grants = grants();
    let mut out = Vec::new();
    if grants.is_empty() {
        return out; // 没有 Team、都还没同步到配置：不再读别的文件
    }
    for t in teams() {
        let Some(salt) = grants.iter().find(|g| g.id == t.id).and_then(|g| g.doc.str("salt")) else { continue };
        let cfg = match device_cfg(&t) {
            Ok(Ok(cfg)) => cfg,
            Ok(Err(_)) => continue,
            Err(e) => {
                e.swallowed(); // 这个 Team 的密钥文件读不了：只是它用不了，别的服务器照常
                continue;
            }
        };
        cfg.set("salt", &*salt);
        cfg.set("hub", "team");
        cfg.set("team", t.id.as_str());
        cfg.set("name", t.name.as_str());
        if let Ok(st) = std::fs::metadata(t.path("team.json")) {
            cfg.set("rev", st.mtime() as f64 + st.mtime_nsec() as f64 / 1e9);
        }
        out.push((t.id.clone(), cfg));
    }
    out
}

/// Team 的同步服务器的请求没成的原因（presence_why 遇到 "hub": "team" 的配置时用）
pub fn hub_why(cfg: &Dict, code: i64, j: &Dict) -> String {
    format!("「{}」的同步服务器：{}", cfg.at("name").py_str(), fault(&cfg.at("url").py_str(), code, j).1)
}

/// 这个 Team 给的账号现在不经它的服务器同步的原因（这台设备用不了它的服务器）
pub fn hub_missing_why(tid: &str) -> String {
    let Some(t) = load_team(tid) else { return "这台设备已经不在那个 Team 里了".into() };
    match sync_state(tid) {
        _ if !t.attached() => format!("「{}」还没有接上同步服务器", t.name),
        Some((s, why)) if s == "removed" => why,
        _ if team_doc(tid).is_none() => format!("「{}」的配置还没同步下来（cca team sync）", t.name),
        _ => format!("这台设备用不了「{}」的同步服务器（密钥不见了，或者关掉了设备统计）", t.name),
    }
}

// --- 同步配置 --------------------------------------------------------------------------------------------------------------

/// 这台设备那串随机数（邀请里的；管理员自己的那台是照主密钥算的）；没有、不合格是 None
fn secret_of(tid: &str) -> Option<String> {
    fs::read_text(&team_path(tid, "secret")).ok().map(|s| s.trim().to_string()).filter(|s| hex32(s))
}

/// sync.json 里的状态（还没同步过是 None）
fn sync_state(tid: &str) -> Option<(String, String)> {
    let j = load_quiet(&team_path(tid, "sync.json"))?.as_dict()?;
    Some((j.str("state")?.to_string(), j.str("error").map(|e| e.to_string()).unwrap_or_default()))
}

/// 这一版 cca 要的服务端级别（服务端的 `server::LEVEL`，`GET /v1/version` 回的）：比它低的 Team 的服务器要更新（界面里提示管理员）。
/// 服务端加了 cca 要靠的东西时两边一起加一，SERVER_WHY 改成这一级带来的
pub const SERVER_NEED: i64 = 3;
/// 服务器比 SERVER_NEED 旧时少了什么（给人看的，接在「要更新服务器：」后面）
pub const SERVER_WHY: &str = "3.7.10 以前的服务器一台设备最多只能开 8 个远程会话（更新以后能开 100 个）";

/// sync.json 里记着的服务端级别（上次同步时问到的；没问到过是 None）。远程启动看它定一台设备最多起几个会话（launch.rs）
pub(crate) fn server_level(tid: &str) -> Option<i64> {
    load_quiet(&team_path(tid, "sync.json"))?.as_dict()?.get("level")?.as_int()
}

/// 问服务器它的级别（`GET /v1/version`，3.7.1 起有）。没有这个地址（404）的看 `GET /v1/health`：中转那一项里有 guests 的是 3.7.0
/// （认 iPhone 上的 App，算 1），没有的更早（0）；没问到（连不上、回的不对）是 None
fn ask_level(t: &Team) -> R<Option<i64>> {
    let Ok(cfg) = device_cfg(t)? else { return Ok(None) };
    let (code, j) = presence_get(&cfg, "v1/version", 8)?;
    match code {
        200 => return Ok(j.get("level").and_then(|l| l.as_int()).filter(|l| *l >= 0)),
        404 => {}
        _ => return Ok(None),
    }
    let (code, h) = presence_get(&cfg, "v1/health", 8)?;
    Ok((code == 200).then(|| if h.dict("relay").is_some_and(|r| r.get("guests").is_some()) { 1 } else { 0 }))
}

/// 记下同步配置的结果和服务端的级别（level 是 None：这次没问到，照记着的）；只在变了时写（界面盯着这个文件）
fn sync_note(tid: &str, state: &str, error: &str, level: Option<i64>) -> R<()> {
    let level = level.or_else(|| server_level(tid));
    if sync_state(tid).as_ref().map(|(s, e)| (s.as_str(), e.as_str())) != Some((state, error)) || level != server_level(tid) {
        let j = dict! { "v" => 1, "state" => state, "error" => error, "at" => now() };
        if let Some(l) = level {
            j.set("level", l);
        }
        save_json(&team_path(tid, "sync.json"), &V::Dict(j), Some(0o600), true)?;
        forget_grants();
        if state == "removed" {
            drop_synced(tid);
        }
    }
    Ok(())
}

/// 同步一次配置的结果：state 是 ok（手里的是最新的）| removed（被管理员移除了）| lost（服务器的记录没了，等管理员把这台设备登记回去）|
/// error（这次没同步成，why 是原因）；seq 是手里那一份的序号（还没有是 0）
pub struct Synced {
    pub state: &'static str,
    pub seq: i64,
    pub why: String,
}

/// 向服务器取这台设备的配置，验过了换上（doc.json），结果记进 sync.json。拿着这个 Team 的锁、现读 team.json（别的进程可能刚改过）
pub fn sync_one(t: &Team) -> R<Synced> {
    let _lk = team_lock(&t.id)?;
    match load_team(&t.id) {
        Some(t) => sync_locked(&t),
        None => Ok(Synced { state: "error", seq: 0, why: "这个 Team 在本机的记录不见了".into() }),
    }
}

/// sync_one，调用方已经拿着这个 Team 的锁（管理员的命令、刚加入时）
fn sync_locked(t: &Team) -> R<Synced> {
    let have = team_doc(&t.id).map_or(0, |d| d.0);
    let r = sync_fetch(t, have)?;
    // 同步成了（连得上这台服务器）顺便问它的级别：要不要更新服务器
    let level = if r.state == "ok" { ask_level(t)? } else { None };
    sync_note(&t.id, r.state, &r.why, level)?;
    Ok(r)
}

fn sync_fetch(t: &Team, have: i64) -> R<Synced> {
    let bad = |state: &'static str, why: String| Ok(Synced { state, seq: have, why });
    let cfg = match device_cfg(t)? {
        Ok(c) => c,
        Err(why) => return bad("error", why),
    };
    let Some(parts) = secret_of(&t.id).as_deref().and_then(invite_parts) else {
        return bad(
            "error",
            format!("这台设备在「{}」里的密钥不见了（~/.cca/teams/{}/secret）：退出以后向管理员要一个新的邀请", t.name, t.id),
        );
    };
    let payload = if have > 0 {
        dict! { "have" => have }
    } else {
        dict! {}
    };
    let (code, j) = presence_post(&cfg, "team_get", &payload, 15)?;
    if code == 403 && j.str("error").as_deref() == Some("unknown_device") {
        // 和加入时记下的编号一样是被移除了；不一样是服务器的记录没了（邀请只能用一次：等管理员照留着的公钥把这台设备登记回去）。
        // 这是服务器说的、没有签名：它能把两种说反，后果只是说法不对、被移除了的能拿新的邀请换上（见 cmd_team_join）
        let same = j.str("gen").is_some_and(|g| t.raw.str("gen").as_deref() == Some(&*g));
        return if same {
            bad("removed", format!("这台设备被「{}」的管理员移除了：要再加入，向管理员要一个新的邀请", t.name))
        } else {
            bad(
                "lost",
                format!("「{}」的同步服务器的记录没了：等管理员把这台设备登记回去（管理员运行 cca team devices 就会）", t.name),
            )
        };
    }
    if code != 200 {
        return bad("error", fault(&t.url, code, &j).1);
    }
    if j.str("dev").as_deref() != Some(t.dev.as_str()) {
        return bad("error", "服务器说的设备编号和这台设备的对不上：不用它给的配置".into());
    }
    // 管理员名单（3.6.15 起）：比记着的新才验（一次 ssh-keygen），旧的不要（照记着的）
    let (kept, mut floor) = admins_stored(&t.id);
    let mut list = kept.clone();
    if let Some(a) = j.dict("admins") {
        match admins_open(&t.root, &t.id, &a, list.as_ref().map_or(1, |l| l.epoch + 1))? {
            Ok(Some(l)) => list = Some(l),
            Ok(None) => {}
            Err(why) => return bad("error", why),
        }
    }
    let mut seq = have;
    let mut newer: Option<doc::Opened> = None;
    if let Some(env) = j.dict("doc") {
        let opened = match envelope_open(&t.root, &parts.keys, &t.id, &t.dev, &env, list.as_ref())? {
            Ok(x) => x,
            Err(why) => return bad("error", why),
        };
        // 别的管理员签的：照的名单不能比根密钥签的配置说过的旧（被收回了的管理员拿服务器上的旧名单签）
        if opened.by.is_some() && list.as_ref().is_some_and(|l| l.epoch < floor) {
            return bad("error", "服务器给的管理员名单比这台设备见过的旧（可能有人冒充服务器）：不用这份配置".to_string());
        }
        if opened.seq < have {
            return bad("error", "服务器给的配置比这台设备手里的旧（服务器的记录回退了？）：不用它，接着用手里的".to_string());
        }
        // 一样的序号：手里的就是它，什么都不动（同一个序号的另一份内容——换服务器时原来那台上存的——也不照它改）
        if opened.seq > have {
            seq = opened.seq;
            if opened.by.is_none() {
                floor = floor.max(doc_admins_epoch(&opened.doc));
            }
            newer = Some(opened);
        }
    }
    if list.as_ref().map(|l| l.epoch) != kept.as_ref().map(|l| l.epoch) || floor != admins_stored(&t.id).1 {
        admins_keep(&t.id, list.as_ref(), floor)?;
    }
    // 先照配置改 team.json（名字、服务器在哪、是不是别的管理员），再写 doc.json：中间断了，下次手里还是旧的序号，服务器再给一次、接着做完
    if let Some(o) = newer.as_ref().filter(|o| o.by.is_none()) {
        coadmin_follow(t, &o.doc)?;
    }
    let t = &load_team(&t.id).unwrap_or_else(|| t.clone());
    let newer = newer.map(|o| o.doc);
    follow(t, newer.as_ref(), &j)?;
    if let Some(doc) = newer {
        key_follow(&t.id, &doc.dict("ios_login").unwrap_or_default());
        let saved = dict! { "v" => 1, "seq" => seq, "at" => now(), "doc" => doc };
        save_json(&t.path("doc.json"), &V::Dict(saved), Some(0o600), true)?;
        forget_grants();
    }
    Ok(Synced { state: "ok", seq, why: String::new() })
}

/// 新的一版配置里说的 Team 的名字、服务器在哪（管理员搬了服务器、换了证书、加减了入口），和服务器这一份记录的编号、这台设备在服务器上的名字
/// （管理员改了：cca team rename）：变了就跟着改 team.json。Team 的名字、服务器只照验过签名的新一版改；编号和设备的名字是服务器回的
/// （没有签名：编号只用来分清被移除了还是记录没了，设备的名字只是给人看的）
fn follow(t: &Team, doc: Option<&Dict>, reply: &Dict) -> R<()> {
    let raw = t.raw.copy();
    let mut changed = false;
    if let Some(doc) = doc {
        if let Some(n) = doc.str("name").filter(|n| **n != *t.name) {
            raw.set("name", &*n);
            changed = true;
        }
        if let Some(s) = doc.dict("server") {
            let (u, p) = (s.at("u").py_str(), s.list("p").unwrap_or_default());
            if u != t.url || !p.same(&str_list(&t.pins)) {
                raw.set("url", u);
                raw.set("pins", p);
                changed = true;
            }
            // 别的地址（入口）：照新一版的整份换，没有了就去掉
            let alt: Vec<String> = s.list("alt").map(|l| l.strs().iter().map(|u| u.to_string()).collect()).unwrap_or_default();
            if alt != t.alt() {
                if alt.is_empty() {
                    raw.pop("alt");
                } else {
                    raw.set("alt", str_list(&alt));
                }
                changed = true;
            }
        }
    }
    if let Some(g) = reply.str("gen").filter(|g| hex32(g) && raw.str("gen").as_deref() != Some(&**g)) {
        raw.set("gen", &*g);
        changed = true;
    }
    if let Some(n) = reply.str("me_name").filter(|n| name_ok(n) && **n != *t.device) {
        raw.set("device", &*n);
        changed = true;
    }
    if changed {
        save_team(&t.id, &raw)?;
    }
    Ok(())
}

/// 记着的管理员名单（验过签名才记的）和根密钥签的配置里说过的最大纪元；没有是 (None, 0)
fn admins_stored(tid: &str) -> (Option<AdminList>, i64) {
    let Some(j) = load_quiet(&team_path(tid, "admins.json")).and_then(|j| j.as_dict()) else { return (None, 0) };
    let floor = j.get("floor").and_then(|f| f.as_int()).unwrap_or(0);
    let list = j.str("list").and_then(|list| {
        // 自己写下的：不再验签名，只取出各位管理员
        let d = json::loads(&list).ok()?.as_dict()?;
        let admins = d
            .list("admins")?
            .items()
            .iter()
            .filter_map(|a| {
                let a = a.as_dict()?;
                Some((doc::root_line(&a.str("pub")?)?, a.str("name")?.to_string()))
            })
            .collect();
        Some(AdminList { list: list.to_string(), sig: j.at("sig").py_str(), epoch: j.get("epoch")?.as_int()?, admins })
    });
    (list, floor)
}

fn admins_keep(tid: &str, list: Option<&AdminList>, floor: i64) -> R<()> {
    let j = dict! { "v" => 1, "floor" => floor };
    if let Some(l) = list {
        j.set("list", l.list.as_str());
        j.set("sig", l.sig.as_str());
        j.set("epoch", l.epoch);
    }
    save_json(&team_path(tid, "admins.json"), &V::Dict(j), Some(0o600), true)
}

/// 根密钥签的新一版配置里给没给这台设备管理员的密钥（admin.key）：给了就记下（admin_key），是别的管理员了；没给而原来是的，就此不是了：
/// 密钥和从服务器上取回来的共用的状态（里面有主密钥）都删掉。建 Team 的设备自己不管这个
fn coadmin_follow(t: &Team, doc: &Dict) -> R<()> {
    if t.role != Role::Member {
        return Ok(());
    }
    let key = doc.dict("admin").and_then(|a| a.str("key")).map(|k| k.to_string());
    let raw = t.raw.copy();
    match key {
        Some(k) => {
            let had = fs::read_text(&t.path("admin_key")).ok().map(|s| s.trim().to_string());
            if had.as_deref() != Some(k.as_str()) {
                fs::put(
                    &t.path("admin_key"),
                    format!(
                        "{k}
"
                    )
                    .as_bytes(),
                    0o600,
                )?;
            }
            if !t.coadmin() {
                raw.set("coadmin", true);
                save_team(&t.id, &raw)?;
            }
        }
        None if t.coadmin() || path::exists(&t.path("admin_key")) => {
            for f in ["admin_key", "admin.json"] {
                if path::exists(&t.path(f)) {
                    std::fs::remove_file(t.path(f))?;
                }
            }
            raw.pop("coadmin");
            save_team(&t.id, &raw)?;
        }
        None => {}
    }
    Ok(())
}

/// 配置里给了这台设备几个账号
fn doc_accounts(doc: &Dict) -> usize {
    doc.dict("accounts").map_or(0, |a| a.values().iter().filter_map(|m| m.as_dict()).map(|m| m.len()).sum())
}

// --- 子命令 ----------------------------------------------------------------------------------------------------------------

/// 加入成了以后要说的：Team 的名字、服务器的地址:端口、这台设备在服务器上的名字、现在几台设备（服务器没说是空的）、Team 的编号、
/// 同步配置的结果（ok | error…）、没同步成时的原因（同步成了是给了这台设备几个账号）
pub struct Joined {
    pub tid: String,
    pub name: String,
    pub host: String,
    pub device: String,
    pub members: String,
    pub state: &'static str,
    pub detail: String,
}

/// 拿邀请加入：成了是 Joined，没成是（原因码, 原因），没成时什么都不留。设备密钥是这一次新生成的
fn join(inv: &Invite, name: &str) -> R<Result<Joined, (String, String)>> {
    let bad = |c: &str, why: &str| Ok(Err((c.to_string(), why.to_string())));
    let (Some(tid), Some(parts)) = (team_id(&inv.root), invite_parts(&inv.secret)) else {
        return bad("link", "邀请链接里根公钥不对：向 Team 的管理员要一个新的");
    };
    fs::makedirs_mode(&TEAMS_DIR, 0o700)?;
    match load_team(&tid) {
        Some(t) => {
            // 被移除了的再拿新的邀请加入：以前记着的不要了。别的情况不换（免得一条旧链接把正用着的换掉）
            let removed = sync_state(&tid).is_some_and(|(s, _)| s == "removed");
            if t.role == Role::Admin || !removed {
                return bad(
                    "joined",
                    &format!("这台设备已经在「{}」这个 Team 里了：要换成这个邀请，先运行 cca team leave", t.name),
                );
            }
        }
        // team.json 坏了、管理员的密钥还在：不能当成没有（删掉的话根密钥就没了）
        None if path::exists(&team_path(&tid, "root_ed25519")) || path::exists(&team_path(&tid, "admin.json")) => {
            return bad("joined", &format!("这台设备上有这个 Team 的管理员密钥，但 ~/.cca/teams/{tid}/team.json 读不了：先修好它"));
        }
        None => {}
    }
    forget(&tid)?;
    fs::makedirs_mode(&team_dir(&tid), 0o700)?;
    let _lk = team_lock(&tid)?;
    let kp = team_path(&tid, "id_ed25519");
    keygen(&kp, "cca-team")?;
    let Some((key, fp)) = key_at(&kp)? else {
        forget(&tid)?;
        return bad("sign", "生成不了这台设备的密钥（ssh-keygen）");
    };
    let cfg = cfg_of(&inv.url, &inv.pins, key, fp);
    if !inv.alt.is_empty() {
        cfg.set("alt", str_list(&inv.alt)); // 连不上服务器的设备经入口加入（这时还没有 route.json：不记）
    }
    let pubkey = pub_line(&kp)?;
    let payload = dict! { "pub" => pubkey.as_str(), "name" => name, "token" => parts.token.as_str() };
    if let Some(proof) = pub_proof(&inv.secret, &pubkey) {
        payload.set("proof", proof); // 管理员据此知道这把公钥真是拿着邀请的这台设备的
    }
    let (code, j) = presence_post(&cfg, "team_join", &payload, 15)?;
    let why: Option<(&str, String)> = match (code, j.str("error").as_deref()) {
        (200, _) if j.str("dev").as_deref() != Some(parts.dev.as_str()) => {
            Some(("server", "服务器回的设备编号和邀请里的对不上".into()))
        }
        (200, _) => None,
        (403, Some("expired")) => Some(("expired", "这个邀请过期了：向 Team 的管理员要一个新的".into())),
        (403, Some("used")) => Some((
            "used",
            "这个邀请已经用过了（一个邀请只能加入一台设备；不是你用的话告诉管理员）：向 Team 的管理员要一个新的".into(),
        )),
        (403, _) => Some(("denied", "服务器不认这个邀请（管理员撤回了，或者不是这台服务器的）：向 Team 的管理员要一个新的".into())),
        (409, _) => Some(("taken", "服务器上已经有这台设备了：让 Team 的管理员先移除它，再发一个新的邀请".into())),
        (507, _) => Some(("full", "这个 Team 的设备已经满了：让管理员先移除不用的".into())),
        (0, Some("unreachable")) => {
            // 请求可能已经到了服务器、只是回话没收到：那样的话邀请已经用掉了
            let (c, why) = fault(&inv.url, code, &j);
            Some((c, format!("{why}。再试一次；要是说邀请用过了，就是服务器其实收到了：让管理员移除这台设备、重新发邀请")))
        }
        _ => Some(fault(&inv.url, code, &j)),
    };
    if let Some((c, why)) = why {
        forget(&tid)?;
        return bad(c, &why);
    }
    let device = j.str("name").filter(|n| name_ok(n)).map_or(name.to_string(), |n| n.to_string());
    fs::put(&team_path(&tid, "secret"), format!("{}\n", inv.secret).as_bytes(), 0o600)?;
    let team = dict! {
        "v" => 1, "id" => tid.as_str(), "name" => inv.name.as_str(), "url" => inv.url.as_str(), "pins" => str_list(&inv.pins),
        "root" => inv.root.as_str(), "role" => Role::Member.name(), "dev" => parts.dev.as_str(), "device" => device.as_str(),
        "joined_at" => now(),
    };
    if let Some(g) = j.str("gen").filter(|g| hex32(g)) {
        team.set("gen", &*g);
    }
    if !inv.alt.is_empty() {
        team.set("alt", str_list(&inv.alt));
    }
    save_team(&tid, &team)?;
    index_add(&tid)?;
    let t = load_team(&tid).ok_or_else(|| Fail::Die("刚写好的 team.json 读不回来".into()))?;
    let s = sync_locked(&t)?;
    if s.state == "ok" {
        if let Some((_, doc)) = team_doc(&tid) {
            if let Err(why) = commercial::allow_joining_team_doc(&tid, &inv.root, &doc) {
                if let Ok(Ok(dcfg)) = device_cfg(&t) {
                    let _ = presence_post(&dcfg, "team_leave", &dict! {}, 10);
                }
                forget(&tid)?;
                return bad("free_team_limit", &why);
            }
        }
    }
    let t = load_team(&tid).unwrap_or(t);
    let members = j.get("members").and_then(|m| m.as_int()).filter(|m| *m > 0).map_or(String::new(), |m| m.to_string());
    let detail = if s.state == "ok" { team_doc(&tid).map_or(0, |d| doc_accounts(&d.1)).to_string() } else { s.why };
    Ok(Ok(Joined { tid, name: t.name.clone(), host: host_of(&t.url), device, members, state: s.state, detail }))
}

/// py team-join [--name 名字]：拿邀请加入一个 Team。邀请链接从 stdin 读（它是凭证：不进命令行）。没写名字时用管理员发邀请时给这台
/// 设备起的（邀请里的 d；旧版本发的邀请里没有：用主机名）。成了：stdout 一行一项：Team 的名字、
/// 服务器的地址:端口、这台设备在服务器上的名字、现在几台设备（服务器没说是空行）、Team 的编号、同步配置的结果（ok | error…）、
/// 没同步成时的原因（同步成了是给了这台设备几个账号），退出码 0。没成见 fail（原因码：link 链接不对、name 名字不对、joined 已经在这个
/// Team 里、sign、denied 服务器不认这个邀请、expired 过期了、used 用过了、taken 这把密钥已经是一台设备、full、pin、cert、
/// unreachable、old、clock、busy、server）。没成时什么都不留
pub fn cmd_team_join(args: &[String]) -> R<()> {
    let given = match args {
        [] => None,
        [flag, n] if flag == "--name" => Some(n.trim().to_string()),
        _ => return Err(Fail::Die("用法: py team-join [--name 名字]（邀请链接从 stdin 读）".into())),
    };
    if given.as_ref().is_some_and(|n| !name_ok(n)) {
        return fail("name", NAME_BAD);
    }
    let inv = match invite_decode(&read_stdin_text()) {
        Ok(i) => i,
        Err(why) => return fail("link", &why),
    };
    // 没写名字：用管理员发邀请时给它起的（邀请里的 d），没有（旧版本发的）才用主机名
    let name = given.or_else(|| Some(inv.device.clone()).filter(|n| name_ok(n))).unwrap_or_else(host_name);
    if !name_ok(&name) {
        return fail("name", NAME_BAD);
    }
    match join(&inv, &name)? {
        Ok(j) => {
            out!("{}\n{}\n{}\n{}\n{}\n{}\n{}", j.name, j.host, j.device, j.members, j.tid, j.state, j.detail);
            Ok(())
        }
        Err((c, why)) => fail(&c, &why),
    }
}

/// py team-sync [Team]：同步一次配置（不写是哪个就每个都同步）。stdout 一个 Team 一行：编号\t名字\t结果（ok | removed | lost | error）\t
/// 手里那一份的序号\t原因；要找的 Team 没有是「原因码\t原因」、退出码 1
pub fn cmd_team_sync(args: &[String]) -> R<()> {
    arity("team-sync", args, 0, 1)?;
    let list = match args.first() {
        Some(sel) => match find_team(Some(sel)) {
            Ok(t) => vec![t],
            Err(why) => return fail("no_team", &why),
        },
        None => teams(),
    };
    for t in list.iter().filter(|t| t.attached()) {
        let s = sync_one(t)?;
        out!("{}\t{}\t{}\t{}\t{}", t.id, load_team(&t.id).map_or(t.name.clone(), |n| n.name), s.state, s.seq, s.why);
    }
    Ok(())
}

/// py team-leave plan [Team] | apply 编号 [--server-gone]：退出一个 Team。plan（只读）：stdout 是「编号\t名字\t角色\t服务器的地址:端口」
/// （没接上服务器时地址是空的），管理员知道服务器装在哪时后面再加「\t卸载的目标\tSSH 端口\t目录\t记下的」，部署时写了私钥（-i）的再加
/// 「\t私钥」——bash 据此问同意：管理员的设备退出就是删除这个 Team，先卸掉它的同步服务器（admin.rs 的 undeploy_plan：部署时记下的那台，
/// 「记下的」是 1；没记下的照部署的默认猜，是 0），这台设备上不再有根密钥。中间的项可能是空的（没接上服务器的地址、没写的 SSH 端口）：
/// bash 按 \037 分（tab 是 IFS 的空白，连着的会并成一个）。
/// apply：请服务器移除这台设备（连不上、服务器已经不认它了也接着退；--server-gone：服务器刚卸掉了，不请），本机记着的都删掉；stdout：
/// Team 的名字、服务器的地址:端口（没接上是空行）、没告诉成服务器时的原因（告诉了是空行）。原因码：no_team
pub fn cmd_team_leave(args: &[String]) -> R<()> {
    let (apply, sel, gone) = match args {
        [m] if m == "plan" => (false, None, false),
        [m, s] if m == "plan" => (false, Some(s.as_str()), false),
        [m, s] if m == "apply" => (true, Some(s.as_str()), false),
        [m, s, g] if m == "apply" && g == "--server-gone" => (true, Some(s.as_str()), true),
        _ => return Err(Fail::Die("用法: py team-leave plan [Team] | apply 编号 [--server-gone]".into())),
    };
    let t = match find_team(sel).and_then(|t| {
        if apply && Some(t.id.as_str()) != sel {
            Err("apply 要写完整的编号".into())
        } else {
            Ok(t)
        }
    }) {
        Ok(t) => t,
        Err(why) => return fail("no_team", &why),
    };
    let host = if t.attached() { host_of(&t.url) } else { String::new() };
    if !apply {
        let mut line = format!("{}\t{}\t{}\t{host}", t.id, t.name, t.role.name());
        if let Some(p) = admin::undeploy_plan(&t) {
            line.push_str(&format!("\t{}\t{}\t{}\t{}", p.target, p.ssh_port, p.dir, if p.saved { 1 } else { 0 }));
            if !p.identity.is_empty() {
                line.push_str(&format!("\t{}", p.identity));
            }
        }
        out!("{line}");
        return Ok(());
    }
    let mut note = String::new();
    if t.attached() && !gone {
        match device_cfg(&t)? {
            Ok(cfg) => {
                let (code, j) = presence_post(&cfg, "team_leave", &dict! {}, 10)?;
                let gone = code == 403 && j.str("error").as_deref() == Some("unknown_device");
                if code != 200 && !gone {
                    note = format!("{}：服务器上还留着这台设备，让管理员移除它", fault(&t.url, code, &j).1);
                }
            }
            Err(why) => note = why,
        }
    }
    forget(&t.id)?;
    crate::cmd::login::ios_import::left_team(&t.id)?;
    out!("{}\n{host}\n{note}", t.name);
    Ok(())
}

/// py team-apply：照各个 Team 现在给的配置对一遍账号表（每条读账号表的命令本来都会做：这里只做这一件）。加了、固定了、收起了哪些
/// 账号写在 stderr（对账时的那几句），stdout 没有东西。bash 在加入、取到新配置、退出以后马上调它，再同步路由器、改启动器
pub fn cmd_team_apply(args: &[String]) -> R<()> {
    arity("team-apply", args, 0, 0)?;
    crate::core::ctx::ctx()?;
    Ok(())
}

/// Team 不再分配、还没定删除还是保留的账号（ctx.rs 的 team_dropped_open），照工具的先后、账号表的先后：[(工具, 键, 记录)]。先要 ctx()（账号表读进来、对过账）
fn open_drops(c: &Dict) -> Vec<DropRow> {
    let mut out = Vec::new();
    for tool in tools() {
        let Some(table) = tool.tab() else { continue };
        let open = team_dropped_open(&tool.state(c, false));
        if open.is_empty() {
            continue;
        }
        for k in table.keys() {
            if let Some(d) = open.dict(&acct_id(&k, tool)) {
                out.push((tool, k.to_string(), d));
            }
        }
    }
    out
}

const DROPPED_USAGE: &str = "用法: cca team dropped [delete|keep all|工具:邮箱…]（工具是 claude、codex、agy）";

/// 还没定的一个账号：(工具, 键, 记录)
type DropRow = (&'static Tool, String, Dict);

/// 写法对不对：all（只能单写），或者一个个 工具:邮箱
fn drop_specs_ok(specs: &[String]) -> bool {
    !specs.is_empty() && (specs.len() == 1 || !specs.iter().any(|s| s == "all"))
}

/// 写的那几个（all 或者 工具:邮箱…，先过了 drop_specs_ok）是还没定的哪几个：写法不对是 usage，写的账号不是还没定的那些是 no_account
/// （原因码和说法）
fn chosen_drops(open: Vec<DropRow>, specs: &[String]) -> Result<Vec<DropRow>, (&'static str, String)> {
    if specs[0] == "all" {
        return Ok(open);
    }
    let mut chosen: Vec<DropRow> = Vec::new();
    for s in specs {
        let want = s.split_once(':').map(|(t, e)| (t.to_string(), e.trim().to_lowercase()));
        let Some((tname, email)) = want.filter(|(t, e)| tools().iter().any(|x| x.name == t) && e.contains('@')) else {
            return Err(("usage", DROPPED_USAGE.to_string()));
        };
        let hit = open.iter().find(|(tool, k, _)| tool.name == tname && parse_key(k).1.to_lowercase() == email);
        match hit {
            Some(x) if !chosen.iter().any(|(t, k, _)| t.name == x.0.name && *k == x.1) => chosen.push(x.clone()),
            Some(_) => {}
            None => return Err(("no_account", format!("{s} 不在需要处理的账号里（运行 cca team dropped 查看有哪些）"))),
        }
    }
    Ok(chosen)
}

/// py team-dropped [list] | pick|park|keep all|工具:邮箱…（3.9.6 起，pick 3.9.18 起）：Team 不再分配、这台设备本来就有的账号（ctx.rs 的
/// team_drop 记下的），删除还是保留。
/// list（不写也是它）：还没定的，一行一个「工具\t键\tTeam 的编号\t工具的叫法\t账号的说法\tTeam 的名字」（名字读不出来时是空的：放在最后，
/// bash 按制表符读时空的栏会被并掉），照工具的先后、账号表的先后。
/// pick：只核对写的是不是还没定的、什么都不改，一行一个「工具\t键\t账号目录名\t工具的叫法\t账号的说法」——删除由 bash 做（cca team dropped
/// delete：先要同意 dropped_delete，范围是这几个账号目录名，再照 cca rm 一个个删；删掉以后对账时 team_drop 把记录去掉）。
/// park：换进 team_added，接着再对一遍账号表——team_park 从账号表移除（登录留着，Team 再分配时加回来；开着命令行会话的等会话结束：事件 team_busy，
/// 移除的时候都在 stderr 上说）；3.9.17 以前的手机、App 还会这样请（界面上不再有这一项）。keep：记上 kept，以后不再问，账号就是这台设备自己的了。
/// park、keep 拿着锁改，stdout 一行一个定了的：「parked|busy|kept\t工具\t键\t工具的叫法\t账号的说法」（键是原来的）。
/// 写的账号不是还没定的那些：原因码 no_account（什么都没改）；写法不对：usage
pub fn cmd_team_dropped(args: &[String]) -> R<()> {
    let (verb, specs) = match args.split_first() {
        None => ("list", &[][..]),
        Some((v, rest)) => (v.as_str(), rest),
    };
    let keep = match verb {
        "list" if specs.is_empty() => {
            let (c, _, _) = ctx()?;
            for (tool, k, d) in open_drops(&c) {
                let (tid, name) = (d.str("team").unwrap_or_default(), d.str("name").unwrap_or_default());
                out!("{}\t{k}\t{tid}\t{}\t{}\t{}", tool.name, tool.label, label_of(&k), name.replace(['\t', '\n', '\r'], " "));
            }
            return Ok(());
        }
        "pick" | "park" | "keep" if !drop_specs_ok(specs) => return fail("usage", DROPPED_USAGE),
        "pick" => {
            let (c, _, _) = ctx()?;
            let chosen = match chosen_drops(open_drops(&c), specs) {
                Ok(x) => x,
                Err((code, why)) => return fail(code, &why),
            };
            for (tool, k, _) in &chosen {
                out!("{}\t{k}\t{}\t{}\t{}", tool.name, acct_id(k, tool), tool.label, label_of(k));
            }
            return Ok(());
        }
        "park" => false,
        "keep" => true,
        _ => return fail("usage", DROPPED_USAGE),
    };
    let _lk = Lock::acquire()?;
    let (c, _, _) = ctx()?;
    let chosen = match chosen_drops(open_drops(&c), specs) {
        Ok(x) => x,
        Err((code, why)) => return fail(code, &why),
    };
    for (tool, k, d) in &chosen {
        let st = tool.state(&c, true);
        let aid = acct_id(k, tool);
        let dropped = st.dict("team_dropped").unwrap_or_default();
        if keep {
            d.set("kept", true);
            dropped.set(aid.as_str(), d.clone());
        } else {
            dropped.pop(&aid);
            let added = st.dict("team_added").unwrap_or_default();
            added.set(aid.as_str(), d.str("team").unwrap_or_default());
            st.set("team_added", added);
        }
        if dropped.is_empty() {
            st.pop("team_dropped");
        } else {
            st.set("team_dropped", dropped);
        }
    }
    cfg_save(&c)?;
    if !keep && !chosen.is_empty() {
        ctx()?; // 再对一遍：team_park 从账号表移除（开着命令行会话的先不移）
    }
    for (tool, k, _) in &chosen {
        // 还在账号表里（按账号目录名认：再对一遍时别名可能让出去了）是开着命令行会话、先不移
        let aid = acct_id(k, tool);
        let state = match keep {
            true => "kept",
            false if tool.tab().is_some_and(|t| t.keys().iter().any(|x| acct_id(x, tool) == aid)) => "busy",
            false => "parked",
        };
        out!("{state}\t{}\t{k}\t{}\t{}", tool.name, tool.label, label_of(k));
    }
    Ok(())
}

/// 这台设备在的各个 Team（照加入的先后），每个是 team_row 的样子：cca team ls --json 的 teams、_gui state 的 config.teams
pub fn team_rows() -> Vec<V> {
    teams().iter().map(|t| V::Dict(team_row(t))).collect()
}

/// 一个 Team 在列表里的样子：state 是 local（管理员还没接上服务器）| pending（还没同步过配置）| ok | removed | lost | error
fn team_row(t: &Team) -> Dict {
    let doc = team_doc(&t.id);
    // 服务器别的地址（入口；这个 Team 用不了入口——没接上服务器、证书是照证书机构验的——是 null：App 照它给不给入口的那几样）
    // 和现在是不是经其中一个走（上次通的那个；直连、没有入口是 null）
    let alt = t.alt();
    let (state, error) = match sync_state(&t.id) {
        _ if !t.attached() => ("local".to_string(), String::new()),
        Some(s) => s,
        None => ("pending".to_string(), String::new()),
    };
    dict! {
        "id" => t.id.as_str(), "name" => t.name.as_str(), "role" => t.role.name(), "url" => t.url.as_str(),
        "host" => if t.attached() { V::from(host_of(&t.url)) } else { V::None }, "device" => t.device.as_str(),
        "state" => state, "error" => if error.is_empty() { V::None } else { V::from(error) },
        "seq" => doc.as_ref().map_or(0, |d| d.0), "accounts" => doc.as_ref().map_or(0, |d| doc_accounts(&d.1) as i64),
        "joined_epoch" => t.raw.get("joined_at").filter(is_num).unwrap_or(V::None),
        "coadmin" => t.coadmin(),
        "server_level" => server_level(&t.id).map_or(V::None, V::from),
        "server_update" => server_update(&t.id),
        "browser_plan" => commercial::team_plan_summary(t),
        "entries" => if admin::entry::usable(t) { V::List(str_list(alt.iter().map(|u| host_of(u)))) } else { V::None },
        "via" => route::via(&t.path("route.json"), &t.url, &alt).map_or(V::None, |u| V::from(host_of(&u))),
    }
}

/// 这个 Team 的服务器要不要更新（3.7.1 起）：上次同步问到的级别比这一版 cca 要的低是 {"level", "need", "why"}，不用、不知道是 null
fn server_update(tid: &str) -> V {
    match server_level(tid) {
        Some(l) if l < SERVER_NEED => V::Dict(dict! { "level" => l, "need" => SERVER_NEED, "why" => SERVER_WHY }),
        _ => V::None,
    }
}

fn t_coadmin(r: &Dict) -> bool {
    matches!(r.get("coadmin"), Some(V::Bool(true)))
}

/// 这台设备和这个 Team 是什么关系，给人看的（App、手机上的 `Texts.teamRole` 说的是同样的话）
fn role_say(t: &Team) -> &'static str {
    match (&t.role, t.coadmin()) {
        (Role::Admin, _) => "你创建的",
        (_, true) => "你是管理员",
        _ => "你是成员",
    }
}

/// 上次同步的结果，给人看的（`team_row` 的 `state`）
fn state_say(state: &str) -> &'static str {
    match state {
        "ok" => "配置已同步",
        "pending" => "还没同步过配置",
        "local" => "还没接上服务器",
        "removed" => "被管理员移除了",
        "lost" => "等管理员登记回去",
        _ => "没同步成",
    }
}

/// `cca team`：一个 Team 一张卡片。第一行是它是哪一档、叫什么、你在里面是什么，下面是浏览器服务用了多少、配置同步得怎样
fn show_cards(paint: plans::Paint) {
    let plan = |r: &Dict| r.dict("browser_plan").filter(|p| p.truthy("activated"));
    let all = teams();
    let rows_of: Vec<Dict> = all.iter().map(team_row).collect();
    let id_of = |r: &Dict| plan(r).and_then(|p| p.str("plan")).map_or(String::new(), |p| p.to_string());
    let ids: Vec<String> = rows_of.iter().map(id_of).collect();
    let to = plans::widest(ids.iter().map(String::as_str), paint);
    for (i, ((t, r), id)) in all.iter().zip(&rows_of).zip(&ids).enumerate() {
        let mut rows = Vec::new();
        let mut late = false;
        if let Some(p) = plan(r) {
            late = p.truthy("expired");
            let n = |k: &str| p.get(k).and_then(|x| x.as_int());
            let until = n("expires_epoch").map(|e| crate::py::time::strftime_local("%Y-%m-%d", e as f64));
            let until = match until {
                Some(day) if late => format!("，{}", paint.warn(&format!("{day} 到期了"))),
                Some(day) => format!("，用到 {day}"),
                None => String::new(),
            };
            rows.push(format!("独立浏览器 {}/{} 个账号{until}", n("used_profiles").unwrap_or(0), n("max_profiles").unwrap_or(0)));
        }
        let state = r.str("state").unwrap_or_default();
        let mut line = state_say(&state).to_string();
        if r.get("seq").and_then(|x| x.as_int()).is_some_and(|n| n > 0) {
            line.push_str(&format!("，这台设备能用 {} 个账号", r.get("accounts").and_then(|x| x.as_int()).unwrap_or(0)));
        }
        if let Some(host) = r.str("host") {
            line.push_str(&format!(" · {host}"));
        }
        rows.push(line);
        if let Some(why) = r.str("error").filter(|w| !w.is_empty()) {
            rows.push(why.to_string());
        }
        // 服务器比这一版 cca 要的旧（上次同步时问到的）：建 Team 的设备能更新，别的设备只能请它更新
        if let Some(u) = r.dict("server_update") {
            let how = if t.role == Role::Admin {
                format!("在 cca App 的「共享与同步」里点「更新服务器…」，或者运行 cca team deploy {} 用户@主机", &t.id[..8])
            } else {
                "请建这个 Team 的管理员更新服务器".to_string()
            };
            rows.push(paint.warn(&format!("「{}」的服务器要更新：{}。{how}", t.name, u.at("why").py_str())));
        }
        if i > 0 {
            out!("");
        }
        let head = format!("{}（{}）  {}", paint.bold(&t.name), &t.id[..8], paint.dim(role_say(t)));
        for l in plans::card(id, late, &head, &rows, to, paint) {
            out!("{l}");
        }
    }
}

/// py team-list [--json]：这台设备在哪些 Team 里（只看本机记着的，不联网）。--json：{"version": 1, "kind": "team_list",
/// "teams": [team_row…]}；不带时一个 Team 一行：编号\t名字\t角色（admin | member | coadmin：别的管理员）\t地址:端口\t状态\t序号\t几个账号\t原因\t
/// 服务器要更新的原因（不用是 -）\t浏览器服务：档位的徽标 用了几个/一共几个（没激活是 -；--color 给徽标上色）。
/// show [--color]：给人看的，一个 Team 一张卡片（`cca team`）；marks 宽度 [--color]：选账号的菜单标题下面那一行，各个 Team 是哪一档（都没激活时什么都没有）
pub fn cmd_team_list(args: &[String]) -> R<()> {
    let color = args.last().is_some_and(|a| a == "--color");
    let paint = plans::Paint::of(color);
    let words: Vec<&str> = args.iter().take(args.len() - usize::from(color)).map(String::as_str).collect();
    let as_json = match words.as_slice() {
        [] => false,
        ["--json"] if !color => true,
        ["show"] => {
            show_cards(paint);
            return Ok(());
        }
        ["marks", cols] => {
            let line = plans::marks_line(&commercial::live_marks(), cols.parse().unwrap_or(80), paint);
            if !line.is_empty() {
                out!("{line}");
            }
            return Ok(());
        }
        _ => return Err(Fail::Die("用法: py team-list [--json | show | marks 宽度] [--color]".into())),
    };
    let rows: Vec<Dict> = teams().iter().map(team_row).collect();
    if as_json {
        let doc = dict! { "version" => 1, "kind" => "team_list", "teams" => rows.into_iter().map(V::Dict).collect::<Vec<V>>() };
        out!("{}", json::dumps(&V::Dict(doc), json::Fmt::new().utf8().indent(2)));
        return Ok(());
    }
    for r in rows {
        // 没有的写 -：bash 按制表符读，空的栏会被并掉；还没有配置时序号、账号数是 0，也写 -
        let s = |k: &str| r.get(k).filter(|v| !v.is_none() && v.py_str() != "0").map_or("-".to_string(), |v| v.py_str());
        let plan = r.dict("browser_plan").filter(|p| p.truthy("activated")).map_or("-".to_string(), |p| {
            let n = |k: &str| p.get(k).and_then(|x| x.as_int()).unwrap_or(0);
            let badge = plans::badge(&p.str("plan").unwrap_or_default(), paint);
            format!("{badge} {}/{}", n("used_profiles"), n("max_profiles"))
        });
        out!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{plan}",
            s("id"),
            s("name"),
            if t_coadmin(&r) { "coadmin".to_string() } else { s("role") },
            s("host"),
            s("state"),
            s("seq"),
            s("accounts"),
            s("error"),
            r.dict("server_update").map_or("-".to_string(), |u| u.at("why").py_str())
        );
    }
    Ok(())
}
