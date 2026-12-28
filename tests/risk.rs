//! 账号风控评估、同工具多账号关联图谱、30 天封号墓碑与一阶防连坐传导、启动前 6 级交互拦截及 Team 双通道端到端加密同步（docs/dev/risk.md）：
//! 1. 单账号三层评分、Noisy-OR 关联边与并查集高危簇、跨工具域严格隔离、`is_api` 豁免、`CCA_RO=1` 零写盘保证、低中风险 `cca ls` 零字节变化与高风险压制 `use_first`；
//! 2. 封号墓碑（`cca risk banned`）脱敏落盘、`cca rm` 删死号后仍强拦烧毁出口（没开启动前检查、带 `once` 授权也硬阻断）、死号仓库隔离期剥离续接参数、关联存活号一阶传染加分及 `unban` 撤销；
//! 3. 启动前同仓切号接力冷却、「这个项目以后不再问」（`mute` / `cca risk unmute`），以及 Claude / Codex / Antigravity 三工具跨号会话污染拦截与自动脱敏改写；
//! 4. 三工具结构化封禁报错自动识别（正常对话讨论报错名零误报，仅结构化 API/RPC 错误标为「疑似封禁」）；
//! 5. 默认只查 Claude、只打分：启动前不问，要自己打开（`cca risk set intercept on`）；ChatGPT、Gemini 的账号也要自己打开（`cca risk set
//!    codex on`），关着的只留确认过封禁以后的硬阻断；
//! 6. Team 服务器双通道端到端加密同步（`/v1/report` + `/v1/view` 的 256B `beacon` 与 `/v1/ledger` 的 1024B 轨迹槽 + 墓碑共享槽，服务端零明文）及跨设备并发 / 跨国跳变检测；
//!    设备、账号多的 Team 一次回不完的，同一轮里接着要；
//! 7. 手机远程启动（`LAUNCH` -> `risk_confirm` / `risk_blocked` -> 带 `"g"` 重试放行）与远程管理（`MANAGE` `risk_set` / `risk_unmute` / `risk_ban` / `risk_unban`）；
//! 8. Claude 墓碑（`cca risk cemetery`、`gui-state` 的 `cemetery`、放给手机的那一份）：哪些算已封号、哪些只是移出删除了，用了多久、花了多少；
//!    移出、删除以后补标记的（命令行、手机上、经 Team 传到别的设备）只算进这里的统计，不拦别的账号；人标的套餐、来源（`cca risk mark`、
//!    手机的 `risk_mark`、经 Team 传；在几个 Team 里的只传给给这个账号的那一个），和照它们分开的统计、存活率的曲线；
//! 9. 触发 SafeGuard 以后的提醒：启动前、列表、报告（怎么数在 tests/cost_view.rs 的 `safeguard_counts`，几台设备合计在 tests/presence.rs 的
//!    `cost_sync_safeguard`，手机上的在 tests/kit/phone.rs 的 `accounts_reach_the_phone`）。

use kit::fleet::{self, CliSession, Device, Server, Team};
use kit::fsx::{self, wait_for};
use kit::harness::{Ctx, Module, Need};
use kit::json::{self, Style, Value};
use kit::relay::{self, parsed, secs, Base, Popen, SpecPeer};
use kit::{case, crypto, obj, pki, safeguard, spec};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

pub const MODULE: Module = Module {
    name: "risk",
    src: include_str!("risk.rs"),
    default: true,
    tests: &[
        case!(scoring_linkage_and_ls_silence),
        case!(only_claude_watched_by_default),
        case!(tombstones_burned_exit_dead_repo_and_taint),
        case!(preflight_handoff_mute_and_session_pollution_3_tools),
        case!(state_keeps_out_of_guarded_folders).needs(GUARDED),
        case!(structured_ban_detection_no_false_positives),
        case!(headless_helpers_skip_soft_asks_but_keep_hard_blocks),
        case!(safeguard_reminders),
        case!(team_dual_channel_e2e_sync_and_cross_device).needs(PS),
        case!(marks_go_to_the_team_that_gives_the_account),
        case!(a_big_team_arrives_in_one_round),
        case!(remote_launch_and_manage_risk_flow),
        case!(claude_cemetery_cli_app_and_phone),
        case!(late_marks_count_but_never_block),
        case!(plan_and_source_marks_split_the_cemetery),
    ],
};

/// 命令行会话摆在假的 ps 的进程表里（fleet::session）：辅助程序在 macOS 上问 ps，Linux 上读 /proc，看不到这个用例摆的会话
const PS: &[Need] = &[Need::MacOs];

/// 打开桌面、文稿这些地方会先弹「想访问…」，只有 macOS 这样，也只在那里绕开
const GUARDED: &[Need] = &[Need::MacOs];

const FAR: &str = "2099-01-01T00:00:00Z";

fn enable_risk(dev: &mut Device) {
    dev.env.remove("CCA_RISK");
}

/// 启动前的检查默认关着：测启动前问什么的，先在设置里打开
fn enable_checks(dev: &mut Device) {
    enable_risk(dev);
    dev.ok(&["risk", "set", "intercept", "on"]);
}

fn write_json(path: impl AsRef<Path>, data: &Value) {
    fsx::write(path.as_ref(), json::dumps(data, &Style::default().unicode()));
}

/// 改一改一份 JSON（最外层是对象）再写回去
fn edit_json(path: impl AsRef<Path>, edit: impl FnOnce(&mut json::Obj)) {
    let mut doc = fsx::read_json(path.as_ref());
    edit(doc.as_obj_mut().expect("最外层是对象"));
    write_json(path, &doc);
}

fn tool_acct(dev: &Device, tool: &str, key: &str) -> std::path::PathBuf {
    let email = kit::sandbox::email_of(key);
    let id = if email.is_empty() { key.to_string() } else { kit::sandbox::ident(email) };
    match tool {
        "codex" => dev.cca.join("codex/accounts").join(id),
        "agy" => dev.cca.join("agy/accounts").join(id),
        _ => dev.cca.join("accounts").join(id),
    }
}

fn write_health(dev: &Device, key: &str, node: &str, ip: &str, cc: &str, tz: &str) {
    write_health_for(dev, "claude", key, node, ip, cc, tz);
}

fn write_health_for(dev: &Device, tool: &str, key: &str, node: &str, ip: &str, cc: &str, tz: &str) {
    let ad = tool_acct(dev, tool, key);
    std::fs::create_dir_all(&ad).unwrap();
    let now = fleet::now();
    let doc = obj! {
        "checked_at" => now,
        "node" => node,
        "ip" => ip,
        "country" => cc,
        "timezone" => tz,
        "org" => "AS15169 Clean Residential Fiber",
        "risk" => obj! {
            "countryCode" => cc,
            "timezone" => tz,
            "isHosting" => false,
            "isProxy" => false,
            "isVpn" => false,
            "isTor" => false,
            "abuseScore" => 0,
        },
    };
    write_json(ad.join("health.json"), &doc);
}

fn eval_sh_var(sh_out: &str, name: &str) -> String {
    let prefix = format!("{name}=");
    for line in sh_out.lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            let s = rest.trim();
            if s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2 {
                return s[1..s.len() - 1].replace("'\\''", "'");
            }
            return s.to_string();
        }
    }
    String::new()
}

fn codex_id_token(email: &str, uid: &str) -> String {
    let claims = obj! {
        "email" => email,
        "https://api.openai.com/auth" => obj! {
            "chatgpt_plan_type" => "pro",
            "chatgpt_user_id" => uid,
            "chatgpt_account_id" => format!("acct-{uid}"),
        },
    };
    format!("e30.{}.sig", crypto::b64url_nopad(json::dumps(&claims, &Style::default()).as_bytes()))
}

fn claude_slug(path: &Path) -> String {
    path.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect()
}

/// 三层评分、Noisy-OR 关联簇、跨工具域严格隔离、`is_api` 豁免、`CCA_RO=1` 零写盘保证、低中风险 `cca ls` 零字节变化与高风险压制 `use_first`
fn scoring_linkage_and_ls_silence(t: &mut Ctx) {
    let d = t.tmp("cca-risk-score-");
    let alice = "主力(alice@example.com)";
    let bob = "副号(bob@example.com)";
    let api_key = "third_party";
    let mut dev = Device::new(
        &d.join("box"),
        "box",
        &obj! {
            alice => "US-A",
            bob => "JP-B",
            api_key => obj! { "base_url" => "https://api.example.com/anthropic" },
        },
    );
    enable_risk(&mut dev);
    dev.login_as(Some("uuid-alice"), alice);
    dev.login_as(Some("uuid-bob"), bob);
    write_health(&dev, alice, "US-A", "198.51.100.10", "US", "America/Los_Angeles");
    write_health(&dev, bob, "JP-B", "203.0.113.20", "JP", "Asia/Tokyo");

    // 另配 Codex 与 Antigravity 官方账号，即使同样使用节点 US-A，也不得与 Claude 的 alice 产生跨厂商关联边
    write_json(dev.cca.join("codex.json"), &obj! { "Codex号(c1@example.com)" => "US-A" });
    write_json(dev.cca.join("agy.json"), &obj! { "Gemini号(g1@example.com)" => "US-A" });
    write_health_for(&dev, "codex", "Codex号(c1@example.com)", "US-A", "198.51.100.10", "US", "America/Los_Angeles");
    write_health_for(&dev, "agy", "Gemini号(g1@example.com)", "US-A", "198.51.100.10", "US", "America/Los_Angeles");

    // 1. CCA_RO=1 只读保证：~/.cca/risk 尚不存在时运行 gui-state，绝不创建 risk 目录或盐文件，且正常算出风控快照
    assert!(!dev.cca.join("risk").exists());
    let ro_state = parsed(&dev.ok_with(&["gui-state"], "", &[("CCA_RO", "1")]));
    assert!(!dev.cca.join("risk").exists(), "CCA_RO=1 下绝不能写盘创建 ~/.cca/risk");
    assert_eq!(ro_state["risk"]["high_accounts"].i64(), 0, "{ro_state}");

    // 2. 低/中风险静默原则：各自独立干净节点时，开启风控的 `rows` 与 CCA_RISK=off 逐字节一致
    let rows_on = dev.ok(&["rows"]);
    let rows_off = dev.ok_with(&["rows"], "", &[("CCA_RISK", "off")]);
    assert_eq!(rows_on, rows_off, "低/中风险账号在 cca ls (rows) 中必须零字节差异");

    // 3. `is_api` 豁免与跨工具域隔离校验
    let rjson = parsed(&dev.ok(&["risk", "--all", "--json"]));
    let claude_tool = rjson["tools"].list().iter().find(|x| x["id"].str() == "claude").expect("claude");
    assert_eq!(claude_tool["accounts"].list().len(), 2, "第三方 API 账号不进官方风控表：{claude_tool}");
    assert!(claude_tool["edges"].list().is_empty(), "独立出口且跨工具同节点不得建边：{claude_tool}");
    for other_id in ["codex", "agy"] {
        let ot = rjson["tools"].list().iter().find(|x| x["id"].str() == other_id).expect(other_id);
        assert_eq!(ot["accounts"].list().len(), 1);
        assert!(ot["edges"].list().is_empty(), "{other_id} 与 claude 严格域隔离：{ot}");
    }

    // 给 alice 写一份临近周结算且有余量的 usage.json：低风险时 use_first 为对象（非 null）
    let reset_ts = {
        let secs = (fleet::now() as i64) + 2 * 3600;
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        unsafe { libc::gmtime_r(&secs, &mut tm) };
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    };
    write_json(
        dev.acct(alice).join("usage.json"),
        &obj! {
            "fetchedAtMs" => (fleet::now() * 1000.0) as i64,
            "accountUuid" => "uuid-alice",
            "utilization" => obj! {
                "five_hour" => obj! { "utilization" => 10, "resets_at" => FAR },
                "seven_day" => obj! { "utilization" => 35, "resets_at" => reset_ts.as_str() },
            },
        },
    );
    let st_low = parsed(&dev.ok_with(&["gui-state"], "", &[("CCA_RO", "1")]));
    let claude_accts_low = &st_low["tools"].list().iter().find(|t| t["id"].str() == "claude").unwrap()["accounts"];
    let api_row = claude_accts_low.list().iter().find(|a| a["key"].str() == api_key).unwrap();
    assert!(api_row["risk"].is_null(), "第三方 API 账号 risk 字段为 null：{api_row}");
    let alice_low = claude_accts_low.list().iter().find(|a| a["key"].str() == alice).unwrap();
    assert!(alice_low["usage"]["use_first"].as_obj().is_some(), "低风险时正常推荐优先使用：{alice_low}");
    assert_eq!(alice_low["risk"]["glance"].str(), "");

    // 4. 让 bob 也落到 US-A / 198.51.100.10（同工具出口撞车）：触发 >=70% 高危关联簇 + 硬冲突高风险（>=75 分）+ 压制 use_first + rows 显示警示
    write_json(
        dev.cca.join("accounts.json"),
        &obj! {
            alice => "US-A",
            bob => "US-A",
            api_key => obj! { "base_url" => "https://api.example.com/anthropic" },
        },
    );
    write_health(&dev, bob, "US-A", "198.51.100.10", "US", "America/Los_Angeles");

    let rjson_high = parsed(&dev.ok(&["risk", "--json"]));
    assert_eq!(rjson_high["high_accounts"].i64(), 2, "{rjson_high}");
    assert_eq!(rjson_high["high_clusters"].i64(), 1, "{rjson_high}");
    let ct = &rjson_high["tools"].list()[0];
    assert_eq!(ct["edges"].list().len(), 1);
    assert!(ct["edges"].list()[0]["pct"].i64() >= 70 && ct["edges"].list()[0]["high"].as_bool() == Some(true), "{ct}");
    // 启动前不查（默认），风险照样统计：硬冲突的至少 75 分
    for a in ct["accounts"].list() {
        assert!(a["score"].i64() >= 75 && a["level"].str() == "high", "{a}");
        assert_eq!(a["hard_conflict"].as_bool(), Some(true));
        assert_eq!(a["high_cluster"].as_bool(), Some(true));
        assert!(a["glance"].str().starts_with("封号风险高（"), "{a}");
        // 建议是一句话，不带命令：App、手机照着显示，那里有按钮
        for f in a["factors"].list() {
            assert!(!f["advice"].str().is_empty() && !f["advice"].str().contains("cca"), "{f}");
        }
    }
    // 终端里的 cca risk 在建议后面写上用哪条命令
    let said = dev.ok(&["risk"]);
    assert!(said.contains("和「主力」用了同一个出口。给每个账号分配不同的节点（cca edit）\n"), "{said}");

    let rows_high = dev.ok(&["rows", "140"]);
    assert!(rows_high.contains("封号风险高（"), "高风险账号在 cca ls 中显示尾注：{rows_high}");
    let st_high = parsed(&dev.ok_with(&["gui-state"], "", &[("CCA_RO", "1")]));
    let claude_accts_high = &st_high["tools"].list().iter().find(|t| t["id"].str() == "claude").unwrap()["accounts"];
    let alice_high = claude_accts_high.list().iter().find(|a| a["key"].str() == alice).unwrap().clone();
    assert!(alice_high["usage"]["use_first"].is_null(), "高风险账号不再推荐优先使用：{alice_high}");
}

