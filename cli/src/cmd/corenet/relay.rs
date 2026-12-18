//! 代理中转在这台机器的内核里的样子（模型见 core/relay.rs，docs/dev/relay.md）：要经中转的节点加上 dialer-proxy，多出中转的节点、
//! 连优选 IP 的副本、网络直连的出站和几个策略组。没有 Team 定中转时什么都不加，配置和以前逐字节一样。

use super::bind::core_bind;
use super::{core_defs, def_name, defs_list, node_here};
use crate::core::relay::{at_ip, choice, ips, ranked, say_name, sets, Place, Set, DIRECT};
use crate::dict;
use crate::py::hash::sha1_hex;
use crate::py::json;
use crate::py::obj::{str_list, Dict, List, V};

/// 内置代理里的「网络直连」。不用内置的 DIRECT：别的程序开着 TUN 时内置代理的出站都绑定物理网卡（core_bind），而「直连」要照这台机器
/// 现在的网络走——开着的多半就是能连到海外的 VPN，所以它单独绑定那块虚拟网卡
pub const NET: &str = "CCA-DIRECT";
/// 看一个中转通不通、多快用的地址（海外的、不在 Cloudflare 上：有的 Cloudflare 中转连不回 Cloudflare 自己的地址）
pub const PROBE_URL: &str = "https://www.gstatic.com/generate_204";

/// 用哪个中转
#[derive(Clone, Copy, PartialEq)]
pub enum How {
    /// 照这台机器内置代理选的（cca relay use）：策略组是 select，换的时候走控制接口。几个 Team 都要经中转连的节点照优先的（cca relay prefer）
    Pick,
    /// 照 Team 的先后、第一个通的（fallback），最后是直连；不用优选 IP。给改一次配置就要输一次管理员密码的内核（本机 UDP 走节点）：
    /// 换中转、重新测速、换优先用谁的都不动它
    Auto,
}

/// 加上中转以后的
#[derive(Default)]
pub struct Relayed {
    /// 给内核的全部节点：原来的（要经中转的加上了 dialer-proxy）、中转的节点、连优选 IP 的副本、网络直连
    pub proxies: Vec<Dict>,
    /// 中转的策略组
    pub groups: Vec<Dict>,
    /// 每个 Team 的中转组：[组, 该选中的成员, 给人看的名字]
    pub lines: Vec<[String; 3]>,
    /// 从这台机器直接连出去的节点，中转的在前（看出站走哪块网卡用）
    pub dialed: Vec<Dict>,
    /// 结构的摘要：变了要重新加载内核的配置；换中转不算。没有中转时是空的
    pub sum: String,
}

/// 这台机器的节点定义 defs（已经挑好的）加上中转
pub fn relayed(c: &Dict, defs: Vec<Dict>, how: How) -> Relayed {
    let sets = if how == How::Pick { ranked(c, Place::Local, sets()) } else { sets() };
    let all = if sets.is_empty() { Vec::new() } else { core_defs() };
    relay_with(c, defs, &all, &sets, &|n| node_here(c, &all, n), how)
}

