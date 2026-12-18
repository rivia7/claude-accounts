//! 代理中转在这台设备上的子命令（bash 的 `cca relay`；模型见 core/relay.rs，docs/dev/relay.md）：用哪个中转、几个 Team 都要经中转连的节点优先用
//! 谁的、Cloudflare 的优选 IP、给人和给 App 看的样子。
//!
//! 要问内核的（切没切过去、通不通、多快）在 bash（内置代理）和路由器的脚本里做，一行一项从 stdin 交进来：
//! - `K`：内核在运行
//! - `G<TAB>策略组<TAB>该选中的成员<TAB>现在选中的`（内核里没有这个组时最后一栏是空的）
//! - `T<TAB>策略组<TAB>成员<TAB>毫秒`（不通是空的）：经这个中转（或者它的一个优选 IP）到海外
//! - `N<TAB>槽位<TAB>毫秒`：账号的节点经现在的中转连，到海外
//!
//! 说不清是哪个、写错了的：stdout 一句话，退出码 3（bash 照它 die）。

use super::corenet::relay::NET;
use super::corenet::{builtin_only, client_builtin, core_bind, relay_groups, router_host};
use super::team::find_team;
use super::{arg, arity, Cmd};
use crate::core::base::Lock;
use crate::core::ctx::{cfg_save, ctx, slot_nodes};
use crate::core::model::cfg_load;
use crate::core::relay::{
    cf_sample, choice, forget_gone, front, ip_list, ip_ok, ips, lands, outside, pending, prefer, ranked, say_name, set_choice,
    set_ips, set_prefer, sets, top_prefer, Front, Ips, Land, Place, Set, DIRECT, IPS_MAX,
};
use crate::core::team::{grants, teams};
use crate::py::obj::{str_list, Dict, List, V};
use crate::py::time::{strftime_local, time};
use crate::py::{die, exit, io, json, R};
use crate::{dict, out};

pub const CMDS: &[Cmd] = &[
    Cmd::all("relay-show", cmd_relay_show),
    Cmd::all("relay-check", cmd_relay_check),
    Cmd::all("relay-use", cmd_relay_use),
    Cmd::all("relay-prefer", cmd_relay_prefer),
    Cmd::all("relay-ip", cmd_relay_ip),
    Cmd::all("relay-slots", cmd_relay_slots),
    Cmd::all("relay-speed", cmd_relay_speed),
];

/// 测速时从 Cloudflare 的地址里随机挑几个来试、最后留几个
const SAMPLE: usize = 200;
const KEEP: usize = 5;

fn place(s: &str) -> R<Place> {
    match Place::of(s) {
        Some(p) => Ok(p),
        None => die(format!("不认得的地方「{s}」（local | router）")),
    }
}

fn oops<T>(why: &str) -> R<T> {
    out!("{why}");
    exit(3)
}

/// 定了中转的 Team：写了是哪个（名字、编号）就是它，- 是全部
fn chosen(sel: &str) -> Result<Vec<Set>, String> {
    let all = sets();
    if sel == "-" || sel.is_empty() {
        if all.is_empty() {
            return Err("还没有代理中转：要 Team 的管理员先定（cca team relay Team add 节点）".into());
        }
        return Ok(all);
    }
    let t = find_team(Some(sel))?;
    let hit: Vec<Set> = all.into_iter().filter(|s| s.tid == t.id).collect();
    if hit.is_empty() {
        return Err(format!("「{}」没有定代理中转，或者这台设备的账号用不着它", t.name));
    }
    Ok(hit)
}

/// 名字说的是哪个中转、哪几个 Team 的：几个 Team 都有叫这个名字的（这台设备上它们是同一个节点）、网络直连，没写 Team 时是每个 Team 的
fn named(sets: &[Set], name: &str) -> Result<Vec<(Set, String)>, String> {
    let hit = |f: &dyn Fn(&str) -> bool| -> Vec<(Set, String)> {
        sets.iter().flat_map(|s| s.relays.iter().filter(|r| f(&r.name)).map(|r| (s.clone(), r.name.clone()))).collect()
    };
    let mut got = hit(&|n| n == name);
    if got.is_empty() && ["direct", "直连", "网络直连"].contains(&name.to_lowercase().as_str()) {
        return Ok(sets.iter().map(|s| (s.clone(), DIRECT.to_string())).collect());
    }
    if got.is_empty() {
        got = hit(&|n| n.to_lowercase() == name.to_lowercase());
    }
    match distinct(&got)[..] {
        [_] => Ok(got),
        [] => {
            let all = distinct(&hit(&|_| true)).join("、");
            Err(format!("没有叫「{name}」的中转（有：{all}；不经中转是 direct）"))
        }
        _ => Err(format!("「{name}」说的是哪一个：{}", distinct(&got).join("、"))),
    }
}

/// 里面说到的中转的名字（几个 Team 都有的只说一次）
fn distinct(l: &[(Set, String)]) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for (_, n) in l {
        if !out.contains(&n.as_str()) {
            out.push(n);
        }
    }
    out
}

/// 走 Cloudflare 的那一个（几个 Team 都有的是每个 Team 的，优先的那个 Team 在前）：写了名字就照它；没写时是现在选着的，再不然只有一个就是它
fn named_cf(c: &Dict, sets: &[Set], place: Place, name: &str) -> Result<Vec<(Set, String)>, String> {
    let sets = ranked(c, place, sets.to_vec());
    let cf = |s: &Set, n: &str| s.relays.iter().any(|r| r.name == n && r.cf);
    if name != "-" && !name.is_empty() {
        let got = named(&sets, name)?;
        let n = got[0].1.clone();
        let got: Vec<(Set, String)> = got.into_iter().filter(|(s, n)| cf(s, n)).collect();
        if got.is_empty() {
            return Err(format!("「{}」不走 Cloudflare，没有优选 IP（管理员定它时写 --cf 才有：cca team relay）", say_name(&n)));
        }
        return Ok(got);
    }
    let all: Vec<(Set, String)> =
        sets.iter().flat_map(|s| s.relays.iter().filter(|r| r.cf).map(|r| (s.clone(), r.name.clone()))).collect();
    let now: Vec<(Set, String)> = all.iter().filter(|(s, n)| choice(c, s, place).name == *n).cloned().collect();
    let pick = match (&distinct(&now)[..], &distinct(&all)[..]) {
        ([n], _) | (_, [n]) => n.to_string(),
        (_, []) => return Err("中转里没有走 Cloudflare 的：测速、优选 IP 只给它们".into()),
        (_, names) => return Err(format!("写是哪个中转：{}", names.join("、"))),
    };
    Ok(all.into_iter().filter(|(_, n)| *n == pick).collect())
}

/// 说的是哪个 Team 的：只有一个时是它的编号，几个时是 -（bash 接着拿它当 --team 用）
fn which(l: &[(Set, String)]) -> &str {
    match l {
        [(s, _)] => &s.tid,
        _ => "-",
    }
}

