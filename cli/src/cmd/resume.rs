//! Claude Code 跨官方账号续接（`-r` / `--resume` / `-c` / `--continue`）的启动前自动脱敏派生副本：
//! - 同官方账号续接：原样透传参数，保留原 `session_id` 与服务端 Prompt Cache；
//! - 跨官方账号续接（目标 `.jsonl` 的 `session-owner.accountUuid` 或 `sessions.jsonl` 记录属于另一账号）：
//!   不改动原 `<old_sid>.jsonl`（保证原账号历史折合金额与缺口补偿不变），流式派生全新 `<new_sid>.jsonl`：
//!   1. 剥离 `session-owner`、`cost-state`、`derived-from`、`api-request`、`api-request-blob`、`api-request-shape`、`api-request-route`；
//!   2. 将 `sessionId` 重写为 `new_sid`，移除 `requestId`、`forkedFrom`、`forkParentSessionId`（消除线上 `cc_prev_req` 与旧 `x-claude-code-session-id` 跨号串联）；
//!   3. 移除历史 `assistant` 行的 `message.usage`（避免 `cost.rs` 将历史回复重复计入新账号，新账号退出时的 `cost-state` 从零计起）；
//!   4. 同步复制关联的 `tasks/<old_sid>` 任务列表目录与会话目录 `<old_sid>/`（子代理转录同样做脱敏，`journal.jsonl` 工作流进度原样保留）。

use crate::cmd::fingerprint::sample::claude_slug;
use crate::core::base::{sh, sh_array, CCA_HOME, RO};
use crate::core::model::{acct_id, cdir, is_api, table_load};
use crate::core::tool::{claude, t, Kind};
use crate::py::obj::V;
use crate::py::rand::uuid4;
use crate::py::{fs, json, path, Fail, R};
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

/// 带一个后续值参数的 Claude Code CLI 选项（扫描 `--` 之前的用户参数时跳过其值，避免把选项值误判为 `-r` / `-c`）
const CLAUDE_VALUE_FLAGS: &[&str] = &[
    "--model",
    "--fallback-model",
    "--system-prompt",
    "--system-prompt-file",
    "--append-system-prompt",
    "--append-system-prompt-file",
    "--permission-mode",
    "--permission-prompt-tool",
    "--settings",
    "--setting-sources",
    "--mcp-config",
    "--plugin-dir",
    "--add-dir",
    "--tools",
    "--allowedTools",
    "--allowed-tools",
    "--disallowedTools",
    "--disallowed-tools",
    "--effort",
    "--max-turns",
    "--max-budget-usd",
    "--json-schema",
    "--input-format",
    "--output-format",
    "--session-id",
    "--agent",
    "--agents",
    "--betas",
    "-n",
    "--name",
];

/// 需要从派生副本中整行剥离的内部归属、账单与请求日志记录类型
const DROP_RECORD_TYPES: &[&str] =
    &["session-owner", "cost-state", "derived-from", "api-request", "api-request-blob", "api-request-shape", "api-request-route"];

/// 超大请求体日志行的字节前缀（无需完整 JSON 解析即可 O(1) 跳过）
const FAST_DROP_PREFIXES: &[&[u8]] = &[
    b"{\"type\":\"api-request-blob\"",
    b"{\"type\":\"api-request\"",
    b"{\"type\":\"api-request-shape\"",
    b"{\"type\":\"api-request-route\"",
    b"{\"type\":\"session-owner\"",
    b"{\"type\":\"cost-state\"",
    b"{\"type\":\"derived-from\"",
];

#[derive(Clone, Debug, PartialEq, Eq)]
enum ResumeTarget {
    Latest { idx: usize },
    Named { idx: usize, span: usize, query: String },
}

#[derive(Clone, Debug)]
struct ParsedResumeArgs {
    target: ResumeTarget,
    /// `--` 之前所有续接/分支相关开关的区间 `(start, len)`，跨号改写时统一清理并在最后一个位置替换为 `--resume <new_sid>`
    remove_spans: Vec<(usize, usize)>,
}

/// `py claude-resume <账号键> -- <用户参数…>`：输出 `USER_ARGS=(…)` 与 `RESUME_NOTE=…` 供 bash `eval`
pub fn cmd_claude_resume(args: &[String]) -> R<()> {
    if args.len() < 2 || args[1] != "--" {
        return Err(Fail::Die("TypeError: cmd_claude_resume 的参数要写成 <账号> -- <用户参数…>".into()));
    }
    let key = args[0].as_str();
    let user_args = &args[2..];
    if *RO || t().kind != Kind::Claude {
        sh_array("USER_ARGS", user_args);
        sh(&[("RESUME_NOTE", "")]);
        return Ok(());
    }
    if let Ok(table) = table_load(t()) {
        if table.has(key) && is_api(&table.at(key)) {
            sh_array("USER_ARGS", user_args);
            sh(&[("RESUME_NOTE", "")]);
            return Ok(());
        }
    }
    let cwd = std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| ".".to_string());
    let (rewritten, note) = prepare_cross_account_resume(key, &cdir(key), &CCA_HOME, &cwd, user_args);
    sh_array("USER_ARGS", &rewritten);
    sh(&[("RESUME_NOTE", note.as_deref().unwrap_or(""))]);
    Ok(())
}

