//! 启动前（`preflight` / `swarm` / `remote launch`）高危硬冲突分级拦截与三工具跨号会话脱敏续接。没开检测的工具（`RiskSettings::watches`，
//! ChatGPT、Gemini 默认就是）只有第一条，别的不查、不问：
//! - **烧毁出口（`burned_exit`）**：命中 30 天内同工具封号墓碑的出口 IP 摘要或节点 → 硬阻断（无单次强行放行按钮，必须换节点或 `unban`）；
//! - **同工具出口撞车（`exit_collision`）**：与同工具另一官方账号同节点或同公网出口 IP → 仅许 `once`（「这次照样启动」）；
//! - **跨设备冲突（`cross_device` / `impossible_travel`）**：Team 另一设备处于 `in_use` 活跃在线，或 `travel` 分钟内发生跨国出口跳变 → 仅许 `once`；
//!   另一设备仅 `idle`（闲置 >10 分钟）或 Team 服务器不可达 → 不阻断，仅输出横幅提醒；
//! - **死号仓库替身隔离期（`dead_repo`）**：进入 `quarantine` 小时内刚封号的同工具账号活跃过的仓库 → 默认阻断，`once` 放行时强制剥离续接参数新开空白对话；
//! - **同仓库短时跨号接力 / 并发（`repo_handoff`）**：同工具另一官方账号正在当前仓库运行，或 `cooldown` 分钟内刚在此仓库结束 → 提供 `once` 与 `mute`（「照样启动，这个项目以后不再问」）；
//! - **会话记录跨号污染（`session_pollution`）**：
//!   - Claude Code：目标会话属于他号或单文件内混有多个 `accountUuid` → 提供 `sanitize`（「复制一份再继续」）与 `once`（「直接继续」）；
//!   - Codex：显式 `codex resume <id>` 指向他号 `creator_user_id` → 提供 `sanitize`（「复制一份再继续」：改成 fork）与 `once`；
//!   - Antigravity：`--continue` / `--conversation` 指向他号近期对话 → 提供 `fresh`（「开新对话」）与 `once`。
//!
//! 给人看的那几句用界面上的叫法（docs/dev/risk.md「叫法」），这里的注释、变量名用的是算法里的叫法。

use super::digest::{ip_digests, local_salt, risk_dir, workspace_digest};
use super::settings::RiskSettings;
use super::store::{account_team_hub, all_active_tombstones, is_repo_muted, load_local, slot_key};
use crate::cmd::gui::health_view;
use crate::cmd::session::{cli_marks, proc_starts};
use crate::core::model::{acct_id, adir, cdir, is_api, name_of, node_of, parse_key};
use crate::core::tool::{Kind, Tool, Using};
use crate::py::fs::load_quiet;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::shutil::listdir;
use crate::py::time::time;
use std::io::{BufRead, BufReader};

#[derive(Clone, Debug)]
pub struct ChoiceOpt {
    pub value: &'static str,
    pub label: String,
}

#[derive(Clone, Debug)]
pub enum PreflightDecision {
    /// 无需弹窗拦截（可能附带非阻断横幅提醒和已照授权改写好的用户参数）
    Allow { warns: Vec<String>, rewritten_args: Option<Vec<String>>, note: Option<String>, mute_repo_to_save: Option<String> },
    /// 烧毁出口或已确认封号：彻底硬阻断，不提供单次放行
    HardBlock { code: &'static str, title: String, text: String, how: String, warns: Vec<String> },
    /// 需要用户通过 `consent_choose`（或手机 `remote launch` 原生确认框）确认
    Ask {
        code: &'static str,
        scope: String,
        title: String,
        text: String,
        how: String,
        default_pick: &'static str,
        choices: Vec<ChoiceOpt>,
        repo_h: String,
        warns: Vec<String>,
    },
}

pub struct PreflightInput<'a> {
    pub tool: &'a Tool,
    pub mode: &'a str, // "cli" | "app" | "web" | "login" | "swarm"
    pub key: &'a str,
    pub val: &'a V,
    pub fresh_ip: Option<&'a str>,
    pub fresh_cc: Option<&'a str>,
    pub online_view: Option<&'a Dict>,
    pub cwd: &'a str,
    pub user_args: &'a [String],
    pub grants: &'a str,
    /// 建议里带不带命令：终端里带着（照着敲就行），App、手机上有按钮，不带
    pub cmds: bool,
}