/// 默认只查 Claude（维护者 2026-12-25 要的）、只打分不问（2026-12-26 要的）：两个账号撞在同一个节点上，启动前哪种工具的都不问，Claude 的在
/// 列表、状态里照样标；ChatGPT、Gemini 的不标，也不认疑似封禁。打开启动前的检查以后只问查着的工具。确认过封禁的账号和它用过的出口一直
/// 挡着、看得到为什么。`cca risk set codex on` 打开以后和 Claude 一样，三种工具各开各的
fn only_claude_watched_by_default(t: &mut Ctx) {
    let d = t.tmp("cca-risk-watch-");
    let [c1, c2] = ["主力(alice@example.com)", "副号(bob@example.com)"];
    let [x1, x2, x3] = ["C甲(ca@example.com)", "C乙(cb@example.com)", "C丙(cc@example.com)"];
    let [g1, g2] = ["G甲(ga@example.com)", "G乙(gb@example.com)"];
    let mut dev = Device::new(&d.join("box"), "box", &obj! { c1 => "US-A", c2 => "US-A" });
    enable_risk(&mut dev);
    write_json(dev.cca.join("codex.json"), &obj! { x1 => "US-A", x2 => "US-A", x3 => "JP-B" });
    write_json(dev.cca.join("agy.json"), &obj! { g1 => "US-A", g2 => "US-A" });
    for (tool, key) in [("claude", c1), ("claude", c2), ("codex", x1), ("codex", x2), ("agy", g1), ("agy", g2)] {
        write_health_for(&dev, tool, key, "US-A", "198.51.100.10", "US", "America/Los_Angeles");
    }
    write_health_for(&dev, "codex", x3, "JP-B", "203.0.113.20", "JP", "Asia/Tokyo");
    // 都登录着：没登录的账号，列表里只说登录的事
    for key in [c1, c2] {
        dev.login_as(Some(key), key);
    }
    for key in [x1, x2, x3] {
        let token = codex_id_token(kit::sandbox::email_of(key), key);
        write_json(tool_acct(&dev, "codex", key).join("codex/auth.json"), &obj! { "tokens" => obj! { "id_token" => token } });
    }
    for key in [g1, g2] {
        let at = tool_acct(&dev, "agy", key).join("gemini/antigravity-cli/antigravity-oauth-token");
        write_json(at, &obj! { "id_token_email" => kit::sandbox::email_of(key) });
    }

    let run = |tool: &str, argv: &[&str]| dev.ok_with(argv, "", &[("CCA_TOOL", tool)]);
    let start = |tool: &str, key: &str| {
        let out = run(tool, &["risk-preflight", "cli", key, "", "", "", "", "--", "--model", "x"]);
        assert!(out.contains("RK_WARNS=()") && out.contains("RK_ARGS=(--model x)"), "{out}");
        (eval_sh_var(&out, "RK_STATE"), eval_sh_var(&out, "RK_CODE"))
    };
    let said = |state: &str, code: &str| (state.to_string(), code.to_string());
    let [fine, asks] = [said("ok", ""), said("ask", "risk_exit_collision")];
    let state = || parsed(&dev.ok_with(&["gui-state"], "", &[("CCA_RO", "1")]));
    // 状态里这种工具的账号：谁有 risk、多少分、有哪些因子
    let marked = |st: &Value, tool: &str| -> Vec<(String, i64, Vec<String>)> {
        let tools = st["tools"].list();
        let accounts = tools.iter().find(|x| x["id"].str() == tool).expect(tool)["accounts"].list();
        let risky = accounts.iter().filter(|a| !a["risk"].is_null());
        risky
            .map(|a| {
                let codes = a["risk"]["factors"].list().iter().map(|f| f["code"].str().to_string()).collect();
                (a["key"].str().to_string(), a["risk"]["score"].i64(), codes)
            })
            .collect()
    };
    let plain = |tool: &str| {
        let off = dev.ok_with(&["rows", "140"], "", &[("CCA_TOOL", tool), ("CCA_RISK", "off")]);
        run(tool, &["rows", "140"]) == off
    };

    // 1. 什么都没设：启动前都不问，也不去问 Team 的服务器别的设备在不在用；Claude 的照样统计、照样标，ChatGPT、Gemini 的不标
    let starts = || [start("claude", c1), start("codex", x1), start("agy", g1)];
    let view = d.join("view.json");
    let fetches = |tool: &str, key: &str| {
        let _ = std::fs::remove_file(&view);
        run(tool, &["risk-view-fetch", key, view.to_str().unwrap()]);
        view.exists()
    };
    assert_eq!(starts(), [fine.clone(), fine.clone(), fine.clone()]);
    assert!(!fetches("claude", c1) && !fetches("codex", x1));
    let st = state();
    let item = &st["config"]["risk"]["intercept"];
    assert_eq!((item["value"].as_bool(), item["default"].as_bool()), (Some(false), Some(false)), "{item}");
    for (tool, on) in [("claude", true), ("codex", false), ("agy", false)] {
        let item = &st["config"]["risk"][tool];
        assert_eq!((item["value"].as_bool(), item["default"].as_bool()), (Some(on), Some(on)), "{tool}：{item}");
        assert_eq!(marked(&st, tool).len(), if on { 2 } else { 0 }, "{tool}");
        assert_eq!(plain(tool), !on, "{tool} 的列表");
    }
    assert_eq!((st["risk"]["high_accounts"].i64(), st["risk"]["high_clusters"].i64()), (2, 1), "{}", st["risk"]);
    let scored = marked(&st, "claude");
    assert!(run("claude", &["risk"]).starts_with("启动前检查风险：关（运行 cca risk set intercept on 打开"));

    // 打开启动前的检查：只问查着的 Claude，分数和关着的时候一样
    let set = |argv: &[&str]| dev.ok(&[&["risk", "set"], argv].concat());
    let conf = || dev.config().get("risk").cloned();
    assert_eq!(set(&["intercept", "on"]), "启动前会检查风险，发现问题先问你\n");
    assert_eq!(conf(), Some(obj! { "intercept" => true }));
    assert_eq!(starts(), [asks.clone(), fine.clone(), fine.clone()]);
    assert!(fetches("claude", c1) && !fetches("codex", x1));
    assert_eq!(marked(&state(), "claude"), scored);
    assert!(run("claude", &["risk"]).starts_with("启动前检查风险：开 · 同一项目换账号间隔：5 分钟 · "));

    // 封禁的报错也不认；点名看的照样现算，说一句平时没开
    let logs = tool_acct(&dev, "codex", x1).join("codex/sessions/2026/12/24");
    std::fs::create_dir_all(&logs).unwrap();
    fsx::write(
        logs.join("rollout-1.jsonl"),
        "{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\",\"error\":{\"codex_error_info\":\"account_deactivated\",\"message\":\"Your OpenAI account has been deactivated\"}}}\n",
    );
    let quiet = dev.run_with(&["risk-record", "end", x1], "", &[("CCA_TOOL", "codex")]);
    assert_eq!((quiet.code, quiet.err.as_str()), (0, ""), "{quiet:?}");
    let shown = run("codex", &["risk"]);
    assert!(shown.contains("平时没开检测") && shown.contains("cca risk set codex on") && shown.contains("高风险"), "{shown}");
    assert!(!run("claude", &["risk"]).contains("平时没开检测"));
    let all = parsed(&run("codex", &["risk", "--json"]));
    assert_eq!(all["high_accounts"].i64(), 2, "{all}");

    // 2. 确认过封禁的：账号自己、它用过的出口照样挡着，状态里只有这两个账号有 risk、只说这一件事；别的 ChatGPT 账号、别的工具不受影响
    run("codex", &["risk", "banned", "C甲"]);
    let blocked = [start("codex", x1), start("codex", x2), start("codex", x3), start("agy", g1)];
    assert_eq!(
        blocked,
        [said("hard_block", "risk_account_banned"), said("hard_block", "risk_burned_exit"), fine.clone(), fine.clone()]
    );
    let st = state();
    let only = |key: &str, score: i64, code: &str| (key.to_string(), score, vec![code.to_string()]);
    assert_eq!(marked(&st, "codex"), [only(x1, 100, "confirmed_banned"), only(x2, 75, "burned_exit")]);
    let of = &st["risk"]["tools"]["codex"];
    assert_eq!((of["tombstones"].list().len(), of["edges"].list().len(), of["clusters"].list().len()), (1, 0, 0), "{of}");
    assert!(!plain("codex") && plain("agy"));
    run("codex", &["risk", "unban", "C甲"]);
    assert_eq!((start("codex", x1), marked(&state(), "codex")), (fine.clone(), vec![]));

    // 3. 打开、关掉：和默认一样的不写进 config.json
    assert_eq!(set(&["codex", "on"]), "ChatGPT 账号的风控检测已打开：显示风险评分，启动前先检查\n");
    assert_eq!(conf(), Some(obj! { "intercept" => true, "codex" => true }));
    assert_eq!([start("codex", x1), start("agy", g1)], [asks.clone(), fine.clone()]);
    let st = state();
    assert_eq!((marked(&st, "codex").len(), marked(&st, "agy").len()), (3, 0));
    assert_eq!(st["risk"]["high_accounts"].i64(), 4, "{}", st["risk"]);
    let caught = dev.run_with(&["risk-record", "end", x1], "", &[("CCA_TOOL", "codex")]);
    assert!(caught.code == 0 && caught.err.contains("疑似封号"), "{caught:?}");
    run("codex", &["risk", "unban", "C甲"]);
    set(&["codex", "off"]);
    assert_eq!(conf(), Some(obj! { "intercept" => true }));
    assert!(set(&["claude", "off"]).starts_with("Claude 账号的风控检测已关闭"));
    assert_eq!((start("claude", c1), conf()), (fine.clone(), Some(obj! { "intercept" => true, "claude" => false })));
    let shown = set(&[]);
    assert!(
        shown.contains("检测 Claude 账号（claude）：off（默认 on）") && shown.contains("（intercept）：on（默认 off"),
        "{shown}"
    );
    set(&["claude", "on"]);
    assert_eq!((start("claude", c1), conf()), (asks, Some(obj! { "intercept" => true })));
    assert_eq!(set(&["default"]), "账号风控的设置已恢复默认（只检测 Claude 账号，启动前不检查）\n");
    assert_eq!((start("claude", c1), conf(), marked(&state(), "claude")), (fine.clone(), None, scored));
    set(&["intercept", "on"]);
    set(&["intercept", "off"]);
    assert_eq!(conf(), None, "关着是默认的，不写");
    // 项、值写错：说怎么写，什么都不改
    for argv in [&["vim", "on"][..], &["codex", "maybe"], &["codex"], &["codex", "on", "x"]] {
        let r = dev.run(&[&["risk", "set"], argv].concat());
        assert!(r.code == 1 && r.err.contains("用法：cca risk set [claude|codex|agy on|off]"), "{argv:?}：{r:?}");
    }
    assert_eq!(conf(), None);
}

/// 30 天脱敏封号墓碑、`cca rm` 后烧毁出口硬阻断（没开启动前检查也硬拦）、死号仓库隔离期剥离续接参数、一阶污染传染加分及 `unban` 撤销
fn tombstones_burned_exit_dead_repo_and_taint(t: &mut Ctx) {
    let d = t.tmp("cca-risk-tomb-");
    let alice = "死号(alice@example.com)";
    let bob = "存活号(bob@example.com)";
    let mut dev = Device::new(&d.join("box"), "box", &obj! { alice => "US-DEAD", bob => "JP-CLEAN" });
    enable_risk(&mut dev);
    dev.login_as(Some("uuid-alice"), alice);
    dev.login_as(Some("uuid-bob"), bob);
    write_health(&dev, alice, "US-DEAD", "198.51.100.44", "US", "America/Los_Angeles");
    write_health(&dev, bob, "JP-CLEAN", "203.0.113.55", "JP", "Asia/Tokyo");
    write_json(dev.cca.join("codex.json"), &obj! { "Codex号(cx@example.com)" => "US-DEAD" });

    // 建一个带 git origin 的工作仓库：alice 与 bob 先后在此仓库运行，形成同仓库接力关联边并记下 alice 的活跃仓库
    let repo = d.join("secret-project");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    fsx::write(repo.join(".git/config"), "[remote \"origin\"]\n\turl = git@github.com:private-org/ultra-secret-repo.git\n");
    let run_in_repo = |dev: &Device, argv: &[&str], env: &[(&str, &str)]| -> String {
        let mut cmd = dev.cmd(argv);
        cmd.cwd(&repo).envs(env.iter().copied());
        let r = kit::sandbox::ran(&mut cmd);
        assert_eq!(r.code, 0, "{argv:?} failed: {}{}", r.out, r.err);
        r.out
    };
    run_in_repo(&dev, &["risk-record", "start", alice], &[]);
    run_in_repo(&dev, &["risk-record", "end", alice], &[]);
    run_in_repo(&dev, &["risk-record", "start", bob], &[]);
    run_in_repo(&dev, &["risk-record", "end", bob], &[]);

    // 1. 标记 alice 封号：校验 local.json 权限 0600 且零明文（无邮箱、无真实 IP、无仓库 URL 或路径）
    let ban_out = dev.ok(&["risk", "banned", "死号"]);
    assert!(ban_out.starts_with("已把「死号」标记为封号，记录 #") && ban_out.contains("保留 30 天"), "{ban_out}");
    let local_path = dev.cca.join("risk").join("local.json");
    let mode = std::fs::metadata(&local_path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "local.json 必须是 0600");
    let raw_local = fsx::read_text(&local_path);
    for secret in ["alice@example.com", "bob@example.com", "198.51.100.44", "203.0.113.55", "ultra-secret-repo", "secret-project"] {
        assert!(!raw_local.contains(secret), "风控状态文件泄露明文 {secret}：{raw_local}");
    }

    // 死号自身启动直接硬阻断（risk_account_banned）
    let pf_self = run_in_repo(&dev, &["risk-preflight", "cli", alice, "", "", "", "", "--"], &[]);
    assert_eq!(eval_sh_var(&pf_self, "RK_STATE"), "hard_block", "{pf_self}");
    assert_eq!(eval_sh_var(&pf_self, "RK_CODE"), "risk_account_banned", "{pf_self}");
    // 建议后面的命令只在终端里带着；App 起的（设了 CCA_EVENTS）不带，那里有按钮
    assert_eq!(eval_sh_var(&pf_self, "RK_HOW"), "已经解封的话，先撤销标记（cca risk unban 死号）", "{pf_self}");
    let events = d.join("app.events");
    let app = [("CCA_EVENTS", events.to_str().unwrap())];
    let pf_app = run_in_repo(&dev, &["risk-preflight", "cli", alice, "", "", "", "", "--"], &app);
    assert_eq!(eval_sh_var(&pf_app, "RK_HOW"), "已经解封的话，先撤销标记", "{pf_app}");

    // 2. 执行 `rm` 从账号表删掉死号 alice，再新加一个落到同一烧毁节点 US-DEAD 的新账号 newbie
    let newbie = "新号(newbie@example.com)";
    write_json(dev.cca.join("accounts.json"), &obj! { bob => "JP-CLEAN", newbie => "US-DEAD" });
    write_health(&dev, newbie, "US-DEAD", "198.51.100.99", "US", "America/Los_Angeles");

    // 关联邻居 bob 在删号后仍收到一阶墓碑传染加分（ban_neighbor_taint）
    let rjson = parsed(&dev.ok(&["risk", "--json"]));
    assert_eq!(rjson["active_tombstones"].i64(), 1, "{rjson}");
    let tombs = rjson["tools"].list()[0]["tombstones"].list();
    let tomb_id = tombs[0]["id"].str().to_string();
    let bob_ev = rjson["tools"].list()[0]["accounts"].list().iter().find(|a| a["key"].str() == bob).unwrap();
    assert!(
        bob_ev["factors"].list().iter().any(|f| f["code"].str() == "taint_propagation" && f["points"].i64() > 0),
        "删掉死号后关联存活号仍须保留一阶污染传染分：{bob_ev}"
    );

    // 3. 烧毁出口强拦：新号落在 US-DEAD（或落到死号曾用 IP 198.51.100.44）直接 hard_block，没开启动前的检查（默认）也绝不放行！
    let pf_burned = dev.ok(&["risk-preflight", "cli", newbie, "", "", "", "risk_conflict:anything", "--"]);
    assert_eq!(eval_sh_var(&pf_burned, "RK_STATE"), "hard_block", "没开启动前检查时烧毁出口仍须硬阻断：{pf_burned}");
    assert_eq!(eval_sh_var(&pf_burned, "RK_CODE"), "risk_burned_exit", "{pf_burned}");
    assert_eq!(
        eval_sh_var(&pf_burned, "RK_HOW"),
        format!("先给「新号」换个节点（cca edit）；「死号」标错了的话，撤销它的封号标记（cca risk unban {}）", &tomb_id[..8]),
        "{pf_burned}"
    );
    let pf_burned_app = dev.ok_with(&["risk-preflight", "cli", newbie, "", "", "", "", "--"], "", &app);
    assert_eq!(
        eval_sh_var(&pf_burned_app, "RK_HOW"),
        "先给「新号」换个节点；「死号」标错了的话，撤销它的封号标记",
        "{pf_burned_app}"
    );
    // 换了节点名字但实测落地 IP 仍是死号曾用 IP 198.51.100.44：同样按 IP 摘要强拦
    write_json(dev.cca.join("accounts.json"), &obj! { bob => "JP-CLEAN", newbie => "US-OTHER" });
    let pf_burned_ip = dev.ok(&["risk-preflight", "cli", newbie, "198.51.100.44", "{\"countryCode\":\"US\"}", "", "", "--"]);
    assert_eq!(eval_sh_var(&pf_burned_ip, "RK_STATE"), "hard_block", "{pf_burned_ip}");
    assert_eq!(eval_sh_var(&pf_burned_ip, "RK_CODE"), "risk_burned_exit", "{pf_burned_ip}");
    // 跨工具（Codex）用同一个节点 US-DEAD 不受 Claude 墓碑连坐阻断
    let pf_codex =
        dev.ok_with(&["risk-preflight", "cli", "Codex号(cx@example.com)", "", "", "", "", "--"], "", &[("CCA_TOOL", "codex")]);
    assert_eq!(eval_sh_var(&pf_codex, "RK_STATE"), "ok", "跨工具不连坐：{pf_codex}");
    dev.ok(&["risk", "set", "intercept", "on"]);

    // 4. 死号仓库替身隔离期（48h 内）：bob（干净出口 JP-CLEAN）进入死号活跃过的仓库并带 `--resume old-sid`，弹窗警告且 `once` 放行时自动剥离续接参数
    let pf_dead_repo = run_in_repo(
        &dev,
        &[
            "risk-preflight",
            "cli",
            bob,
            "203.0.113.55",
            "{\"countryCode\":\"JP\"}",
            "",
            "",
            "--",
            "--model",
            "opus",
            "--resume",
            "dead-sid-123",
        ],
        &[],
    );
    assert_eq!(eval_sh_var(&pf_dead_repo, "RK_STATE"), "ask", "{pf_dead_repo}");
    assert_eq!(eval_sh_var(&pf_dead_repo, "RK_CODE"), "risk_dead_repo", "{pf_dead_repo}");
    let dead_scope = eval_sh_var(&pf_dead_repo, "RK_SCOPE");
    let grant = format!("risk_conflict:{dead_scope}");
    // 同时把 cooldown 临时设为 0 以单独验证死号隔离期放行后的参数剥离
    let pf_dead_ok = run_in_repo(
        &dev,
        &[
            "risk-preflight",
            "cli",
            bob,
            "203.0.113.55",
            "{\"countryCode\":\"JP\"}",
            "",
            &grant,
            "--",
            "--model",
            "opus",
            "--resume",
            "dead-sid-123",
        ],
        &[("CCA_RISK", "cooldown=0")],
    );
    assert_eq!(eval_sh_var(&pf_dead_ok, "RK_STATE"), "ok", "{pf_dead_ok}");
    assert_eq!(eval_sh_var(&pf_dead_ok, "RK_REWRITTEN"), "1", "{pf_dead_ok}");
    assert!(pf_dead_ok.contains("RK_ARGS=(--model opus)") && !pf_dead_ok.contains("dead-sid-123"), "{pf_dead_ok}");

    // 5. `cca risk unban <墓碑编号>` 撤销墓碑：烧毁出口解除阻断
    let unban_out = dev.ok(&["risk", "unban", &tomb_id[..8]]);
    assert_eq!(unban_out.trim(), format!("已撤销封号记录 #{}", &tomb_id[..8]));
    // 没有记录可撤的：是账号就说这个账号没有，不是账号也不是记录编号的说找不到（不当成撤销了）
    for (who, said) in [("存活号", "「存活号」没有封号记录"), ("不认识", "没有叫「不认识」的账号")] {
        let r = dev.run(&["risk", "unban", who]);
        assert!(r.code == 1 && r.err.contains(said), "{who}：{r:?}");
    }
    let pf_after_unban = dev.ok(&["risk-preflight", "cli", newbie, "198.51.100.44", "{\"countryCode\":\"US\"}", "", "", "--"]);
    assert_eq!(eval_sh_var(&pf_after_unban, "RK_STATE"), "ok", "{pf_after_unban}");
}

/// 没人写的管道：谁打开它来读，谁就停在那里，和 macOS 上没人点的「想访问…」一样
fn trap(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(path);
    let c = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0, "{}", path.display());
}

