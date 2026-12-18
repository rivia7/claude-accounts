//! 代理中转的模型（docs/dev/relay.md）。Team 的节点里有些从这里直接连不上：要先连到一个「中转」，经它再到账号的节点（出口还是账号的
//! 节点）。中转有三种：Team 的另一个节点、Team 里走 Cloudflare 的节点（连它的优选 IP）、网络直连（现在的网络本来就连得到账号的节点）。
//!
//! - Team 定的（配置里的 `relay`，管理员 `cca team relay`）：哪些节点当中转、账号走的节点里哪些要经中转连
//! - 这台设备选的（config.json 的 `relay`，`cca relay`）：用哪个中转、Cloudflare 的中转连哪些优选 IP，几个 Team 都要经中转连的节点优先用谁的。
//!   内置代理和路由器各记各的：两边从不同的网络连出去
//! - 在 mihomo 里：每个 Team 一个策略组 `CCA-RELAY-<t>`（select：选的排第一），成员是各个中转的组 `CCA-RELAY-<t>-<n>`（有优选 IP 时是
//!   fallback：连这几个 IP 的副本，最后是原来的节点）和直连；要经中转的节点只在内核的配置里加上 `dialer-proxy: CCA-RELAY-<t>`。
//!   换中转就是切这个组：走控制接口，不重载、不断开账号的会话
//!
//! 内核的配置在 cmd/corenet/relay.rs（内置代理）、cca 的 `router_rb`（路由器），子命令在 cmd/relay.rs。

use super::policy::{fill_name_ok, node_alias, FILL_BUILTIN};
use super::team::grants;
use crate::dict;
use crate::py::hash::sha256_hex;
use crate::py::ipaddr::{ip_address, Ip};
use crate::py::json;
use crate::py::obj::{str_list, Dict, List, V};
use crate::py::rand::urandom;
use std::collections::BTreeMap;

/// 选「网络直连」时记的名字（也是 mihomo 内置的那个出站的名字：节点不能叫它）
pub const DIRECT: &str = "DIRECT";
/// 中转的策略组、副本的名字都以它开头
pub const PREFIX: &str = "CCA-RELAY-";
/// 一个 Team 最多几个中转、一个中转最多几个优选 IP
pub const RELAY_MAX: usize = 16;
pub const IPS_MAX: usize = 10;

/// 中转从哪儿连出去：这台机器的内置代理，还是路由器上的 Clash
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Local,
    Router,
}

impl Place {
    pub fn key(self) -> &'static str {
        match self {
            Place::Local => "local",
            Place::Router => "router",
        }
    }

    pub fn of(s: &str) -> Option<Place> {
        match s {
            "local" => Some(Place::Local),
            "router" => Some(Place::Router),
            _ => None,
        }
    }
}

/// 一个中转：Team 里的一个节点。cf：走 Cloudflare 的（能测速、能连优选 IP）
#[derive(Clone, Debug, PartialEq)]
pub struct Relay {
    pub name: String,
    pub cf: bool,
}

/// 一个 Team 定的中转
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub tid: String,
    pub team: String,
    /// 至少一个；第一个是没选过时用的
    pub relays: Vec<Relay>,
    /// 这台设备用得着的节点里要经中转连的（Team 里的名字）
    pub via: Vec<String>,
}

/// `CCA-RELAY-<t>`：Team 的编号的摘要的前 6 位
pub fn group_of(tid: &str) -> String {
    format!("{PREFIX}{}", &sha256_hex(tid)[..6])
}

/// 一个中转的代号：它在 Team 里的名字的摘要的前 6 位（名字里什么字都可能有，组名要放进控制接口的路径；手机说是哪个中转也用它）
pub fn id_of(tid: &str, name: &str) -> String {
    sha256_hex(format!("{tid}\n{name}"))[..6].to_string()
}

impl Set {
    pub fn group(&self) -> String {
        group_of(&self.tid)
    }

    pub fn id_of(&self, name: &str) -> String {
        id_of(&self.tid, name)
    }

    /// 一个中转的组 `CCA-RELAY-<t>-<n>`
    pub fn member(&self, name: &str) -> String {
        format!("{}-{}", self.group(), self.id_of(name))
    }

    pub fn has(&self, name: &str) -> bool {
        self.relays.iter().any(|r| r.name == name)
    }
}

/// 配置（给设备的那一份、管理员的都是这个样子）里的 `relay`：(中转, 要经中转的节点)。不合格的项跳过：以后的版本加了东西，这一版照样
/// 用认得的那些。一个中转都没有、没有要经中转的节点时是 None
pub fn doc_relay(doc: &Dict) -> Option<(Vec<Relay>, Vec<String>)> {
    let r = doc.dict("relay")?;
    let relays = read_nodes(&r);
    let mut via: Vec<String> = Vec::new();
    for n in r.list("via").map(|l| l.strs()).unwrap_or_default() {
        if !via.iter().any(|x| **x == *n) && !relays.iter().any(|x| x.name == *n) {
            via.push(n.to_string());
        }
    }
    (!relays.is_empty() && !via.is_empty()).then_some((relays, via))
}

/// relay 的 nodes：[{"name", "kind": "proxy" | "cf"}]
pub fn read_nodes(r: &Dict) -> Vec<Relay> {
    let mut out: Vec<Relay> = Vec::new();
    for n in r.list("nodes").map(|l| l.items()).unwrap_or_default() {
        let Some(n) = n.as_dict() else { continue };
        let Some(name) = n.get("name").filter(node_name_ok).map(|n| n.py_str()) else { continue };
        if out.len() < RELAY_MAX && !out.iter().any(|x| x.name == name) {
            out.push(Relay { name, cf: n.str("kind").as_deref() == Some("cf") });
        }
    }
    out
}

/// 能当中转的节点名：参考节点的名字那一套，去掉内置的出站和「网络直连」的写法（`cca relay use direct`、手机和 App 里的 `direct`）
pub fn node_name_ok(n: &V) -> bool {
    fill_name_ok(n) && n.as_str().is_some_and(|s| !FILL_BUILTIN.contains(&s) && !s.eq_ignore_ascii_case(DIRECT))
}

/// 各个 Team 定的中转，照加入的先后；都没定时是空的（这时别处什么都不变）
pub fn sets() -> Vec<Set> {
    grants()
        .iter()
        .filter_map(|g| doc_relay(&g.doc).map(|(relays, via)| Set { tid: g.id.clone(), team: g.name.clone(), relays, via }))
        .collect()
}

// --- 这台设备选的：config.json 的 relay = {Team: {"local" | "router": {"use", "at", "ips": {节点: {"list", "at", "by"}}, "prefer": 秒}}}，
// router 另有 synced（上次同步到路由器上的是什么样：mark_synced）；和 Team 并排的 others 是共用路由器的别的设备要的（OTHERS）---

/// 选的是哪个中转（节点名，或者 DIRECT）、什么时候选的（秒；0 是没选过：用 Team 的第一个）
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub name: String,
    pub at: i64,
}

