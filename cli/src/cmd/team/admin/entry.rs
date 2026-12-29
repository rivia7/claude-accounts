//! Team 的入口（`cca team entry`，docs/dev/team.md「入口」）：管理员这一头。入口是另一台机器上只转连接的小程序
//! （`cca-core team-entry`，server/entry.rs）：连不上 Team 的服务器、连得上它的设备经它走。证书还是服务器的那一张，入口看不到内容。
//!
//! admin.json 里：
//! - `entries`：`[{"u": "https://主机:端口", "key": 入口的公钥, "id": 它的编号, "name": 名字}…]`，照加的先后，最多 `ALT_MAX` 个。
//!   几位管理员共用（别的管理员发布配置时也带得上 `server.alt`）；整份登记在服务器上（`team_entries`：只有根密钥能换）
//! - `entry_deploy`：`{编号: {"target", "ssh_port", "dir", "identity", "host", "to", "auto"}}`，只在这台设备上（`LOCAL_KEYS`）：
//!   经 SSH 装到了哪台、怎么登录的、让它把连接转到哪里。去掉入口、删除 Team 时照它卸载；装好了没登记上的、去掉了没卸成的
//!   只剩这一项（列出来时说「没登记」）
//!
//! 登记的先后：先在服务器上换名单，再存 admin.json、发布各台的配置（`server.alt`）。倒过来的话没登记上时各台设备已经拿到
//! 服务器不认的地址。名单以 admin.json 的为准：服务器上的不一样了（换了服务器、记录没了）列出来时照它补上

use super::nodes::publish_now;
use super::{admin_cfg, admin_fault, admin_load, admin_of, admin_path, admin_save, fail, owner_only};
use crate::cmd::arity;
use crate::cmd::hub::deploy::{entry_install, entry_to_ok, entry_uninstall, url_parts};
use crate::cmd::hub::{host_of, name_ok};
use crate::cmd::presence::{presence_get, presence_post, url_ok};
use crate::cmd::team::route::{self, ALT_MAX};
use crate::cmd::team::{find_team, save_team, sync_locked, team_lock};
use crate::core::base::sh;
use crate::core::team::{load_team, Role, Team};
use crate::py::fs::save_json;
use crate::py::obj::{str_list, Dict, List, V};
use crate::py::time::time;
use crate::py::{json, path, text, Fail, R};
use crate::server::entry::{key_bytes, key_id};
use crate::{dict, out};

const USAGE: &str =
    "用法: cca team entry Team [ls [--json]] | add [用户@]主机 [选项] | attach https://入口:端口 公钥 | rm 入口 [--keep] | use https://入口:端口";
/// 入口隔 60 秒问服务器一次（server/entry/pipe.rs 的 ping_every）：这么久没连上来过的算不在了
const QUIET: i64 = 180;

/// 一个入口（admin.json 的 entries 里的一项）
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Entry {
    /// https://主机:端口
    pub url: String,
    /// 入口的公钥（32 个字节的 base64）
    pub key: String,
    /// 它的编号（公钥的摘要的前 16 个十六进制字符：服务器、入口那一行里都叫它这个）
    pub id: String,
    /// 登记在服务器上的名字（给人看的：它的地址）
    pub name: String,
}

impl Entry {
    fn of(d: &Dict) -> Option<Entry> {
        let url = d.str("u").filter(|u| url_ok(u))?.to_string();
        let key = d.str("key")?.to_string();
        let id = key_id(&key_bytes(&key)?);
        let name = d.str("name").filter(|n| name_ok(n)).map_or_else(|| name_of(&url), |n| n.to_string());
        Some(Entry { url, key, id, name })
    }

    fn doc(&self) -> Dict {
        dict! { "u" => self.url.as_str(), "key" => self.key.as_str(), "id" => self.id.as_str(), "name" => self.name.as_str() }
    }

    /// 给人看的：地址:端口
    fn host(&self) -> String {
        host_of(&self.url)
    }
}

/// 登记在服务器上的名字：入口的地址（不带端口；太长的截到 64 个字符）
fn name_of(url: &str) -> String {
    let (host, _) = url_parts(url);
    let name: String = host.chars().take(64).collect();
    if name_ok(&name) {
        name
    } else {
        "entry".into()
    }
}

/// 入口（admin.json 的 entries，照加的先后）：样子不对的、重复的不算，最多 ALT_MAX 个
pub(super) fn list(a: &Dict) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for item in a.list("entries").map(|l| l.items()).unwrap_or_default() {
        let Some(e) = item.as_dict().and_then(|d| Entry::of(&d)) else { continue };
        if out.len() < ALT_MAX && !out.iter().any(|x| x.url == e.url || x.key == e.key) {
            out.push(e);
        }
    }
    out
}

fn put(a: &Dict, list: &[Entry]) {
    if list.is_empty() {
        a.pop("entries");
        return;
    }
    let l = List::new();
    for e in list {
        l.push(e.doc());
    }
    a.set("entries", l);
}

/// 入口的地址（发布的配置里的 server.alt、邀请里的 a），照加的先后
pub(super) fn urls(a: &Dict) -> Vec<String> {
    list(a).into_iter().map(|e| e.url).collect()
}

/// 经 SSH 装的入口，这台设备上记着的那一项（entry_deploy）
#[derive(Clone, Debug, Default, PartialEq)]
struct Deployed {
    id: String,
    target: String,
    ssh_port: String,
    dir: String,
    identity: String,
    /// 入口的地址:端口（给人看的）
    host: String,
    /// 让它把连接转到哪里；auto：没写 --to，照服务器的地址和数据端口定的（服务器搬了要跟着改）
    to: String,
    auto: bool,
}

impl Deployed {
    fn doc(&self) -> Dict {
        dict! {
            "target" => self.target.as_str(), "ssh_port" => self.ssh_port.as_str(), "dir" => self.dir.as_str(),
            "identity" => self.identity.as_str(), "host" => self.host.as_str(), "to" => self.to.as_str(), "auto" => self.auto,
        }
    }

    /// 部署时写的私钥：文件还在才给（不在了照 ssh 的配置登录）
    fn key_file(&self) -> &str {
        if !self.identity.is_empty() && path::isfile(&self.identity) {
            &self.identity
        } else {
            ""
        }
    }
}

