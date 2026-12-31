//! 给界面 App 的接口（`using` 到 `cmd_check_render`、`gui_api_key` 到 `cmd_update_check`）：health-save、health-note、check-render、
//! onboard-done、gui-state、gui-live、tool-env、update-check。格式见 macos/PROTOCOL.md：只能加字段；删改要升 bash 的 GUI_API，
//! 同时改 Swift 模型（macos/Sources/CcaKit/Protocol）和回归测试（10g）。
//!
//! 都移植了。gui-state 把各模块读好的东西拼成一份快照：账号（登录、套餐、缓存的用量、每周用量、折合金额、出口检测、
//! 邮箱助手、记下的 API key）、端口池、内置代理、设备统计。

use super::corenet::{local_info, local_names, local_want, slot_orders, udp_view};
use super::cost::{sessions_views, CostView, SessOrder, SESS_STATE};
use super::hub::{hub_entries, hub_of, hubs, mapped, Hub, HubKind};
use super::keyshare::keyshare_error;
use super::launchers::{launcher_badges, launcher_names};
use super::leak::coffee_parse;
use super::presence::app_proc_re;
use super::session::{cli_marks_usd, cli_open, cli_view, gui_procs, proc_starts};
use super::usage::{parse_ts, sync::Synced, usage_entry, usage_latest, usage_row, usage_weeks_groups_view, usage_weeks_view};
use super::{arg, arity, Cmd};
use crate::cmd::secrets::{kc_hints, kc_list, kc_slot, py_in};
use crate::core::base::{sh, CCA_HOME, CFG, FIRST_PORT, HINT_RE, NOTICES, RO, RO_BAD};
use crate::core::ctx::{cfg_save, ctx, pool_size, reconcile_all, team_dropped_open};
use crate::core::model::{
    acct_id, adir, api_host, cfg_fill, cfg_load, is_api, key_hint, label_of, name_of, node_of, parse_key, pool, secret_ok,
};
use crate::core::policy::{alias_candidates, alias_choices, alias_locks, policy_map, policy_sources, AliasFrom};
use crate::core::sync::sync_digest;
use crate::core::tool::{t, tools, Kind, Using};
use crate::py::fs::{load_quiet, makedirs, save_json};
use crate::py::io;
use crate::py::json;
use crate::py::obj::{repr_str, Dict, List, V};
use crate::py::path;
use crate::py::proc::{getenv, Cmd as Proc, In, Out};
use crate::py::re::Re;
use crate::py::text;
use crate::py::time::time;
use crate::py::uni;
use crate::py::{exit, Fail, R};
use crate::{dict, out, re};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;

/// 这个模块移植好的子命令
pub const CMDS: &[Cmd] = &[
    Cmd::all("gui-state", cmd_gui_state),
    Cmd::all("gui-live", cmd_gui_live),
    Cmd::all("health-save", cmd_health_save),
    Cmd::all("health-note", cmd_health_note),
    Cmd::all("check-render", cmd_check_render),
    Cmd::all("onboard-done", cmd_onboard_done),
    Cmd::all("tool-env", cmd_tool_env),
    Cmd::all("update-check", cmd_update_check),
];

/// 出口检测结果超过 6 小时算旧（和 DNS 泄露检测的缓存一样久）
pub const HEALTH_STALE: i64 = 6 * 3600;

/// coffee_parse 的 rc → health.json 的 result
pub fn health_result(rc: i64) -> &'static str {
    match rc {
        0 => "ok",
        1 => "low_purity",
        2 => "restricted",
        3 => "no_exit",
        4 => "no_score",
        _ => panic!("KeyError: {rc}"),
    }
}

pub fn health_file(key: &str) -> String {
    path::join(&adir(key), "health.json")
}

/// `int(s) if s.isdigit() else None`
fn num_or_none(s: &str) -> R<V> {
    if !text::isdigit(s) {
        return Ok(V::None);
    }
    match text::to_int(s) {
        Some(n) => Ok(V::Int(n)),
        None => Err(Fail::Value(format!("invalid literal for int() with base 10: {}", repr_str(s)))),
    }
}

/// 记下这个账号最近一次的出口检测（原子替换，600），并打印出来（cca check --json 收集）。字段见 macos/PROTOCOL.md 3.3。
/// fields 里已有的键（message、why、leak、ip……）留在原来的位置，新的（result）接在后面
pub fn health_write(key: &str, source: &str, kind: &str, route: &str, node: &str, port: &str, fields: &[(&str, V)]) -> R<()> {
    let or_none = |s: &str| if s.is_empty() { V::None } else { V::from(s) };
    let h = dict! {
        "ip" => V::None, "country" => V::None, "org" => V::None, "trust" => V::None, "trust_label" => V::None, "tags" => List::new(),
        "restricted_region" => V::None, "message" => "", "why" => V::None, "note" => "", "leak" => V::None,
        "timezone" => V::None, "languages" => V::None, "version" => 1, "checked_at" => time(), "source" => source, "kind" => kind, "route" => or_none(route), "node" => or_none(node),
        "port" => num_or_none(port)?,
    };
    for (k, v) in fields {
        h.set(*k, v);
    }
    let h_dict = h.clone();
    let h = V::Dict(h);
    match save_json(&health_file(key), &h, Some(0o600), true) {
        Err(e) if !e.is_os() => return Err(e),
        _ => {}
    }
    if !super::risk::settings::RiskSettings::current().env_off {
        if let Ok(table) = crate::core::model::table_load(t()) {
            if table.has(key) {
                let _ = super::risk::store::record_exit_from_health(t(), key, &table.at(key), &h_dict);
            }
        }
    }
    out!("{}", json::dumps(&h, json::LINE));
    Ok(())
}

/// _gui state 里的 health：health.json 加上 age_seconds、stale、applies（测的时候用的节点就是账号现在的节点）
pub fn health_view(key: &str, v: &V, now: f64) -> Option<Dict> {
    let h = load_quiet(&health_file(key))?.as_dict()?;
    // isinstance(at, bool) or not isinstance(at, (int, float))：布尔值不算数
    let at = h.get("checked_at").filter(crate::cmd::keyshare::is_num)?.as_num()?;
    let node = h.get("node").filter(|n| n.truthy());
    let current = node_of(v);
    let applies = match (&node, current.is_empty()) {
        (None, true) => true,
        (Some(n), false) => n.as_str() == Some(&*current),
        _ => false,
    };
    h.set("age_seconds", (now - at).max(0.0).trunc() as i64);
    h.set("stale", now - at >= HEALTH_STALE as f64);
    h.set("applies", applies);
    Some(h)
}

/// 登录状态（只读账号目录，不联网）：logged_in / logged_out / email_mismatch（登录的不是这个账号）
pub fn login_code(key: &str) -> R<&'static str> {
    let e = t().email(key)?;
    if e.is_empty() {
        return Ok("logged_out");
    }
    let want = parse_key(key).1;
    Ok(if !want.is_empty() && e.to_lowercase() != want.to_lowercase() { "email_mismatch" } else { "logged_in" })
}

pub fn short_state(key: &str) -> R<&'static str> {
    Ok(match login_code(key)? {
        "logged_out" => "未登录",
        "email_mismatch" => "邮箱不符",
        _ => "已登录",
    })
}

/// _gui state 的 api_key（PROTOCOL 2.2）：存没存 key、掩码、在哪。照 config.json 里记的说（存的时候算好的掩码），不读钥匙串；
/// 第三方 API 账号换了服务商（域名和存的时候不一样）算没存——启动时也取不到它。官方账号记下备查的还有：shared（会经设备统计
/// 的服务器加密同步给登录了这个账号的其他设备，见 keyshare 一节）、saved_epoch（什么时候记下的）、from_device（从哪台设备
/// 同步来的）、sync_error（最近一次没同步成的原因，share_err）
pub fn gui_api_key(c: &Dict, k: &str, v: &V, share: bool, share_err: &V) -> R<Dict> {
    let out = dict! {
        "saved" => false, "hint" => "", "source" => "", "shared" => share, "saved_epoch" => V::None, "from_device" => V::None,
        "sync_error" => if share { share_err.clone() } else { V::None },
    };
    if let Some(key) = v.as_dict().filter(|_| is_api(v)).and_then(|d| d.get("key")).filter(secret_ok) {
        out.set("saved", true);
        out.set("hint", key_hint(&key.py_str()));
        out.set("source", "table");
        return Ok(out);
    }
    let (aid, st) = (acct_id(k, t()), t().state(c, false));
    let h = kc_hints(&st).dict(&aid).unwrap_or_default();
    let (host, is_ref) = kc_slot(v);
    // h.get("host", host) == host：没记域名的（旧版本存的）算对得上
    let host_ok = h.get("host").is_none_or(|x| x.as_str() == Some(host.as_str()));
    let saved = py_in(&aid, st.get(kc_list(is_ref)))? && host_ok;
    let hint = if saved && h.get("host").is_some_and(|x| x.as_str() == Some(host.as_str())) {
        h.str("hint").map_or(String::new(), |s| s.to_string())
    } else {
        String::new()
    };
    out.set("saved", saved);
    out.set("hint", if HINT_RE.matches(&hint) { hint } else { String::new() });
    out.set("source", if saved { "keychain" } else { "" });
    if saved && is_ref {
        let at = h.get("at").filter(crate::cmd::keyshare::is_num).filter(|a| a.as_num().is_some_and(|a| a > 0.0));
        out.set("saved_epoch", at.unwrap_or(V::None));
        let from = h.get("from").filter(|f| f.as_str().is_some_and(|f| !f.is_empty() && text::isprintable(f)));
        out.set("from_device", from.unwrap_or(V::None));
    }
    Ok(out)
}

