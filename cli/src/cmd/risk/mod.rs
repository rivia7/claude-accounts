//! 账号风控与多账号关联检测模块（`cca [codex|agy] risk` 及启动前 `risk-preflight` 等辅助子命令）：
//! - `risk`：终端查看单账号风险评分、同工具多账号关联图谱、封号墓碑与豁免（支持 `--all`、`--json`），
//!   以及子命令 `set`（哪种工具查、开关、阈值）、`unmute`（清除仓库豁免）、`banned`（立 30 天脱敏封号墓碑；不在账号表里了的 Claude 账号只补进
//!   Claude 墓碑的统计）、`unban`（撤销封号墓碑或消除疑似封禁）、`mark`（人标一个 Claude 账号的套餐、来源，Claude 墓碑照它们分开对比；cca
//!   不知道是哪个 Team 给的账号，选它属于哪个，记录和标记就同步给那个 Team 的设备）；
//! - `risk safeguard`：每个 Claude 账号触发 SafeGuard 的次数，按次数退避的提醒（safeguard.rs）；
//! - `risk-preflight`：启动前评估 4 类高危硬冲突 + 烧毁出口强拦 + 死号仓库隔离期，输出 bash `eval` 用的 `RK_*` 变量；
//! - `risk-view-fetch`：启动前与 `coffee_check` 并行查询 Team 服务器实时在线状态（上限 3 秒）；
//! - `risk-mute`：记下「照样启动，这个项目以后不再问」的仓库（只存摘要）；
//! - `risk-record`：记录出口检测、会话开始/结束及会话退出后的结构化封禁报错自检；
//! - `risk-sync`：后台 `cca _risk-sync` 跨 Team 设备同步近 14 天轨迹与 30 天封号墓碑。

pub mod ban;
pub mod cemetery;
pub mod digest;
pub mod marks;
pub mod model;
pub mod preflight;
pub mod safeguard;
pub mod settings;
pub mod store;
pub mod sync;

use super::table::account_named;
use super::{arity, event, fail_event, Cmd};
use crate::core::base::{sh, sh_array, RO};
use crate::core::ctx::ctx;
use crate::core::model::{acct_id, is_api, label_of, name_of, parse_key, table_load};
use crate::core::tool::{t, tools, Kind, Tool, Using};
use crate::dict;
use crate::py::fs::{load_quiet, save_json};
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::time::{strftime_local, time};
use crate::py::{die, exit, text, Fail, R};
use crate::{err, out};

pub const CMDS: &[Cmd] = &[
    Cmd::all("risk", cmd_risk),
    Cmd::all("risk-preflight", cmd_risk_preflight),
    Cmd::all("risk-view-fetch", cmd_risk_view_fetch),
    Cmd::all("risk-mute", cmd_risk_mute),
    Cmd::all("risk-record", cmd_risk_record),
    Cmd::all("risk-sync", cmd_risk_sync),
];

/// 做不了：停下，说为什么。App 照 fail 事件的 code 认是哪一种
fn no<T>(code: &str, why: impl Into<String>) -> R<T> {
    let why = why.into();
    fail_event(code, &why);
    die(why)
}

/// 做完了：说一句，App 照 result 事件的 code 认是哪一种
fn done(code: &str, msg: &str) -> R<()> {
    event(&dict! { "v" => 1, "ev" => "result", "code" => code, "message" => msg });
    out!("{msg}");
    Ok(())
}

/// `cca [codex|agy] risk [账号… | set … | unmute … | banned <账号> | unban <账号|记录编号>] [--all] [--json]`、`cca risk cemetery [--json]`、
/// `cca risk safeguard [账号…] [--json]`、`cca risk mark <账号|记录编号> [plan …] [source …] [team …]`
pub fn cmd_risk(args: &[String]) -> R<()> {
    match args.first().map(String::as_str) {
        Some("set") => cmd_risk_set(&args[1..]),
        Some("cemetery") => cemetery::cmd_risk_cemetery(&args[1..]),
        Some("safeguard") => safeguard::cmd_risk_safeguard(&args[1..]),
        Some("unmute") => cmd_risk_unmute(&args[1..]),
        Some("banned") => cmd_risk_banned(&args[1..]),
        Some("unban") => cmd_risk_unban(&args[1..]),
        Some("mark") => cmd_risk_mark(&args[1..]),
        _ => cmd_risk_show(args),
    }
}

const SET_USE: &str = "用法：cca risk set [claude|codex|agy on|off] | [intercept on|off] | [cooldown 分钟] | [travel 分钟] | [quarantine 小时] | [safeguard on|off]（间隔写整数，0 是不检查；值写 default 改回默认，cca risk set default 全部改回默认）";

