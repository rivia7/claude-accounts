//! Team 给这台设备的配置里的账号 → 节点、别名和参考节点：读出来、和账号表合并、查格式。
//! 对应 PY_SRC 的 `policy_raw` 到 `fill_plan`，加上 `node_fp` / `node_ids` / `policy_install_node`（3.6.0 起维护者的映射去掉了，
//! 名字里的 policy 是它留下来的）。

use super::base::*;
use super::model::*;
use super::tool::Tool;
use crate::py::fs::load_quiet;
use crate::py::hash::sha256_hex;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::text;
use crate::py::uni;
use crate::{dict, re};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub const FILL_BUILTIN: &[&str] = &["DIRECT", "REJECT", "REJECT-DROP", "PASS", "COMPATIBLE", "GLOBAL"];

/// 这个工具的官方账号各由谁定节点：[(邮箱（小写）, 节点, 谁：Team 的编号)]。照加入 Team 的先后；同一个账号先出现的算数
fn mapping(tool: &Tool) -> Vec<(Rc<str>, V, Rc<str>)> {
    let mut out: Vec<(Rc<str>, V, Rc<str>)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for g in super::team::grants().iter() {
        let accounts = g.doc.dict("accounts").and_then(|a| a.dict(tool.name)).unwrap_or_default();
        for (e, n) in accounts.items() {
            let e = e.to_lowercase();
            if n.as_str().is_some_and(|n| !n.is_empty()) && seen.insert(e.clone()) {
                out.push((Rc::from(e), n, Rc::from(g.id.as_str())));
            }
        }
    }
    out
}

/// 映射（各个 Team 给这台设备的配置，见 mapping）里这个工具的官方账号：{邮箱（小写）: 节点}
pub fn policy_raw(tool: &Tool) -> Dict {
    let out = Dict::new();
    for (e, n, _) in mapping(tool) {
        out.set(e, n);
    }
    out
}

/// 映射里这个工具的官方账号是谁定的：{邮箱（小写）: Team 的编号}（编号不会是空的）
pub fn policy_sources(tool: &Tool) -> Dict {
    let out = Dict::new();
    for (e, _, who) in mapping(tool) {
        out.set(e, &*who);
    }
    out
}

/// 映射里这个工具的官方账号的先后：[邮箱（小写）]。照加入 Team 的先后，各个 Team 照它配置里的先后（管理员列表的先后：默认的别名照它编号），
/// 同一个账号算在先出现的那里。reconcile 照它排账号表里 Team 给的账号（team_sort）
pub fn team_order(tool: &Tool) -> Vec<Rc<str>> {
    mapping(tool).into_iter().map(|(e, _, _)| e).collect()
}

/// 这个账号的节点是谁定的，写进给人看的话里：「「Team 的名字」的配置」（名字一时读不出来是「「Team」的配置」）；
/// 映射里没有它是「Team 的配置」
pub fn by_whom(tool: &Tool, email: &str) -> String {
    match policy_sources(tool).str(&email.to_lowercase()) {
        Some(tid) => format!("「{}」的配置", super::team::grant_name(&tid).unwrap_or_else(|| "Team".to_string())),
        None => "Team 的配置".to_string(),
    }
}

/// policy_raw，节点换成现在的名字：映射里写的是路由器上改名前的旧名字（cca 跟着改过名，管理员还没更新 Team 的配置）时
/// 按记下的改名换算（node_alias），免得账号表被改回旧名字、整张表因为节点不在可选列表而用不了。
/// c 是 None 时现读 config.json（读不了就不换算）
pub fn policy_map(tool: &Tool, c: Option<&Dict>) -> Dict {
    let loaded;
    let c = match c {
        Some(c) => Some(c),
        None => {
            loaded = load_quiet(&CFG).and_then(|v| v.as_dict());
            loaded.as_ref()
        }
    };
    let out = Dict::new();
    for (e, n) in policy_raw(tool).items() {
        let n = n.rc_str().expect("policy_raw 只留字符串");
        out.set(e, node_alias(c, &n));
    }
    out
}

/// 节点名 n 不在可选节点里、又是 cca 跟着改过名的旧名字时，换成现在的名字（可能改过不止一次）
pub fn node_alias(c: Option<&Dict>, n: &str) -> String {
    let Some(c) = c else {
        return n.to_string();
    };
    let nodes = c.list("nodes").unwrap_or_default();
    let ren = c.dict("node_renames").unwrap_or_default();
    let mut n = n.to_string();
    let mut seen = HashSet::new();
    while !nodes.has_str(&n) && !seen.contains(&n) {
        let Some(next) = ren.str(&n) else { break };
        seen.insert(n.clone());
        n = next.to_string();
    }
    n
}

/// 别名合不合规：不能是空的，不能有空格、引号、括号、反斜杠或 @，最多 24 格宽
pub fn alias_ok(a: &V) -> bool {
    a.as_str().is_some_and(|s| !s.is_empty() && !ALIAS_BAD.found(s) && uni::width(s) <= 24)
}

/// 映射里给一个账号起的别名是谁给的
#[derive(Clone, Debug, PartialEq)]
pub struct AliasFrom {
    pub alias: String,
    /// 哪个 Team（编号、名字）给的
    pub tid: String,
    pub team: String,
    /// 那个 Team 的管理员锁定了别名（配置里的 alias_lock）：这台设备上不能自己改，改过的换回来。管理员自己的设备上是 false
    pub locked: bool,
}

/// 映射给这个工具的账号起的别名：[(邮箱（小写）, [各个 Team 给的])]。邮箱照第一次出现的先后，每个邮箱的几个 Team 照加入 Team 的先后；
/// 不合规的不用，同一个 Team 里同一个邮箱写了两遍的第一个算数。Team 的配置里有按工具分的 tool_aliases（{"工具": {"邮箱": "别名"}}，
/// 3.5.3-beta.6 起：各工具各编各的号，同一个邮箱在两个工具里可以叫得不一样）时照它里面这个工具的，没有时照按邮箱、各工具通用的
/// aliases（{"邮箱": "别名"}）
pub fn alias_candidates(tool: &Tool) -> Vec<(String, Vec<AliasFrom>)> {
    let mut out: Vec<(String, Vec<AliasFrom>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for g in super::team::grants().iter() {
        let names = match g.doc.dict("tool_aliases") {
            Some(by_tool) => by_tool.dict(tool.name),
            None => g.doc.dict("aliases"),
        };
        let Some(s) = names else { continue };
        let locked = !g.admin && matches!(g.doc.get("alias_lock"), Some(V::Bool(true)));
        for (e, a) in s.items() {
            if !alias_ok(&a) {
                continue;
            }
            let e = e.to_lowercase();
            let f = AliasFrom { alias: a.py_str(), tid: g.id.clone(), team: g.name.clone(), locked };
            match at.get(&e) {
                Some(&i) if out[i].1.iter().any(|o| o.tid == f.tid) => {}
                Some(&i) => out[i].1.push(f),
                None => {
                    at.insert(e.clone(), out.len());
                    out.push((e, vec![f]));
                }
            }
        }
    }
    out
}

/// 一个账号用哪个 Team 给的别名：fs 是给了它别名的几个 Team（alias_candidates，照加入的先后），want 是这台设备上「恢复默认别名」时选的
/// （chosen_team）。照加入的先后第一个；选过的、那个 Team 还给着别名的优先，先加入的那个锁定了别名时还是先加入的。
/// 返回 (用哪个, 是不是选过的那个)
pub fn alias_pick<'a>(fs: &'a [AliasFrom], want: Option<&str>) -> Option<(&'a AliasFrom, bool)> {
    let first = fs.first()?;
    let f = if first.locked { first } else { want.and_then(|w| fs.iter().find(|f| f.tid == w)).unwrap_or(first) };
    Some((f, want == Some(f.tid.as_str())))
}

/// 「恢复默认别名」能选哪几个 Team 给的（_gui state 的 team_aliases 也是这几个）：给了它别名的，照加入的先后；先加入的那个锁定了别名时只有它
pub fn alias_choices(fs: &[AliasFrom]) -> &[AliasFrom] {
    match fs.first() {
        Some(f) if f.locked => &fs[..1],
        _ => fs,
    }
}

/// 账号表里这个账号在这台设备上「恢复默认别名」时选的 Team 的编号：工具状态 team_alias（rec）里它那一项的 tid（team_names）
pub fn chosen_team(rec: &Dict, key: &str, tool: &Tool) -> Option<String> {
    rec.dict(&acct_id(key, tool)).and_then(|r| r.str("tid")).map(|s| s.to_string())
}

