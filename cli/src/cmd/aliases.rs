//! 恢复默认别名（`cca [codex|agy] rename 账号 --team [Team]`、`cca team reset-aliases [Team]`；App 里账号的「恢复默认别名」、「共享与同步」的
//! 「恢复默认别名…」）：账号改回 Team 给的别名，记下用的是哪个 Team 的，以后跟着它改。记在工具状态的 team_alias 里那个账号的一项
//! （{"a": 账号表里的别名, "t": Team 给的, "tid": 选的 Team}，见 policy.rs 的 team_names）：有 tid 的照这个 Team 补、跟、认锁定
//! （在几个 Team 里的不再照加入的先后）；这台设备上自己改了别名（cca rename）这一项就去掉了，又照加入的先后。在几个 Team 里的问哪一个是 bash 的事（ask_choice 的 alias.team、alias.team_all）。
//! 远程管理（手机上的「恢复默认别名…」，remote/ops.rs）只改这台手机看得到的账号：teams、plan、all 后面带上那台服务器（Team 的编号），只算会话经它中转的

use super::table::need;
use super::Cmd;
use crate::cmd::hub::{HubKind, TeamTag};
use crate::cmd::remote::session_hub;
use crate::core::base::*;
use crate::core::ctx::{cfg_save, ctx};
use crate::core::model::*;
use crate::core::policy::{
    alias_candidates, alias_choices, alias_pick, chosen_team, name_stale, rekey, solve_names, stale_settled, team_rank, AliasFrom,
    NameGot, NameRole, NameSlot,
};
use crate::core::tool::{t, tools, Tool};
use crate::py::fs::save_json;
use crate::py::hash::sha256_hex;
use crate::py::obj::{Dict, V};
use crate::py::{exit, Fail, R};
use crate::{dict, out};
use std::collections::HashMap;

pub const CMDS: &[Cmd] = &[Cmd::all("alias-reset", cmd_alias_reset)];

/// py alias-reset choices 账号 | apply 账号 Team 的编号 | team Team | teams [服务器] | plan 编号|- [服务器] | all 编号|- [服务器]（见下面各个函数；
/// choices、apply 是当前工具的，teams、plan、all 是三种工具一起的；服务器是 Team 的编号：只算会话经这个 Team 的服务器中转的账号）
pub fn cmd_alias_reset(args: &[String]) -> R<()> {
    let usage = || {
        Fail::Die(
            "用法: py alias-reset choices 账号 | apply 账号 编号 | team Team | teams [服务器] | plan|all 编号|- [服务器]".into(),
        )
    };
    let prefer = |p: &str| (p != "-").then(|| p.to_string());
    let hub = |h: &[String]| match h {
        [] => Ok(None),
        [h] => TeamTag::new(h).map(|t| Some(HubKind::Team(t))).ok_or_else(usage),
        _ => Err(usage()),
    };
    match args {
        [m, key] if m == "choices" => choices(key),
        [m, key, tid] if m == "apply" => apply_one(key, tid),
        [m, sel] if m == "team" => team_of(sel),
        [m, h @ ..] if m == "teams" => teams_question(hub(h)?),
        [m, p, h @ ..] if m == "plan" => bulk(prefer(p).as_deref(), hub(h)?, false),
        [m, p, h @ ..] if m == "all" => bulk(prefer(p).as_deref(), hub(h)?, true),
        _ => Err(usage()),
    }
}

/// 这个账号算不算进来：没写服务器的都算；写了的只算会话经它中转的（这台手机看得到的，和远程管理认的账号一样：ops.rs 的 visible）
fn seen(hub: Option<HubKind>, tool: &Tool, key: &str) -> bool {
    hub.is_none_or(|h| session_hub(tool.name, key) == Some(h))
}

/// 给了这个邮箱的账号别名的几个 Team（照加入的先后）
fn candidates_of(tool: &Tool, email: &str) -> Vec<AliasFrom> {
    let el = email.to_lowercase();
    alias_candidates(tool).into_iter().find(|(e, _)| *e == el).map(|(_, fs)| fs).unwrap_or_default()
}

/// 账号改回 Team 给的别名以后记下的那一项：账号表里的就是 Team 给的，选的是这个 Team
fn picked(f: &AliasFrom) -> Dict {
    dict! { "a" => f.alias.as_str(), "t" => f.alias.as_str(), "tid" => f.tid.as_str() }
}

