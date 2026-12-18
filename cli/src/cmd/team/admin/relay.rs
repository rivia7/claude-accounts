//! Team 的代理中转（`cca team relay`，docs/dev/relay.md）：管理员定哪些节点当中转、账号走的节点里哪些要经中转连。存在 admin.json 的 config.relay
//! （`{"nodes": [{"name", "kind": "proxy" | "cf"}], "via": [节点…]}`，第一个中转是没选过时用的；没有 via 是这个 Team 的节点除了中转、自己写了
//! dialer-proxy 的都要），给每台设备的配置带上它用得着的（`device_relay`）。用哪个中转、Cloudflare 的优选 IP 是每台设备自己选的（cca relay）。

use super::nodes::{named, proxies, publish_now};
use super::{admin_of, admin_save, fail};
use crate::cmd::arity;
use crate::core::relay::{looks_cf, node_name_ok, read_nodes, Relay, Set, RELAY_MAX};
use crate::core::team::Team;
use crate::py::obj::{str_list, Dict, List, V};
use crate::py::{json, R};
use crate::{dict, out};
use std::collections::BTreeSet;

const USAGE: &str = "用法: cca team relay Team [ls] | add 节点 [--cf|--proxy] | rm 节点 | first 节点 | via all|节点…";
/// 走 UDP（QUIC）的协议：经中转要中转也转发 UDP
const UDP_TYPES: &[&str] = &["hysteria", "hysteria2", "tuic", "wireguard", "masque"];

/// 这个 Team 定的中转（config.relay）。没有中转时是空的
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct TeamRelay {
    pub nodes: Vec<Relay>,
    /// 要经中转的节点；None 是全部
    pub via: Option<Vec<String>>,
}

impl TeamRelay {
    pub fn of(config: &Dict) -> TeamRelay {
        let Some(r) = config.dict("relay") else { return TeamRelay::default() };
        let nodes = read_nodes(&r);
        if nodes.is_empty() {
            return TeamRelay::default();
        }
        TeamRelay { nodes, via: r.list("via").map(|l| l.strs().iter().map(|s| s.to_string()).collect()) }
    }

    /// 写进 config（一个中转都没有时去掉这一项：和没设过一样）
    pub fn put(&self, config: &Dict) {
        if self.nodes.is_empty() {
            config.pop("relay");
            return;
        }
        let r = dict! { "nodes" => nodes_v(&self.nodes) };
        if let Some(v) = &self.via {
            r.set("via", str_list(v));
        }
        config.set("relay", r);
    }

    pub fn has(&self, name: &str) -> bool {
        self.nodes.iter().any(|r| r.name == name)
    }

    /// 能当要经中转的节点：不是中转，自己没写 dialer-proxy
    pub fn can_land(&self, p: &Dict) -> bool {
        p.str("name").is_some_and(|n| !self.has(&n)) && p.get("dialer-proxy").is_none_or(|d| d.is_none())
    }

    /// 给人看的：有哪些中转、哪些节点经它连（列导入会改什么时用）
    pub fn say(&self) -> String {
        if self.nodes.is_empty() {
            return "没有".into();
        }
        let names: Vec<String> =
            self.nodes.iter().map(|r| if r.cf { format!("{}（走 Cloudflare）", r.name) } else { r.name.clone() }).collect();
        let via = match &self.via {
            None => "别的节点都经中转连".to_string(),
            Some(v) if v.is_empty() => "没有节点经它连".to_string(),
            Some(v) => format!("经中转连的是 {}", v.join("、")),
        };
        format!("{}；{via}", names.join("、"))
    }

    /// 这个 Team 的节点 px 里要经中转的，照节点的先后
    pub fn land(&self, px: &[Dict]) -> Vec<String> {
        if self.nodes.is_empty() {
            return Vec::new();
        }
        px.iter()
            .filter(|p| self.can_land(p))
            .filter_map(|p| p.str("name").map(|n| n.to_string()))
            .filter(|n| self.via.as_ref().is_none_or(|v| v.contains(n)))
            .collect()
    }
}

fn name_taken(n: &str) -> String {
    format!("中转不能叫「{n}」：cca relay 里它说的是网络直连（先给这个节点改个名字）")
}