fn deploys(a: &Dict) -> Vec<Deployed> {
    let mut out = Vec::new();
    for (id, d) in a.dict("entry_deploy").map(|d| d.items()).unwrap_or_default() {
        let Some(d) = d.as_dict() else { continue };
        let s = |k: &str| d.str(k).map(|x| x.to_string()).unwrap_or_default();
        if s("target").is_empty() {
            continue;
        }
        out.push(Deployed {
            id: id.to_string(),
            target: s("target"),
            ssh_port: s("ssh_port"),
            dir: s("dir"),
            identity: s("identity"),
            host: s("host"),
            to: s("to"),
            auto: matches!(d.get("auto"), Some(V::Bool(true))),
        });
    }
    out
}

fn deploy_put(a: &Dict, d: &Deployed) {
    let all = a.dict("entry_deploy").unwrap_or_default();
    all.set(d.id.as_str(), d.doc());
    a.set("entry_deploy", all);
}

/// 忘掉记着的那一项；本来就没有是 false
fn deploy_drop(a: &Dict, id: &str) -> bool {
    let Some(all) = a.dict("entry_deploy") else { return false };
    if all.pop(id).is_none() {
        return false;
    }
    if all.is_empty() {
        a.pop("entry_deploy");
    } else {
        a.set("entry_deploy", all);
    }
    true
}

/// 这个 Team 的入口在那台机器上的服务名（安装脚本的入口模式照根公钥算的是同一个）
fn svc_of(t: &Team) -> String {
    format!("cca-entry-{}", &t.id[..8])
}

/// 服务器上登记着的入口：编号 → 最近一次连上来是什么时候（0：服务器启动以来还没有）
type Seen = Vec<(String, i64)>;

/// 看（list 是 None）、换（整份）服务器上入口的名单：`team_entries`，只有根密钥能做。没成是（原因码, 原因）
fn post(t: &Team, list: Option<&[Entry]>) -> R<Result<Seen, (&'static str, String)>> {
    let cfg = match admin_cfg(t)? {
        Ok(c) => c,
        Err(why) => return Ok(Err(("not_attached", why))),
    };
    let payload = Dict::new();
    if let Some(list) = list {
        let rows = List::new();
        for e in list {
            rows.push(dict! { "key" => e.key.as_str(), "name" => e.name.as_str() });
        }
        payload.set("entries", rows);
    }
    let (code, j) = presence_post(&cfg, "team_entries", &payload, 20)?;
    let host = host_of(&t.url);
    Ok(match (code, j.str("error").as_deref()) {
        (200, _) => Ok(j
            .list("entries")
            .map(|l| l.items())
            .unwrap_or_default()
            .iter()
            .filter_map(|r| {
                let r = r.as_dict()?;
                Some((r.str("id")?.to_string(), r.get("seen").and_then(|s| s.as_int()).unwrap_or(0)))
            })
            .collect()),
        (409, Some("no_relay")) => Err(("no_relay", no_relay(t))),
        (404, Some("not_found")) => {
            Err(("old", format!("{host} 上的服务器版本太旧，不认入口：先更新服务器（cca team deploy {} 用户@服务器）", &t.id[..8])))
        }
        (400, _) => Err(("server", format!("{host} 不收这份入口的名单（HTTP 400）"))),
        _ => Err(admin_fault(t, code, &j)),
    })
}

fn no_relay(t: &Team) -> String {
    format!(
        "{} 上的服务器没开中转的数据端口：入口把连接转到数据端口上。开着中转再部署一次（cca team deploy {} 用户@服务器，不写 --no-relay）",
        host_of(&t.url),
        &t.id[..8]
    )
}

/// 服务器的数据端口（`GET /v1/health` 的 relay.port）；没开中转、没问到是 None
fn relay_port(t: &Team) -> R<Option<u16>> {
    let Ok(cfg) = admin_cfg(t)? else { return Ok(None) };
    let (code, j) = presence_get(&cfg, "v1/health", 8)?;
    let port = j.dict("relay").filter(|_| code == 200).and_then(|r| r.get("port")).and_then(|p| p.as_int());
    Ok(port.and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0))
}

/// 没写 --to 时入口把连接转到哪里：服务器的地址和它的数据端口（IPv6 的地址放在方括号里）
fn to_default(url: &str, relay: u16) -> String {
    let (host, _) = url_parts(url);
    if host.contains(':') {
        format!("[{host}]:{relay}")
    } else {
        format!("{host}:{relay}")
    }
}

/// 这个 Team 用得了入口吗：接着服务器、钉着证书的指纹（照证书机构验的不行：入口不换证书，地址又对不上）、服务器认入口
/// （级别 5 起）、开着中转。行的话返回服务器上登记着的和默认转到哪里
fn ready(t: &Team) -> R<(Seen, String)> {
    if !t.attached() {
        return fail(
            "not_attached",
            &format!("「{}」还没有接上同步服务器：先部署（cca team deploy {} 用户@服务器）", t.name, &t.id[..8]),
        );
    }
    if t.pins.is_empty() {
        return fail(
            "no_pin",
            &format!(
                "「{}」的服务器的证书是照证书机构验的（托管平台、反向代理后面的）：入口只转连接、不换证书，这样的服务器用不了入口",
                t.name
            ),
        );
    }
    let seen = match post(t, None)? {
        Ok(s) => s,
        Err((c, why)) => return fail(c, &why),
    };
    match relay_port(t)? {
        Some(p) => Ok((seen, to_default(&t.url, p))),
        None => fail("no_relay", &no_relay(t)),
    }
}

/// 这台设备自己记着的服务器别的地址（team.json 的 alt）：管理员的设备不等同步，名单换了就跟着换
fn alt_set(t: &Team, alt: &[String]) -> R<()> {
    let Some(cur) = load_team(&t.id) else { return Ok(()) };
    let alt: &[String] = if cur.pins.is_empty() { &[] } else { alt };
    if cur.alt() == alt {
        return Ok(());
    }
    let raw = cur.raw.copy();
    if alt.is_empty() {
        raw.pop("alt");
    } else {
        raw.set("alt", str_list(alt));
    }
    save_team(&t.id, &raw)
}

/// 名单在服务器上换好了以后：存下，这台设备自己的 team.json 带上，发布各台的配置（server.alt）。返回存上了几台
fn settle_list(t: &Team, a: &Dict, list: &[Entry]) -> R<usize> {
    put(a, list);
    admin_save(&t.id, a)?;
    alt_set(t, &urls(a))?;
    let t = load_team(&t.id).ok_or_else(|| Fail::Die("这个 Team 在本机的记录不见了".into()))?;
    let stored = publish_now(&t, a)?;
    let _ = sync_locked(&t);
    Ok(stored)
}