/// 一项时间间隔现在是多少：0 是不检查
fn span_or_off(n: i64, unit: &str) -> String {
    if n == 0 {
        "不检查".into()
    } else {
        format!("{n} {unit}")
    }
}

fn cmd_risk_set(args: &[String]) -> R<()> {
    if args.is_empty() {
        let (c, _, _) = ctx()?;
        let s = settings::RiskSettings::from_cfg(&c);
        let on = |b: bool| if b { "on" } else { "off" };
        for (tl, (key, default)) in tools().iter().zip(settings::WATCH) {
            out!("检测 {} 账号（{key}）：{}（默认 {}）", tl.label, on(s.watches(tl)), on(default));
        }
        out!("启动前检查风险（intercept）：{}（默认 {}，打开以后才用下面三项）", on(s.intercept), on(settings::INTERCEPT));
        out!("同一项目换账号间隔（cooldown）：{}（默认 5 分钟，0 是不检查）", span_or_off(s.cooldown_mins, "分钟"));
        out!("出口换国家间隔（travel）：{}（默认 60 分钟，0 是不检查）", span_or_off(s.travel_mins, "分钟"));
        out!("被封账号的项目隔离期（quarantine）：{}（默认 48 小时，0 是不检查）", span_or_off(s.quarantine_hours, "小时"));
        out!("触发 SafeGuard 后提醒（safeguard）：{}（默认 {}，关着的次数照样统计）", on(s.safeguard), on(settings::SAFEGUARD));
        return Ok(());
    }
    let said = match args {
        [key] => settings::apply_setting(key, None),
        [key, val] => settings::apply_setting(key, Some(val)),
        _ => exit(3),
    };
    let said = match said {
        Err(Fail::Exit(3)) => return no("bad_args", SET_USE),
        other => other?,
    };
    done("risk_settings", &said)
}

fn cmd_risk_unmute(args: &[String]) -> R<()> {
    if args.len() > 2 {
        return die("用法：cca [codex|agy] risk unmute [项目编号 | all] [--all]");
    }
    let mut all_tools = false;
    let mut target: Option<&str> = None;
    for a in args {
        if a == "--all" {
            all_tools = true;
        } else {
            target = Some(a.as_str());
        }
    }
    let scope_tool = if all_tools { None } else { Some(t().name) };
    let n = store::clear_muted_repos(scope_tool, target)?;
    let msg = if n == 0 { "没有关掉提醒的项目".to_string() } else { format!("已恢复 {n} 个项目的换账号提醒") };
    done("risk_unmute", &msg)
}

fn cmd_risk_banned(args: &[String]) -> R<()> {
    // 空的也不行（脚本里的变量没有值）：当作开头几个字去对，会对上唯一的那个账号
    if args.len() != 1 || args[0].is_empty() {
        return no("bad_args", "用法：cca [codex|agy] risk banned <账号>");
    }
    let (c, table, _) = ctx()?;
    if let Some(left) = left_account(&c, &table, &args[0])? {
        return mark_left(&c, &left);
    }
    let key = match account_named(&table, &args[0]) {
        Ok(k) => k,
        Err(e) => {
            fail_event("no_account", &format!("找不到账号：{}", args[0]));
            return Err(e);
        }
    };
    let v = table.at(&key);
    if is_api(&v) {
        return no("unsupported", "第三方 API 账号不用标记封号");
    }
    // 先算一次当前关联图，把关联邻居快照记入墓碑（删号后仍保留一阶传染分）
    let rep = model::evaluate_tool(t(), &c, time());
    let mut nbs: Vec<(String, String, f64)> = Vec::new();
    for edge in &rep.edges {
        let other_k = if edge.a_key == key {
            Some(edge.b_key.as_str())
        } else if edge.b_key == key {
            Some(edge.a_key.as_str())
        } else {
            None
        };
        if let Some(ok) = other_k {
            if let Some(oev) = rep.accounts.iter().find(|a| a.key == ok) {
                nbs.push((oev.acct_h.clone(), oev.acct_th.clone(), edge.prob));
            }
        }
    }
    let past = cemetery::past_of(&c, t(), &key, time())?;
    let tomb_id = store::mark_account_banned(t(), &key, &v, &nbs, &past)?;
    let msg = format!(
        "已把「{}」标记为封号，记录 #{} 保留 30 天：期间其他账号不能用它的出口，和它关联深的账号会提高风险分",
        name_of(&key),
        &tomb_id[..tomb_id.len().min(8)]
    );
    done("risk_banned", &msg)
}