/// 只读检测用户参数是否指向另一官方账号拥有的 Claude Code 会话；若是，返回原目标会话 ID（不写盘、不派生副本）
pub fn detect_cross_account_resume_target(
    key: &str,
    claude_home: &str,
    cca_home: &str,
    cwd: &str,
    user_args: &[String],
) -> Option<String> {
    let parsed = parse_resume_args(user_args)?;
    let projects_root = path::join(claude_home, "projects");
    if !path::isdir(&projects_root) {
        return None;
    }
    let (old_jsonl, old_sid) = resolve_target_transcript(&projects_root, cwd, &parsed.target)?;
    if !is_owned_by_other_account(key, claude_home, cca_home, &old_jsonl, &old_sid) {
        return None;
    }
    Some(old_sid)
}

/// 解析用户参数并在检测到跨官方账号续接时派生脱敏副本，失败或无需改写时安全退回原参数
pub fn prepare_cross_account_resume(
    key: &str,
    claude_home: &str,
    cca_home: &str,
    cwd: &str,
    user_args: &[String],
) -> (Vec<String>, Option<String>) {
    let Some(parsed) = parse_resume_args(user_args) else {
        return (user_args.to_vec(), None);
    };
    let projects_root = path::join(claude_home, "projects");
    if !path::isdir(&projects_root) {
        return (user_args.to_vec(), None);
    }
    let Some((old_jsonl, old_sid)) = resolve_target_transcript(&projects_root, cwd, &parsed.target) else {
        return (user_args.to_vec(), None);
    };
    if !is_owned_by_other_account(key, claude_home, cca_home, &old_jsonl, &old_sid) {
        return (user_args.to_vec(), None);
    }

    let project_dir = path::dirname(&old_jsonl);
    let mut new_sid = uuid4();
    while path::lexists(&path::join(&project_dir, &format!("{new_sid}.jsonl"))) {
        new_sid = uuid4();
    }
    let new_jsonl = path::join(&project_dir, &format!("{new_sid}.jsonl"));
    if sanitize_transcript_file(&old_jsonl, &new_jsonl, &new_sid).is_err() {
        let _ = std::fs::remove_file(&new_jsonl);
        return (user_args.to_vec(), None);
    }

    // 同步会话附属目录（`<project_dir>/<old_sid>/`）与任务列表（`<claude_home>/tasks/<old_sid>/`）
    let old_companion = path::join(&project_dir, &old_sid);
    let new_companion = path::join(&project_dir, &new_sid);
    if is_real_dir(&old_companion) && !path::lexists(&new_companion) {
        let _ = copy_session_companion_dir(&old_companion, &new_companion, &new_sid, false, 0);
    }
    let tasks_root = path::join(claude_home, "tasks");
    let old_tasks = path::join(&tasks_root, &old_sid);
    let new_tasks = path::join(&tasks_root, &new_sid);
    if is_real_dir(&old_tasks) && !path::lexists(&new_tasks) {
        let _ = copy_plain_dir(&old_tasks, &new_tasks, 0);
    }

    let rewritten = rewrite_user_args(user_args, &parsed, &new_sid);
    let note = format!("跨账号续接：对话 {} 复制了一份（{}），原来的不动", short_id(&old_sid), short_id(&new_sid));
    (rewritten, Some(note))
}

fn short_id(s: &str) -> &str {
    let end = s.char_indices().nth(8).map_or(s.len(), |(i, _)| i);
    &s[..end]
}

fn parse_resume_args(user_args: &[String]) -> Option<ParsedResumeArgs> {
    let mut target: Option<ResumeTarget> = None;
    let mut remove_spans: Vec<(usize, usize)> = Vec::new();
    let mut cleared_to_picker = false;
    let mut i = 0;
    while i < user_args.len() {
        let a = user_args[i].as_str();
        if a == "--" {
            break;
        }
        if CLAUDE_VALUE_FLAGS.contains(&a) {
            i += 2;
            continue;
        }
        if let Some(val) = a.strip_prefix("--resume=") {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                target = None;
                cleared_to_picker = true;
            } else {
                target = Some(ResumeTarget::Named { idx: i, span: 1, query: trimmed.to_string() });
                cleared_to_picker = false;
                remove_spans.push((i, 1));
            }
            i += 1;
            continue;
        }
        if a == "--resume" || a == "-r" {
            if let Some(next) = user_args.get(i + 1).filter(|s| !s.is_empty() && !s.starts_with('-')) {
                target = Some(ResumeTarget::Named { idx: i, span: 2, query: next.clone() });
                cleared_to_picker = false;
                remove_spans.push((i, 2));
                i += 2;
            } else {
                // 不带会话参数的 `-r` / `--resume` 会打开交互式选择器，保持原样交由 Claude Code 处理
                target = None;
                cleared_to_picker = true;
                i += 1;
            }
            continue;
        }
        if a == "--continue" || a == "-c" {
            target = Some(ResumeTarget::Latest { idx: i });
            cleared_to_picker = false;
            remove_spans.push((i, 1));
            i += 1;
            continue;
        }
        if a == "--fork-session" {
            remove_spans.push((i, 1));
            i += 1;
            continue;
        }
        i += 1;
    }
    if cleared_to_picker {
        return None;
    }
    target.map(|t| ParsedResumeArgs { target: t, remove_spans })
}