/// 这台设备经这个入口连得上服务器吗（只是看看：管理员的设备可能本来就连不上它）：ok | no | pin（连到的不是这个 Team 的服务器）
fn reach(t: &Team, url: &str) -> R<&'static str> {
    let cfg = dict! { "url" => url, "pins" => str_list(&t.pins) };
    let (code, j) = presence_get(&cfg, "v1/version", 8)?;
    Ok(match (code, j.str("error").as_deref()) {
        (200, _) => "ok",
        (0, Some("pin")) => "pin",
        _ => "no",
    })
}

fn full_why(t: &Team) -> String {
    format!("「{}」已经有 {ALT_MAX} 个入口了（最多这么多）：先去掉一个（cca team entry {} rm 入口）", t.name, &t.id[..8])
}

/// 把这个入口放进名单：这把公钥已经在的改它的地址，不在的加在最后。满了、加不进去是 false
fn upsert(cur: &mut Vec<Entry>, url: &str, key: &str, id: String) -> bool {
    if let Some(e) = cur.iter_mut().find(|e| e.key == key) {
        e.name = name_of(url);
        e.url = url.to_string();
        return true;
    }
    if cur.len() >= ALT_MAX {
        return false;
    }
    cur.push(Entry { name: name_of(url), url: url.to_string(), key: key.to_string(), id });
    true
}

/// 命令里写的第一个不是选项的词（[用户@]主机）；带值的选项的值跳过去（deploy.rs 的 opts 也是这么读的）
fn target_of(args: &[String]) -> Option<&str> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--ssh-port" | "--identity" | "--port" | "--host" | "--mode" | "--dir" => {
                it.next();
            }
            x if !x.starts_with('-') => return Some(x),
            _ => {}
        }
    }
    None
}

/// 命令里写的是哪个入口：序号（从 1 起）、地址:端口、整个地址、编号，或者只写主机（只有一个入口在那台上时）
fn pick(list: &[Entry], which: &str) -> Option<usize> {
    if let Some(n) = text::to_int(which).filter(|_| which.bytes().all(|b| b.is_ascii_digit())) {
        return usize::try_from(n).ok().filter(|n| (1..=list.len()).contains(n)).map(|n| n - 1);
    }
    let w = which.trim_end_matches('/');
    if let Some(i) = list.iter().position(|e| e.url == w || e.host() == w || e.id == w) {
        return Some(i);
    }
    let mut hits = list.iter().enumerate().filter(|(_, e)| url_parts(&e.url).0 == w.trim_matches(['[', ']']));
    match (hits.next(), hits.next()) {
        (Some((i, _)), None) => Some(i),
        _ => None,
    }
}

/// py team-entries Team [ls [--json]] | plan | deployed | add … | attach 地址 公钥 | rm 入口 [--keep | --plan] | uninstall 编号 … |
/// use 地址：Team 的入口（cca team entry）。各样的输出、原因码在各自的函数上；都有的原因码：no_team、usage，管理员的那些还有 not_admin
pub fn cmd_team_entries(args: &[String]) -> R<()> {
    arity("team-entries", args, 1, usize::MAX)?;
    let sel = &args[0];
    let rest: Vec<&str> = args[1..].iter().map(|s| s.as_str()).collect();
    match rest.as_slice() {
        [] | ["ls"] => ls(sel, false),
        ["ls", "--json"] => ls(sel, true),
        ["plan"] => plan(sel),
        ["deployed"] => deployed(sel),
        ["add", ..] => add(sel, &args[2..]),
        ["attach", url, key] => attach(sel, url, key),
        ["rm" | "remove", which, "--plan"] => rm_plan(sel, which),
        ["rm" | "remove", which] => rm(sel, which, false),
        ["rm" | "remove", which, "--keep"] | ["rm" | "remove", "--keep", which] => rm(sel, which, true),
        ["uninstall", id, ..] => uninstall(sel, id, &args[3..]),
        ["use", url] => use_alt(sel, url),
        _ => fail("usage", USAGE),
    }
}

/// 列出来的一行
struct Row {
    host: String,
    url: String,
    id: String,
    /// ok（刚连上来过）| quiet（有一阵没连上来了）| never（服务器启动以来还没连上来过）| unknown（没问、没问到）
    state: &'static str,
    seen: i64,
    using: bool,
    /// 经 SSH 装到的哪台；不是这台设备装的是空的
    target: String,
    /// 还指着原来的服务器（服务器搬了以后）
    stale: bool,
}

/// 列出来的：各个入口、那台机器上还装着但已经不是入口的、要提醒的
struct Listing {
    rows: Vec<Row>,
    left: Vec<Deployed>,
    notes: Vec<String>,
    /// 这台设备现在直接连着服务器（不经哪个入口）
    direct: bool,
}

/// 管理员这一头看到的入口（admin.json 记着的）：各个入口最近一次连上服务器是什么时候（建 Team 的设备问服务器：名单和服务器上的
/// 不一样了——换了服务器、它的记录没了——顺手照记着的补上；别的管理员只有名单）、经 SSH 装到了哪台
fn admin_listing(t: &Team, a: &Dict) -> R<Listing> {
    let mut notes: Vec<String> = Vec::new();
    let mut rows: Vec<Row> = Vec::new();
    let owner = !t.coadmin();
    let mut cur = list(a);
    let deps = deploys(a);
    let mut seen: Option<Seen> = None;
    let mut home: Option<String> = None;
    if owner && t.attached() && !t.pins.is_empty() && (!cur.is_empty() || !deps.is_empty()) {
        match post(t, None)? {
            Ok(s) => {
                // 服务器上的名单和这台设备记着的不一样（换了服务器、它的记录没了）：照记着的补上
                let same = s.len() == cur.len() && cur.iter().all(|e| s.iter().any(|(id, _)| *id == e.id));
                seen = Some(if same {
                    s
                } else {
                    match post(t, Some(&cur))? {
                        Ok(s) => s,
                        Err((_, why)) => {
                            notes.push(format!("服务器上入口的名单和这台设备记着的不一样，没补上：{why}"));
                            s
                        }
                    }
                });
                home = relay_port(t)?.map(|p| to_default(&t.url, p));
            }
            Err((_, why)) => notes.push(format!("没问到各个入口的状态：{why}")),
        }
    }
    // admin.json 里样子不对的在 list 里筛掉了：存着的和它不一样就顺手理一遍（下次发布的就是这一份）
    if cur.len() != a.list("entries").map_or(0, |l| l.len()) {
        put(a, &cur);
        admin_save(&t.id, a)?;
    }
    let now = time().trunc() as i64;
    for e in cur.drain(..) {
        let dep = deps.iter().find(|d| d.id == e.id);
        let at = seen.as_ref().and_then(|s| s.iter().find(|(id, _)| *id == e.id)).map(|(_, at)| *at);
        let state = match at {
            None => "unknown",
            Some(0) => "never",
            Some(at) if now - at <= QUIET => "ok",
            Some(_) => "quiet",
        };
        rows.push(Row {
            host: e.host(),
            url: e.url,
            id: e.id,
            state,
            seen: at.unwrap_or(0),
            using: false,
            target: dep.map(|d| d.target.clone()).unwrap_or_default(),
            stale: dep.is_some_and(|d| d.auto && home.as_ref().is_some_and(|h| *h != d.to)),
        });
    }
    let left = deps.into_iter().filter(|d| !rows.iter().any(|r| r.id == d.id)).collect();
    Ok(routed(t, Listing { rows, left, notes, direct: true }))
}

