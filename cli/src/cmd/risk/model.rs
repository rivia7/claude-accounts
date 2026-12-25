//! 三层本地风控评分、同工具多账号关联图（Noisy-OR）与封号墓碑一阶污染传导：
//! 1. **单账号三维风险评分 `0..=100`**（`low` 0–29 / `medium` 30–69 / `high` 70–100）：
//!    - 网络与环境（0–45）：出口纯净度/滥用标签、DNS/WebRTC 泄露、14 天出口国家/IP 跳变率、时区语言失配、套餐缓存过时、未开独立浏览器；
//!    - 行为与自动化速率（0–35）：非交互打印模式占比、24h 活跃时段分布（24×7 机器节奏）、单小时高并发突刺、5h 额度触顶耗尽；
//!    - 后验信号与一阶污染传导（0–20 + 墓碑传染）：`fingerprint` 疑似降智、疑似封禁（直达 ≥85）、已确认封号（100）、
//!      30 天死号墓碑沿关联图一阶传染 `+round(40 * P_link)`、存在活跃硬冲突保底 `>= 75` 高风险。
//! 2. **同工具多账号关联图（Noisy-OR 独立证据融合）**：
//!    - 严格按工具域（`claude`、`codex`、`agy`）隔离建图，跨厂商互不关联；
//!    - 融合五类证据边：①同节点/同公网出口 IP/同 `/24` 网段 ②共享会话跨号污染 ③同仓库短时切号接力（Hawkes 指数衰减核）
//!      ④高熵自定义 MCP/Plugin/Skill 准标识符共享 ⑤macOS 同机共用原版 Chrome（未开 `CCA-Chromium` 独立硬件指纹）；
//!    - 对关联概率 `>= 70%` 的账号对通过并查集聚为「高危关联簇」（`clusters`）。

use super::digest::{account_digest, ip_digests, local_salt, repo_labels, risk_dir};
use super::settings::RiskSettings;
use super::store::{account_team_hub, all_active_tombstones, load_local, slot_key};
use crate::cmd::fingerprint::report::glance;
use crate::cmd::fingerprint::threshold::threshold_in;
use crate::cmd::gui::{health_view, login_code};
use crate::cmd::hub::hubs;
use crate::core::base::{HOME, MASTER_JSON};
use crate::core::model::{acct_id, adir, cdir, is_api, name_of, node_of, parse_key};
use crate::core::tool::{tools, Kind, Tool, Using};
use crate::dict;
use crate::py::fs::{load_quiet, read_text};
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::shutil::listdir;
use crate::py::time::time;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{BufRead, BufReader};

pub const HIGH_SCORE: i64 = 70;
pub const MED_SCORE: i64 = 30;
pub const HIGH_LINK_PCT: i64 = 70;

#[derive(Clone, Debug)]
pub struct RiskFactor {
    pub code: &'static str,
    pub category: &'static str, // "network" | "behavior" | "feedback" | "taint" | "conflict"
    pub points: i64,
    pub hard: bool,
    pub title: String,
    /// 怎么办，一句话，不带命令：App、手机上照着显示，那里有按钮。终端里对应的命令是 `factor_cmd`
    pub advice: String,
}

/// 这一条在终端里用哪条命令处理：`cca risk` 写在建议后面的括号里
pub fn factor_cmd(tool: &Tool, code: &str, name: &str) -> Option<String> {
    let cca = tool.cmd;
    Some(match code {
        "burned_exit" | "exit_collision" => format!("{cca} edit"),
        "exit_tz_mismatch" => format!("{cca} tz {name} on"),
        "no_isolated_browser" => format!("{cca} browser setup {name}"),
        "outdated_plan" => format!("{cca} login {name}"),
        "high_hourly_burst" => "cca session-limits".into(),
        "suspect_ban" => format!("{cca} risk banned {name} / {cca} risk unban {name}"),
        "confirmed_banned" => format!("{cca} risk unban {name}"),
        _ => return None,
    })
}

#[derive(Clone, Debug)]
pub struct LinkReason {
    pub code: &'static str,
    pub prob: f64,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct LinkEdge {
    pub a_key: String,
    pub b_key: String,
    pub a_name: String,
    pub b_name: String,
    pub prob: f64, // 0.0..=1.0
    pub pct: i64,  // 0..=100
    pub high: bool,
    pub reasons: Vec<LinkReason>,
}

#[derive(Clone, Debug)]
pub struct AccountEval {
    pub key: String,
    pub name: String,
    pub acct_h: String,
    pub acct_th: String,
    pub score: i64,
    pub level: &'static str, // "low" | "medium" | "high"
    pub banned: bool,
    pub suspect: Option<(String, String, f64)>, // (code, detail, at)
    pub hard_conflict: bool,
    pub high_cluster: bool,
    pub max_link_pct: i64,
    pub factors: Vec<RiskFactor>,
}

#[derive(Clone, Debug, Default)]
pub struct ToolRiskReport {
    pub accounts: Vec<AccountEval>,
    pub edges: Vec<LinkEdge>,
    pub clusters: Vec<Vec<String>>, // groups of account keys with >=70% linkage edges
    pub tombstones: Vec<Dict>,
    pub custom_entropy_items: usize,
}

pub fn level_of(score: i64) -> &'static str {
    if score >= HIGH_SCORE {
        "high"
    } else if score >= MED_SCORE {
        "medium"
    } else {
        "low"
    }
}

pub fn level_zh(level: &str) -> &'static str {
    match level {
        "high" => "高风险",
        "medium" => "中风险",
        _ => "低风险",
    }
}

/// 总览 / `cca ls` 简短高信噪比警示（仅高风险、疑似/已封禁或处于高危关联簇时非空；低/中风险返回空串，保证原有 `cca ls` 零字节变化）
pub fn overview_glance_for(eval: &AccountEval) -> String {
    if eval.banned {
        return "已封号".into();
    }
    if eval.suspect.is_some() {
        return "疑似封号".into();
    }
    if eval.score >= HIGH_SCORE {
        return format!("封号风险高（{} 分）", eval.score);
    }
    if eval.high_cluster {
        return format!("账号关联度高（{}%）", eval.max_link_pct);
    }
    String::new()
}