fn rewrite_user_args(user_args: &[String], parsed: &ParsedResumeArgs, new_sid: &str) -> Vec<String> {
    let target_idx = match &parsed.target {
        ResumeTarget::Latest { idx } | ResumeTarget::Named { idx, .. } => *idx,
    };
    let mut out = Vec::with_capacity(user_args.len() + 2);
    let mut i = 0;
    while i < user_args.len() {
        if i == target_idx {
            out.push("--resume".to_string());
            out.push(new_sid.to_string());
            let span = parsed.remove_spans.iter().find(|(s, _)| *s == i).map_or(1, |(_, l)| *l);
            i += span;
            continue;
        }
        if let Some((_, span)) = parsed.remove_spans.iter().find(|(s, _)| *s == i) {
            i += *span;
            continue;
        }
        out.push(user_args[i].clone());
        i += 1;
    }
    out
}

fn cwd_project_dirs(projects_root: &str, cwd: &str) -> Vec<String> {
    let mut dirs = Vec::new();
    let d1 = path::join(projects_root, &claude_slug(cwd));
    if path::isdir(&d1) {
        dirs.push(d1);
    }
    let real = path::realpath(cwd);
    if real != cwd {
        let d2 = path::join(projects_root, &claude_slug(&real));
        if path::isdir(&d2) && !dirs.contains(&d2) {
            dirs.push(d2);
        }
    }
    dirs
}

fn all_other_project_dirs(projects_root: &str, already: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for name in fs::listdir_sorted(projects_root).unwrap_or_default() {
        if name.starts_with('.') {
            continue;
        }
        let d = path::join(projects_root, &name);
        if path::isdir(&d) && !already.contains(&d) {
            out.push(d);
        }
    }
    out
}

fn is_main_transcript_name(name: &str) -> Option<&str> {
    if name.starts_with('.') || name.starts_with("agent-") {
        return None;
    }
    name.strip_suffix(".jsonl").filter(|s| !s.is_empty())
}

fn file_mtime_key(p: &str) -> (i64, i64) {
    match std::fs::metadata(p) {
        Ok(m) => (m.mtime(), m.mtime_nsec()),
        Err(_) => (0, 0),
    }
}

fn has_conversation_turn(jsonl_path: &str) -> bool {
    let Ok(f) = File::open(jsonl_path) else { return false };
    let mut r = BufReader::with_capacity(16 * 1024, f);
    let mut line = Vec::new();
    loop {
        line.clear();
        match r.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return false,
            Ok(_) => {}
        }
        if FAST_DROP_PREFIXES.iter().any(|p| line.starts_with(p)) {
            continue;
        }
        if memchr_subslice(&line, b"\"type\":\"user\"")
            || memchr_subslice(&line, b"\"type\":\"assistant\"")
            || memchr_subslice(&line, b"\"type\": \"user\"")
            || memchr_subslice(&line, b"\"type\": \"assistant\"")
        {
            return true;
        }
    }
}

fn memchr_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn scan_last_title(jsonl_path: &str) -> Option<String> {
    let f = File::open(jsonl_path).ok()?;
    let mut r = BufReader::with_capacity(16 * 1024, f);
    let mut line = Vec::new();
    let mut custom_title: Option<String> = None;
    let mut ai_title: Option<String> = None;
    loop {
        line.clear();
        match r.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if !memchr_subslice(&line, b"title\"") {
            continue;
        }
        let Ok(s) = std::str::from_utf8(&line) else { continue };
        let Some(d) = json::loads(s.trim()).ok().and_then(|v| v.as_dict()) else { continue };
        match d.str("type").as_deref() {
            Some("custom-title") => {
                if let Some(t) = d.str("customTitle").or_else(|| d.str("title")).filter(|x| !x.is_empty()) {
                    custom_title = Some(t.to_string());
                }
            }
            Some("ai-title") => {
                if let Some(t) = d.str("aiTitle").or_else(|| d.str("title")).filter(|x| !x.is_empty()) {
                    ai_title = Some(t.to_string());
                }
            }
            _ => {}
        }
    }
    custom_title.or(ai_title)
}