/// App 和手机的状态（`gui-state`）不去打开桌面、文稿、下载、云盘里的文件：macOS 会先弹「想访问…」，没人点就一直等着，手机上的状态也
/// 跟着停（4.1.19 就是这样）。没有选过「这个项目以后不再问」的仓库时哪个项目目录都不看；有的时候给它们找名字，绕开那些地方
fn state_keeps_out_of_guarded_folders(t: &mut Ctx) {
    let d = t.tmp("cca-risk-places-");
    let alice = "甲(alice@example.com)";
    let bob = "乙(bob@example.com)";
    let mut dev = Device::new(&d.join("box"), "box", &obj! { alice => "US-1", bob => "US-2" });
    enable_checks(&mut dev);
    write_health(&dev, alice, "US-1", "198.51.100.1", "US", "America/Los_Angeles");
    write_health(&dev, bob, "US-2", "203.0.113.2", "US", "America/Los_Angeles");

    let [plain, linked, desk] = ["code/plain", "code/linked", "Desktop/desk"].map(|p| dev.home.join(p));
    let others = ["Documents/doc", "Downloads/dl", "Library/Mobile Documents/com~apple~CloudDocs/cloud"].map(|p| dev.home.join(p));
    let dirs: Vec<String> =
        [&linked, &desk].into_iter().chain(&others).chain([&plain]).map(|p| format!("{:?}: {{}}", p.to_str().unwrap())).collect();
    fsx::write(dev.home.join(".claude.json"), format!("{{\"projects\": {{{}}}}}", dirs.join(", ")));
    let muted = || -> Vec<(String, String)> {
        let mut cmd = dev.cmd(&["gui-state"]);
        cmd.env("CCA_RO", "1").timeout(Duration::from_secs(30));
        let r = kit::sandbox::ran(&mut cmd);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", r.out);
        let st = parsed(&r.out);
        let repos = &st["risk"]["tools"]["claude"]["muted_repos"];
        repos.list().iter().map(|m| (m["repo"].str().to_string(), m["label"].str().to_string())).collect()
    };

    // 1. 没有不再问的仓库：哪个项目的 `.git/config` 都不打开，不在那些地方的也一样
    for dir in [&plain, &desk].into_iter().chain(&others) {
        trap(&dir.join(".git/config"));
    }
    assert_eq!(muted(), []);

    // 2. 平常地方的、桌面上的各有一个不再问的：平常的有名字，桌面上的显示编号。桌面上那个仓库在别处的 worktree 也不跟进去看
    let run_in = |dir: &Path, argv: &[&str]| -> String {
        let r = kit::sandbox::ran(dev.cmd(argv).cwd(dir));
        assert_eq!(r.code, 0, "{argv:?} failed: {}{}", r.out, r.err);
        r.out
    };
    for dir in [&plain, &desk] {
        let cfg = dir.join(".git/config");
        std::fs::remove_file(&cfg).unwrap();
        let name = dir.file_name().unwrap().to_string_lossy();
        fsx::write(&cfg, format!("[remote \"origin\"]\n\turl = git@example.com:team/{name}.git\n"));
        run_in(dir, &["risk-record", "start", alice]);
        run_in(dir, &["risk-record", "end", alice]);
        let asked = run_in(dir, &["risk-preflight", "cli", bob, "", "", "", "", "--"]);
        assert_eq!(eval_sh_var(&asked, "RK_CODE"), "risk_repo_handoff", "{asked}");
        let grant = format!("risk_conflict.mute:{}", eval_sh_var(&asked, "RK_SCOPE"));
        let passed = run_in(dir, &["risk-preflight", "cli", bob, "", "", "", &grant, "--"]);
        assert_eq!(eval_sh_var(&passed, "RK_STATE"), "ok", "{passed}");
    }
    trap(&desk.join(".git/config"));
    trap(&desk.join(".git/worktrees/linked/commondir"));
    std::fs::create_dir_all(&linked).unwrap();
    fsx::write(linked.join(".git"), format!("gitdir: {}\n", desk.join(".git/worktrees/linked").display()));
    let shown = muted();
    assert_eq!(shown.len(), 2, "{shown:?}");
    assert_eq!(shown[0].1, "plain", "{shown:?}");
    assert_eq!(shown[1].1, format!("项目 #{}", &shown[1].0[..8]), "{shown:?}");
}

/// 同仓切号接力冷却与仓库豁免（`mute` / `unmute`），以及 Claude / Codex / Antigravity 三工具跨号会话污染拦截与自动脱敏改写
fn preflight_handoff_mute_and_session_pollution_3_tools(t: &mut Ctx) {
    let d = t.tmp("cca-risk-preflight-");
    let alice = "甲(alice@example.com)";
    let bob = "乙(bob@example.com)";
    let mut dev = Device::new(&d.join("box"), "box", &obj! { alice => "US-1", bob => "US-2" });
    enable_checks(&mut dev);
    dev.login_as(Some("11111111-1111-1111-1111-111111111111"), alice);
    dev.login_as(Some("22222222-2222-2222-2222-222222222222"), bob);
    write_health(&dev, alice, "US-1", "198.51.100.1", "US", "America/Los_Angeles");
    write_health(&dev, bob, "US-2", "203.0.113.2", "US", "America/Los_Angeles");

    let repo = d.join("handoff-repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    let run_in = |dev: &Device, argv: &[&str], env: &[(&str, &str)]| -> String {
        let mut cmd = dev.cmd(argv);
        cmd.cwd(&repo).envs(env.iter().copied());
        let r = kit::sandbox::ran(&mut cmd);
        assert_eq!(r.code, 0, "{argv:?} failed: {}{}", r.out, r.err);
        r.out
    };

    // 1. 同仓库 5 分钟切号接力拦截 + CCA_SWARM_WORKER 队员免重复问 + `mute` 持久豁免 + `risk unmute` 清除
    run_in(&dev, &["risk-record", "start", alice], &[]);
    run_in(&dev, &["risk-record", "end", alice], &[]);
    let pf1 = run_in(&dev, &["risk-preflight", "cli", bob, "", "", "", "", "--"], &[]);
    assert_eq!(eval_sh_var(&pf1, "RK_STATE"), "ask", "{pf1}");
    assert_eq!(eval_sh_var(&pf1, "RK_CODE"), "risk_repo_handoff", "{pf1}");
    let scope = eval_sh_var(&pf1, "RK_SCOPE");

    let pf_worker = run_in(&dev, &["risk-preflight", "cli", bob, "", "", "", "", "--"], &[("CCA_SWARM_WORKER", "1")]);
    assert_eq!(eval_sh_var(&pf_worker, "RK_STATE"), "ok", "swarm 队员不再重复弹同仓切号：{pf_worker}");

    let mute_grant = format!("risk_conflict.mute:{scope}");
    let pf_muted = run_in(&dev, &["risk-preflight", "cli", bob, "", "", "", &mute_grant, "--"], &[]);
    assert_eq!(eval_sh_var(&pf_muted, "RK_STATE"), "ok", "{pf_muted}");
    // 之后不带 grant 也不再拦截
    let pf_muted_again = run_in(&dev, &["risk-preflight", "cli", bob, "", "", "", "", "--"], &[]);
    assert_eq!(eval_sh_var(&pf_muted_again, "RK_STATE"), "ok", "{pf_muted_again}");
    // `cca risk unmute all` 恢复拦截
    let unmute_msg = dev.ok(&["risk", "unmute", "all"]);
    assert!(unmute_msg.contains("已恢复 1 个项目"), "{unmute_msg}");
    let pf_restored = run_in(&dev, &["risk-preflight", "cli", bob, "", "", "", "", "--"], &[]);
    assert_eq!(eval_sh_var(&pf_restored, "RK_CODE"), "risk_repo_handoff", "{pf_restored}");

    // 2A. Claude Code 跨号会话污染：bob 尝试 `--resume` 归属 alice uuid 的会话 -> `sanitize` 派生剥离了 session-owner 的新会话副本
    let work = d.join("pollute-work");
    std::fs::create_dir_all(&work).unwrap();
    let slug = claude_slug(&work);
    let old_sid = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
    let bob_proj = dev.acct(bob).join("claude").join("projects").join(&slug);
    std::fs::create_dir_all(&bob_proj).unwrap();
    fsx::write(
        bob_proj.join(format!("{old_sid}.jsonl")),
        concat!(
            "{\"type\":\"session-owner\",\"accountUuid\":\"11111111-1111-1111-1111-111111111111\"}\n",
            "{\"type\":\"user\",\"sessionId\":\"aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee\",\"message\":{\"role\":\"user\",\"content\":\"hi\"}}\n",
            "{\"type\":\"assistant\",\"sessionId\":\"aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee\",\"requestId\":\"req_123\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"hello\"}]}}\n"
        ),
    );
    let run_work = |dev: &Device, argv: &[&str], env: &[(&str, &str)]| -> String {
        let mut cmd = dev.cmd(argv);
        cmd.cwd(&work).envs(env.iter().copied());
        let r = kit::sandbox::ran(&mut cmd);
        assert_eq!(r.code, 0, "{argv:?} failed: {}{}", r.out, r.err);
        r.out
    };
    let pf_c1 = run_work(&dev, &["risk-preflight", "cli", bob, "", "", "", "", "--", "--resume", old_sid], &[]);
    assert_eq!(eval_sh_var(&pf_c1, "RK_STATE"), "ask", "{pf_c1}");
    assert_eq!(eval_sh_var(&pf_c1, "RK_CODE"), "risk_session_pollution", "{pf_c1}");
    assert_eq!(eval_sh_var(&pf_c1, "RK_DEFAULT"), "sanitize", "{pf_c1}");
    let c_scope = eval_sh_var(&pf_c1, "RK_SCOPE");
    let pf_c2 = run_work(
        &dev,
        &["risk-preflight", "cli", bob, "", "", "", &format!("risk_conflict.sanitize:{c_scope}"), "--", "--resume", old_sid],
        &[],
    );
    assert_eq!(eval_sh_var(&pf_c2, "RK_STATE"), "ok", "{pf_c2}");
    assert_eq!(eval_sh_var(&pf_c2, "RK_REWRITTEN"), "1", "{pf_c2}");
    assert!(!pf_c2.contains(old_sid), "应已改写为新派生的 sessionId：{pf_c2}");
    let derived_files: Vec<_> = std::fs::read_dir(&bob_proj)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy() != format!("{old_sid}.jsonl"))
        .collect();
    assert_eq!(derived_files.len(), 1, "应派生出 1 份脱敏副本");
    let derived_txt = fsx::read_text(derived_files[0].path());
    assert!(
        !derived_txt.contains("session-owner") && !derived_txt.contains("req_123"),
        "脱敏副本须剥离归属与 requestId：{derived_txt}"
    );

    // ChatGPT、Gemini 的账号默认不查，先打开
    dev.ok(&["risk", "set", "codex", "on"]);
    dev.ok(&["risk", "set", "agy", "on"]);

    // 2B. Codex 跨号会话污染：显式 `codex resume <tid>` 命中他号 `creator_user_id` -> `sanitize` 自动改写为 `fork <tid>`
    let cx_a = "C甲(ca@example.com)";
    let cx_b = "C乙(cb@example.com)";
    write_json(dev.cca.join("codex.json"), &obj! { cx_a => "US-1", cx_b => "US-2" });
    let cx_b_dir = tool_acct(&dev, "codex", cx_b).join("codex");
    std::fs::create_dir_all(cx_b_dir.join("sessions/2026/12/24")).unwrap();
    write_json(
        cx_b_dir.join("auth.json"),
        &obj! { "tokens" => obj! { "id_token" => codex_id_token("cb@example.com", "user-cb-222") } },
    );
    let tid = "thread9988776655";
    fsx::write(
        cx_b_dir.join(format!("sessions/2026/12/24/rollout-2026-12-24-{tid}.jsonl")),
        "{\"type\":\"session_meta\",\"payload\":{\"id\":\"thread9988776655\",\"creator_user_id\":\"user-ca-111\"}}\n",
    );
    let pf_x1 = run_work(
        &dev,
        &["risk-preflight", "cli", cx_b, "203.0.113.9", "{\"countryCode\":\"US\"}", "", "", "--", "resume", tid],
        &[("CCA_TOOL", "codex")],
    );
    assert_eq!(eval_sh_var(&pf_x1, "RK_CODE"), "risk_session_pollution", "{pf_x1}");
    let x_scope = eval_sh_var(&pf_x1, "RK_SCOPE");
    let pf_x2 = run_work(
        &dev,
        &[
            "risk-preflight",
            "cli",
            cx_b,
            "203.0.113.9",
            "{\"countryCode\":\"US\"}",
            "",
            &format!("risk_conflict.sanitize:{x_scope}"),
            "--",
            "resume",
            tid,
        ],
        &[("CCA_TOOL", "codex")],
    );
    assert_eq!(eval_sh_var(&pf_x2, "RK_STATE"), "ok", "{pf_x2}");
    assert_eq!(eval_sh_var(&pf_x2, "RK_REWRITTEN"), "1", "{pf_x2}");
    assert!(pf_x2.contains("RK_ARGS=(fork thread9988776655)"), "{pf_x2}");

    // 2C. Antigravity 跨号会话污染：`--continue` 指向另一 Gemini 账号最近对话 -> `fresh` 剥离续接参数新开空白对话
    let ag_a = "G甲(ga@example.com)";
    let ag_b = "G乙(gb@example.com)";
    write_json(dev.cca.join("agy.json"), &obj! { ag_a => "US-1", ag_b => "US-2" });
    let ag_a_dir = tool_acct(&dev, "agy", ag_a);
    std::fs::create_dir_all(&ag_a_dir).unwrap();
    fsx::write(
        ag_a_dir.join("agy-sessions.jsonl"),
        format!("{{\"at\":{},\"end\":{},\"convs\":[\"conv-abcd1234\"]}}\n", fleet::now(), fleet::now()),
    );
    let pf_g1 = run_work(
        &dev,
        &[
            "risk-preflight",
            "cli",
            ag_b,
            "203.0.113.19",
            "{\"countryCode\":\"US\"}",
            "",
            "",
            "--",
            "--continue",
            "--effort",
            "high",
        ],
        &[("CCA_TOOL", "agy")],
    );
    assert_eq!(eval_sh_var(&pf_g1, "RK_CODE"), "risk_session_pollution", "{pf_g1}");
    assert_eq!(eval_sh_var(&pf_g1, "RK_DEFAULT"), "fresh", "{pf_g1}");
    let g_scope = eval_sh_var(&pf_g1, "RK_SCOPE");
    let pf_g2 = run_work(
        &dev,
        &[
            "risk-preflight",
            "cli",
            ag_b,
            "203.0.113.19",
            "{\"countryCode\":\"US\"}",
            "",
            &format!("risk_conflict.fresh:{g_scope}"),
            "--",
            "--continue",
            "--effort",
            "high",
        ],
        &[("CCA_TOOL", "agy")],
    );
    assert_eq!(eval_sh_var(&pf_g2, "RK_STATE"), "ok", "{pf_g2}");
    assert_eq!(eval_sh_var(&pf_g2, "RK_REWRITTEN"), "1", "{pf_g2}");
    assert!(!pf_g2.contains("--continue") && pf_g2.contains("RK_ARGS=(--effort high)"), "{pf_g2}");
}

/// 三种工具结构化封禁报错识别：普通用户提问与模型正文讨论报错名绝不误报；真实合成 API/RPC 封禁报错标为「疑似封禁」（>=85 分），可 `unban` 消除
fn structured_ban_detection_no_false_positives(t: &mut Ctx) {
    let d = t.tmp("cca-risk-ban-");
    let alice = "主力(alice@example.com)";
    let cx = "C号(cx@example.com)";
    let ag = "G号(ag@example.com)";
    let mut dev = Device::new(&d.join("box"), "box", &obj! { alice => "US-A" });
    enable_risk(&mut dev);
    write_json(dev.cca.join("codex.json"), &obj! { cx => "US-B" });
    write_json(dev.cca.join("agy.json"), &obj! { ag => "US-C" });

    // 1. Claude Code：用户提问与模型普通回复提到 OAuthAccountOnHoldError / account_suspended -> 零误报
    let c_proj = dev.acct(alice).join("claude/projects/-tmp-work");
    std::fs::create_dir_all(&c_proj).unwrap();
    let c_jsonl = c_proj.join("s1.jsonl");
    fsx::write(
        &c_jsonl,
        concat!(
            "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"Why does OAuthAccountOnHoldError happen?\"}]}}\n",
            "{\"type\":\"assistant\",\"isApiErrorMessage\":false,\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"OAuthAccountOnHoldError and account_suspended are status codes.\"}]}}\n"
        ),
    );
    let r_safe = dev.run(&["risk-record", "end", alice]);
    assert_eq!((r_safe.code, r_safe.err.as_str()), (0, ""), "普通聊天文本绝不能误报疑似封禁：{r_safe:?}");
    let doc_safe = parsed(&dev.ok(&["risk", "--json"]));
    assert!(doc_safe["tools"].list()[0]["accounts"].list()[0]["suspect"].is_null(), "{doc_safe}");

    // 追加合成 API 错误行（isApiErrorMessage: true）-> 命中疑似封禁（score >= 85）
    fsx::write(
        &c_jsonl,
        concat!(
            "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"hi\"}]}}\n",
            "{\"type\":\"assistant\",\"isApiErrorMessage\":true,\"model\":\"<synthetic>\",\"error\":\"OAuthAccountOnHoldError\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"OAuth account is on hold\"}]}}\n"
        ),
    );
    let r_hit = dev.run(&["risk-record", "end", alice]);
    assert!(r_hit.code == 0 && r_hit.err.contains("疑似封号"), "{r_hit:?}");
    let doc_hit = parsed(&dev.ok(&["risk", "--json"]));
    let a_hit = &doc_hit["tools"].list()[0]["accounts"].list()[0];
    assert!(a_hit["score"].i64() >= 85 && a_hit["suspect"]["code"].str() == "account_on_hold", "{a_hit}");
    assert_eq!(a_hit["glance"].str(), "疑似封号");
    assert_eq!(a_hit["factors"].list()[0]["advice"].str(), "确认被封就标记为已封号，没被封就标记为误报", "{a_hit}");
    let said = dev.ok(&["risk"]);
    assert!(said.contains("没被封就标记为误报（cca risk banned 主力 / cca risk unban 主力）\n"), "{said}");
    dev.ok(&["risk", "unban", "主力"]);
    let doc_cleared = parsed(&dev.ok(&["risk", "--json"]));
    assert!(doc_cleared["tools"].list()[0]["accounts"].list()[0]["suspect"].is_null(), "{doc_cleared}");

    // ChatGPT、Gemini 的账号默认不查，先打开
    dev.ok(&["risk", "set", "codex", "on"]);
    dev.ok(&["risk", "set", "agy", "on"]);

    // 2. Codex：结构化 task_complete error -> 命中疑似封禁
    let cx_sess = tool_acct(&dev, "codex", cx).join("codex/sessions/2026/12/24");
    std::fs::create_dir_all(&cx_sess).unwrap();
    fsx::write(
        cx_sess.join("rollout-1.jsonl"),
        "{\"type\":\"event_msg\",\"payload\":{\"type\":\"task_complete\",\"error\":{\"codex_error_info\":\"account_deactivated\",\"message\":\"Your OpenAI account has been deactivated\"}}}\n",
    );
    let r_cx = dev.run_with(&["risk-record", "end", cx], "", &[("CCA_TOOL", "codex")]);
    assert!(r_cx.code == 0 && r_cx.err.contains("疑似封号"), "{r_cx:?}");
    dev.ok_with(&["risk", "unban", "C号"], "", &[("CCA_TOOL", "codex")]);

    // 3. Antigravity：结构化 RPC 错误日志 -> 命中疑似封禁
    let ag_log = tool_acct(&dev, "agy", ag).join("gemini/antigravity-cli/log");
    std::fs::create_dir_all(&ag_log).unwrap();
    fsx::write(ag_log.join("agy.log"), "2026-12-24T12:00:00Z RPC error: status=PERMISSION_DENIED ACCOUNT_DISABLED\n");
    let r_ag = dev.run_with(&["risk-record", "end", ag], "", &[("CCA_TOOL", "agy")]);
    assert!(r_ag.code == 0 && r_ag.err.contains("疑似封号"), "{r_ag:?}");
    dev.ok_with(&["risk", "unban", "G号"], "", &[("CCA_TOOL", "agy")]);
}