fn nodes_v(l: &[Relay]) -> List {
    List::from_vec(
        l.iter().map(|r| V::Dict(dict! { "name" => r.name.as_str(), "kind" => if r.cf { "cf" } else { "proxy" } })).collect(),
    )
}

/// 导出的文件里的 relay（version 4：和 config.relay 一个样子）→ 中转；不对的地方一处一句（悄悄丢掉的话，写的改动就没了）。nodes：文件里节点的定义
pub(super) fn relay_in_file(v: &V, nodes: &V, errs: &mut Vec<String>) -> TeamRelay {
    const SHAPE: &str =
        "relay 应该是 {\"nodes\": [{\"name\": 节点, \"kind\": \"proxy\" 或者 \"cf\"}…], \"via\": [要经中转的节点…]}（不用中转就不写）";
    let Some(r) = v.as_dict() else {
        errs.push(SHAPE.into());
        return TeamRelay::default();
    };
    let before = errs.len();
    for k in r.keys().iter().filter(|k| !["nodes", "via"].contains(&&***k)) {
        errs.push(format!("relay 里不认得「{k}」（能写的是 nodes、via）"));
    }
    let strs = |l: &List| l.items().iter().all(|x| x.as_str().is_some_and(|s| !s.is_empty()));
    match r.get("nodes") {
        Some(V::List(l)) if !l.is_empty() => {
            let mut seen: Vec<String> = Vec::new();
            for x in l.items() {
                let Some(x) = x.as_dict() else {
                    errs.push(format!(
                        "relay.nodes 里的 {} 应该是 {{\"name\": 节点, \"kind\": \"proxy\" 或者 \"cf\"}}",
                        x.py_repr()
                    ));
                    continue;
                };
                let name = x.str("name").map(|s| s.to_string()).unwrap_or_default();
                if name.is_empty() {
                    errs.push("relay.nodes 里有一项没写节点的名字（name）".into());
                } else if seen.contains(&name) {
                    errs.push(format!("relay.nodes 里「{name}」写了两次"));
                } else if !node_name_ok(&V::from(name.as_str())) {
                    errs.push(name_taken(&name));
                }
                if !matches!(x.str("kind").as_deref(), None | Some("proxy" | "cf"))
                    || x.get("kind").is_some_and(|k| k.as_str().is_none())
                {
                    errs.push(format!("中转「{name}」的 kind 应该是 proxy（普通节点）或者 cf（走 Cloudflare）"));
                }
                for k in x.keys().iter().filter(|k| !["name", "kind"].contains(&&***k)) {
                    errs.push(format!("中转「{name}」里不认得「{k}」（能写的是 name、kind）"));
                }
                seen.push(name);
            }
            if seen.len() > RELAY_MAX {
                errs.push(format!("最多 {RELAY_MAX} 个中转（写了 {} 个）", seen.len()));
            }
        }
        _ => errs.push(SHAPE.into()),
    }
    match r.get("via") {
        None => {}
        Some(V::List(l)) if strs(&l) => {}
        Some(_) => errs.push("relay.via 应该是节点名字的列表（不写就是除了中转都经中转连）".into()),
    }
    if errs.len() > before {
        return TeamRelay::default();
    }
    let config = dict! { "nodes" => nodes.clone(), "relay" => r };
    errs.extend(relay_problems(&config));
    TeamRelay::of(&config)
}

/// 给一台设备的配置里的 relay：used 是它用得着的节点（账号走的、安装客户端用的），里面有要经中转的才有这一项；中转的节点也加进 used
/// （定义跟着带上）。都不用经中转时是 None：配置和以前一样，不用重新发布
pub(super) fn device_relay(config: &Dict, used: &mut BTreeSet<String>) -> Option<Dict> {
    let t = TeamRelay::of(config);
    let px = defs(config);
    let mut need = used.clone();
    super::with_dialers(&px, &mut need);
    let via: Vec<String> = t.land(&px).into_iter().filter(|n| need.contains(n)).collect();
    let relays: Vec<Relay> = t
        .nodes
        .into_iter()
        .filter(|r| named(&px, &r.name).is_some_and(|p| p.get("dialer-proxy").is_none_or(|d| d.is_none())))
        .collect();
    if via.is_empty() || relays.is_empty() {
        return None;
    }
    used.extend(relays.iter().map(|r| r.name.clone()));
    Some(dict! { "nodes" => nodes_v(&relays), "via" => str_list(&via) })
}