/// 这个账号能改回哪几个 Team 给的别名：第一行是账号给人看的名字（label_of），后面一行一个：编号<TAB>Team 的名字<TAB>别名<TAB>标记（逗号隔开：
/// now 是这台设备照的那个（选过的；没选过是先加入的那个），same 是和账号表里的一样，locked 是那个 Team 锁定了别名）。照加入 Team 的先后，先加入的那个锁定了别名时只有它
/// （alias_choices）；没有 Team 给它别名（第三方 API 账号、键里没有邮箱的也是）只有第一行
fn choices(key: &str) -> R<()> {
    let (c, table, _) = ctx()?;
    need(&table, key)?;
    out!("{}", label_of(key));
    let (a, e) = parse_key(key);
    if is_api(&table.at(key)) || e.is_empty() {
        return Ok(());
    }
    let fs = candidates_of(t(), &e);
    let want = chosen_team(&t().state(&c, false).dict("team_alias").unwrap_or_default(), key, t());
    let now = alias_pick(&fs, want.as_deref()).map(|(f, _)| f.tid.clone());
    for f in alias_choices(&fs) {
        let mut flags = Vec::new();
        if now.as_deref() == Some(f.tid.as_str()) {
            flags.push("now");
        }
        if f.alias == a {
            flags.push("same");
        }
        if f.locked {
            flags.push("locked");
        }
        out!("{}\t{}\t{}\t{}", f.tid, f.team, f.alias, flags.join(","));
    }
    Ok(())
}

/// 这个账号改回 Team（编号 tid）给的别名，记下以后跟着它改，打印 新的键<TAB>Team 的名字（别名本来就是它的也记下，键不变）。不行时原因打到 stdout：
/// 别名用不了（被别的账号用着、加上邮箱太长）退出码 3（bash 报成 alias_invalid）；先加入的 Team 锁定了别名、要的是别的 Team 的
/// 退出码 4（alias_locked）；这个 Team 没给它起别名、没有 Team 给它别名退出码 5（alias_no_team）。和账号表里别的账号一起分（solve_names，
/// 不退一步）：别的账号都不动，只有别名是 Team 起的、现在没有 Team 给它别名的（NameRole::Stale）用着它时让出来、改回只写邮箱
fn apply_one(key: &str, tid: &str) -> R<()> {
    let _lock = Lock::acquire()?;
    let (c, table, _) = ctx()?;
    need(&table, key)?;
    let (_, e) = parse_key(key);
    let label = label_of(key);
    let fs = if is_api(&table.at(key)) || e.is_empty() { Vec::new() } else { candidates_of(t(), &e) };
    let Some(f) = alias_choices(&fs).iter().find(|f| f.tid == tid) else {
        if let Some(first) = fs.first().filter(|_| fs.iter().any(|f| f.tid == tid)) {
            out!("{label} 的别名照 Team「{}」给的，它的管理员锁定了别名：改不成别的 Team 给的", first.team);
            return exit(4);
        }
        if fs.is_empty() {
            out!("{label} 没有 Team 给的别名");
        } else {
            let names: Vec<String> = fs.iter().map(|f| format!("「{}」", f.team)).collect();
            out!("这个 Team 没给 {label} 起别名（给了的是{}）", names.join("、"));
        }
        return exit(5);
    };
    let st = t().state(&c, true);
    let rec = st.dict("team_alias").unwrap_or_default();
    let cands: HashMap<String, Vec<AliasFrom>> = alias_candidates(t()).into_iter().collect();
    let items = table.items();
    let mut slots: Vec<NameSlot> = items
        .iter()
        .map(|(k, v)| {
            let (a, em) = parse_key(k);
            let role = if **k == *key {
                NameRole::Team { want: f.alias.clone(), fallback: None, rank: 0 }
            } else if !is_api(v) && !em.is_empty() && name_stale(&rec, &acct_id(k, t()), &a, &em, &cands) {
                NameRole::Stale
            } else {
                NameRole::Fixed
            };
            NameSlot { cur: a, email: em, role }
        })
        .collect();
    stale_settled(&mut slots);
    let got = solve_names(&slots, false);
    let me = items.iter().position(|(k, _)| **k == *key).expect("need 查过有这个账号");
    if let NameGot::Stuck { holder } = got[me].1 {
        match holder {
            Some(h) => out!(
                "别名「{}」已经用在 {} 上了：先给那个账号换个别名（或者把所有账号都恢复成默认别名：cca team reset-aliases），再改这一个",
                f.alias,
                label_of(&items[h].0)
            ),
            None => out!("「{}」加上邮箱太长了，账号表里放不下", f.alias),
        }
        return exit(3);
    }
    let new = format!("{}({e})", f.alias);
    rec.set(&*acct_id(key, t()), picked(f));
    let mut ren: Vec<(String, String)> = Vec::new();
    if new != key {
        ren.push((key.to_string(), new.clone()));
    }
    for (i, (_, g)) in got.iter().enumerate() {
        if matches!(g, NameGot::Yielded { .. }) {
            let old = items[i].0.to_string();
            rec.pop(&acct_id(&old, t()));
            notice(
                "policy_alias",
                &format!(
                    "• {} 账号 {}{}的别名原本由 Team 设置，现在没有 Team 再为它设置别名：已让给 {}，这个账号改为只显示邮箱（登录、资料和端口不变）",
                    t().label,
                    label_of(&old),
                    label_gap(&label_of(&old)),
                    label_of(&new)
                ),
                dict! { "tool" => t().name, "key" => &slots[i].email, "old_key" => &old },
            );
            ren.push((old, slots[i].email.clone()));
        }
    }
    st.set("team_alias", rec);
    cfg_save(&c)?;
    if !ren.is_empty() {
        rekey(&table, &ren);
        save_json(&t().table, &V::Dict(table.clone()), Some(0o600), true)?;
    }
    ctx()?; // 照新的键对一遍：端口、上次使用按邮箱跟着走
    out!("{new}\t{}", f.team);
    Ok(())
}

