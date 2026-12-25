//! 从三种工具的**结构化系统/API/OAuth 错误**中识别疑似封禁（绝不扫描用户提示词或模型普通回复正文，杜绝误报）：
//! - **Claude Code**：读取当前账号最新会话记录 `.jsonl` 尾部中的合成 API 错误行（`isApiErrorMessage == true` 或顶层 `type == "error"`），
//!   匹配 `OAuthAccountOnHoldError`、`OAuth account is on hold`、`account_suspended`、`account_disabled`、`organization_disabled`；
//! - **Codex**：读取最新 `rollout-*.jsonl` 中的结构化 `error` / `task_complete.error` 及 `usage.json` 错误字段，
//!   匹配 `account_deactivated`、`account_suspended`、`user_deactivated`、`account_terminated`；
//! - **Antigravity**：读取 `usage.json` 的结构化 `error_detail` 及账号专属 agy 日志中的 OAuth/RPC 拒绝行，
//!   匹配 `ACCOUNT_DISABLED`、`USER_DISABLED`、`account has been disabled`、`PERMISSION_DENIED: Account suspended`。

use crate::core::model::{adir, cdir};
use crate::core::tool::{Kind, Tool};
use crate::py::fs::load_quiet;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::shutil::listdir;
use std::io::{Read, Seek, SeekFrom};

const TAIL_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BanSignal {
    pub code: &'static str,
    pub detail: String,
}

/// 在会话退出或查完用量后调用：只读检查最近 10 分钟内产生的结构化错误文件，命中返回 `Some(BanSignal)`
pub fn detect_recent_ban_signal(tool: &Tool, key: &str, now: f64) -> Option<BanSignal> {
    // 1. 先查 `usage.json` 里刚记下的结构化错误（不碰正常额度）
    let usage_path = path::join(&adir(key), "usage.json");
    if let Some(u) = load_quiet(&usage_path).and_then(|v| v.as_dict()) {
        let recent =
            u.get("fetched_epoch").or_else(|| u.get("checked_at")).and_then(|t| t.as_num()).is_some_and(|t| now - t < 900.0);
        if recent {
            for field in ["error", "error_detail", "message"] {
                if let Some(msg) = u.str(field) {
                    if let Some(sig) = match_ban_phrase(tool.kind, &msg) {
                        return Some(sig);
                    }
                }
            }
        }
    }

    // 2. 按工具检查最新会话的结构化错误记录
    match tool.kind {
        Kind::Claude => scan_claude_projects(&cdir(key), now),
        Kind::Codex => scan_codex_sessions(&cdir(key), now),
        Kind::Agy => scan_agy_logs(&cdir(key), now),
    }
}

pub fn match_ban_phrase(kind: Kind, raw: &str) -> Option<BanSignal> {
    let low = raw.to_ascii_lowercase();
    let patterns: &[(&str, &'static str, &str)] = match kind {
        Kind::Claude => &[
            ("oauthaccountonholderror", "account_on_hold", "检测到 OAuthAccountOnHoldError（账号处于风控冻结状态）"),
            ("oauth account is on hold", "account_on_hold", "检测到 OAuth account is on hold（账号已被官方暂停）"),
            ("account_suspended", "account_suspended", "检测到 API 错误码 account_suspended"),
            ("account_disabled", "account_disabled", "检测到 API 错误码 account_disabled"),
            ("organization_disabled", "org_disabled", "检测到 organization_disabled（所属组织已被停用）"),
            ("your account has been disabled", "account_disabled", "检测到官方返回账号已停用"),
            ("your account has been suspended", "account_suspended", "检测到官方返回账号已封禁"),
        ],
        Kind::Codex => &[
            ("account_deactivated", "account_deactivated", "检测到 OpenAI 错误码 account_deactivated（账号已停用）"),
            ("user_deactivated", "user_deactivated", "检测到 OpenAI 错误码 user_deactivated"),
            ("account_suspended", "account_suspended", "检测到 OpenAI 错误码 account_suspended"),
            ("your openai account has been deactivated", "account_deactivated", "检测到 OpenAI 返回账号已停用"),
            ("access_terminated", "access_terminated", "检测到 OpenAI 返回访问权限已终止"),
        ],
        Kind::Agy => &[
            ("account_disabled", "account_disabled", "检测到 Google 返回 ACCOUNT_DISABLED"),
            ("user_disabled", "user_disabled", "检测到 Google 返回 USER_DISABLED"),
            ("account has been disabled", "account_disabled", "检测到 Google 账号已停用"),
            ("account has been suspended", "account_suspended", "检测到 Google 账号已暂停"),
        ],
    };
    for (needle, code, summary) in patterns {
        if low.contains(needle) {
            return Some(BanSignal { code, detail: (*summary).to_string() });
        }
    }
    None
}

fn read_tail_lines(file_path: &str) -> Vec<String> {
    let Ok(mut f) = std::fs::File::open(file_path) else { return Vec::new() };
    let Ok(meta) = f.metadata() else { return Vec::new() };
    if meta.len() > TAIL_BYTES {
        let _ = f.seek(SeekFrom::End(-(TAIL_BYTES as i64)));
    }
    let mut buf = Vec::new();
    if f.read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    String::from_utf8_lossy(&buf).lines().map(|s| s.to_string()).collect()
}

fn newest_file_in(dir: &str, suffix: &str, since: f64) -> Option<String> {
    let entries = listdir(dir).ok()?;
    let mut best: Option<(f64, String)> = None;
    for name in entries {
        if !name.ends_with(suffix) {
            continue;
        }
        let full = path::join(dir, &name);
        let Ok(meta) = std::fs::metadata(&full) else { continue };
        if !meta.is_file() {
            continue;
        }
        let mtime =
            meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64());
        if mtime >= since && best.as_ref().is_none_or(|(b, _)| mtime > *b) {
            best = Some((mtime, full));
        }
    }
    best.map(|(_, p)| p)
}