/// 这个 Team 的节点里要经中转的全都算上（不看哪台设备用得着）：实测节点时用。没有要经中转的是 None
pub(super) fn whole(t: &Team, a: &Dict) -> Option<Set> {
    let config = a.dict("config").unwrap_or_default();
    let r = TeamRelay::of(&config);
    let via = r.land(&defs(&config));
    (!via.is_empty()).then(|| Set { tid: t.id.clone(), team: t.name.clone(), relays: r.nodes, via })
}

fn defs(config: &Dict) -> Vec<Dict> {
    let px = config.dict("nodes").and_then(|n| n.list("proxies")).map(|l| l.items()).unwrap_or_default();
    px.iter().filter_map(|p| p.as_dict()).collect()
}

/// 整份配置里的中转哪里不对（导入的、要存的都查）：中转是 Team 的节点、自己不经别的节点连
pub(super) fn relay_problems(config: &Dict) -> Vec<String> {
    let (t, px) = (TeamRelay::of(config), defs(config));
    let mut out = Vec::new();
    for r in &t.nodes {
        match named(&px, &r.name) {
            None => out.push(format!("中转「{}」不是 nodes 里定义的节点", r.name)),
            Some(p) if p.get("dialer-proxy").is_some_and(|d| !d.is_none()) => {
                out.push(format!("中转「{}」自己还要经别的节点连（dialer-proxy）：中转要能直接连上", r.name))
            }
            _ => {}
        }
    }
    for n in t.via.iter().flatten() {
        if t.has(n) {
            out.push(format!("「{n}」是中转，不能再经中转连"));
        } else if named(&px, n).is_none() {
            out.push(format!("要经中转的「{n}」不是 nodes 里定义的节点"));
        }
    }
    out
}