/// 一个 Cloudflare 的中转的优选 IP：好的在前；by：test（测速挑的）| hand（自己填的）。空的是不用优选 IP（照节点的定义连）
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ips {
    pub list: Vec<String>,
    pub at: i64,
    pub by: String,
}

fn kept(c: &Dict, tid: &str, place: Place) -> Dict {
    c.dict("relay").and_then(|r| r.dict(tid)).and_then(|t| t.dict(place.key())).unwrap_or_default()
}

pub fn choice(c: &Dict, s: &Set, place: Place) -> Choice {
    let k = kept(c, &s.tid, place);
    match k.str("use").filter(|n| **n == *DIRECT || s.has(n)) {
        Some(n) => Choice { name: n.to_string(), at: k.get("at").and_then(|a| a.as_int()).unwrap_or(0) },
        // 没选过；选过的不再是中转了（Team 换了）也照没选过：时间是 0，合并时不盖掉别的设备选的
        None => Choice { name: s.relays[0].name.clone(), at: 0 },
    }
}

/// 能当优选 IP 的：IPv4、IPv6 地址，不是组播、不是 0.0.0.0。局域网的、本机的也行（自己在路由器上架了转发的）
pub fn ip_ok(s: &str) -> bool {
    !s.contains('%') && ip_address(s).is_ok_and(|p| !p.ip.is_multicast() && !p.ip.is_unspecified())
}

/// 把一份名单理一遍：不合格的、重复的去掉，最多 IPS_MAX 个
pub fn ip_list<S: AsRef<str>>(l: impl IntoIterator<Item = S>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in l {
        let x = x.as_ref().trim();
        if out.len() < IPS_MAX && ip_ok(x) && !out.iter().any(|o| o == x) {
            out.push(x.to_string());
        }
    }
    out
}

/// 中转 name 在 place 上的优选 IP（不是 Cloudflare 的中转没有）
pub fn ips(c: &Dict, s: &Set, place: Place, name: &str) -> Ips {
    if !s.relays.iter().any(|r| r.name == name && r.cf) {
        return Ips::default();
    }
    let Some(k) = kept(c, &s.tid, place).dict("ips").and_then(|m| m.dict(name)) else { return Ips::default() };
    Ips {
        list: ip_list(k.list("list").map(|l| l.strs()).unwrap_or_default()),
        at: k.get("at").and_then(|a| a.as_int()).unwrap_or(0),
        by: k.str("by").filter(|b| **b == *"test").map_or("hand", |_| "test").to_string(),
    }
}

/// c.relay[tid][place]，没有就建
fn slot(c: &Dict, tid: &str, place: Place) -> Dict {
    let mut at = c.clone();
    for k in ["relay", tid, place.key()] {
        at = match at.dict(k) {
            Some(d) => d,
            None => {
                let d = Dict::new();
                at.set(k, &d);
                d
            }
        };
    }
    at
}

pub fn set_choice(c: &Dict, tid: &str, place: Place, name: &str, at: i64) {
    let k = slot(c, tid, place);
    k.set("use", name);
    k.set("at", at);
}

/// 名单是空的也记着时间（「不用优选 IP」是选的，合并时别被路由器上以前的盖掉）
pub fn set_ips(c: &Dict, tid: &str, place: Place, name: &str, ips: &Ips) {
    let k = slot(c, tid, place);
    let m = k.dict("ips").unwrap_or_default();
    m.set(name, dict! { "list" => str_list(&ips.list), "at" => ips.at, "by" => ips.by.as_str() });
    k.set("ips", m);
}

// --- 同一个节点在几个 Team 里都要经中转连：一个节点只能经一个 Team 的中转，用优先的那个 Team 的 ---

/// 什么时候选了优先用这个 Team 的中转（秒；0 是没选过）
pub fn prefer(c: &Dict, tid: &str, place: Place) -> i64 {
    at_of(&kept(c, tid, place), "prefer")
}

pub fn set_prefer(c: &Dict, tid: &str, place: Place, at: i64) {
    slot(c, tid, place).set("prefer", at);
}

/// 共用一个路由器的别的设备要哪些节点经中转连，上次同步时看到的（config.json 的 relay.others）：[{"group", "via", "nodes": 它的中转, "prefer"}]，
/// 只记这台也用着的节点。光看这台的配置算不出路由器上是怎么分的：那台设备的 Team 这台不一定在里面，在的也不一定提到这个节点
const OTHERS: &str = "others";

fn others(c: &Dict) -> Vec<Dict> {
    let l = c.dict("relay").and_then(|r| r.list(OTHERS)).map(|l| l.items()).unwrap_or_default();
    l.iter().filter_map(|x| x.as_dict()).collect()
}

/// 除了 but，最近一次选优先用别的 Team 的是什么时候（秒；没有是 0）
pub fn top_prefer(c: &Dict, place: Place, sets: &[Set], but: &str) -> i64 {
    let far = if place == Place::Router { others(c) } else { Vec::new() };
    let own = sets.iter().filter(|s| s.tid != but).map(|s| prefer(c, &s.tid, place));
    own.chain(far.iter().map(|x| at_of(x, "prefer"))).max().unwrap_or(0)
}

/// 先后：后选的在前；没选过的照组名排——几台设备共用一个路由器，加入 Team 的先后不一样，各台算出来的也得一样（不然谁同步谁就换一遍，
/// 每次都要重载）
fn rank(prefer: i64, group: &str) -> (std::cmp::Reverse<i64>, String) {
    (std::cmp::Reverse(prefer), group.to_string())
}

/// sets 照优先的先后排
pub fn ranked(c: &Dict, place: Place, mut sets: Vec<Set>) -> Vec<Set> {
    sets.sort_by_cached_key(|s| rank(prefer(c, &s.tid, place), &s.group()));
    sets
}

/// 一个要经中转连的节点
#[derive(Clone, Debug, PartialEq)]
pub struct Land {
    /// 这台设备上的叫法
    pub node: String,
    /// 哪几个 Team 要它经自己的中转（Team 的编号）：真的经它连的排第一。别的设备的、这台不在里面的 Team 写的是它的策略组（outside）
    pub teams: Vec<String>,
    /// 里面有选过优先用它的
    chosen: bool,
}

impl Land {
    /// 经哪个 Team 的中转连
    pub fn by(&self) -> &str {
        &self.teams[0]
    }

    pub fn shared(&self) -> bool {
        self.teams.len() > 1
    }

    /// 这台所在的几个 Team 都要、还没选过优先用谁的
    pub fn open(&self) -> bool {
        !self.chosen && self.teams.iter().filter(|t| !outside(t)).count() > 1
    }
}

/// Land 里的这一个是共用路由器的别的设备的 Team，这台不在里面（不知道它叫什么）
pub fn outside(team: &str) -> bool {
    team.starts_with(PREFIX)
}