/// 成员看到的：手里的配置带着的地址（team.json 里的）
fn member_listing(t: &Team) -> Listing {
    let rows = t
        .alt()
        .into_iter()
        .map(|u| Row {
            host: host_of(&u),
            url: u,
            id: String::new(),
            state: "unknown",
            seen: 0,
            using: false,
            target: String::new(),
            stale: false,
        })
        .collect();
    routed(t, Listing { rows, left: Vec::new(), notes: Vec::new(), direct: true })
}

/// 标上这台设备现在走哪一个（接口那一条路上次通的；team.json 里还没有的入口不会是它）；有还指着原来的服务器的，提醒一句
fn routed(t: &Team, mut l: Listing) -> Listing {
    let via = route::via(&t.path("route.json"), &t.url, &t.alt());
    for r in l.rows.iter_mut() {
        r.using = via.as_deref() == Some(r.url.as_str());
    }
    l.direct = via.is_none();
    if l.rows.iter().any(|r| r.stale) {
        l.notes.push(format!(
            "有入口还指着原来的服务器：各运行一次 cca team entry {} add 装到的那台，让它改指现在的服务器",
            &t.id[..8]
        ));
    }
    l
}

/// 给 App 的那一份（`team entry ls --json` 里的、`team devices --json` 的 entries；PROTOCOL 4.14）：{"server", "direct"（这台设备
/// 直接连服务器）, "max", "entries": [{n, host, url, id, state, seen_epoch, using, target, stale}], "leftovers": [{host, id, target}],
/// "notes": […]}
fn listing_doc(t: &Team, l: &Listing) -> Dict {
    let entries: Vec<V> = l
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            V::Dict(dict! {
                "n" => i + 1, "host" => r.host.as_str(), "url" => r.url.as_str(),
                "id" => if r.id.is_empty() { V::None } else { V::from(r.id.as_str()) },
                "state" => r.state, "seen_epoch" => if r.seen > 0 { V::Int(r.seen) } else { V::None }, "using" => r.using,
                "target" => if r.target.is_empty() { V::None } else { V::from(r.target.as_str()) }, "stale" => r.stale,
            })
        })
        .collect();
    let leftovers: Vec<V> = l
        .left
        .iter()
        .map(|d| V::Dict(dict! { "host" => d.host.as_str(), "id" => d.id.as_str(), "target" => d.target.as_str() }))
        .collect();
    dict! {
        "server" => if t.attached() { V::from(host_of(&t.url)) } else { V::None }, "direct" => l.direct, "max" => ALT_MAX,
        "entries" => entries, "leftovers" => leftovers, "notes" => str_list(&l.notes),
    }
}

/// 这个 Team 用得了入口吗（接着服务器、钉着证书的指纹）：`config.teams[].entries`、`team devices --json` 的 entries 照它给不给
pub fn usable(t: &Team) -> bool {
    t.attached() && !t.pins.is_empty()
}

/// `team devices --json` 的 entries（管理员展开「设备和账号」时 App 一起要的）：listing_doc 的样子；这个 Team 用不了入口是 null
pub(super) fn view(t: &Team, a: &Dict) -> R<V> {
    if !usable(t) {
        return Ok(V::None);
    }
    Ok(V::Dict(listing_doc(t, &admin_listing(t, a)?)))
}

/// ls：这个 Team 的服务器有哪些地址、这台设备现在走哪一个。成员看得到地址（team.json 里的）；管理员另有各个入口最近一次
/// 连上服务器是什么时候、经 SSH 装到了哪台（admin_listing）。一行一项：
/// `T\tTeam 的名字\towner|admin|member`、`S\t服务器的地址:端口\t这台设备走它（1|0）`、
/// `E\t序号\t地址:端口\t状态\t最近一次连上来（秒，没有是 0）\t这台设备走它（1|0）\t装到了哪台（没有是 -）\t还指着原来的服务器（1|0）`、
/// `L\t地址:端口\t编号\t装到了哪台`（那台机器上还装着、没登记的）、`N\t提醒`。
/// --json：{"version": 1, "kind": "team_entries", "team", "name", "role"}，接着是 listing_doc 的那几项。
/// 原因码：server（别的管理员取不回共用的设置）
fn ls(sel: &str, as_json: bool) -> R<()> {
    let found = match find_team(Some(sel)) {
        Ok(t) => t,
        Err(why) => return fail("no_team", &why),
    };
    let (t, role, l) = if found.role == Role::Admin || found.coadmin() {
        let (t, a, _lk) = admin_of(sel)?;
        let l = admin_listing(&t, &a)?;
        let role = if t.coadmin() { "admin" } else { "owner" };
        (t, role, l)
    } else {
        let l = member_listing(&found);
        (found, "member", l)
    };
    if as_json {
        let doc = dict! {
            "version" => 1, "kind" => "team_entries", "team" => t.id.as_str(), "name" => t.name.as_str(), "role" => role,
        };
        for (k, v) in listing_doc(&t, &l).items() {
            doc.set(k, v);
        }
        out!("{}", json::dumps(&V::Dict(doc), json::Fmt::new().utf8()));
        return Ok(());
    }
    out!("T\t{}\t{role}", t.name);
    if t.attached() {
        out!("S\t{}\t{}", host_of(&t.url), u8::from(l.direct));
    }
    for (i, r) in l.rows.iter().enumerate() {
        let target = if r.target.is_empty() { "-" } else { r.target.as_str() };
        out!("E\t{}\t{}\t{}\t{}\t{}\t{target}\t{}", i + 1, r.host, r.state, r.seen, u8::from(r.using), u8::from(r.stale));
    }
    for d in &l.left {
        out!("L\t{}\t{}\t{}", d.host, d.id, d.target);
    }
    for n in &l.notes {
        out!("N\t{n}");
    }
    Ok(())
}