/// 这个工具的账号表里别名被 Team 锁定了的账号：{邮箱（小写）: 锁定它的 Team 的名字}（cca rename 不让改、_gui state 的 alias_locked）。
/// 照 alias_pick：先加入的那个锁定了的，还有这台设备上选了的 Team 锁定了的。st 是这个工具的状态（team_alias 在里面）
pub fn alias_locks(tool: &Tool, table: &Dict, st: &Dict) -> HashMap<String, String> {
    let cands: HashMap<String, Vec<AliasFrom>> = alias_candidates(tool).into_iter().collect();
    let mut out = HashMap::new();
    if cands.is_empty() {
        return out;
    }
    let rec = st.dict("team_alias").unwrap_or_default();
    for (k, v) in table.items() {
        let e = parse_key(&k).1.to_lowercase();
        if is_api(&v) || e.is_empty() {
            continue;
        }
        let want = chosen_team(&rec, &k, tool);
        if let Some((f, _)) = cands.get(&e).and_then(|fs| alias_pick(fs, want.as_deref())).filter(|(f, _)| f.locked) {
            out.insert(e, f.team.clone());
        }
    }
    out
}

/// Team 给的别名在这台设备上用不上（被自己起的别名、先加入的 Team 给的占着，比如都叫 alice，或者都还是以前默认的 team-1）时用的：
/// team-N 换成「Team 的名字-N」（书房组-1），别的是「Team 的名字-别名」（team_names、solve_names）。
/// Team 的名字里别名不能有的字符（空格、引号、括号、反斜杠、@）去掉，太长了从后面截短（别名最多 24 格宽）；去掉以后什么都不剩、拼不出
/// 合规的别名是 None
pub fn alias_fallback(alias: &str, team: &str) -> Option<String> {
    let tail = legacy_n(alias).map_or_else(|| alias.to_string(), |n| n.to_string());
    let room = 24usize.checked_sub(uni::width(&tail) + 1)?;
    let mut base = String::new();
    for c in team.chars().filter(|c| !ALIAS_BAD.found(c.encode_utf8(&mut [0; 4]))) {
        if uni::width(&base) + uni::width(c.encode_utf8(&mut [0; 4])) > room {
            break;
        }
        base.push(c);
    }
    let cand = format!("{}-{tail}", base.trim_end_matches('-'));
    (!base.trim_end_matches('-').is_empty() && alias_ok(&V::from(cand.as_str()))).then_some(cand)
}

/// 以前（3.7.10 及以前）Team 给没起过别名的账号默认编的 team-N 的 N（以前只编过从 1 起、不带前导 0 的：team-007 这样的是管理员自己起的）；
/// 别的样子是 None
pub fn legacy_n(alias: &str) -> Option<i64> {
    alias
        .strip_prefix("team-")
        .filter(|n| !n.is_empty() && !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse().ok())
}

/// Team 给没起过别名的账号默认编的第 n 个别名：「Team 的名字-n」（书房组-1；名字照 alias_fallback 去掉别名不能有的字符、太长了截短）。
/// 名字里一个能用的字都没有时还是 team-n
pub fn team_default_alias(team: &str, n: i64) -> String {
    let legacy = format!("team-{n}");
    alias_fallback(&legacy, team).unwrap_or(legacy)
}

/// 这个别名是不是照这个 Team 的名字默认编的、第几号：照 team_default_alias 重新拼一遍、一模一样才算（名字可能截短过、去掉过字符，
/// 本身也可能带着「-」和数字）；以前默认的 team-N 也算
pub fn team_default_n(alias: &str, team: &str) -> Option<i64> {
    if let Some(n) = legacy_n(alias) {
        return Some(n);
    }
    let (_, tail) = alias.rsplit_once('-')?;
    if tail.is_empty() || tail.starts_with('0') || !tail.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i64 = tail.parse().ok()?;
    (team_default_alias(team, n) == alias).then_some(n)
}

/// `set(tool.state(c).get('policy_skip') or [])`
fn policy_skip(c: &Dict, tool: &Tool) -> HashSet<String> {
    match tool.state(c, false).get("policy_skip") {
        Some(V::List(l)) => l.strs().iter().map(|s| s.to_string()).collect(),
        _ => HashSet::new(),
    }
}

/// 映射里有、这台机器的账号表里没有的官方账号 [(邮箱, 节点, 不加的原因)]；原因是空的，下一次 ctx 就把它加进来
pub fn policy_missing(c: &Dict, table: &Dict, tool: &Tool) -> Vec<(String, String, String)> {
    let have = table_emails_raw(table);
    let skip = policy_skip(c, tool);
    let nodes = c.get("nodes").unwrap_or(V::None);
    let mut out = Vec::new();
    for (e, n) in policy_map(tool, Some(c)).items() {
        let n = n.py_str();
        if have.contains(&*e) {
            continue;
        }
        let why = if skip.contains(&*e) {
            format!("这台机器上删掉过（要加回来：{} add）", tool.cmd)
        } else if !nodes.truthy() {
            let router_host = c.get("router").filter(|r| r.truthy()).and_then(|r| r.as_dict()).is_some_and(|r| r.truthy("host"));
            if router_host {
                "这台机器还没有可选节点（运行 cca router setup）".to_string()
            } else {
                "这台机器还没有可选节点（运行 cca router setup；连不上路由器的服务器上运行 cca install，导入 Team 的配置带的节点）"
                    .to_string()
            }
        } else if !nodes.as_list().is_some_and(|l| l.has_str(&n)) {
            format!("节点 {n} 不在这台机器的可选节点里（运行 cca router setup 选上它）")
        } else if !KEY_RE.matches(&e) {
            "邮箱太长，账号表里放不下".to_string()
        } else {
            String::new()
        };
        out.push((e.to_string(), n, why));
    }
    out
}

/// `{parse_key(k)[1].lower() for k, v in t.items() if not is_api(v)}`（可能含空串）
fn table_emails_raw(table: &Dict) -> HashSet<String> {
    table.items().iter().filter(|(_, v)| !is_api(v)).map(|(k, _)| parse_key(k).1.to_lowercase()).collect()
}

/// 账号表里官方账号的邮箱（小写）
pub fn table_emails(table: &Dict) -> HashSet<String> {
    let mut s = table_emails_raw(table);
    s.remove("");
    s
}

/// 这个别名能不能用在账号表 t 里；能用返回空字符串
pub fn alias_problem(table: &Dict, alias: &str) -> String {
    if ALIAS_BAD.found(alias) {
        return "别名里不能有空格、引号、括号、反斜杠或 @".into();
    }
    if uni::width(alias) > 24 {
        return "别名太长了（最多 12 个汉字或 24 个字母）".into();
    }
    for k in table.keys() {
        if parse_key(&k).0 == alias {
            return format!("别名「{}」已经用在 {} 上了", alias, label_of(&k));
        }
    }
    String::new()
}

/// 收起来的账号（工具状态里的 `parked`：{账号目录名: {"key": 原来账号表里的键, "node": 节点, "team": 哪个 Team 加的}}）：Team 不再给
/// 这台设备的（team_park）；3.6.0 以前关掉维护者的共享时收起来的没有 "team"，留着不动（cca restore 照样放回去）。它们已经不在
/// 账号表里，登录目录、钥匙串里的东西原样留着（secrets-forget、邮箱设置的清理都跳过它们），Team 再给回来时加回来
/// （policy_merge 照原来的键加：账号目录由键里邮箱的写法推出来，不用重新登录），加回来了就从这里去掉（reconcile）
pub fn parked(c: &Dict, tool: &Tool) -> Dict {
    tool.state(c, false).dict("parked").unwrap_or_default()
}

/// 收起来的账号里这个邮箱（小写）原来的键
fn parked_key(c: &Dict, tool: &Tool, e: &str) -> Option<String> {
    parked(c, tool)
        .values()
        .iter()
        .filter_map(|v| v.as_dict().and_then(|d| d.str("key")).map(|k| k.to_string()))
        .find(|k| parse_key(k).1.to_lowercase() == e)
}

/// 映射（各个 Team 给这台设备的配置）和这台机器的账号表合并：映射里有、这台机器上还没有的官方账号加进账号表，返回加进来的键。
/// 新的只写邮箱，别名随后和账号表里别的账号一起分（team_names：加的那一刻 Team 给它的别名也许还被正要换走的账号占着）；收起来的照原来的
/// 键加回来（别名撞上了这台机器上别的账号就只写邮箱）。这台机器自己的账号（映射里没有的）都不动；不加的见 policy_missing 的原因
pub fn policy_merge(c: &Dict, table: &Dict, tool: &Tool) -> Vec<String> {
    let mut added = Vec::new();
    for (e, n, why) in policy_missing(c, table, tool) {
        if !why.is_empty() {
            continue;
        }
        // 收起来的：原来的键（邮箱的大小写也照原来的：账号目录由它推出来）
        let k = match parked_key(c, tool, &e) {
            Some(old) => {
                let (a, em) = parse_key(&old);
                if a.is_empty() || alias_problem(table, &a).is_empty() {
                    old
                } else {
                    em
                }
            }
            None => e.clone(),
        };
        table.set(k.as_str(), n);
        added.push(k);
    }
    added
}

