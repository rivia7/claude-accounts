//! 对账：校验账号表、照 Team 的配置改、分配端口，以及每条命令开头的 `ctx()`。
//! 对应 PY_SRC 的 `reconcile` 到 `slot_nodes`。

use super::base::*;
use super::model::*;
use super::policy::*;
use super::tool::{acct_json_cached, acct_json_store, t, tools, Tool};
use crate::dict;
use crate::py::fs::{load_json, load_quiet, save_json};
use crate::py::num::ceil_to;
use crate::py::obj::{str_list, Dict, List, V};
use crate::py::path;
use crate::py::R;
use crate::re;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// 端口这类值当整数看（`isinstance(p, int)`：布尔值在 Python 里也是 int）
fn int_value(v: &V) -> Option<i64> {
    match v {
        V::Int(i) => Some(*i),
        V::Bool(b) => Some(*b as i64),
        _ => None,
    }
}

/// 校验一个工具的账号表；给走节点的账号分配固定端口（直连的第三方 API 账号不占端口），回收已删除账号的端口。
/// reserved 是别的工具占着的端口（大家共用一个端口池），不分给这张表。返回错误列表。
/// 只改了别名的账号按邮箱（第三方 API 账号按 id）认出来：端口和"上次使用"跟着走。
/// 映射（各个 Team 给这台设备的配置合起来：policy_raw）里有的官方账号，节点和映射不一致时改回映射的节点（写回账号表，
/// 说一声）；映射里有、这台机器上还没有的加进来（policy_merge，这台机器自己的账号不动），Team 管的别名一起分（team_names：新加的、
/// 还没有别名的补上，管理员改了 Team 给的别名、这台设备上没自己改过的跟着改，撞了的照先后分）；Team 加进来的账号，Team 不再给了
/// 就收起来（team_park）：每条命令都经过这里，添加、cca edit、启动、同步前都管得到
pub fn reconcile(c: &Dict, table: &Dict, tool: &Tool, reserved: &HashSet<i64>) -> R<Vec<String>> {
    let st = tool.state(c, true);
    let added = policy_merge(c, table, tool);
    let who = |k: &str| by_whom(tool, &parse_key(k).1);
    let parked_now = team_park(table, tool, &st, &added);
    // 收起来的账号又在账号表里了（Team 又给了、照配置加回来了，或者用户自己加回来了）：不再算收起来的
    if let Some(p) = st.dict("parked") {
        let ids: HashSet<String> = table.keys().iter().map(|k| acct_id(k, tool)).collect();
        for aid in p.keys() {
            if ids.contains(&*aid) {
                p.pop(&aid);
            }
        }
        if p.is_empty() {
            st.pop("parked");
        }
    }
    // 这台设备本来就有的账号 Team 不再给了：不自动收，记下来问（team_drop；要在 team_names 之前：让出别名的记录那时就去掉了）
    team_drop(table, tool, &st);
    // 别名一起分（team_names）：刚加进来的、只写邮箱的、照 Team 给的用着的，和 Team 起的、现在没人给的让出来的
    let names = team_names(c, table, tool, &st, &added);
    // 刚加进来的账号只说一句「添加了」，用分好别名以后的键（用的是「Team 的名字-别名」时为什么接在后面）
    let fresh: HashSet<String> = added.iter().map(|k| acct_id(k, tool)).collect();
    for k in &added {
        let aid = acct_id(k, tool);
        let k = table.keys().into_iter().find(|now| acct_id(now, tool) == aid).map_or_else(|| k.clone(), |now| now.to_string());
        let why = names.iter().find(|n| acct_id(&n.new, tool) == aid).map_or("", |n| n.why.as_str());
        let node = table.at(&k);
        notice(
            "policy_added",
            &format!("• 按{}添加了 {} 账号 {}，出口 {}{why}", who(&k), tool.label, label_of(&k), node.py_str()),
            dict! { "tool" => tool.name, "key" => &k, "node" => node },
        );
    }
    for n in names.iter().filter(|n| !fresh.contains(&acct_id(&n.old, tool))) {
        let team = super::team::grant_name(&n.tid).unwrap_or_else(|| "Team".to_string());
        let alias = parse_key(&n.new).0;
        let said = match &n.yielded_to {
            Some(to) => {
                let old = label_of(&n.old);
                format!(
                    "• {} 账号 {old}{}的别名原本由 Team 设置，现在没有 Team 再为它设置别名：已按「{team}」的配置让给 {}，这个账号改为只显示邮箱（登录、资料和端口不变）",
                    tool.label,
                    label_gap(&old),
                    label_of(to)
                )
            }
            None if parse_key(&n.old).0.is_empty() => {
                format!("• 已按{}，为 {} 账号 {} 设置别名 {alias}{}", who(&n.new), tool.label, n.old, n.why)
            }
            None => {
                let old = label_of(&n.old);
                format!("• 已按「{team}」的配置，将 {} 账号 {old}{}的别名改为 {alias}{}", tool.label, label_gap(&old), n.why)
            }
        };
        notice("policy_alias", &said, dict! { "tool" => tool.name, "key" => &n.new, "old_key" => &n.old });
    }
    // Team 给的账号照 Team 的列表排在一起（别名分好以后：键都是最后的样子）
    let sorted = team_sort(c, table, tool, &st);
    // 邮箱助手只在 Mac 上有：别处不说转发中转的事（三种工具都有邮箱助手：各说各的，说过的记在各自的状态里）
    if !tool.mail_rules.is_empty() && cfg!(target_os = "macos") {
        team_forwarders_say(&st, tool);
    }
    let pm = policy_map(tool, Some(c));
    let pinned = |k: &str| pm.get(&parse_key(k).1.to_lowercase());
    let fixed: Vec<Rc<str>> = table
        .items()
        .into_iter()
        .filter(|(k, v)| !is_api(v) && pinned(k).is_some_and(|want| !want.py_eq(v)))
        .map(|(k, _)| k)
        .collect();
    for k in &fixed {
        let want = pinned(k).expect("上面刚查过");
        let old = table.at(k);
        notice(
            "policy_pinned",
            &format!("! {} 的出口按{}固定为 {}（账号表里写的是 {}，已改回）", label_of(k), who(k), want.py_str(), old.py_str()),
            dict! { "tool" => tool.name, "key" => k, "node" => &want, "old_node" => old },
        );
        table.set(k.clone(), want);
    }
    if (!fixed.is_empty() || !added.is_empty() || !names.is_empty() || parked_now || sorted) && !*RO {
        save_json(&tool.table, &V::Dict(table.clone()), Some(0o600), true)?;
    }
    let errs = table_problems(c, table, tool, &pm);
    // 第三方 API 账号的键 → 账号目录名，记在 config.json：改过不止一次别名也认得出旧的端口和"上次使用"
    let known = st.dict("api_ids").unwrap_or_default();
    let known_id = |k: &str| known.get(k).filter(|v| v.truthy()).map(|v| v.py_str()).unwrap_or_else(|| acct_id(k, tool));
    let old = st.dict("ports").unwrap_or_default();
    let by_id: Vec<(String, V)> = old.items().iter().map(|(k, p)| (known_id(k), p.clone())).collect();
    // by_id 是字典：同一个 id 后写的盖掉先写的
    let by_id_get = |id: &str| by_id.iter().rev().find(|(i, _)| i == id).map(|(_, p)| p.clone());
    let wanted: Vec<Rc<str>> = table.items().into_iter().filter(|(_, v)| !node_of(v).is_empty()).map(|(k, _)| k).collect();
    let ports = Dict::new();
    let mut used = reserved.clone();
    for k in &wanted {
        let p = old.get(k).filter(|v| v.truthy()).or_else(|| by_id_get(&acct_id(k, tool)));
        if let Some(p) = p {
            if let Some(n) = int_value(&p) {
                if !used.contains(&n) {
                    ports.set(k.clone(), p);
                    used.insert(n);
                }
            }
        }
    }
    for k in &wanted {
        if !ports.has(k) {
            let mut p = FIRST_PORT;
            while used.contains(&p) {
                p += 1;
            }
            ports.set(k.clone(), p);
            used.insert(p);
        }
    }
    st.set("ports", ports);
    let last = st.get("last").unwrap_or(V::None);
    // st.get("last") not in t：列表、字典不能当键查（原来是没人接的 TypeError）
    if last.is_list() || last.is_dict() {
        panic!("TypeError: unhashable type（config.json 里的 last 是 {}）", last.py_repr());
    }
    if !last.as_str().is_some_and(|s| table.has(s)) {
        let lid = match last.as_str() {
            Some(s) if !s.is_empty() => known_id(s),
            // 不是文字又不是空的（数字、true）：原来 acct_id 拿它当文字用，是没人接的 TypeError
            None if last.truthy() => {
                panic!("TypeError: expected string or bytes-like object（config.json 里的 last 是 {}）", last.py_repr())
            }
            _ => String::new(),
        };
        let found = table.keys().into_iter().find(|k| acct_id(k, tool) == lid);
        st.set("last", found.map_or(V::from(""), V::from));
    }
    let now = Dict::new();
    for (k, v) in table.items() {
        if is_api(&v) {
            now.set(k.clone(), acct_id(&k, tool));
        }
    }
    if !now.is_empty() || !known.is_empty() {
        st.set("api_ids", now);
    }
    Ok(errs)
}