/// relay-use local|router Team|- 节点|direct：这台设备（内置代理、路由器各记各的）用哪个中转；没写 Team 时，有它的 Team 都换。stdout 一行：
/// Team 的编号（几个是 -）\t1（有节点经别的 Team 的中转连，换了它的不起作用）| 0\t改好以后说的那句
fn cmd_relay_use(args: &[String]) -> R<()> {
    arity("relay-use", args, 3, 3)?;
    let place = place(&args[0])?;
    let picked = match chosen(&args[1]).and_then(|s| named(&s, &args[2])) {
        Ok(p) => p,
        Err(why) => return oops(&why),
    };
    {
        let _lock = Lock::acquire()?;
        let c = cfg_load()?;
        let mut dirty = false;
        for (s, n) in &picked {
            let cur = choice(&c, s, place);
            // 没选过、正好是默认的那个：也记下（以后 Team 换了先后不跟着变）
            if cur.name != *n || cur.at == 0 {
                set_choice(&c, &s.tid, place, n, (time() as i64).max(cur.at + 1));
                dirty = true;
            }
        }
        if dirty {
            save(&c)?;
        }
    }
    let (c, all) = (ctx()?.0, sets());
    let (say, lost) = View::new(&c, place, &all).use_say(&picked);
    out!("{}\t{}\t{say}", which(&picked), lost as u8);
    Ok(())
}

/// 在一个地方（内置代理、路由器）看各个 Team 的中转
struct View<'a> {
    c: &'a Dict,
    place: Place,
    /// 定了中转的 Team，全部的（要说的可能只是其中一个）
    all: &'a [Set],
    /// 要经中转连的节点各经谁的
    lands: Vec<Land>,
    /// 其中这台设备的账号在用的，照槽位的先后
    used: Vec<Land>,
}

impl View<'_> {
    fn new<'a>(c: &'a Dict, place: Place, all: &'a [Set]) -> View<'a> {
        let lands = lands(c, place, all);
        let mut used: Vec<Land> = Vec::new();
        for n in if lands.is_empty() { Vec::new() } else { slot_nodes(c) } {
            if let Some(l) = lands.iter().find(|l| l.node == n && !used.contains(l)) {
                used.push(l.clone());
            }
        }
        View { c, place, all, lands, used }
    }

    fn pick(&self, s: &Set) -> String {
        choice(self.c, s, self.place).name
    }

    /// 经它们连的是哪几个 Team 的中转：「甲」「乙」；共用路由器的别的设备的 Team，这台不在里面的不知道叫什么
    fn winners(&self, l: &[&Land]) -> String {
        let own: String =
            self.all.iter().filter(|s| l.iter().any(|l| l.by() == s.tid)).map(|s| format!("「{}」", s.team)).collect();
        match l.iter().any(|l| outside(l.by())) {
            true if own.is_empty() => OUTSIDE.into(),
            true => format!("{own}和{OUTSIDE}"),
            false => own,
        }
    }

    /// 换好以后说的一句（bash 的 relay_follow 在后面加「（路由器）」「（内置代理）」，手机上也照它说），和有没有节点经别的 Team 的中转连：
    /// 换了它的对那几个不起作用，照实说（那个 Team 用的也是这一个中转时一样，不用说）
    fn use_say(&self, picked: &[(Set, String)]) -> (String, bool) {
        let same = |tid: &str, n: &str| self.all.iter().any(|s| s.tid == tid && self.pick(s) == n);
        let (mut plain, mut out): (Vec<&(Set, String)>, Vec<String>) = (Vec::new(), Vec::new());
        for p in picked {
            let (s, n) = p;
            let lost: Vec<&Land> = self.used.iter().filter(|l| lost(l, s) && !same(l.by(), n)).collect();
            if lost.is_empty() {
                plain.push(p);
                continue;
            }
            let by = self.winners(&lost);
            out.push(if self.used.iter().any(|l| l.by() == s.tid) {
                format!("「{}」的账号{}，和别的 Team 共用的 {} 个节点除外（经{by}的中转连）", s.team, how(n), lost.len())
            } else {
                format!("「{}」记下了{}，但它的节点现在都经{by}的中转连", s.team, say_name(n))
            });
        }
        let some_lost = !out.is_empty();
        if let Some((_, n)) = plain.first() {
            let who: String = plain.iter().map(|(s, _)| format!("「{}」", s.team)).collect();
            out.insert(0, format!("{who}的账号{}", how(n)));
        }
        (out.join("；"), some_lost)
    }
}

/// 后面总接着「的」
const OUTSIDE: &str = "别的设备的 Team ";

/// 这个 Team 也要它经自己的中转，但现在经的是别的 Team 的
fn lost(l: &Land, s: &Set) -> bool {
    l.by() != s.tid && l.teams.contains(&s.tid)
}

fn how(n: &str) -> String {
    if n == DIRECT {
        "不经中转，直接连".into()
    } else {
        format!("经 {n} 连")
    }
}

/// 有没有哪个账号在用的节点几个 Team 都要它经中转连、还没选过优先用谁的（bash 的 relay_ask：先问一句）
pub fn relay_open(c: &Dict, place: Place) -> bool {
    let all = sets();
    let v = View::new(c, place, &all);
    v.used.iter().any(|l| l.open())
}

/// relay-prefer ask local|router new|all：几个 Team 都要它经中转连的节点，优先用哪个 Team 的中转。new：只看还没选过的，没有时 stdout 是空的；
/// all：选过的也看，没有时退出码 3（stdout 是为什么）。stdout 第一行：几个节点\t它们的名字\t现在经的是哪个 Team 的（它的编号），往下一个 Team
/// 一行：编号\t名字\t它的中转。
/// relay-prefer set local|router Team：记下优先用它的；另一边还没选过的也照它（不问第二遍）。stdout 一行：编号\t名字
fn cmd_relay_prefer(args: &[String]) -> R<()> {
    arity("relay-prefer", args, 3, 3)?;
    let (place, all) = (place(&args[1])?, sets());
    match (args[0].as_str(), args[2].as_str()) {
        ("ask", what @ ("new" | "all")) => {
            let c = ctx()?.0;
            let v = View::new(&c, place, &all);
            let hit: Vec<&Land> = v.used.iter().filter(|l| if what == "new" { l.open() } else { l.shared() }).collect();
            if hit.is_empty() {
                return if what == "new" { Ok(()) } else { oops(NOT_SHARED) };
            }
            let who: Vec<Set> = all.iter().filter(|s| hit.iter().any(|l| l.teams.contains(&s.tid))).cloned().collect();
            let now = &ranked(&c, place, who.clone())[0].tid;
            out!("{}\t{}\t{now}", hit.len(), some(hit.iter().map(|l| l.node.as_str())));
            for s in &who {
                out!("{}\t{}\t中转：{}", s.tid, s.team, some(s.relays.iter().map(|r| r.name.as_str())));
            }
            Ok(())
        }
        ("set", team) => {
            let s = match find_team(Some(team)) {
                Ok(t) => all.iter().find(|s| s.tid == t.id),
                Err(why) => return oops(&why),
            };
            let _lock = Lock::acquire()?;
            let c = ctx()?.0; // 账号在用哪些节点要看账号表
            let shares = |p: Place, new: bool| {
                let v = View::new(&c, p, &all);
                let mine = |l: &&Land| s.is_some_and(|s| l.teams.contains(&s.tid)) && l.shared();
                v.used.iter().filter(mine).any(|l| !new || l.open())
            };
            let Some(s) = s.filter(|_| shares(place, false)) else { return oops(NOT_SHARED) };
            let other = if place == Place::Local { Place::Router } else { Place::Local };
            let both = shares(other, true);
            let mut dirty = put_first(&c, &all, s, place, time() as i64);
            if both {
                dirty |= put_first(&c, &all, s, other, time() as i64);
            }
            if dirty {
                save(&c)?;
            }
            out!("{}\t{}", s.tid, s.team);
            Ok(())
        }
        _ => die("用法: py relay-prefer ask local|router new|all | set local|router Team"),
    }
}