/// plan：加入口以前 bash 先问它（不行的在问服务器地址以前就说）。stdout 是 sh 的 键=值：tid、name（Team 的编号、名字）、to（没写
/// --to 时转到哪里：服务器的地址:数据端口）、n（现在几个）、max、server（服务器的地址:端口）。原因码：owner、not_attached、no_pin、old、no_relay，
/// 请求没成的那些（unreachable、denied、clock……）
fn plan(sel: &str) -> R<()> {
    let (t, a, _lk) = admin_of(sel)?;
    owner_only(&t, "加入口")?;
    let (_, to) = ready(&t)?;
    let (n, max) = (list(&a).len().to_string(), ALT_MAX.to_string());
    sh(&[
        ("tid", t.id.as_str()),
        ("name", t.name.as_str()),
        ("to", to.as_str()),
        ("n", n.as_str()),
        ("max", max.as_str()),
        ("server", host_of(&t.url).as_str()),
    ]);
    Ok(())
}

/// 只读这台设备上的（不问服务器）：删除 Team、卸载入口时服务器可能已经不在了
fn local_admin(sel: &str) -> R<Option<(Team, Dict, std::fs::File)>> {
    let t = match find_team(Some(sel)) {
        Ok(t) => t,
        Err(why) => return fail("no_team", &why),
    };
    let lock = team_lock(&t.id)?;
    let Some(t) = load_team(&t.id) else { return fail("no_team", "这个 Team 在本机的记录不见了") };
    Ok(admin_load(&t).ok().map(|a| (t, a, lock)))
}

/// deployed：这台设备经 SSH 装过、还记着的入口（删除 Team 时 bash 照它一个个卸载；只读这台设备上的）。一行一个：
/// 编号\t[用户@]主机\tSSH 端口（没写是 -）\t目录\t部署时写的私钥（没写、文件不在了是 -）\t入口的地址:端口。不是管理员的没有输出
fn deployed(sel: &str) -> R<()> {
    let Some((_t, a, _lk)) = local_admin(sel)? else { return Ok(()) };
    for d in deploys(&a) {
        let (port, key) = (if d.ssh_port.is_empty() { "-" } else { d.ssh_port.as_str() }, d.key_file());
        out!("{}\t{}\t{port}\t{}\t{}\t{}", d.id, d.target, d.dir, if key.is_empty() { "-" } else { key }, d.host);
    }
    Ok(())
}

/// add [用户@]主机 [--ssh-port 端口] [--identity 私钥] [--port 端口] [--host 地址] [--to 主机:端口] [--mode docker|systemd]
/// [--dir 目录] [--batch] [--askpass] [--check]：经 SSH 在另一台机器上装这个 Team 的入口（deploy.rs 的 entry_install；一台机器上
/// 每个 Team 一个：cca-entry-<编号的前 8 位>，装在 /opt/<服务名>；再运行是更新，密钥不变），装好了登记到服务器上、发布各台的配置。
/// --to：让它把连接转到哪里（两台机器之间走内网时写内网的；没写是服务器的地址:数据端口，这台机器以前装时写过别的就照那时的）。
/// --check：只看登录得上不（不问服务器、什么都不装）。stdout 是 sh 的 键=值：mode、state（new | update）、port、dir、lan、host（入口的地址:端口）、to、svc、
/// reach（这台设备经它连得上服务器吗：ok | no | pin）、stored、n（现在几个入口）。
/// 原因码：plan 的那些，full，host（地址和服务器的、别的入口的一样；认不出地址），安装那一步的那些（ssh…、root、deps、image、port、
/// taken、start、install、usage、entry_to：那台机器连不上服务器的数据端口、clock：那台机器的时间不对），装好了没登记上的是 post 的那些
fn add(sel: &str, rest: &[String]) -> R<()> {
    // --to 是这里收的，别的交给 entry_install
    let (mut to, mut pass): (Option<String>, Vec<String>) = (None, Vec::new());
    let mut it = rest.iter();
    while let Some(x) = it.next() {
        if x == "--to" {
            let Some(v) = it.next() else { return fail("usage", USAGE) };
            to = Some(v.clone());
        } else {
            pass.push(x.clone());
        }
    }
    // 装的那一段经 SSH，要一会儿（要把约 10 MB 的安装脚本传过去）：这段时间不拿着这个 Team 的锁，装好了再取、重新读一遍
    let (t, a, lk) = admin_of(sel)?;
    owner_only(&t, "加入口")?;
    let (tid, root, svc) = (t.id.clone(), t.root.clone(), svc_of(&t));
    if pass.iter().any(|x| x == "--check") {
        drop(lk);
        entry_install(&pass, &root, &svc, "")?;
        return Ok(());
    }
    let (_, home) = ready(&t)?;
    // 没写 --to：这台机器以前装时写过别的（两台机器之间走内网）就照那时的，不然是服务器的地址和数据端口
    let kept = deploys(&a).into_iter().find(|d| !d.auto && Some(d.target.as_str()) == target_of(&pass)).map(|d| d.to);
    let to = to.or(kept).unwrap_or_else(|| home.clone());
    let auto = to == home;
    if !entry_to_ok(&to) {
        return fail("usage", "--to 要写成 主机:端口（Team 的服务器的数据端口；IPv6 的地址放在方括号里）");
    }
    // 满了：只有这台设备装过、登记着的那几台还能再装（更新）
    let cur = list(&a);
    let again = deploys(&a).iter().any(|d| Some(d.target.as_str()) == target_of(&pass) && cur.iter().any(|e| e.id == d.id));
    if cur.len() >= ALT_MAX && !again {
        return fail("full", &full_why(&t));
    }
    drop(lk);
    let Some(inst) = entry_install(&pass, &root, &svc, &to)? else { return Ok(()) };
    let (t, a, _lk) = admin_of(&tid)?;
    let Some(id) = key_bytes(&inst.key).map(|k| key_id(&k)) else {
        return fail("install", "那台机器说的入口的公钥不对");
    };
    let mut cur = list(&a);
    let old = cur.iter().position(|e| e.key == inst.key);
    // 入口的地址：写了 --host 的照它；这个入口以前就登记着、这次没写的照原来的（ssh 走的可能是内网地址、别名）
    let host = match old.and_then(|i| cur.get(i)) {
        Some(e) if !inst.host_given => url_parts(&e.url).0,
        _ => inst.host.clone(),
    };
    let url = format!("https://{}:{}", if host.contains(':') { format!("[{host}]") } else { host.clone() }, inst.port);
    // 记下装到了哪台、怎么登录的（登没登记上都是装在那里了）：去掉这个入口、删除 Team 时照它卸载
    deploy_put(
        &a,
        &Deployed {
            id: id.clone(),
            target: inst.target.clone(),
            ssh_port: inst.ssh_port.clone(),
            dir: inst.dir.clone(),
            identity: inst.identity.clone(),
            host: host_of(&url),
            to: to.clone(),
            auto,
        },
    );
    admin_save(&tid, &a)?;
    let at = host_of(&url);
    let redo = "改好了再运行一次（那台机器上的不用卸：再运行是更新）";
    if !url_ok(&url) {
        return fail("host", &format!("入口装好了，但认不出各台设备该连的地址（{at}）：加 --host 公网IP或域名。{redo}"));
    }
    if url == t.url || cur.iter().enumerate().any(|(i, e)| Some(i) != old && e.url == url) {
        return fail(
            "host",
            &format!("入口装好了，但它的地址（{at}）和服务器的、或者另一个入口的一样：加 --host 写它自己的地址。{redo}"),
        );
    }
    if !upsert(&mut cur, &url, &inst.key, id) {
        return fail("full", &format!("入口装好了（{at}），但没登记：{}，再运行一次", full_why(&t)));
    }
    if let Err((c, why)) = post(&t, Some(&cur))? {
        return fail(c, &format!("入口装好了（{at}），但没登记上：{why}。再运行一次这条命令"));
    }
    let stored = settle_list(&t, &a, &cur)?;
    let (port, stored, n) = (inst.port.to_string(), stored.to_string(), cur.len().to_string());
    sh(&[
        ("mode", inst.mode.as_str()),
        ("state", if old.is_some() { "update" } else { "new" }),
        ("port", port.as_str()),
        ("dir", inst.dir.as_str()),
        ("lan", if inst.lan { "1" } else { "" }),
        ("host", at.as_str()),
        ("to", to.as_str()),
        ("svc", svc.as_str()),
        ("reach", reach(&t, &url)?),
        ("stored", stored.as_str()),
        ("n", n.as_str()),
    ]);
    Ok(())
}