fn resolve_target_transcript(projects_root: &str, cwd: &str, target: &ResumeTarget) -> Option<(String, String)> {
    let cwd_dirs = cwd_project_dirs(projects_root, cwd);
    match target {
        ResumeTarget::Latest { .. } => {
            let mut best: Option<((i64, i64, String), String, String)> = None;
            for dir in &cwd_dirs {
                for name in fs::listdir_sorted(dir).unwrap_or_default() {
                    let Some(sid) = is_main_transcript_name(&name) else { continue };
                    let p = path::join(dir, &name);
                    if !path::isfile(&p) || !has_conversation_turn(&p) {
                        continue;
                    }
                    let (sec, nsec) = file_mtime_key(&p);
                    let ord = (sec, nsec, sid.to_string());
                    if best.as_ref().is_none_or(|(b, _, _)| ord > *b) {
                        best = Some((ord, p, sid.to_string()));
                    }
                }
            }
            best.map(|(_, p, sid)| (p, sid))
        }
        ResumeTarget::Named { query, .. } => {
            let q = query.trim();
            if q.is_empty() || q.contains('/') || q.contains('\\') {
                return None;
            }
            let other_dirs = all_other_project_dirs(projects_root, &cwd_dirs);

            // 1. 精确 `<query>.jsonl` 匹配（优先当前工作目录项目，其次全局项目目录）
            for dir in cwd_dirs.iter().chain(other_dirs.iter()) {
                let cand = path::join(dir, &format!("{q}.jsonl"));
                if path::isfile(&cand) {
                    return Some((cand, q.to_string()));
                }
            }

            // 2. UUID / 十六进制前缀匹配（长度 >= 4）
            if q.len() >= 4 && q.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
                let q_low = q.to_ascii_lowercase();
                for group in [&cwd_dirs[..], &other_dirs[..]] {
                    let mut best: Option<((i64, i64, String), String, String)> = None;
                    for dir in group {
                        for name in fs::listdir_sorted(dir).unwrap_or_default() {
                            let Some(sid) = is_main_transcript_name(&name) else { continue };
                            if !sid.to_ascii_lowercase().starts_with(&q_low) {
                                continue;
                            }
                            let p = path::join(dir, &name);
                            if !path::isfile(&p) {
                                continue;
                            }
                            let (sec, nsec) = file_mtime_key(&p);
                            let ord = (sec, nsec, sid.to_string());
                            if best.as_ref().is_none_or(|(b, _, _)| ord > *b) {
                                best = Some((ord, p, sid.to_string()));
                            }
                        }
                    }
                    if let Some((_, p, sid)) = best {
                        return Some((p, sid));
                    }
                }
            }

            // 3. 按会话自定义标题（`/rename` 的 `custom-title` 或 `ai-title`）匹配当前工作目录项目
            let mut best_title: Option<((i64, i64, String), String, String)> = None;
            for dir in &cwd_dirs {
                for name in fs::listdir_sorted(dir).unwrap_or_default() {
                    let Some(sid) = is_main_transcript_name(&name) else { continue };
                    let p = path::join(dir, &name);
                    if !path::isfile(&p) {
                        continue;
                    }
                    if scan_last_title(&p).as_deref() == Some(q) {
                        let (sec, nsec) = file_mtime_key(&p);
                        let ord = (sec, nsec, sid.to_string());
                        if best_title.as_ref().is_none_or(|(b, _, _)| ord > *b) {
                            best_title = Some((ord, p, sid.to_string()));
                        }
                    }
                }
            }
            best_title.map(|(_, p, sid)| (p, sid))
        }
    }
}

fn read_account_uuid(claude_json_path: &str) -> Option<String> {
    let doc = fs::load_quiet(claude_json_path)?.as_dict()?;
    let oa = doc.dict("oauthAccount")?;
    let u = oa.str("accountUuid")?.trim().to_ascii_lowercase();
    (!u.is_empty()).then_some(u)
}

fn scan_last_session_owner_uuid(jsonl_path: &str) -> Option<String> {
    let f = File::open(jsonl_path).ok()?;
    let mut r = BufReader::with_capacity(32 * 1024, f);
    let mut line = Vec::new();
    let mut last_uuid: Option<String> = None;
    loop {
        line.clear();
        match r.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if !memchr_subslice(&line, b"\"session-owner\"") {
            continue;
        }
        let Ok(s) = std::str::from_utf8(&line) else { continue };
        let Some(d) = json::loads(s.trim()).ok().and_then(|v| v.as_dict()) else { continue };
        if d.str("type").as_deref() == Some("session-owner") {
            if let Some(u) = d.str("accountUuid").map(|x| x.trim().to_ascii_lowercase()).filter(|x| !x.is_empty()) {
                last_uuid = Some(u);
            }
        }
    }
    last_uuid
}

fn scan_latest_mark_owner(cca_home: &str, sid: &str) -> Option<String> {
    let accts_dir = path::join(cca_home, "accounts");
    if !path::isdir(&accts_dir) {
        return None;
    }
    let mut best: Option<(f64, String)> = None;
    for aid in fs::listdir_sorted(&accts_dir).unwrap_or_default() {
        if aid.starts_with('.') {
            continue;
        }
        let sf = path::join(&path::join(&accts_dir, &aid), "sessions.jsonl");
        let Ok(f) = File::open(&sf) else { continue };
        let mut r = BufReader::new(f);
        let mut line = String::new();
        loop {
            line.clear();
            match r.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            if !line.contains(sid) {
                continue;
            }
            let Some(d) = json::loads(line.trim()).ok().and_then(|v| v.as_dict()) else { continue };
            if d.str("sid").as_deref() == Some(sid) {
                let at = d.get("at").and_then(|v| v.as_num()).unwrap_or(0.0);
                if best.as_ref().is_none_or(|(b_at, _)| at >= *b_at) {
                    best = Some((at, aid.clone()));
                }
            }
        }
    }
    best.map(|(_, aid)| aid)
}

