//! 代理中转在这台设备上的子命令（bash 的 `cca relay`；模型见 core/relay.rs，docs/dev/relay.md）：用哪个中转、Cloudflare 的优选 IP、给人和给
//! App 看的样子。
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
use crate::core::policy::node_alias;
use crate::core::relay::{
    cf_sample, choice, forget_gone, front, ip_list, ip_ok, ips, pending, say_name, set_choice, set_ips, sets, Front, Ips, Place,
    Set, DIRECT, IPS_MAX,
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

/// 名字说的是哪个 Team 的哪个中转。网络直连没写 Team 时是每个 Team 的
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
    match got.len() {
        1 => Ok(got),
        0 => {
            let all: Vec<&str> = sets.iter().flat_map(|s| s.relays.iter().map(|r| r.name.as_str())).collect();
            Err(format!("没有叫「{name}」的中转（有：{}；不经中转是 direct）", all.join("、")))
        }
        _ => Err(format!("几个 Team 都有叫「{name}」的中转：加 --team 说是哪一个（{}）", team_names(sets))),
    }
}

fn team_names(sets: &[Set]) -> String {
    sets.iter().map(|s| format!("{}（{}）", s.team, &s.tid[..8])).collect::<Vec<_>>().join("、")
}

/// 走 Cloudflare 的那一个：写了名字就照它；没写时是现在选着的，再不然只有一个就是它
fn named_cf(c: &Dict, sets: &[Set], place: Place, name: &str) -> Result<(Set, String), String> {
    let cf = |s: &Set, n: &str| s.relays.iter().any(|r| r.name == n && r.cf);
    if name != "-" && !name.is_empty() {
        let (s, n) = named(sets, name)?.remove(0);
        if n == DIRECT || !cf(&s, &n) {
            return Err(format!("「{}」不走 Cloudflare，没有优选 IP（管理员定它时写 --cf 才有：cca team relay）", say_name(&n)));
        }
        return Ok((s, n));
    }
    let all: Vec<(Set, String)> =
        sets.iter().flat_map(|s| s.relays.iter().filter(|r| r.cf).map(|r| (s.clone(), r.name.clone()))).collect();
    let now: Vec<(Set, String)> = all.iter().filter(|(s, n)| choice(c, s, place).name == *n).cloned().collect();
    match (now.len(), all.len()) {
        (1, _) => Ok(now.into_iter().next().expect("刚数过")),
        (_, 1) => Ok(all.into_iter().next().expect("刚数过")),
        (_, 0) => Err("中转里没有走 Cloudflare 的：测速、优选 IP 只给它们".into()),
        _ => Err(format!("写是哪个中转：{}", all.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join("、"))),
    }
}

/// relay-use local|router Team|- 节点|direct：这台设备（内置代理、路由器各记各的）用哪个中转。stdout 一个 Team 一行：
/// Team 的编号\tTeam 的名字\t给人看的中转\t1（改了）| 0（本来就是）
fn cmd_relay_use(args: &[String]) -> R<()> {
    arity("relay-use", args, 3, 3)?;
    let place = place(&args[0])?;
    let picked = match chosen(&args[1]).and_then(|s| named(&s, &args[2])) {
        Ok(p) => p,
        Err(why) => return oops(&why),
    };
    let mut lines = Vec::new();
    {
        let _lock = Lock::acquire()?;
        let c = cfg_load()?;
        let mut dirty = false;
        for (s, n) in picked {
            let cur = choice(&c, &s, place);
            // 没选过、正好是默认的那个：也记下（以后 Team 换了先后不跟着变），但不算改了
            if cur.name != n || cur.at == 0 {
                set_choice(&c, &s.tid, place, &n, (time() as i64).max(cur.at + 1));
                dirty = true;
            }
            lines.push(format!("{}\t{}\t{}\t{}", s.tid, s.team, say_name(&n), (cur.name != n) as u8));
        }
        if dirty {
            save(&c)?;
        }
    }
    lines.iter().for_each(|l| out!("{l}"));
    Ok(())
}

/// 存上（顺手去掉退出了的 Team 记着的），手机上那台电脑的一栏跟着变
fn save(c: &Dict) -> R<()> {
    forget_gone(c, &teams().into_iter().map(|t| t.id).collect::<Vec<_>>());
    cfg_save(c)?;
    crate::cmd::remote::status_kick();
    Ok(())
}