const NOT_SHARED: &str = "账号在用的节点里没有和别的 Team 共用、都要经中转连的：各照各的 Team 的中转，不用选";

/// 排到最前面：时间比别的 Team 的都新（同一秒里换了两次、别的设备的钟快了也算数）。返回记下了没有（已经在最前面的不动）
fn put_first(c: &Dict, all: &[Set], s: &Set, place: Place, now: i64) -> bool {
    let top = top_prefer(c, place, all, &s.tid);
    if prefer(c, &s.tid, place) > top {
        return false;
    }
    set_prefer(c, &s.tid, place, now.max(top + 1));
    true
}

/// 前三个的名字，多的说「等」
fn some<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let all: Vec<&str> = names.collect();
    all[..all.len().min(3)].join("、") + if all.len() > 3 { " 等" } else { "" }
}

/// 存上（顺手去掉退出了的 Team 记着的），手机上那台电脑的一栏跟着变
fn save(c: &Dict) -> R<()> {
    forget_gone(c, &teams().into_iter().map(|t| t.id).collect::<Vec<_>>());
    cfg_save(c)?;
    crate::cmd::remote::status_kick();
    Ok(())
}

/// relay-ip local|router Team|- 节点|- [off | IP…]：一个走 Cloudflare 的中转连哪些优选 IP（好的在前，用第一个通的）；off 是不用（照节点自己的
/// 域名连）。不写 IP 是看现在的。没写 Team 时，有这个中转的 Team 都改。stdout 一行：Team 的编号（几个是 -）\tTeam 的名字\t节点\t「、」连起来的 IP
/// （没有是 -）\t1（改了）| 0\t几个 IP
fn cmd_relay_ip(args: &[String]) -> R<()> {
    arity("relay-ip", args, 3, 3 + IPS_MAX + 1)?;
    let place = place(&args[0])?;
    let want: Vec<&str> = args[3..].iter().flat_map(|a| a.split([',', '，', '、', ' '])).filter(|s| !s.is_empty()).collect();
    let off = want == ["off"];
    if let Some(bad) = want.iter().find(|s| !off && !ip_ok(s)) {
        return oops(&format!("「{bad}」不是能连的 IP 地址（一个或者几个，空格隔开；不用优选 IP 是 off）"));
    }
    let list = if off { Vec::new() } else { ip_list(&want) };
    if want.len() > IPS_MAX {
        return oops(&format!("最多 {IPS_MAX} 个优选 IP"));
    }
    let set = match chosen(&args[1]) {
        Ok(s) => s,
        Err(why) => return oops(&why),
    };
    let c = cfg_load()?;
    let got = match named_cf(&c, &set, place, &args[2]) {
        Ok(x) => x,
        Err(why) => return oops(&why),
    };
    let (s, n) = &got[0];
    let mut changed = false;
    let mut now = ips(&c, s, place, n).list;
    if !want.is_empty() {
        changed = put_ips(&got, place, &list, "hand")?;
        now = list;
    }
    let show = if now.is_empty() { "-".to_string() } else { now.join("、") };
    out!("{}\t{}\t{n}\t{show}\t{}\t{}", which(&got), s.team, changed as u8, now.len());
    Ok(())
}

/// 记下优选 IP，返回名单变了没有（测速测出来一样的也记：时间新了）
fn put_ips(to: &[(Set, String)], place: Place, list: &[String], by: &str) -> R<bool> {
    let _lock = Lock::acquire()?;
    let c = cfg_load()?;
    let (mut changed, mut dirty) = (false, false);
    for (s, name) in to {
        let cur = ips(&c, s, place, name);
        if cur.list == list && by == "hand" {
            continue;
        }
        set_ips(&c, &s.tid, place, name, &Ips { list: list.to_vec(), at: (time() as i64).max(cur.at + 1), by: by.into() });
        changed |= cur.list != list;
        dirty = true;
    }
    if dirty {
        save(&c)?;
    }
    Ok(changed)
}

/// relay-slots：走要经中转的节点的账号在哪几个槽位（一个节点取一个，空格隔开）：测账号的节点经中转通不通用
fn cmd_relay_slots(args: &[String]) -> R<()> {
    arity("relay-slots", args, 0, 0)?;
    let (c, all) = (ctx()?.0, sets());
    let v = View::new(&c, Place::Local, &all); // 经谁的中转和这里没关系：哪一边都是这几个节点
    out!("{}", v.slots(|_| true).iter().map(|(i, _)| i.to_string()).collect::<Vec<_>>().join(" "));
    Ok(())
}

impl View<'_> {
    /// 账号在用的这几个节点各在哪个槽位（一个节点取第一个）：[(槽位, 节点)]
    fn slots(&self, want: impl Fn(&Land) -> bool) -> Vec<(usize, &str)> {
        let want: Vec<&Land> = self.used.iter().filter(|l| want(l)).collect();
        if want.is_empty() {
            return Vec::new();
        }
        let at = slot_nodes(self.c);
        want.iter().filter_map(|l| Some((at.iter().position(|n| *n == l.node)? + 1, l.node.as_str()))).collect()
    }
}

// --- 测速（Cloudflare 的优选 IP）---

/// relay-speed plan local|router Team|- 节点|-：测哪个中转、拿哪些 IP 试。stdout 第一行：Team 的编号（几个 Team 都有它是 -）\tTeam 的名字\t节点\t上次测是几秒以前
/// （没测过是 -）；往下是测速脚本（bash 的 cf_speed_sh）前面的几行赋值：host、port、tls、iface、ips（上次挑的也在里面：和新的一起比）。
/// relay-speed save local|router Team 的编号|- 节点：stdin 是脚本的输出（R\tIP\t毫秒\t每秒字节数\t机房，没测下载是 -），挑出来存上。stdout 第一行
/// 是 1（名单变了）| 0，往下一行一个 IP：IP\t毫秒\t速度（给人看的，没测是 -）\t机房
fn cmd_relay_speed(args: &[String]) -> R<()> {
    arity("relay-speed", args, 4, 4)?;
    let place = place(&args[1])?;
    let set = match chosen(&args[2]) {
        Ok(s) => s,
        Err(why) => return oops(&why),
    };
    let c = cfg_load()?;
    let got = match named_cf(&c, &set, place, &args[3]) {
        Ok(x) => x,
        Err(why) => return oops(&why),
    };
    let (s, n) = &got[0];
    match args[0].as_str() {
        "plan" => {
            let Some(f) = front_of(s, n) else {
                return oops(&format!("看不出「{n}」连的是哪个域名（它的定义里要写 servername，或者 server 写域名）：测不了速"));
            };
            let mut list: Vec<String> = ips(&c, s, place, n).list.into_iter().filter(|ip| !ip.contains(':')).collect();
            let more = cf_sample(SAMPLE);
            list.extend(more.into_iter().filter(|ip| !list.contains(ip)).collect::<Vec<_>>());
            let iface = if place == Place::Local { core_bind(&c, &[]).map(|b| b.iface).unwrap_or_default() } else { String::new() };
            let had = ips(&c, s, place, n);
            let ago = if had.by == "test" { (time() as i64 - had.at).max(0).to_string() } else { "-".into() };
            out!("{}\t{}\t{n}\t{ago}", which(&got), s.team);
            // 域名、网卡名、IP 里只有字母、数字和 .-（front 查过域名）
            let tls = if f.tls { "1" } else { "" };
            out!("host='{}' port='{}' tls='{tls}' iface='{}'", f.host, f.port, iface.replace('\'', ""));
            out!("ips='{}'", list.join(" "));
            Ok(())
        }
        "save" => {
            let fast = best(&io::read_stdin_text());
            if fast.is_empty() {
                return oops("没有测出能用的 IP");
            }
            let list: Vec<String> = fast.iter().map(|g| g.ip.clone()).collect();
            let changed = put_ips(&got, place, &list, "test")?;
            out!("{}", changed as u8);
            for g in &fast {
                out!("{}\t{}\t{}\t{}", g.ip, g.ms, g.speed.map_or("-".into(), speed_say), g.at);
            }
            Ok(())
        }
        _ => oops("用法: py relay-speed plan|save local|router Team 节点"),
    }
}