/// 配置向导还要不要出现：显式标记过（cmd_onboard 做完写的），或者这台机器已经有账号 / 配过路由器 / 配过本机客户端
/// （老用户升级上来：自然算配置过，不打扰）→ 不再出现。全新装、什么都没配时才是 False。只读，不写文件
pub fn onboarded(c: &Dict) -> bool {
    if c.truthy("onboarded") {
        return true;
    }
    let set = |section: &str, field: &str| {
        c.get(section).filter(|s| s.truthy()).and_then(|s| s.as_dict()).is_some_and(|s| s.truthy(field))
    };
    if set("router", "host") || set("local", "client") {
        return true;
    }
    crate::core::tool::tools().iter().any(|tool| tool.tab().is_some_and(|tab| !tab.is_empty()))
}

/// coffee_check 之后（启动、cca check）：这次的出口检测记进 health.json。泄露的状态用 leak-verdict 的 S 行，不解析中文；最后两个参数是
/// 拿不到出口 IP 的原因和要多说的一句（和给 coffee 的一样）
pub fn cmd_health_save(args: &[String]) -> R<()> {
    arity("cmd_health_save", args, 8, 15)?;
    let (why, hint) = (arg(args, 13, ""), arg(args, 14, ""));
    let r = coffee_parse(&args[5], &args[6], &args[7], why, hint)?;
    let (line, dns_msg, webrtc_msg, dns, webrtc) =
        (arg(args, 8, ""), arg(args, 9, ""), arg(args, 10, ""), arg(args, 11, ""), arg(args, 12, ""));
    let or_none = |s: &str| if s.is_empty() { V::None } else { V::from(s) };
    // 有横幅那一句才有 S 行（leak-verdict）
    let leak = if line.is_empty() {
        V::None
    } else {
        V::Dict(
            dict! { "dns" => or_none(dns), "webrtc" => or_none(webrtc), "line" => line, "dns_message" => dns_msg, "webrtc_message" => webrtc_msg },
        )
    };
    let rc = r.at("rc").as_int().unwrap_or_else(|| panic!("KeyError: {}", r.at("rc").py_repr()));
    let mut fields = vec![("result", V::from(health_result(rc))), ("message", r.at("line")), ("leak", leak), ("why", or_none(why))];
    for k in ["ip", "country", "org", "trust", "trust_label", "tags", "restricted_region", "note"] {
        fields.push((k, r.at(k)));
    }
    // 出口所在地的时区、这个账号的浏览器和 App 的语言：打开前比对（session/exit_match.rs）、界面照它们算
    fields.push(("timezone", super::session::risk_tz(&args[7]).map_or(V::None, V::from)));
    fields.push(("languages", super::session::exit_match::languages(&args[0])));
    health_write(&args[0], &args[1], "exit", &args[2], &args[3], &args[4], &fields)
}

/// 没有出口检测数据的结果也记进 health.json：第三方 API 账号的接口连不连得上（api_ok / api_unreachable，连不上时最后一个参数是原因）、端口不通
pub fn cmd_health_note(args: &[String]) -> R<()> {
    arity("cmd_health_note", args, 7, 9)?;
    let why = arg(args, 8, "");
    let why = if why.is_empty() { V::None } else { V::from(why) };
    let fields = [("result", V::from(&args[3])), ("message", V::from(arg(args, 7, ""))), ("why", why)];
    health_write(&args[0], &args[1], &args[2], &args[4], &args[5], &args[6], &fields)
}

/// cca check --json：stdin 是 bash 收集的每个账号一行「键<TAB>health 的 JSON」
pub fn cmd_check_render(args: &[String]) -> R<()> {
    arity("cmd_check_render", args, 0, 1)?;
    let route = arg(args, 0, "");
    let rows = List::new();
    let mut ips: Vec<V> = Vec::new();
    let input = io::read_stdin_text();
    for line in input.split_inclusive('\n') {
        let (k, _, j) = text::partition(line.trim_end_matches('\n'), "\t");
        if k.is_empty() {
            continue;
        }
        let h = if j.is_empty() { None } else { json::loads(j).ok().and_then(|h| h.as_dict()) };
        let field = |name: &str| h.as_ref().and_then(|h| h.get(name)).unwrap_or(V::None);
        if let Some(ip) = h.as_ref().filter(|h| !h.is_empty()).and_then(|h| h.get("ip")).filter(|ip| ip.truthy()) {
            ips.push(ip);
        }
        let health = h.as_ref().map_or(V::None, V::from);
        rows.push(dict! { "key" => k, "name" => name_of(k), "node" => field("node"), "port" => field("port"), "health" => health });
    }
    // sorted({ip for ip in ips if ips.count(ip) > 1})
    let mut shared: Vec<V> = Vec::new();
    for ip in &ips {
        if ips.iter().filter(|x| x.py_eq(ip)).count() > 1 && !shared.iter().any(|x| x.py_eq(ip)) {
            shared.push(ip.clone());
        }
    }
    shared.sort_by_key(|ip| ip.py_str());
    let doc = dict! {
        "version" => 1, "kind" => "check", "tool" => t().name, "generated_at" => time(),
        "route" => if route.is_empty() { V::None } else { V::from(route) }, "accounts" => rows, "shared_exit_ips" => shared,
    };
    out!("{}", json::dumps(&V::Dict(doc), json::FILE));
    Ok(())
}

/// cca(py) onboard-done：记下这台机器已经走过配置向导（config.json 的 onboarded），以后 App 不再弹向导。
/// cmd_onboard 做完、以及 App 的“以后再说”（--skip）调用
pub fn cmd_onboard_done(args: &[String]) -> R<()> {
    arity("cmd_onboard_done", args, 0, 0)?;
    let c = cfg_load()?;
    c.set("onboarded", true);
    cfg_save(&c)
}

/// bash 切换到当前工具时要的变量
pub fn cmd_tool_env(args: &[String]) -> R<()> {
    arity("cmd_tool_env", args, 0, 0)?;
    let t = t();
    sh(&[
        ("TABLE", &t.table),
        ("CMD", t.cmd),
        ("TOOL_LABEL", t.label),
        ("TOOL_PRODUCT", t.product),
        ("TOOL_SETTINGS", t.settings_disp),
        ("TRACE_HOST", t.trace_host),
        ("APP_LABEL", t.app_label),
        ("BILLING_URL", t.billing_url),
        ("WEB_URL", t.web_url),
        ("REGION_NAME", t.region_name),
        ("INSTALL_URL", t.install_url),
    ]);
    Ok(())
}

/// 版本号里的一段数字：去掉前面的 0 以后先比位数再比数字（多长都行，和 Python 的整数一样）
type Part = (usize, String);

/// 版本号的先后，和 bash 的 ver_gt 一样：同号的测试版比正式版旧，测试版之间比 beta 后面的数；认不出是 None。
/// 第四项：(是不是正式版, beta 后面的数)，正式版排在所有测试版后面（Python 里是 float('inf')）。
/// 第五项：私有版（私有仓库的发布，edition.rs）多的那一段编号，公开版是空的：3.8.13.1 是公开版 3.8.13 加上不公开的改动，
/// 排在 3.8.13 后面、3.8.14（和它的测试版）前面；测试版也一样（3.8.14-beta.1.1 在 3.8.14-beta.1 和 3.8.14-beta.2 之间）。编号从 1 起
pub fn ver_key(v: &str) -> Option<(Part, Part, Part, (bool, Part), Part)> {
    let m = re!(r"^(\d+)\.(\d+)\.(\d+)(?:-beta\.(\d+))?(?:\.(\d+))?$").match_(v)?;
    let part = |s: &str| -> Part {
        let digits: String = s.chars().map(|c| char::from_digit(uni::decimal_value(c).unwrap_or(0), 10).unwrap_or('0')).collect();
        let trimmed = digits.trim_start_matches('0');
        (trimmed.len(), trimmed.to_string())
    };
    let beta = match m.group(4) {
        Some(b) => (false, part(b)),
        None => (true, (0, String::new())),
    };
    let private = match m.group(5) {
        Some(n) => Some(part(n)).filter(|n| n.0 > 0)?, // 编号是 0 的不算（和公开版一样大）
        None => (0, String::new()),
    };
    Some((part(m.g(1)), part(m.g(2)), part(m.g(3)), beta, private))
}

/// 私有版的版本号（多一段编号，见 ver_key）
pub fn is_private_ver(v: &str) -> bool {
    ver_key(v).is_some_and(|k| k.4 .0 > 0)
}