fn scan_claude_projects(cd: &str, now: f64) -> Option<BanSignal> {
    let proj_root = path::join(cd, "projects");
    let subdirs = listdir(&proj_root).ok()?;
    let since = now - 600.0;
    let mut best_jsonl: Option<(f64, String)> = None;
    for sub in subdirs {
        let pdir = path::join(&proj_root, &sub);
        if let Some(f) = newest_file_in(&pdir, ".jsonl", since) {
            let mtime = std::fs::metadata(&f)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0.0, |d| d.as_secs_f64());
            if best_jsonl.as_ref().is_none_or(|(b, _)| mtime > *b) {
                best_jsonl = Some((mtime, f));
            }
        }
    }
    let (_, target) = best_jsonl?;
    for line in read_tail_lines(&target).into_iter().rev() {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        let Ok(V::Dict(d)) = json::loads(trimmed) else { continue };
        if let Some(sig) = inspect_claude_json_line(&d) {
            return Some(sig);
        }
    }
    None
}

/// 严格校验 Claude Code `.jsonl` 中的结构化 API 错误行：
/// 只认 `isApiErrorMessage == true`（且 `model == "<synthetic>"` 或带 `error` 字段）或 `type == "api_error"` / `subtype == "api_error"`，
/// 用户输入（`type == "user"`）与正常模型回复（`isApiErrorMessage != true`）一律跳过！
pub fn inspect_claude_json_line(d: &Dict) -> Option<BanSignal> {
    let rec_type = d.str("type").map(|s| s.to_string()).unwrap_or_default();
    if rec_type == "user" {
        return None;
    }
    let is_api_err = matches!(d.get("isApiErrorMessage"), Some(V::Bool(true)));
    let is_sys_err = rec_type == "error"
        || rec_type == "api_error"
        || (rec_type == "system" && d.str("subtype").is_some_and(|s| s.contains("error") || s.contains("failure")));
    if !is_api_err && !is_sys_err {
        return None;
    }
    if let Some(err_code) = d.str("error") {
        if let Some(sig) = match_ban_phrase(Kind::Claude, &err_code) {
            return Some(sig);
        }
    }
    if let Some(msg) = d.dict("message").and_then(|m| m.list("content")) {
        for block in msg.items() {
            if let Some(bd) = block.as_dict() {
                if let Some(t) = bd.str("text") {
                    if let Some(sig) = match_ban_phrase(Kind::Claude, &t) {
                        return Some(sig);
                    }
                }
            }
        }
    }
    if let Some(t) = d.str("message") {
        if let Some(sig) = match_ban_phrase(Kind::Claude, &t) {
            return Some(sig);
        }
    }
    None
}