/// attach https://入口:端口 公钥：登记一个自己装的入口（在那台机器上运行安装脚本的 --entry-to 装的：装好了它说地址和公钥）。
/// 这把公钥已经登记着的是改它的地址。stdout 是 sh 的 键=值：state（new | update）、host、reach、stored、n。
/// 原因码：plan 的那些，url、entry_key（写得不对）、full、host
fn attach(sel: &str, url: &str, key: &str) -> R<()> {
    let (t, a, _lk) = admin_of(sel)?;
    owner_only(&t, "加入口")?;
    let url = url.trim_end_matches('/').to_string();
    if !url_ok(&url) {
        return fail("url", "入口的地址要写成 https://地址:端口");
    }
    let Some(id) = key_bytes(key).map(|k| key_id(&k)) else {
        return fail("entry_key", "入口的公钥不对：安装脚本装好以后说的那一串（44 个字符，= 结尾）");
    };
    ready(&t)?;
    let mut cur = list(&a);
    let old = cur.iter().position(|e| e.key == key);
    if url == t.url || cur.iter().enumerate().any(|(i, e)| Some(i) != old && e.url == url) {
        return fail("host", &format!("{} 是服务器自己的地址，或者另一个入口用着", host_of(&url)));
    }
    if !upsert(&mut cur, &url, key, id) {
        return fail("full", &full_why(&t));
    }
    if let Err((c, why)) = post(&t, Some(&cur))? {
        return fail(c, &why);
    }
    let stored = settle_list(&t, &a, &cur)?;
    let (stored, n) = (stored.to_string(), cur.len().to_string());
    sh(&[
        ("state", if old.is_some() { "update" } else { "new" }),
        ("host", host_of(&url).as_str()),
        ("reach", reach(&t, &url)?),
        ("stored", stored.as_str()),
        ("n", n.as_str()),
    ]);
    Ok(())
}

/// rm 写的是哪一个
enum Which {
    /// 登记着的：名单里的第几个
    Listed(usize),
    /// 那台机器上还装着、没登记的（这台设备记着的那一项：写它的地址:端口或者编号）
    Left(Deployed),
}

fn which_of(cur: &[Entry], deps: &[Deployed], which: &str) -> Option<Which> {
    if let Some(i) = pick(cur, which) {
        return Some(Which::Listed(i));
    }
    deps.iter().find(|d| (d.host == which || d.id == which) && !cur.iter().any(|e| e.id == d.id)).cloned().map(Which::Left)
}

fn no_entry<T>(t: &Team, which: &str) -> R<T> {
    fail("no_entry", &format!("「{}」没有这个入口（{which}）：cca team entry {} 列出有哪些", t.name, &t.id[..8]))
}

/// rm 入口 --plan：去掉以前 bash 先问它（给同意的说明用，什么都不改）。stdout 是 sh 的 键=值：tid、name、host（入口的地址:端口）、id（它的编号）、
/// listed（登记着是 1；那台机器上还装着、没登记的是空的）、target（这台设备经 SSH 装到的那台；不是它装的是空的）、ssh_port、dir、
/// identity（部署时写的私钥，文件还在才给）。原因码：owner、no_entry
fn rm_plan(sel: &str, which: &str) -> R<()> {
    let (t, a, _lk) = admin_of(sel)?;
    owner_only(&t, "去掉入口")?;
    let (cur, deps) = (list(&a), deploys(&a));
    let (host, id, listed) = match which_of(&cur, &deps, which) {
        Some(Which::Listed(i)) => {
            let Some(e) = cur.get(i) else { return no_entry(&t, which) };
            (e.host(), e.id.clone(), "1")
        }
        Some(Which::Left(d)) => (d.host, d.id, ""),
        None => return no_entry(&t, which),
    };
    let d = deps.into_iter().find(|d| d.id == id).unwrap_or_default();
    sh(&[
        ("tid", t.id.as_str()),
        ("name", t.name.as_str()),
        ("host", host.as_str()),
        ("id", id.as_str()),
        ("listed", listed),
        ("target", d.target.as_str()),
        ("ssh_port", d.ssh_port.as_str()),
        ("dir", d.dir.as_str()),
        ("identity", d.key_file()),
    ]);
    Ok(())
}