fn other_account_has_uuid(cca_home: &str, target_aid: &str, want_uuid: &str) -> bool {
    let accts_dir = path::join(cca_home, "accounts");
    if !path::isdir(&accts_dir) {
        return false;
    }
    for aid in fs::listdir_sorted(&accts_dir).unwrap_or_default() {
        if aid.starts_with('.') || aid == target_aid {
            continue;
        }
        let cj = path::join_all(&[&accts_dir, &aid, "claude", ".claude.json"]);
        if read_account_uuid(&cj).as_deref() == Some(want_uuid) {
            return true;
        }
    }
    false
}

fn is_owned_by_other_account(key: &str, claude_home: &str, cca_home: &str, old_jsonl: &str, old_sid: &str) -> bool {
    let target_aid = acct_id(key, claude());
    let target_uuid = read_account_uuid(&path::join(claude_home, ".claude.json"));
    let file_owner_uuid = scan_last_session_owner_uuid(old_jsonl);
    let mark_owner_aid = scan_latest_mark_owner(cca_home, old_sid);

    match (&file_owner_uuid, &target_uuid) {
        (Some(fu), Some(tu)) => fu != tu,
        (Some(fu), None) => {
            mark_owner_aid.as_deref().is_some_and(|ma| ma != target_aid) || other_account_has_uuid(cca_home, &target_aid, fu)
        }
        (None, _) => mark_owner_aid.as_deref().is_some_and(|ma| ma != target_aid),
    }
}

fn should_fast_drop_line(trimmed: &[u8]) -> bool {
    for p in FAST_DROP_PREFIXES {
        if trimmed.starts_with(p) {
            let next = trimmed.get(p.len()).copied();
            if matches!(next, Some(b',' | b'}' | b' ' | b'\t')) {
                return true;
            }
        }
    }
    false
}

/// 流式读取 `src` 会话记录并写出脱敏后的 `dst`（原子落盘，不修改原文件）
fn sanitize_transcript_file(src: &str, dst: &str, new_sid: &str) -> io::Result<()> {
    let in_file = File::open(src)?;
    let parent = path::dirname(dst);
    if !parent.is_empty() {
        fs::makedirs(&parent)?;
    }
    let tmp_path = format!("{dst}.tmp-{}", std::process::id());
    let _ = std::fs::remove_file(&tmp_path);
    let out_file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp_path)?;

    let mut reader = BufReader::with_capacity(64 * 1024, in_file);
    let mut writer = BufWriter::with_capacity(64 * 1024, out_file);
    let mut raw = Vec::with_capacity(8 * 1024);
    let fmt = json::Fmt::new().utf8().compact();

    let res: io::Result<()> = (|| {
        loop {
            raw.clear();
            if reader.read_until(b'\n', &mut raw)? == 0 {
                break;
            }
            let trimmed = trim_ascii_bytes(&raw);
            if trimmed.is_empty() || should_fast_drop_line(trimmed) {
                continue;
            }
            let Ok(line_str) = std::str::from_utf8(trimmed) else { continue };
            let Some(d) = json::loads(line_str).ok().and_then(|v| v.as_dict()) else {
                // 末尾可能存在未写完的半行：与 Claude Code / cost.rs 一致直接跳过
                continue;
            };
            if let Some(tp) = d.str("type") {
                if DROP_RECORD_TYPES.contains(&&*tp) {
                    continue;
                }
            }
            if d.has("sessionId") {
                d.set("sessionId", new_sid);
            }
            d.pop("requestId");
            d.pop("forkedFrom");
            d.pop("forkParentSessionId");
            if d.str("type").as_deref() == Some("assistant") {
                if let Some(msg) = d.dict("message") {
                    msg.pop("usage");
                }
            }
            let dumped = json::dumps(&V::Dict(d), fmt);
            writer.write_all(dumped.as_bytes())?;
            writer.write_all(b"\n")?;
        }
        writer.flush()?;
        Ok(())
    })();

    if let Err(e) = res {
        drop(writer);
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }
    drop(writer);
    let _ = fs::chmod(&tmp_path, 0o600);
    if let Err(e) = std::fs::rename(&tmp_path, dst) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }
    Ok(())
}

fn trim_ascii_bytes(mut b: &[u8]) -> &[u8] {
    while let Some((first, rest)) = b.split_first() {
        if first.is_ascii_whitespace() {
            b = rest;
        } else {
            break;
        }
    }
    while let Some((last, rest)) = b.split_last() {
        if last.is_ascii_whitespace() {
            b = rest;
        } else {
            break;
        }
    }
    b
}

fn is_real_dir(p: &str) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| !m.file_type().is_symlink() && m.is_dir())
}