/// 各个 Team 要经中转连的节点在 place 上各经谁的中转。本身就是中转的（哪个 Team 的都算）不经中转。路由器上的连别的设备要的一起算
/// （和 merge_router 写上去的一样）
pub fn lands(c: &Dict, place: Place, sets: &[Set]) -> Vec<Land> {
    let here = |n: &String| node_alias(Some(c), n);
    let mut hops: Vec<String> = sets.iter().flat_map(|s| s.relays.iter().map(|r| here(&r.name))).collect();
    // (什么时候选的优先, 组, Team, 要经它连的节点)
    let mut want: Vec<(i64, String, String, Vec<String>)> =
        sets.iter().map(|s| (prefer(c, &s.tid, place), s.group(), s.tid.clone(), s.via.iter().map(here).collect())).collect();
    for x in if place == Place::Router { others(c) } else { Vec::new() } {
        let (group, via) = (text(&x, "group").unwrap_or_default(), strs(&x, "via"));
        match want.iter_mut().find(|w| w.1 == group) {
            Some(w) => w.3.extend(via),
            None => want.push((at_of(&x, "prefer"), group.clone(), group, via)),
        }
        hops.extend(strs(&x, "nodes"));
    }
    want.sort_by_cached_key(|w| rank(w.0, &w.1));
    let mut out: Vec<Land> = Vec::new();
    for (at, _, team, via) in want {
        for node in via.into_iter().filter(|n| !hops.contains(n)) {
            match out.iter_mut().find(|l| l.node == node) {
                Some(l) if !l.teams.contains(&team) => {
                    l.teams.push(team.clone());
                    l.chosen |= at > 0;
                }
                Some(_) => {}
                None => out.push(Land { node, teams: vec![team.clone()], chosen: at > 0 }),
            }
        }
    }
    out
}

/// 退出了的 Team 记着的去掉（还在的、一时读不出配置的留着）。返回改了没有
pub fn forget_gone(c: &Dict, here: &[String]) -> bool {
    let Some(r) = c.dict("relay") else { return false };
    let gone: Vec<_> = r.keys().into_iter().filter(|t| **t != *OTHERS && !here.iter().any(|h| **h == **t)).collect();
    for t in &gone {
        r.pop(t);
    }
    if r.keys().iter().all(|k| **k == *OTHERS) {
        c.pop("relay");
    }
    !gone.is_empty()
}

// --- 路由器：账号表（accounts.yaml）里的 relay，几台设备共用一个路由器时的合并 ---

/// 账号表的 relay：一个 Team 一项 {"group", "use": 中转的代号 | DIRECT, "at", "nodes": [{"name", "id", "ips", "ips_at"}], "via": [节点…]}，
/// 选过优先用它的另有 "prefer"。节点的定义在账号表的 fill 里；via 用路由器上的叫法（和账号的节点一样，cca 跟着改过名的照现在的）。没有 Team
/// 定中转时是 None：账号表和以前逐字节一样。这是这台设备自己的（同步的摘要照它算）：写上去的是 merge_router 给的
pub fn router_relay(c: &Dict) -> Option<Vec<Dict>> {
    let all = sets();
    (!all.is_empty()).then(|| settle(c, all.iter().map(|s| router_set(c, s)).collect()))
}

/// 一个节点只写在一个 Team 的 via 里（优先的那个，rank），本身就是中转的不写：和 lands 一样分
fn settle(c: &Dict, mut l: Vec<Dict>) -> Vec<Dict> {
    l.sort_by_cached_key(|x| rank(at_of(x, "prefer"), &text(x, "group").unwrap_or_default()));
    let mut out: Vec<String> = l.iter().flat_map(hop_names).map(|n| node_alias(Some(c), &n)).collect();
    for x in &l {
        let via = strs(x, "via");
        let mine: Vec<String> = via.iter().filter(|n| !out.contains(n)).cloned().collect();
        if mine.len() < via.len() {
            x.set("via", str_list(&mine));
        }
        out.extend(mine);
    }
    l
}

/// 账号表里的这一项有哪些中转（名字）
fn hop_names(x: &Dict) -> Vec<String> {
    let nodes = x.list("nodes").map(|n| n.items()).unwrap_or_default();
    nodes.iter().filter_map(|n| text(&n.as_dict()?, "name")).collect()
}

fn router_set(c: &Dict, s: &Set) -> Dict {
    let pick = choice(c, s, Place::Router);
    let used = if pick.name == DIRECT { DIRECT.to_string() } else { s.id_of(&pick.name) };
    let nodes: Vec<V> = s
        .relays
        .iter()
        .map(|r| {
            let got = ips(c, s, Place::Router, &r.name);
            let n = dict! { "name" => r.name.as_str(), "id" => s.id_of(&r.name) };
            if got.at > 0 {
                n.set("ips", str_list(&got.list));
                n.set("ips_at", got.at);
                n.set("ips_by", got.by);
            }
            V::Dict(n)
        })
        .collect();
    let via: Vec<String> = s.via.iter().map(|n| node_alias(Some(c), n)).collect();
    let d =
        dict! { "group" => s.group(), "use" => used, "at" => pick.at, "nodes" => List::from_vec(nodes), "via" => str_list(&via) };
    let first = prefer(c, &s.tid, Place::Router);
    if first > 0 {
        d.set("prefer", first);
    }
    d
}

/// all：全部的 Team（节点换成经别的 Team 的中转时，它在路由器上也不一样了）
fn set_digest(c: &Dict, all: &[Set], s: &Set) -> String {
    let (d, l) = (router_set(c, s), lands(c, Place::Router, all));
    let via = d.list("via").map(|v| v.strs()).unwrap_or_default();
    d.set("via", str_list(via.iter().filter(|n| l.iter().any(|l| l.node == ***n && l.by() == s.tid))));
    sha256_hex(json::dumps(&V::Dict(d), json::LINE))[..16].to_string()
}

/// 同步好了（`py set synced`）：记下各个 Team 的中转在路由器上是什么样，以后改了还没同步的看得出（pending）。返回有没有哪个是才同步上的
pub fn mark_synced(c: &Dict) -> bool {
    let (mut news, all) = (false, sets());
    for s in &all {
        news |= pending(c, &all, s);
        slot(c, &s.tid, Place::Router).set("synced", set_digest(c, &all, s));
    }
    news
}

/// 这个 Team 的中转改过、还没同步到路由器上（要重载、没同意，或者那时连不上它）
pub fn pending(c: &Dict, all: &[Set], s: &Set) -> bool {
    kept(c, &s.tid, Place::Router).str("synced").as_deref() != Some(&set_digest(c, all, s))
}

fn at_of(d: &Dict, k: &str) -> i64 {
    d.get(k).and_then(|a| a.as_int()).unwrap_or(0)
}

fn strs(d: &Dict, k: &str) -> Vec<String> {
    d.list(k).map(|l| l.strs()).unwrap_or_default().iter().map(|s| s.to_string()).collect()
}