/// py team-relay Team [ls [--json]] | add 节点 [--cf|--proxy] | rm 节点 | first 节点 | via all|节点…
///
/// ls：一行一项：R\t节点\tproxy|cf\t类型\t服务器\t端口（第一个是没选过时用的），再 V\tall|some\t要经中转的节点（「、」连起来，没有是 -）。
/// --json：{"version": 1, "kind": "team_relay", "team", "name", "nodes": [{name, kind, type, server, port}], "all": 全部都要, "via": [节点…],
/// "others": [还能经中转的别的节点…]}。改的：存上、发布，stdout 第一行是存上了几台的配置，第二行是改成了什么，再往下「! 」开头的是提醒。
/// 原因码：no_team、not_admin、usage、no_node、relay（这个节点不能当中转；还不是中转）、server、publish
pub fn cmd_team_relay(args: &[String]) -> R<()> {
    arity("team-relay", args, 1, usize::MAX)?;
    let rest: Vec<&str> = args[1..].iter().map(|s| s.as_str()).collect();
    let (t, a, _lk) = admin_of(&args[0])?;
    let config = a.dict("config").unwrap_or_default();
    let px = proxies(&a);
    let mut r = TeamRelay::of(&config);
    let no_node = |n: &str| fail::<()>("no_node", &format!("这个 Team 里没有节点「{n}」（cca team node {} 列出有哪些）", t.name));
    let mut notes: Vec<String> = Vec::new();
    let said = match rest.as_slice() {
        [] | ["ls"] | ["ls", "--json"] => return show(&t.id, &t.name, &r, &px, rest.len() == 2),
        ["add", n, flag @ ..] if flag.len() <= 1 => {
            let Some(p) = named(&px, n) else { return no_node(n) };
            if !node_name_ok(&V::from(*n)) {
                return fail("relay", &name_taken(n));
            }
            if p.get("dialer-proxy").is_some_and(|d| !d.is_none()) {
                let d = p.at("dialer-proxy").py_str();
                return fail("relay", &format!("「{n}」自己还要经「{d}」连（dialer-proxy）：中转要能直接连上"));
            }
            let cf = match flag {
                [] => looks_cf(p),
                ["--cf"] => true,
                ["--proxy"] => false,
                _ => return fail("usage", USAGE),
            };
            match r.nodes.iter().position(|x| x.name == *n) {
                Some(i) => r.nodes[i].cf = cf,
                None if r.nodes.len() >= RELAY_MAX => return fail("relay", &format!("最多 {RELAY_MAX} 个中转")),
                None => r.nodes.push(Relay { name: n.to_string(), cf }),
            }
            if let Some(v) = &mut r.via {
                v.retain(|x| x != n);
            }
            if flag.is_empty() {
                notes.push(if cf {
                    format!(
                        "看它的定义像是走 Cloudflare 的（能测速、用优选 IP）。不是的话：cca team relay {} add {n} --proxy",
                        t.name
                    )
                } else {
                    format!("照普通的节点算。是走 Cloudflare 的话（才能用优选 IP）：cca team relay {} add {n} --cf", t.name)
                });
            }
            format!("「{n}」是中转了（{}）", if cf { "走 Cloudflare" } else { "普通节点" })
        }
        ["rm" | "remove", n] => {
            if !r.has(n) {
                return fail("relay", &format!("「{n}」不是中转"));
            }
            r.nodes.retain(|x| x.name != *n);
            if r.nodes.is_empty() {
                r.via = None;
                "没有中转了：各台设备都直接连账号的节点".to_string()
            } else {
                format!("「{n}」不再是中转")
            }
        }
        ["first", n] => {
            let Some(i) = r.nodes.iter().position(|x| x.name == *n) else {
                return fail("relay", &format!("「{n}」还不是中转：先 cca team relay {} add {n}", t.name));
            };
            let x = r.nodes.remove(i);
            r.nodes.insert(0, x);
            format!("各台设备没自己选过中转时用「{n}」")
        }
        ["via", "all"] => {
            r.via = None;
            "这个 Team 的节点（除了中转）都经中转连".to_string()
        }
        ["via", ns @ ..] if !ns.is_empty() => {
            let mut v: Vec<String> = Vec::new();
            for n in ns {
                let Some(p) = named(&px, n) else { return no_node(n) };
                if r.has(n) {
                    return fail("relay", &format!("「{n}」是中转，不能再经中转连"));
                }
                if !r.can_land(p) {
                    return fail("relay", &format!("「{n}」已经写了经哪个节点连（dialer-proxy），照它自己的"));
                }
                if !v.iter().any(|x| x == n) {
                    v.push(n.to_string());
                }
            }
            let said = format!("经中转连的是 {}，别的直接连", v.join("、"));
            r.via = Some(v);
            said
        }
        _ => return fail("usage", USAGE),
    };
    if matches!(rest[0], "via") && r.nodes.is_empty() {
        return fail("relay", &format!("这个 Team 还没有中转：先 cca team relay {} add 节点", t.name));
    }
    r.put(&config);
    a.set("config", config);
    let land = r.land(&px);
    if !r.nodes.is_empty() {
        if land.is_empty() {
            notes.push("现在没有要经中转的节点：账号的节点加进这个 Team 以后才用得上".into());
        } else if rest[0] != "via" {
            notes.push(format!("要经中转连的节点：{}", land.join("、")));
        }
        let udp: Vec<String> = land
            .iter()
            .filter(|n| named(&px, n).and_then(|p| p.str("type")).is_some_and(|k| UDP_TYPES.contains(&&*k.to_lowercase())))
            .cloned()
            .collect();
        if !udp.is_empty() {
            notes.push(format!("! {} 走的是 UDP：中转也能转发 UDP 才通（走 Cloudflare Workers 的不行），先实测", udp.join("、")));
        }
    }
    admin_save(&t.id, &a)?;
    let stored = publish_now(&t, &a)?;
    out!("{stored}\n{said}");
    for n in notes {
        out!("{n}");
    }
    Ok(())
}