/// 匹配 `CCA_GRANT` / `RK_OK` 里是否已经带有对应 `scope` 的授权，返回选中的动作值（如 `"once"`、`"mute"`、`"sanitize"`、`"fresh"`）
fn matched_grant<'a>(grants: &str, scope: &str, default_pick: &'a str, valid_picks: &[&'a str]) -> Option<&'a str> {
    if grants.trim().is_empty() || scope.is_empty() {
        return None;
    }
    for token in grants.split(',') {
        let token = token.trim();
        if token == format!("risk_conflict:{scope}") {
            return Some(default_pick);
        }
        for &p in valid_picks {
            if token == format!("risk_conflict.{p}:{scope}") {
                return Some(p);
            }
        }
    }
    None
}

pub fn evaluate_preflight(inp: &PreflightInput<'_>) -> PreflightDecision {
    let _using = Using::tool(inp.tool);
    let settings = RiskSettings::current();
    if is_api(inp.val) || settings.env_off {
        return PreflightDecision::Allow { warns: Vec::new(), rewritten_args: None, note: None, mute_repo_to_save: None };
    }
    let watched = settings.watches(inp.tool);
    let cmd = |args: String| if inp.cmds { format!("（{} {args}）", inp.tool.cmd) } else { String::new() };

    let now = time();
    let lsalt = local_salt();
    let local_doc = load_local();
    let id = acct_id(inp.key, inp.tool);
    let acc_name = name_of(inp.key);
    let node = node_of(inp.val).to_string();
    let team_hub = account_team_hub(inp.tool, inp.key, inp.val);
    let tsalt = team_hub.as_ref().map(|h| h.cfg.at("salt").py_str());

    let cached_h = health_view(inp.key, inp.val, now);
    let eff_ip = inp
        .fresh_ip
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .or_else(|| {
            cached_h
                .as_ref()
                .filter(|h| matches!(h.get("applies"), Some(V::Bool(true))))
                .and_then(|h| h.str("ip").map(|s| s.to_string()))
        })
        .unwrap_or_default();
    let eff_cc = inp
        .fresh_cc
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_uppercase())
        .or_else(|| {
            cached_h
                .as_ref()
                .filter(|h| matches!(h.get("applies"), Some(V::Bool(true))))
                .and_then(|h| h.str("country").map(|s| s.to_uppercase()))
        })
        .unwrap_or_default();

    let (cur_ip_h, _) = ip_digests(&lsalt, &eff_ip).unwrap_or_default();
    let (cur_ip_th, _) = tsalt.as_deref().and_then(|s| ip_digests(s, &eff_ip)).unwrap_or_default();
    let (repo_h, repo_label) = workspace_digest(&lsalt, inp.cwd).unwrap_or_default();
    let repo_th = tsalt.as_deref().and_then(|s| workspace_digest(s, inp.cwd).map(|(h, _)| h)).unwrap_or_default();

    let mut warns: Vec<String> = Vec::new();
    // 非阻断跨设备提示（Team 服务器不可达、其他设备后台闲置 >10 分钟）
    if let Some(ov) = inp.online_view.filter(|_| watched) {
        if matches!(ov.get("team"), Some(V::Bool(true))) && matches!(ov.get("reachable"), Some(V::Bool(false))) {
            if let Some(note) = ov.str("note") {
                warns.push(note.to_string());
            }
        }
        if let Some(peers) = ov.list("peers") {
            for p in peers.items() {
                if let Some(pd) = p.as_dict() {
                    if pd.str("state").as_deref() == Some("idle") {
                        let pname = pd.str("name").map(|s| s.to_string()).unwrap_or_else(|| "其他设备".into());
                        warns.push(format!("「{acc_name}」在「{pname}」上还开着会话（超过 10 分钟没有活动）"));
                    }
                }
            }
        }
    }

    let tombs = all_active_tombstones(&local_doc, inp.tool.name, now);
    let email = parse_key(inp.key).1.to_lowercase();
    let ident = if email.is_empty() { id.as_str() } else { email.as_str() };
    let own_ah = super::digest::account_digest(&lsalt, inp.tool.name, ident).unwrap_or_default();
    let own_ath = tsalt.as_deref().and_then(|s| super::digest::account_digest(s, inp.tool.name, ident)).unwrap_or_default();

    // 0) 账号自身已被确认标为封号墓碑 → 硬阻断（避免误启动死号继续污染当前出口和仓库；即使关了软拦截也强制阻断）
    if tombs.iter().any(|tb| {
        (!own_ah.is_empty() && tb.str("acct_h").as_deref() == Some(own_ah.as_str()))
            || (!own_ath.is_empty() && tb.str("acct_th").as_deref() == Some(own_ath.as_str()))
    }) {
        return PreflightDecision::HardBlock {
            code: "risk_account_banned",
            title: "没有启动".into(),
            text: format!("「{acc_name}」已标记为封号，继续用会牵连其他账号"),
            how: format!("已经解封的话，先撤销标记{}", cmd(format!("risk unban {acc_name}"))),
            warns,
        };
    }

    // 1) 烧毁出口强拦（30 天内死过同工具其他账号的节点或公网出口 IP → 硬阻断，必须换节点或 unban；即使关了软拦截也强制阻断）
    for tb in &tombs {
        let node_burned =
            !node.is_empty() && tb.list("nodes").is_some_and(|l| l.items().iter().any(|x| x.as_str() == Some(node.as_str())));
        let ip_burned = (!cur_ip_h.is_empty()
            && tb.list("ip_hs").is_some_and(|l| l.items().iter().any(|x| x.as_str() == Some(cur_ip_h.as_str()))))
            || (!cur_ip_th.is_empty()
                && tb.list("ip_ths").is_some_and(|l| l.items().iter().any(|x| x.as_str() == Some(cur_ip_th.as_str()))));
        if node_burned || ip_burned {
            let hint = tb.str("hint").map(|s| s.to_string()).unwrap_or_else(|| "其他账号".into());
            let what = if ip_burned { "现在的出口 IP" } else { "现在的节点" };
            let tomb: String = tb.str("id").map(|s| s.chars().take(8).collect()).unwrap_or_default();
            return PreflightDecision::HardBlock {
                code: "risk_burned_exit",
                title: "没有启动".into(),
                text: format!("{what}被已封号的「{hint}」用过（30 天内），再用容易一起被封"),
                how: format!(
                    "先给「{acc_name}」换个节点{}；「{hint}」标错了的话，撤销它的封号标记{}",
                    cmd("edit".into()),
                    cmd(format!("risk unban {tomb}"))
                ),
                warns,
            };
        }
    }

    // 后台无头辅助进程（多账号协作队员 `CCA_SWARM_WORKER`、并行评审 `CCA_REVIEWER`、iPhone 登录辅助 `CCA_IOS_HELPER`）：
    // 均无交互终端应答 `consent_choose`，且账号已由用户事先圈定或选定，跳过以下可单次放行的 `Ask` 软拦截（上面两类硬阻断照常生效），
    // 同时不打 `idle` 横幅以免污染 `kid::why_over` 读取的 `<编号>.err`
    let is_headless_helper = ["CCA_SWARM_WORKER", "CCA_REVIEWER", "CCA_IOS_HELPER"]
        .iter()
        .any(|k| crate::py::proc::getenv(k).is_some_and(|v| !v.is_empty()));
    if is_headless_helper {
        return PreflightDecision::Allow { warns: Vec::new(), rewritten_args: None, note: None, mute_repo_to_save: None };
    }
    if !watched || !settings.intercept {
        return PreflightDecision::Allow { warns, rewritten_args: None, note: None, mute_repo_to_save: None };
    }

    // 2) 同工具出口撞车（同代理节点或同实测出口 IP → 仅许 once）
    if let Some(table) = inp.tool.tab().or_else(|| load_quiet(&inp.tool.table).and_then(|v| v.as_dict())) {
        for (ok, ov) in table.items() {
            if ok.as_ref() == inp.key || is_api(&ov) {
                continue;
            }
            let oname = name_of(&ok);
            let onode = node_of(&ov);
            let same_node = !node.is_empty() && node == *onode;
            let oh = health_view(&ok, &ov, now);
            let same_ip = !eff_ip.is_empty()
                && oh.as_ref().is_some_and(|h| {
                    matches!(h.get("applies"), Some(V::Bool(true)))
                        && !matches!(h.get("stale"), Some(V::Bool(true)))
                        && h.str("ip").as_deref() == Some(eff_ip.as_str())
                });
            if same_node || same_ip {
                let tag = if same_ip && !cur_ip_h.is_empty() { cur_ip_h.clone() } else { node.clone() };
                let scope = format!("exit:{id}:{tag}");
                if matched_grant(inp.grants, &scope, "once", &["once"]).is_none() {
                    let detail = if same_ip {
                        format!("「{acc_name}」和「{oname}」现在的出口 IP 相同，容易被关联")
                    } else {
                        format!("「{acc_name}」和「{oname}」用的是同一个节点（{node}），容易被关联")
                    };
                    return PreflightDecision::Ask {
                        code: "risk_exit_collision",
                        scope,
                        title: "两个账号共用一个出口".into(),
                        text: detail,
                        how: format!("建议给每个账号分配不同的节点{}", cmd("edit".into())),
                        default_pick: "once",
                        choices: vec![ChoiceOpt { value: "once", label: "这次照样启动".into() }],
                        repo_h: String::new(),
                        warns,
                    };
                }
                break;
            }
        }
    }

    // 3a) 跨设备同时活跃双开（另一台 Team 设备处于 `in_use`，不论同出口还是异地 → 仅许 once）
    if let Some(peers) = inp.online_view.and_then(|ov| ov.list("peers")) {
        for p in peers.items() {
            let Some(pd) = p.as_dict() else { continue };
            if pd.str("state").as_deref() != Some("in_use") {
                continue;
            }
            let pfp = pd.str("fp").map(|s| s.to_string()).unwrap_or_default();
            let pfp_short = &pfp[..pfp.len().min(16)];
            let pname = pd.str("name").map(|s| s.to_string()).unwrap_or_else(|| "其他设备".into());
            let beacon_desc = pd
                .dict("beacon")
                .map(|b| {
                    let cc = b.str("cc").map(|s| s.to_string()).unwrap_or_default();
                    let bnode = b.str("node").map(|s| s.to_string()).unwrap_or_default();
                    let diff_cc = !cc.is_empty() && !eff_cc.is_empty() && cc != eff_cc;
                    let at = if bnode.is_empty() { cc.clone() } else { format!("{cc} · {bnode}") };
                    match (cc.is_empty(), diff_cc) {
                        (true, _) => String::new(),
                        (false, true) => format!("（出口在 {at}，和这台设备不是一个国家）"),
                        (false, false) => format!("（出口在 {at}）"),
                    }
                })
                .unwrap_or_default();
            let scope = format!("xdev:{id}:{pfp_short}");
            if matched_grant(inp.grants, &scope, "once", &["once"]).is_none() {
                return PreflightDecision::Ask {
                    code: "risk_cross_device",
                    scope,
                    title: "账号正在另一台设备上使用".into(),
                    text: format!("「{acc_name}」10 分钟内在「{pname}」上用过{beacon_desc}，两台设备同时用一个账号容易触发风控"),
                    how: "建议先结束那台设备上的会话，或者换个账号".into(),
                    default_pick: "once",
                    choices: vec![ChoiceOpt { value: "once", label: "这次照样启动".into() }],
                    repo_h: String::new(),
                    warns,
                };
            }
        }
    }

    // 3b) 跨国出口跳变（不可能旅行：`travel_mins` 窗口内出口国家切换 → 仅许 once）
    if settings.travel_mins > 0 && !eff_cc.is_empty() {
        let win_secs = (settings.travel_mins as f64) * 60.0;
        if let Some((prev_cc, prev_by, ago_secs)) =
            find_recent_different_country(&local_doc, inp.tool, &id, &email, &eff_cc, now, win_secs)
        {
            let scope = format!("travel:{id}:{prev_cc}-{eff_cc}");
            if matched_grant(inp.grants, &scope, "once", &["once"]).is_none() {
                let mins = (ago_secs / 60.0).ceil().max(1.0) as i64;
                return PreflightDecision::Ask {
                    code: "risk_impossible_travel",
                    scope,
                    title: "短时间内出口换了国家".into(),
                    text: format!(
                        "「{acc_name}」{mins} 分钟前还在用 {prev_cc} 的出口（{prev_by}），现在换成了 {eff_cc}，间隔不到 {} 分钟",
                        settings.travel_mins
                    ),
                    how: format!("建议换回 {prev_cc} 的节点，或者过一会儿再启动"),
                    default_pick: "once",
                    choices: vec![ChoiceOpt { value: "once", label: "这次照样启动".into() }],
                    repo_h: String::new(),
                    warns,
                };
            }
        }
    }

    // 以下 4、5、6 仅针对终端工作区会话入口（cli / swarm）
    if !matches!(inp.mode, "cli" | "swarm") {
        return PreflightDecision::Allow { warns, rewritten_args: None, note: None, mute_repo_to_save: None };
    }

    let mut rewritten_args: Option<Vec<String>> = None;
    let mut rewrite_note: Option<String> = None;
    let mut mute_repo_to_save: Option<String> = None;

    // 4) 死号仓库替身隔离期（默认 48 小时内刚封号的同工具死号活跃过的仓库 → once 放行时强制剥离续接开关）
    if settings.quarantine_hours > 0 && (!repo_h.is_empty() || !repo_th.is_empty()) {
        let q_secs = (settings.quarantine_hours as f64) * 3600.0;
        for tb in &tombs {
            let b_at = tb.get("banned_at").and_then(|t| t.as_num()).unwrap_or(0.0);
            if now - b_at > q_secs {
                continue;
            }
            let hit_local = !repo_h.is_empty()
                && tb.list("repo_hs").is_some_and(|l| l.items().iter().any(|x| x.as_str() == Some(repo_h.as_str())));
            let hit_team = !repo_th.is_empty()
                && tb.list("repo_ths").is_some_and(|l| l.items().iter().any(|x| x.as_str() == Some(repo_th.as_str())));
            if hit_local || hit_team {
                let hint = tb.str("hint").map(|s| s.to_string()).unwrap_or_else(|| "其他账号".into());
                let hours_left = ((q_secs - (now - b_at)).max(60.0) / 3600.0).ceil() as i64;
                let scope = format!("deadrepo:{id}:{repo_h}");
                if matched_grant(inp.grants, &scope, "once", &["once"]).is_none() {
                    return PreflightDecision::Ask {
                        code: "risk_dead_repo",
                        scope,
                        title: "已封号的账号刚用过这个项目".into(),
                        text: format!("「{hint}」被封前用过项目「{repo_label}」，马上换账号接着用容易被关联（隔离期还剩约 {hours_left} 小时）"),
                        how: "建议过了隔离期再用；现在启动会开一个新对话，不接着原来的".into(),
                        default_pick: "once",
                        choices: vec![ChoiceOpt { value: "once", label: "照样启动，开新对话".into() }],
                        repo_h: repo_h.clone(),
                        warns,
                    };
                } else {
                    let stripped = strip_resume_flags(inp.tool.kind, inp.user_args);
                    if stripped != inp.user_args {
                        rewritten_args = Some(stripped);
                        rewrite_note = Some("已封号的账号刚用过这个项目：这次开了新对话，没有接着原来的".into());
                    }
                }
                break;
            }
        }
    }

    // 5) 同仓库短时跨号接力 / 同工具并发（默认 5 分钟冷却，支持 `mute` = 这个项目以后不再问）
    if settings.cooldown_mins > 0 && !repo_h.is_empty() && !is_repo_muted(&local_doc, inp.tool.name, &repo_h) {
        let cool_secs = (settings.cooldown_mins as f64) * 60.0;
        if let Some((other_name, active_now, gap_secs)) =
            find_same_repo_handoff(&local_doc, inp.tool, inp.key, &repo_h, now, cool_secs)
        {
            let scope = format!("handoff:{}:{id}:{repo_h}", inp.tool.name);
            match matched_grant(inp.grants, &scope, "once", &["once", "mute"]) {
                None => {
                    let mins = settings.cooldown_mins;
                    let (title, text, how) = if active_now {
                        (
                            "另一个账号正在用这个项目",
                            format!("「{other_name}」正在项目「{repo_label}」里运行会话，两个账号同时用一个项目容易被关联"),
                            format!("建议先结束「{other_name}」的会话，或者接着用「{other_name}」"),
                        )
                    } else {
                        let secs = gap_secs.round().max(1.0) as i64;
                        (
                            "这个项目刚换过账号",
                            format!(
                                "「{other_name}」{secs} 秒前刚用过项目「{repo_label}」，换账号的间隔不到 {mins} 分钟，容易被关联"
                            ),
                            format!("建议隔 {mins} 分钟再换账号"),
                        )
                    };
                    return PreflightDecision::Ask {
                        code: "risk_repo_handoff",
                        scope,
                        title: title.into(),
                        text,
                        how,
                        default_pick: "once",
                        choices: vec![
                            ChoiceOpt { value: "once", label: "这次照样启动".into() },
                            ChoiceOpt { value: "mute", label: "照样启动，这个项目以后不再问".into() },
                        ],
                        repo_h: repo_h.clone(),
                        warns,
                    };
                }
                Some("mute") => {
                    mute_repo_to_save = Some(repo_h.clone());
                }
                Some(_) => {}
            }
        }
    }

    // 6) 会话记录跨号污染检查（三种工具各自对齐自动修复动作）
    let cur_args = rewritten_args.as_deref().unwrap_or(inp.user_args);
    if inp.mode == "cli" {
        if let Some(pol) = detect_session_pollution(inp.tool, inp.key, inp.cwd, cur_args) {
            let scope = format!("pollute:{}:{id}:{}", inp.tool.name, pol.target_tag);
            match matched_grant(inp.grants, &scope, pol.fix_value, &[pol.fix_value, "once"]) {
                None => {
                    return PreflightDecision::Ask {
                        code: "risk_session_pollution",
                        scope,
                        title: "要继续的是另一个账号的对话".into(),
                        text: pol.description,
                        how: pol.how,
                        default_pick: pol.fix_value,
                        choices: vec![
                            ChoiceOpt { value: pol.fix_value, label: pol.fix_label },
                            ChoiceOpt { value: "once", label: "直接继续".into() },
                        ],
                        repo_h,
                        warns,
                    };
                }
                Some(pick) if pick == pol.fix_value => {
                    if pol.claude_lazy_sanitize {
                        let (rw, nt) = crate::cmd::resume::prepare_cross_account_resume(
                            inp.key,
                            &cdir(inp.key),
                            &crate::core::base::CCA_HOME,
                            inp.cwd,
                            cur_args,
                        );
                        if nt.is_some() {
                            rewritten_args = Some(rw);
                            rewrite_note = nt;
                        }
                    } else {
                        rewritten_args = Some(pol.fixed_args);
                        rewrite_note = Some(pol.fixed_note);
                    }
                }
                Some(_) => {}
            }
        }
    }

    PreflightDecision::Allow { warns, rewritten_args, note: rewrite_note, mute_repo_to_save }
}