/// 中转 name 在 Team 的配置里的定义连的是哪个域名
fn front_of(s: &Set, name: &str) -> Option<Front> {
    let gs = grants();
    let g = gs.iter().find(|g| g.id == s.tid)?;
    let px = g.doc.dict("nodes")?.list("proxies")?.items();
    let p = px.iter().filter_map(|p| p.as_dict()).find(|p| p.str("name").as_deref() == Some(name))?;
    front(&p)
}

#[derive(Debug, PartialEq)]
struct Got {
    ip: String,
    ms: i64,
    /// 每秒几个字节；没测下载是 None
    speed: Option<i64>,
    /// 连到了 Cloudflare 的哪个机房（HKG、SJC……）
    at: String,
}

/// 测速的结果里挑 KEEP 个：测过下载的照速度从快到慢，别的照延迟补上（当备用：第一个不通时用下一个）
fn best(text: &str) -> Vec<Got> {
    let mut all: Vec<Got> = Vec::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        if let ["R", ip, ms, speed, at] = f[..] {
            if let (true, Ok(ms)) = (ip_ok(ip) && !all.iter().any(|g| g.ip == ip), ms.parse()) {
                all.push(Got { ip: ip.into(), ms, speed: speed.parse().ok(), at: at.into() });
            }
        }
    }
    let (mut fast, mut rest): (Vec<Got>, Vec<Got>) = all.into_iter().partition(|g| g.speed.is_some_and(|v| v > 0));
    fast.sort_by_key(|g| std::cmp::Reverse(g.speed));
    // 下载没成的排最后
    rest.sort_by_key(|g| (g.speed.is_some(), g.ms));
    fast.extend(rest);
    fast.truncate(KEEP);
    fast
}

fn speed_say(v: i64) -> String {
    match v {
        0 => "下载没成".into(),
        v if v >= 1_000_000 => format!("{:.1} MB/s", v as f64 / 1e6),
        v => format!("{} KB/s", (v / 1000).max(1)),
    }
}

// --- 给人看的、给 App 的 ---

/// stdin 来的几行
#[derive(Default)]
struct Live {
    /// 内核在运行（问得到）
    running: bool,
    now: Vec<(String, String)>,
    ms: Vec<(String, Option<i64>)>,
    slots: Vec<(usize, Option<i64>)>,
    /// 有没有测过（有 T 行）
    tested: bool,
}

impl Live {
    fn read(text: &str) -> Live {
        let mut l = Live::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f[..] {
                ["K"] => l.running = true,
                ["G", g, _, now] => l.now.push((g.into(), now.into())),
                ["T", g, m, ms] => {
                    l.tested = true;
                    // 直连在路由器上叫 DIRECT、在内置代理里叫 CCA-DIRECT：各个 Team 的组里都有，连着组记
                    let m = if [DIRECT, NET].contains(&m) { format!("{g}/{DIRECT}") } else { m.to_string() };
                    l.ms.push((m, ms.parse().ok()));
                }
                ["N", i, ms] => {
                    if let Ok(i) = i.parse() {
                        l.slots.push((i, ms.parse().ok()));
                    }
                }
                _ => {}
            }
        }
        l
    }

    /// 现在选中的是哪个中转（节点名 | DIRECT）；内核没在跑、里面没有这个组是 None
    fn using(&self, s: &Set) -> Option<String> {
        let m = &self.now.iter().find(|(g, _)| *g == s.group())?.1;
        if [DIRECT, NET].contains(&m.as_str()) {
            return Some(DIRECT.into());
        }
        s.relays.iter().find(|r| s.member(&r.name) == *m).map(|r| r.name.clone())
    }

    /// 测出来的：None 没测，Some(None) 不通
    fn ms_of(&self, member: &str) -> Option<Option<i64>> {
        self.ms.iter().find(|(m, _)| m == member).map(|(_, v)| *v)
    }
}

fn ms_say(v: Option<Option<i64>>) -> String {
    match v {
        None => String::new(),
        Some(None) => "  不通".into(),
        Some(Some(n)) => format!("  {n} 毫秒"),
    }
}

fn when(at: i64) -> String {
    strftime_local("%m-%d %H:%M", at as f64)
}

/// relay-check local|router Team|-：stdin 同 relay-show。内核里用的就是选的那个吗。退出码 0 是；3 不是（stdout 说哪个 Team 的、现在用的
/// 是什么）；4 内核没在运行
fn cmd_relay_check(args: &[String]) -> R<()> {
    arity("relay-check", args, 2, 2)?;
    let place = place(&args[0])?;
    let set = match chosen(&args[1]) {
        Ok(s) => s,
        Err(why) => return oops(&why),
    };
    let live = Live::read(&io::read_stdin_text());
    if !live.running {
        return exit(4);
    }
    let (c, all) = (ctx()?.0, sets());
    let v = View::new(&c, place, &all);
    let want: Vec<String> = match place {
        Place::Local => relay_groups(&c),
        Place::Router => all.iter().filter(|s| v.used.iter().any(|l| l.by() == s.tid)).map(|s| s.group()).collect(),
    };
    let behind: Vec<String> = set.iter().filter_map(|s| v.behind(s, &live, &want)).collect();
    if behind.is_empty() {
        return Ok(());
    }
    oops(&behind.join("；"))
}

/// relay-show local|router [Team|-] [--json|--brief]：各个 Team 的中转，stdin 是内核那边的几行（没问就是空的）。没有 Team 定中转时退出码 3
/// （--json 照样输出，teams 是空的）。--brief：「测延迟」的结果说成一句（手机上点的照它显示）；内核没在运行、问不到时退出码 4，stdout 是为什么
fn cmd_relay_show(args: &[String]) -> R<()> {
    arity("relay-show", args, 1, 3)?;
    let place = place(&args[0])?;
    let (as_json, brief) = (arg(args, 2, "") == "--json", arg(args, 2, "") == "--brief");
    let set = match chosen(arg(args, 1, "-")) {
        Ok(s) => s,
        Err(_) if as_json && arg(args, 1, "-") == "-" => Vec::new(),
        Err(why) => return oops(&why),
    };
    let live = Live::read(&io::read_stdin_text());
    if brief && !live.running {
        out!("{}", not_running(place));
        return exit(4);
    }
    let (c, all) = (ctx()?.0, sets());
    let v = View::new(&c, place, &all);
    if brief {
        out!("{}", v.delays_say(&set, &live));
    } else if as_json {
        out!("{}", json::dumps(&V::Dict(v.show_json(&set, &live)), json::Fmt::new().utf8().indent(2)));
    } else {
        v.show_text(&set, &live).iter().for_each(|l| out!("{l}"));
    }
    Ok(())
}