/// use https://入口:端口：这台设备连不上服务器自己的地址时，手动加上管理员告诉的一个入口的地址（还连得上的设备同步到配置就有，
/// 不用它；谁都能用）。先经它问服务器——证书的指纹照旧钉着，通了那一头就是这个 Team 的服务器——通了才记进 team.json 的 alt、
/// 马上同步一次。stdout：入口的地址:端口 / 同步的结果（ok | removed | lost | error）/ 没同步成的原因。
/// 原因码：not_attached、no_pin、url、host（写的是服务器自己的地址）、pin（那一头不是这个 Team 的服务器）、
/// unreachable（经它连不上：地址不对、管理员还没登记它、它没在运行）
fn use_alt(sel: &str, url: &str) -> R<()> {
    let t = match find_team(Some(sel)) {
        Ok(t) => t,
        Err(why) => return fail("no_team", &why),
    };
    let _lk = team_lock(&t.id)?;
    let Some(t) = load_team(&t.id) else { return fail("no_team", "这个 Team 在本机的记录不见了") };
    if !t.attached() {
        return fail("not_attached", &format!("「{}」还没有接上同步服务器", t.name));
    }
    if t.pins.is_empty() {
        return fail("no_pin", &format!("「{}」的服务器的证书是照证书机构验的：这样的服务器没有入口", t.name));
    }
    let url = url.trim_end_matches('/').to_string();
    if !url_ok(&url) {
        return fail("url", "入口的地址要写成 https://地址:端口");
    }
    let at = host_of(&url);
    if url == t.url {
        return fail("host", &format!("{at} 是服务器自己的地址：要写的是入口的"));
    }
    match reach(&t, &url)? {
        "ok" => {}
        "pin" => return fail("pin", &format!("{at} 那一头不是「{}」的服务器（证书对不上）：地址写错了？", t.name)),
        _ => {
            return fail(
                "unreachable",
                &format!("经 {at} 连不上「{}」的服务器：地址、端口对吗？管理员登记了这个入口吗（cca team entry）？", t.name),
            )
        }
    }
    let mut alt = t.alt();
    if !alt.contains(&url) {
        // 放在最前面：名单满了挤掉的是最后一个（下次同步到新的配置，整份照管理员的换）
        alt.insert(0, url);
        alt.truncate(ALT_MAX);
        let raw = t.raw.copy();
        raw.set("alt", str_list(&alt));
        save_team(&t.id, &raw)?;
    }
    let t = load_team(&t.id).ok_or_else(|| Fail::Die("这个 Team 在本机的记录不见了".into()))?;
    let s = sync_locked(&t)?;
    out!("{at}\n{}\n{}", s.state, s.why);
    Ok(())
}

/// rm 入口 [--keep]：去掉一个入口（序号、地址:端口、整个地址、编号，或者只写主机）：服务器上去掉登记、发布各台的配置（各台设备
/// 不再经它走，服务器也不再认它转来的连接）。那台机器上的程序这里不动：是这台设备经 SSH 装的就在第三行说去哪卸载（bash 接着
/// 调 uninstall），--keep 是留着不卸（记着的那一项也忘掉）。写的是那台机器上还装着、没登记的（列出来的 L 行）：只说去哪卸载。
/// stdout：存上了几台的配置 / 去掉了什么 / `U\t编号\t[用户@]主机\tSSH 端口（-）\t目录\t私钥（-）\t入口的地址:端口`，不用卸载是 -。
/// 原因码：owner、no_entry，post 的那些、publish
fn rm(sel: &str, which: &str, keep: bool) -> R<()> {
    let (t, a, _lk) = admin_of(sel)?;
    owner_only(&t, "去掉入口")?;
    let mut cur = list(&a);
    let deps = deploys(&a);
    let (id, stored, said) = match which_of(&cur, &deps, which) {
        Some(Which::Listed(i)) => {
            let e = cur.remove(i);
            if let Err((c, why)) = post(&t, Some(&cur))? {
                return fail(c, &why);
            }
            let stored = settle_list(&t, &a, &cur)?;
            (e.id.clone(), stored, format!("{} 不再是「{}」的入口", e.host(), t.name))
        }
        Some(Which::Left(d)) => (d.id.clone(), 0, format!("{} 上还装着的入口（没登记）", d.host)),
        None => return no_entry(&t, which),
    };
    let dep = deps.iter().find(|d| d.id == id);
    if keep && deploy_drop(&a, &id) {
        admin_save(&t.id, &a)?;
    }
    out!("{stored}\n{said}");
    match dep.filter(|_| !keep) {
        Some(d) => {
            let (port, key) = (if d.ssh_port.is_empty() { "-" } else { d.ssh_port.as_str() }, d.key_file());
            out!("U\t{}\t{}\t{port}\t{}\t{}\t{}", d.id, d.target, d.dir, if key.is_empty() { "-" } else { key }, d.host);
        }
        None => out!("-"),
    }
    Ok(())
}

/// uninstall 编号 [用户@]主机 [--ssh-port 端口] [--identity 私钥] [--dir 目录] [--batch] [--askpass] [--check]：经 SSH 卸掉那台机器上
/// 这个 Team 的入口（deploy.rs 的 entry_uninstall），卸好了忘掉记着的那一项。只读这台设备上的、不问服务器（删除 Team 时服务器
/// 已经卸了）。--check：只看登录得上不。stdout：卸掉的目录（--check 时没有）。
/// 原因码：owner、not_admin，SSH 和安装脚本的那些（ssh…、root、deps、taken、install：目录里没装它也是 install）
fn uninstall(sel: &str, id: &str, rest: &[String]) -> R<()> {
    let Some((t, _a, lk)) = local_admin(sel)? else {
        return fail("not_admin", "这台设备不是这个 Team 的管理员");
    };
    owner_only(&t, "卸载入口")?;
    let (tid, root, svc) = (t.id.clone(), t.root.clone(), svc_of(&t));
    drop(lk);
    let Some(dir) = entry_uninstall(rest, &root, &svc)? else { return Ok(()) };
    // 记着的那一项只在这台设备上：直接存（admin_save 还要把共用的那一份存到服务器上，这时服务器可能已经不在了）
    if let Some((_, a, _lk)) = local_admin(&tid)? {
        if deploy_drop(&a, id) {
            save_json(&admin_path(&tid), &V::Dict(a.copy()), Some(0o600), true)?;
        }
    }
    out!("{dir}");
    Ok(())
}