struct AcctSnap {
    key: String,
    id: String,
    name: String,
    email: String,
    acct_h: String,
    acct_th: String,
    node: String,
    logged_in: bool,
    health: Option<Dict>,
    cur_ip_h: String,
    cur_net_h: String,
    cur_ip_th: String,
    exit_ips_7d: HashSet<String>,
    exit_nets_7d: HashSet<String>,
    exit_ips_team_7d: HashSet<String>,
    exit_ccs_14d: HashSet<String>,
    runs: Vec<RunItem>,
    uses_cca_chromium: bool,
    has_chrome_profile: bool,
}

#[derive(Clone, Debug)]
struct RunItem {
    at: f64,
    end: f64,
    repo: String,
    print: bool,
}

/// 计算单个工具的完整风控与多账号关联报告（纯内存只读，兼容 `CCA_RO=1`）
pub fn evaluate_tool(tool: &Tool, c: &Dict, now: f64) -> ToolRiskReport {
    let _using = Using::tool(tool);
    let lsalt = local_salt();
    let local_doc = load_local();
    let tombs = all_active_tombstones(&local_doc, tool.name, now);
    let custom_count = count_shared_customizations(tool);
    let settings = RiskSettings::from_cfg(c);

    let Some(table) = tool.tab().or_else(|| load_quiet(&tool.table).and_then(|v| v.as_dict())) else {
        return ToolRiskReport {
            accounts: Vec::new(),
            edges: Vec::new(),
            clusters: Vec::new(),
            tombstones: tombs,
            custom_entropy_items: custom_count,
        };
    };

    // 加载跨设备同步缓存（若有）
    let mut remote_by_email: HashMap<String, Vec<Dict>> = HashMap::new();
    if let Ok(hs) = hubs() {
        for h in hs {
            let rf = path::join(&risk_dir(), &h.kind.file("remote.json"));
            if let Some(accs) = load_quiet(&rf).and_then(|v| v.as_dict()).and_then(|d| d.dict("accounts")) {
                for (slot, list_v) in accs.items() {
                    if let Some(rest) = slot.strip_prefix(&format!("{}:", tool.name)) {
                        if let Some(l) = list_v.as_list() {
                            let entry = remote_by_email.entry(rest.to_string()).or_default();
                            for item in l.items() {
                                if let Some(d) = item.as_dict() {
                                    entry.push(d);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 读取 cost/local.json 供行为速率评估
    let cost_local = load_quiet(&path::join_all(&[&crate::core::base::CCA_HOME, "cost", "local.json"])).and_then(|v| v.as_dict());
    let browser_env = if cfg!(target_os = "macos") { Some(crate::cmd::browser::setup::Env::load()) } else { None };

    let mut snaps: Vec<AcctSnap> = Vec::new();
    for (k, v) in table.items() {
        if is_api(&v) {
            continue;
        }
        let id = acct_id(&k, tool);
        let name = name_of(&k);
        let email = parse_key(&k).1.to_lowercase();
        let ident = if email.is_empty() { id.as_str() } else { email.as_str() };
        let acct_h = account_digest(&lsalt, tool.name, ident).unwrap_or_else(|| id.clone());
        let team_hub = account_team_hub(tool, &k, &v);
        let tsalt = team_hub.as_ref().map(|h| h.cfg.at("salt").py_str());
        let acct_th = tsalt.as_deref().and_then(|s| account_digest(s, tool.name, ident)).unwrap_or_default();
        let logged_in = login_code(&k).is_ok_and(|c| c == "logged_in");
        let health = health_view(&k, &v, now);
        let node = node_of(&v).to_string();

        let (mut cur_ip_h, mut cur_net_h, mut cur_ip_th, mut cur_cc) = (String::new(), String::new(), String::new(), String::new());
        if let Some(h) = &health {
            if matches!(h.get("applies"), Some(V::Bool(true))) {
                cur_cc = h.str("country").map(|s| s.to_uppercase()).unwrap_or_default();
                if let Some(ip) = h.str("ip") {
                    if let Some((ih, nh)) = ip_digests(&lsalt, &ip) {
                        cur_ip_h = ih;
                        cur_net_h = nh;
                    }
                    if let Some(s) = tsalt.as_deref() {
                        if let Some((ith, _)) = ip_digests(s, &ip) {
                            cur_ip_th = ith;
                        }
                    }
                }
            }
        }

        let sk = slot_key(tool.name, &id);
        let mut exit_ips_7d = HashSet::new();
        let mut exit_nets_7d = HashSet::new();
        let mut exit_ips_team_7d = HashSet::new();
        let mut exit_ccs_14d = HashSet::new();
        if !cur_ip_h.is_empty() {
            exit_ips_7d.insert(cur_ip_h.clone());
            exit_nets_7d.insert(cur_net_h.clone());
        }
        if !cur_ip_th.is_empty() {
            exit_ips_team_7d.insert(cur_ip_th.clone());
        }
        if !cur_cc.is_empty() {
            exit_ccs_14d.insert(cur_cc.clone());
        }
        if let Some(el) = local_doc.dict("exits").and_then(|e| e.list(&sk)) {
            for item in el.items() {
                if let Some(ed) = item.as_dict() {
                    let at = ed.get("at").and_then(|t| t.as_num()).unwrap_or(0.0);
                    if now - at <= 14.0 * 86400.0 {
                        if let Some(cc) = ed.str("cc").filter(|s| !s.is_empty()) {
                            exit_ccs_14d.insert(cc.to_string());
                        }
                    }
                    if now - at <= 7.0 * 86400.0 {
                        if let Some(ih) = ed.str("ip_h").filter(|s| !s.is_empty()) {
                            exit_ips_7d.insert(ih.to_string());
                        }
                        if let Some(nh) = ed.str("net_h").filter(|s| !s.is_empty()) {
                            exit_nets_7d.insert(nh.to_string());
                        }
                        if let Some(ith) = ed.str("ip_th").filter(|s| !s.is_empty()) {
                            exit_ips_team_7d.insert(ith.to_string());
                        }
                    }
                }
            }
        }
        if let Some(rem_devs) = remote_by_email.get(&email) {
            for dev in rem_devs {
                if let Some(el) = dev.list("exits") {
                    for item in el.items() {
                        if let Some(ed) = item.as_dict() {
                            let at = ed.get("at").and_then(|t| t.as_num()).unwrap_or(0.0);
                            if now - at <= 14.0 * 86400.0 {
                                if let Some(cc) = ed.str("cc").filter(|s| !s.is_empty()) {
                                    exit_ccs_14d.insert(cc.to_string());
                                }
                            }
                            if now - at <= 7.0 * 86400.0 {
                                if let Some(ith) = ed.str("ip_th").filter(|s| !s.is_empty()) {
                                    exit_ips_team_7d.insert(ith.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut runs = Vec::new();
        if let Some(rl) = local_doc.dict("runs").and_then(|r| r.list(&sk)) {
            for item in rl.items() {
                if let Some(rd) = item.as_dict() {
                    let at = rd.get("at").and_then(|t| t.as_num()).unwrap_or(0.0);
                    let end = rd.get("end").and_then(|t| t.as_num()).unwrap_or(at);
                    let repo = rd.str("repo_h").map(|s| s.to_string()).unwrap_or_default();
                    let print = matches!(rd.get("print"), Some(V::Bool(true)));
                    if at > 0.0 && now - end <= 14.0 * 86400.0 {
                        runs.push(RunItem { at, end, repo, print });
                    }
                }
            }
        }

        let acc_dir = adir(&k);
        let has_chrome_profile = path::isdir(&path::join(&acc_dir, "chrome"));
        let uses_cca_chromium = browser_env.as_ref().is_some_and(|b| b.dedicated(tool, &email));

        snaps.push(AcctSnap {
            key: k.to_string(),
            id,
            name,
            email,
            acct_h,
            acct_th,
            node,
            logged_in,
            health,
            cur_ip_h,
            cur_net_h,
            cur_ip_th,
            exit_ips_7d,
            exit_nets_7d,
            exit_ips_team_7d,
            exit_ccs_14d,
            runs,
            uses_cca_chromium,
            has_chrome_profile,
        });
    }

    // 扫描是否存在跨号混用同一会话记录的污染对
    let polluted_pairs = detect_polluted_account_pairs(tool, &snaps);

    // 1. 构建同工具多账号关联图（Noisy-OR）
    let mut edges: Vec<LinkEdge> = Vec::new();
    let mut max_link_by_idx: Vec<i64> = vec![0; snaps.len()];
    let mut exit_collision_by_idx: Vec<Option<String>> = vec![None; snaps.len()];

    for i in 0..snaps.len() {
        for j in (i + 1)..snaps.len() {
            let (a, b) = (&snaps[i], &snaps[j]);
            let mut reasons: Vec<LinkReason> = Vec::new();

            // 证据 1：出口重叠
            let same_cur_ip = !a.cur_ip_h.is_empty() && a.cur_ip_h == b.cur_ip_h;
            let same_node = !a.node.is_empty() && a.node == b.node;
            let shared_7d_ip = !a.exit_ips_7d.is_disjoint(&b.exit_ips_7d)
                || (!a.exit_ips_team_7d.is_empty() && !a.exit_ips_team_7d.is_disjoint(&b.exit_ips_team_7d));
            let same_subnet = !a.cur_net_h.is_empty() && a.cur_net_h == b.cur_net_h || !a.exit_nets_7d.is_disjoint(&b.exit_nets_7d);

            if same_cur_ip {
                reasons.push(LinkReason { code: "same_exit_ip", prob: 0.92, text: "现在的出口 IP 相同".into() });
                exit_collision_by_idx[i] = Some(b.name.clone());
                exit_collision_by_idx[j] = Some(a.name.clone());
            } else if same_node {
                reasons.push(LinkReason { code: "same_node", prob: 0.85, text: format!("用同一个节点（{}）", a.node) });
                exit_collision_by_idx[i] = Some(b.name.clone());
                exit_collision_by_idx[j] = Some(a.name.clone());
            } else if shared_7d_ip {
                reasons.push(LinkReason { code: "shared_recent_ip", prob: 0.80, text: "近 7 天用过同一个出口 IP".into() });
            } else if same_subnet {
                reasons.push(LinkReason { code: "same_subnet", prob: 0.55, text: "出口 IP 在同一网段".into() });
            }

            // 证据 2：会话记录跨号污染
            if polluted_pairs.contains(&(i, j)) {
                reasons
                    .push(LinkReason { code: "transcript_pollution", prob: 0.95, text: "直接继续过对方的对话".into() });
            }

            // 证据 3：同仓库短时切号接力（Hawkes 指数衰减核）
            let (hawkes, fast_switches) = repo_handoff_hawkes(&a.runs, &b.runs);
            if hawkes > 0.05 {
                let p = (0.82 * (1.0 - (-0.75 * hawkes).exp())).clamp(0.10, 0.82);
                let desc = if fast_switches > 0 {
                    format!("近 14 天在同一个项目里频繁换账号（{} 次）", fast_switches)
                } else {
                    "近 14 天用过同一个项目".into()
                };
                reasons.push(LinkReason { code: "repo_handoff", prob: p, text: desc });
            }

            // 证据 4：高熵自定义 MCP / Skill / Plugin 共享（至少两个已登录官方账号时生效）
            if a.logged_in && b.logged_in && custom_count > 0 {
                let p = (0.11 * custom_count as f64).min(0.45);
                reasons.push(LinkReason {
                    code: "shared_custom_config",
                    prob: p,
                    text: format!("共用 {} 个自定义 MCP / 插件 / 技能", custom_count),
                });
            }

            // 证据 5：macOS 同机共用原版 Chrome（未启用独立浏览器硬件指纹隔离）
            if cfg!(target_os = "macos")
                && a.logged_in
                && b.logged_in
                && !a.uses_cca_chromium
                && !b.uses_cca_chromium
                && (a.has_chrome_profile || b.has_chrome_profile)
            {
                reasons.push(LinkReason {
                    code: "shared_host_browser",
                    prob: 0.35,
                    text: "都用普通 Chrome 登录，浏览器指纹相同".into(),
                });
            }

            if !reasons.is_empty() {
                let prod_comp: f64 = reasons.iter().map(|r| 1.0 - r.prob.clamp(0.0, 0.99)).product();
                let prob = (1.0 - prod_comp).clamp(0.0, 0.99);
                let pct = (prob * 100.0).round() as i64;
                if pct >= 15 {
                    max_link_by_idx[i] = max_link_by_idx[i].max(pct);
                    max_link_by_idx[j] = max_link_by_idx[j].max(pct);
                    edges.push(LinkEdge {
                        a_key: a.key.clone(),
                        b_key: b.key.clone(),
                        a_name: a.name.clone(),
                        b_name: b.name.clone(),
                        prob,
                        pct,
                        high: pct >= HIGH_LINK_PCT,
                        reasons,
                    });
                }
            }
        }
    }
    edges.sort_by(|x, y| y.pct.cmp(&x.pct).then_with(|| x.a_name.cmp(&y.a_name)));

    // 并查集提取 >= 70% 的高危关联簇
    let clusters = build_high_clusters(&snaps, &edges);
    let in_high_cluster: HashSet<String> = clusters.iter().flatten().cloned().collect();

    // 2. 计算每个官方账号的单账号三维评分 + 封号墓碑防连坐一阶传染
    let fp_threshold = threshold_in(c, tool.name);
    let mut evals: Vec<AccountEval> = Vec::with_capacity(snaps.len());

    for (idx, s) in snaps.iter().enumerate() {
        let mut factors: Vec<RiskFactor> = Vec::new();
        let (mut net_pts, mut beh_pts, mut fb_pts, mut taint_pts) = (0i64, 0i64, 0i64, 0i64);
        let mut hard_conflict = false;

        let sk = slot_key(tool.name, &s.id);
        let suspect = local_doc.dict("suspects").and_then(|d| d.dict(&sk)).map(|sd| {
            (
                sd.str("code").map(|x| x.to_string()).unwrap_or_else(|| "suspect_ban".into()),
                sd.str("detail").map(|x| x.to_string()).unwrap_or_else(|| "官方返回了账号被停用的报错".into()),
                sd.get("at").and_then(|t| t.as_num()).unwrap_or(now),
            )
        });

        let own_tomb = tombs.iter().find(|tb| {
            (!s.acct_h.is_empty() && tb.str("acct_h").as_deref() == Some(s.acct_h.as_str()))
                || (!s.acct_th.is_empty() && tb.str("acct_th").as_deref() == Some(s.acct_th.as_str()))
        });
        let banned = own_tomb.is_some();

        // 硬冲突 A：烧毁出口（落在了 30 天内死过同工具其他账号的节点或出口 IP 上）
        if !banned {
            for tb in &tombs {
                let node_burned = !s.node.is_empty()
                    && tb.list("nodes").is_some_and(|l| l.items().iter().any(|x| x.as_str() == Some(s.node.as_str())));
                let ip_burned = (!s.cur_ip_h.is_empty()
                    && tb.list("ip_hs").is_some_and(|l| l.items().iter().any(|x| x.as_str() == Some(s.cur_ip_h.as_str()))))
                    || (!s.cur_ip_th.is_empty()
                        && tb.list("ip_ths").is_some_and(|l| l.items().iter().any(|x| x.as_str() == Some(s.cur_ip_th.as_str()))));
                if node_burned || ip_burned {
                    let hint = tb.str("hint").map(|x| x.to_string()).unwrap_or_else(|| "其他账号".into());
                    hard_conflict = true;
                    taint_pts += 50;
                    factors.push(RiskFactor {
                        code: "burned_exit",
                        category: "conflict",
                        points: 50,
                        hard: true,
                        title: format!("出口被已封号的「{}」用过", hint),
                        advice: "换一个节点再启动".into(),
                    });
                    break;
                }
            }
        }

        // 硬冲突 B：同工具出口撞车
        if let Some(other_name) = &exit_collision_by_idx[idx] {
            hard_conflict = true;
            net_pts += 30;
            factors.push(RiskFactor {
                code: "exit_collision",
                category: "conflict",
                points: 30,
                hard: true,
                title: format!("和「{}」用了同一个出口", other_name),
                advice: "给每个账号分配不同的节点".into(),
            });
        }

        // 网络与环境层（上限 45）
        if let Some(h) = &s.health {
            if matches!(h.get("applies"), Some(V::Bool(true))) {
                let res = h.str("result").map(|x| x.to_string()).unwrap_or_default();
                let tags: Vec<String> = h.list("tags").map(|l| l.items().iter().map(|x| x.py_str()).collect()).unwrap_or_default();
                if tags.iter().any(|t| t == "有滥用记录" || t == "Tor") {
                    net_pts += 25;
                    factors.push(RiskFactor {
                        code: "abuser_ip",
                        category: "network",
                        points: 25,
                        hard: false,
                        title: format!("出口 IP 信誉差（{}）", tags.join("、")),
                        advice: "换一个更干净的节点，最好是住宅 IP 或独享的静态 IP".into(),
                    });
                } else if res == "low_purity" {
                    net_pts += 18;
                    factors.push(RiskFactor {
                        code: "low_purity",
                        category: "network",
                        points: 18,
                        hard: false,
                        title: "出口 IP 纯净度低".into(),
                        advice: "换一个纯净度更高的节点".into(),
                    });
                } else if tags.iter().any(|t| t == "机房IP" || t == "VPN" || t == "代理") {
                    net_pts += 8;
                    factors.push(RiskFactor {
                        code: "datacenter_ip",
                        category: "network",
                        points: 8,
                        hard: false,
                        title: format!("出口 IP 被识别为 {}", tags.join("、")),
                        advice: "主力账号建议用住宅 IP".into(),
                    });
                }
                if let Some(leak) = h.dict("leak") {
                    let dns_leak = leak.str("dns").as_deref() == Some("leak");
                    let rtc_leak = leak.str("webrtc").as_deref() == Some("leak");
                    if dns_leak || rtc_leak {
                        net_pts += 15;
                        factors.push(RiskFactor {
                            code: "network_leak",
                            category: "network",
                            points: 15,
                            hard: false,
                            title: "DNS 或 WebRTC 可能泄露真实位置".into(),
                            advice: "检查路由器的分流规则，或内置代理的 UDP 设置".into(),
                        });
                    }
                }
            }
        }
        if s.exit_ccs_14d.len() >= 2 {
            let pts = ((s.exit_ccs_14d.len() as i64 - 1) * 12).min(20);
            net_pts += pts;
            factors.push(RiskFactor {
                code: "country_churn",
                category: "network",
                points: pts,
                hard: false,
                title: format!("近 14 天出口换过 {} 个国家或地区", s.exit_ccs_14d.len()),
                advice: "固定用一个地区的节点".into(),
            });
        } else if s.exit_ips_7d.len() >= 4 {
            net_pts += 10;
            factors.push(RiskFactor {
                code: "ip_churn",
                category: "network",
                points: 10,
                hard: false,
                title: format!("近 7 天用过 {} 个出口 IP", s.exit_ips_7d.len()),
                advice: "尽量用静态 IP，别用会自动换 IP 的节点".into(),
            });
        }
        if cfg!(target_os = "macos") && s.logged_in {
            let em = crate::cmd::session::exit_match::state_view(tool, c, &s.key, s.health.as_ref(), s.uses_cca_chromium);
            if em.as_dict().and_then(|d| d.str("state")).as_deref() == Some("mismatch") {
                net_pts += 8;
                factors.push(RiskFactor {
                    code: "exit_tz_mismatch",
                    category: "network",
                    points: 8,
                    hard: false,
                    title: "浏览器或桌面 App 的时区、语言和出口对不上".into(),
                    advice: "打开「时区跟出口」".into(),
                });
            }
            if snaps.len() > 1 && !s.uses_cca_chromium && s.has_chrome_profile {
                net_pts += 6;
                factors.push(RiskFactor {
                    code: "no_isolated_browser",
                    category: "network",
                    points: 6,
                    hard: false,
                    title: "用普通 Chrome 登录，和其他账号的浏览器指纹相同".into(),
                    advice: "改用独立浏览器 CCA-Chromium".into(),
                });
            }
        }
        if let Ok(old_plan) = tool.outdated_login_plan(&s.key) {
            if !old_plan.is_empty() {
                net_pts += 5;
                factors.push(RiskFactor {
                    code: "outdated_plan",
                    category: "network",
                    points: 5,
                    hard: false,
                    title: format!("本机记录的套餐（{}）已过时", old_plan),
                    advice: "重新登录一次就会更新".into(),
                });
            }
        }
        net_pts = net_pts.min(45);

        // 行为与自动化速率层（上限 35）
        if s.runs.len() >= 4 {
            let print_n = s.runs.iter().filter(|r| r.print).count();
            if print_n * 2 > s.runs.len() {
                beh_pts += 12;
                factors.push(RiskFactor {
                    code: "high_print_ratio",
                    category: "behavior",
                    points: 12,
                    hard: false,
                    title: format!("脚本调用偏多（{} 个会话里 {} 个是 -p / exec）", s.runs.len(), print_n),
                    advice: "批量任务建议用 API key，订阅账号大量跑脚本容易触发风控".into(),
                });
            }
        }
        let (active_hours_24h, max_req_hour) = account_hourly_velocity(cost_local.as_ref(), tool, &s.key, &s.email, now);
        if active_hours_24h >= 18 {
            beh_pts += 12;
            factors.push(RiskFactor {
                code: "bot_diurnal_24x7",
                category: "behavior",
                points: 12,
                hard: false,
                title: format!("近 24 小时里有 {} 个小时在用", active_hours_24h),
                advice: "一个账号别全天不停地用，中间留出休息时间".into(),
            });
        }
        if max_req_hour >= 120 {
            beh_pts += 7;
            factors.push(RiskFactor {
                code: "high_hourly_burst",
                category: "behavior",
                points: 7,
                hard: false,
                title: format!("请求太密集（一小时内 {} 次）", max_req_hour),
                advice: "减少同时运行的会话，或调低会话限制".into(),
            });
        }
        if is_quota_exhausted_frequently(&s.key, now) {
            beh_pts += 8;
            factors.push(RiskFactor {
                code: "frequent_exhaustion",
                category: "behavior",
                points: 8,
                hard: false,
                title: "额度用得太满（已用完，或最近多次重置）".into(),
                advice: "额度重置后别马上又用完".into(),
            });
        }
        beh_pts = beh_pts.min(35);

        // 后验信号层（上限 20）
        if s.logged_in {
            let gl = glance(tool, &s.key, fp_threshold);
            if !gl.odd.is_empty() {
                fb_pts += 15;
                factors.push(RiskFactor {
                    code: "suspected_degradation",
                    category: "feedback",
                    points: 15,
                    hard: false,
                    title: format!("模型检测有异常（{}）", gl.odd),
                    advice: "换一个更干净的节点，少用一阵再检测".into(),
                });
            }
        }
        fb_pts = fb_pts.min(20);

        // 一阶污染传导（Taint Propagation）：沿关联图或墓碑保存的邻居边注入 +round(40 * P_link)
        if !banned {
            let mut max_taint = 0i64;
            let mut taint_from = String::new();
            for tb in &tombs {
                let mut p_ban = 0.0f64;
                if let Some(nbs) = tb.list("neighbors") {
                    for nb in nbs.items() {
                        if let Some(nd) = nb.as_dict() {
                            let match_local = !s.acct_h.is_empty() && nd.str("acct_h").as_deref() == Some(s.acct_h.as_str());
                            let match_team = !s.acct_th.is_empty() && nd.str("acct_th").as_deref() == Some(s.acct_th.as_str());
                            if match_local || match_team {
                                p_ban = p_ban.max(nd.get("p").and_then(|x| x.as_num()).unwrap_or(0.0));
                            }
                        }
                    }
                }
                // 若死号仍在当前账号表里，也直接取实时关联边
                for edge in &edges {
                    let other_is_tomb = if edge.a_key == s.key {
                        snaps.iter().find(|x| x.key == edge.b_key)
                    } else if edge.b_key == s.key {
                        snaps.iter().find(|x| x.key == edge.a_key)
                    } else {
                        None
                    };
                    if let Some(os) = other_is_tomb {
                        let hit = (!os.acct_h.is_empty() && tb.str("acct_h").as_deref() == Some(os.acct_h.as_str()))
                            || (!os.acct_th.is_empty() && tb.str("acct_th").as_deref() == Some(os.acct_th.as_str()));
                        if hit {
                            p_ban = p_ban.max(edge.prob);
                        }
                    }
                }
                let age_days = ((now - tb.get("banned_at").and_then(|t| t.as_num()).unwrap_or(now)).max(0.0)) / 86400.0;
                let decay = (1.0 - age_days / 35.0).clamp(0.35, 1.0);
                let pts = (40.0 * p_ban * decay).round() as i64;
                if pts > max_taint {
                    max_taint = pts;
                    taint_from = tb.str("hint").map(|x| x.to_string()).unwrap_or_else(|| "其他账号".into());
                }
            }
            if max_taint >= 6 {
                taint_pts += max_taint;
                factors.push(RiskFactor {
                    code: "taint_propagation",
                    category: "taint",
                    points: max_taint,
                    hard: false,
                    title: format!("和已封号的「{}」关联较深", taint_from),
                    advice: "换一个新节点，改用独立浏览器 CCA-Chromium，最近少用一些".into(),
                });
            }
        }

        if let Some((_, ref detail, _)) = suspect {
            hard_conflict = true;
            factors.insert(
                0,
                RiskFactor {
                    code: "suspect_ban",
                    category: "feedback",
                    points: 85,
                    hard: true,
                    title: format!("疑似封号：{}", detail),
                    advice: "确认被封就标记为已封号，没被封就标记为误报".into(),
                },
            );
        }
        if banned {
            hard_conflict = true;
            factors.insert(
                0,
                RiskFactor {
                    code: "confirmed_banned",
                    category: "taint",
                    points: 100,
                    hard: true,
                    title: "已标记为封号（记录保留 30 天）".into(),
                    advice: "其他账号不要再用它的出口和项目；已经解封就撤销标记".into(),
                },
            );
        }

        let mut score = (net_pts + beh_pts + fb_pts + taint_pts).clamp(0, 100);
        if banned {
            score = 100;
        } else if suspect.is_some() {
            score = score.max(85);
        } else if hard_conflict && settings.intercept {
            score = score.max(75);
        }
        factors.sort_by(|a, b| b.hard.cmp(&a.hard).then_with(|| b.points.cmp(&a.points)));

        let high_cluster = in_high_cluster.contains(&s.key);
        evals.push(AccountEval {
            key: s.key.clone(),
            name: s.name.clone(),
            acct_h: s.acct_h.clone(),
            acct_th: s.acct_th.clone(),
            score,
            level: level_of(score),
            banned,
            suspect,
            hard_conflict,
            high_cluster,
            max_link_pct: max_link_by_idx[idx],
            factors,
        });
    }

    ToolRiskReport { accounts: evals, edges, clusters, tombstones: tombs, custom_entropy_items: custom_count }
}

/// 平时用的那一份（`cca ls`、总览、传给手机的状态）：开着检测的工具照 `evaluate_tool`；关着的（`RiskSettings::watches`，ChatGPT、Gemini
/// 默认就是）只留确认过封禁的账号和落在它用过的出口上的账号（启动前照样硬阻断，得看得到为什么），一座墓碑都没有时什么都不读
pub fn watched_report(tool: &Tool, c: &Dict, now: f64) -> ToolRiskReport {
    if RiskSettings::current_with_cfg(c).watches(tool) {
        return evaluate_tool(tool, c, now);
    }
    if all_active_tombstones(&load_local(), tool.name, now).is_empty() {
        return ToolRiskReport::default();
    }
    only_banned(evaluate_tool(tool, c, now))
}

/// 去掉检测出来的，只留确认过封禁的那一半
fn only_banned(mut rep: ToolRiskReport) -> ToolRiskReport {
    rep.edges.clear();
    rep.clusters.clear();
    rep.custom_entropy_items = 0;
    rep.accounts.retain_mut(|a| {
        a.factors.retain(|f| matches!(f.code, "confirmed_banned" | "burned_exit"));
        a.suspect = None;
        a.high_cluster = false;
        a.max_link_pct = 0;
        a.score = if a.banned { 100 } else { 75 };
        a.level = level_of(a.score);
        !a.factors.is_empty()
    });
    rep
}

/// 生成 `_gui state` 顶层的 `risk` 文档，以及按 `(tool, key)` 索引的账号级 `risk` 字典。`report` 是照哪一份：平时的 `watched_report`，
/// 点名要看的（`cca risk --json`）`evaluate_tool`，关着检测的工具也算
pub fn build_gui_risk(
    c: &Dict,
    enabled_tools: &[&'static str],
    now: f64,
    report: fn(&Tool, &Dict, f64) -> ToolRiskReport,
) -> (Dict, HashMap<(String, String), Dict>) {
    let lsalt = local_salt();
    let local_doc = load_local();
    let muted: HashSet<String> = local_doc
        .list("muted")
        .map(|l| l.items())
        .unwrap_or_default()
        .iter()
        .filter_map(|x| x.as_dict()?.str("repo_h").map(|h| h.to_string()))
        .collect();
    let labels = repo_labels(&lsalt, &muted);
    let by_tool = Dict::new();
    let mut per_acct: HashMap<(String, String), Dict> = HashMap::new();
    let mut high_accounts = 0i64;
    let mut high_clusters = 0i64;
    let mut active_tombs = 0i64;

    for tool in tools() {
        if !enabled_tools.contains(&tool.name) {
            continue;
        }
        let rep = report(tool, c, now);
        high_clusters += rep.clusters.len() as i64;
        active_tombs += rep.tombstones.len() as i64;

        let edges_list = List::new();
        for e in &rep.edges {
            let rs = List::new();
            for r in &e.reasons {
                rs.push(dict! {
                    "code" => r.code,
                    "prob" => (r.prob * 1000.0).round() / 1000.0,
                    "pct" => (r.prob * 100.0).round() as i64,
                    "text" => r.text.as_str(),
                });
            }
            edges_list.push(dict! {
                "a" => e.a_key.as_str(),
                "b" => e.b_key.as_str(),
                "a_name" => e.a_name.as_str(),
                "b_name" => e.b_name.as_str(),
                "pct" => e.pct,
                "high" => e.high,
                "reasons" => rs,
            });
        }
        let clusters_list = List::new();
        for cl in &rep.clusters {
            let names: Vec<V> = cl
                .iter()
                .map(|k| {
                    let nm = rep.accounts.iter().find(|a| &a.key == k).map(|a| a.name.as_str()).unwrap_or(k.as_str());
                    V::from(nm)
                })
                .collect();
            clusters_list.push(dict! {
                "keys" => List::from_vec(cl.iter().map(|k| V::from(k.as_str())).collect()),
                "names" => List::from_vec(names),
            });
        }
        let tombs_list = List::new();
        let own = super::store::own_tomb_ids(&local_doc);
        for tb in &rep.tombstones {
            let b_at = tb.get("banned_at").and_then(|t| t.as_num()).unwrap_or(0.0);
            let expires = b_at + super::store::TOMBSTONE_TTL;
            tombs_list.push(dict! {
                "id" => tb.str("id").map(|s| s.to_string()).unwrap_or_default(),
                "hint" => tb.str("hint").map(|s| s.to_string()).unwrap_or_default(),
                "by" => super::store::marked_by(tb, tb.str("id").is_some_and(|id| own.contains(&*id))),
                "banned_epoch" => b_at,
                "expires_epoch" => expires,
                "nodes" => tb.list("nodes").unwrap_or_default(),
                "exits_count" => tb.list("ip_hs").map_or(0, |l| l.len()).max(tb.list("ip_ths").map_or(0, |l| l.len())) as i64,
                "repos_count" => tb.list("repo_hs").map_or(0, |l| l.len()).max(tb.list("repo_ths").map_or(0, |l| l.len())) as i64,
            });
        }
        let muted_list = List::new();
        if let Some(ml) = local_doc.list("muted") {
            for item in ml.items() {
                if let Some(md) = item.as_dict() {
                    if md.str("tool").as_deref() == Some(tool.name) {
                        let rh = md.str("repo_h").map(|s| s.to_string()).unwrap_or_default();
                        let label = labels.get(&rh).cloned().unwrap_or_else(|| format!("项目 #{}", &rh[..rh.len().min(8)]));
                        muted_list.push(dict! {
                            "repo" => rh,
                            "label" => label,
                            "at_epoch" => md.get("at").and_then(|t| t.as_num()).unwrap_or(0.0),
                        });
                    }
                }
            }
        }

        for ev in &rep.accounts {
            if ev.score >= HIGH_SCORE || ev.banned || ev.suspect.is_some() || ev.high_cluster {
                high_accounts += 1;
            }
            let fs = List::new();
            for f in &ev.factors {
                fs.push(dict! {
                    "code" => f.code,
                    "category" => f.category,
                    "points" => f.points,
                    "hard" => f.hard,
                    "title" => f.title.as_str(),
                    "advice" => f.advice.as_str(),
                });
            }
            // 该账号关联度最高的前 5 个同工具账号
            let peers = List::new();
            for e in rep.edges.iter().filter(|e| e.a_key == ev.key || e.b_key == ev.key).take(5) {
                let (other_k, other_n) = if e.a_key == ev.key { (&e.b_key, &e.b_name) } else { (&e.a_key, &e.a_name) };
                let top_why = e.reasons.first().map(|r| r.text.as_str()).unwrap_or("");
                peers.push(dict! {
                    "key" => other_k.as_str(),
                    "name" => other_n.as_str(),
                    "pct" => e.pct,
                    "high" => e.high,
                    "summary" => top_why,
                });
            }
            let suspect_v = match &ev.suspect {
                Some((code, detail, at)) => {
                    V::Dict(dict! { "code" => code.as_str(), "detail" => detail.as_str(), "at_epoch" => *at })
                }
                None => V::None,
            };
            let adoc = dict! {
                "score" => ev.score,
                "level" => ev.level,
                "banned" => ev.banned,
                "suspect" => suspect_v,
                "hard_conflict" => ev.hard_conflict,
                "high_cluster" => ev.high_cluster,
                "max_link_pct" => ev.max_link_pct,
                "glance" => overview_glance_for(ev),
                "factors" => fs,
                "linked" => peers,
            };
            per_acct.insert((tool.name.to_string(), ev.key.clone()), adoc);
        }

        by_tool.set(
            tool.name,
            dict! {
                "custom_items" => rep.custom_entropy_items as i64,
                "edges" => edges_list,
                "clusters" => clusters_list,
                "tombstones" => tombs_list,
                "muted_repos" => muted_list,
            },
        );
    }

    let summary = dict! {
        "high_accounts" => high_accounts,
        "high_clusters" => high_clusters,
        "active_tombstones" => active_tombs,
        "tools" => by_tool,
    };
    (summary, per_acct)
}

fn repo_handoff_hawkes(a_runs: &[RunItem], b_runs: &[RunItem]) -> (f64, usize) {
    let mut intensity = 0.0f64;
    let mut fast = 0usize;
    for ar in a_runs {
        if ar.repo.is_empty() {
            continue;
        }
        for br in b_runs {
            if ar.repo != br.repo {
                continue;
            }
            // 计算两段会话的时间间隔（重叠时 gap = 0）
            let gap = if ar.end < br.at {
                br.at - ar.end
            } else if br.end < ar.at {
                ar.at - br.end
            } else {
                0.0
            };
            if gap <= 7200.0 {
                intensity += (-gap / 1800.0).exp();
                if gap <= 300.0 {
                    fast += 1;
                }
            }
        }
    }
    (intensity, fast)
}

fn build_high_clusters(snaps: &[AcctSnap], edges: &[LinkEdge]) -> Vec<Vec<String>> {
    let n = snaps.len();
    if n < 2 {
        return Vec::new();
    }
    let idx_of: HashMap<&str, usize> = snaps.iter().enumerate().map(|(i, s)| (s.key.as_str(), i)).collect();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for e in edges.iter().filter(|e| e.high) {
        if let (Some(&ia), Some(&ib)) = (idx_of.get(e.a_key.as_str()), idx_of.get(e.b_key.as_str())) {
            let (ra, rb) = (find(&mut parent, ia), find(&mut parent, ib));
            if ra != rb {
                parent[rb] = ra;
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (i, s) in snaps.iter().enumerate() {
        let r = find(&mut parent, i);
        groups.entry(r).or_default().push(s.key.clone());
    }
    groups.into_values().filter(|g| g.len() >= 2).collect()
}

/// 统计当前工具跨所有账号共享的自定义 MCP / Plugin / Skill / Hook 项数（准标识符信息熵估计）
fn count_shared_customizations(tool: &Tool) -> usize {
    let count_dir = |p: &str| -> usize { listdir(p).unwrap_or_default().into_iter().filter(|n| !n.starts_with('.')).count() };
    match tool.kind {
        Kind::Claude => {
            let mcp = load_quiet(&MASTER_JSON).and_then(|v| v.as_dict()).and_then(|d| d.dict("mcpServers")).map_or(0, |m| m.len());
            let base = path::join(&HOME, ".claude");
            mcp + count_dir(&path::join(&base, "skills"))
                + count_dir(&path::join(&base, "plugins"))
                + count_dir(&path::join(&base, "hooks"))
        }
        Kind::Codex => {
            let base = path::join(&HOME, ".codex");
            let cfg_mcp = read_text(&path::join(&base, "config.toml"))
                .ok()
                .and_then(|t| crate::py::toml::loads_at(&t, 2).ok())
                .and_then(|d| d.dict("mcp_servers"))
                .map_or(0, |m| m.len());
            cfg_mcp + count_dir(&path::join(&base, "skills")) + count_dir(&path::join(&base, "plugins"))
        }
        Kind::Agy => {
            let base = path::join_all(&[&HOME, ".gemini", "antigravity-cli"]);
            let mcp = load_quiet(&path::join_all(&[&base, "config", "mcp_config.json"]))
                .and_then(|v| v.as_dict())
                .and_then(|d| d.dict("mcpServers"))
                .map_or(0, |m| m.len());
            mcp + count_dir(&path::join(&base, "skills")) + count_dir(&path::join(&base, "plugins"))
        }
    }
}

/// 快速检查共享会话目录里是否有单个 `.jsonl` 同时出现了两个当前官方账号的 `session-owner`（Claude Code 未经脱敏的交互式 `/resume` 污染）
fn detect_polluted_account_pairs(tool: &Tool, snaps: &[AcctSnap]) -> HashSet<(usize, usize)> {
    let mut out = HashSet::new();
    if tool.kind != Kind::Claude || snaps.len() < 2 {
        return out;
    }
    let mut uuid_to_idx: HashMap<String, usize> = HashMap::new();
    for (i, s) in snaps.iter().enumerate() {
        let cj = path::join(&cdir(&s.key), ".claude.json");
        if let Some(u) =
            load_quiet(&cj).and_then(|v| v.as_dict()).and_then(|d| d.dict("oauthAccount")).and_then(|o| o.str("accountUuid"))
        {
            if !u.is_empty() {
                uuid_to_idx.insert(u.to_string(), i);
            }
        }
    }
    if uuid_to_idx.len() < 2 {
        return out;
    }
    let proj_root = path::join_all(&[&HOME, ".claude", "projects"]);
    let Ok(pdirs) = listdir(&proj_root) else { return out };
    let mut scanned = 0usize;
    for pd in pdirs {
        if scanned >= 40 {
            break;
        }
        let dir = path::join(&proj_root, &pd);
        for fname in listdir(&dir).unwrap_or_default() {
            if !fname.ends_with(".jsonl") || scanned >= 40 {
                continue;
            }
            let fpath = path::join(&dir, &fname);
            let Ok(meta) = std::fs::metadata(&fpath) else { continue };
            // 只看最近 14 天动过的文件，保持 `_gui state` 毫秒级
            let recent = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .is_some_and(|d| time() - d.as_secs_f64() <= 14.0 * 86400.0);
            if !recent {
                continue;
            }
            scanned += 1;
            let Ok(file) = std::fs::File::open(&fpath) else { continue };
            let mut seen_idxs: Vec<usize> = Vec::new();
            for line in BufReader::new(file).lines().take(400).flatten() {
                if line.starts_with("{\"type\":\"session-owner\"") {
                    if let Ok(V::Dict(d)) = json::loads(&line) {
                        if let Some(u) = d.str("accountUuid") {
                            if let Some(&idx) = uuid_to_idx.get(&*u) {
                                if !seen_idxs.contains(&idx) {
                                    seen_idxs.push(idx);
                                }
                            }
                        }
                    }
                }
            }
            for a in 0..seen_idxs.len() {
                for b in (a + 1)..seen_idxs.len() {
                    let (x, y) = (seen_idxs[a].min(seen_idxs[b]), seen_idxs[a].max(seen_idxs[b]));
                    out.insert((x, y));
                }
            }
        }
    }
    out
}

fn account_hourly_velocity(cost_local: Option<&Dict>, tool: &Tool, key: &str, email: &str, now: f64) -> (usize, i64) {
    let Some(cl) = cost_local else { return (0, 0) };
    let Some(who) = cl.dict("who") else { return (0, 0) };
    let Some(acc) = cl.dict("acc") else { return (0, 0) };
    let target_email = if email.is_empty() { parse_key(key).1.to_lowercase() } else { email.to_string() };
    if target_email.is_empty() {
        return (0, 0);
    }
    let prefix = format!("{}:", tool.name);
    let cut_24h = (now - 86400.0).floor() as i64;
    let cut_7d = (now - 7.0 * 86400.0).floor() as i64;
    let mut active_hours = HashSet::new();
    let mut max_req = 0i64;
    for (ident, em_v) in who.items() {
        if !ident.starts_with(&prefix) {
            continue;
        }
        if em_v.as_str().is_some_and(|e| e.eq_ignore_ascii_case(&target_email)) {
            if let Some(hours) = acc.dict(&ident).and_then(|d| d.dict("h")) {
                for (hr_str, arr_v) in hours.items() {
                    let Ok(hr_ts) = hr_str.parse::<i64>() else { continue };
                    let reqs = arr_v.as_list().and_then(|l| l.get(1)).and_then(|v| v.as_int()).unwrap_or(0);
                    if reqs > 0 && hr_ts >= cut_24h {
                        active_hours.insert(hr_ts);
                    }
                    if hr_ts >= cut_7d && reqs > max_req {
                        max_req = reqs;
                    }
                }
            }
        }
    }
    (active_hours.len(), max_req)
}

fn is_quota_exhausted_frequently(key: &str, now: f64) -> bool {
    let upath = path::join(&adir(key), "usage.json");
    if let Some(u) = load_quiet(&upath).and_then(|v| v.as_dict()).and_then(|d| d.dict("utilization")) {
        for slot in ["five_hour", "seven_day"] {
            if let Some(w) = u.dict(slot) {
                let pct = w.get("utilization").and_then(|x| x.as_num()).unwrap_or(0.0);
                let resets = w.get("resets_epoch").and_then(|x| x.as_num()).unwrap_or(0.0);
                if pct.round() >= 100.0 && (resets <= 0.0 || resets > now) {
                    return true;
                }
            }
        }
    }
    let wpath = path::join(&adir(key), "usage-weeks.json");
    if let Some(weeks) = load_quiet(&wpath).and_then(|v| v.as_dict()).and_then(|d| d.list("weeks")) {
        let recent_resets: i64 = weeks.items().iter().rev().take(4).filter_map(|w| w.as_dict()?.get("resets")?.as_int()).sum();
        if recent_resets >= 2 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noisy_or_and_hawkes_behave_monotonically() {
        let r1 = vec![RunItem { at: 1000.0, end: 1200.0, repo: "r1".into(), print: false }];
        let r2_fast = vec![RunItem { at: 1230.0, end: 1500.0, repo: "r1".into(), print: false }];
        let r2_far = vec![RunItem { at: 5000.0, end: 5200.0, repo: "r1".into(), print: false }];
        let (h_fast, f_fast) = repo_handoff_hawkes(&r1, &r2_fast);
        let (h_far, f_far) = repo_handoff_hawkes(&r1, &r2_far);
        assert!(h_fast > h_far);
        assert_eq!(f_fast, 1);
        assert_eq!(f_far, 0);
    }
}