/// 写的是不是一个不在账号表里了的 Claude 账号（移出、删除了的；写全邮箱、原来的别名、账号目录名）：账号表里有完全对得上的、写的是编号的，
/// 说的是账号表里的；几个都叫过这个名字的说不准，停下来让人写邮箱。这样的账号只在 Claude 墓碑的统计里用得着，ChatGPT、Gemini 的没有那一页，不找
fn left_account(c: &Dict, table: &Dict, who: &str) -> R<Option<cemetery::Left>> {
    let q = who.to_lowercase();
    let same = |k: &str| {
        let (alias, email) = parse_key(k);
        [k, &alias, &email].iter().any(|x| x.to_lowercase() == q) || acct_id(k, t()) == who
    };
    if t().kind != Kind::Claude || q.is_empty() || text::isdigit(who) || table.keys().iter().any(|k| same(k)) {
        return Ok(None);
    }
    let mut found = cemetery::left_named(c, t(), who)?;
    if found.len() > 1 {
        let all = found.iter().map(|x| x.email.as_str()).collect::<Vec<_>>().join("、");
        return no("no_account", format!("几个移出或删除了的账号都叫过「{who}」，写邮箱：{all}"));
    }
    Ok(found.pop())
}

/// 给不在账号表里了的账号补标记：只算进 Claude 墓碑的统计
fn mark_left(c: &Dict, left: &cemetery::Left) -> R<()> {
    let name = left.name();
    if cemetery::is_banned(t(), &left.email) {
        return done("risk_banned", &format!("「{name}」已经标记过封号了"));
    }
    let past = cemetery::past_of(c, t(), &left.email, time())?;
    // 不知道是哪个 Team 给的；移出的时候记着的、以前选过的那个，这台设备已经不在里面了也一样
    let alone = !store::mark_left_banned(t(), &left.key(), left.team.as_deref(), &past)? && left.team_open;
    let when = match past.get("last_at").and_then(|v| v.as_num()) {
        Some(at) => format!("封号时间按最后一次使用（{}）算", strftime_local("%Y-%m-%d", at)),
        None => "它没有使用记录，算不出用了多久".to_string(),
    };
    done("risk_banned", &format!("已把「{name}」标记为封号，{when}。只算进「Claude 墓碑」的统计，不影响其他账号"))?;
    if alone {
        out!(
            "不知道它来自哪个 Team，记录只留在这台设备上。选一下就会同步给那个 Team 的设备：cca risk mark {} team <Team 名字>",
            left.email
        );
    }
    Ok(())
}

fn cmd_risk_unban(args: &[String]) -> R<()> {
    // 空的对得上每一个记录编号的开头，会把封号记录都撤销掉
    if args.len() != 1 || args[0].is_empty() {
        return no("bad_args", "用法：cca [codex|agy] risk unban <账号或记录编号>");
    }
    let (c, table, _) = ctx()?;
    let left = left_account(&c, &table, &args[0])?;
    let hit = store::unban_account_or_tomb(t(), &args[0], left.as_ref().map(|x| x.email.as_str()))?;
    let name = left.map(|x| x.name().to_string()).or_else(|| store::account_key(t(), &args[0]).map(|k| name_of(&k)));
    if !hit {
        let why = match name {
            Some(n) => format!("「{n}」没有封号记录，也没有标成疑似封号"),
            None => format!("没有叫「{}」的账号，也没有这个编号的封号记录", args[0]),
        };
        return no("not_found", why);
    }
    let msg = match name {
        Some(n) => format!("已撤销「{n}」的封号标记"),
        None => format!("已撤销封号记录 #{}", args[0].chars().take(8).collect::<String>()),
    };
    done("risk_unban", &msg)
}

