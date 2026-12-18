//! 多设备共用一个路由器的合并（`router_merge`、`cmd_router_merge`、`cmd_slot_name`、`cmd_router_evict`）、节点改名跟着走
//! （`node_match` 到 `cmd_nodes_rename`）、nodes-fill。
//!
//! 这一块的子命令都移植了（policy-check / fill-check / fill-summary / policy-request / policy-lock 只给维护者的映射用，3.6.0 去掉了）。

use super::table::all_errors;
use super::{arity, Cmd};
use crate::core::base::*;
use crate::core::ctx::{cfg_save, ctx, POOL_STEP};
use crate::core::model::*;
use crate::core::policy::{fill_fp, fill_plan, node_fp, node_ids, policy_fill};
use crate::core::relay;
use crate::core::sync::router_accounts;
use crate::core::team::unreadable_grants;
use crate::core::tool::{tools, Tool};
use crate::py::fs::{load_quiet, save_json};
use crate::py::io;
use crate::py::json;
use crate::py::num::ceil_to;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::rand::token_hex;
use crate::py::text;
use crate::py::{die, exit, Fail, R};
use crate::{dict, err, out};
use std::collections::HashSet;

/// 这个模块移植好的子命令
pub const CMDS: &[Cmd] = &[
    Cmd::all("router-merge", cmd_router_merge),
    Cmd::all("slot-name", cmd_slot_name),
    Cmd::all("router-evict", cmd_router_evict),
    Cmd::all("custom-clashes", cmd_custom_clashes),
    Cmd::all("nodes-fill", cmd_nodes_fill),
    Cmd::all("nodes-follow", cmd_nodes_follow),
    Cmd::all("nodes-rename", cmd_nodes_rename),
];

/// 这台设备的随机标识（多设备共用一个路由器时写进路由器的 owners，合并时据此认出哪些槽位是别的设备的）：懒生成，非隐私、
/// 不含主机名。调用方（cmd_router_merge，非只读）负责 cfg_save 落盘
pub fn device_id(c: &Dict) -> V {
    match c.get("device_id").filter(|d| d.truthy()) {
        Some(d) => d,
        None => {
            let d = V::from(token_hex(8));
            c.set("device_id", &d);
            d
        }
    }
}

/// `int(x)`：槽位这类值当整数用（不是数字在 Python 里是没人接的 TypeError / ValueError）
fn py_int(v: &V) -> i64 {
    match v {
        V::Int(i) => *i,
        V::Bool(b) => *b as i64,
        V::Float(f) => f.trunc() as i64,
        V::Str(s) => {
            text::to_int(s).unwrap_or_else(|| panic!("ValueError: invalid literal for int() with base 10: {}", v.py_repr()))
        }
        _ => panic!("TypeError: int() argument must be a string or a real number, not {}", v.py_repr()),
    }
}

/// `isinstance(x, int)` 的值
fn int_of(v: &V) -> Option<i64> {
    match v {
        V::Int(i) => Some(*i),
        V::Bool(b) => Some(*b as i64),
        _ => None,
    }
}

/// 回读来的账号里，owners 标着是别的设备的那些：有名字、槽位有主、主不是我
fn others_of(racc: &[V], rown: &Dict, did: &V) -> Vec<Dict> {
    racc.iter()
        .filter_map(|a| a.as_dict())
        .filter(|a| {
            let owner = rown.get(&a.get("slot").unwrap_or(V::None).py_str());
            a.truthy("name") && owner.is_some_and(|o| o.truthy() && !o.py_eq(did))
        })
        .collect()
}

/// `max(POOL_STEP, -(-top // POOL_STEP) * POOL_STEP)`
fn slots_for(top: i64) -> i64 {
    POOL_STEP.max(ceil_to(top, POOL_STEP))
}