/// 提示里说是哪个 Team：读得出名字的写「名字」，读不出来的（退出了那个 Team）写「Team 」（后面直接接「不再为这台设备分配……」）
fn team_who(tid: &str) -> String {
    match super::team::grant_name(tid).filter(|n| !n.is_empty()) {
        Some(n) => format!("「{n}」"),
        None => "Team ".to_string(),
    }
}

/// Team 加进来的账号（工具状态里的 `team_added`：{账号目录名: Team 的编号}，policy_merge 照 Team 的配置加的才记；这台机器本来就有的
/// 账号不记，Team 只管它的节点）：映射里没有它了——管理员不再给这台设备、退出了那个 Team、被移除了——就收起来（记进 `parked`、
/// 从账号表去掉；登录目录、钥匙串不动，再给回来时 policy_merge 照原来的键加回来，不用重新登录）。正开着命令行会话的先不收
/// （会话收尾时要找得到账号），下一条命令再看。返回账号表改了没有
fn team_park(table: &Dict, tool: &Tool, st: &Dict, added: &[String]) -> bool {
    let by = st.dict("team_added").unwrap_or_default();
    if added.is_empty() && by.is_empty() {
        return false; // 没有 Team 加的账号（没用 Team 的机器都是这样）：什么都不用读
    }
    let src = policy_sources(tool);
    for k in added {
        if let Some(tid) = src.str(&parse_key(k).1.to_lowercase()) {
            by.set(acct_id(k, tool), &*tid);
        }
    }
    let mut changed = false;
    for (aid, tid) in by.items() {
        let Some(k) = table.keys().into_iter().find(|k| acct_id(k, tool) == *aid) else {
            by.pop(&aid); // 用户自己删掉了
            continue;
        };
        // 映射里还有它；或者那个 Team 的配置一时读不出来（说不准还给不给）：不动
        if src.has(&parse_key(&k).1.to_lowercase()) || !super::team::grant_settled(&tid.py_str()) {
            continue;
        }
        let running = {
            let _using = super::tool::Using::tool(tool); // 会话的登记按当前的工具找：对账时是一个个工具轮着来的
            let marks = crate::cmd::session::cli_marks(&k);
            let pids: Vec<i64> = marks.iter().map(|m| m.at("pid").as_int().unwrap_or(0)).collect();
            !marks.is_empty() && crate::cmd::session::cli_view(&marks, &crate::cmd::session::proc_starts(&pids)).truthy("running")
        };
        let who = team_who(&tid.py_str());
        if running {
            notice(
                "team_busy",
                &format!(
                    "! {who}不再为这台设备分配 {} 账号 {}，但它还有命令行会话在运行，会话结束后再从账号列表中移除",
                    tool.label,
                    label_of(&k)
                ),
                dict! { "tool" => tool.name, "key" => &*k },
            );
            continue;
        }
        let parked = st.dict("parked").unwrap_or_default();
        parked.set(&*aid, dict! { "key" => &*k, "node" => table.at(&k), "team" => tid }); // team：哪个 Team 加的（和 3.6.0 以前关掉共享时收起来的分开）
        st.set("parked", parked);
        table.pop(&k);
        by.pop(&aid);
        changed = true;
        notice(
            "team_parked",
            &format!(
                "• {who}不再为这台设备分配 {} 账号 {}，已从账号列表中移除（登录信息仍保留，重新分配时无需再次登录）",
                tool.label,
                label_of(&k)
            ),
            dict! { "tool" => tool.name, "key" => &*k },
        );
    }
    if by.is_empty() {
        st.pop("team_added");
    } else {
        st.set("team_added", by);
    }
    changed
}