/// `cca risk mark <账号|记录编号> [plan pro|max|ultra|default] [source own|bought|default] [team <Team>|default]`：人说一个账号当时是什么套餐、是
/// 自养的还是外采的（marks.rs），只给 Claude 墓碑那一页对比用；不在账号表里了、cca 不知道是哪个 Team 给的，说它是哪个 Team 的，封号记录和标记
/// 就同步给那个 Team 的设备。default 是清掉
fn cmd_risk_mark(args: &[String]) -> R<()> {
    const USE: &str = "用法：cca risk mark <账号|记录编号> [plan pro|max|ultra|default] [source own|bought|default] [team <Team 名字>|default]（own 是自养，bought 是外采，default 清掉标记）";
    if t().kind != Kind::Claude {
        return no("unsupported", "这些标记只给「Claude 墓碑」用，只有 Claude 账号能标：cca risk mark");
    }
    let Some((who, rest)) = args.split_first().filter(|(who, rest)| !who.is_empty() && !rest.is_empty() && rest.len() % 2 == 0)
    else {
        return no("bad_args", USE);
    };
    let mut changes: Vec<(&marks::Item, &str)> = Vec::new();
    let mut to_team: Option<&str> = None;
    for pair in rest.chunks(2) {
        if pair[0] == "team" && to_team.is_none() && !pair[1].is_empty() {
            to_team = Some(&pair[1]);
            continue;
        }
        let item = marks::ITEMS.into_iter().find(|i| i.key == pair[0] && !changes.iter().any(|(had, _)| had.key == i.key));
        let value = item.and_then(|i| if pair[1] == "default" { Some("") } else { i.value(&pair[1]) });
        let Some(change) = item.zip(value) else { return no("bad_args", USE) };
        changes.push(change);
    }
    let (c, table, _) = ctx()?;
    let mut acc = mark_target(&c, &table, who)?;
    // 先记好是哪个 Team 的：套餐、来源跟着传给它
    let moved = to_team.map(|to| mark_team(&mut acc, to)).transpose()?;
    let mut said: Vec<String> = Vec::new();
    if !changes.is_empty() {
        said.push(mark_items(&acc, changes)?);
    }
    said.extend(moved);
    done("risk_mark", &said.join("；"))
}

/// 要标的一个账号（mark_target 认出来的）
struct Marking {
    name: String,
    /// 照什么认它
    target: marks::Target,
    /// 在用的：账号表的键
    live: Option<String>,
    /// 不在账号表里了的
    left: Option<cemetery::Left>,
}

/// 记下人标的套餐、来源（空的是清掉）。返回给人看的那句话
fn mark_items(acc: &Marking, mut changes: Vec<(&marks::Item, &str)>) -> R<String> {
    let name = &acc.name;
    let plan = changes.iter().any(|(i, v)| i.key == "plan" && !v.is_empty());
    if plan && acc.live.as_ref().is_some_and(|key| cemetery::plan_known(t(), key)) {
        return no("unsupported", format!("「{name}」还在用，套餐照官方的账号信息显示，不用标记"));
    }
    marks::set(t().name, &acc.target, &changes)?;
    changes.sort_by_key(|(i, _)| marks::ITEMS.iter().position(|x| x.key == i.key));
    let (put, cleared): (Vec<_>, Vec<_>) = changes.iter().partition(|(_, v)| !v.is_empty());
    let put = put.iter().map(|(i, v)| i.label(v)).collect::<Vec<_>>().join("、");
    let cleared = cleared.iter().map(|(i, _)| i.name).collect::<Vec<_>>().join("和");
    let gap = if put.starts_with(|c: char| c.is_ascii()) { " " } else { "" };
    Ok(match (put.is_empty(), cleared.is_empty()) {
        (false, true) => format!("已把「{name}」标记为{gap}{put}"),
        (false, false) => format!("已把「{name}」标记为{gap}{put}，清掉了{cleared}的标记"),
        _ => format!("已清掉「{name}」的{cleared}标记"),
    })
}

/// 人选一个不在账号表里了的账号是哪个 Team 给的（to 是 Team 的名字、编号，default 是清掉），接着标的套餐、来源也照它传；cca 自己说得准的
/// 不用选。返回给人看的那句话
fn mark_team(acc: &mut Marking, to: &str) -> R<String> {
    let name = &acc.name;
    let Some(left) = &acc.left else {
        return no("unsupported", format!("「{name}」不用选 Team：账号移出或删除以后，不知道它来自哪个 Team 的才要选"));
    };
    if !left.team_open {
        return match left.team.as_deref().and_then(crate::core::team::load_team) {
            Some(team) => no("unsupported", format!("「{name}」是 Team「{}」给的，不用选", team.name)),
            None => no("unsupported", format!("这台设备没有和哪个 Team 的设备同步，「{name}」不用选 Team")),
        };
    }
    let (target, said) = if to == "default" {
        let said = format!("已清掉「{name}」的 Team 标记，它的封号记录、套餐和来源以后只留在这台设备上");
        (marks::Target::account(t().name, &left.email, None), said)
    } else {
        let team = match super::team::find_team(Some(to)) {
            Ok(team) => team,
            Err(why) => return no("team_no_team", why),
        };
        let target = marks::Target::account(t().name, &left.email, Some(&team.id));
        if !target.given() {
            return no("unsupported", format!("现在选不了这个 Team：{}", super::team::hub_missing_why(&team.id)));
        }
        (target, format!("已把「{name}」归到 Team「{}」，它的封号记录、套餐和来源会同步给这个 Team 的设备", team.name))
    };
    marks::set_team(t().name, &target)?;
    acc.target = target;
    Ok(said)
}