fn copy_session_companion_dir(src_dir: &str, dst_dir: &str, new_sid: &str, in_subagents: bool, depth: usize) -> io::Result<()> {
    if depth > 8 {
        return Ok(());
    }
    fs::makedirs_mode(dst_dir, 0o700)?;
    for name in fs::listdir_sorted(src_dir).unwrap_or_default() {
        if name.starts_with('.') {
            continue;
        }
        let sp = path::join(src_dir, &name);
        let Ok(meta) = std::fs::symlink_metadata(&sp) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        let dp = path::join(dst_dir, &name);
        if meta.is_dir() {
            let sub = in_subagents || name == "subagents";
            copy_session_companion_dir(&sp, &dp, new_sid, sub, depth + 1)?;
        } else if meta.is_file() {
            if in_subagents && name.ends_with(".jsonl") && name != "journal.jsonl" {
                let _ = sanitize_transcript_file(&sp, &dp, new_sid);
            } else {
                copy_file_private(&sp, &dp)?;
            }
        }
    }
    Ok(())
}

fn copy_plain_dir(src_dir: &str, dst_dir: &str, depth: usize) -> io::Result<()> {
    if depth > 8 {
        return Ok(());
    }
    fs::makedirs_mode(dst_dir, 0o700)?;
    for name in fs::listdir_sorted(src_dir).unwrap_or_default() {
        if name.starts_with('.') {
            continue;
        }
        let sp = path::join(src_dir, &name);
        let Ok(meta) = std::fs::symlink_metadata(&sp) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        let dp = path::join(dst_dir, &name);
        if meta.is_dir() {
            copy_plain_dir(&sp, &dp, depth + 1)?;
        } else if meta.is_file() {
            copy_file_private(&sp, &dp)?;
        }
    }
    Ok(())
}