fn scan_codex_sessions(cd: &str, now: f64) -> Option<BanSignal> {
    let sess_root = path::join(cd, "sessions");
    if !path::isdir(&sess_root) {
        return None;
    }
    let since = now - 600.0;
    let mut latest: Option<(f64, String)> = None;
    // sessions/YYYY/MM/DD/rollout-*.jsonl
    for y in listdir(&sess_root).unwrap_or_default() {
        let yp = path::join(&sess_root, &y);
        for m in listdir(&yp).unwrap_or_default() {
            let mp = path::join(&yp, &m);
            for day in listdir(&mp).unwrap_or_default() {
                let dp = path::join(&mp, &day);
                if let Some(f) = newest_file_in(&dp, ".jsonl", since) {
                    let mt = std::fs::metadata(&f)
                        .ok()
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0.0, |d| d.as_secs_f64());
                    if latest.as_ref().is_none_or(|(b, _)| mt > *b) {
                        latest = Some((mt, f));
                    }
                }
            }
        }
    }
    let (_, target) = latest?;
    for line in read_tail_lines(&target).into_iter().rev() {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        let Ok(V::Dict(d)) = json::loads(trimmed) else { continue };
        if let Some(sig) = inspect_codex_json_line(&d) {
            return Some(sig);
        }
    }
    None
}

pub fn inspect_codex_json_line(d: &Dict) -> Option<BanSignal> {
    let payload = d.dict("payload").unwrap_or_else(|| d.clone());
    let kind = payload.str("type").or_else(|| d.str("type")).map(|s| s.to_string()).unwrap_or_default();
    if !matches!(kind.as_str(), "error" | "task_complete" | "turn_aborted" | "stream_error") {
        return None;
    }
    if let Some(err_obj) = payload.dict("error") {
        for f in ["code", "codex_error_info", "message", "type"] {
            if let Some(s) = err_obj.str(f) {
                if let Some(sig) = match_ban_phrase(Kind::Codex, &s) {
                    return Some(sig);
                }
            }
        }
    }
    if let Some(s) = payload.str("error").or_else(|| payload.str("message")) {
        if kind == "error" || kind == "stream_error" {
            if let Some(sig) = match_ban_phrase(Kind::Codex, &s) {
                return Some(sig);
            }
        }
    }
    None
}

fn scan_agy_logs(cd: &str, now: f64) -> Option<BanSignal> {
    let log_dir = path::join_all(&[cd, "antigravity-cli", "log"]);
    let target = newest_file_in(&log_dir, ".log", now - 600.0)?;
    for line in read_tail_lines(&target).into_iter().rev() {
        // 只检查结构化认证/状态错误日志行，不扫普通文本
        if !(line.contains("authentication failed")
            || line.contains("RPC error")
            || line.contains("status=")
            || line.contains("Error:"))
        {
            continue;
        }
        if let Some(sig) = match_ban_phrase(Kind::Agy, &line) {
            return Some(sig);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_detector_ignores_normal_chat_mentioning_on_hold() {
        let user_line = json::loads(
            r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"What is OAuthAccountOnHoldError?"}]}}"#,
        )
        .unwrap()
        .as_dict()
        .unwrap();
        assert_eq!(inspect_claude_json_line(&user_line), None);

        let assistant_prose = json::loads(
            r#"{"type":"assistant","isApiErrorMessage":false,"message":{"content":[{"type":"text","text":"OAuthAccountOnHoldError means account_suspended"}]}}"#,
        )
        .unwrap()
        .as_dict()
        .unwrap();
        assert_eq!(inspect_claude_json_line(&assistant_prose), None);

        let real_api_err = json::loads(
            r#"{"type":"assistant","isApiErrorMessage":true,"model":"<synthetic>","error":"OAuthAccountOnHoldError","message":{"content":[{"type":"text","text":"OAuth account is on hold"}]}}"#,
        )
        .unwrap()
        .as_dict()
        .unwrap();
        assert_eq!(inspect_claude_json_line(&real_api_err).unwrap().code, "account_on_hold");
    }

    #[test]
    fn codex_detector_matches_structured_deactivated_only() {
        let normal =
            json::loads(r#"{"type":"event_msg","payload":{"type":"agent_message","message":"account_deactivated in docs"}}"#)
                .unwrap()
                .as_dict()
                .unwrap();
        assert_eq!(inspect_codex_json_line(&normal), None);

        let banned = json::loads(
            r#"{"type":"event_msg","payload":{"type":"task_complete","error":{"codex_error_info":"account_deactivated","message":"Your OpenAI account has been deactivated"}}}"#,
        )
        .unwrap()
        .as_dict()
        .unwrap();
        assert_eq!(inspect_codex_json_line(&banned).unwrap().code, "account_deactivated");
    }
}