struct PollutionHit {
    target_tag: String,
    description: String,
    how: String,
    fix_value: &'static str, // "sanitize" | "fresh"
    fix_label: String,
    fixed_args: Vec<String>,
    fixed_note: String,
    claude_lazy_sanitize: bool,
}

fn detect_session_pollution(tool: &Tool, key: &str, cwd: &str, args: &[String]) -> Option<PollutionHit> {
    match tool.kind {
        Kind::Claude => detect_claude_pollution(key, cwd, args),
        Kind::Codex => detect_codex_explicit_pollution(key, args),
        Kind::Agy => detect_agy_continue_pollution(tool, key, args),
    }
}

/// Claude Code：只读检测 `-r`/`--resume`/`-c`/`--continue` 是否指向别的官方账号（仅在用户确认 `sanitize` 后才落盘派生脱敏副本）
fn detect_claude_pollution(key: &str, cwd: &str, args: &[String]) -> Option<PollutionHit> {
    let has_flag = args
        .iter()
        .take_while(|a| a.as_str() != "--")
        .any(|a| matches!(a.as_str(), "-r" | "--resume" | "-c" | "--continue") || a.starts_with("--resume="));
    if !has_flag {
        return None;
    }
    let chome = cdir(key);
    let old_sid = crate::cmd::resume::detect_cross_account_resume_target(key, &chome, &crate::core::base::CCA_HOME, cwd, args)?;
    let tag = old_sid[..old_sid.len().min(8)].to_string();
    Some(PollutionHit {
        target_tag: tag,
        // 请求里带着上一条的编号（cc_prev_req）和会话的主人（session-owner）
        description: format!("这个对话是用另一个 Claude 账号创建的，用「{}」直接继续会让两个账号关联起来", name_of(key)),
        how: "建议复制一份再继续：对话和任务列表都保留，去掉原账号的标识，原来的对话不变".into(),
        fix_value: "sanitize",
        fix_label: "复制一份再继续".into(),
        fixed_args: Vec::new(),
        fixed_note: String::new(),
        claude_lazy_sanitize: true,
    })
}