/// 路由器回读来的 relay 里像样的几项（各是一份副本：改了不动传进来的）
fn readable(theirs: Option<&V>) -> Vec<Dict> {
    let l = theirs.and_then(|t| t.as_list()).map(|l| l.items()).unwrap_or_default();
    l.iter()
        .filter_map(|x| x.as_dict())
        .filter(|x| {
            x.str("group").is_some_and(|g| crate::re!(r"^CCA-RELAY-[0-9a-f]{6}$").matches(&g))
                && x.str("use").is_some()
                && x.list("via").is_some()
                && x.list("nodes").is_some_and(|n| {
                    n.items().iter().all(|n| n.as_dict().is_some_and(|n| n.str("name").is_some() && n.str("id").is_some()))
                })
        })
        .map(|x| x.copy())
        .collect()
}

/// 路由器上的比这台记着的新的（共用它的别的设备改的）：用哪个中转、优先用谁的、优选 IP，记进这台的 config.json。之后写上去的就是后改的那一份
fn adopt(c: &Dict, sets: &[Set], theirs: &[Dict]) {
    for s in sets {
        let Some(t) = theirs.iter().find(|x| x.str("group").as_deref() == Some(&s.group())) else { continue };
        let used = text(t, "use").unwrap_or_default();
        let name =
            if used == DIRECT { Some(DIRECT) } else { s.relays.iter().find(|r| s.id_of(&r.name) == used).map(|r| r.name.as_str()) };
        if let Some(name) = name.filter(|_| at_of(t, "at") > choice(c, s, Place::Router).at) {
            set_choice(c, &s.tid, Place::Router, name, at_of(t, "at"));
        }
        if at_of(t, "prefer") > prefer(c, &s.tid, Place::Router) {
            set_prefer(c, &s.tid, Place::Router, at_of(t, "prefer"));
        }
        for n in t.list("nodes").map(|l| l.items()).unwrap_or_default().iter().filter_map(|n| n.as_dict()) {
            let Some(r) = s.relays.iter().find(|r| r.cf && n.str("id").as_deref() == Some(&s.id_of(&r.name))) else { continue };
            if at_of(&n, "ips_at") > ips(c, s, Place::Router, &r.name).at {
                let by = if n.str("ips_by").as_deref() == Some("test") { "test" } else { "hand" };
                let got = Ips { list: ip_list(strs(&n, "ips")), at: at_of(&n, "ips_at"), by: by.to_string() };
                set_ips(c, &s.tid, Place::Router, &r.name, &got);
            }
        }
    }
}

/// 共用一个路由器的别的设备：(它的标识, 它的槽位用着的节点)
pub type Device = (String, Vec<String>);

/// 哪些设备各要哪些节点经一个 Team 的中转连
type Wants = BTreeMap<String, Vec<String>>;

/// 路由器上的这一项里别的设备（不是 me）要的。4.0.34 写的没有 "for"：照它们的槽位用着的算
fn wants(t: &Dict, me: &str, devices: &[Device]) -> Wants {
    if let Some(f) = t.dict("for") {
        return f.keys().iter().filter(|id| ***id != *me).map(|id| (id.to_string(), strs(&f, id))).collect();
    }
    let via = strs(t, "via");
    let of = |used: &[String]| via.iter().filter(|n| used.contains(n)).cloned().collect::<Vec<_>>();
    devices.iter().map(|(id, used)| (id.clone(), of(used))).filter(|(_, l)| !l.is_empty()).collect()
}

/// 这一项写上各台设备要的，via 是它们合起来的
fn set_wants(x: &Dict, want: &Wants) {
    let (f, mut via) = (Dict::new(), Vec::<&String>::new());
    for (id, l) in want {
        f.set(id.as_str(), str_list(l));
        l.iter().for_each(|n| {
            if !via.contains(&n) {
                via.push(n)
            }
        });
    }
    x.set("via", str_list(via));
    x.set("for", f);
}

/// 写进账号表的：这台的（me：它的标识；mine：它的账号用着的节点）和路由器上的（theirs）合起来。每一项比 router_relay 多一个 "for"：{设备:
/// [它要经这个 Team 的中转连的节点]}。各台只改自己的，退出了 Team、卸载了的跟着没有；节点归谁每次都照全部的重新算（settle），和谁先同步、以前
/// 怎么分的没关系。没分到节点的 Team 照样写着（via 是空的，路由器上没有它的策略组）：分到的那个走了就轮到它。别的设备要的里和这台有关的记进
/// config.json（lands 照它算）
pub fn merge_router(c: &Dict, theirs: Option<&V>, me: &str, mine: &[String], devices: &[Device]) -> Option<Vec<Dict>> {
    Some(merge_with(c, &sets(), &readable(theirs), me, mine, devices)).filter(|l| !l.is_empty())
}

fn merge_with(c: &Dict, sets: &[Set], theirs: &[Dict], me: &str, mine: &[String], devices: &[Device]) -> Vec<Dict> {
    adopt(c, sets, theirs);
    let group = |x: &Dict| text(x, "group").unwrap_or_default();
    let theirs: Vec<(&Dict, Wants)> =
        theirs.iter().map(|t| (t, wants(t, me, devices))).filter(|(_, want)| !want.is_empty()).collect();
    // 记下来的：别的设备要的里，这台的账号用着的、这台的 Team 也要经中转连的
    let near = |n: &String| mine.contains(n) || sets.iter().any(|s| s.via.iter().any(|v| node_alias(Some(c), v) == *n));
    let (mut out, mut seen): (Vec<Dict>, Vec<V>) = (Vec::new(), Vec::new());
    for s in sets {
        let x = router_set(c, s);
        let own = strs(&x, "via");
        let mut want = theirs.iter().find(|(t, _)| group(t) == s.group()).map(|(_, w)| w.clone()).unwrap_or_default();
        let more: Vec<&String> = want.values().flatten().filter(|n| near(n) && !own.contains(n)).collect();
        if !more.is_empty() {
            seen.push(V::Dict(dict! { "group" => s.group(), "via" => str_list(more) }));
        }
        want.insert(me.to_string(), own);
        set_wants(&x, &want);
        out.push(x);
    }
    for (t, want) in &theirs {
        if out.iter().any(|x| group(x) == group(t)) {
            continue;
        }
        let x = (*t).clone();
        set_wants(&x, want);
        let via: Vec<String> = strs(&x, "via").into_iter().filter(near).collect();
        let hops: Vec<String> = hop_names(&x).iter().map(|n| node_alias(Some(c), n)).filter(near).collect();
        if !via.is_empty() || !hops.is_empty() {
            let d = dict! { "group" => group(&x), "via" => str_list(&via), "nodes" => str_list(&hops) };
            if at_of(&x, "prefer") > 0 {
                d.set("prefer", at_of(&x, "prefer"));
            }
            seen.push(V::Dict(d));
        }
        out.push(x);
    }
    remember(c, if sets.is_empty() { Vec::new() } else { seen });
    settle(c, out)
}

fn remember(c: &Dict, seen: Vec<V>) {
    let r = c.dict("relay").unwrap_or_default();
    if seen.is_empty() {
        r.pop(OTHERS);
    } else {
        r.set(OTHERS, List::from_vec(seen));
    }
    if r.is_empty() {
        c.pop("relay");
    } else {
        c.set("relay", r);
    }
}