/// relay-ip local|router Team|- 节点|- [off | IP…]：一个走 Cloudflare 的中转连哪些优选 IP（好的在前，用第一个通的）；off 是不用（照节点自己的
/// 域名连）。不写 IP 是看现在的。stdout 一行：Team 的编号\tTeam 的名字\t节点\t「、」连起来的 IP（没有是 -）\t1（改了）| 0\t几个 IP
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
    let (s, n) = match named_cf(&c, &set, place, &args[2]) {
        Ok(x) => x,
        Err(why) => return oops(&why),
    };
    let mut changed = false;
    let mut now = ips(&c, &s, place, &n).list;
    if !want.is_empty() {
        changed = put_ips(&s, place, &n, &list, "hand")?;
        now = list;
    }
    let show = if now.is_empty() { "-".to_string() } else { now.join("、") };
    out!("{}\t{}\t{n}\t{show}\t{}\t{}", s.tid, s.team, changed as u8, now.len());
    Ok(())
}

/// 记下优选 IP，返回名单变了没有（测速测出来一样的也记：时间新了）
fn put_ips(s: &Set, place: Place, name: &str, list: &[String], by: &str) -> R<bool> {
    let _lock = Lock::acquire()?;
    let c = cfg_load()?;
    let cur = ips(&c, s, place, name);
    if cur.list == list && by == "hand" {
        return Ok(false);
    }
    set_ips(&c, &s.tid, place, name, &Ips { list: list.to_vec(), at: (time() as i64).max(cur.at + 1), by: by.into() });
    save(&c)?;
    Ok(cur.list != list)
}

/// relay-slots：走要经中转的节点的账号在哪几个槽位（一个节点取一个，空格隔开）：测账号的节点经中转通不通用
fn cmd_relay_slots(args: &[String]) -> R<()> {
    arity("relay-slots", args, 0, 0)?;
    let (c, _, _) = ctx()?;
    out!("{}", land_slots(&c, &sets()).iter().map(|(i, _)| i.to_string()).collect::<Vec<_>>().join(" "));
    Ok(())
}

/// [(槽位, 节点)]
fn land_slots(c: &Dict, sets: &[Set]) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    if sets.is_empty() {
        return out;
    }
    let via: Vec<String> = sets.iter().flat_map(|s| s.via.iter().map(|n| node_alias(Some(c), n))).collect();
    for (i, n) in slot_nodes(c).into_iter().enumerate() {
        if via.contains(&n) && !out.iter().any(|(_, x)| *x == n) {
            out.push((i + 1, n));
        }
    }
    out
}

// --- 测速（Cloudflare 的优选 IP）---

