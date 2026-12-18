//! 代理中转的模型（docs/dev/relay.md）。Team 的节点里有些从这里直接连不上：要先连到一个「中转」，经它再到账号的节点（出口还是账号的
//! 节点）。中转有三种：Team 的另一个节点、Team 里走 Cloudflare 的节点（连它的优选 IP）、网络直连（现在的网络本来就连得到账号的节点）。
//!
//! - Team 定的（配置里的 `relay`，管理员 `cca team relay`）：哪些节点当中转、账号走的节点里哪些要经中转连
//! - 这台设备选的（config.json 的 `relay`，`cca relay`）：用哪个中转、Cloudflare 的中转连哪些优选 IP。内置代理和路由器各记各的：两边从不同的
//!   网络连出去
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

// --- 这台设备选的：config.json 的 relay = {Team: {"local" | "router": {"use", "at", "ips": {节点: {"list", "at", "by"}}}}}，
// router 另有 synced（上次同步到路由器上的是什么样：mark_synced）---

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

/// 退出了的 Team 记着的去掉（还在的、一时读不出配置的留着）。返回改了没有
pub fn forget_gone(c: &Dict, here: &[String]) -> bool {
    let Some(r) = c.dict("relay") else { return false };
    let gone: Vec<_> = r.keys().into_iter().filter(|t| !here.iter().any(|h| **h == **t)).collect();
    for t in &gone {
        r.pop(t);
    }
    if r.is_empty() {
        c.pop("relay");
    }
    !gone.is_empty()
}

// --- 路由器：账号表（accounts.yaml）里的 relay，几台设备共用一个路由器时的合并 ---

/// 账号表的 relay：一个 Team 一项 {"group", "use": 中转的代号 | DIRECT, "at", "nodes": [{"name", "id", "ips", "ips_at"}], "via": [节点…]}。
/// 节点的定义在账号表的 fill 里；via 用路由器上的叫法（和账号的节点一样，cca 跟着改过名的照现在的）。没有 Team 定中转时是 None：
/// 账号表和以前逐字节一样
pub fn router_relay(c: &Dict) -> Option<Vec<Dict>> {
    let all = sets();
    (!all.is_empty()).then(|| all.iter().map(|s| router_set(c, s)).collect())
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
    dict! { "group" => s.group(), "use" => used, "at" => pick.at, "nodes" => List::from_vec(nodes), "via" => str_list(&via) }
}

fn set_digest(c: &Dict, s: &Set) -> String {
    sha256_hex(json::dumps(&V::Dict(router_set(c, s)), json::LINE))[..16].to_string()
}

/// 同步好了（`py set synced`）：记下各个 Team 的中转在路由器上是什么样，以后改了还没同步的看得出（pending）。返回有没有哪个是才同步上的
pub fn mark_synced(c: &Dict) -> bool {
    let mut news = false;
    for s in sets() {
        news |= pending(c, &s);
        slot(c, &s.tid, Place::Router).set("synced", set_digest(c, &s));
    }
    news
}

/// 这个 Team 的中转改过、还没同步到路由器上（要重载、没同意，或者那时连不上它）
pub fn pending(c: &Dict, s: &Set) -> bool {
    kept(c, &s.tid, Place::Router).str("synced").as_deref() != Some(&set_digest(c, s))
}

fn at_of(d: &Dict, k: &str) -> i64 {
    d.get(k).and_then(|a| a.as_int()).unwrap_or(0)
}

/// 路由器回读来的 relay 里像样的几项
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
        .collect()
}

/// 别的设备的槽位用着这一项里的节点：留着它
fn needed(x: &Dict, others: &[String]) -> bool {
    x.list("via").is_some_and(|v| v.strs().iter().any(|n| others.iter().any(|o| **o == **n)))
}

