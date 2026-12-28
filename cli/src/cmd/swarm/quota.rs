//! 圈定的账号各剩多少额度：和 `_gui state` 一样只读本地缓存的用量、Team 里别的设备同步来的（gui.rs 那一段：`usage_latest` + `usage_row` +
//! `usage_entry`），不联网。领队拿它挑账号（cca 不替它挑：docs/dev/swarm.md 第 1 条），bash 的 `cmd_swarm` 拿它列给用户圈

use crate::cmd::gui::login_code;
use crate::cmd::usage::{sync::Synced, usage_entry, usage_latest, usage_row};
use crate::core::ctx::ctx;
use crate::core::model::{acct_id, is_api, parse_key};
use crate::core::tool::{tools, Tool, Using};
use crate::dict;
use crate::py::obj::{Dict, V};
use crate::py::time::time;
use crate::py::R;

/// 账号给人看的名字：别名，没有别名是邮箱
pub fn shown(key: &str) -> String {
    let (a, e) = parse_key(key);
    if a.is_empty() {
        e
    } else {
        a
    }
}

pub fn tool_named(name: &str) -> Option<&'static Tool> {
    tools().iter().find(|t| t.name == name)
}

/// 这个工具的账号表里，身份是 id（`acct_id`：按邮箱，改别名不变）的那个账号现在的键
pub fn key_of(tool: &Tool, id: &str) -> Option<String> {
    let _u = Using::tool(tool);
    let (_, table, _) = ctx().ok()?;
    table.keys().iter().find(|k| acct_id(k, tool) == id).map(|k| k.to_string())
}

/// 一个账号的一行：工具、名字、是不是第三方 API 账号、登录状态、套餐、缓存的用量（`usage_entry` 去掉键和邮箱）。synced 是别的设备同步来的
/// 额度（`Synced::load`：几个账号读一次）
pub fn row(tool: &Tool, key: &str, synced: &Synced) -> R<Dict> {
    let _u = Using::tool(tool);
    let (_, table, _) = ctx()?;
    let v = table.get(key).unwrap_or(V::None);
    let api = is_api(&v);
    let login = if api { "api" } else { login_code(key)? };
    let out = dict! { "tool" => tool.name, "label" => tool.label, "account" => shown(key), "api" => api, "login" => login };
    if api || login != "logged_in" {
        return Ok(out);
    }
    let cached = usage_latest(key, true, synced)?;
    let sub = cached.as_ref().and_then(|x| x.rl.get("plan")).filter(|p| p.truthy()).unwrap_or(V::None);
    let plan = tool.plan(key, &sub)?;
    out.set("plan", plan.as_str());
    if let Some(x) = cached.filter(|_| tool.has_usage) {
        let mut r = usage_row(key, plan.as_str())?;
        r.source = "cache";
        r.at = Some(x.at);
        r.rl = x.rl.clone();
        r.outdated_login_plan = tool.outdated_login_plan(key)?;
        let u = usage_entry(&r, time())?;
        for k in ["account", "key", "email", "source", "fetched_epoch", "error_code", "error_detail"] {
            u.pop(k);
        }
        out.set("usage", u);
    }
    Ok(out)
}

/// 用了百分之几（过了重置时间的算 0）
pub fn used(d: &Dict) -> Option<i64> {
    if d.truthy("reset") {
        return Some(0);
    }
    d.get("utilization").and_then(|x| x.as_num()).filter(|p| p.is_finite()).map(|p| (p + 0.5).floor().clamp(0.0, 100.0) as i64)
}

/// 给人看的一句（bash 的 `swarm_pick` 列给用户圈）：登录有问题时只说这个；不然套餐、5 小时和本周用了多少（agy 是各组里用得最多的
/// 那一档），缓存旧了说是多久以前查的
pub fn brief(r: &Dict) -> String {
    if r.truthy("api") {
        return "第三方 API".into();
    }
    match r.str("login").as_deref() {
        Some("logged_in") => {}
        Some("email_mismatch") => return "登录的不是这个邮箱".into(),
        _ => return "没登录".into(),
    }
    let mut parts: Vec<String> = Vec::new();
    if let Some(p) = r.str("plan").filter(|p| !p.is_empty()) {
        parts.push(p.to_string());
    }
    let Some(u) = r.dict("usage") else {
        parts.push("没查过用量".into());
        return parts.join(" · ");
    };
    for (k, name) in [("five_hour", "5h"), ("seven_day", "周")] {
        if let Some(p) = u.dict(k).as_ref().and_then(used) {
            parts.push(format!("{name} {p}%"));
        }
    }
    if let Some(groups) = u.list("quota_groups") {
        for g in groups.items().iter().filter_map(|g| g.as_dict()) {
            let most = g.list("buckets").and_then(|b| {
                b.items().iter().filter_map(|x| x.as_dict()).filter(|x| !x.truthy("disabled")).filter_map(|x| used(&x)).max()
            });
            if let Some(p) = most {
                parts.push(format!("{} {p}%", g.str("name").unwrap_or_default()));
            }
        }
    }
    parts.extend(asked_ago(&u));
    parts.join(" · ")
}

/// 缓存旧了：多久以前查的
pub fn asked_ago(u: &Dict) -> Option<String> {
    let age = u.get("age_seconds").and_then(|a| a.as_int()).filter(|a| u.truthy("stale") && *a > 0)?;
    Some(if age >= 86400 { format!("{} 天前查的", age / 86400) } else { format!("{} 小时前查的", (age / 3600).max(1)) })
}

/// 这个工具的账号表（没有、读不了是空的）
pub fn keys(tool: &Tool) -> Vec<String> {
    let _u = Using::tool(tool);
    ctx().map(|(_, table, _)| table.keys().iter().map(|k| k.to_string()).collect()).unwrap_or_default()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::py::json;

    #[test]
    fn brief_lines() {
        let d = |s: &str| json::loads(s).unwrap().as_dict().unwrap();
        assert_eq!(brief(&d(r#"{"api": true, "login": "api"}"#)), "第三方 API");
        assert_eq!(brief(&d(r#"{"api": false, "login": "logged_out"}"#)), "没登录");
        assert_eq!(brief(&d(r#"{"api": false, "login": "email_mismatch"}"#)), "登录的不是这个邮箱");
        assert_eq!(brief(&d(r#"{"api": false, "login": "logged_in", "plan": "Max 20x"}"#)), "Max 20x · 没查过用量");
        let claude = r#"{"api": false, "login": "logged_in", "plan": "Pro", "usage": {"five_hour": {"utilization": 12.4, "reset": false},
            "seven_day": {"utilization": 99.6, "reset": true}, "stale": true, "age_seconds": 7300}}"#;
        assert_eq!(brief(&d(claude)), "Pro · 5h 12% · 周 0% · 2 小时前查的");
        let agy = r#"{"api": false, "login": "logged_in", "usage": {"five_hour": null, "seven_day": null, "quota_groups": [
            {"name": "Gemini", "buckets": [{"utilization": 30.0}, {"utilization": 80.2}, {"utilization": 99.0, "disabled": true}]},
            {"name": "Claude", "buckets": []}]}}"#;
        assert_eq!(brief(&d(agy)), "Gemini 80%");
    }
}