/// 多设备共用一个路由器：把本机账号合并进路由器现有的并集。remote 是回读来的 {'accounts': [...], 'owners': {槽位: 设备标识},
/// 'custom': 账号表里的自定义节点, 'relay': 账号表里的代理中转}。
/// owners 认出哪些槽位是别的设备的（原样保留）、哪些是我自己的（不在账号表里的就是我删掉的，去掉）。owners 读不到（旧版 cca、
/// 全新路由器、升级前的备份还原）时当作全是我的 → 直接覆盖（和以前一样）。会写回 c：本机账号的端口改成并集里的槽位。
/// 返回 (accounts 载荷, owners)；单设备时 accounts 载荷和 router_accounts(c) 逐字节一样（有代理中转时 relay 那一项另外合并：merge_router）
pub fn router_merge(c: &Dict, remote: &Dict) -> (Dict, Dict) {
    let did = device_id(c);
    let racc = remote.list("accounts").map(|l| l.items()).unwrap_or_default();
    let rown = remote.dict("owners").unwrap_or_default();
    let owner_of = |s: &V| rown.get(&s.py_str());
    let mine: Vec<(String, std::rc::Rc<str>, std::rc::Rc<str>, &'static Tool)> = pool(c)
        .into_iter()
        .map(|(tool, k, v, _)| (format!("{}{}", tool.pool_prefix, acct_id(&k, tool)), node_of(&v), k, tool))
        .collect();
    // 别的设备的槽位：owners 里标着、且不是我这台（owners 读不到时谁都不是"别的设备"，走单设备的覆盖）
    let others = others_of(&racc, &rown, &did);
    let nodes: Vec<String> = mine.iter().map(|(_, node, ..)| node.to_string()).collect();
    let relays = relay::merge_router(c, remote.get("relay").as_ref(), &did.py_str(), &nodes, &devices_of(&others, &rown));
    if others.is_empty() {
        // 单设备 / 只有我这台：accounts.yaml 和以前逐字节一样（我删掉的账号不在 router_accounts 里，自动去掉）。账号和这台全都一样的设备
        // 没有自己的槽位，看不出有它；它的 Team 要的中转照样带着
        let payload = router_accounts(c);
        if let Some(r) = relays {
            payload.set("relay", relay::listed(r));
        }
        let owners = Dict::new();
        for a in payload.list("accounts").unwrap_or_default().items() {
            owners.set(a.as_dict().expect("router_accounts 给的是字典").at("slot").py_str(), &did);
        }
        return (payload, owners);
    }
    // 多设备：按身份（账号名）合并成并集。共用的账号（两台都有）天然共用一个槽位、同一个出口
    let mut remote_slot: Vec<(V, i64)> = Vec::new(); // 字典：同名的后一个盖掉前一个
    for a in racc.iter().filter_map(|a| a.as_dict()) {
        if let Some(s) = a.get("slot").as_ref().and_then(int_of) {
            let name = a.at("name");
            match remote_slot.iter_mut().find(|(n, _)| n.py_eq(&name)) {
                Some(e) => e.1 = s,
                None => remote_slot.push((name, s)),
            }
        }
    }
    let custom = super::corenet::custom_fill(c);
    let cks = super::corenet::custom_cks(custom.as_ref()); // 槽位的 ck 照这台的定义算：路由器上的对不上就断开
    let mut used: Vec<i64> = Vec::new();
    let mut union: Vec<Dict> = Vec::new();
    let owners = Dict::new();
    for a in &others {
        // 别的设备的槽位：原样保留（用它那台的自定义节点时带着的 ck 也是），owner 不动
        let s = py_int(&a.at("slot"));
        if s > 0 && !used.contains(&s) {
            used.push(s);
            union.push(keep_ck(dict! { "slot" => s, "name" => a.at("name"), "node" => a.get("node").unwrap_or(V::None) }, a));
            owners.set(s.to_string(), owner_of(&V::Int(s)).unwrap_or(V::None));
        }
    }
    let placed: Vec<V> = union.iter().map(|a| a.at("name")).collect();
    let mut mine_slot: Vec<(&'static str, std::rc::Rc<str>, i64)> = Vec::new();
    for (name, node, k, tool) in &mine {
        let name_v = V::from(name);
        if placed.iter().any(|p| p.py_eq(&name_v)) {
            // 共用账号：已经在并集里（别的设备推的），沿用它的槽位、不重复
            let s =
                union.iter().find(|a| a.at("name").py_eq(&name_v)).map(|a| py_int(&a.at("slot"))).expect("刚在 placed 里找到过");
            mine_slot.push((tool.name, k.clone(), s));
            continue;
        }
        // 我上次推过这个账号：沿用它的槽位
        let mut s = remote_slot
            .iter()
            .find(|(n, _)| n.py_eq(&name_v))
            .map(|(_, s)| *s)
            .filter(|s| *s > 0 && !used.contains(s))
            .unwrap_or(0);
        if s == 0 {
            s = 1;
            while used.contains(&s) {
                s += 1;
            }
        }
        used.push(s);
        let e = dict! { "slot" => s, "name" => name, "node" => node };
        super::corenet::slot_ck(&e, &cks);
        union.push(e);
        owners.set(s.to_string(), &did);
        mine_slot.push((tool.name, k.clone(), s));
    }
    let slots = used.iter().max().map_or(0, |m| slots_for(*m));
    let mut nodes: Vec<V> = Vec::new(); // list(dict.fromkeys(可选节点 + 别的设备用着的节点))
    let onodes = others.iter().filter_map(|a| a.get("node")).filter(|n| n.truthy() && n.as_str() != Some("REJECT"));
    for n in c.at("nodes").as_list().map(|l| l.items()).unwrap_or_default().into_iter().chain(onodes) {
        if !nodes.iter().any(|x| x.py_eq(&n)) {
            nodes.push(n);
        }
    }
    union.sort_by_key(|a| py_int(&a.at("slot")));
    let payload = dict! { "base" => FIRST_PORT - 1, "slots" => slots, "nodes" => nodes, "accounts" => List::from_vec(union.into_iter().map(V::Dict).collect()) };
    if let Some(f) = policy_fill() {
        payload.set("fill", f);
    }
    if let Some(f) = merged_custom(custom, others_custom(remote.get("custom"), &others)) {
        payload.set("custom", f);
    }
    if let Some(r) = relays {
        payload.set("relay", relay::listed(r));
    }
    for tool in tools() {
        // 本机账号的端口改成并集里的槽位（启动、内置代理用的端口 = 并集槽位）
        if let Some(ports) = tool.state(c, false).dict("ports") {
            for key in ports.keys() {
                if let Some((_, _, s)) = mine_slot.iter().rev().find(|(t, k, _)| *t == tool.name && *k == key) {
                    ports.set(key, FIRST_PORT - 1 + s);
                }
            }
        }
    }
    (payload, owners)
}

/// 别的设备各有哪几个、它们的槽位正用着哪些节点
fn devices_of(others: &[Dict], rown: &Dict) -> Vec<relay::Device> {
    let mut out: Vec<relay::Device> = Vec::new();
    for a in others {
        let id = rown.get(&a.at("slot").py_str()).map(|o| o.py_str()).unwrap_or_default();
        let node = a.str("node").filter(|n| !n.is_empty() && **n != *"REJECT").map(|n| n.to_string());
        match out.iter_mut().find(|d| d.0 == id) {
            Some(d) => d.1.extend(node),
            None => out.push((id, node.into_iter().collect())),
        }
    }
    out
}

/// stdin 里「accounts.yaml 的内容\n---CCA-OWN---\nowners 的内容」的两半（各自去掉前后的空白；没有分隔符时第二半是空的）
fn read_two_parts() -> (String, String) {
    let input = io::read_stdin_text();
    let (acc, _, own) = text::partition(&input, "\n---CCA-OWN---\n");
    (text::strip(acc).to_string(), text::strip(own).to_string())
}

/// 要推上去的四段：accounts.yaml / ports / select / owners
fn print_sections(payload: &Dict, base: i64, slots: i64, owners: &Dict) {
    let accounts = payload.list("accounts").unwrap_or_default().items();
    // 槽位 → 节点（字典：同一个槽位后写的盖掉先写的）
    let node_at = |s: i64| {
        accounts.iter().rev().filter_map(|a| a.as_dict()).find(|a| a.at("slot").py_eq(&V::Int(s))).map(|a| a.at("node").py_str())
    };
    out!("{}", json::dumps(&V::Dict(payload.clone()), json::LINE));
    out!("---CCA-PORTS---");
    for s in 1..=slots {
        out!("{}", base + s);
    }
    out!("---CCA-SELECT---");
    for s in 1..=slots {
        out!("CCA-{}\t{}", s, node_at(s).unwrap_or_else(|| "REJECT".to_string()));
    }
    // 中转的组排在槽位后面：路由器端按行号把槽位和端口对上
    for l in relay::router_lines(payload) {
        out!("{}", l.join("\t"));
    }
    out!("---CCA-OWN---");
    out!("{}", json::dumps(&V::Dict(owners.clone()), json::LINE));
}

/// 把路由器回读来的 accounts.yaml + owners（stdin，中间用 ---CCA-OWN--- 隔开；空的就是全新/单设备）和本机账号合并成并集，
/// 写回 config.json（本机端口 → 并集槽位、device_id），输出要推的 accounts.yaml / ports / select / owners 四段
pub fn cmd_router_merge(args: &[String]) -> R<()> {
    arity("cmd_router_merge", args, 0, 0)?;
    let c = ctx()?.0;
    let errs = all_errors();
    if !errs.is_empty() {
        return die(format!("账号表有错误，未同步：\n  {}", errs.join("\n  ")));
    }
    let (acc_txt, own_txt) = read_two_parts();
    let remote = Dict::new();
    if let Some(V::Dict(a)) = (!acc_txt.is_empty()).then(|| json::loads(&acc_txt).ok()).flatten() {
        remote.set("accounts", a.get("accounts").unwrap_or(V::None));
        remote.set("custom", a.get("custom").unwrap_or(V::None)); // 别的设备在用的自定义节点照样带着（others_custom）
        remote.set("relay", a.get("relay").unwrap_or(V::None)); // 别的设备要的中转、后改的那一份（relay::merge_router）
    }
    if let Some(V::Dict(o)) = (!own_txt.is_empty()).then(|| json::loads(&own_txt).ok()).flatten() {
        remote.set("owners", o);
    }
    let (payload, owners) = router_merge(&c, &remote);
    if !*RO {
        cfg_save(&c)?;
    }
    let (base, slots) = (py_int(&payload.at("base")), py_int(&payload.at("slots")));
    print_sections(&payload, base, slots, &owners);
    Ok(())
}

/// 回读的 accounts.yaml（stdin）里某个槽位上的账号名；route_router 用它校验路由器上这个端口现在是不是我这个账号
pub fn cmd_slot_name(args: &[String]) -> R<()> {
    arity("cmd_slot_name", args, 1, 1)?;
    let input = io::read_stdin_text();
    let d = json::loads(if input.is_empty() { "{}" } else { &input }).unwrap_or_else(|_| V::Dict(Dict::new()));
    let s = text::to_int(&args[0])
        .ok_or_else(|| Fail::Value(format!("invalid literal for int() with base 10: {}", crate::py::obj::repr_str(&args[0]))))?;
    let accounts = d.as_dict().and_then(|d| d.list("accounts")).map(|l| l.items()).unwrap_or_default();
    for a in accounts.iter().filter_map(|a| a.as_dict()) {
        if a.get("slot").is_some_and(|x| x.py_eq(&V::Int(s))) {
            out!("{}", a.get("name").filter(|n| n.truthy()).map_or(String::new(), |n| n.py_str()));
            return Ok(());
        }
    }
    out!();
    Ok(())
}

/// 别的设备在用的自定义节点：回读的 accounts.yaml 的 custom 里，名字是别的设备的槽位在用的、槽位的 ck 就是它（或者槽位没带 ck：
/// 旧版 cca 同步时丢了，它用的就是路由器上的那个）。同步时照样带上：订阅更新把配置文件整个换掉以后，OpenClash 启动时的钩子
/// 照账号表把别的设备的也写回去（不然要等那台再同步一次，期间它的账号断开）
fn others_custom(rcustom: Option<V>, others: &[Dict]) -> Vec<Dict> {
    let px = rcustom.as_ref().and_then(|f| f.as_dict()).and_then(|f| f.list("proxies")).map(|l| l.items()).unwrap_or_default();
    let mut out: Vec<Dict> = Vec::new();
    for p in px.iter().filter_map(|p| p.as_dict()) {
        let Some(name) = p.get("name").filter(|n| n.as_str().is_some_and(|s| !s.is_empty())) else { continue };
        if out.iter().any(|q| q.at("name").py_eq(&name)) {
            continue;
        }
        let ck = super::corenet::custom_ck(&p);
        let used = others.iter().any(|o| {
            o.get("node").is_some_and(|n| n.py_eq(&name))
                && match o.get("ck") {
                    Some(V::Str(s)) => ck.as_deref() == Some(&*s),
                    _ => true,
                }
        });
        if used {
            out.push(p);
        }
    }
    out
}

/// 多设备时账号表的 custom：这台的自定义节点（mine，custom_fill 的结果）加上别的设备在用的（theirs）。同名的：一样（ck 相同）
/// 的只留一个；不一样的留别的设备的（它的账号正用着路由器上的那个），这台的不写、提示换个名字——这台用它的槽位带着这台的 ck，
/// 路由器上对不上就断开，不换出口
fn merged_custom(mine: Option<Dict>, theirs: Vec<Dict>) -> Option<Dict> {
    use super::corenet::{custom_ck, custom_payload};
    let mine = mine.and_then(|f| f.list("proxies")).map(|l| l.items()).unwrap_or_default();
    let mut px: Vec<Dict> = Vec::new();
    for p in mine.iter().filter_map(|p| p.as_dict()) {
        let name = p.at("name");
        match theirs.iter().find(|q| q.at("name").py_eq(&name)) {
            Some(q) if custom_ck(q) != custom_ck(&p) => {
                if !*RO {
                    err!(
                        "! 自定义节点「{}」和别的设备写进路由器、还在用的同名节点不是同一个，没有写：这台用它的账号经路由器会断开（不换出口）。换个名字重新加（cca node add），再让账号改走它",
                        name.py_str()
                    );
                }
            }
            _ => px.push(p),
        }
    }
    for q in theirs {
        if !px.iter().any(|p| p.at("name").py_eq(&q.at("name"))) {
            px.push(q);
        }
    }
    custom_payload(px)
}

/// 同步前（stdin 是回读的「accounts.yaml\n---CCA-OWN---\nowners」）：这台的自定义节点里，和别的设备在路由器上正用着的同名节点
/// 不是同一个的（ck 不一样），一行一个名字。bash 先给它们换个名字（node-rename）再合并：不然 merged_custom 只能不写这台的，
/// 这台用它的槽位断开，`select_all` 切不过去，经路由器启动时别的账号也会停下
pub fn cmd_custom_clashes(args: &[String]) -> R<()> {
    arity("cmd_custom_clashes", args, 0, 0)?;
    let c = cfg_load()?;
    let (acc_txt, own_txt) = read_two_parts();
    let parse = |t: &str| if t.is_empty() { None } else { json::loads(t).ok() };
    let acc = parse(&acc_txt).and_then(|a| a.as_dict());
    let racc = acc.as_ref().and_then(|a| a.list("accounts")).map(|l| l.items()).unwrap_or_default();
    let rown = parse(&own_txt).and_then(|o| o.as_dict()).unwrap_or_default();
    let theirs = others_custom(acc.as_ref().and_then(|a| a.get("custom")), &others_of(&racc, &rown, &device_id(&c)));
    let mine = super::corenet::custom_fill(&c).and_then(|f| f.list("proxies")).map(|l| l.items()).unwrap_or_default();
    for p in mine.iter().filter_map(|p| p.as_dict()) {
        let name = p.at("name");
        if theirs.iter().any(|q| q.at("name").py_eq(&name) && super::corenet::custom_ck(q) != super::corenet::custom_ck(&p)) {
            out!("{}", name.py_str());
        }
    }
    Ok(())
}

/// 别的设备的槽位 e（从回读的那一项 a 照抄的）：a 带着自定义节点的 ck 时照样带上（路由器按它核对，见 `custom_ck`）
fn keep_ck(e: Dict, a: &Dict) -> Dict {
    if let Some(ck) = a.get("ck").filter(|v| v.as_str().is_some()) {
        e.set("ck", ck);
    }
    e
}

/// 卸载时：路由器回读的 accounts.yaml + owners（stdin，用 ---CCA-OWN--- 隔开）里去掉我这台的槽位，保留别的设备的。
/// 还有别的设备 → 输出剩下的 accounts.yaml / ports / select / owners 四段（调用方推上去，撤掉我的那部分）；
/// 没有别的设备（或 owners 读不到）→ 只打印 EMPTY，调用方据此整体拆除路由器
pub fn cmd_router_evict(args: &[String]) -> R<()> {
    arity("cmd_router_evict", args, 0, 0)?;
    let c = ctx()?.0;
    let did = device_id(&c);
    let (acc_txt, own_txt) = read_two_parts();
    let parse = |t: &str| if t.is_empty() { None } else { json::loads(t).ok() };
    let racc = parse(&acc_txt).and_then(|a| a.as_dict()).and_then(|a| a.list("accounts")).map(|l| l.items()).unwrap_or_default();
    let rown = parse(&own_txt).and_then(|o| o.as_dict()).unwrap_or_default();
    let mut others = others_of(&racc, &rown, &did);
    if others.is_empty() {
        if !*RO {
            cfg_save(&c)?; // 落盘 device_id（懒生成的）
        }
        out!("EMPTY");
        return Ok(());
    }
    let top = others.iter().map(|x| py_int(&x.at("slot"))).max().expect("others 不是空的");
    let slots = slots_for(top);
    let mut nodes: Vec<V> = Vec::new();
    for n in others.iter().filter_map(|x| x.get("node")).filter(|n| n.truthy() && n.as_str() != Some("REJECT")) {
        if !nodes.iter().any(|x| x.py_eq(&n)) {
            nodes.push(n);
        }
    }
    let owners = Dict::new();
    for x in &others {
        let slot = x.at("slot").py_str();
        owners.set(slot.as_str(), rown.get(&slot).unwrap_or(V::None));
    }
    others.sort_by_key(|x| py_int(&x.at("slot")));
    let accounts: Vec<V> = others
        .iter()
        .map(|x| {
            V::Dict(keep_ck(
                dict! { "slot" => x.at("slot"), "name" => x.at("name"), "node" => x.get("node").unwrap_or(V::None) },
                x,
            ))
        })
        .collect();
    if !*RO {
        cfg_save(&c)?;
    }
    let payload = dict! { "base" => FIRST_PORT - 1, "slots" => slots, "nodes" => nodes, "accounts" => List::from_vec(accounts) };
    let rcustom = parse(&acc_txt).and_then(|a| a.as_dict()).and_then(|a| a.get("custom"));
    if let Some(f) = super::corenet::custom_payload(others_custom(rcustom, &others)) {
        payload.set("custom", f); // 留下的设备在用的自定义节点照样带着（钩子照它写回配置文件）
    }
    let rrelay = parse(&acc_txt).and_then(|a| a.as_dict()).and_then(|a| a.get("relay"));
    if let Some(r) = relay::evict_router(&c, rrelay.as_ref(), &did.py_str(), &devices_of(&others, &rown)) {
        payload.set("relay", relay::listed(r)); // 留下的设备的节点要经的中转也带着
    }
    print_sections(&payload, FIRST_PORT - 1, slots, &owners);
    Ok(())
}

/// stdin 是路由器上的节点列表（cca-router.sh nodes 的输出），原样输出，后面接上参考节点、可选节点里的自定义节点里路由器上
/// 还没有的：同步时路由器会补上它们，可选节点里先就选得到，改名跟随也不会把它们当成丢了。没读到节点时只原样输出
pub fn cmd_nodes_fill(args: &[String]) -> R<()> {
    arity("cmd_nodes_fill", args, 0, 0)?;
    let input = io::read_stdin_text();
    crate::out_raw!("{input}");
    let have = parse_node_list(&input);
    if have.is_empty() {
        return Ok(());
    }
    if !input.ends_with('\n') {
        crate::out_raw!("\n");
    }
    let names: Vec<String> = input
        .split('\n')
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(|f| f.len() > 1 && matches!(f[0], "P" | "G" | "C"))
        .map(|f| f[1].to_string())
        .collect();
    let col = |v: Option<V>| match v {
        None | Some(V::None) => String::new(),
        Some(v) => v.py_str().replace(['\t', '\n'], " "),
    };
    let mut more = fill_plan(&have, &names, policy_fill().as_ref()).0;
    let custom = super::corenet::custom_fill(&cfg_load()?).and_then(|f| f.list("proxies")).map(|l| l.items()).unwrap_or_default();
    for p in custom.iter().filter_map(|p| p.as_dict()) {
        let n = p.at("name").py_str();
        if !names.contains(&n) && !more.iter().any(|q| q.at("name").py_str() == n) {
            more.push(p);
        }
    }
    for p in more {
        let sni = p.get("servername").filter(|v| v.truthy()).or_else(|| p.get("sni"));
        let cols = [col(p.get("name")), col(p.get("type")), col(p.get("server")), col(p.get("port")), col(sni)];
        out!("P\t{}", cols.join("\t"));
    }
    Ok(())
}

/// 路由器上 cca-router.sh nodes 的输出 → [(名字, 摘要)]；只给名字的（读不到地址）摘要是空的
pub fn parse_node_list(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.split('\n') {
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] == "P" && f.len() > 1 && !f[1].is_empty() {
            let at = |i: usize| f.get(i).map(|s| V::from(*s));
            out.push((f[1].to_string(), node_fp(at(2), at(3), at(4), at(5))));
        }
    }
    out
}

/// 可选节点 n（记下的摘要 f）在节点列表 have=[(名字, 摘要)] 里现在叫什么：地址对上一个节点就是它（名字改没改都算，
/// 两个节点互换名字也认得出），对上好几个时同名的优先；地址对不上（换了服务器，或者以前没记摘要）再按名字。找不到返回空
pub fn node_match(n: &str, f: &V, have: &[(String, String)]) -> String {
    let cand: Vec<&str> =
        have.iter().filter(|(_, g)| f.truthy() && f.as_str() == Some(g.as_str())).map(|(m, _)| m.as_str()).collect();
    if cand.contains(&n) {
        return n.to_string();
    }
    if cand.len() == 1 {
        return cand[0].to_string();
    }
    if have.iter().any(|(m, _)| m == n) {
        n.to_string()
    } else {
        String::new()
    }
}

/// 各工具现在的账号表（文件不在、读不了、不是对象的跳过）
fn tables_on_disk() -> Vec<(&'static Tool, Dict)> {
    tools()
        .iter()
        .filter_map(|tool| {
            let table = if path::exists(&tool.table) { load_quiet(&tool.table) } else { None };
            Some((tool, table?.as_dict()?))
        })
        .collect()
}

/// 把改名 [(旧名, 新名)] 用到可选节点和各工具的账号表上（第三方 API 账号的 node 也改）。alias：按地址认出的改名，
/// 记下来（Team 的配置里还写着旧名字时靠它换算，见 node_alias）；用户自己选的代替节点不记，配置照样要求旧节点。
/// 返回 [(旧名, [受影响的账号])]
pub fn nodes_rename(c: &Dict, ren: &[(String, String)], alias: bool) -> R<Vec<(String, Vec<String>)>> {
    let to = |n: &str| ren.iter().find(|(o, _)| o == n).map(|(_, new)| new.as_str());
    let mut hit: Vec<(String, Vec<String>)> = ren.iter().map(|(o, _)| (o.clone(), Vec::new())).collect();
    for (tool, table) in tables_on_disk() {
        let mut changed = false;
        for (k, v) in table.items() {
            let n = node_of(&v);
            let Some(new) = to(&n) else { continue };
            match &v {
                V::Dict(d) => d.set("node", new),
                _ => table.set(k.clone(), new),
            }
            hit.iter_mut().find(|(o, _)| **o == *n).expect("ren 里的都在 hit 里").1.push(shown(tool, &k));
            changed = true;
        }
        if changed {
            save_json(&tool.table, &V::Dict(table), Some(0o600), true)?;
        }
    }
    let mut nodes: Vec<V> = Vec::new(); // list(dict.fromkeys(…))：换名后去重，保持先后
    for n in c.at("nodes").as_list().map(|l| l.items()).unwrap_or_default() {
        let n = match n.as_str().and_then(to) {
            Some(new) => V::from(new),
            None => n,
        };
        if !nodes.iter().any(|x| x.py_eq(&n)) {
            nodes.push(n);
        }
    }
    c.set("nodes", nodes);
    if alias {
        let r = c.dict("node_renames").map(|d| d.copy()).unwrap_or_default();
        for (o, n) in ren {
            r.pop(n); // 新名字以前是别的节点的旧名字：那条换算作废
            r.set(o.as_str(), n);
        }
        let items = r.items();
        let keep = items.len().saturating_sub(50);
        c.set("node_renames", Dict::from_pairs(items.into_iter().skip(keep)));
    }
    Ok(hit)
}

/// 节点 n 现在的摘要：自定义节点（own）照它自己的定义（路由器上同名的可能是别的节点：写不进去，账号的端口宁可断开），别的照
/// 节点列表 have=[(名字, 摘要)] 里叫这个名字的（是字典：同名的后一个盖掉前一个）。都没有是 None
pub fn node_fp_now(n: &str, have: &[(String, String)], own: &[Dict]) -> Option<V> {
    own.iter()
        .find(|p| p.str("name").is_some_and(|m| &*m == n))
        .map(|p| V::from(fill_fp(p)))
        .or_else(|| have.iter().rev().find(|(m, f)| m == n && !f.is_empty()).map(|(_, f)| V::from(f)))
}

/// 记下各可选节点现在的摘要（node_fp_now）；暂时找不到的保留以前记的（它回来了、或者改了名都还认得出）。have 是路由器上的
/// 节点列表（同步路由器时），没有路由器的机器上是内置代理的节点定义（对账时，corenet 的 nodes_track）
pub fn nodes_record(c: &Dict, have: &[(String, String)]) {
    let old = node_ids(c);
    let ids = Dict::new();
    let own = super::corenet::core_custom();
    for n in c.at("nodes").as_list().map(|l| l.strs()).unwrap_or_default() {
        if let Some(f) = node_fp_now(&n, have, &own).or_else(|| old.get(&n).filter(|v| v.truthy())) {
            ids.set(n, f);
        }
    }
    if ids.is_empty() {
        c.pop("node_ids");
    } else {
        c.set("node_ids", ids);
    }
}

/// 可选节点里路由器上已经没有、也没有谁要的：去掉。留着在哪儿都选不了，每次同步路由器还要逐个说一遍「路由器上没有节点」
/// （`router_rb`）。listed 是路由器上的节点列表，接着 Team 的配置带的、可选节点里的自定义节点里路由器上还没有的（`nodes-fill`：同步时
/// 会写进去）。没有路由器的机器上是对账时去掉的（corenet 的 `nodes_prune`）
///
/// - 路由器认得的名字不算没有：节点、策略组、内置出站，和 `router_rb` 的 known 一样（C 行是 ShellCrash 的自定义节点，当不了出口）
/// - 有谁要的不动（`nodes_wanted`），自定义节点也不动（`cca node rm` 才删）。收起来的账号不算：再给回来时用的是 Team 那时候要的节点，
///   Team 的配置带着它的定义就先加回来（`policy_nodes_fill`）；`cca restore` 卸载前放回账号表，只是为了退出登录，不看可选节点
/// - 拿不准时一个都不动：有账号在用的节点也找不到（多半是路由器临时换了一份配置，换回来它们就都在；给它换好了节点再看，见
///   `cmd_nodes_rename`），去掉就一个不剩，有 Team 的配置一时读不出来，有账号表读不了
///
/// 返回去掉的节点，存好了再说（`say_gone`）
fn nodes_gone(c: &Dict, listed: &str) -> Vec<String> {
    let known: HashSet<&str> = listed
        .split('\n')
        .filter_map(|l| l.strip_prefix("P\t").or_else(|| l.strip_prefix("G\t")))
        .filter_map(|l| l.split('\t').next())
        .chain(["DIRECT", "REJECT"])
        .collect();
    let own = super::corenet::custom_names();
    let lost = |n: &str| !known.contains(n) && !own.iter().any(|o| o == n);
    let nodes: Vec<String> = c.at("nodes").as_list().map(|l| l.strs().iter().map(|n| n.to_string()).collect()).unwrap_or_default();
    if !nodes.iter().any(|n| lost(n)) || node_users_all().iter().any(|(n, _)| lost(n)) {
        return Vec::new();
    }
    let table_of = |tool: &Tool| load_quiet(&tool.table).and_then(|t| t.as_dict());
    let Some(want) = super::corenet::nodes_wanted(c, table_of) else {
        return Vec::new();
    };
    let (gone, rest): (Vec<String>, Vec<String>) = nodes.into_iter().partition(|n| lost(n) && !want.contains(n));
    if gone.is_empty() || rest.is_empty() || !unreadable_grants().is_empty() {
        return Vec::new();
    }
    super::corenet::nodes_remove(c, &gone);
    gone
}

/// `nodes_gone` 去掉了的，合成一句说
fn say_gone(gone: &[String]) {
    if !gone.is_empty() {
        err!(
            "• 路由器上已经没有节点 {}，也没有账号在用：已从可选节点里去掉（要再用，在路由器上加回来后运行 cca router setup 选上）",
            gone.join("、")
        );
    }
}

/// 各工具的账号表里，每个节点被哪些账号用着（跨工具的显示名）
pub fn node_users_all() -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for (tool, table) in tables_on_disk() {
        for (k, v) in table.items() {
            let n = node_of(&v);
            if n.is_empty() {
                continue;
            }
            match out.iter_mut().find(|(x, _)| **x == *n) {
                Some((_, names)) => names.push(shown(tool, &k)),
                None => out.push((n.to_string(), vec![shown(tool, &k)])),
            }
        }
    }
    out
}