fn copy_file_private(src: &str, dst: &str) -> io::Result<()> {
    let mut r = File::open(src)?;
    let mut w = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(dst)?;
    io::copy(&mut r, &mut w)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static SEQ: AtomicUsize = AtomicUsize::new(1);

    struct TempSandbox {
        root: String,
    }

    impl TempSandbox {
        fn new() -> Self {
            let n = SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = path::join(&std::env::temp_dir().to_string_lossy(), &format!("cca-resume-ut-{}-{n}", std::process::id()));
            let _ = fs::rmtree(&dir);
            fs::makedirs_mode(&dir, 0o700).unwrap();
            Self { root: dir }
        }
    }

    impl Drop for TempSandbox {
        fn drop(&mut self) {
            let _ = fs::rmtree(&self.root);
        }
    }

    fn setup_fixture(sb: &TempSandbox) -> (String, String, String, String, String) {
        let cca_home = path::join(&sb.root, "cca");
        let shared_claude = path::join(&sb.root, "dot_claude");
        let projects = path::join(&shared_claude, "projects");
        let tasks = path::join(&shared_claude, "tasks");
        let work = path::join(&sb.root, "workspace");
        for d in [&cca_home, &projects, &tasks, &work] {
            fs::makedirs_mode(d, 0o700).unwrap();
        }
        let alice_aid = acct_id("alice(alice@example.com)", claude());
        let bob_aid = acct_id("bob(bob@example.com)", claude());
        let alice_cdir = path::join_all(&[&cca_home, "accounts", &alice_aid, "claude"]);
        let bob_cdir = path::join_all(&[&cca_home, "accounts", &bob_aid, "claude"]);
        for (cd, uuid, email) in [
            (&alice_cdir, "11111111-1111-4111-8111-111111111111", "alice@example.com"),
            (&bob_cdir, "22222222-2222-4222-8222-222222222222", "bob@example.com"),
        ] {
            fs::makedirs_mode(cd, 0o700).unwrap();
            std::os::unix::fs::symlink(&projects, path::join(cd, "projects")).unwrap();
            std::os::unix::fs::symlink(&tasks, path::join(cd, "tasks")).unwrap();
            fs::put(
                &path::join(cd, ".claude.json"),
                format!(r#"{{"oauthAccount":{{"accountUuid":"{uuid}","emailAddress":"{email}"}}}}"#).as_bytes(),
                0o600,
            )
            .unwrap();
        }
        (cca_home, shared_claude, alice_cdir, bob_cdir, work)
    }

    #[test]
    fn cross_account_resume_forks_sanitized_transcript_and_preserves_same_account() {
        let sb = TempSandbox::new();
        let (cca_home, shared_claude, alice_cdir, bob_cdir, work) = setup_fixture(&sb);
        let pdir = path::join_all(&[&shared_claude, "projects", &claude_slug(&work)]);
        fs::makedirs_mode(&pdir, 0o700).unwrap();

        let alice_sid = "7e48c8fb-84ff-4650-9c93-d0b9401e7f19";
        let orig_jsonl = path::join(&pdir, &format!("{alice_sid}.jsonl"));
        let sample_lines = [
            format!(
                r#"{{"type":"session-owner","accountUuid":"11111111-1111-4111-8111-111111111111","organizationUuid":"aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa","sessionId":"{alice_sid}"}}"#
            ),
            format!(r#"{{"type":"api-request-route","provider":"firstParty","sessionId":"{alice_sid}"}}"#),
            format!(r#"{{"type":"api-request-blob","sessionId":"{alice_sid}","blob":"huge"}}"#),
            format!(r#"{{"type":"custom-title","customTitle":"fix-auth-bug","sessionId":"{alice_sid}"}}"#),
            format!(
                r#"{{"type":"user","uuid":"u1","parentUuid":null,"sessionId":"{alice_sid}","timestamp":"2026-12-11T01:00:00Z","message":{{"role":"user","content":"hello alice"}}}}"#
            ),
            format!(
                r#"{{"type":"assistant","uuid":"a1","parentUuid":"u1","sessionId":"{alice_sid}","requestId":"req_01AliceSecret","timestamp":"2026-12-11T01:00:02Z","message":{{"id":"msg_01Alice","role":"assistant","model":"claude-sonnet-4-6","content":[{{"type":"thinking","thinking":"hmm","signature":"sig1"}},{{"type":"text","text":"hi"}}],"stop_reason":"end_turn","usage":{{"input_tokens":100,"output_tokens":20}}}}}}"#
            ),
            format!(
                r#"{{"type":"cost-state","sessionId":"{alice_sid}","startTime":1765414800000,"modelUsage":{{"claude-sonnet-4-6":{{"inputTokens":100,"outputTokens":20}}}}}}"#
            ),
        ];
        let orig_raw = format!("{}\n", sample_lines.join("\n"));
        fs::put(&orig_jsonl, orig_raw.as_bytes(), 0o600).unwrap();

        // 准备任务列表与会话子目录（含 workflow journal.jsonl 与子代理记录）
        let old_task_dir = path::join_all(&[&shared_claude, "tasks", alice_sid]);
        fs::makedirs_mode(&old_task_dir, 0o700).unwrap();
        fs::put(&path::join(&old_task_dir, "1.json"), br#"{"title":"ship fix"}"#, 0o600).unwrap();

        let wf_dir = path::join_all(&[&pdir, alice_sid, "subagents", "workflows", "run1"]);
        fs::makedirs_mode(&wf_dir, 0o700).unwrap();
        fs::put(&path::join(&wf_dir, "journal.jsonl"), b"{\"step\":1}\n", 0o600).unwrap();
        fs::put(
            &path::join(&wf_dir, "agent-1.jsonl"),
            format!(
                r#"{{"type":"session-owner","accountUuid":"11111111-1111-4111-8111-111111111111","sessionId":"{alice_sid}"}}
{{"type":"assistant","sessionId":"{alice_sid}","requestId":"req_sub1","message":{{"id":"msg_s1","role":"assistant","content":[],"usage":{{"input_tokens":9,"output_tokens":3}}}}}}
"#
            )
            .as_bytes(),
            0o600,
        )
        .unwrap();

        // 1. 同账号（alice）运行 `-r` 或 `-c`：完全保持原样，不派生新文件
        let args_same = vec!["-r".into(), alice_sid.into(), "--model".into(), "opus".into()];
        let (out_same, note_same) =
            prepare_cross_account_resume("alice(alice@example.com)", &alice_cdir, &cca_home, &work, &args_same);
        assert_eq!(out_same, args_same);
        assert!(note_same.is_none());

        // 2. 跨账号（bob）按前缀 `-r 7e48c8fb`（并带 `--fork-session` 和 `--` 后的提示词）续接：自动脱敏派生新副本
        let args_cross = vec![
            "--model".into(),
            "opus".into(),
            "-r".into(),
            "7e48c8fb".into(),
            "--fork-session".into(),
            "--".into(),
            "-c literal prompt".into(),
        ];
        let (out_cross, note_cross) =
            prepare_cross_account_resume("bob(bob@example.com)", &bob_cdir, &cca_home, &work, &args_cross);
        assert!(note_cross.is_some());
        assert_eq!(out_cross.len(), 6);
        assert_eq!(out_cross[0..3], ["--model", "opus", "--resume"]);
        let new_sid = &out_cross[3];
        assert_ne!(new_sid, alice_sid);
        assert_eq!(out_cross[4..6], ["--", "-c literal prompt"]);

        // 原文件一字未改
        assert_eq!(fs::read_text(&orig_jsonl).unwrap(), orig_raw);

        // 新文件已剥离 session-owner / cost-state / api-request* / requestId / usage，保留对话与 thinking 签名
        let new_jsonl = path::join(&pdir, &format!("{new_sid}.jsonl"));
        let forked_text = fs::read_text(&new_jsonl).unwrap();
        assert!(!forked_text.contains("session-owner"));
        assert!(!forked_text.contains("11111111-1111-4111-8111-111111111111"));
        assert!(!forked_text.contains("req_01AliceSecret"));
        assert!(!forked_text.contains("cost-state"));
        assert!(!forked_text.contains("api-request"));
        assert!(!forked_text.contains("\"usage\""));
        assert!(!forked_text.contains(alice_sid));
        assert!(forked_text.contains("hello alice") && forked_text.contains("sig1") && forked_text.contains("fix-auth-bug"));

        // 任务列表与 workflow journal 均已同步到 new_sid，子代理转录同样脱敏
        assert_eq!(
            fs::read_text(&path::join_all(&[&shared_claude, "tasks", new_sid, "1.json"])).unwrap(),
            r#"{"title":"ship fix"}"#
        );
        let new_wf = path::join_all(&[&pdir, new_sid, "subagents", "workflows", "run1"]);
        assert_eq!(fs::read_text(&path::join(&new_wf, "journal.jsonl")).unwrap(), "{\"step\":1}\n");
        let sub_sanitized = fs::read_text(&path::join(&new_wf, "agent-1.jsonl")).unwrap();
        assert!(!sub_sanitized.contains("req_sub1") && !sub_sanitized.contains("\"usage\""));

        // 3. 跨账号 `-c`（最新会话）与按标题 `--resume=fix-auth-bug`：同样准确识别并派生；已脱敏的新副本不会重复派生
        std::thread::sleep(std::time::Duration::from_millis(5));
        crate::py::fs::utime_now(&orig_jsonl).unwrap();
        let (out_cont, note_cont) =
            prepare_cross_account_resume("bob(bob@example.com)", &bob_cdir, &cca_home, &work, &["-c".into()]);
        assert!(note_cont.is_some());
        assert_eq!(out_cont[0], "--resume");
        assert_ne!(out_cont[1], alice_sid);

        // 紧接着按标题续接：最新一份已是刚脱敏过的副本（不含旧账号 session-owner），直接复用不再二次派生
        let (out_already_clean, note_already_clean) =
            prepare_cross_account_resume("bob(bob@example.com)", &bob_cdir, &cca_home, &work, &["--resume=fix-auth-bug".into()]);
        assert!(note_already_clean.is_none());
        assert_eq!(out_already_clean, ["--resume=fix-auth-bug"]);

        // 当原账号会话再次成为该标题下的最新文件时，按标题续接自动派生新副本
        std::thread::sleep(std::time::Duration::from_millis(5));
        crate::py::fs::utime_now(&orig_jsonl).unwrap();
        let (out_title, note_title) =
            prepare_cross_account_resume("bob(bob@example.com)", &bob_cdir, &cca_home, &work, &["--resume=fix-auth-bug".into()]);
        assert!(note_title.is_some());
        assert_eq!(out_title[0], "--resume");
        assert_ne!(out_title[1], alice_sid);

        // 4. 不带会话参数的裸 `-r`（打开交互选择器）或 `--system-prompt -c`（选项值）：绝不误改写
        let bare_r = vec!["-r".into(), "--model".into(), "sonnet".into()];
        assert_eq!(prepare_cross_account_resume("bob(bob@example.com)", &bob_cdir, &cca_home, &work, &bare_r).0, bare_r);
        let val_flag = vec!["--system-prompt".into(), "-c".into()];
        assert_eq!(prepare_cross_account_resume("bob(bob@example.com)", &bob_cdir, &cca_home, &work, &val_flag).0, val_flag);
    }

    #[test]
    fn marks_fallback_detects_cross_account_when_transcript_lacks_session_owner() {
        let sb = TempSandbox::new();
        let (cca_home, shared_claude, alice_cdir, bob_cdir, work) = setup_fixture(&sb);
        let pdir = path::join_all(&[&shared_claude, "projects", &claude_slug(&work)]);
        fs::makedirs_mode(&pdir, 0o700).unwrap();

        let legacy_sid = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
        let legacy_jsonl = path::join(&pdir, &format!("{legacy_sid}.jsonl"));
        fs::put(
            &legacy_jsonl,
            format!(r#"{{"type":"user","sessionId":"{legacy_sid}","message":{{"role":"user","content":"legacy turn"}}}}"#)
                .as_bytes(),
            0o600,
        )
        .unwrap();

        // 在 alice 的 sessions.jsonl 登记 Marks
        let alice_aid = acct_id("alice(alice@example.com)", claude());
        fs::put(
            &path::join_all(&[&cca_home, "accounts", &alice_aid, "sessions.jsonl"]),
            format!(r#"{{"sid":"{legacy_sid}","at":1765414800.0,"source":"startup"}}"#).as_bytes(),
            0o600,
        )
        .unwrap();

        let args = vec!["--resume".into(), legacy_sid.into()];
        // alice 自己续接：保留原 ID
        assert_eq!(prepare_cross_account_resume("alice(alice@example.com)", &alice_cdir, &cca_home, &work, &args).0, args);
        // bob 续接：经 Marks 识别出属于 alice，自动派生新会话 ID
        let (bob_out, bob_note) = prepare_cross_account_resume("bob(bob@example.com)", &bob_cdir, &cca_home, &work, &args);
        assert!(bob_note.is_some());
        assert_eq!(bob_out[0], "--resume");
        assert_ne!(bob_out[1], legacy_sid);
    }
}