fn ips_say(i: &Ips) -> String {
    match (i.list.len(), i.by.as_str()) {
        (0, _) => String::new(),
        (n, "test") => format!("；优选 IP {n} 个，{} 测的", when(i.at)),
        (n, _) => format!("；自己填的优选 IP {n} 个"),
    }
}

fn not_running(place: Place) -> &'static str {
    match place {
        Place::Local => "内置代理的内核现在没在运行",
        Place::Router => "没问到路由器上的内核（它没在运行，或者这台设备现在不在家）",
    }
}

impl View<'_> {
    /// 内核没跟上的话说是怎么了。want：内核里该有的组（不在里面的没有才对：这台机器的账号用不着它的中转，或者它的节点都经别的 Team 的中转连）
    fn behind(&self, s: &Set, live: &Live, want: &[String]) -> Option<String> {
        let pick = self.pick(s);
        match live.using(s) {
            _ if !want.contains(&s.group()) => None,
            Some(n) if n == pick => None,
            Some(n) => Some(format!("「{}」现在用的还是 {}", s.team, say_name(&n))),
            None => Some(format!("「{}」的中转还没有配进内核", s.team)),
        }
    }

    fn show_text(&self, sets: &[Set], live: &Live) -> Vec<String> {
        let (c, place) = (self.c, self.place);
        let mut out = Vec::new();
        for s in sets {
            let want = self.pick(s);
            let now = live.using(s);
            out.push(format!("「{}」的中转：", s.team));
            let cur = now.clone().unwrap_or_else(|| want.clone());
            let mark = |n: &str| if cur == n { "→" } else { " " };
            for r in &s.relays {
                let i = ips(c, s, place, &r.name);
                let kind = if r.cf { "走 Cloudflare" } else { "普通节点" };
                let m = s.member(&r.name);
                out.push(format!("  {} {}（{kind}{}）{}", mark(&r.name), r.name, ips_say(&i), ms_say(live.ms_of(&m))));
                if live.tested {
                    for ip in &i.list {
                        let got = live.ms_of(&format!("{m}-{ip}"));
                        out.push(format!("        {ip}{}", if got.is_none() { "  还没配进内核".into() } else { ms_say(got) }));
                    }
                }
            }
            out.push(format!("  {} 网络直连（不经中转）{}", mark(DIRECT), ms_say(live.ms_of(&format!("{}/{DIRECT}", s.group())))));
            if let Some(n) = now.filter(|n| *n != want) {
                out.push(format!("  ! 选的是 {}，内核里现在用的是 {}", say_name(&want), say_name(&n)));
            }
            let mut nodes: Vec<String> = Vec::new();
            if !live.slots.is_empty() {
                let ms = |i: usize| ms_say(live.slots.iter().find(|(x, _)| *x == i).map(|(_, v)| *v));
                nodes = self.slots(|l| l.by() == s.tid).iter().map(|(i, n)| format!("{n}{}", ms(*i).replace("  ", " "))).collect();
            }
            if nodes.is_empty() {
                nodes = self.lands.iter().filter(|l| l.by() == s.tid).map(|l| l.node.clone()).collect();
            }
            if !nodes.is_empty() {
                out.push(format!("    经它连的节点：{}", nodes.join("、")));
            }
            let lost: Vec<&Land> = self.lands.iter().filter(|l| lost(l, s)).collect();
            if !lost.is_empty() {
                out.push(format!("    经{}的中转连的节点：{}", self.winners(&lost), names(&lost)));
            }
        }
        let shared: Vec<&Land> = self.used.iter().filter(|l| l.shared() && sets.iter().any(|s| l.teams.contains(&s.tid))).collect();
        if !shared.is_empty() {
            let (who, by) = (names(&shared), self.winners(&shared));
            out.push(if shared.iter().any(|l| l.open()) {
                format!("  {who} 在几个 Team 里都要经中转连，还没选优先用谁的（现在用{by}的）：cca relay prefer")
            } else {
                format!("  {who} 在几个 Team 里都要经中转连，优先用{by}的；换一个：cca relay prefer")
            });
        }
        if !live.running {
            let more = match place {
                Place::Local => "用到它时才起，起来就照上面选的连",
                Place::Router => "上面是这台设备记着的",
            };
            out.push(format!("  {}：{more}", not_running(place)));
        }
        out
    }

    /// 测出来的延迟说成一句，和 Mac App 的「测延迟」下面那两行一个说法（Texts.relayDelays）
    fn delays_say(&self, sets: &[Set], live: &Live) -> String {
        let say = |n: &str, v: Option<i64>| format!("{n} {}", v.map_or("连不上".to_string(), |ms| format!("{ms} 毫秒")));
        let mut out: Vec<String> = Vec::new();
        for s in sets {
            let mut hops: Vec<String> =
                s.relays.iter().filter_map(|r| live.ms_of(&s.member(&r.name)).map(|v| say(&r.name, v))).collect();
            hops.extend(live.ms_of(&format!("{}/{DIRECT}", s.group())).map(|v| say(say_name(DIRECT), v)));
            let who = if sets.len() > 1 { format!("「{}」", s.team) } else { String::new() };
            if !hops.is_empty() {
                out.push(format!("{who}中转的延迟：{}", hops.join("，")));
            }
            let land: Vec<String> = self
                .slots(|l| l.by() == s.tid)
                .into_iter()
                .filter_map(|(i, n)| live.slots.iter().find(|(x, _)| *x == i).map(|(_, v)| say(n, *v)))
                .collect();
            if !land.is_empty() {
                let by = live.using(s).unwrap_or_else(|| self.pick(s));
                let by = if by == DIRECT { "直连".to_string() } else { format!("经 {by}") };
                out.push(format!("{who}节点的延迟（{by}）：{}", land.join("，")));
            }
        }
        if !out.is_empty() {
            return out.join("；");
        }
        let lost: Vec<&Land> = self.used.iter().filter(|l| sets.iter().any(|s| lost(l, s))).collect();
        if lost.is_empty() || self.used.iter().any(|l| sets.iter().any(|s| l.by() == s.tid)) {
            return "中转还没有配进内核".into();
        }
        format!("节点现在都经{}的中转连", self.winners(&lost))
    }

    /// {"version": 1, "kind": "relay", "place": "local" | "router", "running": 内核在不在运行, "teams": [team_doc…]}
    fn show_json(&self, sets: &[Set], live: &Live) -> Dict {
        let teams: Vec<V> = sets.iter().map(|s| V::Dict(self.team_doc(s, Some(live)))).collect();
        dict! { "version" => 1, "kind" => "relay", "place" => self.place.key(), "running" => live.running, "teams" => List::from_vec(teams) }
    }

    /// 一个 Team 的中转（show_json 的 teams[]、_gui state 的 config.relay）：{"team": 编号, "name", "use": 选的（节点 | "direct"）, "now": 内核里
    /// 现在用的（问不到是 null）, "relays": [{"name", "kind": "proxy" | "cf", "ips": […], "ips_epoch", "ips_by": "test" | "hand", "ms", "ips_ms"}],
    /// "direct_ms", "nodes": [{"name", "ms"}]}：nodes 是账号在用的节点里经它的中转连的。测过才有 ms 这几项，不通是 null；ips_ms 里没有的是还没
    /// 配进内核（路由器要重载一次）。live 是 None：没问内核，没有 now 和 ms 这几项。
    /// 有节点和别的 Team 共用（都要它经中转连）时另有："prefer": 现在优先用的是不是它的，"prefer_open": true（还没选过）；"shared": [{"name",
    /// "team": 编号}]（其中经别的 Team 的中转连的，是哪个 Team 的；共用路由器的别的设备的 Team，这台不在里面的是 null）
    fn team_doc(&self, s: &Set, live: Option<&Live>) -> Dict {
        let (c, place) = (self.c, self.place);
        let word = |n: &str| if n == DIRECT { "direct".to_string() } else { n.to_string() };
        let ms = |d: &Dict, k: &str, v: Option<Option<i64>>| {
            if let Some(v) = v {
                d.set(k, v.map_or(V::None, V::Int));
            }
        };
        let ms_of = |m: &str| live.and_then(|l| l.ms_of(m));
        let mut relays: Vec<V> = Vec::new();
        for r in &s.relays {
            let d = relay_doc(c, s, place, &r.name, r.cf);
            let m = s.member(&r.name);
            ms(&d, "ms", ms_of(&m));
            let i = ips(c, s, place, &r.name).list;
            if live.is_some_and(|l| l.tested) && !i.is_empty() {
                let all = Dict::new();
                for ip in &i {
                    ms(&all, ip, ms_of(&format!("{m}-{ip}")));
                }
                d.set("ips_ms", all);
            }
            relays.push(V::Dict(d));
        }
        let t = dict! { "team" => s.tid.as_str(), "name" => s.team.as_str(), "use" => word(&self.pick(s)) };
        if let Some(l) = live {
            t.set("now", l.using(s).map_or(V::None, |n| V::from(word(&n))));
        } else if place == Place::Router {
            t.set("pending", pending(c, self.all, s));
        }
        t.set("relays", List::from_vec(relays));
        ms(&t, "direct_ms", ms_of(&format!("{}/{DIRECT}", s.group())));
        let nodes: Vec<V> = self
            .slots(|l| l.by() == s.tid)
            .into_iter()
            .map(|(i, n)| {
                let d = dict! { "name" => n };
                ms(&d, "ms", live.and_then(|l| l.slots.iter().find(|(x, _)| *x == i)).map(|(_, v)| *v));
                V::Dict(d)
            })
            .collect();
        t.set("nodes", List::from_vec(nodes));
        let shared: Vec<&Land> = self.used.iter().filter(|l| l.shared()).collect();
        if !shared.iter().any(|l| l.teams.contains(&s.tid)) {
            return t;
        }
        let lost: Vec<&Land> = shared.iter().filter(|l| lost(l, s)).copied().collect();
        let first = ranked(c, place, self.all.to_vec()).into_iter().find(|s| shared.iter().any(|l| l.teams.contains(&s.tid)));
        t.set("prefer", lost.is_empty() && first.is_some_and(|f| f.tid == s.tid));
        if shared.iter().any(|l| l.teams.contains(&s.tid) && l.open()) {
            t.set("prefer_open", true);
        }
        if !lost.is_empty() {
            let by = |l: &Land| if outside(l.by()) { V::None } else { V::from(l.by()) };
            let l = lost.iter().map(|l| V::Dict(dict! { "name" => l.node.as_str(), "team" => by(l) }));
            t.set("shared", List::from_vec(l.collect()));
        }
        t
    }
}

