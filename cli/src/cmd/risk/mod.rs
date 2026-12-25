//! 账号风控与多账号关联检测模块（`cca [codex|agy] risk` 及启动前 `risk-preflight` 等辅助子命令）：
//! - `risk`：终端查看单账号风险评分、同工具多账号关联图谱、封号墓碑与豁免（支持 `--all`、`--json`），
//!   以及子命令 `set`（开关/阈值）、`unmute`（清除仓库豁免）、`banned`（立 30 天脱敏封号墓碑）、`unban`（撤销封号墓碑或消除疑似封禁）；
//! - `risk-preflight`：启动前评估 4 类高危硬冲突 + 烧毁出口强拦 + 死号仓库隔离期，输出 bash `eval` 用的 `RK_*` 变量；
//! - `risk-view-fetch`：启动前与 `coffee_check` 并行查询 Team 服务器实时在线状态（上限 3 秒）；
//! - `risk-mute`：记录「在此仓库不再问同仓切号接力」豁免；
//! - `risk-record`：记录出口检测、会话开始/结束及会话退出后的结构化封禁报错自检；
//! - `risk-sync`：后台 `cca _risk-sync` 跨 Team 设备同步近 14 天轨迹与 30 天封号墓碑。

pub mod ban;
pub mod digest;
pub mod model;
pub mod preflight;
pub mod settings;
pub mod store;
pub mod sync;

use super::table::account_named;
use super::{arity, event, fail_event, Cmd};
use crate::core::base::{sh, sh_array, RO};
use crate::core::ctx::ctx;
use crate::core::model::{is_api, label_of, name_of, table_load};
use crate::core::tool::{t, tools, Kind, Tool, Using};
use crate::dict;
use crate::py::fs::{load_quiet, save_json};
use crate::py::json;
use crate::py::obj::{List, V};
use crate::py::path;
use crate::py::time::time;
use crate::py::{die, exit, R};
use crate::{err, out};

pub const CMDS: &[Cmd] = &[
    Cmd::all("risk", cmd_risk),
    Cmd::all("risk-preflight", cmd_risk_preflight),
    Cmd::all("risk-view-fetch", cmd_risk_view_fetch),
    Cmd::all("risk-mute", cmd_risk_mute),
    Cmd::all("risk-record", cmd_risk_record),
    Cmd::all("risk-sync", cmd_risk_sync),
];

/// `cca [codex|agy] risk [账号… | set … | unmute … | banned <账号> | unban <账号|墓碑ID>] [--all] [--json]`
pub fn cmd_risk(args: &[String]) -> R<()> {
    match args.first().map(String::as_str) {
        Some("set") => cmd_risk_set(&args[1..]),
        Some("unmute") => cmd_risk_unmute(&args[1..]),
        Some("banned") => cmd_risk_banned(&args[1..]),
        Some("unban") => cmd_risk_unban(&args[1..]),
        _ => cmd_risk_show(args),
    }
}

fn cmd_risk_set(args: &[String]) -> R<()> {
    if args.is_empty() {
        let (c, _, _) = ctx()?;
        let s = settings::RiskSettings::from_cfg(&c);
        out!("启动前高危拦截（intercept）：{}", if s.intercept { "on（默认 on）" } else { "off（默认 on）" });
        out!(
            "同仓切号冷却窗口（cooldown）：{}（默认 5 分钟，0 是不限）",
            if s.cooldown_mins == 0 { "0（不限）".into() } else { format!("{} 分钟", s.cooldown_mins) }
        );
        out!(
            "跨国出口跳变窗口（travel）：{}（默认 60 分钟，0 是不限）",
            if s.travel_mins == 0 { "0（不限）".into() } else { format!("{} 分钟", s.travel_mins) }
        );
        out!(
            "死号仓库隔离期（quarantine）：{}（默认 48 小时，0 是不限）",
            if s.quarantine_hours == 0 { "0（不限）".into() } else { format!("{} 小时", s.quarantine_hours) }
        );
        return Ok(());
    }
    if args.len() > 2 {
        return exit(3);
    }
    let said = settings::apply_setting(&args[0], args.get(1).map(String::as_str))?;
    event(&dict! { "v" => 1, "ev" => "result", "code" => "risk_settings", "message" => &said });
    out!("{said}");
    Ok(())
}