/// 这台设备本来就有的账号（不是 Team 加进来的：team_added 里没有）Team 给着的时候记在工具状态的 `team_given`（{账号目录名: {"team": Team 的编号,
/// "name": Team 的名字}}，3.9.6 起）。Team 不再给了——映射里没有它了（管理员去掉了它、不再给这台设备，退出了那个 Team、被移除了），那个 Team
/// 又说得准（grant_settled）——不像 Team 加进来的那样自动收起来（team_park）：账号留在账号表里，记进 `team_dropped`（{账号目录名: {"team", "name"}}），
/// 说一声（notice team_dropped），等用户定删除还是保留（cmd::team::cmd_team_dropped、bash 的 team_dropped：终端里 cca team dropped，App、手机上照
/// _gui state 账号的 team_dropped 问）。定了保留的那一项记上 "kept": true（以后不再问，账号就是这台设备自己的了）；定了删除的照 cca rm 删掉（不在账号表里了，
/// 记录照下面去掉）；3.9.17 以前的 App、手机请的移出（park）换进 team_added，team_park 照常移出。
/// 又给了：team_dropped 里的去掉，照旧记进 team_given；账号不在账号表里了（删掉了、移出了）：记录都去掉。3.9.5 及以前没有 team_given：映射里没有了、
/// 认得出别名是哪个 Team 起的也当那个 Team 不再给了（given_before；有 Team 的配置一时读不出来时不这样认：说不准还给不给）
fn team_drop(table: &Dict, tool: &Tool, st: &Dict) {
    let (given, dropped) = (st.dict("team_given").unwrap_or_default(), st.dict("team_dropped").unwrap_or_default());
    let names = st.dict("team_alias").unwrap_or_default();
    let gs = super::team::grants();
    if gs.is_empty() && given.is_empty() && dropped.is_empty() {
        return; // 没用 Team 的机器：什么都不用读
    }
    let added = st.dict("team_added").unwrap_or_default();
    let src = policy_sources(tool);
    let ids: HashSet<String> = table.keys().iter().map(|k| acct_id(k, tool)).collect();
    for rec in [&given, &dropped] {
        for aid in rec.keys() {
            if !ids.contains(&*aid) {
                rec.pop(&aid);
            }
        }
    }
    let mut sure: Option<bool> = None; // 没有一时读不出来的 Team 配置（用到才查）
    for (k, v) in table.items() {
        let (a, e) = parse_key(&k);
        let el = e.to_lowercase();
        if is_api(&v) || el.is_empty() {
            continue;
        }
        let aid = acct_id(&k, tool);
        if added.has(&aid) {
            continue; // Team 加进来的：team_park 收
        }
        if let Some(tid) = src.str(&el) {
            let now = dict! { "team" => &*tid, "name" => super::team::grant_name(&tid).unwrap_or_default() };
            if !given.get(&aid).is_some_and(|g| g.py_eq(&V::Dict(now.clone()))) {
                given.set(&*aid, now);
            }
            dropped.pop(&aid);
            continue;
        }
        if dropped.has(&aid) {
            continue; // 记下了：还没定的、定了留着的
        }
        let from = match given.dict(&aid) {
            Some(g) => {
                let tid = g.str("team").map(|s| s.to_string()).unwrap_or_default();
                if !super::team::grant_settled(&tid) {
                    continue; // 那个 Team 的配置一时读不出来：说不准还给不给
                }
                given.pop(&aid);
                Some((tid, g.str("name").map(|s| s.to_string()).unwrap_or_default()))
            }
            None if *sure.get_or_insert_with(|| super::team::unreadable_grants().is_empty()) => {
                given_before(&gs, names.dict(&aid), &a)
            }
            None => None,
        };
        let Some((tid, name)) = from else { continue };
        dropped.set(&*aid, dict! { "team" => tid.as_str(), "name" => name.as_str() });
        let who = if name.is_empty() { "Team ".to_string() } else { format!("「{name}」") };
        notice(
            "team_dropped",
            &format!(
                "! {who}不再为这台设备分配 {} 账号 {}。它原本就在这台设备上，暂时留在账号列表中；运行 cca team dropped 可以选择删除或保留",
                tool.label,
                label_of(&k)
            ),
            dict! { "tool" => tool.name, "key" => &*k, "team" => tid.as_str(), "team_name" => name.as_str() },
        );
    }
    for (key, rec) in [("team_given", given), ("team_dropped", dropped)] {
        if rec.is_empty() {
            st.pop(key);
        } else {
            st.set(key, rec);
        }
    }
}