/// Team 服务器双通道端到端加密同步（256B `beacon` + `/v1/ledger` 1024B 轨迹槽与墓碑共享槽，服务器零明文）及跨设备并发 / 跨国跳变 / 跨设备防连坐
fn team_dual_channel_e2e_sync_and_cross_device(t: &mut Ctx) {
    let d = t.tmp("cca-risk-team-");
    pki::make_cert(&d);
    let team = Team::new(&d);
    let srv = Server::fresh(&d, &team.root);
    let pin = pki::openssl_pin(d.join("cert.pem"));

    let mut mbp = Device::new(&d.join("alice-mbp"), "alice-mbp", &obj! { Device::KEY => "US-A" });
    let mut mini = Device::new(&d.join("alice-mini"), "alice-mini", &obj! { Device::KEY => "JP-B" });
    enable_risk(&mut mbp);
    enable_checks(&mut mini);
    mbp.join(&team, &srv.url(), &[&pin]);
    mini.join(&team, &srv.url(), &[&pin]);
    mbp.login(Some("uuid-alice"));
    mini.login(Some("uuid-alice"));
    team.only(srv.port, &[&mbp, &mini]);

    write_health(&mbp, Device::KEY, "US-A", "198.51.100.55", "US", "America/Los_Angeles");
    write_health(&mini, Device::KEY, "JP-B", "203.0.113.88", "JP", "Asia/Tokyo");

    // 1. mbp 开着活跃会话并由 presence-agent 上报：携带加密的 256B `units[aid].beacon`
    fleet::session(&mbp, &CliSession { opened: 30.0, ..CliSession::default() });
    let ag = fleet::agent(t, &mbp);
    let reports =
        wait_for("mbp 上报到 Team 服务器", fleet::WAIT, || Some(mbp.sent(Some("report"))).filter(|s| !s.is_empty()));

    let aid = spec::aid_of(&team.salt, "claude", "alice@example.com");
    let last_rep = reports.last().unwrap();
    assert_eq!(last_rep["code"].i64(), 200, "report 应返回 200：{last_rep}");
    let beacon = &last_rep["units"][aid.as_str()]["beacon"];
    assert!(!beacon["n"].str().is_empty() && !beacon["c"].str().is_empty() && !beacon["t"].str().is_empty(), "{beacon}");

    // mini 调用 risk-view-fetch 解密出 mbp 的实时活跃状态与出口国家/节点，启动前触发 risk_cross_device
    let view_file = d.join("online-view.json");
    mini.ok(&["risk-view-fetch", Device::KEY, view_file.to_str().unwrap()]);
    let view_doc = fsx::read_json(&view_file);
    assert_eq!(view_doc["reachable"].as_bool(), Some(true), "{view_doc}");
    let peer0 = &view_doc["peers"].list()[0];
    assert_eq!((peer0["name"].str(), peer0["state"].str()), ("alice-mbp", "in_use"), "{peer0}");
    assert_eq!((peer0["beacon"]["cc"].str(), peer0["beacon"]["node"].str()), ("US", "US-A"), "{peer0}");

    let pf_xdev = mini.ok(&[
        "risk-preflight",
        "cli",
        Device::KEY,
        "203.0.113.88",
        "{\"countryCode\":\"JP\"}",
        view_file.to_str().unwrap(),
        "",
        "--",
    ]);
    assert_eq!(eval_sh_var(&pf_xdev, "RK_STATE"), "ask", "{pf_xdev}");
    assert_eq!(eval_sh_var(&pf_xdev, "RK_CODE"), "risk_cross_device", "{pf_xdev}");
    assert!(eval_sh_var(&pf_xdev, "RK_TEXT").contains("出口在 US · US-A，和这台设备不是一个国家"), "{pf_xdev}");
    ag.stop();

    // 2. `/v1/ledger` 14 天轨迹与 30 天封号墓碑跨设备端到端加密同步
    mbp.ok(&["risk-record", "start", Device::KEY]);
    mbp.ok(&["risk-record", "end", Device::KEY]);
    mbp.ok(&["risk-sync", "force"]);
    mini.ok(&["risk-sync", "force"]);

    // mini 拿到 mbp 刚在 US 活跃的轨迹后，切到 JP 出口启动命中 60 分钟内的跨国跳变（risk_impossible_travel）
    let pf_travel = mini.ok(&["risk-preflight", "cli", Device::KEY, "203.0.113.88", "{\"countryCode\":\"JP\"}", "", "", "--"]);
    assert_eq!(eval_sh_var(&pf_travel, "RK_STATE"), "ask", "{pf_travel}");
    assert_eq!(eval_sh_var(&pf_travel, "RK_CODE"), "risk_impossible_travel", "{pf_travel}");

    // mbp 标记 alice 封号并同步 -> mini 同步后，mini 上任何同工具账号落在 US-A 或 198.51.100.55 立即硬阻断（risk_burned_exit）
    let first = fleet::now() as i64 / 3600 * 3600 - 9 * 86400;
    let hours = obj! { first.to_string() => kit::list![7_500_000, 5, 0, 0, 0, 0, 0], (first + 86400).to_string() => kit::list![2_500_000, 3, 0, 0, 0, 0, 0] };
    mbp.env.remove("CCA_COST");
    mbp.cost_local("uuid-alice", &hours);
    mbp.ok(&["risk", "banned", "alice"]);
    mbp.ok(&["risk-sync", "force"]);
    mini.ok(&["risk-sync", "force"]);

    let bob = "bob(bob@example.com)";
    write_json(mini.cca.join("accounts.json"), &obj! { Device::KEY => "JP-B", bob => "US-A" });
    let pf_remote_burn = mini.ok(&["risk-preflight", "cli", bob, "198.51.100.55", "{\"countryCode\":\"US\"}", "", "", "--"]);
    assert_eq!(eval_sh_var(&pf_remote_burn, "RK_STATE"), "hard_block", "{pf_remote_burn}");
    assert_eq!(eval_sh_var(&pf_remote_burn, "RK_CODE"), "risk_burned_exit", "{pf_remote_burn}");

    // 「Claude 墓碑」：记录带着用了多久、花了多少过来，没有这个账号的用量的设备也说得出；别的设备标记的，在这里撤不掉（没有记录的编号）
    mini.env.remove("CCA_COST");
    let seen = |dev: &Device| parsed(&dev.ok_with(&["gui-state"], "", &[("CCA_RO", "1")]))["cemetery"].clone();
    let (here, there) = (seen(&mbp), seen(&mini));
    for (cm, own) in [(&here, true), (&there, false)] {
        let x = &cm["tombs"][0];
        assert_eq!((cm["banned_accounts"].i64(), x["key"].str(), x["born_epoch"].i64()), (1, Device::KEY, first), "{cm}");
        assert_eq!((x["usd"].f64(), x["requests"].i64(), x["protected"].as_bool()), (10.0, 8, Some(true)), "{cm}");
        assert_eq!(x["tombstone_id"].is_null(), !own, "{cm}");
        assert_eq!(x["lifespan_secs"], here["tombs"][0]["lifespan_secs"], "几台设备上一样长：{cm}");
    }
    let by = here["tombs"][0]["reason"].str();
    assert!(by.starts_with("在「") && !by.contains("本机") && by == there["tombs"][0]["reason"].str(), "说得出是哪台设备：{by}");
    // 认不出是哪个账号的（这台设备没有过它）：只有记录里的叫法，用了多久、花了多少照样说得出
    let got_f = mini.cca.join("risk").join(format!("{}remote.json", mini.lane()));
    let got = fsx::read_json(&got_f);
    assert!(got["tombstones"][0].get("team").is_none(), "哪个 Team 给的只记在标记它的设备上：{got}");
    let mut other = got.clone();
    let list = other.as_obj_mut().unwrap().get_mut("tombstones").unwrap();
    let mut one = list.list()[0].clone();
    one.as_obj_mut().unwrap().insert("acct_th", "0123456789abcdef");
    *list = kit::list![one];
    write_json(&got_f, &other);
    let cm = seen(&mini);
    let x = &cm["tombs"][0];
    assert_eq!((cm["active_accounts"].i64(), x["name"].str(), x["requests"].i64()), (2, "alice", 8), "{cm}");
    assert!(x["key"].is_null() && x["email"].str().is_empty() && x["born_epoch"].i64() == first, "{x}");
    write_json(&got_f, &got);

    // 校验服务器磁盘上的 state.json 与 cost-slots.json 全程零明文（无 IP、无节点名、无邮箱）
    let srv_state = fsx::read_text(d.join("state.json"));
    let srv_slots = fsx::read_text(d.join("cost-slots.json"));
    for secret in ["198.51.100.55", "203.0.113.88", "US-A", "JP-B", "alice@example.com", "bob@example.com"] {
        assert!(!srv_state.contains(secret), "Team 服务器 state.json 不得出现任何明文 {secret}");
        assert!(!srv_slots.contains(secret), "Team 服务器 cost-slots.json 不得出现任何明文 {secret}");
    }

    // mbp 执行 unban 撤销并同步 -> mini 同步后 LWW 生效，解除烧毁出口强拦
    mbp.ok(&["risk", "unban", "alice"]);
    mbp.ok(&["risk-sync", "force"]);
    mini.ok(&["risk-sync", "force"]);
    let pf_remote_unban = mini.ok(&["risk-preflight", "cli", bob, "198.51.100.55", "{\"countryCode\":\"US\"}", "", "", "--"]);
    assert_eq!(eval_sh_var(&pf_remote_unban, "RK_STATE"), "ok", "{pf_remote_unban}");

    // mbp 自己的账号（不是这个 Team 给的）也标记：记录照传，用了多久、花了多少、什么套餐只留在 mbp 上（折合金额也不给这个 Team）。这个 Team
    // 给过、后来不给了、留在账号表里的（折合金额以前经它同步过）就是自己的，也一样；账号表写坏了的那一轮说不准谁还在，不当成都移出了
    let once_synced = |mail: &str| {
        let doc = obj! { "v" => 1, "acc" => obj! { format!("claude:{mail}").as_str() => obj! {} } };
        write_json(mbp.cca.join("cost").join(format!("{}sync.json", mbp.lane())), &doc);
    };
    let accounts = mbp.cca.join("accounts.json");
    write_json(&accounts, &obj! { Device::KEY => "US-A", "私号(own@example.com)" => "US-C" });
    mbp.cost_local_as("uuid-own-0001", &hours, "own@example.com");
    once_synced("own@example.com");
    mbp.ok(&["risk", "mark", "私号", "source", "own"]);
    mbp.ok(&["risk", "banned", "私号"]);
    let table = fsx::read_text(&accounts);
    fsx::write(&accounts, "{");
    mbp.ok(&["risk-sync", "force"]);
    fsx::write(&accounts, table);
    mbp.ok(&["risk-sync", "force"]);
    mini.ok(&["risk-sync", "force"]);
    let own = |j: Value| j["tombstones"].list().iter().find(|x| x["hint"].str() == "私号").cloned().expect("私号的封号记录");
    let (kept, sent) = (own(fsx::read_json(mbp.cca.join("risk/local.json"))), own(fsx::read_json(&got_f)));
    assert_eq!((kept["usd_micro"].i64(), kept["requests"].i64(), kept["born_at"].i64()), (10_000_000, 8, first), "{kept}");
    assert_eq!((sent["id"].str(), sent["nodes"].compact()), (kept["id"].str(), kept["nodes"].compact()), "{sent}");
    for k in ["born_at", "last_at", "usd_micro", "requests", "plan", "plan_tier", "team"] {
        assert!(sent.get(k).is_none(), "不是这个 Team 给的账号，{k} 不传给它：{sent}");
    }
    assert!(fsx::read_json(&got_f).get("marks").is_none(), "标的来源也不传");

    // 移出、删除以后才补的标记：移出了的 gone、在 mbp 上删掉了的 alice（Team 还在给，mini 还在用）记着 late 传到 mini，两边的统计一样，
    // mini 上的 alice、和 gone 同一个节点的 bob 都照样能启动；自己删掉的 mine 不是 Team 给的，不传
    let (gone, vet, mine) = ("gone@example.com", "alice@example.com", "mine@example.com");
    mbp.ok(&["risk", "unban", "私号"]);
    mbp.cost_local_as("uuid-gone-0001", &hours, gone);
    let managed = [gone, vet, mine].map(|e| (format!("claude:{e}"), Value::from(1)));
    edit_json(mbp.cca.join("cost/local.json"), |ledger| {
        ledger.insert("managed", json::Obj::from_pairs(managed.to_vec()));
    });
    for (dev, node) in [(&mbp, "US-A"), (&mini, "JP-B")] {
        let given = obj! { "claude" => obj! { vet => node, "bob@example.com" => "US-A" } };
        dev.set_doc(&team, &team.doc(&srv.url(), &[&pin], &obj! { "accounts" => given }));
    }
    write_json(mbp.cca.join("accounts.json"), &obj! { bob => "US-A", "私号(own@example.com)" => "US-C" });
    mbp.config_edit(|c| {
        let kept = obj! { "key" => format!("旧号({gone})"), "node" => "US-A", "team" => team.id.as_str() };
        c.insert("parked", obj! { kit::sandbox::ident(gone).as_str() => kept });
        c.insert("policy_skip", kit::list![vet]);
    });
    let left = seen(&mbp)["retired"].list().iter().find(|x| x["email"].str() == vet).cloned().expect("删掉了的 alice");
    assert_eq!((left["status"].str(), left["team"].str()), ("removed", team.id.as_str()), "Team 还在给：说得出是哪个 {left}");
    for (who, alone) in [("旧号", false), (vet, false), (mine, true)] {
        let said = mbp.ok(&["risk", "banned", who]);
        assert!(said.starts_with(&format!("已把「{who}」标记为封号")) && said.contains("不影响其他账号"), "{said}");
        assert_eq!(said.contains("不知道它来自哪个 Team，记录只留在这台设备上"), alone, "{said}");
    }
    mbp.ok(&["risk-sync", "force"]);
    mini.ok(&["risk-sync", "force"]);
    let got = fsx::read_json(&got_f);
    let late: Vec<&Value> = got["tombstones"].list().iter().filter(|x| x.get("late").is_some()).collect();
    assert_eq!(
        (late.len(), got.compact().contains("mine"), got["tombstones"].compact().contains("@example")),
        (2, false, false),
        "{got}"
    );
    let start = |who: &str, ip: &str, cc: &str| {
        eval_sh_var(
            &mini.ok(&["risk-preflight", "cli", who, ip, &format!("{{\"countryCode\":\"{cc}\"}}"), "", "", "--"]),
            "RK_STATE",
        )
    };
    assert_ne!(start(Device::KEY, "203.0.113.88", "JP"), "hard_block", "mini 上的 alice");
    assert_eq!(start(bob, "198.51.100.55", "US"), "ok", "同在 US-A 的 bob");
    let (here, there) = (seen(&mbp), seen(&mini));
    let row = |cm: &Value| cm["tombs"].list().iter().find(|x| x["name"].str() == "旧号").cloned().expect("旧号");
    let (a, b) = (row(&here), row(&there));
    assert_eq!((here["banned_accounts"].i64(), there["banned_accounts"].i64()), (3, 2), "mine 只在 mbp 上：{there}");
    assert!(
        there["tombs"].list().iter().any(|x| x["key"].as_str() == Some(Device::KEY)),
        "mini 上还在用的 alice 也说得出被封了：{there}"
    );
    assert_eq!((a["born_epoch"].i64(), a["end_epoch"].i64(), a["usd"].f64()), (first, first + 86400 + 3600, 10.0), "{a}");
    assert_eq!(
        (b["born_epoch"].clone(), b["end_epoch"].clone(), b["usd"].clone()),
        (a["born_epoch"].clone(), a["end_epoch"].clone(), a["usd"].clone())
    );
    assert_eq!((a["protected"].as_bool(), b["protected"].as_bool()), (Some(false), Some(false)));
    assert_eq!((a["tombstone_id"].is_null(), b["tombstone_id"].is_null()), (false, true), "只在标记它的设备上撤得掉");
    for dev in [&mbp, &mini] {
        assert_eq!(parsed(&dev.ok(&["risk", "--json"]))["active_tombstones"].i64(), 0, "风控那一页没有它");
    }
    // 人标的套餐、来源也经 Team 传到别的设备；mini 不认识旧号，照记录的编号改，标得晚的算；自己的账号标的不传
    let marks = |cm: &Value| {
        let x = grave(cm, "旧号");
        (x["plan"].str().to_string(), x["source"].str().to_string())
    };
    assert_eq!(marks(&there), (String::new(), "unknown".to_string()));
    mbp.ok(&["risk", "mark", "旧号", "plan", "ultra", "source", "bought"]);
    mbp.ok(&["risk", "mark", mine, "source", "own"]);
    mbp.ok(&["risk-sync", "force"]);
    mini.ok(&["risk-sync", "force"]);
    assert_eq!(marks(&seen(&mini)), ("Ultra".to_string(), "bought".to_string()));
    let got = fsx::read_json(&got_f);
    assert_eq!((got["marks"].list().len(), got["marks"].compact().contains('@')), (1, false), "只有 Team 给的那一个：{got}");
    for k in ["acct_h", "team"] {
        assert!(got["marks"][0].get(k).is_none(), "{k} 不传：{got}");
    }
    let said = mini.ok(&["risk", "mark", there_id(&seen(&mini)).as_str(), "source", "自养"]);
    assert_eq!(said, "已把「旧号」标记为自养\n");
    mini.ok(&["risk-sync", "force"]);
    mbp.ok(&["risk-sync", "force"]);
    assert_eq!(
        (marks(&seen(&mbp)), marks(&seen(&mini))),
        (("Ultra".into(), "own".into()), ("Ultra".into(), "own".into())),
        "标得晚的算"
    );
    let srv_slots = fsx::read_text(d.join("cost-slots.json"));
    assert!(!srv_slots.contains("ultra") && !srv_slots.contains("bought"), "服务器上看不到标的是什么");
    // cca 说不出是哪个 Team 给的（mine）：人选了是哪个的，封号记录和标记才传给那个 Team 的设备；知道的、还在账号表里的不用选
    let both = || {
        mbp.ok(&["risk-sync", "force"]);
        mini.ok(&["risk-sync", "force"]);
        (seen(&mbp), seen(&mini))
    };
    let (here, there) = both();
    let known = kit::list![obj! { "id" => team.id.as_str(), "name" => team.name.as_str() }];
    assert_eq!(here["teams"].compact(), known.compact());
    let of = |cm: &Value, name: &str| {
        let x = grave(cm, name);
        (x["team_markable"].as_bool(), x["team"].as_str().map(str::to_string))
    };
    assert_eq!((of(&here, mine), of(&here, "旧号")), ((Some(true), None), (Some(false), Some(team.id.clone()))));
    let page = mbp.ok(&["risk", "cemetery"]);
    assert!(page.contains("已封号的里面有 1 个不知道来自哪个 Team"), "{page}");
    let refuse = |who: &str, to: &str, why: &str| {
        let r = mbp.run_with(&["risk", "mark", who, "team", to], "", &[]);
        assert!(r.code != 0 && r.err.contains(why), "{who} {to}：{r:?}");
    };
    refuse("旧号", &team.name, &format!("「旧号」是 Team「{}」给的，不用选", team.name));
    refuse("bob", &team.name, "「bob」不用选 Team");
    refuse(mine, "别的队", "没有叫「别的队」的 Team");
    refuse("查无此人", &team.name, "查无此人");
    let said = mbp.ok(&["risk", "mark", mine, "team", &team.name, "plan", "pro"]);
    let moved = format!("已把「{mine}」归到 Team「{}」，它的封号记录、套餐和来源会同步给这个 Team 的设备\n", team.name);
    assert_eq!(said, format!("已把「{mine}」标记为 Pro；{moved}"));
    let (here, there2) = both();
    assert_eq!(of(&here, mine), (Some(true), Some(team.id.clone())), "选过的还能改");
    let page = mbp.ok(&["risk", "cemetery"]);
    assert!(!page.contains("不知道来自哪个 Team") && page.contains(&format!("Team「{}」", team.name)), "{page}");
    let far = |cm: &Value| cm["tombs"].list().iter().find(|x| x["name"].str().starts_with("mi***")).cloned();
    assert!(far(&there).is_none(), "选以前没有：{there}");
    let x = far(&there2).expect("mini 上的 mine");
    assert_eq!((x["plan"].str(), x["source"].str(), x["team_markable"].as_bool()), ("Pro", "own", Some(false)), "{x}");
    let got = fsx::read_json(&got_f);
    assert!(!got.compact().contains("mine") && !got.compact().contains("team_at"), "{got}");
    // 清掉：以后只留在这台设备上，mini 上以前收到的也没了
    assert_eq!(
        mbp.ok(&["risk", "mark", mine, "team", "default"]),
        format!("已清掉「{mine}」的 Team 标记，它的封号记录、套餐和来源以后只留在这台设备上\n")
    );
    let (here, there) = both();
    assert_eq!((of(&here, mine), far(&there).is_none()), ((Some(true), None), true), "{there}");
    // 以前经这个 Team 同步过折合金额的：cca 自己认得出是它给的，不用人选，记录和标记里补上就传
    once_synced(mine);
    let (here, there) = both();
    assert_eq!((of(&here, mine), far(&there).is_some()), ((Some(false), Some(team.id.clone())), true), "{there}");
    refuse(mine, "default", "不用选");
    // 标记了很久的：后来才加入（没收到过）的设备也收得到，只算进统计；这个 Team 给的账号一个都不在账号表里的设备也收
    let old = fleet::now() as i64 - 100 * 86400;
    edit_json(mbp.cca.join("risk/local.json"), |local| {
        let Some(Value::List(tombs)) = local.get_mut("tombstones") else { panic!("没有封号记录") };
        for tb in tombs {
            tb.as_obj_mut().unwrap().insert("banned_at", old);
        }
    });
    std::fs::remove_file(&got_f).expect("没收到过的设备");
    write_json(mini.cca.join("accounts.json"), &obj! {});
    mini.config_edit(|c| {
        c.insert("policy_skip", kit::list![vet, "bob@example.com"]);
    });
    let (_, there) = both();
    let x = far(&there).expect("很久以前标记的");
    assert_eq!((x["plan"].str(), x["protected"].as_bool(), there["active_accounts"].i64()), ("Pro", Some(false), 0), "{x}");
    // 正在跑的一轮读完以后才改的：等它跑完再传，不等下一次
    let held = std::fs::OpenOptions::new().append(true).open(mbp.cca.join("risk/sync.lock")).expect("sync.lock");
    held.lock().expect("加锁");
    mbp.ok(&["risk", "unban", "旧号"]);
    mbp.ok(&["risk", "unban", vet]);
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(600));
        drop(held);
    });
    let t0 = Instant::now();
    mbp.ok(&["risk-sync", "force"]);
    let waited = t0.elapsed();
    release.join().expect("放锁的那条线");
    assert!(waited >= Duration::from_millis(500), "等正在跑的那一轮放锁：只等了 {waited:?}");
    mini.ok(&["risk-sync", "force"]);
    assert_eq!((seen(&mini)["banned_accounts"].i64(), row_count(&seen(&mbp), "tombs")), (1, 1), "撤销也传过去；mine 还标记着");
    // 没有变化的一轮不重写收到的那一份（App 看着它，改写一次就重读一次）
    let stamp = fsx::read_text(&got_f);
    std::thread::sleep(Duration::from_millis(1100));
    both();
    assert_eq!(fsx::read_text(&got_f), stamp);
    // 只开着 App、没有会话的设备：它定时查设备，顺带在后台同步一次；刚同步过的不再起
    let rounds = || mini.kicks().iter().filter(|k| *k == "_risk-sync").count();
    let was = rounds();
    mini.ok(&["presence-view", "--json"]);
    write_json(mini.cca.join("risk/sync.json"), &obj! { "v" => 1, "tried" => fleet::now() - 200.0 });
    mini.ok(&["presence-view", "--json"]);
    wait_for("App 查设备时顺带同步", fleet::WAIT, || Some(rounds()).filter(|n| *n > was));
    assert_eq!(rounds(), was + 1, "刚同步过的那一次没起");
}