/// 账号表里的键照 ren（[(旧键, 新键)]）换掉：原地改（table 就是全局记着的那张表），顺序不变
pub fn rekey(table: &Dict, ren: &[(String, String)]) {
    if ren.is_empty() {
        return;
    }
    let items: Vec<(String, V)> = table
        .items()
        .into_iter()
        .map(|(k, v)| (ren.iter().find(|(old, _)| **old == *k).map_or_else(|| k.to_string(), |(_, new)| new.clone()), v))
        .collect();
    table.clear();
    for (k, v) in items {
        table.set(k, v);
    }
}

/// 分别名（solve_names）时的一个账号：cur 是账号表里现在的别名（只写邮箱的是空的），email 照键里的写法（拼新的键：账号目录由它推出来）
pub struct NameSlot {
    pub cur: String,
    pub email: String,
    pub role: NameRole,
}

/// 分别名时一个账号算哪一种
#[derive(Clone, Debug)]
pub enum NameRole {
    /// 别名是这台设备上自己起的，或者不归 Team 管（第三方 API 账号、键里没有邮箱的）：不动，占着
    Fixed,
    /// 别名是 Team 起的（team_alias 里记着、没自己改过，或者管理员这台设备上它自己的 Team 照位置编的「Team 的名字-N」），可现在没有 Team 给它
    /// 别名了：没人要就留着，Team 现在把它给了别的账号就让出来、改回只写邮箱
    Stale,
    /// 要用 Team 给的 want，被占着了换成 fallback（「Team 的名字-别名」；None 是不退一步，照旧）。几个账号要同一个别名时 rank 小的先挑
    /// （先加入的 Team 给的），一样的照账号表里的先后
    Team { want: String, fallback: Option<String>, rank: usize },
}

/// 分到的结果
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NameGot {
    /// 照旧：Fixed、没人要的 Stale
    Kept,
    /// 用的是 Team 给的
    Want,
    /// Team 给的用不上，换成了 fallback；holder 是最后用着 Team 给的那个别名的账号（None：加上邮箱太长，账号表里放不下）
    Fallback { holder: Option<usize> },
    /// Team 给的、fallback 都用不上：照旧（holder 同上）
    Stuck { holder: Option<usize> },
    /// Stale 的别名让给了这个账号（Team 现在给它的）：改回只写邮箱
    Yielded { to: usize },
}

/// 一张账号表里的别名一起分，返回每个账号最后的别名（空的是只写邮箱）和怎么分到的。只看现在的样子，和先前发生过什么、先后对的哪一步无关：
/// 不动的（Fixed）占着；要用 Team 给的（Team）照 rank 的先后挑，被不动的、先挑的占着就换成 fallback（fallback 是 false 时不退一步），还不行
/// 照旧；Team 起的、现在没有 Team 给它别名的（Stale）占着的不算数，Team 给了别的账号就让出来。账号表最后一起改：挨个挪一位、两个对调、插进
/// 一个都一次分好，不会先用上「Team 的名字-别名」；用着它的那个，Team 给的空出来了（占着的改名了、删掉了）下一次就换回去。照旧的（换不成的）
/// 占着现在的别名。分法：先当要换的都换成想要的，一轮轮去掉换不了的（换成 fallback，或者照旧），没有再要去掉的就分好了（每一轮至少有一个换成
/// fallback 或者照旧，几轮就停）。同样的输入分出同样的结果，拿结果再分一遍不变（单元测试 names_hold_up 随机试着查）
pub fn solve_names(slots: &[NameSlot], fallback: bool) -> Vec<(String, NameGot)> {
    let n = slots.len();
    let team = |i: usize| match &slots[i].role {
        NameRole::Team { want, fallback, rank } => Some((want, fallback, *rank)),
        _ => None,
    };
    let mut order: Vec<usize> = (0..n).filter(|&i| team(i).is_some()).collect();
    order.sort_by_key(|&i| (team(i).map_or(usize::MAX, |t| t.2), i));
    let mut target: Vec<String> = (0..n).map(|i| team(i).map_or_else(String::new, |t| t.0.clone())).collect();
    let (mut fell, mut stuck) = (vec![false; n], vec![false; n]);
    let mut claimed: HashMap<String, usize> = HashMap::new();
    loop {
        // 占着的：不动的，和换不成、照旧的
        let held: HashSet<&str> = (0..n)
            .filter(|&i| !slots[i].cur.is_empty() && (matches!(slots[i].role, NameRole::Fixed) || stuck[i]))
            .map(|i| slots[i].cur.as_str())
            .collect();
        claimed.clear();
        let mut changed = false;
        for &i in &order {
            if stuck[i] {
                continue;
            }
            let a = &target[i];
            if !held.contains(a.as_str()) && !claimed.contains_key(a) && KEY_RE.matches(&format!("{a}({})", slots[i].email)) {
                claimed.insert(a.clone(), i);
                continue;
            }
            changed = true;
            match team(i).and_then(|t| t.1.clone()).filter(|_| fallback && !fell[i]) {
                Some(fb) => {
                    fell[i] = true;
                    target[i] = fb;
                }
                None => stuck[i] = true,
            }
        }
        if !changed {
            break;
        }
    }
    let fin: Vec<String> = (0..n)
        .map(|i| match &slots[i].role {
            NameRole::Team { .. } if !stuck[i] => target[i].clone(),
            NameRole::Stale if claimed.contains_key(&slots[i].cur) => String::new(),
            _ => slots[i].cur.clone(),
        })
        .collect();
    let owner: HashMap<&str, usize> = (0..n).filter(|&i| !fin[i].is_empty()).map(|i| (fin[i].as_str(), i)).collect();
    (0..n)
        .map(|i| {
            let got = match team(i) {
                Some((want, _, _)) if fin[i] == *want => NameGot::Want,
                Some((want, fb, _)) => {
                    let holder = owner.get(want.as_str()).copied();
                    // 照旧的那个本来就是 fallback（先挑的也要它，可它挪不走）：也算用的 fallback
                    if !stuck[i] || (fallback && fb.as_deref() == Some(fin[i].as_str())) {
                        NameGot::Fallback { holder }
                    } else {
                        NameGot::Stuck { holder }
                    }
                }
                None if fin[i].is_empty() && !slots[i].cur.is_empty() => NameGot::Yielded { to: claimed[&slots[i].cur] },
                None => NameGot::Kept,
            };
            (fin[i].clone(), got)
        })
        .collect()
}

/// 各个 Team 加入的先后（grants 的顺序）：分别名时几个账号要同一个别名，先加入的 Team 给的先挑（NameRole::Team 的 rank）
pub fn team_rank() -> HashMap<String, usize> {
    super::team::grants().iter().enumerate().map(|(i, g)| (g.id.clone(), i)).collect()
}

/// 这个别名是不是这个 Team 照位置编的「Team 的名字-N」（team_default_n；以前的 team-N 不算：几个 Team 都这样编过，说不准是哪个的）
pub fn team_numbered(alias: &str, team: &str) -> bool {
    legacy_n(alias).is_none() && team_default_n(alias, team).is_some()
}

/// 账号（账号目录名 aid、现在的别名、邮箱）的别名是不是 Team 起的、现在却没有 Team 给它别名了（NameRole::Stale）：哪个 Team 都没给这个邮箱别名，
/// team_alias（rec）里记着的就是它（没自己改过），或者这台设备是管理员、别名是它自己的 Team 照位置编的「Team 的名字-N」（admin_numbered：
/// 3.9.5 及以前管理员这台设备上它自己的 Team 给的不记，Team 去掉了它、后面的跟着挪了号，它还占着）
pub fn name_stale(rec: &Dict, aid: &str, alias: &str, email: &str, cands: &HashMap<String, Vec<AliasFrom>>) -> bool {
    !alias.is_empty()
        && !cands.contains_key(&email.to_lowercase())
        && (rec.dict(aid).is_some_and(|r| r.str("a").as_deref() == Some(alias))
            || super::team::grants().iter().any(|g| g.admin && team_numbered(alias, &g.name)))
}