/// stdin 是路由器上的节点列表。可选节点改了名的（按服务器地址认），可选节点和各工具的账号表跟着改；路由器上没有了、也没有谁要的从
/// 可选节点里去掉（`nodes_gone`）；记下各可选节点的摘要。
/// stdout：每个改名一行 R<TAB>旧名<TAB>新名；找不到、又有账号在用的一行 L<TAB>旧名<TAB>用它的账号（顿号连起来）；去掉的一行 D<TAB>名字。
/// 没读到节点（路由器上的配置读不了）时什么都不改，返回 1。不经过 ctx：账号表这时可能正因为节点名对不上而校验不过
pub fn cmd_nodes_follow(args: &[String]) -> R<()> {
    arity("cmd_nodes_follow", args, 0, 0)?;
    let listed = io::read_stdin_text();
    let have = parse_node_list(&listed);
    if have.is_empty() {
        return exit(1);
    }
    let c = cfg_load()?;
    let sorted = json::Fmt::new().sort_keys();
    let before = json::dumps(&V::Dict(c.clone()), sorted);
    // 可选节点里不是字符串的项（手改坏的配置）在 Python 里只会进 lost、后面又查不到用它的账号：等于跳过
    // 自定义节点归 cca 自己管（同步时写进路由器）：不跟着路由器上的改名走，路由器上暂时没有也不算丢了
    let own = super::corenet::custom_names();
    let nodes: Vec<String> = c
        .at("nodes")
        .as_list()
        .map(|l| l.strs().iter().map(|n| n.to_string()).filter(|n| !own.contains(n)).collect())
        .unwrap_or_default();
    let mut ren: Vec<(String, String)> = Vec::new(); // 字典：同一个旧名字只有一条
    let mut lost: Vec<String> = Vec::new();
    for n in &nodes {
        let m = node_match(n, &node_ids(&c).get(n).unwrap_or_else(|| "".into()), &have);
        if m.is_empty() {
            lost.push(n.clone());
        } else if m != *n && !ren.iter().any(|(o, _)| o == n) {
            ren.push((n.clone(), m));
        }
    }
    // 不自动合并：认到的新名字同时是好几个旧名字的、或者是另一个还在用的可选节点（地址一样的两个节点没了一个）。
    // 这不是改名，自动改过去会让账号悄悄换到另一个节点上，交给用户选
    let unsafe_ones: Vec<String> = ren
        .iter()
        .filter(|(_, m)| ren.iter().filter(|(_, x)| x == m).count() > 1 || (nodes.contains(m) && !ren.iter().any(|(o, _)| o == m)))
        .map(|(o, _)| o.clone())
        .collect();
    for o in unsafe_ones {
        ren.retain(|(x, _)| *x != o);
        lost.push(o);
    }
    let hit = if ren.is_empty() { Vec::new() } else { nodes_rename(&c, &ren, true)? };
    let gone = nodes_gone(&c, &listed);
    nodes_record(&c, &have);
    let r = c.dict("node_renames").unwrap_or_default();
    for o in r.keys() {
        // 旧名字在路由器上又出现了（给了新节点）：那条换算作废
        if have.iter().any(|(n, _)| **n == *o) {
            r.pop(&o);
        }
    }
    if r.is_empty() {
        c.pop("node_renames");
    }
    if json::dumps(&V::Dict(c.clone()), sorted) != before {
        cfg_save(&c)?;
    }
    for (o, n) in &ren {
        let who = &hit.iter().find(|(x, _)| x == o).expect("ren 里的都在 hit 里").1;
        let also = if who.is_empty() { String::new() } else { format!("和 {} 的出口", who.join("、")) };
        err!("! 节点「{o}」在路由器上改名为「{n}」（服务器地址没变）：可选节点{also}已跟着改");
        out!("R\t{o}\t{n}");
    }
    let users = node_users_all();
    for o in &lost {
        if let Some((_, names)) = users.iter().find(|(n, _)| n == o) {
            out!("L\t{}\t{}", o, names.join("、"));
        }
    }
    say_gone(&gone);
    for n in &gone {
        out!("D\t{n}");
    }
    Ok(())
}