fn show(id: &str, team: &str, r: &TeamRelay, px: &[Dict], as_json: bool) -> R<()> {
    let land = r.land(px);
    let at = |n: &str, k: &str| named(px, n).and_then(|p| p.get(k)).unwrap_or(V::None);
    if as_json {
        let nodes: Vec<V> = r
            .nodes
            .iter()
            .map(|x| {
                V::Dict(dict! {
                    "name" => x.name.as_str(), "kind" => if x.cf { "cf" } else { "proxy" }, "type" => at(&x.name, "type"),
                    "server" => at(&x.name, "server"), "port" => at(&x.name, "port"),
                })
            })
            .collect();
        let others: Vec<String> = px
            .iter()
            .filter(|p| r.can_land(p))
            .filter_map(|p| p.str("name"))
            .map(|n| n.to_string())
            .filter(|n| !land.contains(n))
            .collect();
        let doc = dict! {
            "version" => 1, "kind" => "team_relay", "team" => id, "name" => team, "nodes" => List::from_vec(nodes),
            "all" => r.via.is_none(), "via" => str_list(&land), "others" => str_list(&others),
        };
        out!("{}", json::dumps(&V::Dict(doc), json::Fmt::new().utf8().indent(2)));
        return Ok(());
    }
    for x in &r.nodes {
        let s = |k: &str| Some(at(&x.name, k)).filter(|v| !v.is_none()).map_or("-".to_string(), |v| v.py_str());
        out!("R\t{}\t{}\t{}\t{}\t{}", x.name, if x.cf { "cf" } else { "proxy" }, s("type"), s("server"), s("port"));
    }
    let list = if land.is_empty() { "-".to_string() } else { land.join("、") };
    out!("V\t{}\t{list}", if r.via.is_none() { "all" } else { "some" });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list;

    fn node(name: &str) -> V {
        V::Dict(dict! { "name" => name, "type" => "socks5", "server" => "192.0.2.10", "port" => 1080 })
    }

    fn config(relay: V) -> Dict {
        let own = node("US-C").as_dict().unwrap();
        own.set("dialer-proxy", "US-B");
        let px = list![node("US-A"), node("US-B"), own, node("HK-A"), node("SG-CF")];
        dict! { "nodes" => dict! { "group" => "AI", "proxies" => px }, "relay" => relay }
    }

    fn relay(via: V) -> V {
        let r =
            dict! { "nodes" => list![dict! { "name" => "HK-A", "kind" => "proxy" }, dict! { "name" => "SG-CF", "kind" => "cf" }] };
        if !via.is_none() {
            r.set("via", via);
        }
        V::Dict(r)
    }

    #[test]
    fn devices_get_only_what_they_need() {
        let run = |c: &Dict, used: &[&str]| {
            let mut u: BTreeSet<String> = used.iter().map(|s| s.to_string()).collect();
            let r = device_relay(c, &mut u);
            let via = r.as_ref().and_then(|r| r.list("via")).map(|l| l.strs().iter().map(|s| s.to_string()).collect::<Vec<_>>());
            (via, u.into_iter().collect::<Vec<_>>())
        };
        let c = config(relay(V::None));
        assert_eq!(run(&c, &["US-A"]), (Some(vec!["US-A".into()]), vec!["HK-A".into(), "SG-CF".into(), "US-A".into()]));
        assert_eq!(run(&c, &["HK-A"]), (None, vec!["HK-A".into()]), "账号走的就是中转：不用经中转");
        assert_eq!(run(&c, &["US-C"]).0, Some(vec!["US-B".into()]), "写了 dialer-proxy 的照它自己的，它经的那个才要");
        assert_eq!(run(&c, &["JP-A"]), (None, vec!["JP-A".into()]), "没有定义的节点不管");
        let some = config(relay(list!["US-B"].into()));
        assert_eq!(run(&some, &["US-A"]).0, None);
        assert_eq!(run(&some, &["US-A", "US-B"]).0, Some(vec!["US-B".into()]));
        assert_eq!(run(&config(V::None), &["US-A"]), (None, vec!["US-A".into()]));
        // 中转的定义没了（导入写错的）：有几个用几个
        let gone = config(V::Dict(dict! { "nodes" => list![dict! { "name" => "HK-Z" }] }));
        assert_eq!(run(&gone, &["US-A"]).0, None);
    }

    #[test]
    fn stored_shape() {
        let c = config(relay(V::None));
        let r = TeamRelay::of(&c);
        assert_eq!(r.land(&defs(&c)), ["US-A", "US-B"]);
        r.put(&c);
        assert_eq!(TeamRelay::of(&c), r);
        TeamRelay::default().put(&c);
        assert!(!c.has("relay"), "没有中转了：和没设过一样");
        assert!(relay_problems(&c).is_empty());
        let bad = config(V::Dict(
            dict! { "nodes" => list![dict! { "name" => "US-C" }, dict! { "name" => "HK-Z" }], "via" => list!["US-C", "JP-A"] },
        ));
        let p = relay_problems(&bad);
        assert_eq!(p.len(), 4, "{p:?}");
    }
}