fn names(l: &[&Land]) -> String {
    l.iter().map(|l| l.node.as_str()).collect::<Vec<_>>().join("、")
}

/// _gui state 的 config.relay（PROTOCOL 2.2；给手机的账号状态也从它挑）：{"router": [Team…], "local": [Team…]}，用得着哪一边给哪一边
/// （配置了路由器；本机客户端是内置代理，或者没有路由器、只能用它），每一项同 team_doc，路由器上的另有 pending（改过、还没同步到路由器上）。
/// 没有 Team 定中转时没有这一项
pub fn state_doc(c: &Dict) -> Option<Dict> {
    let all = sets();
    let d = Dict::new();
    for (place, on) in [(Place::Router, router_host(c)), (Place::Local, client_builtin(c) || builtin_only(c))] {
        if on && !all.is_empty() {
            let v = View::new(c, place, &all);
            d.set(place.key(), List::from_vec(all.iter().map(|s| V::Dict(v.team_doc(s, None))).collect()));
        }
    }
    (!d.is_empty()).then_some(d)
}

/// 一个中转：名字、种类，走 Cloudflare 的另有优选 IP
fn relay_doc(c: &Dict, s: &Set, place: Place, name: &str, cf: bool) -> Dict {
    let d = dict! { "name" => name, "kind" => if cf { "cf" } else { "proxy" } };
    if cf {
        let i = ips(c, s, place, name);
        d.set("ips", str_list(&i.list));
        if i.at > 0 {
            d.set("ips_epoch", i.at);
            d.set("ips_by", i.by.as_str());
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::relay::Relay;

    fn set(t: &str, relays: &[(&str, bool)]) -> Set {
        Set {
            tid: t.repeat(16),
            team: format!("Lab{t}"),
            relays: relays.iter().map(|(n, cf)| Relay { name: n.to_string(), cf: *cf }).collect(),
            via: vec!["US-A".into(), "US-B".into()],
        }
    }

    #[test]
    fn which_relay() {
        let a = set("0a", &[("HK-A", false), ("SG-CF", true)]);
        let b = set("0b", &[("HK-A", false), ("JP-CF", true)]);
        let both = [a.clone(), b.clone()];
        let name = |l: Result<Vec<(Set, String)>, String>| l.map(|l| l.into_iter().map(|(s, n)| (s.team, n)).collect::<Vec<_>>());
        assert_eq!(name(named(&both, "sg-cf")), Ok(vec![("Lab0a".into(), "SG-CF".into())]), "大小写不同也认");
        assert_eq!(name(named(&both, "Direct")).unwrap().len(), 2, "网络直连：每个 Team 的");
        assert_eq!(name(named(&both, "HK-A")).unwrap().len(), 2, "两个 Team 都有的是同一个节点：都换");
        assert!(named(&both, "HK-Z").unwrap_err().contains("有：HK-A、SG-CF、JP-CF；"), "几个 Team 都有的只说一次");
        let near = [set("0a", &[("HK-A", false)]), set("0b", &[("HK-a", false)])];
        assert_eq!(name(named(&near, "HK-a")), Ok(vec![("Lab0b".into(), "HK-a".into())]), "写对了的先算");
        assert!(named(&near, "hk-a").unwrap_err().contains("HK-A、HK-a"), "只差大小写的两个说不清");

        let c = Dict::new();
        let cf = |sets: &[Set], n: &str| name(named_cf(&c, sets, Place::Local, n));
        assert_eq!(cf(std::slice::from_ref(&a), "-"), Ok(vec![("Lab0a".into(), "SG-CF".into())]), "只有一个走 Cloudflare 的");
        assert!(cf(&both, "-").unwrap_err().contains("SG-CF、JP-CF"));
        assert!(cf(std::slice::from_ref(&a), "HK-A").unwrap_err().contains("不走 Cloudflare"));
        assert!(cf(&[set("0c", &[("HK-A", false)])], "-").is_err());
        set_choice(&c, &b.tid, Place::Local, "JP-CF", 1);
        assert_eq!(cf(&both, "-"), Ok(vec![("Lab0b".into(), "JP-CF".into())]), "几个时先是现在选着的");
        assert!(named_cf(&c, &both, Place::Router, "-").is_err());
        // 几个 Team 都有的：一起测、一起改，说的是优先的那个 Team 的；在一个 Team 里不走 Cloudflare 的不算
        let same = [a.clone(), set("0b", &[("SG-CF", true)]), set("0c", &[("SG-CF", false)])];
        let l = named_cf(&c, &same, Place::Local, "SG-CF").unwrap();
        assert_eq!((l.len(), which(&l), which(&l[..1])), (2, "-", l[0].0.tid.as_str()));
        set_prefer(&c, &same[1].tid, Place::Local, 9);
        assert_eq!(cf(&same, "-").unwrap()[0].0, "Lab0b");
    }

    /// 两个 Team 都要 US-A、US-B 经自己的中转连，US-C 只在后一个里（set 的 via 是 US-A、US-B）
    fn two() -> [Set; 2] {
        let mut b = set("0b", &[("HK-A", false), ("HK-B", false)]);
        b.via.push("US-C".into());
        [set("0a", &[("HK-A", false), ("SG-CF", true)]), b]
    }

    /// 账号在用着要经中转连的那几个节点（这里没有账号表：当成全在用）
    fn view<'a>(c: &'a Dict, all: &'a [Set]) -> View<'a> {
        let v = View::new(c, Place::Router, all);
        View { used: v.lands.clone(), ..v }
    }

    #[test]
    fn preferred_team() {
        let (c, all) = (Dict::new(), two());
        let [a, b] = &all;
        let by = |c: &Dict| view(c, &all).used.iter().map(|l| (l.node.clone(), l.by().to_string(), l.open())).collect::<Vec<_>>();
        // 没选过：照默认的先后，是还没选过的；只在一个 Team 里的不用选
        let first = if a.group() < b.group() { a } else { b };
        let l = by(&c);
        assert_eq!(l.iter().filter(|(_, t, open)| *open && *t == first.tid).count(), 2, "{l:?}");
        assert_eq!(l.iter().find(|(n, ..)| n == "US-C"), Some(&("US-C".into(), b.tid.clone(), false)));
        // 选了谁就是谁的，再选别的就换过去（同一秒里、钟比上次的慢也算数），已经是它的不动
        for (n, want) in [a, b, a].into_iter().enumerate() {
            assert!(put_first(&c, &all, want, Place::Router, 100 - n as i64));
            assert!(!put_first(&c, &all, want, Place::Router, 200));
            let l = by(&c);
            assert!(l.iter().all(|(_, _, open)| !open));
            assert_eq!(l.iter().filter(|(n, t, _)| n != "US-C" && *t == want.tid).count(), 2, "{l:?}");
        }
        assert_eq!(prefer(&c, &a.tid, Place::Local), 0, "两边各记各的");
    }

    #[test]
    fn what_is_said_about_a_lost_node() {
        let (c, all) = (Dict::new(), two());
        let [a, b] = &all;
        put_first(&c, &all, a, Place::Router, 1);
        let say = |c: &Dict, p: &[(&Set, &str)]| {
            let p: Vec<(Set, String)> = p.iter().map(|(s, n)| ((*s).clone(), n.to_string())).collect();
            p.iter().for_each(|(s, n)| set_choice(c, &s.tid, Place::Router, n, 1));
            view(c, &all).use_say(&p)
        };
        assert_eq!(say(&c, &[(a, "SG-CF")]), ("「Lab0a」的账号经 SG-CF 连".into(), false));
        assert_eq!(
            say(&c, &[(b, "HK-B")]),
            ("「Lab0b」的账号经 HK-B 连，和别的 Team 共用的 2 个节点除外（经「Lab0a」的中转连）".into(), true)
        );
        assert_eq!(say(&c, &[(a, "HK-A"), (b, "HK-A")]), ("「Lab0a」「Lab0b」的账号经 HK-A 连".into(), false), "用的是同一个中转");
        assert_eq!(say(&c, &[(a, DIRECT), (b, DIRECT)]).0, "「Lab0a」「Lab0b」的账号不经中转，直接连");
        // 一个节点都不剩
        let all = [a.clone(), set("0b", &[("HK-B", false)])];
        let v = view(&c, &all);
        assert_eq!(
            v.use_say(&[(all[1].clone(), "HK-B".into())]),
            ("「Lab0b」记下了HK-B，但它的节点现在都经「Lab0a」的中转连".into(), true)
        );
        assert_eq!(v.delays_say(&all[1..], &Live::read("K\n")), "节点现在都经「Lab0a」的中转连");
        let want = vec![a.group()];
        assert_eq!(v.behind(&all[1], &Live::read("K\n"), &want), None, "它没有组才对");
        assert!(v.behind(a, &Live::read("K\n"), &want).is_some());
    }

    /// 路由器上有别的设备的 Team（这台不在里面）也要 US-A、US-B 经它的中转连，而且选过优先用它
    #[test]
    fn another_devices_team() {
        let (c, a) = (Dict::new(), set("0a", &[("HK-A", false)]));
        let far = dict! { "group" => "CCA-RELAY-000000", "via" => str_list(["US-A", "US-B"]), "nodes" => str_list(["SG-X"]), "prefer" => 50 };
        c.set("relay", dict! { "others" => vec![V::Dict(far)] });
        let one = std::slice::from_ref(&a);
        let v = view(&c, one);
        assert!(v.used.iter().all(|l| outside(l.by()) && l.shared() && !l.open()));
        assert_eq!(
            v.use_say(&[(a.clone(), "HK-A".into())]),
            ("「Lab0a」记下了HK-A，但它的节点现在都经别的设备的 Team 的中转连".into(), true)
        );
        let t = v.show_text(one, &Live::default());
        assert!(t.contains(&"    经别的设备的 Team 的中转连的节点：US-A、US-B".to_string()), "{t:?}");
        assert!(t.iter().any(|l| l.ends_with("优先用别的设备的 Team 的；换一个：cca relay prefer")), "{t:?}");
        let doc = |c: &Dict| {
            let d = view(c, one).team_doc(&a, None);
            let d: Vec<V> = ["prefer", "prefer_open", "shared"].iter().map(|k| d.get(k).unwrap_or(V::None)).collect();
            json::dumps(&V::from(d), json::LINE)
        };
        assert_eq!(doc(&c), r#"[false, null, [{"name": "US-A", "team": null}, {"name": "US-B", "team": null}]]"#);
        // 内置代理里没有别的设备
        assert!(!View { used: lands(&c, Place::Local, one), ..View::new(&c, Place::Local, one) }.used.iter().any(|l| l.shared()));
        // 改成优先用这台的：时间比它的新（钟比它慢也算数）
        assert!(put_first(&c, one, &a, Place::Router, 9));
        assert_eq!((prefer(&c, &a.tid, Place::Router), doc(&c).as_str()), (51, "[true, null, null]"));
        assert!(!put_first(&c, one, &a, Place::Router, 99), "已经是了");
    }

    #[test]
    fn shared_nodes_shown() {
        let (c, all) = (Dict::new(), two());
        let [a, b] = &all;
        put_first(&c, &all, b, Place::Router, 7);
        let off = Live::default();
        let t = view(&c, &all).show_text(&all, &off);
        assert_eq!(t[4], "    经「Lab0b」的中转连的节点：US-A、US-B");
        assert_eq!(t[9], "    经它连的节点：US-A、US-B、US-C");
        assert_eq!(t[10], "  US-A、US-B 在几个 Team 里都要经中转连，优先用「Lab0b」的；换一个：cca relay prefer");
        let doc = |c: &Dict, s: &Set| {
            let d = view(c, &all).team_doc(s, None);
            let d: Vec<V> = ["prefer", "prefer_open", "shared"].iter().map(|k| d.get(k).unwrap_or(V::None)).collect();
            json::dumps(&V::from(d), json::LINE)
        };
        let lost = |t: &Set| format!(r#"[{{"name": "US-A", "team": "{0}"}}, {{"name": "US-B", "team": "{0}"}}]"#, t.tid);
        assert_eq!(doc(&c, a), format!("[false, null, {}]", lost(b)));
        assert_eq!(doc(&c, b), "[true, null, null]");
        let none = Dict::new();
        let (first, other) = if a.group() < b.group() { (a, b) } else { (b, a) };
        assert_eq!(doc(&none, first), "[true, true, null]", "还没选过");
        assert_eq!(doc(&none, other), format!("[false, true, {}]", lost(first)));
        let t = view(&none, &all).show_text(&all, &off);
        assert!(t.iter().any(|l| l.contains("US-A、US-B 在几个 Team 里") && l.contains("还没选优先用谁的")), "{t:?}");
        // 没有共用的：这几项都没有
        let one = std::slice::from_ref(a);
        let d = view(&c, one).team_doc(a, None);
        assert!(["prefer", "prefer_open", "shared"].iter().all(|k| !d.has(k)));
        assert!(!view(&c, one).show_text(one, &off).iter().any(|l| l.contains("几个 Team")));
    }

    #[test]
    fn speed_results() {
        let text = "S\ttcp\t201\nR\t192.0.2.1\t90\t0\tHKG\nR\t192.0.2.2\t120\t12000000\tSJC\nR\t192.0.2.3\t100\t30500000\tNRT\n\
                    R\t192.0.2.4\t150\t-\tHKG\nR\t192.0.2.5\t140\t-\tHKG\nR\t192.0.2.6\t160\t-\tHKG\nR\tx\t1\t-\tHKG\nR\t192.0.2.3\t1\t-\tHKG\n";
        let got = best(text);
        let ips: Vec<&str> = got.iter().map(|g| g.ip.as_str()).collect();
        assert_eq!(
            ips,
            ["192.0.2.3", "192.0.2.2", "192.0.2.5", "192.0.2.4", "192.0.2.6"],
            "下载快的在前，没测的照延迟补，下载没成的最后"
        );
        assert_eq!(got[0], Got { ip: "192.0.2.3".into(), ms: 100, speed: Some(30_500_000), at: "NRT".into() });
        assert_eq!((speed_say(30_500_000), speed_say(900), speed_say(0)), ("30.5 MB/s".into(), "1 KB/s".into(), "下载没成".into()));
        assert!(best("E\tnone\n").is_empty());
    }

    #[test]
    fn shown() {
        let s = set("0a", &[("HK-A", false), ("SG-CF", true)]);
        let c = Dict::new();
        set_choice(&c, &s.tid, Place::Router, "SG-CF", 5);
        let list = vec!["192.0.2.1".to_string(), "192.0.2.2".to_string()];
        set_ips(&c, &s.tid, Place::Router, "SG-CF", &Ips { list, at: 9, by: "hand".into() });
        let (g, hk, cf) = (s.group(), s.member("HK-A"), s.member("SG-CF"));
        // 没问内核：照选的
        let one = std::slice::from_ref(&s);
        let v = View::new(&c, Place::Router, one);
        let t = v.show_text(one, &Live::default());
        assert_eq!(
            t,
            [
                "「Lab0a」的中转：",
                "    HK-A（普通节点）",
                "  → SG-CF（走 Cloudflare；自己填的优选 IP 2 个）",
                "    网络直连（不经中转）",
                "    经它连的节点：US-A、US-B",
                "  没问到路由器上的内核（它没在运行，或者这台设备现在不在家）：上面是这台设备记着的",
            ]
        );
        // 内核里还是别的、测过
        let live = Live::read(&format!(
            "K\nG\t{g}\t{cf}\tDIRECT\nT\t{g}\tDIRECT\t\nT\t{g}\t{hk}\t182\nT\t{g}\t{cf}\t90\nT\t{g}\t{cf}-192.0.2.1\t90\nT\t{g}\t{cf}-192.0.2.2\t\n"
        ));
        let t = v.show_text(one, &live);
        assert_eq!(
            t[1..7],
            [
                "    HK-A（普通节点）  182 毫秒",
                "    SG-CF（走 Cloudflare；自己填的优选 IP 2 个）  90 毫秒",
                "        192.0.2.1  90 毫秒",
                "        192.0.2.2  不通",
                "  → 网络直连（不经中转）  不通",
                "  ! 选的是 SG-CF，内核里现在用的是 网络直连",
            ]
        );
        // 说成一句（手机上的「测延迟」）：槽位上的节点另算（这里没有账号表）
        assert_eq!(v.delays_say(one, &live), "中转的延迟：HK-A 182 毫秒，SG-CF 90 毫秒，网络直连 连不上");
        assert_eq!(v.delays_say(one, &Live::read("K\n")), "中转还没有配进内核");
        let j = v.show_json(one, &live);
        let want = format!(
            concat!(
                r#"{{"version": 1, "kind": "relay", "place": "router", "running": true, "teams": [{{"team": "{}", "name": "Lab0a", "use": "SG-CF", "now": "direct", "#,
                r#""relays": [{{"name": "HK-A", "kind": "proxy", "ms": 182}}, {{"name": "SG-CF", "kind": "cf", "ips": ["192.0.2.1", "192.0.2.2"], "#,
                r#""ips_epoch": 9, "ips_by": "hand", "ms": 90, "ips_ms": {{"192.0.2.1": 90, "192.0.2.2": null}}}}], "direct_ms": null, "nodes": []}}]}}"#
            ),
            s.tid
        );
        assert_eq!(json::dumps(&V::Dict(j), json::Fmt::new().utf8()), want);
        // 跟上了没有
        let has = [g.clone()];
        assert_eq!(v.behind(&s, &live, &has).as_deref(), Some("「Lab0a」现在用的还是 网络直连"));
        let ok = Live::read(&format!("K\nG\t{g}\t{cf}\t{cf}\n"));
        assert_eq!(v.behind(&s, &ok, &has), None);
        let none = Live::read("K\n");
        assert!(v.behind(&s, &none, &has).unwrap().contains("还没有配进内核"));
        assert_eq!(v.behind(&s, &none, &[]), None, "这台机器的账号用不着它");
        // 内置代理里的直连叫 CCA-DIRECT；组不在内核里是问不到
        let l = Live::read(&format!("G\t{g}\t{hk}\t{NET}\n"));
        assert_eq!(l.using(&s).as_deref(), Some(DIRECT));
        assert_eq!(Live::read(&format!("G\t{g}\t{hk}\t\n")).using(&s), None);
    }
}