/// 要标的是哪个账号。账号表里的、移出或删除了的写法同 `cca risk banned`，只有封号记录的（别的设备标记的、这台设备没有的账号）写记录编号
fn mark_target(c: &Dict, table: &Dict, who: &str) -> R<Marking> {
    let tool = t();
    if let Some(left) = left_account(c, table, who)? {
        let target = marks::Target::account(tool.name, &left.email, left.team.as_deref());
        return Ok(Marking { name: left.name().to_string(), target, live: None, left: Some(left) });
    }
    let named = |k: &str| {
        let (alias, email) = parse_key(k);
        [k, &alias, &email].iter().any(|x| x.eq_ignore_ascii_case(who))
    };
    if who.len() >= 8 && who.bytes().all(|b| b.is_ascii_hexdigit()) && !table.keys().iter().any(|k| named(k)) {
        if let Some((tb, team)) = store::record_of(tool, who) {
            let hint = tb.str("hint").map(|s| s.to_string()).filter(|s| !s.is_empty());
            let name = hint.unwrap_or_else(|| format!("封号记录 #{}", &who[..8]));
            return Ok(Marking { name, target: marks::Target::record(&tb, team), live: None, left: None });
        }
    }
    let key = match account_named(table, who) {
        Ok(k) => k,
        Err(e) => {
            fail_event("no_account", &format!("找不到账号：{who}"));
            return Err(e);
        }
    };
    let v = table.at(&key);
    if is_api(&v) {
        return no("unsupported", "第三方 API 账号不算在「Claude 墓碑」里，不用标记");
    }
    let email = cemetery::who_of(&key, tool);
    let team = store::account_team_hub(tool, &key, &v).map(|h| h.kind.team());
    let target = marks::Target::account(tool.name, &email, team.as_deref());
    let name = name_of(&key);
    let live = (!cemetery::is_banned(tool, &email)).then_some(key);
    Ok(Marking { name, target, live, left: None })
}