/// Codex：补齐显式 `codex resume <thread_id>` 跨账号检测，命中他号 `creator_user_id` 时提供自动改写为 `fork <thread_id>`
fn detect_codex_explicit_pollution(key: &str, args: &[String]) -> Option<PollutionHit> {
    let mut resume_idx = None;
    let mut target_id = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            break;
        }
        if crate::cmd::settings::CODEX_VALUES.contains(&a) {
            i += 2;
            continue;
        }
        if a == "resume" {
            resume_idx = Some(i);
            for next in args.iter().skip(i + 1) {
                if next == "--" {
                    break;
                }
                if next == "--last" {
                    // `--last` 与无参数列表已由 `codex_resume` 单独处理分叉
                    return None;
                }
                if !next.starts_with('-') && next.len() >= 8 {
                    target_id = Some(next.clone());
                    break;
                }
            }
            break;
        }
        i += 1;
    }
    let (r_idx, tid) = (resume_idx?, target_id?);
    let my_uid = crate::cmd::codex::codex_claims(key, None).str("user").map(|s| s.to_string()).unwrap_or_default();
    if my_uid.is_empty() {
        return None;
    }
    let creator = find_codex_thread_creator(&cdir(key), &tid)?;
    if creator.is_empty() || creator == my_uid {
        return None;
    }
    let mut fixed = args.to_vec();
    fixed[r_idx] = "fork".into();
    let short = &tid[..tid.len().min(8)];
    Some(PollutionHit {
        target_tag: short.to_string(),
        description: format!(
            "这个对话（{short}）是用另一个 ChatGPT 账号创建的，用「{}」直接继续会让两个账号关联起来",
            name_of(key)
        ),
        how: "建议复制一份再继续（codex fork），原来的对话不变".into(),
        fix_value: "sanitize",
        fix_label: "复制一份再继续".into(),
        fixed_args: fixed,
        fixed_note: format!("跨账号续接：对话 {short} 复制了一份（codex fork），原来的不动"),
        claude_lazy_sanitize: false,
    })
}