/// 版本号是哪一种：private（私有版）| public（公开版）
pub fn edition_of(v: &str) -> &'static str {
    if is_private_ver(v) {
        "private"
    } else {
        "public"
    }
}

/// 最近一次 `cca update --check` 查到的（kind=update 的那一份，PROTOCOL 5.1）：手机上那台电脑的一栏照它说有没有新版本
/// （remote/status.rs 的 update_of），不用再联网
pub fn update_check_file() -> String {
    path::join_all(&[&CCA_HOME, "update", "check.json"])
}

/// 记下这次查到的（update_check_file）；最新的版本、有没有新的变了就给配对的手机放一轮。出错不管
fn update_check_save(doc: &Dict) {
    let file = update_check_file();
    let old = load_quiet(&file).and_then(|v| v.as_dict()).unwrap_or_default();
    let same = |k: &str| old.get(k).map(|v| json::dumps(&v, json::LINE)) == doc.get(k).map(|v| json::dumps(&v, json::LINE));
    let saved = makedirs(&path::dirname(&file)).is_ok() && save_json(&file, &V::Dict(doc.clone()), Some(0o600), true).is_ok();
    if saved && !(same("latest") && same("available") && same("cca_version")) {
        crate::cmd::remote::status_kick();
    }
}

/// cca update --check [--json]：stdin 是 GitHub 上最近的发布（api.github.com 的 releases 列表，拿不到时是空的），
/// fallback 是 releases/latest 指向的正式版（列表拿不到时 bash 才去取，只有版本号）。按现在的版本挑：测试版上看更新的
/// 测试版和正式版，正式版上只看正式版（自动更新、不带版本号的 cca update 不变，只看正式版）；私有版只看私有版、公开版只看公开版
/// （私有版的列表是私有仓库的，bash 经 private-release 拿；版本号见 ver_key）。
/// mode=json：stdout 输出 kind=update 的文档（macos/PROTOCOL.md 5.1）；否则给 bash UP_LATEST / UP_AVAILABLE / UP_BETA /
/// UP_NOTES（更新说明的前几行）。一个版本都没拿到时退出码 1
pub fn cmd_update_check(args: &[String]) -> R<()> {
    arity("cmd_update_check", args, 1, 4)?;
    let (current, mode, fallback, repo) = (args[0].as_str(), arg(args, 1, ""), arg(args, 2, ""), arg(args, 3, ""));
    let beta = current.contains("-beta.");
    let private = is_private_ver(current);
    let input = io::read_stdin_text();
    let rels = json::loads(if input.is_empty() { "null" } else { &input })
        .ok()
        .and_then(|r| r.as_list())
        .map(|l| l.items())
        .unwrap_or_default();
    // (版本, 更新说明, 网址, 发布时间)
    let mut found: Vec<(String, V, String, V)> = Vec::new();
    for x in &rels {
        let x = x.as_dict().filter(|x| !x.truthy("draft"));
        let tag = x.as_ref().and_then(|x| x.get("tag_name")).filter(|tag| tag.truthy()).map_or(String::new(), |tag| tag.py_str());
        let v = if tag.starts_with(['v', 'V']) { &tag[1..] } else { &tag[..] };
        if ver_key(v).is_none() || (v.contains("-beta.") && !beta) || is_private_ver(v) != private {
            continue;
        }
        let x = x.expect("认得出版本号的一定是字典");
        let str_or_none = |k: &str| x.get(k).filter(|s| s.as_str().is_some());
        let url = str_or_none("html_url").map_or_else(|| format!("{repo}/releases/tag/{tag}"), |u| u.py_str());
        let published = parse_ts(&x.get("published_at").unwrap_or(V::None))?.map_or(V::None, V::Float);
        found.push((v.to_string(), str_or_none("body").unwrap_or(V::None), url, published));
    }
    let mut source = "releases";
    if found.is_empty() && ver_key(fallback).is_some() && is_private_ver(fallback) == private {
        found.push((fallback.to_string(), V::None, format!("{repo}/releases/tag/v{fallback}"), V::None));
        source = "latest";
    }
    // max(found, key=…)：一样大时取先出现的
    let Some(best) = found.iter().reduce(|best, f| if ver_key(&f.0) > ver_key(&best.0) { f } else { best }) else {
        return exit(1);
    };
    let available = ver_key(current).is_none_or(|now| ver_key(&best.0).is_some_and(|new| new > now));
    let notes = Some(&best.1).filter(|n| n.truthy());
    let doc = dict! {
        "version" => 1, "kind" => "update", "generated_epoch" => time(), "cca_version" => current,
        "channel" => if beta { "beta" } else { "stable" }, "edition" => edition_of(current), "source" => source,
        "latest" => best.0.as_str(), "available" => available,
        "notes" => notes.cloned().unwrap_or(V::None), "url" => best.2.as_str(), "published_epoch" => &best.3,
    };
    if !*RO {
        update_check_save(&doc);
    }
    if mode == "json" {
        out!("{}", json::dumps(&V::Dict(doc), json::FILE));
        return Ok(());
    }
    let notes = notes.map_or(String::new(), |n| n.py_str());
    let lines: Vec<&str> = text::splitlines(&notes).into_iter().map(text::strip).filter(|s| !s.is_empty()).take(3).collect();
    sh(&[
        ("UP_LATEST", &best.0),
        ("UP_AVAILABLE", if available { "1" } else { "" }),
        ("UP_BETA", if best.0.contains("-beta.") { "1" } else { "" }),
        ("UP_NOTES", &lines.join("\n")),
    ]);
    Ok(())
}

// --- cca _gui state / live -------------------------------------------------------------------------------------------------

/// `c.get(k) or {}`，接着就要 `.get()`：config.json 的一节（router、local）。手改成不是对象的真值时原来是没人接的 AttributeError
fn section(c: &Dict, k: &str) -> Dict {
    match c.get(k) {
        Some(V::Dict(d)) => d,
        Some(v) if v.truthy() => panic!("AttributeError: config.json 的 {k} 是 {}，不是对象", v.py_repr()),
        _ => Dict::new(),
    }
}

/// `x or None`
fn or_none(x: Option<V>) -> V {
    x.filter(|v| v.truthy()).unwrap_or(V::None)
}

/// bash 才知道的（找到的命令、App、Chrome）经 CCA_GUI_* 环境变量传进来，加上这一次读好的同步服务器、折合金额
struct GuiEnv<'a> {
    bin: Option<String>,
    app: Option<String>,
    chrome: bool,
    /// 这台设备用得了的同步服务器（hub.rs 的 hubs()）
    hubs: &'a [Hub],
    /// 记下备查的 API key 最近一次和各台服务器没同步成的原因
    key_errors: &'a [(HubKind, Option<String>)],
    /// 经各台服务器同步的账号数（config.hubs[] 的 accounts）
    counts: &'a mut Vec<HubKind>,
    cost: &'a mut CostView,
    /// 别的设备查到、经 Team 同步来的额度
    synced: &'a Synced,
    browser: &'a BrowserEnv,
}

type BrowserEnv = std::cell::LazyCell<super::browser::setup::Env>;

/// _gui state 里的一个账号（当前工具是它的工具）；cli 是 cli_view 的结果
/// 这个工具的账号的别名是哪些 Team 给的：别名被锁定了的（alias_locks，邮箱（小写）→ 锁定它的 Team 的名字）、各个 Team 给的（alias_candidates）
struct AliasInfo {
    locks: HashMap<String, String>,
    cands: HashMap<String, Vec<AliasFrom>>,
}

/// 账号的 team_aliases（PROTOCOL 2.2）：「恢复默认别名」能改回哪几个 Team 给的别名，[{team: 编号, name: Team 的名字, alias, locked?}]，照加入 Team
/// 的先后（alias_choices：先加入的那个锁定了别名时只有它）；locked（只在是 true 时写）：那个 Team 的管理员锁定了别名（选了它以后这台设备上改不了）。
/// 不是 Team 给了别名的官方账号（第三方 API 账号、键里没有邮箱的）是空的。email 是小写的
fn team_aliases_view(api: bool, email: &str, cands: &HashMap<String, Vec<AliasFrom>>) -> Vec<V> {
    let Some(fs) = cands.get(email).filter(|_| !api && !email.is_empty()) else { return Vec::new() };
    alias_choices(fs)
        .iter()
        .map(|f| {
            let d = dict! { "team" => f.tid.as_str(), "name" => f.team.as_str(), "alias" => f.alias.as_str() };
            if f.locked {
                d.set("locked", true);
            }
            V::Dict(d)
        })
        .collect()
}