fn cmd_risk_show(args: &[String]) -> R<()> {
    let mut as_json = false;
    let mut all_tools = false;
    let mut queries: Vec<String> = Vec::new();
    for a in args {
        match a.as_str() {
            "--json" => as_json = true,
            "--all" => all_tools = true,
            _ if a.starts_with('-') => return die(format!("不认识的选项：{a}")),
            _ => queries.push(a.clone()),
        }
    }
    if all_tools && !queries.is_empty() {
        return die("--all 不能和指定单个账号同时使用");
    }
    let (c, _, _) = ctx()?;
    sync::sync_kick();
    let now = time();

    let target_tools: Vec<&'static Tool> = if all_tools {
        tools().iter().filter(|tl| tl.kind == Kind::Claude || path::exists(&tl.table)).collect()
    } else {
        vec![t()]
    };

    if as_json {
        let enabled_names: Vec<&'static str> = target_tools.iter().map(|tl| tl.name).collect();
        let (summary, per_acct) = model::build_gui_risk(&c, &enabled_names, now, model::evaluate_tool);
        let tools_out = List::new();
        for tl in &target_tools {
            let _u = Using::tool(tl);
            let tab = tl.tab().unwrap_or_default();
            let mut wanted_keys: Vec<String> = Vec::new();
            if queries.is_empty() {
                for (k, v) in tab.items() {
                    if !is_api(&v) {
                        wanted_keys.push(k.to_string());
                    }
                }
            } else {
                for q in &queries {
                    wanted_keys.push(account_named(&tab, q)?);
                }
            }
            let accts = List::new();
            for k in &wanted_keys {
                if let Some(ad) = per_acct.get(&(tl.name.to_string(), k.clone())) {
                    let row = ad.copy();
                    row.set("key", k.as_str());
                    row.set("name", name_of(k));
                    accts.push(row);
                }
            }
            let td = summary.dict("tools").and_then(|d| d.dict(tl.name)).unwrap_or_default();
            td.set("id", tl.name);
            td.set("label", tl.label);
            td.set("accounts", accts);
            tools_out.push(td);
        }
        let doc = dict! {
            "version" => 1,
            "kind" => "risk",
            "generated_at" => now,
            "settings" => settings::doc(&c),
            "high_accounts" => summary.at("high_accounts"),
            "high_clusters" => summary.at("high_clusters"),
            "active_tombstones" => summary.at("active_tombstones"),
            "tools" => tools_out,
        };
        out!("{}", json::dumps(&V::Dict(doc), json::FILE));
        return Ok(());
    }

    // 终端可读报告
    let s = settings::RiskSettings::from_cfg(&c);
    if s.intercept {
        out!(
            "启动前检查风险：开 · 同一项目换账号间隔：{} · 出口换国家间隔：{} · 被封账号的项目隔离期：{}",
            span_or_off(s.cooldown_mins, "分钟"),
            span_or_off(s.travel_mins, "分钟"),
            span_or_off(s.quarantine_hours, "小时")
        );
    } else {
        out!("启动前检查风险：关（运行 cca risk set intercept on 打开，发现问题先问你）");
    }
    let guards = safeguard::Guards::load(now);
    for tl in &target_tools {
        let _u = Using::tool(tl);
        let tab = tl.tab().unwrap_or_default();
        let rep = model::evaluate_tool(tl, &c, now);
        let mut filter_keys: Option<Vec<String>> = None;
        if !queries.is_empty() {
            let mut ks = Vec::new();
            for q in &queries {
                let k = account_named(&tab, q)?;
                if is_api(&tab.at(&k)) {
                    out!("\n{}：第三方 API 账号，不检测", label_of(&k));
                    continue;
                }
                ks.push(k);
            }
            filter_keys = Some(ks);
        }
        out!("\n=== {} 账号 ===", tl.label);
        if !s.watches(tl) {
            out!("  （平时没开检测，下面是这次现算的；要一直检测：cca risk set {} on）", tl.name);
        }
        let shown: Vec<&model::AccountEval> =
            rep.accounts.iter().filter(|a| filter_keys.as_ref().is_none_or(|ks| ks.contains(&a.key))).collect();
        if shown.is_empty() {
            out!("  （没有官方账号）");
        }
        for ev in shown {
            let tag = if ev.banned {
                "已封号".to_string()
            } else if ev.suspect.is_some() {
                "疑似封号".to_string()
            } else {
                model::level_zh(ev.level).to_string()
            };
            let link_tail = if ev.max_link_pct > 0 { format!(" · 最高关联度 {}%", ev.max_link_pct) } else { String::new() };
            out!("  {}  {} 分（{}）{}", ev.name, ev.score, tag, link_tail);
            if ev.factors.is_empty() {
                out!("    · 没有发现风险");
            } else {
                for f in &ev.factors {
                    let cmd = model::factor_cmd(tl, f.code, &ev.name).map(|c| format!("（{c}）")).unwrap_or_default();
                    out!("    · +{} 分  {}。{}{cmd}", f.points, f.title, f.advice);
                }
            }
            if let Some(line) = guards.report_line(tl, &ev.key, &tab.at(&ev.key)) {
                out!("    · {line}");
            }
        }
        if filter_keys.is_none() {
            if !rep.clusters.is_empty() {
                out!("  关联度过高的账号（≥ 70%，一个被封其他的也容易受牵连）：");
                for cl in &rep.clusters {
                    let names: Vec<String> = cl.iter().map(|k| name_of(k)).collect();
                    out!("    · {}", names.join(" ↔ "));
                }
            }
            if !rep.edges.is_empty() {
                out!("  账号之间的关联：");
                for e in rep.edges.iter().take(10) {
                    let whys: Vec<&str> = e.reasons.iter().map(|r| r.text.as_str()).collect();
                    out!(
                        "    · {} ↔ {}  {}%{}：{}",
                        e.a_name,
                        e.b_name,
                        e.pct,
                        if e.high { "（过高）" } else { "" },
                        whys.join("；")
                    );
                }
            }
            if !rep.tombstones.is_empty() {
                out!("  封号记录（{} 条，保留 30 天）：", rep.tombstones.len());
                for tb in &rep.tombstones {
                    let id = tb.str("id").map(|x| x.to_string()).unwrap_or_default();
                    let hint = tb.str("hint").map(|x| x.to_string()).unwrap_or_default();
                    let nodes: Vec<String> =
                        tb.list("nodes").map(|l| l.items().iter().map(|x| x.py_str()).collect()).unwrap_or_default();
                    out!(
                        "    · #{}  「{}」  用过的节点：{}",
                        &id[..id.len().min(8)],
                        hint,
                        if nodes.is_empty() { "没有记下，照出口 IP 认".into() } else { nodes.join("、") }
                    );
                }
            }
        }
    }
    Ok(())
}