/// 有 Team 的配置一时读不出来（unreadable_grants）时说不准它还给不给那些账号别名：这一次 Stale 的都当不动的
pub fn stale_settled(slots: &mut [NameSlot]) {
    if slots.iter().any(|s| matches!(s.role, NameRole::Stale)) && !super::team::unreadable_grants().is_empty() {
        for s in slots.iter_mut().filter(|s| matches!(s.role, NameRole::Stale)) {
            s.role = NameRole::Fixed;
        }
    }
}

/// team_names 改了别名的一个账号（reconcile 照它说一声，事件 policy_alias）
pub struct NameChange {
    pub old: String,
    pub new: String,
    /// 照哪个 Team 的配置（让出来的：要它的那个账号照的）
    pub tid: String,
    /// 用的是「Team 的名字-别名」：为什么用不上 Team 给的（「…」已经是 … 的别名），接在说的那句话后面；别的是空的
    pub why: String,
    /// 别名是 Team 起的、现在没有 Team 给它别名了：让给了这个账号（它的新键），改回只写邮箱
    pub yielded_to: Option<String>,
}

/// 一个工具的账号表里 Team 管的别名一起分（每条命令对账时，reconcile 在 policy_merge、team_park 之后；分法见 solve_names），返回改了的。
/// 哪个别名是 Team 给的记在工具状态的 `team_alias`（{账号目录名: {"a": 账号表里用着的别名, "t": 那时 Team 给的别名, "tid": 这台设备上选了的 Team}}）：
/// 分到 Team 给的（或者撞了以后的「Team 的名字-别名」）时记下；以后账号表里的还是记着的那个，就照 Team 现在给的分（Team 改了别名跟着改，
/// 撞了以后的那个，Team 给的空出来了换回去）；不一样了是这台设备上自己改过（cca rename），不再跟着（选了的 Team 也一起忘掉）。
/// 要用 Team 给的（NameRole::Team）：别名是记着的那个；只写邮箱的（映射里有它）；锁定了别名的（自己改过的也换回来）；没有记录、就是 Team 给的（或者撞了
/// 以后的那个）；没有记录的以前默认的 team-N（Team 给的是默认编的「Team 的名字-N」，或者还是 team-N：3.5.3-beta.5 各工具一起编的号，旧版本补上时
/// 不记）；这台设备是管理员、别名是它自己的 Team 照位置编的「Team 的名字-N」（3.9.6 起号就是位置：管理员去掉、插进了账号跟着换。3.9.5 及以前
/// 管理员这台设备上它自己的 Team 给的不记，号又是照计数编的，这样认出来；成员设备上 Team 起的都记着，自己起的这个样子的不动）。在几个 Team 里的照
/// alias_pick（照加入的先后，「恢复默认别名」时选了的优先）。3.9.6 起管理员这台设备上它自己的 Team 给的也一样记、跟
/// （以前不跟：管理员去掉、加了账号，自己这台的别名和各台设备的对不上）。别的账号都不动（自己起的占着，Team 给的撞上了用「Team 的名字-别名」）；
/// Team 起的、现在没有 Team 给它别名的（name_stale：Team 不再给这台设备了，这台设备本来就有的账号留着）没人要就留着，Team 现在把这个别名给了
/// 别的账号就让出来、改回只写邮箱。账号不在账号表里（也没收起来）、最后只写邮箱的，记着的那一项去掉
pub fn team_names(c: &Dict, table: &Dict, tool: &Tool, st: &Dict, added: &[String]) -> Vec<NameChange> {
    let rec = st.dict("team_alias").unwrap_or_default();
    let cands: HashMap<String, Vec<AliasFrom>> = alias_candidates(tool).into_iter().collect();
    if added.is_empty() && rec.is_empty() && cands.is_empty() {
        return Vec::new(); // 没有 Team 给的别名、没记着的、没新加的（没用 Team 的机器都是这样）
    }
    let fresh: HashSet<String> = added.iter().map(|k| acct_id(k, tool)).collect();
    let rank = team_rank();
    let admin: HashSet<String> = super::team::grants().iter().filter(|g| g.admin).map(|g| g.id.clone()).collect();
    let mut mapped: Option<Dict> = None;
    let items = table.items();
    let (mut slots, mut picks, mut ids) = (Vec::new(), Vec::new(), Vec::new());
    for (k, v) in &items {
        let (a, e) = parse_key(k);
        let aid = if is_api(v) || e.is_empty() { String::new() } else { acct_id(k, tool) };
        let mut pick: Option<(AliasFrom, bool)> = None;
        let mut role = NameRole::Fixed;
        if !aid.is_empty() {
            let r = rec.dict(&aid);
            let el = e.to_lowercase();
            let new = a.is_empty() && fresh.contains(&aid);
            let want = r.as_ref().and_then(|r| r.str("tid")).map(|s| s.to_string());
            pick = cands.get(&el).and_then(|fs| alias_pick(fs, want.as_deref())).map(|(f, chosen)| (f.clone(), chosen));
            let managed = !a.is_empty() && r.as_ref().is_some_and(|r| r.str("a").as_deref() == Some(a.as_str()));
            role = match &pick {
                Some((f, _)) => {
                    let fb = alias_fallback(&f.alias, &f.team);
                    let given = a == f.alias || fb.as_deref() == Some(a.as_str());
                    let legacy = legacy_n(&a).is_some() && team_default_n(&f.alias, &f.team).is_some();
                    let bare = a.is_empty() && (new || mapped.get_or_insert_with(|| policy_raw(tool)).has(&el));
                    // 管理员这台设备上、它自己的 Team 照位置编的「Team 的名字-N」（3.9.5 及以前不记）：照 Team 给的
                    let numbered = cands[&el].iter().any(|g| admin.contains(&g.tid) && team_numbered(&a, &g.team));
                    if f.locked || bare || managed || numbered || (r.is_none() && (given || legacy)) {
                        NameRole::Team {
                            want: f.alias.clone(),
                            fallback: fb,
                            rank: rank.get(&f.tid).copied().unwrap_or(usize::MAX),
                        }
                    } else {
                        NameRole::Fixed
                    }
                }
                None if name_stale(&rec, &aid, &a, &e, &cands) => NameRole::Stale,
                None => NameRole::Fixed,
            };
        }
        slots.push(NameSlot { cur: a, email: e, role });
        picks.push(pick);
        ids.push(aid);
    }
    stale_settled(&mut slots);
    let got = solve_names(&slots, true);
    let key = |i: usize| match got[i].0.as_str() {
        a if a == slots[i].cur => items[i].0.to_string(),
        "" => slots[i].email.clone(),
        a => format!("{a}({})", slots[i].email),
    };
    let want_of = |i: usize| match &slots[i].role {
        NameRole::Team { want, .. } => want.as_str(),
        _ => "",
    };
    let tid_of = |i: usize| picks[i].as_ref().map_or_else(String::new, |(f, _): &(AliasFrom, bool)| f.tid.clone());
    let mut out = Vec::new();
    let mut named: HashSet<&str> = HashSet::new();
    for (i, (fin, g)) in got.iter().enumerate() {
        let aid = ids[i].as_str();
        if aid.is_empty() {
            continue;
        }
        match (&picks[i], g) {
            (Some((f, chosen)), NameGot::Want | NameGot::Fallback { .. }) => {
                let d = dict! { "a" => fin.as_str(), "t" => f.alias.as_str() };
                if *chosen {
                    d.set("tid", f.tid.as_str());
                }
                rec.set(aid, d);
            }
            (_, NameGot::Stuck { .. }) => {} // 换不成：记着的照旧，下次再看
            _ => {
                // 自己改过了（记着的不是账号表里的）、让出去了：去掉
                let mine = rec.dict(aid).is_some_and(|r| r.str("a").as_deref() != Some(slots[i].cur.as_str()));
                if mine || matches!(g, NameGot::Yielded { .. }) {
                    rec.pop(aid);
                }
            }
        }
        if !fin.is_empty() {
            named.insert(aid);
        }
        if *fin == slots[i].cur {
            continue;
        }
        let why = match g {
            NameGot::Fallback { holder: Some(h) } => format!("（「{}」已经是 {} 的别名）", want_of(i), label_of(&key(*h))),
            NameGot::Fallback { holder: None } => format!("（「{}」加上邮箱太长，账号表里放不下）", want_of(i)),
            _ => String::new(),
        };
        let (tid, yielded_to) = match g {
            NameGot::Yielded { to } => (tid_of(*to), Some(key(*to))),
            _ => (tid_of(i), None),
        };
        out.push(NameChange { old: items[i].0.to_string(), new: key(i), tid, why, yielded_to });
    }
    let parked = parked(c, tool);
    for aid in rec.keys() {
        if !named.contains(&*aid) && !parked.has(&aid) {
            rec.pop(&aid);
        }
    }
    if rec.is_empty() {
        st.pop("team_alias");
    } else {
        st.set("team_alias", rec);
    }
    let pairs: Vec<(String, String)> = out.iter().map(|ch| (ch.old.clone(), ch.new.clone())).collect();
    rekey(table, &pairs);
    out
}