/// 几台设备共用一个路由器：这台的（mine）和路由器上的（theirs）合起来。同一个 Team 的：选的、各个中转的优选 IP 都照后改的那一份，
/// 别的设备改的也记进这台的 config.json（c）；要经中转的节点加上别的设备的槽位正用着的（others）。这台没有的 Team：别的设备用着它的节点
/// 就原样留着
pub fn merge_router(c: &Dict, mine: Option<Vec<Dict>>, theirs: Option<&V>, others: &[String]) -> Option<Vec<Dict>> {
    let theirs = readable(theirs);
    let mut out = mine.unwrap_or_default();
    for s in sets() {
        let group = s.group();
        let (Some(m), Some(t)) = (
            out.iter().find(|x| x.str("group").as_deref() == Some(&group)),
            theirs.iter().find(|x| x.str("group").as_deref() == Some(&group)),
        ) else {
            continue;
        };
        let used = t.str("use").unwrap_or_else(|| "".into());
        let name = if *used == *DIRECT {
            Some(DIRECT)
        } else {
            s.relays.iter().find(|r| s.id_of(&r.name) == *used).map(|r| r.name.as_str())
        };
        if let Some(name) = name.filter(|_| at_of(t, "at") > at_of(m, "at")) {
            m.set("use", used);
            m.set("at", at_of(t, "at"));
            set_choice(c, &s.tid, Place::Router, name, at_of(t, "at"));
        }
        let tn: Vec<Dict> = t.list("nodes").map(|l| l.items()).unwrap_or_default().iter().filter_map(|n| n.as_dict()).collect();
        for n in m.list("nodes").map(|l| l.items()).unwrap_or_default().iter().filter_map(|n| n.as_dict()) {
            let Some(x) = tn.iter().find(|x| x.str("id") == n.str("id")) else { continue };
            let cf = s.relays.iter().any(|r| r.cf && n.str("name").as_deref() == Some(&r.name));
            if cf && at_of(x, "ips_at") > at_of(&n, "ips_at") {
                let got = Ips {
                    list: ip_list(x.list("ips").map(|l| l.strs()).unwrap_or_default()),
                    at: at_of(x, "ips_at"),
                    by: if x.str("ips_by").as_deref() == Some("test") { "test" } else { "hand" }.to_string(),
                };
                n.set("ips", str_list(&got.list));
                n.set("ips_at", got.at);
                n.set("ips_by", got.by.as_str());
                set_ips(c, &s.tid, Place::Router, &n.at("name").py_str(), &got);
            }
        }
        let via = m.list("via").unwrap_or_default();
        for n in t.list("via").map(|l| l.strs()).unwrap_or_default() {
            if !via.has_str(&n) && others.iter().any(|o| **o == *n) {
                via.push(&*n);
            }
        }
        m.set("via", via);
    }
    for t in theirs {
        if !out.iter().any(|x| x.str("group") == t.str("group")) && needed(&t, others) {
            out.push(t);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// 卸载这台时路由器上留下的：别的设备的槽位用着它的节点的那几项
pub fn evict_router(theirs: Option<&V>, others: &[String]) -> Option<Vec<Dict>> {
    let keep: Vec<Dict> = readable(theirs).into_iter().filter(|x| needed(x, others)).collect();
    (!keep.is_empty()).then_some(keep)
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

/// 路由器的 select 文件里中转的那几行（payload：账号表）：(组, 该选中的成员, 给人看的名字)
pub fn router_lines(payload: &Dict) -> Vec<[String; 3]> {
    let relay = payload.list("relay").map(|l| l.items()).unwrap_or_default();
    relay
        .iter()
        .filter_map(|x| x.as_dict())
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
        assert!(pending(&c, &s), "没同步过");
        slot(&c, &s.tid, Place::Router).set("synced", set_digest(&c, &s));
        assert!(!pending(&c, &s));
        set_choice(&c, &s.tid, Place::Local, "HK-A", 101);
        assert!(!pending(&c, &s), "内置代理的各记各的");
        set_choice(&c, &s.tid, Place::Router, "SG-CF", 51);
        assert!(pending(&c, &s));
        slot(&c, &s.tid, Place::Router).set("synced", set_digest(&c, &s));
        set_ips(&c, &s.tid, Place::Router, "SG-CF", &Ips { list: vec!["192.0.2.8".into()], at: 10, by: "hand".into() });
        assert!(pending(&c, &s));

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

    fn theirs(s: &Set, used: &str, at: i64, ips: &[&str], ips_at: i64, via: &[&str]) -> V {
        let nodes: Vec<V> = s
            .relays
            .iter()
            .map(|r| {
                let n = dict! { "name" => r.name.as_str(), "id" => s.id_of(&r.name) };
                if r.cf && ips_at > 0 {
                    n.set("ips", str_list(ips));
                    n.set("ips_at", ips_at);
                    n.set("ips_by", "test");
                }
                V::Dict(n)
            })
            .collect();
        let one =
            dict! { "group" => s.group(), "use" => used, "at" => at, "nodes" => List::from_vec(nodes), "via" => str_list(via) };
        V::from(vec![V::Dict(one)])
    }

    /// 别的 Team 的（这台没加入）：别的设备用着才留；样子不对的不管
    #[test]
    fn other_teams_are_kept_while_used() {
        let s = set(&[("HK-A", false)], &["US-A"]);
        let t = theirs(&s, &s.id_of("HK-A"), 5, &[], 0, &["US-A"]);
        let c = Dict::new();
        let one = |x: Option<Vec<Dict>>| x.map(|l| l.len()).unwrap_or(0);
        assert_eq!(one(merge_router(&c, None, Some(&t), &["US-A".into()])), 1);
        assert_eq!(one(merge_router(&c, None, Some(&t), &["US-B".into()])), 0);
        assert_eq!(one(evict_router(Some(&t), &["US-A".into()])), 1);
        assert_eq!(one(evict_router(Some(&t), &[])), 0);
        let junk = V::from(vec![
            V::from("x"),
            V::Dict(dict! { "group" => "CCA-1", "use" => "x", "via" => list!["US-A"], "nodes" => List::new() }),
        ]);
        assert_eq!(one(merge_router(&c, None, Some(&junk), &["US-A".into()])), 0);
        assert!(!c.has("relay"));
        let lines = router_lines(&dict! { "relay" => listed(evict_router(Some(&t), &["US-A".into()]).unwrap()) });
        assert_eq!(lines, [[s.group(), s.member("HK-A"), "HK-A".into()]]);
    }
}