fn cmd_risk_unmute(args: &[String]) -> R<()> {
    if args.len() > 2 {
        return die("用法：cca [codex|agy] risk unmute [仓库编号 | all] [--all]");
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
    let msg = if n == 0 {
        "没有匹配的仓库切号豁免记录".to_string()
    } else {
        format!("已清除 {n} 条同仓库切号接力豁免记录")
    };
    event(&dict! { "v" => 1, "ev" => "result", "code" => "risk_unmute", "message" => &msg });
    out!("{msg}");
    Ok(())
}

fn cmd_risk_banned(args: &[String]) -> R<()> {
    if args.len() != 1 {
        fail_event("bad_args", "用法：cca [codex|agy] risk banned <账号>");
        return die("用法：cca [codex|agy] risk banned <账号>");
    }
    let (c, table, _) = ctx()?;
    let key = match account_named(&table, &args[0]) {
        Ok(k) => k,
        Err(e) => {
            fail_event("no_account", &format!("找不到账号：{}", args[0]));
            return Err(e);
        }
    };
    let v = table.at(&key);
    if is_api(&v) {
        fail_event("unsupported", "第三方 API 账号不参与官方账号封号防连坐保护");
        return die("第三方 API 账号不参与官方账号封号防连坐保护");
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
    let tomb_id = store::mark_account_banned(t(), &key, &v, &nbs)?;
    let msg = format!(
        "已为 {} 立下 30 天脱敏封号墓碑（编号 {}）：其曾用出口已列入烧毁强拦，近期活跃仓库进入隔离期，关联存活号已附加防连坐风险提醒",
        label_of(&key),
        &tomb_id[..tomb_id.len().min(8)]
    );
    event(&dict! { "v" => 1, "ev" => "result", "code" => "risk_banned", "message" => &msg });
    out!("{msg}");
    Ok(())
}

fn cmd_risk_unban(args: &[String]) -> R<()> {
    if args.len() != 1 {
        fail_event("bad_args", "用法：cca [codex|agy] risk unban <账号或墓碑编号>");
        return die("用法：cca [codex|agy] risk unban <账号或墓碑编号>");
    }
    let _ = ctx()?;
    let hit = store::unban_account_or_tomb(t(), &args[0])?;
    if !hit {
        let msg = format!("未找到「{}」对应的生效封号墓碑或疑似封禁标记", args[0]);
        fail_event("not_found", &msg);
        return die(msg);
    }
    let msg = format!("已撤销「{}」的封号墓碑 / 疑似封禁标记", args[0]);
    event(&dict! { "v" => 1, "ev" => "result", "code" => "risk_unban", "message" => &msg });
    out!("{msg}");
    Ok(())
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
    sync::sync_kick(false);
    let now = time();

    let target_tools: Vec<&'static Tool> = if all_tools {
        tools().iter().filter(|tl| tl.kind == Kind::Claude || path::exists(&tl.table)).collect()
    } else {
        vec![t()]
    };

    if as_json {
        let enabled_names: Vec<&'static str> = target_tools.iter().map(|tl| tl.name).collect();
        let (summary, per_acct) = model::build_gui_risk(&c, &enabled_names, now);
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
    out!(
        "风控策略  启动前拦截：{} · 同仓切号冷却：{} 分钟 · 跨国跳变窗口：{} 分钟 · 死号仓库隔离期：{} 小时",
        if s.intercept { "开" } else { "关" },
        s.cooldown_mins,
        s.travel_mins,
        s.quarantine_hours
    );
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
                    out!("\n{}：第三方 API 账号（不参与官方账号风控与多账号关联评估）", label_of(&k));
                    continue;
                }
                ks.push(k);
            }
            filter_keys = Some(ks);
        }
        out!("\n=== {} 官方账号风控（{}） ===", tl.label, tl.product);
        let shown: Vec<&model::AccountEval> =
            rep.accounts.iter().filter(|a| filter_keys.as_ref().is_none_or(|ks| ks.contains(&a.key))).collect();
        if shown.is_empty() {
            out!("  （暂无官方账号）");
        }
        for ev in shown {
            let tag = if ev.banned {
                "已标封禁".to_string()
            } else if ev.suspect.is_some() {
                "疑似封禁".to_string()
            } else {
                model::level_zh(ev.level).to_string()
            };
            let link_tail =
                if ev.max_link_pct > 0 { format!(" · 最高同工具关联 {}%", ev.max_link_pct) } else { String::new() };
            out!("  {}  {}分（{}）{}", ev.name, ev.score, tag, link_tail);
            if ev.factors.is_empty() {
                out!("    · 未发现显著风险因子");
            } else {
                for f in &ev.factors {
                    out!("    · [+{}分] {} — {}", f.points, f.title, f.advice);
                }
            }
        }
        if filter_keys.is_none() {
            if !rep.clusters.is_empty() {
                out!("  高危关联簇（关联度 >= 70%）：");
                for cl in &rep.clusters {
                    let names: Vec<String> = cl.iter().map(|k| name_of(k)).collect();
                    out!("    · {}", names.join(" ↔ "));
                }
            }
            if !rep.edges.is_empty() {
                out!("  同工具多账号关联边：");
                for e in rep.edges.iter().take(10) {
                    let whys: Vec<&str> = e.reasons.iter().map(|r| r.text.as_str()).collect();
                    out!(
                        "    · {} ↔ {}  {}%{}（{}）",
                        e.a_name,
                        e.b_name,
                        e.pct,
                        if e.high { " [高危]" } else { "" },
                        whys.join("；")
                    );
                }
            }
            if !rep.tombstones.is_empty() {
                out!("  30 天封号防连坐墓碑（{} 个生效中）：", rep.tombstones.len());
                for tb in &rep.tombstones {
                    let id = tb.str("id").map(|x| x.to_string()).unwrap_or_default();
                    let hint = tb.str("hint").map(|x| x.to_string()).unwrap_or_default();
                    let nodes: Vec<String> =
                        tb.list("nodes").map(|l| l.items().iter().map(|x| x.py_str()).collect()).unwrap_or_default();
                    out!(
                        "    · #{}  账号「{}」  烧毁节点：{}",
                        &id[..id.len().min(8)],
                        hint,
                        if nodes.is_empty() { "（按出口 IP 摘要锁定）".into() } else { nodes.join("、") }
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
    if settings::RiskSettings::current().env_off {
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
    });

    match decision {
        preflight::PreflightDecision::Allow { warns, rewritten_args, note, mute_repo_to_save } => {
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
        preflight::PreflightDecision::Ask { code, scope, title, text, how, default_pick, choices, repo_h, warns } => {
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

/// `py risk-mute <repo_h>`：用户在弹窗中选了「在此仓库不再问」后写入豁免
pub fn cmd_risk_mute(args: &[String]) -> R<()> {
    arity("cmd_risk_mute", args, 1, 1)?;
    store::add_muted_repo(t().name, &args[0])
}

/// `py risk-record <start|end> <账号键> [-- <用户参数…>]`：记录会话轨迹，并在 `end` 时做结构化封号错误识别
pub fn cmd_risk_record(args: &[String]) -> R<()> {
    if args.len() < 2 {
        return Ok(());
    }
    if *RO || settings::RiskSettings::current().env_off {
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

    match action {
        "start" => {
            let _ = store::record_session_run(t(), key, &v, &cwd, is_print, false);
        }
        "end" => {
            let _ = store::record_session_run(t(), key, &v, &cwd, is_print, true);
            let now = time();
            if let Some(sig) = ban::detect_recent_ban_signal(t(), key, now) {
                if store::record_suspect_ban(t(), key, sig.code, &sig.detail).unwrap_or(false) {
                    err!(
                        "⚠ 风控警报：{}（{}）。已标记为「疑似封禁」；确认被封请运行 `{} risk banned {}` 开启 30 天防连坐保护，误报请运行 `{} risk unban {}`",
                        sig.detail,
                        name_of(key),
                        t().cmd,
                        name_of(key),
                        t().cmd,
                        name_of(key)
                    );
                }
            }
            sync::sync_kick(false);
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