/// Team 给的这个工具的账号信任的转发中转变了（第一次拿到、换了名单、不再信任）：在 stderr 上说一声（notice 的 team_forwarders）。说过的记在 st 的
/// team_forwarders_said（{Team 的编号: 名单}，只记非空的），不再说；单独给某个账号的（account_forwarders）一个账号说一句，说过的记在
/// team_own_forwarders_said（{Team 的编号: {邮箱: 名单}}；只看这个 Team 给的那几个账号：同一个账号在两个 Team 里，先加入的算数）。stderr 接的是 /dev/null 时（后台同步配置、sync-state quiet）、App 起的命令
/// （CCA_GUI：stderr 交给 App，只在出错时给人看）说了也没人看得到：这一轮不说、记录照旧，留给下一条在终端里的命令说。只看给了这台设备
/// 这个工具的账号、这台设备又不是建它的那台的 Team（建 Team 的那台自己定的）；记过的 Team 这一轮没看到时，说得准（grant_settled：退出了、
/// 被移除了）就删掉记录，说不准的留着
pub fn team_forwarders_say(st: &Dict, tool: &Tool) {
    use crate::cmd::mail::FwdSet;
    use crate::py::obj::str_list;
    let said = st.dict("team_forwarders_said").unwrap_or_default();
    let own_said = st.dict("team_own_forwarders_said").unwrap_or_default();
    let gs = super::team::grants();
    if gs.is_empty() && said.is_empty() && own_said.is_empty() {
        return; // 没用 Team 的机器：什么都不用读
    }
    let sources = policy_sources(tool);
    let given: HashSet<String> = sources.values().iter().map(|v| v.py_str()).collect();
    let (label, vendor) = (tool.label, crate::cmd::mail::vendor_of(tool));
    // 只读（_gui state）也不说：notices 是「下次运行 cca 时会做的改动」，这一句不是；App 照 mail.team_forwarders 在「邮箱」一节里显示
    let unheard = *RO || crate::py::io::stderr_is_null() || crate::py::proc::getenv("CCA_GUI").is_some_and(|v| !v.is_empty());
    let (now, own_now) = (Dict::new(), Dict::new());
    for g in gs.iter().filter(|g| !g.admin && given.contains(&g.id)) {
        let set = FwdSet::of(&g.doc);
        let list = set.team.clone();
        let before: Vec<String> = said.list(&g.id).map(|l| l.strs().iter().map(|s| s.to_string()).collect()).unwrap_or_default();
        let keep = if list == before {
            list
        } else if unheard {
            before
        } else {
            let kv = dict! { "team" => g.id.as_str(), "team_name" => g.name.as_str(), "domains" => str_list(&list) };
            let text = if list.is_empty() {
                format!("• 「{}」不再信任转发中转：它给的 {label} 账号改回只认 {vendor} 直签的登录邮件", g.name)
            } else {
                format!(
                    "! 按「{}」的配置，它给的 {label} 账号信任转发中转 {}（不安全：经它转来、标注来自 {vendor} 的登录邮件也会认；这台设备上改不了）",
                    g.name,
                    list.join("、")
                )
            };
            notice("team_forwarders", &text, kv);
            list
        };
        if !keep.is_empty() {
            now.set(g.id.as_str(), str_list(&keep));
        }
        // 单独给账号的：这个 Team 给的账号（不再是它给的了：记录不声不响地去掉，账号收起来的时候另有说法）
        let before = own_said.dict(&g.id).unwrap_or_default();
        let mine = |e: &String| sources.str(e).as_deref() == Some(g.id.as_str());
        let mut emails: Vec<String> =
            set.accts.iter().map(|(e, _)| e.clone()).chain(before.keys().iter().map(|e| e.to_string())).filter(mine).collect();
        emails.sort();
        emails.dedup();
        let kept = Dict::new();
        for e in emails {
            let (l, b) = (set.own(&e).to_vec(), before.list(&e).map(|l| l.strs().iter().map(|s| s.to_string()).collect()));
            let b: Vec<String> = b.unwrap_or_default();
            let keep = if l == b {
                l
            } else if unheard {
                b
            } else {
                let kv = dict! {
                    "team" => g.id.as_str(), "team_name" => g.name.as_str(), "account" => e.as_str(), "domains" => str_list(&l),
                };
                let text = if !l.is_empty() {
                    format!(
                        "! 按「{}」的配置，它给的 {label} 账号 {e} 单独信任转发中转 {}（不安全：经它转来、标注来自 {vendor} 的登录邮件也会认；这台设备上改不了）",
                        g.name,
                        l.join("、")
                    )
                } else if set.team.is_empty() {
                    format!("• 「{}」给的 {label} 账号 {e} 不再单独信任转发中转：改回只认 {vendor} 直签的登录邮件", g.name)
                } else {
                    format!(
                        "• 「{}」给的 {label} 账号 {e} 不再单独信任转发中转（Team 给每个账号的 {} 照旧）",
                        g.name,
                        set.team.join("、")
                    )
                };
                notice("team_forwarders", &text, kv);
                l
            };
            if !keep.is_empty() {
                kept.set(e.as_str(), str_list(&keep));
            }
        }
        if !kept.is_empty() {
            own_now.set(g.id.as_str(), kept);
        }
    }
    // 记过的 Team 这一轮没看到：说得准（退出了、被移除了）就删掉记录，说不准的留着
    for (said, now) in [(&said, &now), (&own_said, &own_now)] {
        for (tid, v) in said.items() {
            if !now.has(&tid) && !gs.iter().any(|g| *g.id == *tid) && !super::team::grant_settled(&tid) {
                now.set(&*tid, v);
            }
        }
    }
    for (k, now) in [("team_forwarders_said", now), ("team_own_forwarders_said", own_now)] {
        if now.is_empty() {
            st.pop(k);
        } else {
            st.set(k, now);
        }
    }
}

// --- 参考节点（Team 的配置带的节点：一个策略组和它引用的节点定义，管理员的设备放进去的）：
// 直接写进路由器（OpenClash 选用的配置、ShellCrash 的订阅配置），缺的补进 proxies、名字补进同名策略组。
// 路由器端 apply.rb 的 --fill-source 写配置文件；内置代理的参考节点直接进内核的节点定义、不写文件。
// 这里的 fill_plan 要和路由器端的同一套规则保持一致

/// 策略组、节点的名字：不能是空的，首尾不能有空格，不能有控制字符（路由器上按 TAB 分列），不能以 CCA- 开头（cca 自己的组）
pub fn fill_name_ok(n: &V) -> bool {
    n.as_str().is_some_and(|s| {
        let len = text::len(s);
        0 < len
            && len <= 128
            && s == text::strip(s)
            && !s.chars().any(|c| (c as u32) < 0x20 || c == '\u{7f}')
            && !s.starts_with("CCA-")
    })
}