/// 3.9.5 及以前没有 team_given：Team 不再给了的这台设备本来就有的账号，别名（alias）认得出是哪个 Team 起的才当是那个 Team 不再给的，返回
/// (Team 的编号, 名字)；认不出的当这台设备自己的，不问。team_alias 里记着、没自己改过的（rec：成员设备上 Team 起的别名都记着）照记着的选了的
/// Team、或者记着的（用着的）是哪个 Team 照位置编的「Team 的名字-N」认；没有记录的只认管理员这台设备上它自己的 Team 照位置编的（以前管理员
/// 这台不记它自己的 Team 给的）
fn given_before(gs: &[super::team::Grant], rec: Option<Dict>, alias: &str) -> Option<(String, String)> {
    if alias.is_empty() {
        return None;
    }
    let found = match rec.filter(|r| r.str("a").as_deref() == Some(alias)) {
        Some(r) => {
            let (tid, t) =
                (r.str("tid").map(|s| s.to_string()).unwrap_or_default(), r.str("t").map(|s| s.to_string()).unwrap_or_default());
            gs.iter()
                .find(|g| g.id == tid)
                .or_else(|| gs.iter().find(|g| team_numbered(&t, &g.name) || team_numbered(alias, &g.name)))
        }
        None => gs.iter().find(|g| g.admin && team_numbered(alias, &g.name)),
    };
    found.map(|g| (g.id.clone(), g.name.clone()))
}

/// Team 不再分配、还没定删除还是保留的账号（team_drop 记下的、没有 "kept" 的）：{账号目录名: {"team": 编号, "name": Team 的名字}}
pub fn team_dropped_open(st: &Dict) -> Dict {
    let out = Dict::new();
    for (aid, d) in st.dict("team_dropped").unwrap_or_default().items() {
        if let Some(d) = d.as_dict().filter(|d| !d.truthy("kept")) {
            out.set(&*aid, d);
        }
    }
    out
}