/// 卸载这台（me）时路由器上留下的：别的设备要的那几项，节点归谁照它们的重新算
pub fn evict_router(c: &Dict, theirs: Option<&V>, me: &str, devices: &[Device]) -> Option<Vec<Dict>> {
    let mut keep: Vec<Dict> = Vec::new();
    for x in readable(theirs) {
        let want = wants(&x, me, devices);
        if !want.is_empty() {
            set_wants(&x, &want);
            keep.push(x);
        }
    }
    (!keep.is_empty()).then(|| settle(c, keep))
}

/// 放进账号表的样子
pub fn listed(relay: Vec<Dict>) -> V {
    V::from(relay.into_iter().map(V::Dict).collect::<Vec<_>>())
}

/// 中转给人看的名字：网络直连也是一种
pub fn say_name(n: &str) -> &str {
    if n == DIRECT {
        "网络直连"
    } else {
        n
    }
}

/// 路由器的 select 文件里中转的那几行（payload：账号表）：(组, 该选中的成员, 给人看的名字)。没分到节点的 Team 没有组
pub fn router_lines(payload: &Dict) -> Vec<[String; 3]> {
    let relay = payload.list("relay").map(|l| l.items()).unwrap_or_default();
    relay
        .iter()
        .filter_map(|x| x.as_dict())
        .filter(|x| !strs(x, "via").is_empty())
        .filter_map(|x| {
            let (g, u) = (x.str("group")?, x.str("use")?);
            if *u == *DIRECT {
                return Some([g.to_string(), DIRECT.to_string(), say_name(DIRECT).to_string()]);
            }
            let nodes = x.list("nodes").map(|l| l.items()).unwrap_or_default();
            let n = nodes.iter().filter_map(|n| n.as_dict()).find(|n| n.str("id").as_deref() == Some(&*u))?;
            Some([g.to_string(), format!("{g}-{u}"), n.str("name")?.to_string()])
        })
        .collect()
}

// --- Cloudflare：哪些节点像是走它的、连它的哪个域名、从它的地址里挑 IP ---

/// Cloudflare 公布的 IPv4 地址段（cloudflare.com/ips-v4）
const CF_NETS: &[(u32, u32)] = &[
    (ip4(173, 245, 48, 0), 20),
    (ip4(103, 21, 244, 0), 22),
    (ip4(103, 22, 200, 0), 22),
    (ip4(103, 31, 4, 0), 22),
    (ip4(141, 101, 64, 0), 18),
    (ip4(108, 162, 192, 0), 18),
    (ip4(190, 93, 240, 0), 20),
    (ip4(188, 114, 96, 0), 20),
    (ip4(197, 234, 240, 0), 22),
    (ip4(198, 41, 128, 0), 17),
    (ip4(162, 158, 0, 0), 15),
    (ip4(104, 16, 0, 0), 13),
    (ip4(104, 24, 0, 0), 14),
    (ip4(172, 64, 0, 0), 13),
    (ip4(131, 0, 72, 0), 22),
];

const fn ip4(a: u8, b: u8, c: u8, d: u8) -> u32 {
    u32::from_be_bytes([a, b, c, d])
}

/// 这个 IPv4 地址是 Cloudflare 的
pub fn is_cf(s: &str) -> bool {
    match ip_address(s) {
        Ok(p) => match p.ip {
            Ip::V4(a) => {
                let a = u32::from(a);
                CF_NETS.iter().any(|(net, bits)| a >> (32 - bits) == net >> (32 - bits))
            }
            Ip::V6(_) => false,
        },
        Err(_) => false,
    }
}

/// [0, n) 里的一个随机数（n 不大：取 8 个字节求余，偏得看不出来）
fn rnd(n: usize) -> usize {
    let b = urandom(8);
    (u64::from_le_bytes(b.try_into().expect("要了 8 个字节")) % n as u64) as usize
}

/// 从 Cloudflare 的地址里随机挑 n 个 IPv4：每个 /24 最多一个（同一个 /24 走的路一样，多测没用），地址段大的挑中得多
pub fn cf_sample(n: usize) -> Vec<String> {
    let mut nets: Vec<u32> = Vec::new();
    for (net, bits) in CF_NETS {
        nets.extend((0..1u32 << (24 - bits)).map(|i| net + (i << 8)));
    }
    let n = n.min(nets.len());
    (0..n)
        .map(|i| {
            // 洗牌洗前 n 张
            let j = i + rnd(nets.len() - i);
            nets.swap(i, j);
            std::net::Ipv4Addr::from(nets[i] + 1 + rnd(254) as u32).to_string()
        })
        .collect()
}