/// 参考节点的问题：{"version": 1, "group": "策略组", "proxies": [节点定义, …]}（节点定义和 Clash 配置里的一样）。
/// 设备收到 Team 的配置时和管理员放进去之前查的是同一套（team/doc.rs 的 doc_problems）：有问题就整个不用
pub fn fill_problems(j: &V) -> Vec<String> {
    let Some(j) = j.as_dict() else {
        return vec!["应该是 JSON 对象，例如 {\"version\": 1, \"group\": \"OpenAi\", \"proxies\": [{\"name\": \"节点\", \"type\": \"vless\", …}]}".to_string()];
    };
    let mut errs = Vec::new();
    if !j.get("version").is_some_and(|v| v.py_eq(&V::Int(1))) {
        errs.push("version 应该是 1".to_string());
    }
    if !fill_name_ok(&j.get("group").unwrap_or(V::None)) {
        errs.push("group 应该是策略组的名字（不能是空的，不能有控制字符，不能以 CCA- 开头）".to_string());
    }
    let px = match j.get("proxies") {
        Some(V::List(l)) if !l.is_empty() => l,
        _ => {
            errs.push("proxies 应该是节点定义的列表（至少一个）".to_string());
            return errs;
        }
    };
    let mut seen: Vec<V> = Vec::new();
    for (i, p) in px.items().iter().enumerate() {
        let i = i + 1;
        let n = p.as_dict().and_then(|d| d.get("name")).unwrap_or(V::None);
        let named = match n.as_str() {
            Some(s) => format!("「{s}」"),
            None => String::new(),
        };
        let place = format!("第 {i} 个节点{named}");
        let Some(p) = p.as_dict() else {
            errs.push(format!("{place}应该是对象"));
            continue;
        };
        if !fill_name_ok(&n) || FILL_BUILTIN.contains(&n.as_str().unwrap_or("")) {
            errs.push(format!("{place}：name 不能是空的，首尾不能有空格，不能有控制字符，不能以 CCA- 开头，也不能是 DIRECT、REJECT 这些内置的名字"));
        } else if seen.iter().any(|x| x.py_eq(&n)) {
            errs.push(format!("{place}：名字重复了"));
        }
        seen.push(n);
        if !p.str("type").is_some_and(|x| re!(r"^[A-Za-z0-9_-]{1,32}$").matches(&x)) {
            errs.push(format!("{place}：type 不对"));
        }
        if !p.str("server").is_some_and(|x| re!(r"^[^\s\x00-\x1f\x7f]{1,255}$").matches(&x)) {
            errs.push(format!("{place}：server 不对"));
        }
        let mut port = p.get("port").unwrap_or(V::None);
        if let Some(s) = port.as_str() {
            if re!(r"^\d{1,5}$").matches(s) {
                port = V::Int(text::to_int(s).expect("刚核对过是数字"));
            }
        }
        if !port.as_int().is_some_and(|n| 0 < n && n < 65536) {
            errs.push(format!("{place}：port 应该是 1–65535"));
        }
    }
    errs
}

/// 参考节点：{'id': 摘要, 'group': 策略组, 'proxies': [节点定义…]}——各个 Team 的配置里带的节点（照加入的先后）；同名的先出现的算数，
/// 策略组照第一份有节点的。都没有是 None。id 随内容变：路由器按它认这一版有没有在自己的内核上校验过
pub fn policy_fill() -> Option<Dict> {
    let teams = super::team::grants();
    let parts: Vec<(V, V)> = teams.iter().filter_map(|g| g.doc.dict("nodes")).map(|n| (n.at("group"), n.at("proxies"))).collect();
    let group = parts.first()?.0.clone();
    let mut seen: HashSet<String> = HashSet::new();
    let mut all: Vec<V> = Vec::new();
    for p in parts.iter().filter_map(|(_, p)| p.as_list()).flat_map(|l| l.items()) {
        if p.as_dict().and_then(|d| d.str("name")).is_some_and(|n| seen.insert(n.to_string())) {
            all.push(p);
        }
    }
    let proxies = V::from(all);
    let s = json::dumps(&V::from(vec![group.clone(), proxies.clone()]), json::Fmt::new().utf8().sort_keys());
    let out = Dict::new();
    out.set("id", &sha256_hex(s)[..16]);
    out.set("group", group);
    out.set("proxies", proxies);
    Some(out)
}

/// 节点的摘要：类型 + 服务器 + 端口 + TLS 域名（小写，去掉末尾的点），sha256 的前 16 位；没有服务器是空串。
/// config.json 的 node_ids 存的就是它，路由器上改了名也认得出是同一个节点
pub fn node_fp(kind: Option<V>, server: Option<V>, port: Option<V>, sni: Option<V>) -> String {
    let clean = |v: &Option<V>| text::strip(&str_or_empty(v)).to_lowercase();
    let server = clean(&server).trim_end_matches('.').to_string();
    if server.is_empty() {
        return String::new();
    }
    let s = format!("{}|{}|{}|{}", clean(&kind), server, text::strip(&str_or_empty(&port)), clean(&sni).trim_end_matches('.'));
    sha256_hex(s)[..16].to_string()
}

/// `c['node_ids']`（不是字典就当空的）
pub fn node_ids(c: &Dict) -> Dict {
    c.dict("node_ids").unwrap_or_default()
}

/// 参考节点里一个节点定义的摘要
pub fn fill_fp(p: &Dict) -> String {
    let sni = p.get("servername").filter(|v| v.truthy()).or_else(|| p.get("sni"));
    node_fp(p.get("type"), p.get("server"), p.get("port"), sni)
}

/// Team 的配置里指定的安装节点（install_node）：各个 Team 的配置里第一个写了的；没有、不合规都是空的
pub fn policy_install_node() -> String {
    let teams = super::team::grants();
    for n in teams.iter().filter_map(|g| g.doc.get("install_node")) {
        if let Some(s) = n.as_str().filter(|s| !s.is_empty() && fill_name_ok(&n) && !FILL_BUILTIN.contains(s)) {
            return s.to_string();
        }
    }
    String::new()
}

/// 参考节点怎么补进一份配置：have 是配置里的节点 [(名字, 摘要)]，names 是节点和策略组的全部名字，f 是参考节点
/// （`policy_fill()` 的结果）。返回 (要加的节点定义, 要补进策略组的名字, 策略组名)。同名的节点是用户自己的（只补进组），
/// 名字被策略组占了的不补，用户已经有同一个节点（摘要一样）只是叫法不同的用他的名字，要经别的节点连接
/// （dialer-proxy）而那个节点没有的不补
pub fn fill_plan(have: &[(String, String)], names: &[String], f: Option<&Dict>) -> (Vec<Dict>, Vec<String>, String) {
    let Some(f) = f else {
        return (Vec::new(), Vec::new(), String::new());
    };
    let proxies: Vec<Dict> = f.list("proxies").unwrap_or_default().items().iter().filter_map(|p| p.as_dict()).collect();
    let name_of = |p: &Dict| p.at("name").py_str();
    let px: HashSet<&str> = have.iter().map(|(n, _)| n.as_str()).collect();
    // 摘要 → 用户配置里第一个这个摘要的节点名
    let by = |g: &str| have.iter().find(|(_, x)| !x.is_empty() && x == g).map(|(n, _)| n.clone());
    let taken: HashSet<&str> =
        names.iter().map(|s| s.as_str()).chain(px.iter().copied()).chain(FILL_BUILTIN.iter().copied()).collect();
    let ok: HashSet<String> =
        proxies.iter().filter(|p| !taken.contains(name_of(p).as_str()) && by(&fill_fp(p)).is_none()).map(name_of).collect();
    let (mut add, mut members) = (Vec::new(), Vec::new());
    for p in &proxies {
        let (n, g) = (name_of(p), fill_fp(p));
        let dp = p.get("dialer-proxy").filter(|v| v.truthy());
        if px.contains(n.as_str()) {
            members.push(n);
        } else if taken.contains(n.as_str()) {
            continue;
        } else if let Some(theirs) = by(&g).filter(|_| !g.is_empty()) {
            members.push(theirs);
        } else if dp.as_ref().is_some_and(|d| !d.as_str().is_some_and(|s| taken.contains(s) || ok.contains(s))) {
            continue;
        } else {
            add.push(p.clone());
            members.push(n);
        }
    }
    let mut uniq: Vec<String> = Vec::new(); // list(dict.fromkeys(members))：去重，保持先后
    for m in members {
        if !uniq.contains(&m) {
            uniq.push(m);
        }
    }
    (add, uniq, f.at("group").py_str())
}