fn find_codex_thread_creator(cd: &str, tid: &str) -> Option<String> {
    let sess_root = path::join(cd, "sessions");
    if !path::isdir(&sess_root) {
        return None;
    }
    for y in listdir(&sess_root).unwrap_or_default().into_iter().rev() {
        let yp = path::join(&sess_root, &y);
        for m in listdir(&yp).unwrap_or_default().into_iter().rev() {
            let mp = path::join(&yp, &m);
            for day in listdir(&mp).unwrap_or_default().into_iter().rev() {
                let dp = path::join(&mp, &day);
                for fname in listdir(&dp).unwrap_or_default() {
                    if !fname.contains(tid) || !fname.ends_with(".jsonl") {
                        continue;
                    }
                    let fp = path::join(&dp, &fname);
                    let Ok(f) = std::fs::File::open(&fp) else { continue };
                    if let Some(Ok(first_line)) = BufReader::new(f).lines().next() {
                        if let Ok(V::Dict(d)) = json::loads(&first_line) {
                            let meta = d.dict("payload").unwrap_or(d);
                            if let Some(u) = meta.str("creator_user_id") {
                                return Some(u.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// Antigravity：检测 `--continue` / `-c` / `--conversation` / `--resume` 是否落在其他 Gemini 官方账号记录过的对话上
fn detect_agy_continue_pollution(tool: &Tool, key: &str, args: &[String]) -> Option<PollutionHit> {
    let mut is_continue_latest = false;
    let mut explicit_conv: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            break;
        }
        if matches!(a, "--continue" | "-c") {
            is_continue_latest = true;
        } else if let Some(v) = a.strip_prefix("--conversation=").or_else(|| a.strip_prefix("--resume=")) {
            if !v.trim().is_empty() {
                explicit_conv = Some(v.trim().to_string());
            }
        } else if matches!(a, "--conversation" | "--resume" | "-r") {
            if let Some(next) = args.get(i + 1).filter(|s| !s.starts_with('-')) {
                explicit_conv = Some(next.clone());
                i += 2;
                continue;
            }
        }
        i += 1;
    }
    if !is_continue_latest && explicit_conv.is_none() {
        return None;
    }
    let table = tool.tab().or_else(|| load_quiet(&tool.table).and_then(|v| v.as_dict()))?;
    let mut my_latest_at = 0.0f64;
    let mut my_has_explicit = false;
    let mut other_best: Option<(f64, String, String)> = None; // (end_at, other_name, conv_id)

    for (k, v) in table.items() {
        if is_api(&v) {
            continue;
        }
        let log_file = path::join(&adir(&k), "agy-sessions.jsonl");
        let Ok(f) = std::fs::File::open(&log_file) else { continue };
        for line in BufReader::new(f).lines().map_while(Result::ok) {
            let Ok(V::Dict(d)) = json::loads(&line) else { continue };
            let end_at = d.get("end").or_else(|| d.get("at")).and_then(|t| t.as_num()).unwrap_or(0.0);
            let convs: Vec<String> = d.list("convs").map(|l| l.items().iter().map(|x| x.py_str()).collect()).unwrap_or_default();
            if convs.is_empty() {
                continue;
            }
            if k.as_ref() == key {
                if end_at > my_latest_at {
                    my_latest_at = end_at;
                }
                if let Some(ref target) = explicit_conv {
                    if convs.iter().any(|c| c == target) {
                        my_has_explicit = true;
                    }
                }
            } else if let Some(ref target) = explicit_conv {
                if convs.iter().any(|c| c == target) && other_best.as_ref().is_none_or(|(b, _, _)| end_at > *b) {
                    other_best = Some((end_at, name_of(&k), target.clone()));
                }
            } else if is_continue_latest && other_best.as_ref().is_none_or(|(b, _, _)| end_at > *b) {
                other_best = Some((end_at, name_of(&k), convs.last().cloned().unwrap_or_default()));
            }
        }
    }

    let (other_at, other_name, conv_id) = other_best?;
    if explicit_conv.is_some() {
        if my_has_explicit {
            return None;
        }
    } else if my_latest_at >= other_at {
        return None;
    }

    let short = &conv_id[..conv_id.len().min(8)];
    let stripped = strip_resume_flags(Kind::Agy, args);
    Some(PollutionHit {
        target_tag: if short.is_empty() { "agy-latest".into() } else { short.to_string() },
        // agy 的会话库是 SQLite 里的 protobuf，没法像另外两种那样复制一份、去掉原账号的标识
        description: format!(
            "这个对话（{short}）最近是 Gemini 账号「{other_name}」在用，用「{}」直接继续会让两个账号关联起来",
            name_of(key)
        ),
        how: "Antigravity 的对话复制不了，建议开新对话".into(),
        fix_value: "fresh",
        fix_label: "开新对话".into(),
        fixed_args: stripped,
        fixed_note: format!("已开新对话，没有接着「{other_name}」的那一个"),
        claude_lazy_sanitize: false,
    })
}

/// 剥离三种工具命令行中的续接参数（用于死号隔离期单次放行和 Antigravity 防跨号串联）
pub fn strip_resume_flags(kind: Kind, args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut i = 0;
    let mut after_dd = false;
    while i < args.len() {
        let a = &args[i];
        if after_dd {
            out.push(a.clone());
            i += 1;
            continue;
        }
        if a == "--" {
            after_dd = true;
            out.push(a.clone());
            i += 1;
            continue;
        }
        match kind {
            Kind::Claude | Kind::Agy => {
                if matches!(a.as_str(), "-c" | "--continue") || a.starts_with("--resume=") || a.starts_with("--conversation=") {
                    i += 1;
                    continue;
                }
                if matches!(a.as_str(), "-r" | "--resume" | "--conversation") {
                    i += 1;
                    if args.get(i).is_some_and(|n| !n.starts_with('-')) {
                        i += 1;
                    }
                    continue;
                }
            }
            Kind::Codex => {
                if matches!(a.as_str(), "resume" | "fork") {
                    i += 1;
                    while let Some(n) = args.get(i) {
                        if n == "--" {
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
            }
        }
        out.push(a.clone());
        i += 1;
    }
    out
}

fn find_recent_different_country(
    local_doc: &Dict,
    tool: &Tool,
    id: &str,
    email: &str,
    cur_cc: &str,
    now: f64,
    win_secs: f64,
) -> Option<(String, String, f64)> {
    let mut best: Option<(f64, String, String)> = None; // (ago, cc, by)
    let sk = slot_key(tool.name, id);
    let mut consider = |at: f64, cc: &str, by: &str| {
        if cc.is_empty() || cc.eq_ignore_ascii_case(cur_cc) || at <= 0.0 {
            return;
        }
        let ago = (now - at).max(0.0);
        if ago <= win_secs && best.as_ref().is_none_or(|(b_ago, _, _)| ago < *b_ago) {
            best = Some((ago, cc.to_uppercase(), by.to_string()));
        }
    };
    if let Some(el) = local_doc.dict("exits").and_then(|e| e.list(&sk)) {
        for item in el.items() {
            if let Some(ed) = item.as_dict() {
                consider(
                    ed.get("at").and_then(|t| t.as_num()).unwrap_or(0.0),
                    &ed.str("cc").map(|s| s.to_string()).unwrap_or_default(),
                    "这台设备",
                );
            }
        }
    }
    if let Some(rl) = local_doc.dict("runs").and_then(|r| r.list(&sk)) {
        for item in rl.items() {
            if let Some(rd) = item.as_dict() {
                consider(
                    rd.get("end").or_else(|| rd.get("at")).and_then(|t| t.as_num()).unwrap_or(0.0),
                    &rd.str("cc").map(|s| s.to_string()).unwrap_or_default(),
                    "这台设备",
                );
            }
        }
    }
    if !email.is_empty() {
        if let Ok(hs) = crate::cmd::hub::hubs() {
            let slot = format!("{}:{email}", tool.name);
            for h in hs {
                let rf = path::join(&risk_dir(), &h.kind.file("remote.json"));
                if let Some(devs) =
                    load_quiet(&rf).and_then(|v| v.as_dict()).and_then(|d| d.dict("accounts")).and_then(|a| a.list(&slot))
                {
                    for dv in devs.items() {
                        if let Some(dd) = dv.as_dict() {
                            let dname = dd.str("name").map(|s| s.to_string()).unwrap_or_else(|| "其他设备".into());
                            for list_key in ["exits", "runs"] {
                                if let Some(l) = dd.list(list_key) {
                                    for item in l.items() {
                                        if let Some(ed) = item.as_dict() {
                                            consider(
                                                ed.get("end").or_else(|| ed.get("at")).and_then(|t| t.as_num()).unwrap_or(0.0),
                                                &ed.str("cc").map(|s| s.to_string()).unwrap_or_default(),
                                                &dname,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    best.map(|(ago, cc, by)| (cc, by, ago))
}

fn find_same_repo_handoff(
    local_doc: &Dict,
    tool: &Tool,
    my_key: &str,
    repo_h: &str,
    now: f64,
    cool_secs: f64,
) -> Option<(String, bool, f64)> {
    let table = tool.tab().or_else(|| load_quiet(&tool.table).and_then(|v| v.as_dict()))?;
    let mut best: Option<(bool, f64, String)> = None; // (active_now, gap_secs, other_name)

    for (k, v) in table.items() {
        if k.as_ref() == my_key || is_api(&v) {
            continue;
        }
        let oid = acct_id(&k, tool);
        let oname = name_of(&k);
        let osk = slot_key(tool.name, &oid);

        // 检查该账号现在是否有存活的 CLI 进程且最后一条未结束 run 就在同一仓库
        let marks = cli_marks(&k);
        let pids: Vec<i64> = marks.iter().filter_map(|m| m.get("pid").and_then(|p| p.as_int())).collect();
        let starts = if pids.is_empty() { std::collections::HashMap::new() } else { proc_starts(&pids) };
        let has_alive = marks.iter().any(|m| {
            let pid = m.get("pid").and_then(|p| p.as_int()).unwrap_or(0);
            let st = m.get("started").and_then(|s| s.as_int()).unwrap_or(-1);
            starts.get(&pid).copied() == Some(st)
        });

        if let Some(rl) = local_doc.dict("runs").and_then(|r| r.list(&osk)) {
            for item in rl.items().into_iter().rev() {
                let Some(rd) = item.as_dict() else { continue };
                if rd.str("repo_h").as_deref() != Some(repo_h) {
                    continue;
                }
                if has_alive && rd.get("end").is_none() {
                    return Some((oname, true, 0.0));
                }
                let end_t = rd.get("end").or_else(|| rd.get("at")).and_then(|t| t.as_num()).unwrap_or(0.0);
                let gap = (now - end_t).max(0.0);
                if end_t > 0.0 && gap <= cool_secs && best.as_ref().is_none_or(|(_, b_gap, _)| gap < *b_gap) {
                    best = Some((false, gap, oname.clone()));
                }
            }
        }
    }
    best.map(|(act, gap, nm)| (nm, act, gap))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_resume_flags_cleans_claude_codex_and_agy() {
        let c_args = vec!["--model".into(), "opus".into(), "--resume".into(), "abc-123".into(), "hello".into()];
        assert_eq!(strip_resume_flags(Kind::Claude, &c_args), vec!["--model", "opus", "hello"]);

        let a_args = vec!["--continue".into(), "--conversation=conv-1".into(), "--effort".into(), "high".into()];
        assert_eq!(strip_resume_flags(Kind::Agy, &a_args), vec!["--effort", "high"]);

        let x_args = vec!["-m".into(), "gpt-6.3-astra".into(), "resume".into(), "thread-99".into()];
        assert_eq!(strip_resume_flags(Kind::Codex, &x_args), vec!["-m", "gpt-6.3-astra"]);
    }

    #[test]
    fn grant_matching_recognizes_default_and_specific_choices() {
        assert_eq!(
            matched_grant("risk_conflict:handoff:claude:a:r1", "handoff:claude:a:r1", "once", &["once", "mute"]),
            Some("once")
        );
        assert_eq!(
            matched_grant("risk_conflict.mute:handoff:claude:a:r1", "handoff:claude:a:r1", "once", &["once", "mute"]),
            Some("mute")
        );
        assert_eq!(matched_grant("risk_conflict.mute:other", "handoff:claude:a:r1", "once", &["once", "mute"]), None);
    }
}