/// Team 给的账号照 Team 的列表（team_order：先加入的 Team 在前，各个 Team 里照管理员列表的先后——默认的别名照它编号）排成一块，放在原来第一个
/// Team 给的账号的位置；这台设备自己的账号先后不动（3.9.6 起）。排过的先后记在工具状态的 `team_order`（[账号目录名…]，只有账号表里有的）：
/// 这一份没变（Team 加、去掉、挪动了这台设备的账号才变）就不再排，用户自己调的先后（cca reorder、App 里拖）留着。排之前记下 order_base（和
/// cca reorder 一样：端口池、路由器的摘要、启动器和头像的颜色照原来的先后，见 base_order）。返回账号表的先后改了没有
fn team_sort(c: &Dict, table: &Dict, tool: &Tool, st: &Dict) -> bool {
    let order = team_order(tool);
    if order.is_empty() && !st.has("team_order") {
        return false; // 没有 Team 给的账号（没用 Team 的机器都是这样）
    }
    let rank: HashMap<&str, usize> = order.iter().enumerate().map(|(i, e)| (&**e, i)).collect();
    let keys = table.keys();
    let rank_of = |k: &str| (!is_api(&table.at(k))).then(|| rank.get(parse_key(k).1.to_lowercase().as_str()).copied()).flatten();
    let mut team: Vec<(usize, Rc<str>)> = keys.iter().filter_map(|k| rank_of(k).map(|r| (r, k.clone()))).collect();
    if team.is_empty() {
        st.pop("team_order");
        return false;
    }
    team.sort_by_key(|(r, _)| *r);
    let sig: Vec<String> = team.iter().map(|(_, k)| acct_id(k, tool)).collect();
    if st.list("team_order").is_some_and(|h| h.strs().iter().map(|s| &**s).eq(sig.iter().map(String::as_str))) {
        return false; // 排过了，Team 的列表没变：用户调过的先后留着
    }
    st.set("team_order", str_list(sig));
    let mut out: Vec<Rc<str>> = Vec::with_capacity(keys.len());
    let mut placed = false;
    for k in &keys {
        if rank_of(k).is_none() {
            out.push(k.clone());
        } else if !placed {
            out.extend(team.iter().map(|(_, k)| k.clone()));
            placed = true;
        }
    }
    if out == keys {
        return false;
    }
    let base: Vec<String> = base_order(c, table, tool).iter().map(|k| acct_id(k, tool)).collect();
    st.set("order_base", str_list(base));
    let items: Vec<(Rc<str>, V)> = out.iter().map(|k| (k.clone(), table.at(k))).collect();
    table.clear();
    for (k, v) in items {
        table.set(k, v);
    }
    notice(
        "team_sorted",
        &format!("• 已按 Team 的列表重新排列 {} 账号（Team 分配的账号排在一起）", tool.label),
        dict! { "tool" => tool.name },
    );
    true
}

/// 账号表的问题（只看，不改）：reconcile、表单都用它
pub fn table_problems(c: &Dict, table: &Dict, tool: &Tool, pm: &Dict) -> Vec<String> {
    let mut errs = Vec::new();
    let (emails, aliases, ids) = (Dict::new(), Dict::new(), Dict::new());
    let nodes = c.at("nodes");
    let node_list = nodes.as_list();
    if !nodes.truthy() && table.values().iter().any(|v| !node_of(v).is_empty() || !is_api(v)) {
        errs.push("config.json 里还没有可选节点（nodes）：运行 cca router setup 从路由器的节点里选".to_string());
    }
    for (k, v) in table.items() {
        if !KEY_RE.matches(&k) {
            errs.push(format!("「{k}」：不能含空格、引号或反斜杠，最长 100 个字符"));
        }
        let (a, e) = parse_key(&k);
        if e.is_empty() && re!("[()（）]").found(&k) {
            errs.push(format!("「{k}」：括号里应该是登录邮箱，例如 主号(name@example.com)"));
        }
        if !e.is_empty() {
            let el = e.to_lowercase();
            if let Some(first) = emails.get(&el) {
                errs.push(format!("邮箱 {} 同时出现在「{}」和「{}」里", e, first.py_str(), k));
            }
            emails.setdefault(&el, &k);
        }
        if !a.is_empty() {
            if let Some(first) = aliases.get(&a) {
                errs.push(format!("别名「{}」同时用在「{}」和「{}」上", a, first.py_str(), k));
            }
            aliases.setdefault(&a, &k);
        }
        match &v {
            V::Dict(d) => errs.extend(api_problems(c, &k, d, tool).into_iter().map(|m| format!("「{k}」：{m}"))),
            V::Str(s) if !s.is_empty() => {
                if nodes.truthy() && !in_nodes(&node_list, s) {
                    let all = join_names(&nodes);
                    errs.push(if !e.is_empty() && pm.has(&e.to_lowercase()) {
                        format!(
                            "{k}：{}要求它走「{s}」，可这个节点不在可选列表（{all}）。cca edit 改不了它：\
                             运行 cca router setup 重新选可选节点（路由器上也没有这个节点的话，请联系 Team 的管理员）",
                            by_whom(tool, &e)
                        )
                    } else {
                        format!("{k}：节点「{s}」不在可选列表（{all}）")
                    });
                }
            }
            _ => errs.push(format!("{k}：节点必须是非空字符串")),
        }
        let i = acct_id(&k, tool);
        if let Some(first) = ids.str(&i) {
            // 官方账号的邮箱重复上面已经报过
            if is_api(&v) || is_api(&table.at(&first)) {
                errs.push(format!("「{first}」和「{k}」会用同一个账号目录（id 或邮箱重复了）"));
            }
        }
        ids.setdefault(&i, &k);
    }
    errs
}