/// `py risk-view-fetch <账号键> <输出文件>`：与 `coffee_check` 并行运行，最多 3 秒查完 Team 在线状态写进临时文件
pub fn cmd_risk_view_fetch(args: &[String]) -> R<()> {
    arity("cmd_risk_view_fetch", args, 2, 2)?;
    let s = settings::RiskSettings::current();
    if s.env_off || !s.asks(t()) {
        return Ok(());
    }
    let key = args[0].as_str();
    let out_file = args[1].as_str();
    let Ok(table) = table_load(t()) else { return Ok(()) };
    if !table.has(key) {
        return Ok(());
    }
    let v = table.at(key);
    if is_api(&v) {
        return Ok(());
    }
    let doc = sync::fetch_online_view(t(), key, &v, 3);
    let _ = save_json(out_file, &V::Dict(doc), Some(0o600), true);
    Ok(())
}

/// `py risk-preflight <mode> <账号键> <fresh_ip> <fresh_risk_json> <online_view_file> <grants> -- <用户参数…>`
/// 输出供 bash `eval` 的 `RK_STATE`、`RK_CODE`、`RK_SCOPE`、`RK_TITLE`、`RK_TEXT`、`RK_HOW`、`RK_DEFAULT`、`RK_REPO`、
/// `RK_OPTS=(…)`、`RK_WARNS=(…)`、`RK_REWRITTEN=0|1`、`RK_ARGS=(…)`、`RK_NOTE`
pub fn cmd_risk_preflight(args: &[String]) -> R<()> {
    if args.len() < 7 {
        return die("TypeError: risk-preflight 参数不足");
    }
    let mode = args[0].as_str();
    let key = args[1].as_str();
    let fresh_ip = args[2].as_str();
    let fresh_risk = args[3].as_str();
    let online_file = args[4].as_str();
    let grants = args[5].as_str();
    let dd_pos = args.iter().position(|a| a == "--").unwrap_or(6);
    let user_args = if dd_pos < args.len() { &args[dd_pos + 1..] } else { &[] };

    let emit_allow = |warns: &[String], rewritten: Option<&[String]>, note: Option<&str>| {
        sh(&[
            ("RK_STATE", "ok"),
            ("RK_CODE", ""),
            ("RK_SCOPE", ""),
            ("RK_TITLE", ""),
            ("RK_TEXT", ""),
            ("RK_HOW", ""),
            ("RK_DEFAULT", ""),
            ("RK_REPO", ""),
            ("RK_REWRITTEN", if rewritten.is_some() { "1" } else { "" }),
            ("RK_NOTE", note.unwrap_or("")),
        ]);
        sh_array("RK_OPTS", &[]);
        sh_array("RK_WARNS", warns);
        sh_array("RK_ARGS", rewritten.unwrap_or(user_args));
    };

    if *RO || settings::RiskSettings::current().env_off {
        emit_allow(&[], None, None);
        return Ok(());
    }
    let Ok(table) = table_load(t()) else {
        emit_allow(&[], None, None);
        return Ok(());
    };
    if !table.has(key) {
        emit_allow(&[], None, None);
        return Ok(());
    }
    let v = table.at(key);
    let slow_down = safeguard::at_start(t(), key, &v);
    if is_api(&v) {
        emit_allow(&slow_down.into_iter().collect::<Vec<_>>(), None, None);
        return Ok(());
    }
    let fresh_cc = if fresh_risk.is_empty() {
        None
    } else {
        json::loads(fresh_risk).ok().and_then(|j| j.as_dict()).and_then(|d| d.str("countryCode").map(|s| s.to_uppercase()))
    };
    let online_doc =
        if online_file.is_empty() || !path::isfile(online_file) { None } else { load_quiet(online_file).and_then(|j| j.as_dict()) };
    let cwd = std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| ".".into());

    let decision = preflight::evaluate_preflight(&preflight::PreflightInput {
        tool: t(),
        mode,
        key,
        val: &v,
        fresh_ip: (!fresh_ip.is_empty()).then_some(fresh_ip),
        fresh_cc: fresh_cc.as_deref(),
        online_view: online_doc.as_ref(),
        cwd: &cwd,
        user_args,
        grants,
        cmds: crate::py::proc::getenv("CCA_EVENTS").is_none_or(|s| s.is_empty()),
    });

    match decision {
        preflight::PreflightDecision::Allow { mut warns, rewritten_args, note, mute_repo_to_save } => {
            warns.extend(slow_down);
            if let Some(rh) = mute_repo_to_save {
                let _ = store::add_muted_repo(t().name, &rh);
            }
            emit_allow(&warns, rewritten_args.as_deref(), note.as_deref());
        }
        preflight::PreflightDecision::HardBlock { code, title, text, how, warns } => {
            sh(&[
                ("RK_STATE", "hard_block"),
                ("RK_CODE", code),
                ("RK_SCOPE", ""),
                ("RK_TITLE", &title),
                ("RK_TEXT", &text),
                ("RK_HOW", &how),
                ("RK_DEFAULT", ""),
                ("RK_REPO", ""),
                ("RK_REWRITTEN", ""),
                ("RK_NOTE", ""),
            ]);
            sh_array("RK_OPTS", &[]);
            sh_array("RK_WARNS", &warns);
            sh_array("RK_ARGS", user_args);
        }
        preflight::PreflightDecision::Ask { code, scope, title, text, how, default_pick, choices, repo_h, mut warns } => {
            warns.extend(slow_down);
            let opts: Vec<String> = choices.iter().map(|c| format!("{}\t{}", c.value, c.label)).collect();
            sh(&[
                ("RK_STATE", "ask"),
                ("RK_CODE", code),
                ("RK_SCOPE", &scope),
                ("RK_TITLE", &title),
                ("RK_TEXT", &text),
                ("RK_HOW", &how),
                ("RK_DEFAULT", default_pick),
                ("RK_REPO", &repo_h),
                ("RK_REWRITTEN", ""),
                ("RK_NOTE", ""),
            ]);
            sh_array("RK_OPTS", &opts);
            sh_array("RK_WARNS", &warns);
            sh_array("RK_ARGS", user_args);
        }
    }
    Ok(())
}