/// all：能找到中转的节点定义的地方；sets：几个都要经中转连的节点照排在前面的；here：Team 的节点在 all 里叫什么（没有是空的）
pub fn relay_with(c: &Dict, defs: Vec<Dict>, all: &[Dict], sets: &[Set], here: &dyn Fn(&str) -> String, how: How) -> Relayed {
    let find = |n: &str| all.iter().find(|p| !n.is_empty() && *def_name(p) == *n).cloned();
    let chained = |p: &Dict| p.get("dialer-proxy").is_some_and(|d| !d.is_none());
    // 每个 Team 的中转：(Team 里的名字, 定义)。自己还要经别的节点连的当不了中转（会绕成圈）
    let relays: Vec<Vec<(&str, Dict)>> = sets
        .iter()
        .map(|s| {
            s.relays.iter().filter_map(|r| Some((r.name.as_str(), find(&here(&r.name))?))).filter(|(_, p)| !chained(p)).collect()
        })
        .collect();
    let is_relay = |n: &str| relays.iter().flatten().any(|(_, p)| *def_name(p) == *n);
    let mut out = Relayed { proxies: defs, ..Relayed::default() };
    let (mut nodes, mut copies, mut sums): (Vec<Dict>, Vec<Dict>, Vec<V>) = (Vec::new(), Vec::new(), Vec::new());
    for (s, relays) in sets.iter().zip(&relays) {
        if relays.is_empty() {
            continue;
        }
        let group = s.group();
        let via: Vec<String> = s.via.iter().map(|n| here(n)).filter(|n| !n.is_empty()).collect();
        let mut land: Vec<String> = Vec::new();
        for p in out.proxies.iter_mut() {
            let n = def_name(p).to_string();
            if via.contains(&n) && !chained(p) && !is_relay(&n) {
                let q = p.copy();
                q.set("dialer-proxy", group.as_str());
                *p = q;
                land.push(n);
            }
        }
        if land.is_empty() {
            continue;
        }
        for (_, p) in relays {
            if !nodes.iter().any(|q| def_name(q) == def_name(p)) {
                nodes.push(p.clone());
            }
        }
        let first = out.groups.len();
        if how == How::Auto {
            let mut order: Vec<String> = relays.iter().map(|(_, p)| def_name(p).to_string()).collect();
            order.push(NET.to_string());
            out.groups.push(fallback(&group, &order));
        } else {
            let pick = choice(c, s, Place::Local).name;
            let to = if pick == DIRECT { NET.to_string() } else { s.member(&pick) };
            let mut order: Vec<String> = relays.iter().map(|(n, _)| s.member(n)).collect();
            order.push(NET.to_string());
            sums.push(V::from(str_list(&order)));
            // 选的排第一：内核启动、重新加载以后默认就选中它
            order.sort_by_key(|m| *m != to);
            // 选的那个在这台机器上没有定义时，用的是排在前面的
            let used = relays.iter().find(|(n, _)| s.member(n) == order[0]).map_or(DIRECT, |(n, _)| n);
            out.lines.push([group.clone(), order[0].clone(), say_name(used).to_string()]);
            out.groups.push(dict! { "name" => group.as_str(), "type" => "select", "proxies" => str_list(&order) });
            for (n, p) in relays {
                let (m, node) = (s.member(n), def_name(p).to_string());
                let mut order: Vec<String> = Vec::new();
                for ip in ips(c, s, Place::Local, n).list {
                    let name = format!("{m}-{ip}");
                    copies.push(at_ip(p, &name, &ip));
                    order.push(name);
                }
                order.push(node);
                out.groups.push(if order.len() > 1 {
                    fallback(&m, &order)
                } else {
                    dict! { "name" => m, "type" => "select", "proxies" => str_list(&order) }
                });
            }
        }
        // 摘要里不放选的是哪个（组里成员的先后）：换中转不用重新加载
        sums.push(V::from(out.groups[first + (how == How::Pick) as usize..].iter().map(V::from).collect::<Vec<_>>()));
        sums.push(V::from(list_of(&group, &land)));
    }
    if out.groups.is_empty() {
        return Relayed { dialed: out.proxies.clone(), ..out };
    }
    out.dialed = copies.iter().chain(&nodes).chain(&out.proxies).filter(|p| !chained(p)).cloned().collect();
    let net = dict! { "name" => NET, "type" => "direct", "udp" => true };
    if let Some(b) = (how == How::Pick).then(|| core_bind(c, &out.dialed)).flatten() {
        net.set("interface-name", b.via);
    }
    let mut more: Vec<Dict> = nodes.into_iter().filter(|p| !out.proxies.iter().any(|q| def_name(q) == def_name(p))).collect();
    more.extend(copies);
    more.push(net);
    sums.push(V::from(defs_list(&more)));
    out.proxies.extend(more);
    out.sum = sha1_hex(json::dumps(&V::from(sums), json::Fmt::new().utf8().sort_keys()));
    out
}

fn list_of(head: &str, items: &[String]) -> List {
    str_list(std::iter::once(head).chain(items.iter().map(|s| s.as_str())))
}