/// 两个 Team 的设备：别的设备标记的封号记录从两边都收得到，标的来源只传给给这个账号的那个 Team，和先加入哪个没关系；看不出是哪个 Team 给的、
/// 那台设备自己的账号，标了只在这台设备上管用。退出了那个 Team 以后才补标记的，说一声记录只留在这台设备上
fn marks_go_to_the_team_that_gives_the_account(t: &mut Ctx) {
    let d = t.tmp("cca-risk-two-teams-");
    let teams = [("a", "一队", "11"), ("b", "二队", "22")].map(|(dir, name, salt)| {
        let at = d.join(dir);
        std::fs::create_dir_all(&at).unwrap();
        pki::make_cert(&at);
        let team = Team::named(&at, name, "root", &salt.repeat(16));
        let srv = Server::fresh(&at, &team.root);
        let pin = pki::openssl_pin(at.join("cert.pem"));
        (team, srv, pin)
    });
    // x、y、z 是一队给 mbp 的，私号是它自己的；mini 先加入的是二队，solo 只在一队，other 只在二队，这几台都没有这些账号
    let given = obj! {
        "accounts" => obj! { "claude" => obj! { "x@example.com" => "US-A", "y@example.com" => "US-A", "z@example.com" => "US-A" } },
        "aliases" => obj! { "x@example.com" => "x", "y@example.com" => "y", "z@example.com" => "z" },
    };
    let nothing = obj! { "accounts" => obj! {} };
    let devs = [
        ("mbp", "私号(own@example.com)", vec![(0, &given), (1, &nothing)]),
        ("mini", Device::KEY, vec![(1, &nothing), (0, &nothing)]),
        ("solo", Device::KEY, vec![(0, &nothing)]),
        ("other", Device::KEY, vec![(1, &nothing)]),
    ]
    .map(|(name, own, joined)| {
        let mut dev = Device::new(&d.join(name), name, &obj! { own => "US-A" });
        enable_risk(&mut dev);
        dev.env.remove("CCA_COST");
        dev.config_edit(|c| {
            c.insert("nodes", kit::list!["US-A"]); // 有这个节点，Team 给的账号才加进账号表
        });
        for (i, over) in joined {
            let (team, srv, pin): &(Team, Server, String) = &teams[i];
            dev.join_with(team, &srv.url(), &[pin], Some(&team.doc(&srv.url(), &[pin], over)), None);
        }
        dev
    });
    let [mbp, mini, solo, other] = &devs;
    teams[0].0.only(teams[0].1.port, &[mbp, mini, solo]);
    teams[1].0.only(teams[1].1.port, &[mbp, mini, other]);
    for dev in &devs {
        dev.run(&["risk"]); // 头一次照 Team 的配置对账会说几句，别混进下面的
    }

    // x 有用量，花了多少只传给一队；y 没用过，两边传来的一模一样
    let first = fleet::now() as i64 / 3600 * 3600 - 9 * 86400;
    mbp.login_as(Some("uuid-x-000001"), "x(x@example.com)");
    mbp.cost_local_as("uuid-x-000001", &obj! { first.to_string() => kit::list![7_500_000, 5, 0, 0, 0, 0, 0] }, "x@example.com");
    for who in ["x", "y", "私号"] {
        mbp.ok(&["risk", "banned", who]);
    }
    let sync = || {
        for dev in &devs {
            dev.ok(&["risk-sync", "force"]);
        }
    };
    sync();
    let page = |dev: &Device| parsed(&dev.ok(&["risk", "cemetery", "--json"]));
    for name in ["x", "y", "私号", "私号"] {
        let id = grave(&page(mini), name)["id"].str().to_string();
        assert_eq!(mini.ok(&["risk", "mark", &id, "source", "own"]), format!("已把「{name}」标记为自养\n"));
    }
    // 两遍：mbp 在 mini 前面，第二遍才收得到它标的
    sync();
    sync();
    let seen = |dev: &Device| {
        let cm = page(dev);
        ["x", "y", "私号"].map(|name| grave(&cm, name)["source"].str().to_string())
    };
    let kept = fsx::read_json(mini.cca.join("risk/local.json"))["marks"].clone();
    assert_eq!((seen(mini), kept.list().len()), (["own"; 3].map(String::from), 3), "标了就算数，标两次还是一条：{kept}");
    for (dev, x) in [(solo, "own"), (mbp, "own"), (other, "unknown")] {
        assert_eq!(seen(dev), [x, "unknown", "unknown"], "{}：x 是一队给的；{kept}", dev.name);
    }

    // 退出一队：它给的 z 移出账号列表，还记着是它给的，可是补标记的已经没法传给它
    let left = mbp.run(&["team-leave", "apply", &teams[0].0.id]);
    assert_eq!(left.code, 0, "{left:?}");
    mbp.run(&["risk"]);
    let said = mbp.ok(&["risk", "banned", "z@example.com"]);
    let hint = "不知道它来自哪个 Team，记录只留在这台设备上。选一下就会同步给那个 Team 的设备：cca risk mark z@example.com team <Team 名字>\n";
    assert!(said.starts_with("已把「z」标记为封号") && said.ends_with(hint), "{said}");
}

/// 服务器一次最多回 512 KB 的密文（server/limits.rs 的 cost_resp）：设备、账号多的 Team 一次回不完，同一轮里接着要，每个账号都收得到每台设备的；
/// 谁都没有变化的一轮不重写收到的那一份
fn a_big_team_arrives_in_one_round(t: &mut Ctx) {
    let d = t.tmp("cca-risk-big-");
    pki::make_cert(&d);
    let team = Team::new(&d);
    let srv = Server::fresh(&d, &team.root);
    let pin = pki::openssl_pin(d.join("cert.pem"));
    // 各用各的节点：不然启动前先问的是「和别的账号同一个出口」
    let mails: Vec<String> = (0..50).map(|i| format!("a{i:02}@example.com")).collect();
    let nodes = |key: &dyn Fn(&str) -> String| {
        let rows = mails.iter().enumerate().map(|(i, m)| (key(m), Value::from(format!("JP-{i:02}"))));
        Value::Obj(json::Obj::from_pairs(rows.collect()))
    };
    let key = |m: &str| format!("{}({m})", &m[..3]);
    let doc = team.doc(&srv.url(), &[&pin], &obj! { "accounts" => obj! { "claude" => nodes(&|m| m.to_string()) } });
    let devs = ["far-1", "far-2", "me"].map(|name| {
        let mut dev = Device::new(&d.join(name), name, &nodes(&key));
        enable_checks(&mut dev);
        dev.join_with(&team, &srv.url(), &[&pin], Some(&doc), None);
        dev
    });
    let [one, two, me] = &devs;
    team.only(srv.port, &[one, two, me]);

    // 每个账号都记满了（64 次出口、128 次会话），各标记过一个封了的
    let now = fleet::now();
    let hex = || crypto::token_hex(8);
    let slots = |n: usize, one: &dyn Fn(f64) -> Value| {
        let full = |m: &String| {
            let rows: Vec<Value> = (0..n).rev().map(|i| one(now - 60.0 - i as f64 * 3600.0)).collect();
            (format!("claude:{}", kit::sandbox::ident(m)), rows.into())
        };
        json::Obj::from_pairs(mails.iter().map(full).collect())
    };
    for dev in [one, two] {
        let exits = slots(64, &|at| {
            obj! {
                "at" => at, "ip_h" => "00", "net_h" => "00", "cc" => "US", "tz" => "America/Los_Angeles", "asn" => "AS64500 Example",
                "node" => "US-A", "ip_th" => hex(), "net_th" => hex(),
            }
        });
        let runs = slots(128, &|at| {
            obj! { "at" => at, "end" => at + 50.0, "repo_h" => "00", "cc" => "US", "ip_h" => "00", "print" => false, "repo_th" => hex() }
        });
        let tomb = obj! {
            "id" => hex(), "tool" => "claude", "acct_h" => hex(), "acct_th" => hex(), "team" => team.id.as_str(), "hint" => dev.name.as_str(),
            "banned_at" => now - 100.0, "by" => dev.name.as_str(), "requests" => 7,
        };
        std::fs::create_dir_all(dev.cca.join("risk")).unwrap();
        write_json(
            dev.cca.join("risk/local.json"),
            &obj! { "v" => 1, "exits" => exits, "runs" => runs, "tombstones" => kit::list![tomb] },
        );
        dev.ok(&["risk-sync", "force"]);
    }
    let stored = fsx::read_text(d.join("cost-slots.json")).len();
    assert!(stored > 640 * 1024, "一次回得完的话什么都没测到：{stored}");

    let file = me.cca.join("risk").join(format!("{}remote.json", me.lane()));
    let round = || {
        me.ok(&["risk-sync", "force"]);
        (std::fs::metadata(&file).unwrap().modified().unwrap(), fsx::read_json(&file))
    };
    let (at, got) = round();
    for m in &mails {
        let devs = got["accounts"][format!("claude:{m}").as_str()].list();
        let full = |x: &Value| (x["exits"].list().len(), x["runs"].list().len()) == (64, 128);
        assert!(devs.len() == 2 && devs.iter().all(full), "{m} 只有 {} 台设备的", devs.len());
    }
    assert_eq!(got["tombstones"].list().len(), 2);
    // 排在最后的那个账号：别的设备一分钟前还在美国用它，这台设备从日本启动
    let pf = me.ok(&["risk-preflight", "cli", &key(&mails[49]), "203.0.113.88", "{\"countryCode\":\"JP\"}", "", "", "--"]);
    assert_eq!(
        (eval_sh_var(&pf, "RK_STATE").as_str(), eval_sh_var(&pf, "RK_CODE").as_str()),
        ("ask", "risk_impossible_travel"),
        "{pf}"
    );
    // 又传了一次，内容没变（服务器把刚传的排在前面）
    one.ok(&["risk-sync", "force"]);
    assert_eq!(round().0, at, "谁都没有变化");
}

/// 墓碑页上叫 name 的那一个（已封号的）
fn grave(cm: &Value, name: &str) -> Value {
    cm["tombs"].list().iter().find(|x| x["name"].str() == name).cloned().unwrap_or_else(|| panic!("没有 {name}：{cm}"))
}

fn row_count(cm: &Value, k: &str) -> usize {
    cm[k].list().len()
}