fn gui_account(
    c: &Dict,
    k: &str,
    v: &V,
    procs: &[(i64, String)],
    badges: &[(Rc<str>, (String, &'static str))],
    pm: &Dict,
    src: &Dict,
    aliases: &AliasInfo,
    env: &mut GuiEnv,
    now: f64,
    cli: Dict,
) -> R<Dict> {
    let tool = t();
    let (a, e) = parse_key(k);
    let api = is_api(v);
    // T.state(c)['ports'].get(k)
    let port = match tool.state(c, false).at("ports") {
        V::Dict(ports) => ports.get(k).unwrap_or(V::None),
        other => panic!("AttributeError: ports 是 {}，不是对象", other.py_repr()),
    };
    let slot = if port.truthy() {
        Some(port.as_int().unwrap_or_else(|| panic!("TypeError: 端口是 {}，不是整数", port.py_repr())) - FIRST_PORT + 1)
    } else {
        None
    };
    let login = if api { "api" } else { login_code(k)? };
    let (mut usage, mut plan, mut cached, mut tier) = (V::None, None, None, "");
    if !api {
        // 没登录、登错了号的只有别的设备查到、经 Team 同步来的：套餐、档位也照那台设备上看到的
        let here = login == "logged_in";
        cached = usage_latest(k, here, env.synced)?;
        if here {
            let sub = or_none(cached.as_ref().and_then(|x| x.rl.get("plan")));
            plan = Some(tool.plan(k, &sub)?);
            tier = tool.plan_tier(k, &sub)?;
        } else if let Some(x) = &cached {
            (plan, tier) = (Some(x.plan.clone()).filter(|p| !p.is_empty()), x.tier);
        }
        // Antigravity 的额度在 quota_groups 里（几组，每组几个），没有 5 小时、本周这些窗口（PROTOCOL 3.1）
        if let Some(x) = cached.as_ref().filter(|_| tool.has_usage) {
            let mut row = usage_row(k, plan.as_deref().unwrap_or(""))?;
            row.source = "cache";
            row.at = Some(x.at);
            row.by = x.by.clone();
            row.rl = x.rl.clone();
            if here {
                row.outdated_login_plan = tool.outdated_login_plan(k)?;
            }
            let u = usage_entry(&row, now)?;
            if !here {
                u.set("use_first", V::None); // 这台设备上用不了它：不建议先用
            }
            usage = V::Dict(u);
        }
    }
    let pat = if api { None } else { app_proc_re(tool, &path::join(&adir(k), "desktop")) };
    let pid = pat.and_then(|pat| procs.iter().find(|(_, cmd)| pat.found(cmd)).map(|(p, _)| *p));
    let why = Dict::new();
    let has_bin = env.bin.is_some();
    if api {
        why.set("app", "api_account");
        why.set("web", "api_account");
        why.set("usage", "api_account");
    } else {
        if !tool.has_app {
            why.set("app", "unsupported"); // 现在三种工具都有（旧版 cca 的 agy 是它：那时还不能按账号打开 Antigravity App）
        } else if env.app.is_none() {
            why.set("app", "app_missing");
        } else if tool.kind == Kind::Codex && !has_bin {
            why.set("app", "tool_missing"); // ChatGPT App 打开前要用 codex 命令检查设置
        }
        // 这个账号用的浏览器（Google Chrome，启用了独立浏览器的是 CCA-Chromium）没装、还用不了：不拿系统默认的浏览器打开（不经账号的出口）
        let opens = if cfg!(target_os = "macos") { env.browser.opens(tool, &e).is_some() } else { env.chrome };
        if !opens {
            why.set("web", "no_chrome");
        }
        if !tool.has_usage {
            why.set("usage", "unsupported"); // 现在三种工具都有（旧版 cca 的 agy 是它）
        } else if !has_bin {
            why.set("usage", "tool_missing");
        } else if login != "logged_in" {
            why.set("usage", "not_logged_in");
        }
    }
    if !has_bin {
        why.set("cli", "tool_missing"); // 第三方 API 账号也是经 claude / codex 命令用的
    }
    let badge = badges
        .iter()
        .find(|(key, _)| &**key == k)
        .map(|(_, (label, color))| dict! { "label" => label.as_str(), "color" => *color });
    // 每周用量记的是本周的额度窗口：agy 没有这个窗口，额度分几组，每组的本周额度各记一份（usage_weeks_groups）
    let weeks = if api || !tool.has_usage || tool.kind == Kind::Agy { None } else { usage_weeks_view(k, now, cached.as_ref())? };
    let group_weeks =
        if !api && tool.has_usage && tool.kind == Kind::Agy { usage_weeks_groups_view(k, now, cached.as_ref())? } else { None };
    let can_cost = env.cost.on && tool.has_cost; // 折合金额（PROTOCOL 2.2 的 cost；第三方 API 账号也有）
    let lower = e.to_lowercase();
    // Team 的配置里的官方账号：节点被它固定
    let pinned = mapped(pm, k, v);
    // 设备统计、记下的 API key、折合金额经哪台服务器同步（这台设备用不了它走的那台时是 None）
    let hub = hub_of(env.hubs, src, k, v).map(|h| h.kind);
    if let Some(kind) = hub {
        env.counts.push(kind);
    }
    // 折合金额另外：第三方 API 账号经这台设备的第一个 Team 同步（4.0.25 起，cost.rs 的 COST_INDEX；设备统计、记下的 API key 照旧不同步）
    let cost_hub = if api { env.hubs.first().map(|h| h.kind) } else { hub };
    let plan_shown = plan.as_deref().filter(|p| !p.is_empty() && *p != "—");
    let can = Dict::new();
    for x in ["app", "web", "usage", "check", "cli"] {
        can.set(x, !why.has(x));
    }
    can.set("billing", !why.has("web") && !tool.billing_url.is_empty()); // 控制台的账单页（agy 是 Google Builders Hub 的福利页）和网页版走同一条路（cmd_web）
    can.set("limit_resets", tool.kind == Kind::Claude && !why.has("web")); // claude.ai 的用量页，只有 Claude 账号有
    can.set("gemini", false); // 4.0.23 的 Gemini 的 App 窗口（cca agy gemini）：4.0.24 去掉了（和网页版是同一个网页），总是 false（接口只加不删）
    can.set("policy_lock", false); // 以前是请维护者把节点锁进映射（cca policy request）：3.6.0 起没有映射了，总是 false（接口只加不删）
    can.set("devices", hub.is_some()); // 账号页的「设备」（PROTOCOL 3.4）
    can.set("api_key", true); // 记下 / 显示 / 复制 API key（cca [codex] key，PROTOCOL 4.10）

    // 模型检测（cca [codex|agy] fingerprint，PROTOCOL 3.6）：官方、第三方 API 账号都能查，要装了工具；Team 给的账号只在那个 Team 的
    // 管理员设备上查（这台设备是成员时 can_why 的 fingerprint 是 team_admin，4.0.25 起）
    let fp_member = super::fingerprint::limit::member_of(src, k, v).is_some();
    if fp_member {
        why.set("fingerprint", "team_admin");
    }
    can.set("fingerprint", !why.has("cli") && !fp_member);

    // 时区跟出口（cca [codex|agy] tz，PROTOCOL 4.4a）：官方账号在 macOS 上才有账号专属的浏览器和桌面 App
    can.set("exit_tz", !api && cfg!(target_os = "macos"));
    // 账号浏览器的资料：备份、恢复、导出、导入（cca [codex|agy] browser，PROTOCOL 4.4b）：同上，macOS 上的官方账号
    let with_browser = !api && cfg!(target_os = "macos");
    can.set("browser", with_browser);

    // 邮箱助手：账号页的「邮箱」一节（PROTOCOL 4.11），三种工具的官方账号写了邮箱就有（3.8.0 只有 Claude 的）。mail 还是只给 Claude 的
    // （交出去的是登录链接）：3.8.0 的 App 只看它，配邮箱、登记转发中转时不带工具前缀；ChatGPT、Antigravity 的（验证码）是 mail_code（3.8.1 起）
    let with_mail = !tool.mail_rules.is_empty() && !api && !e.is_empty();
    let gives_code = super::mail::gives_of(tool) == super::mail::Gives::Code;
    can.set("mail", with_mail && !gives_code);
    can.set("mail_code", with_mail && gives_code);
    can.set("ios_login", !api);
    can.set("cost", can_cost);
    // 自定义代理（cca [codex|agy] node use，PROTOCOL 4.6 的 node.custom）：Team 的配置固定了节点的官方账号不能换
    can.set("custom_proxy", super::accounts::node_free(k, v, pm));
    let share = hub.is_some() && matches!(tool.kind, Kind::Claude | Kind::Codex);
    let share_err =
        env.key_errors.iter().find(|(kind, _)| Some(*kind) == hub).and_then(|(_, e)| e.as_deref()).map_or(V::None, V::from);
    let cost = if can_cost { env.cost.account(tool, k, weeks.as_ref(), cost_hub) } else { V::None };
    let node = node_of(v);
    let health = health_view(k, v, now);
    // 账号的浏览器、App 的时区、语言和出口对不对得上（4.1.0 起，PROTOCOL 2.2；没有账号专属的浏览器和 App 的、还没测过出口的是 null）
    let exit_match = if with_browser {
        super::session::exit_match::state_view(tool, c, k, health.as_ref(), env.browser.dedicated(tool, &e))
    } else {
        V::None
    };
    let d = dict! {
        "key" => k, "id" => acct_id(k, tool), "alias" => a, "email" => e.as_str(), "name" => name_of(k), "label" => label_of(k),
        "kind" => if api { "api" } else { "oauth" }, "login" => login, "login_email" => if api { String::new() } else { tool.email(k)? },
        "plan" => plan_shown.unwrap_or(""), "plan_tier" => if plan_shown.is_some() { tier } else { "" },
        "node" => if node.is_empty() { V::None } else { V::from(&*node) }, "port" => &port, "slot" => slot,
        "group" => slot.map(|s| format!("CCA-{s}")),
        "pinned" => pinned, "pinned_node" => if !api && !e.is_empty() { pm.get(&lower).unwrap_or(V::None) } else { V::None },
        // 别名被 Team 的管理员锁定了（cca rename 不让改）
        "alias_locked" => !api && !e.is_empty() && aliases.locks.contains_key(&lower),
        // 「恢复默认别名」能改回哪几个 Team 给的别名（3.8.6 起）
        "team_aliases" => team_aliases_view(api, &lower, &aliases.cands),
        // 账号的浏览器和桌面 App 用出口所在地的时区（3.9.3 起；默认 true）
        "exit_tz" => super::session::exit_tz_of(tool, c, k),
        "exit_match" => exit_match,
        // 账号浏览器的资料：记录和本机的备份（4.0.27 起，PROTOCOL 2.2；can.browser 为假时是 null）
        "browser" => if with_browser { super::browser::state_view(tool, k, env.browser) } else { V::None },
        "is_last" => tool.state(c, false).get("last").is_some_and(|l| l.as_str() == Some(k)),
        "api" => if api {
            let d = v.as_dict().expect("is_api 说它是字典");
            V::Dict(dict! { "host" => api_host(&d), "model" => d.get("model").filter(|m| m.truthy()).unwrap_or_else(|| V::from("")) })
        } else {
            V::None
        },
        "badge" => badge,
        "app" => dict! { "running" => pid.is_some(), "pid" => pid }, "cli" => cli,
        "can" => can, "can_why" => why,
        "mail" => if with_mail { V::Dict(super::mail::mail_view(c, k, src.str(&lower).as_deref(), tool)) } else { V::None },
        "ios_login" => if !api { V::Dict(super::login::ios::account_view(c, k, tool)) } else { V::None },
        "api_key" => gui_api_key(c, k, v, share, &share_err)?,
        "usage" => usage, "usage_weeks" => weeks, "usage_weeks_groups" => group_weeks.map_or(V::None, V::from),
        "cost" => cost,
        // 实际模型（4.1.33 起，PROTOCOL 2.2）：近 30 天每次请求要的模型和服务器报的实际回答的模型对不对得上；只有 Gemini 的官方账号有
        // （features.actual_models），折合金额关着、近 30 天没有请求是 null
        "actual_models" => if can_cost && tool.has_actual && !api { env.cost.actual(tool, k) } else { V::None },
        "health" => health,
        // 上次模型检测的结论（PROTOCOL 2.2；没检测过是 null）
        "fingerprint" => super::fingerprint::report::state_view(tool, k),
        // 正在检测这个账号（这台设备上、别的设备上；3.9.18 起，PROTOCOL 2.2），没有是 null
        "fingerprint_busy" => super::fingerprint::report::busy_state(tool, k),
        "hub" => hub.map(|h| h.name()),
    };
    // 这个账号是哪个 Team 给的（编号；不是 Team 给的没有这一项）：不看它的服务器这台设备用不用得了。第三方 API 账号不是谁给的
    // （键里的邮箱碰巧和 Team 给的一样也不算：Team 的配置只管官方账号）
    if let Some(tid) = src.str(&lower).filter(|_| !api) {
        d.set("team", &*tid);
    }
    // Team 不再给了、这台设备本来就有的账号，还没定收起来还是留着（3.9.6 起，ctx.rs 的 team_drop）：{team: 编号, name: Team 的名字}
    // （名字读不出来——退出了那个 Team——时不写 name）；App 问收起来还是留着（cca team dropped park|keep）。定了的、别的账号没有这一项
    if let Some(dr) = team_dropped_open(&tool.state(c, false)).dict(&acct_id(k, tool)).filter(|_| !api) {
        let e = dict! { "team" => dr.at("team") };
        if dr.str("name").is_some_and(|n| !n.is_empty()) {
            e.set("name", dr.at("name"));
        }
        d.set("team_dropped", e);
    }
    Ok(d)
}

/// cca _gui state：图形界面的只读快照，三个工具一起。CCA_RO=1 下运行：对账只在内存里做，不写文件、不往 stderr 说
/// （本来会做的改动在 notices 里）。读不了的文件报在 errors 里，不退出。stdin 是路由器端代码（算同步摘要）；
/// bash 才知道的（找到的命令、App、Chrome）经 CCA_GUI_* 环境变量传进来
pub fn cmd_gui_state(args: &[String]) -> R<()> {
    arity("cmd_gui_state", args, 0, 0)?;
    let out = gui_snapshot(true)?;
    out!("{}", json::dumps(&V::Dict(out), json::FILE));
    Ok(())
}

/// _gui state 的那一份（不打印）。stdin：读 stdin 上的路由器端代码（算同步摘要）；远程会话给手机的账号状态（remote/status.rs）
/// 不要同步摘要，不读
pub fn gui_snapshot(stdin: bool) -> R<Dict> {
    snapshot(stdin, false)
}

/// 给手机的账号状态的那一份（remote/status.rs）：不读 stdin，cost_total.removed 另带按账号分开的几份（each：手机照账号摘要去重，
/// _gui state 不带）
pub fn gui_snapshot_for_phone() -> R<Dict> {
    snapshot(false, true)
}

fn snapshot(stdin: bool, removed_each: bool) -> R<Dict> {
    let now = time();
    let mut errors: Vec<V> = Vec::new();
    let raw = match load_quiet(&CFG) {
        Some(V::Dict(raw)) => raw,
        _ => {
            errors.push(V::Dict(
                dict! { "code" => "config_unreadable", "tool" => V::None, "message" => format!("{} 读不了或格式不对", *CFG) },
            ));
            Dict::new()
        }
    };
    let c = cfg_fill(raw);
    for tool in tools() {
        if !path::exists(&tool.table) {
            if tool.kind == Kind::Claude {
                tool.set_tab(Some(Dict::new()));
            }
            continue;
        }
        let Some(V::Dict(table)) = load_quiet(&tool.table) else {
            errors.push(V::Dict(dict! { "code" => "table_unreadable", "tool" => tool.name, "message" => format!("{} 读不了或格式不对", tool.table) }));
            continue;
        };
        tool.set_ids(&table);
        tool.set_tab(Some(table));
    }
    reconcile_all(&c)?;
    let code = if stdin { io::read_stdin_text() } else { String::new() };
    let (r, loc) = (section(&c, "router"), section(&c, "local"));
    // local_want 只在配了内置代理时才算（没配时原来也不调它）
    let want = if loc.truthy("client") { local_want(&c)? } else { String::new() };
    let lnames = local_names(&c);
    // who = {端口: (工具名, 键)}：端口一样的后来的算数
    let port_key = |p: &V| p.py_repr();
    let mut who: HashMap<String, (&'static str, Rc<str>)> = HashMap::new();
    for (tool, k, _, p) in pool(&c) {
        who.insert(port_key(&p), (tool.name, k));
    }
    let local_name = |n: &V| match n.as_str() {
        Some(s) => lnames.get(s).unwrap_or_else(|| n.clone()),
        None => n.clone(),
    };
    let mut slots: Vec<V> = Vec::new();
    for (s, (g, p, order)) in slot_orders(&c, false).into_iter().enumerate() {
        let tk = who.get(&port_key(&V::Int(p)));
        let first = order.first().cloned().unwrap_or_else(|| panic!("IndexError: 槽位 {g} 没有节点"));
        slots.push(V::Dict(dict! {
            "slot" => s + 1, "group" => g, "port" => p, "tool" => tk.map(|x| x.0), "key" => tk.map(|x| V::from(&x.1)),
            "node" => &first, "local_node" => local_name(&first),
        }));
    }
    let users = Dict::new();
    for (tool, k, v, _) in pool(&c) {
        let node = node_of(&v);
        let list = users.setdefault(&node, List::new()).as_list().expect("刚放进去的");
        list.push(dict! { "tool" => tool.name, "key" => k });
    }
    let nodes = c.at("nodes");
    let node_rows: Vec<V> = match &nodes {
        V::List(l) => l
            .items()
            .iter()
            .map(|n| {
                let used = n.as_str().and_then(|s| users.get(s)).unwrap_or_else(|| V::List(List::new()));
                V::Dict(dict! { "name" => n, "local_name" => local_name(n), "users" => used })
            })
            .collect(),
        other => panic!("TypeError: nodes 是 {}，不是列表", other.py_repr()),
    };
    let host = r.get("host").filter(|h| h.truthy());
    let local_sync = if !loc.truthy("client") {
        "n/a"
    } else if loc.get("applied").is_some_and(|a| a.as_str() == Some(want.as_str())) {
        "ok"
    } else {
        "pending"
    };
    let local = local_info(&c);
    // 维护者的共享（PROTOCOL 2.2 的 config.policy）：3.6.0 起没有了，总是关着的样子（这一项留着：App 的接口只加不删）
    let policy = dict! {
        "configured" => false, "repo" => V::None, "next_check_epoch" => V::None, "state" => "off", "accounts" => 0, "parked" => 0,
    };
    let out = dict! {
        "version" => 1, "kind" => "state", "generated_at" => now, "cca_version" => getenv("CCA_VERSION").unwrap_or_default(),
        "errors" => V::None, "notices" => V::None,
        "config" => dict! {
            "route_pref" => c.get("route").filter(|x| x.truthy()).unwrap_or_else(|| V::from("auto")),
            "router" => dict! {
                "configured" => host.is_some(), "host" => host.clone(), "ssh_port" => r.get("port").filter(|x| x.truthy()).unwrap_or(V::Int(22)),
                "proxy_host" => c.get("proxy_host").filter(|x| x.truthy()).or_else(|| host.clone()),
            },
            "local" => &local,
            "nodes" => &nodes, "min_trust" => c.at("min_trust"), "leak_check" => !matches!(c.get("leak_check"), Some(V::Bool(false))),
            "update" => c.at("update"),
            // cca 启动的会话显示本次金额和额度（meter.rs；折合金额关掉了时开着也不显示）
            "cost_line" => super::meter::line_switch(&c),
            // Codex 的自动审查按哪个模型折算（cost/review.rs；cca cost review）
            "cost_review" => super::cost::review_doc(&c),
            // 模型检测的阈值：三种工具各是多少（fingerprint/threshold.rs；cca [codex|agy] fingerprint threshold）
            "fingerprint_threshold" => super::fingerprint::threshold::doc(&c),
            // 官方账号的会话限制：每一项现在的、默认的、能选的（session/limit.rs 的 KNOBS；cca session-limits）
            "session_limits" => super::session::limit::doc(&c),
            // 账号风控的策略：哪种工具的账号查、启动前拦不拦、同仓切号冷却、跨国跳变窗口、死号仓库隔离期、触发 SafeGuard 后提不提醒
            // （risk/settings.rs；cca risk set）
            "risk" => super::risk::settings::doc(&c),
            // 并行评审请哪个账号（review.rs；cca reviewer）：reviewer 是 Claude Code 的会话的（旧版的 App 只认它），reviewers 是三种工具各一份
            "reviewer" => super::review::doc(&c, crate::core::tool::claude()),
            "reviewers" => super::review::docs(&c),
            // 私有版的 GitHub 令牌（edition.rs：存着没有、掩码、GitHub 还认不认；不读钥匙串）
            "private_token" => super::edition::token_view(),
            "policy" => &policy,
            "onboarded" => onboarded(&c),
            // iOS 远程设备登录的全局默认设置（login/ios.rs；cca [codex|agy] ios）
            "ios_login" => super::login::ios::defaults_view(&c),
            // 浏览器服务有哪几档（team/plans.rs；cca team plans）：App 照它画对照表，不写死配额
            "browser_plans" => super::team::plans::plans_doc(),
        },
        "routing" => dict! {
            "first_port" => FIRST_PORT, "pool_size" => pool_size(&c),
            "sync" => if host.is_none() { "n/a" } else if c.get("synced").is_some_and(|s| s.as_str() == Some(sync_digest(&c, &code).as_str())) { "ok" } else { "pending" },
            "local_sync" => local_sync,
            "slots" => slots,
            "nodes" => node_rows,
        },
        "tools" => List::new(),
    };
    let procs = gui_procs();
    local.set("udp", udp_view(&c, Some(&procs))); // 本机 UDP 走节点（只在 macOS 上，别的系统是 null）
    let hubs = hubs()?;
    let kinds: Vec<HubKind> = hubs.iter().map(|h| h.kind).collect();
    // 别的设备查到、经 Team 同步来的额度
    let synced = Synced::of(&hubs);
    // 记下备查的 API key 最近一次和各台服务器没同步成的原因（api_key 的 sync_error）
    let key_errors: Vec<(HubKind, Option<String>)> = kinds.iter().map(|k| (*k, keyshare_error(*k))).collect();
    // 折合金额：读一次统计好的（cost/ 里的），各账号按时段切
    let mut cv = CostView::new(&c, now, &kinds);
    cv.removed_each = removed_each;
    let entries = out.list("tools").expect("刚建的");
    let mut enabled_ids: Vec<&'static str> = Vec::new();
    let mut counts: Vec<HubKind> = Vec::new();
    // 各账号现在开着的会话（`工具:会话 id`；cost_sessions[].resume 的 running）
    let mut open = std::collections::HashSet::new();
    // 账号浏览器的安装引导、Team 的配置几个账号共用的一份（用到才读：只有 macOS 上的官方账号有）
    let browser: BrowserEnv = std::cell::LazyCell::new(super::browser::setup::Env::load);
    for tool in tools() {
        let name = tool.name.to_uppercase();
        let var = |suffix: &str| getenv(&format!("CCA_GUI_{name}_{suffix}")).filter(|s| !s.is_empty());
        let mut env = GuiEnv {
            bin: var("BIN"),
            app: var("APP"),
            chrome: getenv("CCA_GUI_CHROME").as_deref() == Some("1"),
            hubs: &hubs,
            key_errors: &key_errors,
            counts: &mut counts,
            cost: &mut cv,
            synced: &synced,
            browser: &browser,
        };
        let enabled = tool.kind == Kind::Claude || path::exists(&tool.table);
        let entry = dict! {
            "id" => tool.name, "label" => tool.label, "app_label" => tool.app_label,
            "cli_prefix" => text::split_ws(tool.cmd).into_iter().skip(1).map(V::from).collect::<Vec<V>>(),
            "features" => dict! {
                "app" => tool.has_app, "api" => tool.has_api, "usage" => tool.has_usage, "cost" => tool.has_cost,
                "actual_models" => tool.has_actual,
            },
            "enabled" => enabled, "bin" => env.bin.clone(), "app" => dict! { "installed" => env.app.is_some(), "path" => env.app.clone() },
            "chrome" => env.chrome, "settings_problems" => List::new(), "errors" => List::new(), "last" => V::None, "accounts" => List::new(),
        };
        if let Some(table) = tool.tab().filter(|_| enabled) {
            let _using = Using::tool(tool);
            entry.set("settings_problems", tool.settings_problems().into_iter().map(V::from).collect::<Vec<V>>());
            let official = Dict::new();
            for (k, v) in table.items() {
                if !is_api(&v) {
                    official.set(k, v);
                }
            }
            let badges = launcher_badges(&c, &official, &launcher_names(&official));
            let (pm, src) = (policy_map(tool, Some(&c)), policy_sources(tool));
            let aliases = AliasInfo {
                locks: alias_locks(tool, &table, &tool.state(&c, false)),
                cands: alias_candidates(tool).into_iter().collect(),
            };
            entry.set(
                "errors",
                tool.errs().into_iter().map(|m| V::Dict(dict! { "code" => "table_invalid", "message" => m })).collect::<Vec<V>>(),
            );
            entry.set("last", or_none(tool.state(&c, false).get("last")));
            let marks: Vec<(Rc<str>, Vec<Dict>)> = table.keys().into_iter().map(|k| (k.clone(), cli_marks_usd(&k))).collect();
            // 没有登记时不跑 ps
            let pids: Vec<i64> = marks.iter().flat_map(|(_, ms)| ms.iter().map(|m| m.at("pid").as_int().unwrap_or(0))).collect();
            let starts = proc_starts(&pids);
            marks.iter().for_each(|(_, ms)| cli_open(tool.name, ms, &starts, &mut open));
            let accounts = List::new();
            for ((k, v), (_, ms)) in table.items().into_iter().zip(marks.iter()) {
                accounts.push(gui_account(&c, &k, &v, &procs, &badges, &pm, &src, &aliases, &mut env, now, cli_view(ms, &starts))?);
            }
            entry.set("accounts", accounts);
        }
        if enabled {
            enabled_ids.push(tool.name);
        }
        entries.push(entry);
    }
    // 同步服务器（PROTOCOL 2.2 的 config.hubs）：经它同步的账号数是上面数的
    let hub_list = hub_entries(|kind| counts.iter().filter(|k| **k == kind).count())?;
    out.dict("config").expect("刚建的").set("hubs", hub_list);
    // 这台设备在哪些 Team 里（PROTOCOL 2.2 的 config.teams，照加入的先后；一个都不在时没有这一项）
    let team_list = super::team::team_rows();
    if !team_list.is_empty() {
        out.dict("config").expect("刚建的").set("teams", team_list);
    }
    // 代理中转：路由器、内置代理各用哪一个、优选 IP（relay.rs；cca relay）。没有 Team 定中转时没有这一项
    if let Some(d) = super::relay::state_doc(&c) {
        out.dict("config").expect("刚建的").set("relay", d);
    }
    // dict.fromkeys(RO_BAD)：重复的只留先来的
    let mut seen: Vec<(String, String)> = Vec::new();
    for bad in RO_BAD.with(|b| b.borrow().clone()) {
        if !seen.contains(&bad) {
            errors.push(V::Dict(dict! { "code" => "account_unreadable", "tool" => bad.0.as_str(), "message" => format!("{} 读不了或格式不对（当作没登录）", bad.1) }));
            seen.push(bad);
        }
    }
    out.set("errors", errors);
    out.set("notices", NOTICES.with(|n| n.borrow().iter().cloned().map(V::Dict).collect::<Vec<V>>()));
    let total = cv.total(&enabled_ids);
    // 并行评审评过的会话（PROTOCOL 2.2 的 reviews：App 的评审导图；review/log.rs），折合金额关着也有
    let logged = super::review::logs();
    let published = crate::cmd::cost::Published::load();
    let desk = super::past::Desk::new(&c, open, &published, &logged);
    out.set("reviews", super::review::map(&logged, &desk));
    // 这台设备上的会话各花了多少（PROTOCOL 2.2 的 cost_sessions：最后使用的在前，cost_sessions_by_usd：金额多的在前；App 的「会话用量」
    // 按时间、按金额，cost/sessions.rs；只在本机，不经 Team 同步；每种工具各最多 SESS_STATE 个）：折合金额用不了时和 cost_total 一样是 null
    let (sessions, by_usd) = if matches!(total, V::None) {
        (V::None, V::None)
    } else {
        let links = super::review::Links::new(&logged);
        let orders = [SessOrder::Recent, SessOrder::Usd];
        let mut two = sessions_views(&published, &enabled_ids, SESS_STATE, now, &orders, &links, &desk).into_iter().map(V::from);
        (two.next().unwrap_or(V::None), two.next().unwrap_or(V::None))
    };
    // 实际模型里认不出是哪个账号的（PROTOCOL 2.2 的顶层 actual_models：Antigravity App 里的、不经 cca 启动的 agy 的）：折合金额用不了、
    // 没启用 Antigravity 时是 null
    let actual = if matches!(total, V::None) || !tools().iter().any(|t| t.has_actual && enabled_ids.contains(&t.name)) {
        V::None
    } else {
        V::Dict(dict! { "days" => crate::cmd::cost::ACTUAL_DAYS, "unattributed" => cv.actual_unknown() })
    };
    out.set("cost_total", total);
    out.set("actual_models", actual);
    out.set("cost_sessions", sessions);
    out.set("cost_sessions_by_usd", by_usd);
    // 账号风控与同工具多账号关联图谱（PROTOCOL 2.2 的顶层 risk 与账号级 risk；CCA_RO=1 纯内存只读）。没开检测的工具（默认 ChatGPT、Gemini）
    // 账号的 risk 是 null，只有确认过封禁的那几个有
    let (risk_summary, risk_per_acct) =
        super::risk::model::build_gui_risk(&c, &enabled_ids, now, super::risk::model::watched_report);
    // 测试里关着（CCA_RISK=off，和 cca ls 一样）：假环境的几个账号同一个出口，都是高风险，不拿它压「建议先用」
    let risk_off = super::risk::settings::RiskSettings::current_with_cfg(&c).env_off;
    // 触发 SafeGuard 的次数、建议停到什么时候（PROTOCOL 2.2 的 accounts[].safeguard、顶层 safeguard；risk/safeguard.rs）。正建议停一停的
    // 也不「建议先用」
    let guards = super::risk::safeguard::Guards::load(now);
    for tool_v in entries.items() {
        if let Some(td) = tool_v.as_dict() {
            let tid = td.str("id").map(|s| s.to_string()).unwrap_or_default();
            let table = tools().iter().find(|t| t.name == tid).and_then(|t| Some((t, t.tab()?)));
            if let Some(accs) = td.list("accounts") {
                for av in accs.items() {
                    if let Some(ad) = av.as_dict() {
                        let k = ad.str("key").map(|s| s.to_string()).unwrap_or_default();
                        let warn = !risk_off
                            && risk_per_acct
                                .get(&(tid.clone(), k.clone()))
                                .is_some_and(|rd| rd.str("glance").is_some_and(|g| !g.is_empty()));
                        let guard = table.as_ref().and_then(|(tool, table)| guards.tally(tool, &k, &table.at(&k)));
                        let slow_down = guards.warn && guard.as_ref().is_some_and(|x| x.back.until.is_some());
                        let rv = risk_per_acct.get(&(tid.clone(), k)).cloned().map_or(V::None, V::Dict);
                        ad.set("risk", rv);
                        ad.set("safeguard", guard.map(|x| x.doc()));
                        if warn || slow_down {
                            if let Some(ud) = ad.dict("usage") {
                                ud.set("use_first", V::None);
                            }
                        }
                    }
                }
            }
        }
    }
    out.set("risk", risk_summary);
    out.set("safeguard", guards.doc());
    // Claude 墓碑（PROTOCOL 2.2 的顶层 cemetery）：Claude 账号用了多久、哪些被封了；用量用上面读好的那一份折合金额
    out.set("cemetery", super::risk::cemetery::build_claude_cemetery(&c, &cv, now));
    Ok(out)
}

/// 这台 Mac 连不连得上这些端口：{端口: bool}（并行，每个最多 1 秒；用 PATH 里的 nc，和 probe 一样）
fn gui_reach(host: &str, ports: &[i64]) -> HashMap<i64, bool> {
    let handles: Vec<(i64, std::thread::JoinHandle<bool>)> = ports
        .iter()
        .map(|p| {
            let (host, port) = (host.to_string(), p.to_string());
            let handle = std::thread::spawn(move || {
                let wait = if cfg!(target_os = "macos") { "-G" } else { "-w" };
                let cmd = Proc::new(["nc", "-z", wait, "1", host.as_str(), port.as_str()])
                    .stdin(In::Null)
                    .stdout(Out::Null)
                    .stderr(Out::Null)
                    .timeout(5.0);
                cmd.run().is_ok_and(|done| done.rc == 0)
            });
            (*p, handle)
        })
        .collect();
    handles.into_iter().map(|(p, h)| (p, h.join().unwrap_or(false))).collect()
}

/// 路由器 status() 的槽位行
static GUI_SLOT_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"^槽位 (CCA-\d+) :(\d+) (监听中|未监听) → (.*?)(?:（应为 .*）)?$"));

/// cca _gui live：端口池的实况（只读）。stdin 是 bash 收集的原始数据：在路由器上是这一版 router_sh 的 status 输出
/// （rc 是 ssh 的退出码），在本机是控制接口的 V<TAB>状态码、逐组 G<TAB>组<TAB>状态码<TAB>选中的节点。
/// 应选的节点按这台 Mac 的账号表算（不看路由器上的应为），选中的不一样就是 drift，同步一次就好
pub fn cmd_gui_live(args: &[String]) -> R<()> {
    arity("cmd_gui_live", args, 1, 5)?;
    let (route, host, rc, at_home) = (args[0].as_str(), arg(args, 1, ""), arg(args, 2, "0"), arg(args, 3, ""));
    let c = ctx()?.0;
    let input = io::read_stdin_text();
    let r = section(&c, "router");
    // 连不连得上路由器（不管经哪块网卡）；at_home 是算不算在家（只经 VPN、ZeroTier 这类虚拟网卡连得到的不算）
    let reach_arg = match arg(args, 4, "") {
        "" => at_home,
        given => given,
    };
    let rhost = r.get("host").filter(|h| h.truthy());
    let router = dict! {
        "configured" => rhost.is_some(), "host" => rhost.clone(), "reachable" => reach_arg == "yes", "backend" => V::None,
        "running" => V::None, "hook" => V::None, "cron" => V::None, "error" => V::None,
    };
    let local = local_info(&c).copy();
    local.set("running", V::None);
    local.set("error", V::None);
    let lines: Vec<&str> = text::splitlines(&input).into_iter().filter(|l| !text::strip(l).is_empty()).collect();
    // 各组：选中的节点（没有是 None）、内核里有没有、在不在监听
    let (mut sel, mut inkernel, mut listening): (HashMap<String, Option<String>>, HashMap<String, bool>, HashMap<String, bool>) =
        Default::default();
    if route == "router" {
        if rhost.is_none() {
            router.set("error", dict! { "code" => "not_configured", "message" => "还没配置路由器（cca router setup）" });
        } else if reach_arg != "yes" {
            router.set("error", dict! { "code" => "unreachable", "message" => format!("连不上路由器 {}", r.get("host").unwrap_or(V::None).py_str()) });
        } else if rc != "0" {
            router.set("error", dict! { "code" => if rc == "255" { "unreachable" } else { "status_failed" }, "message" => lines.last().copied().unwrap_or("") });
        } else {
            for l in &lines {
                if let Some(m) = re!(r"^(OpenClash|ShellCrash)：(运行中|未运行)").match_(l) {
                    router.set("backend", m.g(1));
                    router.set("running", m.g(2) == "运行中");
                } else if l.starts_with("钩子：") {
                    router.set("hook", *l == "钩子：已安装");
                } else if l.starts_with("自愈 cron：") {
                    router.set("cron", *l == "自愈 cron：已安装");
                } else if let Some(m) = GUI_SLOT_RE.match_(l) {
                    let (g, now) = (m.g(1).to_string(), m.g(4));
                    listening.insert(g.clone(), m.g(3) == "监听中");
                    let known = now != "（内核里没有）";
                    inkernel.insert(g.clone(), known);
                    sel.insert(g, if known && !now.is_empty() && now != "?" { Some(now.to_string()) } else { None });
                }
            }
            if matches!(router.get("running"), Some(V::Bool(false))) {
                router.set(
                    "error",
                    dict! { "code" => "not_running", "message" => format!("{} 没在运行", router.at("backend").py_str()) },
                );
            }
        }
    } else if route == "local" {
        if !local.truthy("configured") {
            local.set("error", dict! { "code" => "not_configured", "message" => "还没配置内置代理（cca local setup）" });
        }
        for l in &lines {
            let f: Vec<&str> = l.split('\t').collect();
            if f[0] == "V" && f.len() > 1 {
                local.set("running", f[1] == "200");
            } else if f[0] == "G" && f.len() > 2 {
                inkernel.insert(f[1].to_string(), f[2] == "200");
                let now = f.get(3).copied().unwrap_or("");
                sel.insert(f[1].to_string(), if f[2] == "200" && !now.is_empty() { Some(now.to_string()) } else { None });
            }
        }
        if local.truthy("configured") && matches!(local.get("running"), Some(V::Bool(false))) {
            local.set("error", dict! { "code" => "not_running", "message" => format!("{} 没在运行", local.at("name").py_str()) });
        }
    }
    let mut who: HashMap<i64, (&'static str, Rc<str>)> = HashMap::new();
    for (tool, k, _, p) in pool(&c) {
        if let Some(p) = p.as_int() {
            who.insert(p, (tool.name, k));
        }
    }
    let plan = slot_orders(&c, route == "local");
    let probe = !host.is_empty() && route != "none";
    let reach = if probe {
        gui_reach(host, &plan.iter().map(|(_, p, _)| *p).filter(|p| who.contains_key(p)).collect::<Vec<_>>())
    } else {
        HashMap::new()
    };
    let mut slots: Vec<V> = Vec::new();
    let summary = dict! { "ok" => 0, "drift" => 0, "closed" => 0, "unknown" => 0, "empty" => 0 };
    for (i, (g, p, order)) in plan.iter().enumerate() {
        let tk = who.get(p);
        let s = sel.get(g).cloned().flatten();
        let expected = order.first().cloned().unwrap_or_else(|| panic!("IndexError: 槽位 {g} 没有节点"));
        let reachable = reach.get(p).copied();
        let st = if tk.is_none() {
            "empty"
        } else if !probe {
            "unknown"
        } else if reachable != Some(true) {
            "closed"
        } else {
            match &s {
                None => "unknown",
                Some(s) if expected.as_str() != Some(s.as_str()) => "drift",
                Some(_) => "ok",
            }
        };
        summary.set(st, summary.at(st).as_int().unwrap_or(0) + 1);
        let listens = if route == "router" { listening.get(g).copied() } else { tk.and(reachable) };
        slots.push(V::Dict(dict! {
            "slot" => i + 1, "group" => g.as_str(), "port" => *p, "tool" => tk.map(|x| x.0), "key" => tk.map(|x| V::from(&x.1)),
            "expected" => &expected, "selected" => s, "in_kernel" => inkernel.get(g).copied(),
            "listening" => listens, "reachable" => tk.and(reachable), "state" => st,
        }));
    }
    let doc = dict! {
        "version" => 1, "kind" => "live", "generated_at" => time(), "route" => route,
        "route_pref" => c.get("route").filter(|x| x.truthy()).unwrap_or_else(|| V::from("auto")),
        "at_home" => at_home == "yes", "proxy_host" => if host.is_empty() { V::None } else { V::from(host) },
        "router" => router, "local" => local, "slots" => slots, "summary" => summary,
    };
    out!("{}", json::dumps(&V::Dict(doc), json::FILE));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// tests/presence.rs 的 keyshare 里看 gui_api_key 的那几处：_gui state 的 api_key 照 config.json 里
    /// 记下的说（存了没有、掩码、什么时候记下的、从哪台设备同步来的），会同步的账号带上最近一次没同步成的原因
    #[test]
    fn api_key_like_python_test() {
        let key = "alice(alice@example.com)";
        let aid = acct_id(key, t());
        let node = V::from("US-A");
        let dump = |c: &Dict, share: bool, err: &V| {
            json::dumps(&V::Dict(gui_api_key(c, key, &node, share, err).unwrap()), json::Fmt::new().utf8())
        };
        let hint = key_hint(&format!("sk-ant-api03-{}", "a".repeat(40)));
        assert_eq!(hint, "sk-ant-…aaaa");
        let booked = |extra: Dict| {
            let h = dict! { "host" => "reference", "hint" => hint.as_str() };
            h.update(&extra);
            dict! { "ref_keys" => crate::list![aid.as_str()], "key_hints" => dict! { aid.as_str() => h } }
        };
        // 别的设备上记下、同步来的（keyshare_round 存的时候带着记下的时间和那台设备的名字）
        assert_eq!(
            dump(&booked(dict! { "at" => 1795000000.25, "from" => "alice-mbp" }), true, &V::None),
            r#"{"saved": true, "hint": "sk-ant-…aaaa", "source": "keychain", "shared": true, "saved_epoch": 1795000000.25, "from_device": "alice-mbp", "sync_error": null}"#,
            "App 照记下的说：从哪台设备来的、什么时候记下的"
        );
        // 这台设备自己记下的：没有来源
        assert_eq!(
            dump(&booked(dict! { "at" => 1795000000.25 }), true, &V::None),
            r#"{"saved": true, "hint": "sk-ant-…aaaa", "source": "keychain", "shared": true, "saved_epoch": 1795000000.25, "from_device": null, "sync_error": null}"#
        );
        // 删掉了（别的设备上删掉、同步过来也一样）：没存
        assert_eq!(
            dump(&Dict::new(), true, &V::None),
            r#"{"saved": false, "hint": "", "source": "", "shared": true, "saved_epoch": null, "from_device": null, "sync_error": null}"#
        );
        // 最近一次没同步成的原因：会同步的账号才说
        let err = V::from("「书房组」的同步服务器：连不上");
        let said = |share: bool| gui_api_key(&booked(Dict::new()), key, &node, share, &err).unwrap().at("sync_error");
        assert!(said(true).py_eq(&err));
        assert!(said(false).is_none(), "不同步的账号不说");
    }

    #[test]
    fn ver_key_orders_like_bash_ver_gt() {
        let k = |s: &str| ver_key(s).unwrap();
        assert!(k("3.4.1") > k("3.4.1-beta.9") && k("3.4.1-beta.10") > k("3.4.1-beta.9") && k("3.10.0") > k("3.9.9"));
        assert!(k("3.4.1-beta.1") > k("3.4.0") && k("10.0.0") > k("9.99.99") && k("03.4.1") == k("3.04.1"));
        assert!(k("99999999999999999999999.0.0") > k("9999999999999999999999.0.0"));
        assert!(
            ver_key("3.4").is_none() && ver_key("v3.4.1").is_none() && ver_key("3.4.1-rc.1").is_none() && ver_key("").is_none()
        );
        assert!(ver_key("3.4.1\n").is_some()); // `$` 在结尾的换行前也算（Python 就是这样）
    }

    #[test]
    fn private_versions_sit_between_public_ones() {
        // 私有版多一段编号：排在同号的公开版后面、下一个公开版（和它的测试版）前面；和 bash 的 ver_gt、Swift 的 AppVersion 一样
        let k = |s: &str| ver_key(s).unwrap();
        assert!(k("3.8.13.1") > k("3.8.13") && k("3.8.13.2") > k("3.8.13.1") && k("3.8.13.10") > k("3.8.13.9"));
        assert!(k("3.8.14-beta.1") > k("3.8.13.99") && k("3.8.14") > k("3.8.13.1"));
        assert!(
            k("3.8.14-beta.1.1") > k("3.8.14-beta.1")
                && k("3.8.14-beta.2") > k("3.8.14-beta.1.1")
                && k("3.8.14") > k("3.8.14-beta.1.1")
        );
        assert!(ver_key("3.8.13.0").is_none() && ver_key("3.8.13.1.1").is_none() && ver_key("3.8.13-beta.1.").is_none());
        assert!(
            is_private_ver("3.8.13.1")
                && is_private_ver("3.8.14-beta.1.2")
                && !is_private_ver("3.8.13")
                && !is_private_ver("3.8.14-beta.1")
        );
        assert!(!is_private_ver("坏的") && edition_of("3.8.13.1") == "private" && edition_of("3.8.13") == "public");
    }
}