/// Team 的配置要用、还不在可选节点里的节点，是 Team 的配置带着的（同步时 cca 把它写进路由器的配置）：自动加进
/// 可选节点、记下摘要，说一声，配置里的账号随后就能加进来。还没有可选节点（没配置路由器）、这台机器删掉过的账号不算。
/// server：服务器上导入 Team 的配置带的节点（不用路由器的服务器，见 cmd_nodes_import）：还没有可选节点也加，
/// 配置指定的安装节点也加，不说（bash 汇总成一句）。返回加进来的节点
pub fn policy_nodes_fill(c: &Dict, server: bool) -> Vec<String> {
    let Some(f) = policy_fill() else {
        return Vec::new();
    };
    if !(c.truthy("nodes") || server) {
        return Vec::new();
    }
    let proxies: Vec<Dict> = f.list("proxies").unwrap_or_default().items().iter().filter_map(|p| p.as_dict()).collect();
    let fp: Vec<(String, String)> = proxies.iter().map(|p| (p.at("name").py_str(), fill_fp(p))).collect();
    // fp 是字典：同名的后一个盖掉前一个
    let fp_of = |n: &str| fp.iter().rev().find(|(x, _)| x == n).map(|(_, g)| g.clone());
    let have: Vec<String> = c.list("nodes").unwrap_or_default().strs().iter().map(|s| s.to_string()).collect();
    let mut want: Vec<(String, Vec<String>)> = Vec::new();
    let inst = if server { policy_install_node() } else { String::new() };
    if fp_of(&inst).is_some() && !have.contains(&inst) {
        want.push((inst, Vec::new()));
    }
    for tool in tools() {
        let skip: HashSet<String> = match tool.state(c, false).get("policy_skip") {
            Some(V::List(l)) => l.strs().iter().map(|s| s.to_string()).collect(),
            _ => HashSet::new(),
        };
        for (e, n) in policy_map(tool, Some(c)).items() {
            let n = n.py_str();
            if fp_of(&n).is_some() && !have.contains(&n) && !skip.contains(&*e) {
                match want.iter_mut().find(|(x, _)| *x == n) {
                    Some((_, who)) => who.push(e.to_string()),
                    None => want.push((n, vec![e.to_string()])),
                }
            }
        }
    }
    for (n, who) in &want {
        let nodes = c.list("nodes").map(|l| l.items()).unwrap_or_default();
        c.set("nodes", List::from_vec(nodes.into_iter().chain([V::from(n)]).collect()));
        let g = fp_of(n).expect("want 里的都在 fp 里");
        if !g.is_empty() {
            let ids = node_ids(c).copy();
            ids.set(n.as_str(), g);
            c.set("node_ids", ids);
        }
        if !server {
            notice(
                "nodes_filled",
                &format!("• {}：它在 Team 的配置带的节点里（同步时写进路由器的配置），已加进可选节点", filled_who(who, n)),
                dict! { "node" => n },
            );
        }
    }
    want.into_iter().map(|(n, _)| n).collect()
}

/// nodes_filled 那句话的前半：哪几个 Team 的配置要这些账号走这个节点（Team 的名字一时读不出来时是「Team 的配置」）
fn filled_who(who: &[String], n: &str) -> String {
    let teams: HashSet<String> = tools()
        .iter()
        .flat_map(|t| policy_sources(t).items())
        .filter(|(e, _)| who.iter().any(|w| **w == **e))
        .filter_map(|(_, tid)| super::team::grant_name(&tid.py_str()))
        .collect();
    if teams.is_empty() {
        format!("Team 的配置要 {} 走节点 {n}", who.join("、"))
    } else {
        let mut names: Vec<String> = teams.into_iter().collect();
        names.sort();
        format!("「{}」的配置要 {} 走节点 {n}", names.join("」「"), who.join("、"))
    }
}

/// 各工具的账号表一起对账（大家共用一个端口池）：各自已有的端口不动，新端口避开别的工具占着的。
/// 账号表读不了的工具不对账，它记着的端口照样留着。Team 的配置要的节点先加进可选节点（policy_nodes_fill）
pub fn reconcile_all(c: &Dict) -> R<()> {
    for tool in tools() {
        tool.clear_errs();
    }
    // 时区跟出口只给新加的账号默认开：已有的账号记进 exit_tz_off，只做一次（要在照 Team 的配置加账号之前，session.rs 的 exit_tz_old_off）
    crate::cmd::session::exit_tz_old_off(c);
    policy_nodes_fill(c, false);
    for tool in tools() {
        let Some(table) = tool.tab() else { continue };
        let mut reserved = HashSet::new();
        for other in tools().iter().filter(|o| o.kind != tool.kind) {
            if let Some(ports) = other.state(c, false).dict("ports") {
                reserved.extend(ports.values().iter().filter_map(int_value));
            }
        }
        let errs = reconcile(c, &table, tool, &reserved)?;
        tool.set_errs(errs);
    }
    // 没有路由器的机器上，可选节点里哪儿都没有定义、也没有谁要的去掉（和上面补节点相对；账号表都对完了才看得准谁在用）
    crate::cmd::corenet::nodes_prune(c);
    // 没有路由器的机器上，照内置代理的节点定义记下各可选节点现在的摘要（有路由器的机器在同步路由器时照路由器上的记）：
    // Team 改了节点的定义，记下的跟着变
    crate::cmd::corenet::nodes_track(c);
    Ok(())
}