/// 手机远程启动（默认直接启动；打开启动前的检查以后 `LAUNCH` -> `risk_confirm` / `risk_blocked` -> 带 `"g"` 授权重试放行）与远程管理（`MANAGE` `risk_set` / `risk_unmute` / `risk_ban` / `risk_unban`）
fn remote_launch_and_manage_risk_flow(t: &mut Ctx) {
    let fx = Base::new(t);
    let (mut a, b) = (fx.device("box"), fx.device("phone"));
    enable_risk(&mut a);
    // box 上放两个共用节点 US-A 的官方账号：alice 与 bob（触发同工具出口撞车 risk_exit_collision）
    let mut tab = fsx::read_json(a.cca.join("accounts.json"));
    tab.as_obj_mut().unwrap().insert("副号(bob@example.com)", "US-A");
    fsx::write_json(a.cca.join("accounts.json"), &tab);
    a.login_as(Some("uuid-alice"), Device::KEY);
    a.login_as(Some("uuid-bob"), "副号(bob@example.com)");
    fx.machines(&[&a, &b]);

    // 建好手机配对并开启 launch + manage
    let mut peer = SpecPeer::new(&fx, &b);
    let mut p = Popen::spawn(&mut relay::helper_cmd(&a, &["remote-pair-show"]));
    let line = p.out_line();
    peer.join(line.split_whitespace().nth(1).expect("配对码"));
    let (rc, _, said) = p.communicate(secs(60));
    assert_eq!(rc, 0, "{said}");
    let peers_f = a.cca.join("remote").join("peers.json");
    let mut pj = fsx::read_json(&peers_f);
    pj.as_obj_mut()
        .and_then(|o| o.get_mut("peers"))
        .and_then(|p| p.as_obj_mut())
        .and_then(|p| p.get_mut(&peer.pid))
        .and_then(|r| r.as_obj_mut())
        .unwrap()
        .insert("web", true);
    fsx::write_json(&peers_f, &pj);
    a.ok(&["remote-allow", &peer.pid, "control"]);
    a.ok(&["remote-allow", &peer.pid, "launch", "on"]);
    a.ok(&["remote-allow", &peer.pid, "manage", "on"]);

    let work = relay::work(&a);
    let out = a.ok(&["remote-template", "add", "风控远程测试", "claude", work.to_str().unwrap(), "--"]);
    let tid = out.trim_end_matches('\n').split('\t').next().unwrap().to_string();
    let tdoc = parsed(&a.ok(&["remote-template", "list", "--json"]));
    let tdigest = tdoc["templates"].list().iter().find(|x| x["id"].str() == tid).unwrap()["digest"].str().to_string();

    let cca_self = a.home.join("cca-self");
    fsx::write_script(
        &cca_self,
        &format!(
            "#!/bin/sh\ncase \"${{1:-}}\" in\n  @*) exec \"{}\" \"$@\" ;;\n  _*) exit 0 ;;\n  *) export CCA_HELPER=\"{}\"; exec /bin/bash \"{}\" \"$@\" ;;\nesac\n",
            relay::client(&a).display(),
            relay::helper(&a).display(),
            kit::harness::repo().join("cca").display(),
        ),
    );
    let mut cmd = relay::helper_cmd(&a, &["remote-launcher", "serve"]);
    cmd.env("CCA_SELF", &cca_self).env("CCA_HEADLESS_LINGER", "0.1");
    let mut l = Popen::spawn(relay::quick_joins(&mut cmd));
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher());
    let alice_tag = doc["accounts"].list().iter().find(|x| x["n"].str() == "alice").unwrap()["i"].str().to_string();
    let bob_tag = doc["accounts"].list().iter().find(|x| x["n"].str() == "副号").unwrap()["i"].str().to_string();

    let manage = |req: Value| -> Value {
        relay::join_gap();
        peer.manage(&lsid, &req)
    };
    // 起来了的会话：等它登记好，结束掉
    let ended = |got: &Value| {
        assert_eq!(got["ok"].as_bool(), Some(true), "{got}");
        let sid = got["sid"].str().to_string();
        wait_for("会话登记", secs(20), || {
            let list = parsed(&a.ok(&["remote-list", "--local", "--json"]));
            list["sessions"].list().iter().any(|s| s["id"].str() == sid).then_some(())
        });
        a.ok(&["remote-end", &sid[..8]]);
    };

    // 1. 启动前的检查默认关着：两个账号共用一个节点，手机发起的 LAUNCH 也直接启动
    let ask1 = obj! { "v" => 1, "t" => tid.as_str(), "h" => tdigest.as_str(), "c" => 120, "r" => 30, "a" => alice_tag.as_str() };
    ended(&peer.launch(&lsid, &ask1));

    // 在手机上打开它，再发起（不带 g）：命中同工具出口撞车 -> 返回 code="risk_confirm" 与选项授权令牌
    let m_on = manage(obj! { "v" => 1, "op" => "risk_set", "i" => "intercept", "on" => true });
    assert_eq!((m_on["ok"].as_bool(), m_on["text"].str()), (Some(true), "启动前会检查风险，发现问题先问你"), "{m_on}");
    relay::join_gap();
    let got1 = peer.launch(&lsid, &ask1);
    assert_eq!((got1["ok"].as_bool(), got1["code"].str()), (Some(false), "risk_confirm"), "{got1}");
    assert_eq!(got1["risk"]["how"].str(), "建议给每个账号分配不同的节点", "手机上没有终端，不写命令：{got1}");
    let choices = got1["risk"]["choices"].list();
    assert!(!choices.is_empty(), "{got1}");
    let grant = choices[0]["grant"].str().to_string();
    assert!(grant.starts_with("risk_conflict:"), "{grant}");

    // 手机用户在弹窗确认后带 `"g": grant` 重试 LAUNCH -> 成功创建无头会话
    relay::join_gap();
    let ask2 = obj! {
        "v" => 1, "t" => tid.as_str(), "h" => tdigest.as_str(), "c" => 120, "r" => 30,
        "a" => alice_tag.as_str(), "g" => grant.as_str(),
    };
    ended(&peer.launch(&lsid, &ask2));

    // 2. 手机远程管理（MANAGE）：risk_set、risk_unmute、risk_ban、烧毁出口 risk_blocked、risk_unban
    let m_set = manage(obj! { "v" => 1, "op" => "risk_set", "i" => "cooldown", "x" => 15 });
    assert_eq!(m_set["ok"].as_bool(), Some(true), "{m_set}");
    assert_eq!(a.config()["risk"]["cooldown"].i64(), 15);
    // 哪种工具的账号查：一种工具一个开关，不认得的不动
    let m_codex = manage(obj! { "v" => 1, "op" => "risk_set", "i" => "codex", "on" => true });
    assert_eq!(m_codex["ok"].as_bool(), Some(true), "{m_codex}");
    let m_claude = manage(obj! { "v" => 1, "op" => "risk_set", "i" => "claude", "on" => false });
    assert_eq!(m_claude["ok"].as_bool(), Some(true), "{m_claude}");
    let m_quiet = manage(obj! { "v" => 1, "op" => "risk_set", "i" => "safeguard", "on" => false });
    assert_eq!(
        (m_quiet["ok"].as_bool(), m_quiet["text"].str()),
        (Some(true), "触发 SafeGuard 后不再提醒，次数照样统计"),
        "{m_quiet}"
    );
    let m_vim = manage(obj! { "v" => 1, "op" => "risk_set", "i" => "vim", "on" => true });
    assert_eq!((m_vim["ok"].as_bool(), m_vim["code"].str()), (Some(false), "bad"), "{m_vim}");
    let all = obj! { "intercept" => true, "cooldown" => 15, "codex" => true, "claude" => false, "safeguard" => false };
    assert_eq!(a.config()["risk"], all);
    let m_def = manage(obj! { "v" => 1, "op" => "risk_set", "i" => "default" });
    assert_eq!(m_def["ok"].as_bool(), Some(true), "{m_def}");
    assert_eq!(a.config().get("risk"), None);
    let m_unmute = manage(obj! { "v" => 1, "op" => "risk_unmute", "n" => "all" });
    assert_eq!(m_unmute["ok"].as_bool(), Some(true), "{m_unmute}");

    // 「Claude 墓碑」页上不在用了的账号的编号（不管还在不在账号表里）
    let id_of = |email: &str| kit::sandbox::ident(email);
    let tag = |email: &str| {
        let msg = format!("cca-remote/v1/usage\0tomb\0{}", id_of(email));
        crypto::hex(&crypto::hmac_sha256(&peer.p, msg.as_bytes()))[..16].to_string()
    };
    let mark = |a: &str, i: &str, m: &str| manage(obj! { "v" => 1, "op" => "risk_mark", "a" => a, "i" => i, "m" => m });

    // 手机上将 bob 标记为封号墓碑 -> US-A 成为烧毁出口 -> 手机再启动同在 US-A 的 alice 命中硬阻断 risk_blocked（带 grant 也不放行）
    let m_ban = manage(obj! { "v" => 1, "op" => "risk_ban", "a" => bob_tag.as_str() });
    assert_eq!(m_ban["ok"].as_bool(), Some(true), "{m_ban}");

    relay::join_gap();
    let got_blocked = peer.launch(&lsid, &ask2);
    assert_eq!((got_blocked["ok"].as_bool(), got_blocked["code"].str()), (Some(false), "risk_blocked"), "{got_blocked}");
    let why = got_blocked["text"].str();
    assert!(why.ends_with("标错了的话，撤销它的封号标记") && !why.contains("cca"), "手机上没有终端，不写命令：{got_blocked}");

    // 封了、还在账号表里的也在「已封号」那一节，照那一页的编号标来源
    let m_bob = mark(&tag("bob@example.com"), "source", "bought");
    assert_eq!((m_bob["ok"].as_bool(), m_bob["text"].str()), (Some(true), "已把「副号」标记为外采"), "{m_bob}");

    let tombs = parsed(&a.ok(&["risk", "--json"]))["tools"].list()[0]["tombstones"].list().to_vec();
    assert_eq!(tombs.len(), 1);
    let tomb_id = tombs[0]["id"].str().to_string();

    // 手机按墓碑编号撤销封号墓碑（risk_unban）
    let m_unban = manage(obj! { "v" => 1, "op" => "risk_unban", "k" => "claude", "n" => &tomb_id[..8] });
    assert_eq!(m_unban["ok"].as_bool(), Some(true), "{m_unban}");
    assert_eq!(parsed(&a.ok(&["risk", "--json"]))["active_tombstones"].i64(), 0);

    // 3. 「Claude 墓碑」页上已移出或删除的也能标记：手机给的是那一页上的编号，只认这个配对看得到的（别的 Team 给过的不认）；
    // 只算进统计，同在 US-A 的 alice 照样能启动
    let (own, other) = ("old@example.com", "elsewhere@example.com");
    a.config_edit(|c| {
        c.insert(
            "parked",
            obj! {
                id_of(own).as_str() => obj! { "key" => format!("老号({own})"), "node" => "US-A" },
                id_of(other).as_str() => obj! { "key" => format!("别处的({other})"), "node" => "US-A", "team" => "cd".repeat(16) },
            },
        );
    });
    let page = || parsed(&a.ok(&["risk", "cemetery", "--json"]));
    assert_eq!((page()["retired_accounts"].i64(), page()["banned_accounts"].i64()), (2, 0));
    let m_other = manage(obj! { "v" => 1, "op" => "risk_ban", "a" => tag(other).as_str() });
    assert_eq!((m_other["ok"].as_bool(), m_other["code"].str()), (Some(false), "no_account"), "{m_other}");
    let m_late = manage(obj! { "v" => 1, "op" => "risk_ban", "a" => tag(own).as_str() });
    assert_eq!(m_late["ok"].as_bool(), Some(true), "{m_late}");
    assert!(m_late["text"].str().starts_with("已把「老号」标记为封号") && !m_late.compact().contains('@'), "{m_late}");
    let cm = page();
    let x = &cm["tombs"][0];
    assert_eq!((cm["banned_accounts"].i64(), x["email"].str(), x["protected"].as_bool()), (1, own, Some(false)), "{cm}");
    let pf = a.ok(&["risk-preflight", "cli", Device::KEY, "", "", "", "", "--"]);
    assert_ne!(eval_sh_var(&pf, "RK_STATE"), "hard_block", "{pf}");

    // 标记套餐、来源：不在账号表里的照那一页上的编号，在用的照账号的编号；别的 Team 给过的、别的工具的不认；回的话里没有邮箱
    let m_plan = mark(&tag(own), "plan", "max");
    assert_eq!((m_plan["ok"].as_bool(), m_plan["text"].str()), (Some(true), "已把「老号」标记为 Max"), "{m_plan}");
    let m_src = mark(&alice_tag, "source", "own");
    assert_eq!((m_src["ok"].as_bool(), m_src["text"].str()), (Some(true), "已把「alice」标记为自养"), "{m_src}");
    let cm = page();
    let (gone, live) = (&cm["tombs"][0], cm["active"].list().iter().find(|x| x["name"].str() == "alice").unwrap());
    assert_eq!(
        (gone["plan"].str(), gone["plan_tier"].str(), gone["plan_marked"].as_bool()),
        ("Max", "advanced", Some(true)),
        "{gone}"
    );
    assert_eq!((live["source"].str(), gone["source"].str()), ("own", "unknown"), "{cm}");
    let m_clear = mark(&tag(own), "plan", "default");
    assert_eq!((m_clear["ok"].as_bool(), page()["tombs"][0]["plan"].str()), (Some(true), ""), "{m_clear}");
    // 不知道来自哪个 Team 的：手机上选配对的这个，再清掉
    let team = || page()["tombs"][0]["team"].clone();
    assert_eq!((page()["tombs"][0]["team_markable"].as_bool(), team()), (Some(true), Value::Null));
    let m_team = mark(&tag(own), "team", "this");
    let said = format!("已把「老号」归到 Team「{}」，它的封号记录、套餐和来源会同步给这个 Team 的设备", fx.team.name);
    assert_eq!(
        (m_team["ok"].as_bool(), m_team["text"].str(), team().str()),
        (Some(true), said.as_str(), fx.team.id.as_str()),
        "{m_team}"
    );
    let m_none = mark(&tag(own), "team", "default");
    assert_eq!((m_none["ok"].as_bool(), team()), (Some(true), Value::Null), "{m_none}");
    for (a, i, m, why) in [
        (tag(other).as_str(), "plan", "pro", "no_account"),
        (tag(own).as_str(), "plan", "own", "bad"),
        ("", "plan", "pro", "bad"),
        (tag(own).as_str(), "team", fx.team.id.as_str(), "bad"),
        (alice_tag.as_str(), "team", "this", "unsupported"),
    ] {
        let no = mark(a, i, m);
        assert_eq!((no["ok"].as_bool(), no["code"].str()), (Some(false), why), "{i} {m}：{no}");
    }

    let m_undo = manage(obj! { "v" => 1, "op" => "risk_unban", "k" => "claude", "n" => x["tombstone_id"].str() });
    assert_eq!((m_undo["ok"].as_bool(), page()["banned_accounts"].i64()), (Some(true), 0), "{m_undo}");

    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
    a.sweep();
    let pat = format!("{}.*remote-status", regex::escape(a.home.to_str().unwrap()));
    wait_for("后台 remote-status 结束", secs(15), || relay::pgrep(&pat).is_empty().then_some(()));
}