/// 按先后用第一个通的。有人用才检查（lazy），隔 3 分钟一次
fn fallback(name: &str, order: &[String]) -> Dict {
    dict! { "name" => name, "type" => "fallback", "proxies" => str_list(order), "url" => PROBE_URL, "interval" => 180, "timeout" => 5000, "lazy" => true }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::relay::{group_of, lands, set_choice, set_ips, set_prefer, tests::cf_node, Ips, Relay};

    fn ss(name: &str) -> Dict {
        dict! { "name" => name, "type" => "ss", "server" => format!("{}.example.com", name.to_lowercase()), "port" => 1, "cipher" => "x", "password" => "x" }
    }

    fn set(relays: &[(&str, bool)], via: &[&str]) -> Set {
        Set {
            tid: "0a".repeat(16),
            team: "Lab".into(),
            relays: relays.iter().map(|(n, cf)| Relay { name: n.to_string(), cf: *cf }).collect(),
            via: via.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// 测试里不查这台机器的网卡
    fn cfg() -> Dict {
        dict! { "core_bind" => false }
    }

    fn run(c: &Dict, use_: &[&str], all: &[Dict], sets: &[Set], how: How) -> Relayed {
        let defs = all.iter().filter(|p| use_.contains(&&*def_name(p))).cloned().collect();
        relay_with(c, defs, all, sets, &|n| n.to_string(), how)
    }

    fn names(l: &[Dict]) -> Vec<String> {
        l.iter().map(|p| def_name(p).to_string()).collect()
    }

    fn members(r: &Relayed, g: &str) -> Vec<String> {
        let g = r.groups.iter().find(|x| *def_name(x) == *g).unwrap_or_else(|| panic!("没有组 {g}"));
        g.list("proxies").unwrap().strs().iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn landing_nodes_go_through_the_group() {
        let own = ss("US-D");
        own.set("dialer-proxy", "US-B");
        let all = [ss("US-A"), ss("US-B"), ss("US-C"), own, ss("HK-A"), cf_node("SG-CF")];
        let s = set(&[("HK-A", false), ("SG-CF", true)], &["US-A", "US-B", "US-D"]);
        let c = cfg();
        let r = run(&c, &["US-A", "US-B", "US-C", "US-D"], &all, std::slice::from_ref(&s), How::Pick);
        assert_eq!(names(&r.proxies), ["US-A", "US-B", "US-C", "US-D", "HK-A", "SG-CF", NET]);
        let dialer = |n: &str| r.proxies.iter().find(|p| *def_name(p) == *n).unwrap().str("dialer-proxy").map(|d| d.to_string());
        assert_eq!((dialer("US-A"), dialer("US-B")), (Some(s.group()), Some(s.group())));
        assert_eq!(dialer("US-C"), None, "不用经中转的照旧直接连");
        assert_eq!(dialer("US-D").as_deref(), Some("US-B"), "自己写了 dialer-proxy 的不动");
        assert!(all[0].get("dialer-proxy").is_none(), "原来的定义不动");
        assert_eq!(members(&r, &s.group()), [s.member("HK-A"), s.member("SG-CF"), NET.to_string()]);
        assert_eq!(members(&r, &s.member("HK-A")), ["HK-A"]);
        assert_eq!(members(&r, &s.member("SG-CF")), ["SG-CF"]);
        assert_eq!(r.lines, [[s.group(), s.member("HK-A"), "HK-A".into()]]);
        assert_eq!(names(&r.dialed), ["HK-A", "SG-CF", "US-C"]);

        // 换中转：只有先后变了，结构的摘要不变
        for (to, want) in [("SG-CF", s.member("SG-CF")), (DIRECT, NET.to_string())] {
            set_choice(&c, &s.tid, Place::Local, to, 1);
            let x = run(&c, &["US-A", "US-B", "US-C", "US-D"], &all, std::slice::from_ref(&s), How::Pick);
            assert_eq!((x.lines[0][1].clone(), members(&x, &s.group())[0].clone()), (want.clone(), want));
            assert_eq!(x.lines[0][2], if to == DIRECT { "网络直连" } else { to });
            assert_eq!(x.sum, r.sum);
        }
    }

    #[test]
    fn preferred_ips_are_copies() {
        let all = [ss("US-A"), cf_node("SG-CF")];
        let s = set(&[("SG-CF", true)], &["US-A"]);
        let c = cfg();
        let before = run(&c, &["US-A"], &all, std::slice::from_ref(&s), How::Pick).sum;
        let ips = |l: &[&str]| Ips { list: l.iter().map(|x| x.to_string()).collect(), at: 1, by: "test".into() };
        set_ips(&c, &s.tid, Place::Local, "SG-CF", &ips(&["192.0.2.1", "192.0.2.2"]));
        let r = run(&c, &["US-A"], &all, std::slice::from_ref(&s), How::Pick);
        let m = s.member("SG-CF");
        let copies = [format!("{m}-192.0.2.1"), format!("{m}-192.0.2.2")];
        assert_eq!(members(&r, &m), [copies[0].as_str(), copies[1].as_str(), "SG-CF"], "都不通时退回节点自己的地址");
        assert_eq!(r.groups.iter().find(|g| *def_name(g) == *m).unwrap().str("type").as_deref(), Some("fallback"));
        let p = r.proxies.iter().find(|p| *def_name(p) == *copies[0]).unwrap();
        assert_eq!((p.str("server").as_deref(), p.str("servername").as_deref()), (Some("192.0.2.1"), Some("relay.example.com")));
        assert_ne!(r.sum, before, "优选 IP 变了要重新加载");
        // 给 root 的内核的：不带优选 IP、不跟着选的
        let a = run(&c, &["US-A"], &all, std::slice::from_ref(&s), How::Auto);
        assert_eq!((names(&a.proxies), names(&a.groups)), (vec!["US-A".into(), "SG-CF".into(), NET.into()], vec![s.group()]));
        assert_eq!(members(&a, &s.group()), ["SG-CF", NET]);
        set_choice(&c, &s.tid, Place::Local, DIRECT, 1);
        assert_eq!(run(&c, &["US-A"], &all, std::slice::from_ref(&s), How::Auto).sum, a.sum);
    }

    #[test]
    fn nothing_to_relay_changes_nothing() {
        let all = [ss("US-A"), ss("HK-A")];
        let c = cfg();
        for s in [set(&[("HK-A", false)], &["US-B"]), set(&[("HK-Z", false)], &["US-A"]), set(&[("HK-A", false)], &["HK-A"])] {
            let r = run(&c, &["US-A"], &all, std::slice::from_ref(&s), How::Pick);
            assert_eq!(
                (names(&r.proxies), r.groups.len(), r.lines.len(), r.sum.as_str()),
                (vec!["US-A".to_string()], 0, 0, ""),
                "{s:?}"
            );
            assert!(r.proxies[0].get("dialer-proxy").is_none());
        }
        // 中转自己还要经别的节点连：当不了中转
        let hop = ss("HK-A");
        hop.set("dialer-proxy", "US-A");
        let r = run(&c, &["US-A"], &[ss("US-A"), hop], &[set(&[("HK-A", false)], &["US-A"])], How::Pick);
        assert!(r.groups.is_empty());
    }

    /// 两个 Team：同一个节点两边都要经中转时照排在前面的；一个 Team 的中转不会再经另一个 Team 的中转（不绕成圈）
    #[test]
    fn two_teams() {
        let all = [ss("US-A"), ss("US-B"), ss("HK-A"), ss("HK-B")];
        let a = set(&[("HK-A", false)], &["US-A", "HK-B"]);
        let b = Set { tid: "0b".repeat(16), ..set(&[("HK-B", false)], &["US-A", "US-B", "HK-A"]) };
        let r = run(&cfg(), &["US-A", "US-B", "HK-B"], &all, &[a.clone(), b.clone()], How::Pick);
        let dialer = |n: &str| r.proxies.iter().find(|p| *def_name(p) == *n).unwrap().str("dialer-proxy").map(|d| d.to_string());
        assert_eq!((dialer("US-A"), dialer("US-B")), (Some(a.group()), Some(b.group())));
        assert_eq!((dialer("HK-A"), dialer("HK-B")), (None, None));
        assert_eq!(names(&r.proxies), ["US-A", "US-B", "HK-B", "HK-A", NET]);
        // 优先用后一个的：和 core/relay.rs 的 lands 一样分，前一个一个节点都不剩，没有它的组
        let c = cfg();
        set_prefer(&c, &b.tid, Place::Local, 1);
        let sets = ranked(&c, Place::Local, vec![a.clone(), b.clone()]);
        let x = run(&c, &["US-A", "US-B", "HK-B"], &all, &sets, How::Pick);
        let to = |p: &Dict| p.str("dialer-proxy").map(|g| (def_name(p).to_string(), g.to_string()));
        let by: Vec<_> = lands(&c, Place::Local, &sets).iter().map(|l| (l.node.clone(), group_of(l.by()))).collect();
        assert_eq!(x.proxies.iter().filter_map(to).collect::<Vec<_>>(), by);
        assert_eq!(by, [("US-A".to_string(), b.group()), ("US-B".to_string(), b.group())]);
        assert!(x.lines.iter().all(|[g, ..]| *g == b.group()));
        assert_ne!(x.sum, r.sum, "换了要重新加载");
    }
}