/// 节点定义里的文字；没有、不是文字、空的是 None
fn text(p: &Dict, k: &str) -> Option<String> {
    p.str(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// ws-opts.headers 里的 Host（大小写都认）
fn ws_host(p: &Dict) -> Option<String> {
    let h = p.dict("ws-opts")?.dict("headers")?;
    let mut it = h.items().into_iter().filter(|(k, _)| k.eq_ignore_ascii_case("host"));
    it.find_map(|(_, v)| v.as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
}

fn sni(p: &Dict) -> Option<String> {
    text(p, "servername").or_else(|| text(p, "sni"))
}

/// 写在 sni 里、TLS 总是开着的两种（别的写 servername，看 tls）
fn sni_only(p: &Dict) -> bool {
    matches!(text(p, "type").as_deref(), Some("trojan" | "anytls"))
}

/// server 写的是域名时是它
fn server_domain(p: &Dict) -> Option<String> {
    text(p, "server").filter(|s| ip_address(s).is_err())
}

/// 走 HTTP 的那几种传输（Cloudflare 只转发它们）
fn over_http(p: &Dict) -> bool {
    matches!(text(p, "network").as_deref(), Some("ws" | "grpc" | "xhttp"))
}

/// 连它时对 Cloudflare 说的域名、端口、有没有 TLS（测速时照着连）
#[derive(Clone, Debug, PartialEq)]
pub struct Front {
    pub host: String,
    pub port: i64,
    pub tls: bool,
}

pub fn front(p: &Dict) -> Option<Front> {
    let host = sni(p).or_else(|| ws_host(p)).or_else(|| server_domain(p))?;
    // 域名要原样放进 curl 的配置：只收域名能有的字
    if !crate::re!(r"^[A-Za-z0-9]([A-Za-z0-9.-]{0,251}[A-Za-z0-9])?$").matches(&host) || ip_address(&host).is_ok() {
        return None;
    }
    let port = p.get("port").and_then(|n| n.as_int().or_else(|| n.as_str().and_then(|s| s.trim().parse().ok())))?;
    let tls = p.truthy("tls") || sni_only(p);
    (0 < port && port < 65536).then_some(Front { host: host.to_ascii_lowercase(), port, tls })
}

/// 这个节点像不像走 Cloudflare 的：走 HTTP 的传输加 TLS、说得出域名，或者服务器就是 Cloudflare 的地址
pub fn looks_cf(p: &Dict) -> bool {
    over_http(p) && (front(p).is_some_and(|f| f.tls) || text(p, "server").is_some_and(|s| is_cf(&s)))
}

/// 中转 p 的一个副本：连的地址换成 ip，别的照旧。原来靠 server 的域名认 TLS、ws 的 Host 的，域名写明（不写的话内核拿 IP 当域名，
/// Cloudflare 不认）。和路由器端 apply.rb 的 at_ip 一样
pub fn at_ip(p: &Dict, name: &str, ip: &str) -> Dict {
    let d = V::Dict(p.clone()).deepcopy().as_dict().expect("深拷贝还是字典");
    d.set("name", name);
    d.set("server", ip);
    let (domain, host, sni) = (server_domain(p), ws_host(p), sni(p));
    if (p.truthy("tls") || sni_only(p)) && sni.is_none() {
        if let Some(h) = host.as_ref().or(domain.as_ref()) {
            d.set(if sni_only(p) { "sni" } else { "servername" }, h);
        }
    }
    if text(p, "network").as_deref() == Some("ws") && host.is_none() {
        if let Some(h) = domain.or(sni) {
            let o = d.dict("ws-opts").unwrap_or_default();
            let hs = o.dict("headers").unwrap_or_default();
            hs.set("Host", h);
            o.set("headers", hs);
            d.set("ws-opts", o);
        }
    }
    d
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::list;

    pub fn cf_node(name: &str) -> Dict {
        dict! { "name" => name, "type" => "vless", "server" => "relay.example.com", "port" => 443, "uuid" => "u", "tls" => true,
        "network" => "ws", "ws-opts" => dict! { "path" => "/p" } }
    }

    fn set(relays: &[(&str, bool)], via: &[&str]) -> Set {
        Set {
            tid: "0a".repeat(16),
            team: "Lab".into(),
            relays: relays.iter().map(|(n, cf)| Relay { name: n.to_string(), cf: *cf }).collect(),
            via: via.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn doc_is_read_loosely() {
        let r = |v: V| doc_relay(&dict! { "relay" => v });
        let got = r(V::Dict(dict! {
            "nodes" => list![dict! { "name" => "HK-A", "kind" => "proxy" }, dict! { "name" => "SG-CF", "kind" => "cf" }, dict! { "name" => "HK-A" },
                             dict! { "name" => "DIRECT" }, dict! { "name" => "direct" }, dict! { "name" => "CCA-1" }, "junk", dict! { "kind" => "cf" }],
            "via" => list!["US-A", "US-A", "HK-A", 7, "US-B"], "later" => 1,
        }))
        .expect("认得的照用");
        assert_eq!(got.0, [Relay { name: "HK-A".into(), cf: false }, Relay { name: "SG-CF".into(), cf: true }]);
        assert_eq!(got.1, ["US-A", "US-B"], "重复的、自己就是中转的去掉");
        for bad in [
            V::None,
            V::from("x"),
            V::Dict(dict! { "nodes" => List::new(), "via" => list!["US-A"] }),
            V::Dict(dict! { "nodes" => list![dict! { "name" => "HK-A" }], "via" => list!["HK-A"] }),
            V::Dict(dict! { "nodes" => list![dict! { "name" => "HK-A" }] }),
        ] {
            assert!(r(bad.clone()).is_none(), "{}", bad.py_repr());
        }
        assert!(doc_relay(&Dict::new()).is_none());
    }

    #[test]
    fn choice_and_ips_per_place() {
        let s = set(&[("HK-A", false), ("SG-CF", true)], &["US-A"]);
        let c = Dict::new();
        assert_eq!(choice(&c, &s, Place::Local), Choice { name: "HK-A".into(), at: 0 }, "没选过：Team 的第一个");
        set_choice(&c, &s.tid, Place::Local, "SG-CF", 100);
        set_choice(&c, &s.tid, Place::Router, DIRECT, 50);
        assert_eq!(choice(&c, &s, Place::Local), Choice { name: "SG-CF".into(), at: 100 });
        assert_eq!(choice(&c, &s, Place::Router).name, DIRECT, "路由器、内置代理各记各的");
        // 选过的不再是中转了：照没选过
        assert_eq!(choice(&c, &set(&[("HK-A", false)], &["US-A"]), Place::Local), Choice { name: "HK-A".into(), at: 0 });

        let l = ip_list(["192.0.2.1", " 192.0.2.2 ", "192.0.2.1", "x", "0.0.0.0", "224.0.0.1", "2001:db8::1"]);
        assert_eq!(l, ["192.0.2.1", "192.0.2.2", "2001:db8::1"]);
        assert_eq!(ip_list((0..20).map(|i| format!("192.0.2.{i}"))).len(), IPS_MAX);
        set_ips(&c, &s.tid, Place::Router, "SG-CF", &Ips { list: l.clone(), at: 9, by: "test".into() });
        assert_eq!(ips(&c, &s, Place::Router, "SG-CF"), Ips { list: l, at: 9, by: "test".into() });
        assert_eq!(ips(&c, &s, Place::Local, "SG-CF"), Ips::default());
        set_ips(&c, &s.tid, Place::Router, "HK-A", &Ips { list: vec!["192.0.2.9".into()], at: 9, by: "hand".into() });
        assert_eq!(ips(&c, &s, Place::Router, "HK-A"), Ips::default(), "不是 Cloudflare 的中转没有优选 IP");

        // 同步到路由器上的是什么样：改了选的、优选 IP 就是还没同步；内置代理的不算
        let one = std::slice::from_ref(&s);
        assert!(pending(&c, one, &s), "没同步过");
        slot(&c, &s.tid, Place::Router).set("synced", set_digest(&c, one, &s));
        assert!(!pending(&c, one, &s));
        set_choice(&c, &s.tid, Place::Local, "HK-A", 101);
        assert!(!pending(&c, one, &s), "内置代理的各记各的");
        set_choice(&c, &s.tid, Place::Router, "SG-CF", 51);
        assert!(pending(&c, one, &s));
        slot(&c, &s.tid, Place::Router).set("synced", set_digest(&c, one, &s));
        set_ips(&c, &s.tid, Place::Router, "SG-CF", &Ips { list: vec!["192.0.2.8".into()], at: 10, by: "hand".into() });
        assert!(pending(&c, one, &s));

        assert!(!forget_gone(&c, std::slice::from_ref(&s.tid)), "还在的 Team 留着");
        assert!(forget_gone(&c, &[]) && !c.has("relay"), "退出了的去掉");
    }

    #[test]
    fn group_names() {
        let s = set(&[("HK-A", false)], &["US-A"]);
        assert!(crate::re!(r"^CCA-RELAY-[0-9a-f]{6}$").matches(&s.group()));
        assert!(crate::re!(r"^CCA-RELAY-[0-9a-f]{6}-[0-9a-f]{6}$").matches(&s.member("香港 A")));
        assert_ne!(s.member("HK-A"), s.member("HK-B"));
    }

    #[test]
    fn cloudflare_addresses() {
        for (ip, want) in [
            ("104.16.0.1", true),
            ("104.23.255.255", true),
            ("104.27.1.1", true),
            ("104.28.0.0", false),
            ("172.64.0.1", true),
            ("172.71.255.1", true),
            ("172.72.0.1", false),
            ("162.159.1.1", true),
            ("192.0.2.1", false),
            ("2606:4700::1", false),
            ("relay.example.com", false),
        ] {
            assert_eq!(is_cf(ip), want, "{ip}");
        }
        let got = cf_sample(200);
        assert_eq!(got.len(), 200);
        assert!(got.iter().all(|ip| is_cf(ip) && !ip.ends_with(".0") && !ip.ends_with(".255")), "{got:?}");
        let mut nets: Vec<&str> = got.iter().map(|ip| ip.rsplit_once('.').unwrap().0).collect();
        nets.sort();
        nets.dedup();
        assert_eq!(nets.len(), 200, "一个 /24 最多一个");
        assert_eq!(cf_sample(99_999).len(), 5956, "全部的 /24 就这么多");
    }

    #[test]
    fn cloudflare_nodes() {
        let p = cf_node("SG-CF");
        assert_eq!(front(&p), Some(Front { host: "relay.example.com".into(), port: 443, tls: true }));
        assert!(looks_cf(&p));
        let d = at_ip(&p, "X", "192.0.2.1");
        assert_eq!((d.str("server").as_deref(), d.str("servername").as_deref()), (Some("192.0.2.1"), Some("relay.example.com")));
        assert_eq!(ws_host(&d).as_deref(), Some("relay.example.com"));
        assert_eq!(d.dict("ws-opts").unwrap().str("path").as_deref(), Some("/p"));
        assert!(ws_host(&p).is_none() && p.str("server").as_deref() == Some("relay.example.com"), "原来的不动");

        // 写明了的照旧；server 已经是 IP 的也说得出域名
        let q = cf_node("SG-CF");
        q.set("server", "192.0.2.7");
        assert!(front(&q).is_none() && !looks_cf(&q), "说不出域名的当不了");
        q.set("servername", "Front.Example.com");
        q.set("ws-opts", dict! { "headers" => dict! { "host" => "ws.example.com" } });
        assert_eq!(front(&q).unwrap().host, "front.example.com");
        let d = at_ip(&q, "X", "192.0.2.1");
        assert_eq!((d.str("servername").as_deref(), ws_host(&d).as_deref()), (Some("Front.Example.com"), Some("ws.example.com")));
        // TLS 的域名写明了、ws 的 Host 没写：内核本来拿 server 当 Host，照旧是它
        let w = cf_node("W");
        w.set("servername", "front.example.com");
        assert_eq!(ws_host(&at_ip(&w, "X", "192.0.2.1")).as_deref(), Some("relay.example.com"));

        // trojan 认 sni；grpc 没有 ws-opts
        let t = dict! { "name" => "T", "type" => "trojan", "server" => "t.example.com", "port" => "8443", "password" => "x", "network" => "grpc" };
        assert_eq!(front(&t), Some(Front { host: "t.example.com".into(), port: 8443, tls: true }));
        let d = at_ip(&t, "X", "192.0.2.1");
        assert_eq!(d.str("sni").as_deref(), Some("t.example.com"));
        assert!(!d.has("ws-opts") && !d.has("servername"));

        // 直接走 TCP 的、没有 TLS 又不是 Cloudflare 的地址的不像
        assert!(!looks_cf(&dict! { "type" => "vless", "server" => "a.example.com", "port" => 443, "tls" => true }));
        let plain = cf_node("P");
        plain.set("tls", false);
        assert!(!looks_cf(&plain));
        let bad = cf_node("B");
        bad.set("server", "a b\"c.example.com");
        assert!(front(&bad).is_none());
    }

    /// 4.0.34 写在路由器上的（没有 "for"）
    fn theirs(s: &Set, via: &[&str]) -> V {
        let x = router_set(&Dict::new(), s);
        x.set("via", str_list(via));
        V::from(vec![V::Dict(x)])
    }

    /// 4.0.34 写的：别的设备的槽位用着里面的节点才留；样子不对的不管
    #[test]
    fn written_by_an_older_cca() {
        let s = set(&[("HK-A", false)], &["US-A"]);
        let (t, c) = (theirs(&s, &["US-A", "US-B"]), Dict::new());
        let dev = |n: &str| [("dev2".to_string(), vec![n.to_string()])];
        let via = |x: Option<Vec<Dict>>| x.map(|l| l.iter().map(|x| strs(x, "via")).collect::<Vec<_>>());
        assert_eq!(via(merge_router(&c, Some(&t), "dev1", &["US-A".into()], &dev("US-A"))), Some(vec![vec!["US-A".to_string()]]));
        assert_eq!(via(merge_router(&c, Some(&t), "dev1", &["US-A".into()], &dev("US-C"))), None);
        assert_eq!(via(merge_router(&c, Some(&t), "dev1", &["US-A".into()], &[])), None, "只有这台了");
        assert_eq!(via(evict_router(&c, Some(&t), "dev1", &dev("US-B"))), Some(vec![vec!["US-B".to_string()]]));
        assert_eq!(via(evict_router(&c, Some(&t), "dev1", &[])), None);
        let junk = V::from(vec![
            V::from("x"),
            V::Dict(dict! { "group" => "CCA-1", "use" => "x", "via" => list!["US-A"], "nodes" => List::new() }),
        ]);
        assert_eq!(via(merge_router(&c, Some(&junk), "dev1", &["US-A".into()], &dev("US-A"))), None);
        assert!(!c.has("relay"), "这台没在定了中转的 Team 里：什么都不记");
        let lines = |x: Option<Vec<Dict>>| router_lines(&dict! { "relay" => listed(x.unwrap()) });
        assert_eq!(lines(evict_router(&c, Some(&t), "dev1", &dev("US-A"))), [[s.group(), s.member("HK-A"), "HK-A".into()]]);
    }

    /// 可重复的随机数（xorshift）：哪一轮错了，照那个种子再来一次是一样的
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }

        fn some(&mut self, l: &[String]) -> Vec<String> {
            l.iter().filter(|_| self.below(2) == 0).cloned().collect()
        }
    }

    struct Dev {
        id: String,
        c: Dict,
        sets: Vec<Set>,
        /// 账号（几台设备的可以是同一个）和它的节点
        accounts: Vec<(usize, String)>,
    }

    impl Dev {
        fn nodes(&self) -> Vec<String> {
            self.accounts.iter().map(|a| a.1.clone()).collect()
        }
    }

    /// 路由器上的：中转那几项、槽位（账号, 哪台设备的, 节点）
    #[derive(Default)]
    struct Shared {
        relay: Vec<Dict>,
        slots: Vec<(usize, String, String)>,
    }

    impl Shared {
        /// me 以外的设备：和 router_merge 一样，只看得到有自己的槽位的
        fn devices(&self, me: &str) -> Vec<Device> {
            let mut out: Vec<Device> = Vec::new();
            for (_, id, node) in self.slots.iter().filter(|s| s.1 != me) {
                match out.iter_mut().find(|d| d.0 == *id) {
                    Some(d) => d.1.push(node.clone()),
                    None => out.push((id.clone(), vec![node.clone()])),
                }
            }
            out
        }

        /// 一台设备同步一次：共用的账号留在先同步的那台名下
        fn sync(&mut self, d: &Dev) {
            let theirs = readable(Some(&listed(self.relay.clone())));
            self.relay = merge_with(&d.c, &d.sets, &theirs, &d.id, &d.nodes(), &self.devices(&d.id));
            self.slots.retain(|s| s.1 != d.id);
            for (a, n) in &d.accounts {
                if !self.slots.iter().any(|s| s.0 == *a) {
                    self.slots.push((*a, d.id.clone(), n.clone()));
                }
            }
        }

        fn text(&self) -> String {
            json::dumps(&listed(self.relay.clone()), json::LINE)
        }

        /// 节点在路由器上经哪个组连
        fn by(&self, node: &str) -> Option<String> {
            let hit: Vec<&Dict> = self.relay.iter().filter(|x| strs(x, "via").iter().any(|n| n == node)).collect();
            assert!(hit.len() < 2, "一个节点只能经一个 Team 的中转：{node} {}", self.text());
            hit.first().and_then(|x| text(x, "group"))
        }
    }

    /// 哪些 Team 要这个节点经自己的中转连、各是什么时候选的优先，该经的那个在最前：照规矩另算一遍（哪台设备的 Team 要的都算；后选的优先，没选过
    /// 的照组名；本身是中转的不经中转）
    fn want_by(devs: &[Dev], node: &str) -> Vec<(i64, String)> {
        let all = || devs.iter().flat_map(|d| d.sets.iter().map(move |s| (d, s)));
        if all().any(|(_, s)| s.has(node)) {
            return Vec::new();
        }
        let first =
            |g: &str| all().filter(|(_, s)| s.group() == g).map(|(d, s)| prefer(&d.c, &s.tid, Place::Router)).max().unwrap_or(0);
        let mut l: Vec<(i64, String)> =
            all().filter(|(_, s)| s.via.iter().any(|n| n == node)).map(|(_, s)| (-first(&s.group()), s.group())).collect();
        l.sort();
        l.dedup();
        l
    }

    /// 几台设备共用一个路由器，账号、Team、选的都随便：都同步过一遍以后，谁再同步都不变（变一次就要重载一次），每个节点经该经的那个 Team 的
    /// 中转连，各台自己看到的和路由器上的一样；一台卸载了，留下的和它没来过一样
    #[test]
    fn devices_sharing_a_router_agree() {
        let nodes: Vec<String> = ["US-A", "US-B", "US-C", "US-D"].map(String::from).to_vec();
        let team = |t: usize, via: Vec<String>| Set {
            tid: format!("{t}").repeat(32),
            team: format!("Lab{t}"),
            relays: ["HK-A", ["US-D", "HK-B", "HK-C"][t]].map(|n| Relay { name: n.into(), cf: t == 1 }).to_vec(),
            via,
        };
        let (mut moved, mut asked) = (0, 0);
        for seed in 1..=600u64 {
            let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let mut devs: Vec<Dev> = (0..2 + r.below(2))
                .map(|i| Dev { id: format!("dev{i}"), c: Dict::new(), sets: Vec::new(), accounts: Vec::new() })
                .collect();
            let mut on = Shared::default();
            for step in 0..24 {
                let i = r.below(devs.len());
                let d = &mut devs[i];
                match r.below(6) {
                    0 => d.accounts = (0..r.below(3)).map(|_| (r.below(4), nodes[r.below(4)].clone())).collect(),
                    1 => {
                        d.sets = (0..3).filter_map(|t| Some(team(t, r.some(&nodes))).filter(|s| !s.via.is_empty())).collect();
                        d.sets.retain(|_| r.below(3) > 0);
                    }
                    2 if !d.sets.is_empty() => {
                        let s = d.sets[r.below(d.sets.len())].clone();
                        set_prefer(&d.c, &s.tid, Place::Router, top_prefer(&d.c, Place::Router, &d.sets, &s.tid).max(step / 4) + 1);
                        set_choice(&d.c, &s.tid, Place::Router, &s.relays[r.below(2)].name, step);
                    }
                    3 if r.below(4) == 0 => on.relay.iter().for_each(|x| drop(x.pop("for"))), // 4.0.34 同步过
                    _ => on.sync(d),
                }
            }
            let round = |r: &mut Rng| {
                let mut l: Vec<usize> = (0..devs.len()).collect();
                (1..l.len()).rev().for_each(|i| l.swap(i, r.below(i + 1)));
                l
            };
            round(&mut r).into_iter().for_each(|i| on.sync(&devs[i]));
            let settled = on.text();
            for i in round(&mut r) {
                on.sync(&devs[i]);
                assert_eq!(on.text(), settled, "种子 {seed}：{} 再同步一次就变了", devs[i].id);
            }
            for n in &nodes {
                assert_eq!(on.by(n).as_ref(), want_by(&devs, n).first().map(|x| &x.1), "种子 {seed}：{n} {settled}");
            }
            for d in &devs {
                let l = lands(&d.c, Place::Router, &d.sets);
                for n in nodes.iter().filter(|_| !d.sets.is_empty()) {
                    let own = d.sets.iter().filter(|s| s.via.contains(n)).count();
                    if own == 0 && !d.nodes().contains(n) {
                        continue; // 和这台没关系的：不记
                    }
                    let see = l.iter().find(|l| l.node == *n);
                    let by = see.map(|l| if outside(l.by()) { l.by().to_string() } else { group_of(l.by()) });
                    assert_eq!(by, on.by(n), "种子 {seed}：{} 看 {n} {settled}", d.id);
                    moved += (by.is_some() && own == 0) as usize;
                    // 先问：这台所在的几个 Team 都要它（哪怕其中一个只是别的设备要），都没选过
                    let l = want_by(&devs, n);
                    let ask =
                        l.iter().filter(|x| d.sets.iter().any(|s| s.group() == x.1)).count() > 1 && l.iter().all(|x| x.0 == 0);
                    asked += ask as usize;
                    assert_eq!(see.is_some_and(|l| l.open()), ask, "种子 {seed}：{} 要不要问 {n} {settled}", d.id);
                }
            }
            let gone = devs.remove(r.below(devs.len()));
            on.relay = evict_router(&gone.c, Some(&listed(on.relay.clone())), &gone.id, &on.devices(&gone.id)).unwrap_or_default();
            on.slots.retain(|s| s.1 != gone.id);
            for n in &nodes {
                assert_eq!(
                    on.by(n).as_ref(),
                    want_by(&devs, n).first().map(|x| &x.1),
                    "种子 {seed}：{} 卸载以后 {n} {}",
                    gone.id,
                    on.text()
                );
            }
        }
        assert!(moved > 50 && asked > 50, "该碰上的没怎么碰上：别的设备的 Team 要这台的节点经中转 {moved}，要先问的 {asked}");
    }
}