/// 后台无头进程（并行评审 `CCA_REVIEWER`、iPhone 登录辅助 `CCA_IOS_HELPER`、多账号协作队员 `CCA_SWARM_WORKER` 及无头宿主 `CCA_REMOTE_HOSTED`）
/// 无交互终端应答 `consent_choose`：跳过出口撞车、跨设备在线、同仓切号等 `ask` 软询问且不向 `.err` 打 `idle` 横幅，但封号墓碑与烧毁出口硬阻断照常拦截
fn headless_helpers_skip_soft_asks_but_keep_hard_blocks(t: &mut Ctx) {
    let d = t.tmp("cca-risk-headless-");
    let acc1 = "甲(alice@example.com)";
    let acc2 = "乙(bob@example.com)";
    let mut dev = Device::new(&d.join("box"), "box", &obj! { Device::KEY => "US-B" });
    enable_checks(&mut dev);
    write_json(dev.cca.join("codex.json"), &obj! { acc1 => "US-A", acc2 => "US-A" });
    write_health_for(&dev, "codex", acc1, "US-A", "198.51.100.73", "US", "America/Los_Angeles");
    write_health_for(&dev, "codex", acc2, "US-A", "198.51.100.73", "US", "America/Los_Angeles");

    let repo = d.join("review-repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    let online_file = d.join("online.json");
    write_json(
        &online_file,
        &obj! {
            "team" => true,
            "reachable" => true,
            "peers" => kit::list![
                obj! { "fp" => "peer-busy-0001", "name" => "MacBook", "state" => "in_use" },
                obj! { "fp" => "peer-idle-0002", "name" => "iMac", "state" => "idle" },
            ],
        },
    );
    let online_arg = online_file.to_str().unwrap();

    dev.ok(&["risk", "set", "codex", "on"]); // 默认只检测 Claude：打开了才有软询问可跳过

    let run_codex = |argv: &[&str], env: &[(&str, &str)]| -> String {
        let mut cmd = dev.cmd(argv);
        cmd.cwd(&repo).env("CCA_TOOL", "codex").envs(env.iter().copied());
        let r = kit::sandbox::ran(&mut cmd);
        assert_eq!(r.code, 0, "{argv:?} failed: {}{}", r.out, r.err);
        r.out
    };
    run_codex(&["risk-record", "start", acc1], &[]);
    run_codex(&["risk-record", "end", acc1], &[]);

    // 1. 普通 CLI 调用：命中同工具出口撞车 ask，并附带另一台设备闲置提醒
    let pf_plain = run_codex(
        &["risk-preflight", "cli", acc2, "198.51.100.73", "{\"countryCode\":\"US\"}", online_arg, "", "--", "app-server"],
        &[],
    );
    assert_eq!(eval_sh_var(&pf_plain, "RK_STATE"), "ask", "{pf_plain}");
    assert_eq!(eval_sh_var(&pf_plain, "RK_CODE"), "risk_exit_collision", "{pf_plain}");
    assert!(pf_plain.contains("上还开着会话"), "普通会话应保留 idle 横幅：{pf_plain}");

    // 2. 切出 bash 的事件 / consent_choose / risk_preflight，在非交互管道里直接对测真实 bash + cca-core 行为
    let bash_script = d.join("run_risk_pf.sh");
    let gui_fns = kit::cca_src::between("jstr() {", "\nASK_JXA=");
    let pf_fn = kit::cca_src::between("risk_preflight() {", "\nexit_tz_pick() {");
    fsx::write(
        &bash_script,
        format!(
            concat!(
                "#!/bin/bash\n",
                "C_0='' C_Y='' TOOL=codex CMD='cca codex' ACC_KIND=official\n",
                "say() {{ printf '%s\\n' \"$*\" >&2; }}\n",
                "info() {{ printf 'i %s\\n' \"$*\" >&2; }}\n",
                "warn() {{ printf '! %s\\n' \"$*\" >&2; }}\n",
                "interactive() {{ return 1; }}\n",
                "risk_view_cleanup() {{ :; }}\n",
                "py() {{ CCA_TOOL=codex \"{}\" \"$@\"; }}\n",
                "{}\n",
                "RISK_REWRITTEN=\"\" RISK_ARGS=() RISK_OK=\"${{CCA_RISK_OK:-}}\"\n",
                "{}\n",
                "risk_preflight cli -- app-server\n",
            ),
            kit::harness::helper().display(),
            gui_fns,
            pf_fn,
        ),
    );
    let run_bash_pf = |acc_key: &str, extra_env: &[(&str, &str)]| -> (i32, String, String) {
        let ev = d.join("pf.ev");
        let _ = std::fs::remove_file(&ev);
        fsx::write(&ev, "");
        let mut cmd = kit::proc::Cmd::new("/bin/bash");
        cmd.arg(&bash_script)
            .cwd(&repo)
            .env("HOME", &dev.home)
            .env("CCA_HOME", &dev.cca)
            .env("CCA_EVENTS", &ev)
            .env("ACC_KEY", acc_key)
            .env("COFFEE_IP", "198.51.100.73")
            .env("COFFEE_RISK", "{\"countryCode\":\"US\"}")
            .env("RISK_VIEW_TMP", online_arg)
            .envs(extra_env.iter().copied());
        let r = kit::sandbox::ran(&mut cmd);
        (r.code, r.err, fsx::read_text(&ev))
    };

    // 非交互且无后台辅助标记：复现之前 `consent_choose` 返回 2 -> `没有启动，要你先确认：…`
    let (rc0, err0, ev0) = run_bash_pf(acc2, &[]);
    assert_eq!(rc0, 1, "err={err0} ev={ev0}");
    assert!(err0.contains("要你先确认"), "{err0}");
    assert!(ev0.contains("\"ev\":\"consent\"") && ev0.contains("\"code\":\"risk_exit_collision\""), "{ev0}");

    // 图形界面照事件给的授权重跑（授权是逗号隔开的一串）：节点的名字里有逗号、空格的也对得上，同意过的不再问，接着问下一样
    let table = dev.cca.join("codex.json");
    let same_ip = fsx::read_json(&table);
    write_json(&table, &obj! { acc1 => "美国 01, 备用", acc2 => "美国 01, 备用" });
    let mut grants: Vec<String> = Vec::new();
    for code in ["risk_exit_collision", "risk_cross_device", "risk_repo_handoff"] {
        let (rc, err, ev) = run_bash_pf(acc2, &[("COFFEE_IP", ""), ("COFFEE_RISK", ""), ("CCA_GRANT", &grants.join(","))]);
        let evs: Vec<Value> = ev.lines().map(parsed).collect();
        assert_eq!((rc, evs.len(), evs[1]["code"].str()), (1, 2, code), "err={err} ev={ev}");
        assert!(code != "risk_exit_collision" || err.contains("用的是同一个节点（美国 01, 备用）"), "{err}");
        grants.push(evs[0]["grant"].str().to_string());
    }
    let (rc, err, ev) = run_bash_pf(acc2, &[("COFFEE_IP", ""), ("COFFEE_RISK", ""), ("CCA_GRANT", &grants.join(","))]);
    assert_eq!((rc, ev.as_str()), (0, ""), "{grants:?}：{err}");
    write_json(&table, &same_ip);

    // 三种后台无头辅助进程：辅助程序直接回 ok 且清空 idle 横幅，bash 退出 0、`.err` 与 `.ev` 全空
    for flag in [("CCA_REVIEWER", "125019d4"), ("CCA_IOS_HELPER", "125019d4"), ("CCA_SWARM_WORKER", "sw:w1")] {
        let pf = run_codex(
            &["risk-preflight", "cli", acc2, "198.51.100.73", "{\"countryCode\":\"US\"}", online_arg, "", "--", "app-server"],
            &[flag],
        );
        assert_eq!(eval_sh_var(&pf, "RK_STATE"), "ok", "{flag:?} 应跳过软询问：{pf}");
        assert!(pf.contains("RK_WARNS=()"), "{flag:?} 不得输出污染 .err 的 idle 横幅：{pf}");

        let (rc, err, ev) = run_bash_pf(acc2, &[flag]);
        assert_eq!((rc, err.as_str(), ev.as_str()), (0, "", ""), "{flag:?} 应安静放行");
    }
    // 无头远程宿主（启动器起宿主前已问过）：bash 侧同样跳过 ask 不再二次阻断
    let (rc_hosted, _, ev_hosted) = run_bash_pf(acc2, &[("CCA_REMOTE_HOSTED", "0123456789abcdef")]);
    assert_eq!((rc_hosted, ev_hosted.as_str()), (0, ""));

    // 3. 硬阻断（自身封号墓碑与烧毁出口）：任何后台辅助标记都绝不放行
    run_codex(&["risk", "banned", "甲"], &[]);
    let (rc_self, err_self, ev_self) = run_bash_pf(acc1, &[("CCA_REVIEWER", "125019d4")]);
    assert_eq!(rc_self, 1, "err={err_self} ev={ev_self}");
    assert!(ev_self.contains("\"code\":\"risk_account_banned\""), "{ev_self}");

    for flag in [
        ("CCA_REVIEWER", "125019d4"),
        ("CCA_IOS_HELPER", "125019d4"),
        ("CCA_SWARM_WORKER", "sw:w1"),
        ("CCA_REMOTE_HOSTED", "0123456789abcdef"),
    ] {
        let (rc_burn, err_burn, ev_burn) = run_bash_pf(acc2, &[flag]);
        assert_eq!(rc_burn, 1, "{flag:?} 不得绕过烧毁出口强拦：err={err_burn} ev={ev_burn}");
        assert!(ev_burn.contains("\"code\":\"risk_burned_exit\""), "{flag:?} ev={ev_burn}");
    }
}

/// 触发 SafeGuard 以后的提醒：启动前在终端里说一句（不拦、不问，第三方 API 账号也说），`cca ls` 里那个账号后面、`cca risk` 里各一句。和检测哪些账号、
/// 启动前检不检查没有关系；没人看着的会话不说；`cca risk set safeguard off` 以后都不说，次数照样统计
fn safeguard_reminders(t: &mut Ctx) {
    let d = t.tmp("cca-risk-safeguard-");
    let bob = "bob(bob@example.com)";
    let gw = obj! { "base_url" => "https://api.example.com/anthropic", "node" => "", "id" => "gw" };
    let mut dev = Device::new(&d.join("box"), "box", &obj! { Device::KEY => "US-A", bob => "US-B", "gw" => gw });
    enable_risk(&mut dev);
    dev.env.insert("TZ".to_string(), fleet::noon_tz());
    dev.login(Some("uuid-alice"));
    dev.login_as(Some("uuid-bob"), bob);
    dev.ok(&["risk", "set", "claude", "off"]);
    let ago = |secs: f64| ((fleet::now() - secs) * 1000.0) as i64;
    safeguard::session(&dev.home, "s-alice", Some("uuid-alice"), &[ago(600.0), ago(120.0)]);
    safeguard::session(&dev.home, "s-bob", Some("uuid-bob"), &[ago(7200.0)]);
    let marks = dev.cca.join("accounts").join(kit::sandbox::ident("gw"));
    std::fs::create_dir_all(&marks).unwrap();
    fsx::write(
        marks.join("sessions.jsonl"),
        format!("{{\"sid\":\"sess-gw0\",\"at\":{},\"source\":\"startup\"}}\n", fleet::now() - 300.0),
    );
    safeguard::session(&dev.home, "sess-gw0", None, &[ago(60.0)]);
    dev.cost_sync(true);

    // 启动前要说的那几句
    let warns = |key: &str, env: &[(&str, &str)]| -> String {
        let out = dev.ok_with(&["risk-preflight", "cli", key, "", "", "", "", "--", "--model", "x"], "", env);
        assert_eq!(eval_sh_var(&out, "RK_STATE"), "ok", "只提醒，不拦、不问：{out}");
        assert!(out.contains("RK_ARGS=(--model x)"), "{out}");
        eval_sh_var(&out, "RK_WARNS")
    };
    let says = |text: &str, want: &str| assert!(regex::Regex::new(want).unwrap().is_match(text), "没有「{want}」：{text}");
    let clock = "建议停到 [0-9]{2}:[0-9]{2}";
    says(
        &warns(Device::KEY, &[]),
        &format!("「alice」触发了 SafeGuard，今天第 2 次，{clock} 再用；别把同样的内容再发一遍，换个说法或者开一个新会话"),
    );
    says(&warns("gw", &[]), &format!("「gw」触发了 SafeGuard，今天第 1 次，{clock} 再用"));
    assert_eq!(warns(bob, &[]), "()", "两小时以前的那一次：建议停的 15 分钟早过了");
    for flag in ["CCA_REVIEWER", "CCA_IOS_HELPER", "CCA_SWARM_WORKER"] {
        assert_eq!(warns(Device::KEY, &[(flag, "x")]), "()", "{flag}：没人看着");
    }

    // 列表里那个账号后面、报告里
    let listed = |env: &[(&str, &str)]| dev.ok_with(&["rows", "140"], "", env);
    let quiet = listed(&[("CCA_RISK", "off")]);
    assert_eq!(listed(&[]).matches("触发 SafeGuard，建议停到").count(), 2, "alice 和 gw：{}", listed(&[]));
    let report = || dev.ok(&["risk"]);
    says(&report(), &format!("触发 SafeGuard：今天 2 次 · 本周 2 次 · 本月 2 次 · 历史 2 次，{clock}（cca risk safeguard）"));
    says(&report(), "触发 SafeGuard：今天 1 次 · 本周 1 次 · 本月 1 次 · 历史 1 次（cca risk safeguard）");

    // 关掉提醒：都不说了，次数还在；默认是开的，打开、恢复默认以后不写进 config.json
    let conf = || dev.config().get("risk").cloned();
    assert_eq!(dev.ok(&["risk", "set", "safeguard", "off"]), "触发 SafeGuard 后不再提醒，次数照样统计\n");
    assert_eq!(conf(), Some(obj! { "claude" => false, "safeguard" => false }));
    assert_eq!((warns(Device::KEY, &[]).as_str(), listed(&[])), ("()", quiet));
    says(&report(), "触发 SafeGuard：今天 2 次 · 本周 2 次 · 本月 2 次 · 历史 2 次（cca risk safeguard）");
    says(&dev.ok(&["risk", "set"]), "触发 SafeGuard 后提醒（safeguard）：off（默认 on");
    assert_eq!(dev.ok(&["risk", "set", "safeguard", "on"]), "触发 SafeGuard 后会提醒：越频繁，建议停得越久\n");
    assert_eq!(conf(), Some(obj! { "claude" => false }));
    dev.ok(&["risk", "set", "safeguard", "off"]);
    dev.ok(&["risk", "set", "default"]);
    assert_eq!(conf(), None);
    says(&warns(Device::KEY, &[]), "今天第 2 次");
}

/// Claude 墓碑（`cca risk cemetery`、`gui-state` 的 `cemetery`、放给手机的那一份）：标记过已封号的才算封了，移出、删除的另外列；说不出用了多久的
/// 不当成 0；账号删掉、用量过期以后，封号记录里还有当时记下的；第三方 API 账号、Codex 的不算；手机上没有邮箱
fn claude_cemetery_cli_app_and_phone(t: &mut Ctx) {
    let fx = Base::new(t);
    let (mut dev, phone_box) = (fx.device("box"), fx.device("phone"));
    enable_risk(&mut dev);
    dev.env.remove("CCA_COST");

    let now_h = fleet::now() as i64 / 3600 * 3600;
    let ago = |hours: i64| now_h - hours * 3600;
    let (alice, carol, api) = (Device::KEY, "carol@example.com", "接口(api)");
    let (banned, parked, codex) = ("弃卒(banned@example.com)", "队退(parked@example.com)", "C号(cx@example.com)");
    let listed = |more: &[&str]| {
        let mut all = json::Obj::new();
        for (k, node) in [(alice, "US-A"), (carol, "US-B")].into_iter().chain(more.iter().map(|k| (*k, "US-BURN"))) {
            all.insert(k, node);
        }
        all.insert(api, obj! { "base_url" => "https://api.example.com/anthropic" });
        write_json(dev.cca.join("accounts.json"), &all.into());
    };
    listed(&[banned]);
    write_json(dev.cca.join("codex.json"), &obj! { codex => "US-C" });

    // 折合金额统计好的（cost/local.json）：谁在哪个小时花了多少（百万分之一美元）、几次请求。carol 一次也没用过
    let used = [
        ("claude:u-alice-0001", "alice@example.com", vec![(18 * 24, 12_500_000, 12), (2, 500_000, 1)]),
        ("claude:u-banned-0001", "banned@example.com", vec![(28, 45_000_000, 45), (3, 5_000_000, 5)]),
        ("claude:u-parked-0001", "parked@example.com", vec![(80, 10_000_000, 10), (8, 5_000_000, 5)]),
        ("claude:u-vet-000001", "rawvet@example.com", vec![(24 * 24, 120_000_000, 100), (5 * 24, 80_000_000, 80)]),
        ("claude:api.12345678", "", vec![(48, 999_000_000, 999)]),
        ("codex:u-codex-0001", "cx@example.com", vec![(48, 88_000_000, 88)]),
    ];
    let ledger = |skip: &str| {
        let (mut who, mut acc, mut managed) = (json::Obj::new(), json::Obj::new(), json::Obj::new());
        managed.insert("claude:carol@example.com", 1);
        for (ident, email, hours) in &used {
            if !email.is_empty() {
                who.insert(*ident, *email);
                managed.insert(format!("{}:{email}", ident.split(':').next().unwrap()), 1);
            }
            if *ident != skip {
                let rows = hours.iter().map(|(h, micro, n)| (ago(*h).to_string(), kit::list![*micro, *n, 0, 0, 0, 0, 0]));
                acc.insert(*ident, json::Obj::from_pairs(rows.collect()));
            }
        }
        write_json(dev.cca.join("cost/local.json"), &obj! { "v" => 1, "who" => who, "acc" => acc, "managed" => managed });
    };
    ledger("");

    // 一个标记成已封号，然后从账号表里删掉、它的用量也过期了；一个 Codex 的也标记了；一个移出了账号表（登录信息还留着）；rawvet 早就删掉了
    dev.ok(&["risk", "banned", "弃卒"]);
    dev.ok_with(&["risk", "banned", "C号"], "", &[("CCA_TOOL", "codex")]);
    listed(&[]);
    ledger("claude:u-banned-0001");
    let parked_id = dev.acct(parked).file_name().unwrap().to_string_lossy().to_string();
    dev.config_edit(|c| {
        c.insert("parked", obj! { parked_id.as_str() => obj! { "key" => parked, "node" => "US-C" } });
    });

    let app = || parsed(&dev.ok_with(&["gui-state"], "", &[("CCA_RO", "1")]))["cemetery"].clone();
    let cm = app();
    let cli = parsed(&dev.ok(&["risk", "cemetery", "--json"]));
    assert_eq!((cli["kind"].str(), cli["tombs"].compact()), ("cemetery", cm["tombs"].compact()), "命令行的和 App 的一样");
    let n = |k: &str| cm[k].i64();
    assert_eq!(
        (n("total_accounts"), n("active_accounts"), n("banned_accounts"), n("retired_accounts"), n("unknown_accounts")),
        (5, 2, 1, 2, 0),
        "{cm}"
    );
    let names = |k: &str| cm[k].list().iter().map(|x| x["name"].str().to_string()).collect::<Vec<_>>();
    assert_eq!(names("active"), ["alice", "carol@example.com"], "用得久的在前，没用过的在最后");
    assert_eq!((names("tombs"), names("retired")), (vec!["弃卒".to_string()], vec!["队退".into(), "rawvet@example.com".into()]));
    let (tomb, idle) = (&cm["tombs"][0], &cm["active"][1]);
    assert_eq!(
        (tomb["born_epoch"].i64(), tomb["end_epoch"].i64(), tomb["lifespan_secs"].i64()),
        (ago(28), ago(2), 26 * 3600),
        "{tomb}"
    );
    assert_eq!((tomb["usd"].f64(), tomb["requests"].i64()), (50.0, 50), "删掉、用量过期以后还说得出花了多少：{tomb}");
    assert_eq!(
        (tomb["under_48h"].as_bool(), tomb["protected"].as_bool(), tomb["key"].is_null()),
        (Some(true), Some(true), true),
        "{tomb}"
    );
    assert!(
        idle["born_epoch"].is_null() && idle["age_secs"].is_null() && idle["requests"].i64() == 0,
        "没有使用记录的不写成 0：{idle}"
    );
    let status = |i: usize| (cm["retired"][i]["status"].str(), cm["retired"][i]["under_48h"].as_bool());
    assert_eq!((status(0), status(1)), (("parked", Some(false)), ("removed", Some(false))), "{cm}");
    // 移出、删除的不算封了：48 小时那时在用过的 4 个里封了 1 个；没有账号用到过 30 天
    assert_eq!((n("early_accounts"), cm["early_pct"].f64(), n("median_lifespan_secs")), (1, 100.0, 26 * 3600), "{cm}");
    assert_eq!((cm["survival_48h_pct"].f64(), cm["survival_14d_pct"].f64()), (75.0, 75.0), "{cm}");
    assert!(cm["survival_30d_pct"].is_null(), "{cm}");
    assert_eq!((cm["banned_usd"].f64(), n("banned_requests")), (50.0, 50), "只有封了的：不含移出删除的、API 的、Codex 的");

    let said = dev.ok(&["risk", "cemetery"]);
    for want in [
        "Claude 账号：2 个在用 · 1 个已封号；另有 2 个已移出或删除，不算封号",
        "存活率：48 小时 75% · 7 天 75% · 14 天 75% · 30 天 —",
        "48 小时内被封：1 个，占已封号的 100%\n  被封前用了多久：1 天 2 小时\n",
        "已封号（1）：\n  弃卒",
        "已移出或删除（2）：\n  队退（parked@example.com）",
    ] {
        assert!(said.contains(want), "{want}\n{said}");
    }
    let r = dev.run_with(&["risk", "cemetery"], "", &[("CCA_TOOL", "codex")]);
    assert!(r.code == 1 && r.err.contains("只统计 Claude 账号"), "{} {}", r.code, r.err);

    // 折合金额关着：没有金额和请求数（不是 0），用了多久照样说得出
    dev.config_edit(|c| {
        c.insert("cost", false);
    });
    let off = app();
    assert!(off["banned_usd"].is_null() && off["tombs"][0]["usd"].is_null() && off["active"][0]["requests"].is_null(), "{off}");
    assert_eq!(off["tombs"][0]["lifespan_secs"].i64(), 26 * 3600, "{off}");
    dev.config_edit(|c| {
        c.remove("cost");
    });

    // 手机上的那一份：没有邮箱（没有别名的只写 @ 前面的，和账号页一样），能撤销的带着记录的编号
    fx.machines(&[&dev, &phone_box]);
    let mut peer = SpecPeer::new(&fx, &phone_box);
    let mut p = Popen::spawn(&mut relay::helper_cmd(&dev, &["remote-pair-show"]));
    let line = p.out_line();
    peer.join(line.split_whitespace().nth(1).expect("配对码"));
    let (rc, _, said) = p.communicate(secs(60));
    assert_eq!(rc, 0, "{said}");
    let peers_f = dev.cca.join("remote").join("peers.json");
    let mut pj = fsx::read_json(&peers_f);
    pj.as_obj_mut()
        .and_then(|o| o.get_mut("peers"))
        .and_then(|p| p.as_obj_mut())
        .and_then(|p| p.get_mut(&peer.pid))
        .and_then(|r| r.as_obj_mut())
        .unwrap()
        .insert("web", true);
    fsx::write_json(&peers_f, &pj);
    relay::publish(&dev);
    let phone = wait_for("手机解开 status", secs(15), || {
        let j = fx.good(&phone_box, "relay_list", &obj! { "pids" => vec![peer.pid.as_str()], "have" => obj! {} });
        let blob = j.get("status")?.get(peer.pid.as_str())?.get("blob")?;
        spec::status_open(&peer.p, &peer.pid, blob)
    });
    let pcm = &phone["cemetery"];
    let n = |k: &str| pcm[k].i64();
    assert_eq!((n("total"), n("active_n"), n("banned_n"), n("retired_n"), n("cents"), n("reqs")), (5, 2, 1, 2, 5000, 50), "{pcm}");
    let names = |k: &str| pcm[k].list().iter().map(|x| x["name"].str().to_string()).collect::<Vec<_>>();
    assert_eq!((names("tombs"), names("retired")), (vec!["弃卒".to_string()], vec!["队退".into(), "rawvet".into()]), "{pcm}");
    assert_eq!((pcm["tombs"][0]["tomb_id"].str(), pcm["tombs"][0]["life"].i64()), (tomb["tombstone_id"].str(), 26 * 3600), "{pcm}");
    assert!(!pcm.compact().contains('@') && !pcm.compact().contains("example.com"), "手机上没有邮箱：{pcm}");

    // 没有使用记录的（carol）也封了：说清楚不算在内；只剩它一个时说不知道，不说「没有」
    dev.ok(&["risk", "banned", carol]);
    let said = dev.ok(&["risk", "cemetery"]);
    assert!(said.contains("占已封号的 100%\n  被封前用了多久：1 天 2 小时；另有 1 个没有使用记录，不算在内\n"), "{said}");
    dev.ok(&["risk", "unban", tomb["tombstone_id"].str()]);
    let said = dev.ok(&["risk", "cemetery"]);
    assert!(said.contains("  没有使用记录，不知道被封前用了多久\n") && !said.contains("48 小时内被封"), "{said}");
    dev.ok(&["risk", "unban", carol]);

    // 都撤销了封号标记：不在账号表里的归到移出删除的，不再算封号
    let cm = app();
    assert_eq!((cm["banned_accounts"].i64(), cm["retired_accounts"].i64(), cm["survival_7d_pct"].f64()), (0, 3, 100.0), "{cm}");
    assert!(cm["early_pct"].is_null() && cm["median_lifespan_secs"].is_null(), "{cm}");

    // 标记、撤销都在后台同步一次、重新放一次手机上的：做完了再收场
    dev.sweep();
    let pat = format!("{}.*(risk-sync|remote-status)", regex::escape(dev.home.to_str().unwrap()));
    wait_for("后台的同步结束", secs(15), || relay::pgrep(&pat).is_empty().then_some(()));
}

/// 旧号在 mini 上的编号：不认识的账号，墓碑页上那一项的编号就是封号记录的
fn there_id(cm: &Value) -> String {
    grave(cm, "旧号")["id"].str().to_string()
}

/// 人标的套餐、来源（`cca risk mark`）：被封了、删掉了的账号看不出是什么套餐，标了以后按套餐、按来源的统计照它；在用的只有说不出套餐的能标套餐，
/// 来源都能标；default 清掉；本机只存摘要
fn plan_and_source_marks_split_the_cemetery(t: &mut Ctx) {
    let d = t.tmp("cca-risk-marks-");
    let (alice, bob, api) = (Device::KEY, "副号(bob@example.com)", "接口(api)");
    let mut dev = Device::new(&d.join("box"), "box", &obj! { alice => "US-A", bob => "US-C" });
    enable_risk(&mut dev);
    dev.env.remove("CCA_COST");
    write_json(
        dev.cca.join("accounts.json"),
        &obj! { alice => "US-A", bob => "US-C", api => obj! { "base_url" => "https://api.example.com/anthropic" } },
    );
    // alice 登录着，说得出是 Pro；bob 没登录过
    let login = obj! { "oauthAccount" => obj! { "accountUuid" => "u-alice", "emailAddress" => "alice@example.com", "organizationType" => "claude_pro" } };
    std::fs::create_dir_all(dev.acct(alice).join("claude")).unwrap();
    write_json(dev.acct(alice).join("claude/.claude.json"), &login);
    let now_h = fleet::now() as i64 / 3600 * 3600;
    let hours = |rows: &[i64]| {
        json::Obj::from_pairs(
            rows.iter().map(|h| ((now_h - h * 3600).to_string(), kit::list![1_000_000, 1, 0, 0, 0, 0, 0])).collect(),
        )
    };
    let people =
        [("one", vec![30 * 24, 29 * 24]), ("two", vec![40 * 24, 20 * 24]), ("alice", vec![50 * 24, 1]), ("bob", vec![3 * 24, 1])];
    let pairs = |f: &dyn Fn(&str, &[i64]) -> (String, Value)| json::Obj::from_pairs(people.iter().map(|(n, h)| f(n, h)).collect());
    write_json(
        dev.cca.join("cost/local.json"),
        &obj! {
            "v" => 1,
            "who" => pairs(&|n, _| (format!("claude:u-{n}-000001"), format!("{n}@example.com").into())),
            "acc" => pairs(&|n, h| (format!("claude:u-{n}-000001"), hours(h).into())),
            "managed" => pairs(&|n, _| (format!("claude:{n}@example.com"), Value::from(1))),
        },
    );
    for who in ["one@example.com", "two@example.com"] {
        dev.ok(&["risk", "banned", who]);
    }
    let app = || parsed(&dev.ok_with(&["gui-state"], "", &[("CCA_RO", "1")]))["cemetery"].clone();
    let group = |cm: &Value, by: &str, id: &str| cm[by].list().iter().find(|g| g["id"].str() == id).cloned();
    let count = |cm: &Value, by: &str, id: &str| group(cm, by, id).map_or(-1, |g| g["total_accounts"].i64());

    // 没标的时候：alice 照官方的账号信息，别的在「没标记」里
    let cm = app();
    assert_eq!((count(&cm, "by_plan", "pro"), count(&cm, "by_plan", "max"), count(&cm, "by_plan", "unknown")), (1, 0, 3), "{cm}");
    assert_eq!((count(&cm, "by_source", "own"), count(&cm, "by_source", "unknown")), (0, 4), "{cm}");
    let page = dev.ok(&["risk", "cemetery"]);
    assert!(
        page.contains("有 3 个不知道是什么套餐，运行 cca risk mark <账号> plan pro|max|ultra 标一下")
            && page.contains("想把自养和外采的分开对比"),
        "{page}"
    );

    // 一次标两样、标中文的叫法、不分大小写
    let events = dev.home.join("mark-events");
    let r = dev.run_with(
        &["risk", "mark", "one@example.com", "plan", "MAX", "source", "外采"],
        "",
        &[("CCA_EVENTS", events.to_str().unwrap())],
    );
    assert_eq!((r.code, r.out.as_str()), (0, "已把「one@example.com」标记为 Max、外采\n"), "{}", r.err);
    assert!(fsx::read_text(&events).contains(r#""ev":"result","code":"risk_mark""#), "{}", fsx::read_text(&events));
    assert_eq!(dev.ok(&["risk", "mark", "two@example.com", "source", "own"]), "已把「two@example.com」标记为自养\n");
    assert_eq!(dev.ok(&["risk", "mark", "alice", "source", "own"]), "已把「alice」标记为自养\n");
    assert_eq!(dev.ok(&["risk", "mark", "副号", "plan", "ultra"]), "已把「副号」标记为 Ultra\n", "在用的，说不出套餐的能标");
    let cm = app();
    let (max, own) = (group(&cm, "by_plan", "max").unwrap(), group(&cm, "by_source", "own").unwrap());
    let one_life = 86400 + 3600;
    assert_eq!(
        (max["banned_accounts"].i64(), max["curve"].compact()),
        (1, format!(r#"[{{"secs":{one_life},"pct":0.0}}]"#)),
        "{max}"
    );
    assert_eq!((max["survival_48h_pct"].f64(), max["early_accounts"].i64(), max["banned_usd"].f64()), (0.0, 1, 2.0), "{max}");
    assert_eq!((own["total_accounts"].i64(), own["banned_accounts"].i64(), own["survival_14d_pct"].f64()), (2, 1, 100.0), "{own}");
    assert_eq!(own["survival_30d_pct"].f64(), 50.0, "自养的两个，一个 20 天被封：{own}");
    assert_eq!(
        (count(&cm, "by_plan", "ultra"), count(&cm, "by_plan", "unknown"), count(&cm, "by_source", "unknown")),
        (1, 1, 1),
        "{cm}"
    );
    let bob_row = cm["active"].list().iter().find(|x| x["key"].str() == bob).unwrap();
    assert_eq!(
        (bob_row["plan"].str(), bob_row["plan_tier"].str(), bob_row["plan_marked"].as_bool()),
        ("Ultra", "premium", Some(true)),
        "{bob_row}"
    );
    let page = dev.ok(&["risk", "cemetery"]);
    for want in ["按套餐", "按来源", "  ◆ Max ", "†", "有 1 个没标记来源", "one@example.com  Max · 外采 · 用了 1 天 1 小时"]
    {
        assert!(page.contains(want), "{want}\n{page}");
    }

    // 只存摘要；清掉；不能标的说清楚
    let kept = fsx::read_json(dev.cca.join("risk/local.json"))["marks"].clone();
    assert!(kept.list().len() == 4 && !kept.compact().contains('@') && !kept.compact().contains("example"), "{kept}");
    assert_eq!(
        dev.ok(&["risk", "mark", "one@example.com", "plan", "default", "source", "own"]),
        "已把「one@example.com」标记为自养，清掉了套餐的标记\n"
    );
    assert_eq!(dev.ok(&["risk", "mark", "one@example.com", "source", "default"]), "已清掉「one@example.com」的来源标记\n");
    let cm = app();
    assert_eq!((count(&cm, "by_plan", "max"), count(&cm, "by_source", "bought")), (0, 0), "{cm}");
    for (args, code, said) in [
        (vec!["alice", "plan", "max"], "unsupported", "「alice」还在用，套餐照官方的账号信息显示，不用标记"),
        (vec!["接口", "source", "own"], "unsupported", "第三方 API 账号"),
        (vec!["nobody@example.com", "plan", "max"], "no_account", "nobody@example.com"),
        (vec!["alice"], "bad_args", "用法：cca risk mark"),
        (vec!["alice", "source", "max"], "bad_args", "用法：cca risk mark"),
        (vec!["alice", "source", "own", "source", "bought"], "bad_args", "用法：cca risk mark"),
    ] {
        let ev = d.join("events");
        let _ = std::fs::remove_file(&ev);
        let r = dev.run_with(&[&["risk", "mark"], args.as_slice()].concat(), "", &[("CCA_EVENTS", ev.to_str().unwrap())]);
        assert!(r.code == 1 && r.err.contains(said), "{args:?} {} {}", r.code, r.err);
        assert!(fsx::read_text(&ev).contains(&format!("\"code\":\"{code}\"")), "{args:?} {}", fsx::read_text(&ev));
    }
    let r = dev.run_with(&["risk", "mark", "alice", "source", "own"], "", &[("CCA_TOOL", "codex")]);
    assert!(r.code == 1 && r.err.contains("只有 Claude 账号能标"), "{} {}", r.code, r.err);
    dev.sweep();
}

/// 账号移出、删除以后才说它被封了（`cca risk banned <邮箱>`）：算进 Claude 墓碑的已封号，封号时间按最后一次使用算；不拦别的账号、不进风控那一页
fn late_marks_count_but_never_block(t: &mut Ctx) {
    let d = t.tmp("cca-risk-late-");
    let (alice, bob) = ("主力(alice@example.com)", "副号(bob@example.com)");
    let mut dev = Device::new(&d.join("box"), "box", &obj! { alice => "US-A", bob => "US-C" });
    enable_risk(&mut dev);
    dev.env.remove("CCA_COST");
    write_health(&dev, bob, "US-C", "198.51.100.44", "US", "America/Los_Angeles");

    // 不在账号表里了的：队退（移出的，原来和 bob 同一个节点）、早就删掉的、没有使用记录的；还有两个移出以前都叫「旧号」，一个和 bob 一样叫「副号」
    let now_h = fleet::now() as i64 / 3600 * 3600;
    let ago = |hours: i64| now_h - hours * 3600;
    let id = |email: &str| kit::sandbox::ident(email);
    let (parked, vet, idle) = ("parked@example.com", "RawVet@example.com", "idle@example.com");
    let (one, two, same) = ("one@example.com", "two@example.com", "same@example.com");
    let hours = |rows: &[(i64, i64, i64)]| {
        json::Obj::from_pairs(
            rows.iter().map(|(h, micro, n)| (ago(*h).to_string(), kit::list![*micro, *n, 0, 0, 0, 0, 0])).collect(),
        )
    };
    let managed = [parked, "rawvet@example.com", idle, one, two, same].map(|e| (format!("claude:{e}"), Value::from(1)));
    write_json(
        dev.cca.join("cost/local.json"),
        &obj! {
            "v" => 1,
            "who" => obj! { "claude:u-parked-0001" => parked, "claude:u-vet-000001" => "rawvet@example.com" },
            "acc" => obj! {
                "claude:u-parked-0001" => hours(&[(80, 10_000_000, 10), (8, 5_000_000, 5)]),
                "claude:u-vet-000001" => hours(&[(24 * 24, 120_000_000, 100), (5 * 24, 80_000_000, 80)]),
            },
            "managed" => json::Obj::from_pairs(managed.to_vec()),
        },
    );
    dev.config_edit(|c| {
        let kept = |(alias, email): (&str, &str)| (id(email), obj! { "key" => format!("{alias}({email})"), "node" => "US-C" });
        c.insert(
            "parked",
            json::Obj::from_pairs([("队退", parked), ("旧号", one), ("旧号", two), ("副号", same)].map(kept).to_vec()),
        );
    });
    let page = || parsed(&dev.ok_with(&["gui-state"], "", &[("CCA_RO", "1")]))["cemetery"].clone();
    let counts = |cm: &Value| (cm["active_accounts"].i64(), cm["banned_accounts"].i64(), cm["retired_accounts"].i64());
    assert_eq!(counts(&page()), (2, 0, 6));
    assert!(dev.ok(&["risk", "cemetery"]).ends_with("运行 cca risk banned <邮箱> 标记一下，就会算进来\n"));

    // 说清楚按哪天算、只算进统计；邮箱不分大小写，原来的别名也认；没有使用记录的说不出用了多久
    let day = |at: i64| {
        let r = std::process::Command::new("date").args(date_args(at)).output().expect("date");
        String::from_utf8(r.stdout).unwrap().trim().to_string()
    };
    let said = dev.ok(&["risk", "banned", vet]);
    assert_eq!(
        said,
        format!(
            "已把「rawvet@example.com」标记为封号，封号时间按最后一次使用（{}）算。只算进「Claude 墓碑」的统计，不影响其他账号\n",
            day(ago(5 * 24 - 1))
        )
    );
    assert!(dev.ok(&["risk", "banned", "队退"]).starts_with("已把「队退」标记为封号，封号时间按最后一次使用（"));
    assert!(dev.ok(&["risk", "banned", idle]).contains("它没有使用记录，算不出用了多久。只算进「Claude 墓碑」的统计"));
    assert_eq!(dev.ok(&["risk", "banned", "PARKED@example.com"]), "「队退」已经标记过封号了\n");
    let cm = page();
    assert_eq!((counts(&cm), cm["unknown_accounts"].i64()), ((2, 3, 3), 1), "{cm}");
    let row =
        |cm: &Value, email: &str| cm["tombs"].list().iter().find(|x| x["email"].str() == email).cloned().expect("已封号里有它");
    let x = row(&cm, "rawvet@example.com");
    assert_eq!(
        (x["born_epoch"].i64(), x["end_epoch"].i64(), x["requests"].i64(), x["protected"].as_bool()),
        (ago(24 * 24), ago(5 * 24 - 1), 180, Some(false)),
        "{x}"
    );
    assert_eq!(row(&cm, parked)["nodes"].compact(), r#"["US-C"]"#);

    // 不拦：和队退同一个节点的 bob 照样启动；风控那一页没有它们，不影响谁的分数。记录里没有邮箱、出口、节点
    let pf = dev.ok(&["risk-preflight", "cli", bob, "198.51.100.44", "{\"countryCode\":\"US\"}", "", "", "--"]);
    assert_eq!(eval_sh_var(&pf, "RK_STATE"), "ok", "{pf}");
    let rep = parsed(&dev.ok(&["risk", "--json"]));
    let tl = &rep["tools"][0];
    assert_eq!((rep["active_tombstones"].i64(), tl["tombstones"].list().len()), (0, 0), "{rep}");
    assert!(tl["accounts"].list().iter().all(|a| a["score"].i64() < 70), "{rep}");
    let raw = fsx::read_text(dev.cca.join("risk/local.json"));
    let kept = parsed(&raw)["tombstones"].list().to_vec();
    assert!(kept.len() == 3 && kept.iter().all(|x| x["late"].as_bool() == Some(true)), "{raw}");
    for no in ["example.com", "US-C", "ip_hs", "nodes", "neighbors", "repo_hs"] {
        assert!(!raw.contains(no), "{no}：{raw}");
    }

    // 说不准的、没有的：什么都不记；别的工具不找不在账号表里的
    let no = |argv: &[&str], env: &[(&str, &str)], want: &str| {
        let r = dev.run_with(argv, "", env);
        assert!(r.code == 1 && r.err.contains(want), "{argv:?}：{} {} {}", r.code, r.out, r.err);
    };
    no(&["risk", "banned", "旧号"], &[], "几个移出或删除了的账号都叫过「旧号」，写邮箱：one@example.com、two@example.com");
    no(&["risk", "banned", "nobody@example.com"], &[], "没有匹配的账号");
    write_json(dev.cca.join("codex.json"), &obj! { "C号(cx@example.com)" => "US-A" });
    no(&["risk", "banned", parked], &[("CCA_TOOL", "codex")], "没有匹配的账号");
    for op in ["banned", "unban"] {
        no(&["risk", op, ""], &[], "用法");
    }
    assert_eq!(counts(&page()), (2, 3, 3));

    // 撤销：写邮箱、原来的别名、记录编号都行，回到已移出或删除
    assert_eq!(dev.ok(&["risk", "unban", "rawvet@example.com"]), "已撤销「rawvet@example.com」的封号标记\n");
    dev.ok(&["risk", "unban", "队退"]);
    dev.ok(&["risk", "unban", row(&page(), idle)["tombstone_id"].str()]);
    assert_eq!(counts(&page()), (2, 0, 6));
    no(&["risk", "unban", "队退"], &[], "「队退」没有封号记录");

    // 标记以后又回到账号表里：照样能启动。再正式标记一次，撤销一次就都没了
    dev.ok(&["risk", "banned", parked]);
    let back = format!("队退({parked})");
    write_json(dev.cca.join("accounts.json"), &obj! { alice => "US-A", bob => "US-C", back.as_str() => "US-D" });
    let start = || eval_sh_var(&dev.ok(&["risk-preflight", "cli", &back, "", "", "", "", "--"]), "RK_STATE");
    assert_eq!((start().as_str(), counts(&page())), ("ok", (2, 1, 5)));
    dev.ok(&["risk", "banned", "队退"]);
    let x = row(&page(), parked);
    assert_eq!((start().as_str(), x["protected"].as_bool()), ("hard_block", Some(true)), "{x}");
    dev.ok(&["risk", "unban", x["tombstone_id"].str()]);
    assert_eq!((start().as_str(), counts(&page())), ("ok", (3, 0, 5)));

    // 账号表里的也叫这个名字：说的是账号表里的，是正式的标记
    dev.ok(&["risk", "banned", "副号"]);
    let x = row(&page(), "bob@example.com");
    assert_eq!((x["key"].str(), x["protected"].as_bool()), (bob, Some(true)), "{x}");
}

/// 本机时区里是哪一天（`YYYY-MM-DD`）：macOS 和 Linux 的 date 写法不一样
fn date_args(at: i64) -> Vec<String> {
    if cfg!(target_os = "macos") {
        vec!["-r".into(), at.to_string(), "+%Y-%m-%d".into()]
    } else {
        vec!["-d".into(), format!("@{at}"), "+%Y-%m-%d".into()]
    }
}