/// 可选节点里有没有这个名字
pub fn in_nodes(nodes: &Option<List>, n: &str) -> bool {
    nodes.as_ref().is_some_and(|l| l.has_str(n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{dict, list};

    #[test]
    fn node_fingerprint() {
        // 右边是 Python 的 node_fp()
        assert_eq!(
            node_fp(Some("VLESS".into()), Some(" Example.COM. ".into()), Some(443.into()), Some("SNI.example.com.".into())),
            "8f6083da5882fd49"
        );
        assert_eq!(node_fp(Some("ss".into()), Some("192.0.2.10".into()), Some("8388".into()), None), "60a7807f1456989d");
        assert_eq!(node_fp(Some("ss".into()), None, Some(1.into()), None), "");
    }

    #[test]
    fn alias_fallback_names() {
        // team-N 换成「Team 的名字-N」；别的别名接在 Team 的名字后面
        assert_eq!(alias_fallback("team-1", "Lab").as_deref(), Some("Lab-1"));
        assert_eq!(alias_fallback("team-12", "设计 组").as_deref(), Some("设计组-12"), "空格去掉");
        assert_eq!(alias_fallback("alice", "书房(组)").as_deref(), Some("书房组-alice"), "括号去掉");
        assert_eq!(alias_fallback("team-x", "A").as_deref(), Some("A-team-x"), "不是 team-数字 的照原样接");
        assert_eq!(alias_fallback("team-007", "Lab").as_deref(), Some("Lab-team-007"), "带前导 0 的不是以前默认编的：照原样接");
        // 太长了截短 Team 的名字（别名最多 24 格宽）；截到末尾是连字符的去掉
        let long = alias_fallback("team-3", "一二三四五六七八九十一二三").expect("截短了拼得出来");
        assert_eq!(long, "一二三四五六七八九十一-3");
        assert!(alias_ok(&V::from(long.as_str())));
        assert_eq!(alias_fallback("team-1", "ab-------------------------").as_deref(), Some("ab-1"));
        // Team 的名字去掉不能有的字符以后什么都不剩、别名本身太长：拼不出来
        assert_eq!(alias_fallback("team-1", "(  )"), None);
        assert_eq!(alias_fallback("一二三四五六七八九十一二", "Lab"), None);
    }

    #[test]
    fn team_default_names() {
        assert_eq!(team_default_alias("Lab", 3), "Lab-3");
        assert_eq!(team_default_alias("设计 组", 12), "设计组-12", "别名不能有的字符去掉");
        assert_eq!(team_default_alias("(  )", 1), "team-1", "名字里一个能用的字都没有：还是 team-N");
        assert_eq!(team_default_alias("一二三四五六七八九十一二三", 3), "一二三四五六七八九十一-3", "太长了截短");
        assert_eq!(team_default_alias("Lab-2", 3), "Lab-2-3");
        // 反过来认：照名字重新拼一遍一样才算；以前默认的 team-N 也算
        for (alias, team, n) in [
            ("Lab-3", "Lab", Some(3)),
            ("设计组-12", "设计 组", Some(12)),
            ("Lab-2-3", "Lab-2", Some(3)),
            ("一二三四五六七八九十一-3", "一二三四五六七八九十一二三", Some(3)),
            ("team-3", "Lab", Some(3)),
            ("team-1", "(  )", Some(1)),
            ("team-3", "team", Some(3)),
            ("team-007", "Lab", None),
            ("Lab-03", "Lab", None),
            ("Lab-0", "Lab", None),
            ("Lab-x", "Lab", None),
            ("Other-3", "Lab", None),
            ("Lab", "Lab", None),
            ("Lab-", "Lab", None),
        ] {
            assert_eq!(team_default_n(alias, team), n, "{alias}（{team}）");
        }
        assert_eq!((legacy_n("team-7"), legacy_n("team-"), legacy_n("team-x"), legacy_n("Lab-7")), (Some(7), None, None, None));
        // 以前只编过从 1 起、不带前导 0 的：team-007、team-0 是管理员自己起的
        assert_eq!((legacy_n("team-007"), legacy_n("team-0"), legacy_n("team-12")), (None, None, Some(12)));
    }

    #[test]
    fn alias_picks() {
        let f =
            |tid: &str, locked: bool| AliasFrom { alias: format!("{tid}-1"), tid: tid.into(), team: tid.to_uppercase(), locked };
        let pick = |fs: &[AliasFrom], want: Option<&str>| alias_pick(fs, want).map(|(f, chosen)| (f.tid.clone(), chosen));
        let two = [f("a", false), f("b", false)];
        // 照加入的先后第一个；这台设备上选过的优先
        assert_eq!(pick(&two, None), Some(("a".into(), false)));
        assert_eq!(pick(&two, Some("b")), Some(("b".into(), true)));
        assert_eq!(pick(&two, Some("a")), Some(("a".into(), true)), "选的就是先加入的：也算选过");
        assert_eq!(pick(&two, Some("gone")), Some(("a".into(), false)), "选的 Team 不再给别名：照加入的先后");
        assert_eq!(alias_choices(&two).len(), 2);
        // 先加入的锁定了别名：还是它，也只能选它
        let first_locked = [f("a", true), f("b", false)];
        assert_eq!(pick(&first_locked, Some("b")), Some(("a".into(), false)));
        assert_eq!(alias_choices(&first_locked).iter().map(|f| f.tid.as_str()).collect::<Vec<_>>(), ["a"]);
        // 后加入的锁定了：选了它才照它的锁定；两个都能选
        let later_locked = [f("a", false), f("b", true)];
        assert!(!alias_pick(&later_locked, None).expect("有").0.locked);
        assert!(alias_pick(&later_locked, Some("b")).expect("有").0.locked);
        assert_eq!(alias_choices(&later_locked).len(), 2);
        assert_eq!(pick(&[], Some("a")), None);
        assert!(alias_choices(&[]).is_empty());
    }

    /// solve_names 的几种样子：插进一个、对调、自己起的占着、换回去、两个 Team 给了同一个、Team 起的让出来、照旧的占着、太长
    #[test]
    fn names_by_rule() {
        use NameRole::{Fixed, Stale};
        let t = |want: &str, rank: usize| NameRole::Team { want: want.into(), fallback: Some(format!("T{rank}-{want}")), rank };
        let slot = |cur: &str, i: usize, role: NameRole| NameSlot { cur: cur.into(), email: format!("u{i}@example.com"), role };
        let names = |s: &[NameSlot]| solve_names(s, true).into_iter().map(|(a, _)| a).collect::<Vec<_>>();
        // 在前面插进一个（还没有别名）、后面的挨个挪一位：一次分好，没有中间的 fallback
        let s = [slot("", 0, t("a1", 0)), slot("a1", 1, t("a2", 0)), slot("a2", 2, t("a3", 0)), slot("a3", 3, t("a4", 0))];
        assert_eq!(names(&s), ["a1", "a2", "a3", "a4"]);
        assert!(solve_names(&s, true).iter().all(|(_, g)| *g == NameGot::Want));
        // 两个对调
        assert_eq!(names(&[slot("x", 0, t("y", 0)), slot("y", 1, t("x", 0))]), ["y", "x"]);
        // 自己起的占着：换成 fallback（说得出谁占着）；不退一步时照旧
        let s = [slot("a", 0, Fixed), slot("", 1, t("a", 0))];
        assert_eq!(solve_names(&s, true)[1], ("T0-a".into(), NameGot::Fallback { holder: Some(0) }));
        assert_eq!(solve_names(&s, false)[1], (String::new(), NameGot::Stuck { holder: Some(0) }));
        // 用着 fallback 的：占着的那个改了名，换回 Team 给的
        assert_eq!(solve_names(&[slot("b", 0, Fixed), slot("T0-a", 1, t("a", 0))], true)[1], ("a".into(), NameGot::Want));
        // 两个 Team 给了同一个：先加入的那个 Team 给的（rank 小）用，和谁先来、谁现在用着无关
        assert_eq!(names(&[slot("a", 0, t("a", 1)), slot("", 1, t("a", 0))]), ["T1-a", "a"]);
        // Team 起的、现在没人给它的：没人要就留着；Team 给了别的账号就让出来、只写邮箱
        assert_eq!(names(&[slot("a", 0, Stale), slot("b", 1, t("b", 0))]), ["a", "b"]);
        let s = [slot("a", 0, Stale), slot("", 1, t("a", 0))];
        assert_eq!(solve_names(&s, true), [(String::new(), NameGot::Yielded { to: 1 }), ("a".into(), NameGot::Want)]);
        // fallback 也被占着：照旧，占着现在的（后面要它的也用不上）
        let s = [slot("a", 0, Fixed), slot("T0-a", 1, Fixed), slot("c", 2, t("a", 0)), slot("", 3, t("c", 1))];
        let got = solve_names(&s, true);
        assert_eq!(got[2], ("c".into(), NameGot::Stuck { holder: Some(0) }));
        assert_eq!(got[3], ("T1-c".into(), NameGot::Fallback { holder: Some(2) }));
        // 加上邮箱太长：谁都用不了
        let long = NameRole::Team { want: "x".repeat(90), fallback: None, rank: 0 };
        assert_eq!(solve_names(&[slot("", 0, long)], true)[0], (String::new(), NameGot::Stuck { holder: None }));
        // 第三方 API 账号（只有名字）也占着
        assert_eq!(
            names(&[NameSlot { cur: "kimi".into(), email: String::new(), role: Fixed }, slot("", 1, t("kimi", 0))]),
            ["kimi", "T0-kimi"]
        );
    }

    /// solve_names 随机试几千张表（别名从几个里挑，常常撞）：别名不重；不动的照旧；Team 起的只让给 Team 给了它的那个；用不上 Team 给的，
    /// 是被不动的、照旧的或者先挑的（rank 小、一样时排在前面的）用着；fallback 同样；拿结果再分一遍不变
    #[test]
    fn names_hold_up() {
        let mut seed: u64 = 0x5eed_cafe;
        let mut rnd = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) % n as u64) as usize
        };
        let pool = ["a", "b", "c", "d", "T0-a", "T1-a", "T0-b"];
        let prio = |s: &[NameSlot], i: usize| match &s[i].role {
            NameRole::Team { rank, .. } => (*rank, i),
            _ => (usize::MAX, i),
        };
        for case in 0..4000 {
            let n = 1 + rnd(7);
            let mut used = HashSet::new();
            let slots: Vec<NameSlot> = (0..n)
                .map(|i| {
                    let mut cur = if rnd(4) == 0 { String::new() } else { pool[rnd(pool.len())].to_string() };
                    if !cur.is_empty() && !used.insert(cur.clone()) {
                        cur.clear();
                    }
                    let role = match rnd(10) {
                        0..=2 => NameRole::Fixed,
                        3 if !cur.is_empty() => NameRole::Stale,
                        _ => {
                            let (want, rank) = (pool[rnd(4)].to_string(), rnd(3));
                            NameRole::Team { fallback: (rnd(5) != 0).then(|| format!("T{rank}-{want}")), want, rank }
                        }
                    };
                    NameSlot { cur, email: format!("u{i}@example.com"), role }
                })
                .collect();
            for fb in [true, false] {
                let got = solve_names(&slots, fb);
                let ctx = format!("第 {case} 张（fallback {fb}）");
                let mut seen = HashSet::new();
                for (a, _) in &got {
                    assert!(a.is_empty() || seen.insert(a.clone()), "{ctx}：别名 {a} 重了");
                }
                // 用不上 name 的 i：name 最后是被不动的、照旧的或者比 i 先挑的用着。排在后面的只能是占着自己现在的别名、挪不走
                // （不退一步，或者它的 fallback 也被别的账号用着）：别名不会被抢走
                let beaten = |i: usize, name: &str| {
                    let h = got.iter().position(|(a, _)| a == name).unwrap_or_else(|| panic!("{ctx}：{i} 用不上的 {name} 没人用"));
                    let held = matches!(slots[h].role, NameRole::Fixed) || matches!(got[h].1, NameGot::Stuck { .. });
                    if h == i || held || prio(&slots, h) < prio(&slots, i) {
                        assert_ne!(h, i, "{ctx}");
                        return;
                    }
                    assert_eq!(got[h].0, slots[h].cur, "{ctx}：{i} 用不上 {name}，用着它的 {h} 排在后面、也不是本来就用着");
                    if let NameRole::Team { fallback: Some(f), .. } = &slots[h].role {
                        assert!(!fb || got.iter().any(|(a, _)| a == f), "{ctx}：{h} 的 {f} 没人用，却占着 {i} 要的 {name}");
                    }
                };
                for (i, (a, g)) in got.iter().enumerate() {
                    let s = &slots[i];
                    match (&s.role, g) {
                        (NameRole::Fixed, NameGot::Kept) | (NameRole::Stale, NameGot::Kept) => assert_eq!(*a, s.cur, "{ctx}"),
                        (NameRole::Stale, NameGot::Yielded { to }) => {
                            assert!(
                                a.is_empty() && got[*to].0 == s.cur && matches!(slots[*to].role, NameRole::Team { .. }),
                                "{ctx}"
                            )
                        }
                        (NameRole::Team { want, .. }, NameGot::Want) => assert_eq!(a, want, "{ctx}"),
                        (NameRole::Team { want, fallback, .. }, NameGot::Fallback { holder }) => {
                            assert!(
                                fb && fallback.as_ref() == Some(a) && *holder == got.iter().position(|(x, _)| x == want),
                                "{ctx}"
                            );
                            beaten(i, want);
                        }
                        (NameRole::Team { want, fallback, .. }, NameGot::Stuck { .. }) => {
                            assert_eq!(*a, s.cur, "{ctx}");
                            beaten(i, want);
                            if let Some(f) = fallback.as_ref().filter(|_| fb) {
                                beaten(i, f);
                            }
                        }
                        other => panic!("{ctx}：{i} 不该是 {other:?}"),
                    }
                }
                // 拿结果再分一遍：一样（让出去了的只写邮箱、记录也去掉了：成了不动的）
                let again: Vec<NameSlot> = slots
                    .iter()
                    .zip(&got)
                    .map(|(s, (a, g))| NameSlot {
                        cur: a.clone(),
                        email: s.email.clone(),
                        role: if matches!(g, NameGot::Yielded { .. }) { NameRole::Fixed } else { s.role.clone() },
                    })
                    .collect();
                let names: Vec<String> = solve_names(&again, fb).into_iter().map(|(a, _)| a).collect();
                assert_eq!(names, got.iter().map(|(a, _)| a.clone()).collect::<Vec<_>>(), "{ctx}：再分一遍变了");
            }
        }
    }

    #[test]
    fn alias_rules() {
        assert!(alias_ok(&"工作".into()) && !alias_ok(&"".into()) && !alias_ok(&"a b".into()) && !alias_ok(&V::Int(1)));
        assert!(alias_ok(&"一二三四五六七八九十一二".into()) && !alias_ok(&"一二三四五六七八九十一二三".into()));
        let table = dict! { "主号(a@example.com)" => "US-A" };
        assert_eq!(alias_problem(&table, "主号"), "别名「主号」已经用在 主号（a@example.com） 上了");
        assert_eq!(alias_problem(&table, "a@b"), "别名里不能有空格、引号、括号、反斜杠或 @");
        assert_eq!(alias_problem(&table, "别的"), "");
        assert_eq!(
            node_alias(Some(&dict! { "nodes" => list!["新"], "node_renames" => dict! { "旧" => "中", "中" => "新" } }), "旧"),
            "新"
        );
        assert_eq!(node_alias(Some(&dict! { "nodes" => list!["旧"], "node_renames" => dict! { "旧" => "新" } }), "旧"), "旧");
        assert_eq!(node_alias(Some(&dict! { "node_renames" => dict! { "a" => "b", "b" => "a" } }), "a"), "a");
        assert_eq!(node_alias(None, "x"), "x");
    }

    #[test]
    fn problems() {
        let f = V::Dict(dict! { "version" => 2, "group" => "CCA-x", "proxies" => list![
            dict! { "name" => "DIRECT", "type" => "ss", "server" => "s.example.com", "port" => "443" },
            dict! { "name" => "n1", "type" => "b a d", "server" => "", "port" => 0 },
            dict! { "name" => "n1", "type" => "ss", "server" => "s", "port" => true },
            1,
        ] });
        assert_eq!(
            fill_problems(&f),
            [
                "version 应该是 1",
                "group 应该是策略组的名字（不能是空的，不能有控制字符，不能以 CCA- 开头）",
                "第 1 个节点「DIRECT」：name 不能是空的，首尾不能有空格，不能有控制字符，不能以 CCA- 开头，也不能是 DIRECT、REJECT 这些内置的名字",
                "第 2 个节点「n1」：type 不对",
                "第 2 个节点「n1」：server 不对",
                "第 2 个节点「n1」：port 应该是 1–65535",
                "第 3 个节点「n1」：名字重复了",
                "第 3 个节点「n1」：port 应该是 1–65535",
                "第 4 个节点应该是对象",
            ]
        );
    }

    #[test]
    fn fill_planning() {
        let f = dict! { "group" => "G", "proxies" => list![
            dict! { "name" => "mine", "type" => "ss", "server" => "a.example.com", "port" => 1 },
            dict! { "name" => "G2", "type" => "ss", "server" => "b.example.com", "port" => 2 },
            dict! { "name" => "same", "type" => "ss", "server" => "c.example.com", "port" => 3 },
            dict! { "name" => "via-missing", "type" => "ss", "server" => "d.example.com", "port" => 4, "dialer-proxy" => "nowhere" },
            dict! { "name" => "via-new", "type" => "ss", "server" => "e.example.com", "port" => 5, "dialer-proxy" => "new" },
            dict! { "name" => "new", "type" => "ss", "server" => "f.example.com", "port" => 6 },
        ] };
        let fp_c = node_fp(Some("ss".into()), Some("c.example.com".into()), Some(3.into()), None);
        let have = vec![("mine".to_string(), String::new()), ("theirs".to_string(), fp_c)];
        let names = vec!["mine".to_string(), "theirs".to_string(), "G2".to_string()];
        let (add, members, group) = fill_plan(&have, &names, Some(&f));
        assert_eq!(add.iter().map(|p| p.at("name").py_str()).collect::<Vec<_>>(), ["via-new", "new"]);
        assert_eq!(members, ["mine", "theirs", "via-new", "new"]);
        assert_eq!(group, "G");
        assert_eq!(fill_plan(&have, &names, None).2, "");
    }
}