/// 换了一台服务器以后（admin.rs 的 attach）：入口的名单登记到新的这一台上，返回还指着原来那台的有几个（这台设备经 SSH 装的、
/// 没写 --to 的：照服务器的地址定的那些）。没有入口是 0；没登记上不拦着接上（列出来时再补）
pub(super) fn after_move(t: &Team, a: &Dict) -> R<usize> {
    let cur = list(a);
    if cur.is_empty() || t.pins.is_empty() {
        return Ok(0);
    }
    if post(t, Some(&cur))?.is_err() {
        return Ok(0);
    }
    let Some(home) = relay_port(t)?.map(|p| to_default(&t.url, p)) else { return Ok(0) };
    Ok(deploys(a).iter().filter(|d| d.auto && d.to != home && cur.iter().any(|e| e.id == d.id)).count())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list;

    const KEY_A: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    const KEY_B: &str = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";

    fn entry(url: &str, key: &str) -> Dict {
        dict! { "u" => url, "key" => key }
    }

    #[test]
    fn the_list_keeps_the_good_ones() {
        let a = dict! { "entries" => list![
            entry("https://b.example.com:18445", KEY_A),
            entry("http://c.example.com:18445", KEY_B),
            entry("https://b.example.com:18445", KEY_B),
            entry("https://d.example.com:18445", KEY_A),
            entry("https://[2001:db8::2]:18446", KEY_B),
            "nonsense",
        ] };
        let got = list(&a);
        assert_eq!(urls(&a), ["https://b.example.com:18445", "https://[2001:db8::2]:18446"]);
        assert_eq!(got[0].id, key_id(&[0u8; 32]));
        assert_eq!(got[0].name, "b.example.com");
        assert_eq!(got[1].name, "2001:db8::2");
        assert_eq!(got[1].host(), "[2001:db8::2]:18446");
        // 写回去再读是同一份
        put(&a, &got);
        assert_eq!(list(&a), got);
        put(&a, &[]);
        assert!(!a.has("entries"));
        assert!(urls(&a).is_empty());
    }

    #[test]
    fn no_more_than_the_servers_limit() {
        let rows = List::new();
        for i in 0..ALT_MAX + 3 {
            let key = crate::py::base64::b64encode(&[i as u8; 32]);
            rows.push(entry(&format!("https://e{i}.example.com:18445"), &key));
        }
        assert_eq!(list(&dict! { "entries" => rows }).len(), ALT_MAX);
        assert_eq!(ALT_MAX, crate::server::MAX_TEAM_ENTRIES);
    }

    #[test]
    fn which_one() {
        let a = dict! { "entries" => list![
            entry("https://b.example.com:18445", KEY_A),
            entry("https://c.example.com:18445", KEY_B),
        ] };
        let l = list(&a);
        assert_eq!(pick(&l, "1"), Some(0));
        assert_eq!(pick(&l, "2"), Some(1));
        assert_eq!(pick(&l, "0"), None);
        assert_eq!(pick(&l, "3"), None);
        assert_eq!(pick(&l, "c.example.com:18445"), Some(1));
        assert_eq!(pick(&l, "https://c.example.com:18445/"), Some(1));
        assert_eq!(pick(&l, "b.example.com"), Some(0));
        assert_eq!(pick(&l, &l[1].id), Some(1));
        assert_eq!(pick(&l, "d.example.com"), None);
        // 同一台上两个入口：只写主机分不出来
        let two = dict! { "entries" => list![
            entry("https://b.example.com:18445", KEY_A),
            entry("https://b.example.com:18446", KEY_B),
        ] };
        let l = list(&two);
        assert_eq!(pick(&l, "b.example.com"), None);
        assert_eq!(pick(&l, "b.example.com:18446"), Some(1));
    }

    #[test]
    fn where_it_points() {
        assert_eq!(to_default("https://a.example.com:18443", 18444), "a.example.com:18444");
        assert_eq!(to_default("https://[2001:db8::1]:18443", 18444), "[2001:db8::1]:18444");
        assert!(entry_to_ok(&to_default("https://a.example.com:18443", 18444)));
        assert!(entry_to_ok(&to_default("https://[2001:db8::1]:18443", 18444)));
        assert!(!entry_to_ok("a.example.com"));
        assert!(!entry_to_ok("a.example.com:0"));
        assert!(!entry_to_ok("a.example.com:70000"));
        assert!(!entry_to_ok("a b:1"));
    }

    #[test]
    fn the_target_word() {
        let args = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(target_of(&args("root@b.example.com --batch")), Some("root@b.example.com"));
        assert_eq!(target_of(&args("--ssh-port 2222 --identity key b.example.com --port 18445")), Some("b.example.com"));
        assert_eq!(target_of(&args("--batch --check")), None);
    }

    #[test]
    fn the_local_record() {
        let a = Dict::new();
        let d = Deployed {
            id: "0123456789abcdef".into(),
            target: "root@b.example.com".into(),
            dir: "/opt/cca-entry-01234567".into(),
            host: "b.example.com:18445".into(),
            to: "a.example.com:18444".into(),
            auto: true,
            ..Default::default()
        };
        deploy_put(&a, &d);
        assert_eq!(deploys(&a), std::slice::from_ref(&d));
        assert_eq!(d.key_file(), "");
        assert!(deploy_drop(&a, &d.id));
        assert!(!deploy_drop(&a, &d.id));
        assert!(!a.has("entry_deploy"));
        // 只在这台设备上：不进几位管理员共用的那一份
        assert!(super::super::LOCAL_KEYS.contains(&"entry_deploy"));
        assert!(!super::super::LOCAL_KEYS.contains(&"entries"));
    }
}