/// 可选节点 old 在路由器上找不到了，用户选了 new 代替（stdin 是路由器上的节点列表）：可选节点和账号表跟着改。有账号在用的都找得到了，
/// 没有谁要的这时去掉（`nodes_gone`）
pub fn cmd_nodes_rename(args: &[String]) -> R<()> {
    arity("cmd_nodes_rename", args, 2, 2)?;
    let listed = io::read_stdin_text();
    let have = parse_node_list(&listed);
    if !have.iter().any(|(n, _)| *n == args[1]) {
        return die(format!("路由器上没有节点「{}」", args[1]));
    }
    let c = cfg_load()?;
    nodes_rename(&c, &[(args[0].clone(), args[1].clone())], false)?;
    let gone = nodes_gone(&c, &listed);
    nodes_record(&c, &have);
    cfg_save(&c)?;
    say_gone(&gone);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::corenet::custom_ck;

    fn px(name: &str, user: &str) -> Dict {
        dict! { "name" => name, "type" => "socks5", "server" => "gw.example.com", "port" => 1080, "username" => user, "password" => "x" }
    }

    fn names(f: &Option<Dict>) -> Vec<String> {
        f.as_ref()
            .and_then(|f| f.list("proxies"))
            .map(|l| l.items())
            .unwrap_or_default()
            .iter()
            .map(|p| p.as_dict().unwrap().at("name").py_str())
            .collect()
    }

    /// 别的设备在用的自定义节点照样带着：槽位的 ck 是它、或者没带 ck（旧版 cca 丢了）；ck 不是它的、没人用的不带
    #[test]
    fn others_custom_keeps_what_other_devices_use() {
        let (home, spare) = (px("Home IP", "b"), px("Spare", "b"));
        let rcustom = V::Dict(dict! { "id" => "x", "proxies" => vec![V::Dict(home.clone()), V::Dict(spare)] });
        let slot = |ck: Option<String>| {
            let o = dict! { "slot" => 3, "name" => "dev2", "node" => "Home IP" };
            if let Some(ck) = ck {
                o.set("ck", ck);
            }
            o
        };
        let got = |o: Dict| others_custom(Some(rcustom.clone()), &[o]).iter().map(|p| p.at("name").py_str()).collect::<Vec<_>>();
        assert_eq!(got(slot(custom_ck(&home))), ["Home IP"]);
        assert_eq!(got(slot(None)), ["Home IP"]);
        assert!(got(slot(Some("0000000000000000".into()))).is_empty());
        assert!(others_custom(None, &[slot(None)]).is_empty());
    }

    /// 同名的：一样的只留一个；不一样的留别的设备在用的，这台的不写
    #[test]
    fn merged_custom_prefers_what_other_devices_use() {
        let mine = |ps: Vec<Dict>| crate::cmd::corenet::custom_payload(ps);
        let theirs = vec![px("Home IP", "b")];
        let got = merged_custom(mine(vec![px("Home IP", "a"), px("Office", "a")]), theirs.clone());
        assert_eq!(names(&got), ["Office", "Home IP"]);
        let home = got.as_ref().unwrap().list("proxies").unwrap().items()[1].as_dict().unwrap();
        assert_eq!(home.at("username").py_str(), "b");
        assert_eq!(names(&merged_custom(mine(vec![px("Home IP", "b")]), theirs.clone())), ["Home IP"]);
        assert_eq!(names(&merged_custom(None, theirs)), ["Home IP"]);
        assert!(merged_custom(None, Vec::new()).is_none());
    }
}