/// 每条要看账号表的命令的开头：读 config.json 和各张账号表、对账，有变化（而且不是只读）就把 config.json 存回去。
/// 返回 (配置, 当前工具的账号表, 这张表的问题)
pub fn ctx() -> R<(Dict, Dict, Vec<String>)> {
    let c = cfg_load()?;
    tables_load()?;
    reconcile_all(&c)?;
    cfg_clean(&c);
    if !*RO && !load_json(&CFG)?.is_some_and(|on_disk| V::Dict(c.clone()).py_eq(&on_disk)) {
        cfg_save(&c)?;
    }
    Ok((c, t().tab().expect("tables_load 读了当前工具的表"), t().errs()))
}

/// 没有 Codex 账号时不在 config.json 里留下空的 codex 一节：只有 Claude 账号时 config.json 和以前一样
pub fn cfg_clean(c: &Dict) {
    for tool in tools() {
        let Some(key) = tool.state_key else { continue };
        if let Some(s) = c.dict(key) {
            let keep = [
                "ports",
                "last",
                "api_ids",
                "api_keys",
                "ref_keys",
                "key_hints",
                "policy_skip",
                "parked",
                "team_dropped",
                "team_given",
                "team_order",
                "exit_tz_off",
                "exit_match_ok",
            ]
            .iter()
            .any(|k| s.truthy(k));
            if !keep {
                c.pop(key);
            }
        }
    }
    // 空的不留在 config.json 里
    if c.has("device_id") && !c.truthy("device_id") {
        c.pop("device_id");
    }
}

pub fn cfg_save(c: &Dict) -> R<()> {
    cfg_clean(c);
    save_json(&CFG, &V::Dict(c.clone()), Some(0o600), true)
}

/// 这台机器上删掉的 Team 给的账号记进 policy_skip：以后不再自动加回来（cca add 加回来时清掉）
pub fn policy_skip_add(tool: &Tool, emails: &[String]) -> R<()> {
    let c = cfg_load()?;
    let st = tool.state(&c, true);
    let mut all: Vec<String> = match st.get("policy_skip") {
        Some(V::List(l)) => l.strs().iter().map(|s| s.to_string()).collect(),
        _ => Vec::new(),
    };
    all.extend(emails.iter().cloned());
    all.sort();
    all.dedup();
    st.set("policy_skip", crate::py::obj::str_list(all));
    cfg_save(&c)
}

/// 账号目录里的 .claude.json（一次进程里只读一次）。只读（CCA_RO）时读不了不退出：当作没登录，记进 RO_BAD 给图形界面报
pub fn acct_json(key: &str) -> R<Dict> {
    if let Some(j) = acct_json_cached(key) {
        return Ok(j);
    }
    let p = path::join(&cdir(key), ".claude.json");
    let j = if *RO {
        let j = load_quiet(&p);
        if j.is_none() && path::exists(&p) {
            RO_BAD.with(|b| b.borrow_mut().push((t().name.to_string(), p.clone())));
        }
        j
    } else {
        load_json(&p)?
    };
    let j = j.and_then(|v| v.as_dict()).unwrap_or_default();
    acct_json_store(key, &j);
    Ok(j)
}

/// 账号目录的 .claude.json 里的 oauthAccount（登录的是谁）；没有是空字典
pub fn oauth_of(key: &str) -> R<Dict> {
    Ok(acct_json(key)?.dict("oauthAccount").unwrap_or_default())
}

impl Tool {
    /// `T.email(key)`：登录的邮箱（只读账号目录里的状态，不联网）
    pub fn email(&self, key: &str) -> R<String> {
        use super::tool::Kind;
        use crate::cmd::codex::{agy_claims, codex_claims};
        let or_empty = |v: Option<V>| v.filter(|v| v.truthy()).map_or(String::new(), |v| v.py_str());
        match self.kind {
            Kind::Claude => Ok(or_empty(oauth_of(key)?.get("emailAddress"))),
            Kind::Codex => Ok(or_empty(codex_claims(key, None).get("email"))),
            Kind::Agy => Ok(or_empty(agy_claims(key).get("email"))),
        }
    }
}

/// 路由器上的端口池按 8 个槽位一档；槽位够用时增删账号、换节点都不用重载 OpenClash / ShellCrash
pub const POOL_STEP: i64 = 8;

/// 端口池要开多少个槽位（8 的整数倍；一个走节点的账号都没有是 0）
pub fn pool_size(c: &Dict) -> i64 {
    let top = pool(c).iter().filter_map(|(_, _, _, p)| int_value(p)).map(|p| p - FIRST_PORT + 1).max();
    match top {
        Some(m) => POOL_STEP.max(ceil_to(m, POOL_STEP)),
        None => 0,
    }
}