/// relay-speed plan local|router Team|- 节点|-：测哪个中转、拿哪些 IP 试。stdout 第一行：Team 的编号\tTeam 的名字\t节点\t上次测是几秒以前
/// （没测过是 -）；往下是测速脚本（bash 的 cf_speed_sh）前面的几行赋值：host、port、tls、iface、ips（上次挑的也在里面：和新的一起比）。
/// relay-speed save local|router Team 的编号 节点：stdin 是脚本的输出（R\tIP\t毫秒\t每秒字节数\t机房，没测下载是 -），挑出来存上。stdout 第一行
/// 是 1（名单变了）| 0，往下一行一个 IP：IP\t毫秒\t速度（给人看的，没测是 -）\t机房
fn cmd_relay_speed(args: &[String]) -> R<()> {
    arity("relay-speed", args, 4, 4)?;
    let place = place(&args[1])?;
    let set = match chosen(&args[2]) {
        Ok(s) => s,
        Err(why) => return oops(&why),
    };
    let c = cfg_load()?;
    let (s, n) = match named_cf(&c, &set, place, &args[3]) {
        Ok(x) => x,
        Err(why) => return oops(&why),
    };
    match args[0].as_str() {
        "plan" => {
            let Some(f) = front_of(&s, &n) else {
                return oops(&format!("看不出「{n}」连的是哪个域名（它的定义里要写 servername，或者 server 写域名）：测不了速"));
            };
            let mut list: Vec<String> = ips(&c, &s, place, &n).list.into_iter().filter(|ip| !ip.contains(':')).collect();
            let more = cf_sample(SAMPLE);
            list.extend(more.into_iter().filter(|ip| !list.contains(ip)).collect::<Vec<_>>());
            let iface = if place == Place::Local { core_bind(&c, &[]).map(|b| b.iface).unwrap_or_default() } else { String::new() };
            let had = ips(&c, &s, place, &n);
            let ago = if had.by == "test" { (time() as i64 - had.at).max(0).to_string() } else { "-".into() };
            out!("{}\t{}\t{n}\t{ago}", s.tid, s.team);
            // 域名、网卡名、IP 里只有字母、数字和 .-（front 查过域名）
            let tls = if f.tls { "1" } else { "" };
            out!("host='{}' port='{}' tls='{tls}' iface='{}'", f.host, f.port, iface.replace('\'', ""));
            out!("ips='{}'", list.join(" "));
            Ok(())
        }
        "save" => {
            let got = best(&io::read_stdin_text());
            if got.is_empty() {
                return oops("没有测出能用的 IP");
            }
            let list: Vec<String> = got.iter().map(|g| g.ip.clone()).collect();
            let changed = put_ips(&s, place, &n, &list, "test")?;
            out!("{}", changed as u8);
            for g in &got {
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
    let (c, _, _) = ctx()?;
    let want = (place == Place::Local).then(|| relay_groups(&c));
    let behind: Vec<String> = set.iter().filter_map(|s| behind(&c, s, place, &live, want.as_deref())).collect();
    if behind.is_empty() {
        return Ok(());
    }
    oops(&behind.join("；"))
}

/// want：内置代理里该有的组（不在里面的是这台机器的账号用不着它的中转，没有才对）
fn behind(c: &Dict, s: &Set, place: Place, live: &Live, want: Option<&[String]>) -> Option<String> {
    let pick = choice(c, s, place).name;
    match live.using(s) {
        Some(n) if n == pick => None,
        Some(n) => Some(format!("「{}」现在用的还是 {}", s.team, say_name(&n))),
        None if want.is_some_and(|w| !w.contains(&s.group())) => None,
        None => Some(format!("「{}」的中转还没有配进内核", s.team)),
    }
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
    let (c, _, _) = ctx()?;
    if brief {
        out!("{}", delays_say(&c, &set, place, &live));
    } else if as_json {
        out!("{}", json::dumps(&V::Dict(show_json(&c, &set, place, &live)), json::Fmt::new().utf8().indent(2)));
    } else {
        show_text(&c, &set, place, &live).iter().for_each(|l| out!("{l}"));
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

fn show_text(c: &Dict, sets: &[Set], place: Place, live: &Live) -> Vec<String> {
    let mut out = Vec::new();
    for s in sets {
        let want = choice(c, s, place).name;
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
        let nodes = land_slots(c, std::slice::from_ref(s));
        let names: Vec<String> = if live.slots.is_empty() || nodes.is_empty() {
            s.via.iter().map(|n| node_alias(Some(c), n)).collect()
        } else {
            let ms = |i: usize| ms_say(live.slots.iter().find(|(x, _)| *x == i).map(|(_, v)| *v));
            nodes.iter().map(|(i, n)| format!("{n}{}", ms(*i).replace("  ", " "))).collect()
        };
        if !names.is_empty() {
            out.push(format!("    经它连的节点：{}", names.join("、")));
        }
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

fn not_running(place: Place) -> &'static str {
    match place {
        Place::Local => "内置代理的内核现在没在运行",
        Place::Router => "没问到路由器上的内核（它没在运行，或者这台设备现在不在家）",
    }
}

/// 测出来的延迟说成一句，和 Mac App 的「测延迟」下面那两行一个说法（Texts.relayDelays）
fn delays_say(c: &Dict, sets: &[Set], place: Place, live: &Live) -> String {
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
        let land: Vec<String> = land_slots(c, std::slice::from_ref(s))
            .into_iter()
            .filter_map(|(i, n)| live.slots.iter().find(|(x, _)| *x == i).map(|(_, v)| say(&n, *v)))
            .collect();
        if !land.is_empty() {
            let by = live.using(s).unwrap_or_else(|| choice(c, s, place).name);
            let by = if by == DIRECT { "直连".to_string() } else { format!("经 {by}") };
            out.push(format!("{who}节点的延迟（{by}）：{}", land.join("，")));
        }
    }
    if out.is_empty() {
        return "中转还没有配进内核".into();
    }
    out.join("；")
}

/// {"version": 1, "kind": "relay", "place": "local" | "router", "running": 内核在不在运行, "teams": [{"team": 编号, "name", "use": 选的（节点 |
/// "direct"）, "now": 内核里现在用的（问不到是 null）, "relays": [{"name", "kind": "proxy" | "cf", "ips": […], "ips_epoch", "ips_by": "test" | "hand", "ms", "ips_ms"}],
/// "direct_ms", "nodes": [{"name", "ms"}]}]}。测过才有 ms 这几项，不通是 null；ips_ms 里没有的是还没配进内核（路由器要重载一次）
fn show_json(c: &Dict, sets: &[Set], place: Place, live: &Live) -> Dict {
    let teams: Vec<V> = sets.iter().map(|s| V::Dict(team_doc(c, s, place, Some(live)))).collect();
    dict! { "version" => 1, "kind" => "relay", "place" => place.key(), "running" => live.running, "teams" => List::from_vec(teams) }
}

/// 一个 Team 的中转（show_json 的 teams[]、_gui state 的 config.relay）。live 是 None：没问内核，没有 now 和 ms 这几项
fn team_doc(c: &Dict, s: &Set, place: Place, live: Option<&Live>) -> Dict {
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
    let t = dict! { "team" => s.tid.as_str(), "name" => s.team.as_str(), "use" => word(&choice(c, s, place).name) };
    if let Some(l) = live {
        t.set("now", l.using(s).map_or(V::None, |n| V::from(word(&n))));
    } else if place == Place::Router {
        t.set("pending", pending(c, s));
    }
    t.set("relays", List::from_vec(relays));
    ms(&t, "direct_ms", ms_of(&format!("{}/{DIRECT}", s.group())));
    let nodes: Vec<V> = land_slots(c, std::slice::from_ref(s))
        .into_iter()
        .map(|(i, n)| {
            let d = dict! { "name" => n };
            ms(&d, "ms", live.and_then(|l| l.slots.iter().find(|(x, _)| *x == i)).map(|(_, v)| *v));
            V::Dict(d)
        })
        .collect();
    t.set("nodes", List::from_vec(nodes));
    t
}

/// _gui state 的 config.relay（PROTOCOL 2.2；给手机的账号状态也从它挑）：{"router": [Team…], "local": [Team…]}，用得着哪一边给哪一边
/// （配置了路由器；本机客户端是内置代理，或者没有路由器、只能用它），每一项同 team_doc，路由器上的另有 pending（改过、还没同步到路由器上）。
/// 没有 Team 定中转时没有这一项
pub fn state_doc(c: &Dict) -> Option<Dict> {
    let all = sets();
    let d = Dict::new();
    for (place, on) in [(Place::Router, router_host(c)), (Place::Local, client_builtin(c) || builtin_only(c))] {
        if on && !all.is_empty() {
            d.set(place.key(), List::from_vec(all.iter().map(|s| V::Dict(team_doc(c, s, place, None))).collect()));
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
        assert!(named(&both, "HK-A").unwrap_err().contains("--team"));
        assert!(named(&both, "HK-Z").unwrap_err().contains("HK-A、SG-CF"));

        let c = Dict::new();
        let cf = |sets: &[Set], n: &str| named_cf(&c, sets, Place::Local, n).map(|(_, n)| n);
        assert_eq!(cf(std::slice::from_ref(&a), "-"), Ok("SG-CF".into()), "只有一个走 Cloudflare 的");
        assert!(cf(&both, "-").unwrap_err().contains("SG-CF、JP-CF"));
        assert!(cf(std::slice::from_ref(&a), "HK-A").unwrap_err().contains("不走 Cloudflare"));
        assert!(cf(&[set("0c", &[("HK-A", false)])], "-").is_err());
        set_choice(&c, &b.tid, Place::Local, "JP-CF", 1);
        assert_eq!(named_cf(&c, &both, Place::Local, "-").map(|(_, n)| n), Ok("JP-CF".into()), "几个时先是现在选着的");
        assert!(named_cf(&c, &both, Place::Router, "-").is_err());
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
        let t = show_text(&c, std::slice::from_ref(&s), Place::Router, &Live::default());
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
        let t = show_text(&c, std::slice::from_ref(&s), Place::Router, &live);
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
        assert_eq!(
            delays_say(&c, std::slice::from_ref(&s), Place::Router, &live),
            "中转的延迟：HK-A 182 毫秒，SG-CF 90 毫秒，网络直连 连不上"
        );
        assert_eq!(delays_say(&c, std::slice::from_ref(&s), Place::Router, &Live::read("K\n")), "中转还没有配进内核");
        let j = show_json(&c, std::slice::from_ref(&s), Place::Router, &live);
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
        assert_eq!(behind(&c, &s, Place::Router, &live, None).as_deref(), Some("「Lab0a」现在用的还是 网络直连"));
        let ok = Live::read(&format!("K\nG\t{g}\t{cf}\t{cf}\n"));
        assert_eq!(behind(&c, &s, Place::Router, &ok, None), None);
        let none = Live::read("K\n");
        assert!(behind(&c, &s, Place::Router, &none, None).unwrap().contains("还没有配进内核"));
        assert_eq!(behind(&c, &s, Place::Router, &none, Some(&[])), None, "这台机器的账号用不着它");
        // 内置代理里的直连叫 CCA-DIRECT；组不在内核里是问不到
        let l = Live::read(&format!("G\t{g}\t{hk}\t{NET}\n"));
        assert_eq!(l.using(&s).as_deref(), Some(DIRECT));
        assert_eq!(Live::read(&format!("G\t{g}\t{hk}\t\n")).using(&s), None);
    }
}