/// 命令里写的 Team（名字、编号或者编号的开头）的编号；找不到、不止一个：原因打到 stdout、退出码 5（alias_no_team）
fn team_of(sel: &str) -> R<()> {
    match super::team::find_team(Some(sel)) {
        Ok(t) => {
            out!("{}", t.id);
            Ok(())
        }
        Err(why) => {
            out!("{why}");
            exit(5)
        }
    }
}

/// 把所有账号恢复成默认别名之前问优先用哪个 Team 的：第一行是在几个 Team 里都有别名的账号有几个<TAB>头三个是谁（顿号隔开），后面一行一个
/// 这些账号在的 Team（照加入的先后）：编号<TAB>名字<TAB>给了其中几个别名。没有这样的账号只有第一行（0 和空的）。三种工具的账号一起数
/// （hub：只数会话经这台服务器中转的）
fn teams_question(hub: Option<HubKind>) -> R<()> {
    ctx()?;
    let (mut n, mut who) = (0, Vec::new());
    let mut count: HashMap<String, usize> = HashMap::new();
    for tool in tools() {
        let Some(table) = tool.tab() else { continue };
        let cands: HashMap<String, Vec<AliasFrom>> = alias_candidates(tool).into_iter().collect();
        for (k, v) in table.items() {
            let e = parse_key(&k).1.to_lowercase();
            let Some(fs) = cands.get(&e).filter(|_| !is_api(&v) && !e.is_empty() && seen(hub, tool, &k)) else { continue };
            let ch = alias_choices(fs);
            if ch.len() < 2 {
                continue;
            }
            n += 1;
            if who.len() < 3 {
                who.push(format!("{} 账号 {}", tool.label, label_of(&k)));
            }
            for f in ch {
                *count.entry(f.tid.clone()).or_default() += 1;
            }
        }
    }
    out!("{n}\t{}", who.join("、"));
    for g in crate::core::team::grants().iter() {
        if let Some(m) = count.get(&g.id) {
            out!("{}\t{}\t{m}", g.id, g.name);
        }
    }
    Ok(())
}