/// 每个槽位应选中的节点：分给账号的用账号的节点，空槽位用 REJECT
pub fn slot_nodes(c: &Dict) -> Vec<String> {
    let taken: Vec<(i64, Rc<str>)> =
        pool(c).iter().filter_map(|(_, _, v, p)| Some((int_value(p)? - FIRST_PORT + 1, node_of(v)))).collect();
    // 字典：同一个槽位后写的盖掉先写的
    (1..=pool_size(c))
        .map(|s| taken.iter().rev().find(|(n, _)| *n == s).map_or("REJECT".to_string(), |(_, node)| node.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::tool::{claude, codex};
    use crate::list;

    fn cfg(nodes: List) -> Dict {
        cfg_fill(dict! { "nodes" => nodes })
    }

    #[test]
    fn ports_are_kept_and_filled() {
        let c = cfg(list!["US-A", "US-B"]);
        c.set("ports", dict! { "gone@example.com" => 7901, "b@example.com" => 7903 });
        c.set("last", "gone@example.com");
        let table = dict! { "a@example.com" => "US-A", "b@example.com" => "US-B", "直连" => dict! { "base_url" => "https://x.example.com" },
        "走节点" => dict! { "base_url" => "https://y.example.com", "node" => "US-A" } };
        let errs = reconcile(&c, &table, claude(), &HashSet::from([7902])).unwrap();
        assert!(errs.is_empty(), "{errs:?}");
        // 原有端口的先进字典，新分配的排在后面；7902 被别的工具占着
        assert_eq!(V::Dict(c.dict("ports").unwrap()).py_repr(), "{'b@example.com': 7903, 'a@example.com': 7901, '走节点': 7904}");
        assert_eq!(c.str("last").as_deref(), Some(""));
        assert_eq!(
            V::Dict(c.dict("api_ids").unwrap()).py_repr(),
            format!("{{'直连': '{}', '走节点': '{}'}}", ident("直连"), ident("走节点"))
        );
    }

    #[test]
    fn renamed_alias_keeps_port_and_last() {
        let c = cfg(list!["US-A"]);
        c.set("ports", dict! { "旧名(a@example.com)" => 7905 });
        c.set("last", "旧名(a@example.com)");
        let table = dict! { "新名(a@example.com)" => "US-A" };
        reconcile(&c, &table, claude(), &HashSet::new()).unwrap();
        assert_eq!(V::Dict(c.dict("ports").unwrap()).py_repr(), "{'新名(a@example.com)': 7905}");
        assert_eq!(c.str("last").as_deref(), Some("新名(a@example.com)"));
    }

    #[test]
    fn table_checks() {
        let c = cfg(list!["US-A"]);
        let table = dict! { "a b" => "US-A", "x(y)" => "US-A", "甲(a@example.com)" => "US-A", "甲(A@example.com)" => "ZZ", "空" => "", "数" => 1 };
        assert_eq!(
            table_problems(&c, &table, claude(), &Dict::new()),
            [
                "「a b」：不能含空格、引号或反斜杠，最长 100 个字符",
                "「x(y)」：括号里应该是登录邮箱，例如 主号(name@example.com)",
                "邮箱 A@example.com 同时出现在「甲(a@example.com)」和「甲(A@example.com)」里",
                "别名「甲」同时用在「甲(a@example.com)」和「甲(A@example.com)」上",
                "甲(A@example.com)：节点「ZZ」不在可选列表（US-A）",
                "空：节点必须是非空字符串",
                "数：节点必须是非空字符串",
            ]
        );
        assert_eq!(
            table_problems(&cfg(list![]), &dict! { "a@example.com" => "US-A" }, claude(), &Dict::new()),
            ["config.json 里还没有可选节点（nodes）：运行 cca router setup 从路由器的节点里选"]
        );
        let pinned = dict! { "a@example.com" => "ZZ" };
        assert!(table_problems(&c, &dict! { "a@example.com" => "ZZ" }, claude(), &pinned)[0]
            .starts_with("a@example.com：Team 的配置要求它走「ZZ」"));
    }

    #[test]
    fn clean_and_pool() {
        let c = cfg(list!["US-A", "HK-A"]);
        c.set("codex", dict! { "ports" => dict! {}, "last" => "", "order_base" => list!["x"] });
        c.set("agy", dict! { "ports" => dict! { "g@example.com" => 7910 } });
        c.set("device_id", "");
        cfg_clean(&c);
        assert!(!c.has("codex") && c.has("agy") && !c.has("device_id"));
        assert_eq!(pool_size(&c), 0);
        c.set("ports", dict! { "a@example.com" => 7901, "b@example.com" => 7909 });
        claude().set_tab(Some(dict! { "a@example.com" => "US-A", "b@example.com" => "HK-A" }));
        codex().set_tab(None);
        assert_eq!(pool_size(&c), 16);
        let s = slot_nodes(&c);
        assert_eq!((s.len(), s[0].as_str(), s[1].as_str(), s[8].as_str()), (16, "US-A", "REJECT", "HK-A"));
        claude().set_tab(None);
    }
}