/// `py risk-mute <repo_h>`：用户在弹窗中选了「照样启动，这个项目以后不再问」后写入豁免
pub fn cmd_risk_mute(args: &[String]) -> R<()> {
    arity("cmd_risk_mute", args, 1, 1)?;
    store::add_muted_repo(t().name, &args[0])
}

/// `py risk-record <start|end> <账号键> [-- <用户参数…>]`：记录会话轨迹，并在 `end` 时做结构化封号错误识别。
/// 并行评审、在 iPhone 上接着做登录的不记轨迹：它们在副本、空文件夹里跑，每次都是另一个「项目」，记下来只会把你真用过的挤掉
pub fn cmd_risk_record(args: &[String]) -> R<()> {
    if args.len() < 2 {
        return Ok(());
    }
    let s = settings::RiskSettings::current();
    if *RO || s.env_off {
        return Ok(());
    }
    let action = args[0].as_str();
    let key = args[1].as_str();
    let Ok(table) = table_load(t()) else { return Ok(()) };
    if !table.has(key) {
        return Ok(());
    }
    let v = table.at(key);
    if is_api(&v) {
        return Ok(());
    }
    let user_args = args.iter().position(|a| a == "--").map_or(&[][..], |p| &args[p + 1..]);
    let is_print = user_args.iter().take_while(|a| a.as_str() != "--").any(|a| matches!(a.as_str(), "-p" | "--print" | "exec"));
    let cwd = std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| ".".into());
    let mine = !crate::cmd::review::is_reviewer() && !crate::cmd::login::ios_agent::is_helper();
    let record = |over: bool| {
        if mine {
            let _ = store::record_session_run(t(), key, &v, &cwd, is_print, over);
        }
    };

    match action {
        "start" => record(false),
        "end" => {
            record(true);
            // 轨迹都记（标记封禁时要用），没开检测的工具不去认疑似封禁
            let signal = if s.watches(t()) { ban::detect_recent_ban_signal(t(), key, time()) } else { None };
            if let Some(sig) = signal {
                if store::record_suspect_ban(t(), key, sig.code, &sig.detail).unwrap_or(false) {
                    err!(
                        "⚠ 「{}」疑似封号：{}。确认被封就运行 {} risk banned {}，误报就运行 {} risk unban {}",
                        name_of(key),
                        sig.detail,
                        t().cmd,
                        name_of(key),
                        t().cmd,
                        name_of(key)
                    );
                }
            }
            sync::sync_kick();
        }
        _ => {}
    }
    Ok(())
}

/// `cca _risk-sync [force]`（后台同步进程入口）
pub fn cmd_risk_sync(args: &[String]) -> R<()> {
    arity("cmd_risk_sync", args, 0, 1)?;
    let force = args.first().is_some_and(|a| a == "force");
    let _ = sync::sync_now(force, 15);
    Ok(())
}