/// 把所有账号恢复成默认别名（三种工具的）：Team 给了别名的官方账号都改回 Team 给的，记下以后跟着它改。在几个 Team 里的优先用 prefer
/// （编号；没写、它没给这个账号别名时照这个账号原来选的，没选过照加入的先后；先加入的那个锁定了别名时只能是它）。和账号表里别的账号一起分
/// （solve_names，不退一步）：挨个挪一位、两个对调都改得成；新的别名被不改的账号占着、两个账号要同一个（先加入的 Team 给的先挑）、加上邮箱
/// 太长的这次不改（记录也不动）；别名是 Team 起的、现在没有 Team 给它别名的账号用着的，让出来、改回只写邮箱。apply 是 false 时只算不改。
/// hub：只改会话经这台服务器中转的（别的账号不动，但照样算占着别名）。打印：第一行 改几个<TAB>已经是的几个<TAB>改不了的几个<TAB>这张单子的编号
/// （16 个十六进制字符：优先的 Team、服务器、这一行的个数和下面几行一样就一样；手机上同意的就是它，cca 不交互时的同意 alias_reset 的范围），
/// 后面一行一个：><TAB>要改的（工具 账号 → 新别名）、-<TAB>让出别名的（工具 账号：…）、!<TAB>这次不改的（工具 账号：原因）
fn bulk(prefer: Option<&str>, hub: Option<HubKind>, apply: bool) -> R<()> {
    let _lock = if apply { Some(Lock::acquire()?) } else { None };
    let (c, _, _) = ctx()?;
    let rank = team_rank();
    let (mut n_ren, mut n_same, mut n_bad) = (0, 0, 0);
    let mut lines: Vec<String> = Vec::new();
    for tool in tools() {
        let Some(table) = tool.tab() else { continue };
        let cands: HashMap<String, Vec<AliasFrom>> = alias_candidates(tool).into_iter().collect();
        if cands.is_empty() {
            continue;
        }
        let rec = tool.state(&c, apply).dict("team_alias").unwrap_or_default();
        let items = table.items();
        let (mut slots, mut picks) = (Vec::new(), Vec::new());
        for (k, v) in &items {
            let (a, email) = parse_key(k);
            let mine = !is_api(v) && !email.is_empty() && seen(hub, tool, k);
            let pick = cands.get(&email.to_lowercase()).filter(|_| mine).and_then(|fs| {
                let want = prefer
                    .filter(|p| fs.iter().any(|f| f.tid.as_str() == *p))
                    .map(str::to_string)
                    .or_else(|| chosen_team(&rec, k, tool));
                alias_pick(fs, want.as_deref()).map(|(f, _)| f.clone())
            });
            let role = match &pick {
                Some(f) => {
                    NameRole::Team { want: f.alias.clone(), fallback: None, rank: rank.get(&f.tid).copied().unwrap_or(usize::MAX) }
                }
                None if mine && name_stale(&rec, &acct_id(k, tool), &a, &email, &cands) => NameRole::Stale,
                None => NameRole::Fixed,
            };
            slots.push(NameSlot { cur: a, email, role });
            picks.push(pick);
        }
        stale_settled(&mut slots);
        let got = solve_names(&slots, false);
        let (mut ren, mut gave, mut bad) = (Vec::new(), Vec::new(), Vec::new());
        for (i, (fin, g)) in got.iter().enumerate() {
            let key = items[i].0.to_string();
            let label = label_of(&key);
            match (g, &picks[i]) {
                (NameGot::Want, Some(f)) => {
                    if apply {
                        rec.set(&*acct_id(&key, tool), picked(f));
                    }
                    if *fin == slots[i].cur {
                        n_same += 1;
                    } else {
                        lines.push(format!(">\t{} 账号 {label} → {fin}", tool.label));
                        ren.push((key, format!("{fin}({})", slots[i].email)));
                    }
                }
                (NameGot::Stuck { holder }, Some(f)) => {
                    let want = &f.alias;
                    let why = match *holder {
                        Some(h) if got[h].0 == slots[h].cur => format!("「{want}」已经是 {} 的别名", label_of(&items[h].0)),
                        Some(h) => format!("「{want}」也是 {} 要改成的", label_of(&items[h].0)),
                        None => format!("「{want}」加上邮箱太长了，账号表里放不下"),
                    };
                    bad.push(format!("!\t{} 账号 {label}：{why}", tool.label));
                }
                (NameGot::Yielded { to }, _) => {
                    if apply {
                        rec.pop(&acct_id(&key, tool));
                    }
                    let (cur, to) = (&slots[i].cur, label_of(&items[*to].0));
                    gave.push(format!(
                        "-\t{} 账号 {label}：别名「{cur}」原本由 Team 设置，现在没有 Team 再为它设置别名，让给 {to}{}后只显示邮箱",
                        tool.label,
                        label_gap(&to)
                    ));
                    ren.push((key, slots[i].email.clone()));
                }
                _ => {}
            }
        }
        n_ren += ren.len() - gave.len();
        n_bad += bad.len();
        lines.append(&mut gave);
        lines.append(&mut bad);
        if apply {
            let st = tool.state(&c, true);
            if rec.is_empty() {
                st.pop("team_alias");
            } else {
                st.set("team_alias", rec);
            }
            if !ren.is_empty() {
                rekey(&table, &ren);
                save_json(&tool.table, &V::Dict(table.clone()), Some(0o600), true)?;
            }
        }
    }
    if apply {
        cfg_save(&c)?;
        ctx()?; // 照新的键对一遍：端口、上次使用按邮箱跟着走
    }
    let counts = format!("{n_ren}\t{n_same}\t{n_bad}");
    let hub_id = hub.map(|HubKind::Team(t)| t.id());
    let sum =
        sha256_hex(format!("{}\n{}\n{counts}\n{}", prefer.unwrap_or("-"), hub_id.as_deref().unwrap_or("-"), lines.join("\n")));
    out!("{counts}\t{}", &sum[..16]);
    for l in lines {
        out!("{l}");
    }
    Ok(())
}
