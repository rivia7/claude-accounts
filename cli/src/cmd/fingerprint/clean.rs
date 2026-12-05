//! 检测的会话不留在本地（docs/dev/fingerprint.md「检测完清理」）。每道题问完、读到回复以后，删掉工具为那个会话记下的东西（不然它们
//! 会出现在工具自己的续接列表和 cca 的「会话用量」里）：
//! - Claude Code：会话记录（共享的 projects 里的 \`<会话>.jsonl\` 和同名目录）、history.jsonl 里这个会话的那一句；
//! - Codex：会话记录（共享的 sessions 里）、session_index.jsonl 里那一行，CODEX_SQLITE_HOME（cca 设成 ~/.codex）几个库里这个会话的行
//!   （threads 的 id、各表的 thread_id：会话的内容、日志也在库里）；
//! - Antigravity：会话库、brain、批注、cache/last_conversations.json 里指向它的那一项（都是共享的），账号目录的摘要库里那一行。
//!
//! 删掉的记进 PURGED（\`工具:会话 id\`，留 PURGED_KEEP）：统计折合金额时不算这些会话，「会话用量」里有了的（删之前就统计到的）也去掉
//! （cost.rs 的 \`cost_files\`、\`codex_line\`，cost/agy.rs、cost/sessions.rs 的 \`prune\`）。\`sweep\` 补删以前留下的（3.9.17 检测完不删）：
//! 工作目录下的 Claude Code、Codex 会话，各 agy 账号摘要库里工作目录的对话；有检测在跑时不扫（它们的会话还要读）。
//! 改的都是共享的文件：jsonl 去掉几行时读完先写旁边的临时文件，文件这期间没变才换上（\`drop_lines\`）；库经系统的 sqlite3（没装的不改库）。

use super::sample::{claude_slug, work_dir};
use crate::core::base::CCA_HOME;
use crate::core::tool::{agy, claude, codex};
use crate::dict;
use crate::py::fs;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::proc::{Cmd as Proc, Out};
use crate::py::time::time;
use std::collections::HashSet;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;

/// ~/.cca/fingerprint 里：删掉的检测会话 {"v": 1, "keys": {"工具:会话 id": 删掉的时间}}
pub const PURGED: &str = "purged.json";
/// 留多久（「会话用量」只留最后一条回复在 90 天以内的会话）
const PURGED_KEEP: f64 = 90.0 * 86400.0;
/// ~/.cca/fingerprint 里：上次补删的时间。没补删过时 Codex 的会话记录从 SWEEP_SINCE 那天看起（3.9.17 发布的前一天），补删过的只看近 3 天
const SWEPT: &str = "swept";
const SWEEP_SINCE: (i32, i32, i32) = (2026, 12, 4);
/// 检测时拿着它的共享锁（每个 fp-sample），sweep 要独占：拿不到就是有检测在跑，这次不扫。别起成 run. 开头的名字：那是 bash 每次检测的
/// 临时目录（run.XXXXXX，回归照 run.* 查它们删干净了）
const RUN_LOCK: &str = "sample.lock";

fn fp_dir() -> String {
    path::join(&CCA_HOME, "fingerprint")
}

fn flock(f: &std::fs::File, op: libc::c_int) -> bool {
    // SAFETY: f 开着，fd 有效
    unsafe { libc::flock(f.as_raw_fd(), op) == 0 }
}

/// 检测时拿着的锁：exclusive 是 sweep 的（拿不到不等，是 None），不然是检测的（共享，等正在扫的扫完）
pub fn run_lock(exclusive: bool) -> Option<std::fs::File> {
    fs::makedirs(&fp_dir()).ok()?;
    let f = std::fs::OpenOptions::new().append(true).create(true).open(path::join(&fp_dir(), RUN_LOCK)).ok()?;
    let ok = if exclusive { flock(&f, libc::LOCK_EX | libc::LOCK_NB) } else { flock(&f, libc::LOCK_SH) };
    ok.then_some(f)
}

/// 会话 id、对话 id：只认 uuid 的样子（拼进 SQL、路径前先看一眼）
pub fn uuid_like(s: &str) -> bool {
    s.len() == 36 && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// 检测的工作目录的两种写法：原样的、真实路径（macOS 上 /var 是 /private/var 的链接；工具记下的是真实路径）。照 CCA_HOME 的真实路径
/// 算（它总在；工作目录还没建时也算得对），一个进程算一次
pub fn work_names() -> &'static [String] {
    static NAMES: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
        let w = work_dir();
        let real = path::join_all(&[&path::realpath(&CCA_HOME), "fingerprint", "work"]);
        if real == w {
            vec![w]
        } else {
            vec![w, real]
        }
    });
    &NAMES
}

/// 共享的 projects 下面检测的会话所在的目录名（Claude Code 照工作目录起的名字）：统计折合金额时不读（cost.rs 的 cost_files）
pub fn claude_work_dirs() -> Vec<String> {
    work_names().iter().map(|w| claude_slug(w)).collect()
}

/// 统计折合金额时看到的会话的工作目录是不是检测的（Codex 的 session_meta、「会话用量」里记下的工作目录）
pub fn is_work(cwd: &str) -> bool {
    work_names().iter().any(|w| w == cwd)
}

// --- 删掉的会话 ----------------------------------------------------------------------------------------------------------

/// 记下删掉的会话（PURGED，拿着 purged.lock 读改写；过了 PURGED_KEEP 的顺手去掉）。写不了就算了
pub fn note(keys: &[String]) {
    if keys.is_empty() || fs::makedirs(&fp_dir()).is_err() {
        return;
    }
    let Ok(lock) = std::fs::OpenOptions::new().append(true).create(true).open(path::join(&fp_dir(), "purged.lock")) else {
        return;
    };
    if !flock(&lock, libc::LOCK_EX) {
        return;
    }
    let file = path::join(&fp_dir(), PURGED);
    let j = fs::load_quiet(&file)
        .and_then(|v| v.as_dict())
        .filter(|j| j.dict("keys").is_some())
        .unwrap_or_else(|| dict! { "v" => 1, "keys" => Dict::new() });
    let k = j.dict("keys").expect("刚看过");
    let now = time();
    for (key, at) in k.items() {
        if at.as_num().is_none_or(|a| now - a > PURGED_KEEP) {
            k.pop(&key);
        }
    }
    for key in keys {
        k.set(key.as_str(), now);
    }
    let _ = fs::save_json(&file, &V::Dict(j), Some(0o600), false);
}

/// 统计折合金额时不算的会话（PURGED 里的 \`工具:会话 id\`）。只读
pub fn purged() -> HashSet<String> {
    fs::load_quiet(&path::join(&fp_dir(), PURGED))
        .and_then(|v| v.as_dict())
        .and_then(|j| j.dict("keys"))
        .map(|k| k.keys().iter().map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

// --- 改共享的文件 --------------------------------------------------------------------------------------------------------

/// 去掉一个 jsonl 文件里 drop 为真的那几行（含 needle 的才解析；别的行、坏的行原样留着）。读完写进旁边的临时文件，文件这期间没变
/// （大小、修改时间）才换上去，变了（工具正往里写）重来，最多三次。账号目录里链接着的（history.jsonl、session_index.jsonl 链到共享的
/// 那一份）改它指向的文件，链接不动
pub fn drop_lines(file: &str, needle: &str, drop: &dyn Fn(&Dict) -> bool) {
    let real = path::realpath(file);
    for _ in 0..3 {
        let Ok(m1) = std::fs::metadata(&real) else { return };
        let Ok(text) = std::fs::read(&real) else { return };
        let mut kept = Vec::with_capacity(text.len());
        let mut dropped = false;
        for line in text.split_inclusive(|b| *b == b'\n') {
            let hit = std::str::from_utf8(line)
                .ok()
                .filter(|s| s.contains(needle))
                .and_then(|s| json::loads(s.trim_end()).ok())
                .and_then(|v| v.as_dict())
                .is_some_and(|d| drop(&d));
            if hit {
                dropped = true;
            } else {
                kept.extend_from_slice(line);
            }
        }
        if !dropped {
            return;
        }
        let tmp = format!("{real}.cca-{}.tmp", std::process::id());
        if fs::put(&tmp, &kept, m1.permissions().mode() & 0o7777).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return;
        }
        let same = std::fs::metadata(&real).is_ok_and(|m2| m2.len() == m1.len() && m2.modified().ok() == m1.modified().ok());
        if same && std::fs::rename(&tmp, &real).is_ok() {
            return;
        }
        let _ = std::fs::remove_file(&tmp);
    }
}

/// 系统的 sqlite3 跑一段（有别的进程在写时等它最多 5 秒）；起不来、出错是 None
fn sqlite(db: &str, script: &str) -> Option<String> {
    sqlite_run(db, script, true)
}

/// bail：出错就停（查询用）；不然一句错了接着跑下一句（删的时候：一张表删不了，别的照删）
fn sqlite_run(db: &str, script: &str, bail: bool) -> Option<String> {
    if !path::isfile(db) || !crate::cmd::cost::agy::have_sqlite3() {
        return None;
    }
    let mut argv = vec!["sqlite3", "-batch"];
    if bail {
        argv.push("-bail");
    }
    argv.push(db);
    let done = Proc::new(argv)
        .input(format!(".timeout 5000\n{script}").into_bytes())
        .stdout(Out::Capture)
        .stderr(Out::Null)
        .timeout(30.0)
        .run()
        .ok()?;
    (done.rc == 0).then(|| done.out())
}

/// 库里有 col 这一列的表
fn tables_with(db: &str, col: &str) -> Vec<String> {
    let q = format!(
        "SELECT m.name FROM sqlite_master m JOIN pragma_table_info(m.name) p WHERE m.type = 'table' AND p.name = '{col}';\n"
    );
    sqlite(db, &q)
        .map(|o| o.lines().map(str::to_string).filter(|n| !n.is_empty() && !n.contains('"')).collect())
        .unwrap_or_default()
}

/// 删掉库里这些会话的行：有 col 这一列的表里 col 是其中之一的（ids 都是 uuid 的样子），extra 是 (表, 列) 另外要删的
fn forget_rows(db: &str, col: &str, ids: &[&str], extra: &[(&str, &str)]) {
    if ids.is_empty() || !path::isfile(db) {
        return;
    }
    let list = ids.iter().filter(|i| uuid_like(i)).map(|i| format!("'{i}'")).collect::<Vec<_>>().join(", ");
    if list.is_empty() {
        return;
    }
    let mut targets: Vec<(String, String)> = tables_with(db, col).into_iter().map(|t| (t, col.to_string())).collect();
    for (t, c) in extra {
        if tables_with(db, c).iter().any(|x| x == t) {
            targets.push((t.to_string(), c.to_string()));
        }
    }
    if targets.is_empty() {
        return;
    }
    // 一句一句删（不包在一个事务里）：像 agy 的全文索引那样这一份 sqlite3 删不了的表，别的照删
    let script: String = targets.iter().map(|(t, c)| format!("DELETE FROM \"{t}\" WHERE \"{c}\" IN ({list});\n")).collect();
    sqlite_run(db, &script, false);
}

/// 目录里名字是 \`前缀数字.sqlite\` 的库（Codex 的 state_5.sqlite、thread_history_1.sqlite……）
fn codex_dbs(dir: &str) -> Vec<String> {
    const KINDS: &[&str] = &["state_", "thread_history_", "goals_", "queue_", "logs_", "memories_"];
    fs::listdir_sorted(dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|n| {
            KINDS.iter().any(|k| {
                n.strip_prefix(k)
                    .and_then(|r| r.strip_suffix(".sqlite"))
                    .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
            })
        })
        .map(|n| path::join(dir, &n))
        .collect()
}

// --- 一个会话 ------------------------------------------------------------------------------------------------------------

/// Claude Code 的一个会话：home 是账号的配置目录（projects、history.jsonl 都链到共享的那一份），found 是找到的会话记录
pub fn claude_session(home: &str, sid: &str, found: Option<&str>) {
    if !uuid_like(sid) {
        return;
    }
    let mut files: Vec<String> = found.map(str::to_string).into_iter().collect();
    for w in work_names() {
        files.push(path::join_all(&[home, "projects", &claude_slug(w), &format!("{sid}.jsonl")]));
    }
    for f in &files {
        let _ = std::fs::remove_file(f);
        if let Some(dir) = f.strip_suffix(".jsonl") {
            let _ = fs::rmtree(dir); // 同名目录：子代理、大段的工具输出
        }
    }
    drop_lines(&path::join(home, "history.jsonl"), sid, &|d| d.str("sessionId").as_deref() == Some(sid));
    note(&[format!("claude:{sid}")]);
}

/// Codex 会话记录里的会话 id：第一行 session_meta 的 id，读不出来照文件名（\`rollout-时间-<id>.jsonl\`）
fn rollout_id(rollout: &str) -> Option<String> {
    use std::io::BufRead;
    let head = std::fs::File::open(rollout).ok().and_then(|f| std::io::BufReader::new(f).lines().next()?.ok());
    let meta = head.and_then(|l| json::loads(&l).ok()).and_then(|v| v.as_dict()).and_then(|d| d.dict("payload"));
    let id = meta.and_then(|p| p.str("id")).map(|s| s.to_string());
    id.or_else(|| {
        let name = path::basename(rollout);
        let stem = name.strip_suffix(".jsonl").or_else(|| name.strip_suffix(".jsonl.zst"))?;
        stem.get(stem.len().checked_sub(36)?..).map(str::to_string)
    })
    .filter(|i| uuid_like(i))
}

/// Codex 的会话库在哪（cca 起的 codex 都设了 CODEX_SQLITE_HOME：~/.codex）
pub fn codex_db_home() -> String {
    std::env::var("CODEX_SQLITE_HOME").ok().filter(|h| !h.is_empty()).unwrap_or_else(|| codex().master.clone())
}

/// Codex 的这些会话：session_index.jsonl 里的那几行、库里的行（会话记录另外删）。home 是 CODEX_HOME
fn codex_forget(home: &str, db_home: &str, ids: &[String]) {
    let ids: Vec<&str> = ids.iter().map(String::as_str).filter(|i| uuid_like(i)).collect();
    if ids.is_empty() {
        return;
    }
    let set: HashSet<&str> = ids.iter().copied().collect();
    let needle = if ids.len() == 1 { ids[0] } else { "" };
    drop_lines(&path::join(home, "session_index.jsonl"), needle, &|d| d.str("id").is_some_and(|i| set.contains(&*i)));
    for db in codex_dbs(db_home) {
        forget_rows(&db, "thread_id", &ids, &[("threads", "id")]);
    }
    note(&ids.iter().map(|i| format!("codex:{i}")).collect::<Vec<_>>());
}

/// Codex 的一个会话记录（rollout 文件）：home 是 CODEX_HOME（sessions、session_index.jsonl 链到共享的）
pub fn codex_session(home: &str, rollout: &str) {
    let id = rollout_id(rollout);
    let _ = std::fs::remove_file(rollout);
    if let Some(id) = id {
        codex_forget(home, &codex_db_home(), &[id]);
    }
}

/// Antigravity 的一个对话：dir 是账号的数据目录（--gemini_dir；conversations、brain、annotations、cache/last_conversations.json 链到
/// 共享的那一份），摘要库是账号自己的
pub fn agy_session(dir: &str, conv: &str) {
    if !uuid_like(conv) {
        return;
    }
    let cli = path::join(dir, "antigravity-cli");
    for ext in ["db", "db-wal", "db-shm", "db-journal"] {
        let _ = std::fs::remove_file(path::join_all(&[&cli, "conversations", &format!("{conv}.{ext}")]));
    }
    let _ = fs::rmtree(&path::join_all(&[&cli, "brain", conv]));
    let notes = path::join(&cli, "annotations");
    for n in fs::listdir_sorted(&notes).unwrap_or_default().into_iter().filter(|n| n.starts_with(conv)) {
        let p = path::join(&notes, &n);
        if std::fs::remove_file(&p).is_err() {
            let _ = fs::rmtree(&p);
        }
    }
    let last = path::join_all(&[&cli, "cache", "last_conversations.json"]);
    if let Some(m) = fs::load_quiet(&last).and_then(|v| v.as_dict()) {
        let hits: Vec<_> = m.items().into_iter().filter(|(_, v)| v.as_str() == Some(conv)).map(|(k, _)| k).collect();
        if !hits.is_empty() {
            for k in hits {
                m.pop(&k);
            }
            let _ = fs::save_json(&last, &V::Dict(m), None, true);
        }
    }
    forget_rows(&path::join(&cli, "conversation_summaries.db"), "conversation_id", &[conv], &[]);
    note(&[format!("agy:{conv}")]);
}

// --- 以前留下的 ----------------------------------------------------------------------------------------------------------

/// Codex 的 sessions（archived_sessions）里 since 那天以后的几天的目录（年/月/日）
fn rollout_days(root: &str, since: (i32, i32, i32)) -> Vec<String> {
    let num = |s: &str| s.parse::<i32>().ok();
    let mut out = Vec::new();
    for y in fs::listdir_sorted(root).unwrap_or_default() {
        let Some(yy) = num(&y).filter(|v| *v >= since.0) else { continue };
        let yd = path::join(root, &y);
        for m in fs::listdir_sorted(&yd).unwrap_or_default() {
            let Some(mm) = num(&m) else { continue };
            if (yy, mm) < (since.0, since.1) {
                continue;
            }
            let md = path::join(&yd, &m);
            for d in fs::listdir_sorted(&md).unwrap_or_default() {
                if num(&d).is_some_and(|dd| (yy, mm, dd) >= since) {
                    out.push(path::join(&md, &d));
                }
            }
        }
    }
    out
}

/// 会话记录第一行（session_meta）的工作目录
fn rollout_cwd(p: &str) -> Option<String> {
    use std::io::BufRead;
    let line = std::fs::File::open(p).ok().and_then(|f| std::io::BufReader::new(f).lines().next()?.ok())?;
    json::loads(&line).ok()?.as_dict()?.dict("payload")?.str("cwd").map(|s| s.to_string())
}

/// SQL 里的字符串（单引号成对）
fn sql_str(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// 补删以前留下的检测会话（3.9.17 检测完不删；这一版漏删的也补上）：工作目录下的 Claude Code 会话、Codex 会话（会话记录和库里的），
/// 各 agy 账号摘要库里工作目录的对话、「最近的会话」里工作目录的那一个。有检测在跑时不扫
pub fn sweep() {
    let Some(_run) = run_lock(true) else { return };
    let works = work_names();
    let swept = path::join(&fp_dir(), SWEPT);
    let since = if path::isfile(&swept) {
        let t = time() - 3.0 * 86400.0;
        let tm = crate::py::time::localtime(t);
        (tm.year, tm.mon, tm.mday)
    } else {
        SWEEP_SINCE
    };
    // Claude Code：工作目录的会话都在共享的 projects 里那一个目录
    let cm = &claude().master;
    let mut keys: Vec<String> = Vec::new();
    for w in works {
        let d = path::join_all(&[cm, "projects", &claude_slug(w)]);
        for n in fs::listdir_sorted(&d).unwrap_or_default() {
            if let Some(sid) = n.strip_suffix(".jsonl").filter(|s| uuid_like(s)) {
                keys.push(format!("claude:{sid}"));
            }
        }
        let _ = fs::rmtree(&d);
    }
    drop_lines(&path::join(cm, "history.jsonl"), "/fingerprint/work", &|e| {
        e.str("project").is_some_and(|p| works.iter().any(|w| **w == *p))
    });
    note(&keys);
    // Codex：库里工作目录的会话（连会话记录一起）、近几天的会话记录里工作目录的
    let (xm, db_home) = (&codex().master, codex_db_home());
    let mut ids: Vec<String> = Vec::new();
    let cwds = works.iter().map(|w| sql_str(w)).collect::<Vec<_>>().join(", ");
    for db in codex_dbs(&db_home).into_iter().filter(|d| path::basename(d).starts_with("state_")) {
        let q = format!("SELECT id, rollout_path FROM threads WHERE cwd IN ({cwds});\n");
        for line in sqlite(&db, &q).unwrap_or_default().lines() {
            let (id, rollout) = line.split_once('|').unwrap_or((line, ""));
            if uuid_like(id) {
                ids.push(id.to_string());
                if rollout.contains("/sessions/") || rollout.contains("/archived_sessions/") {
                    let _ = std::fs::remove_file(rollout);
                }
            }
        }
    }
    for d in ["sessions", "archived_sessions"] {
        for day in rollout_days(&path::join(xm, d), since) {
            for n in fs::listdir_sorted(&day).unwrap_or_default().into_iter().filter(|n| n.starts_with("rollout-")) {
                let p = path::join(&day, &n);
                if rollout_cwd(&p).is_some_and(|c| works.contains(&c)) {
                    if let Some(id) = rollout_id(&p) {
                        ids.push(id);
                    }
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    }
    ids.sort();
    ids.dedup();
    codex_forget(xm, &db_home, &ids);
    // Antigravity：各账号的摘要库里工作目录的对话，「最近的会话」里工作目录的那一个
    let accounts = path::join(&agy().sroot, "accounts");
    let mut any_dir: Option<String> = None;
    for a in fs::listdir_sorted(&accounts).unwrap_or_default() {
        let dir = path::join_all(&[&accounts, &a, "gemini"]);
        let db = path::join_all(&[&dir, "antigravity-cli", "conversation_summaries.db"]);
        if !path::isdir(&dir) {
            continue;
        }
        any_dir.get_or_insert_with(|| dir.clone());
        let hit = works.iter().map(|w| format!("instr(workspace_uris, {}) > 0", sql_str(w))).collect::<Vec<_>>().join(" OR ");
        let q = format!("SELECT conversation_id FROM conversation_summaries WHERE {hit};\n");
        for conv in sqlite(&db, &q).unwrap_or_default().lines().filter(|c| uuid_like(c)) {
            agy_session(&dir, conv);
        }
    }
    let last = path::join_all(&[&agy().master, "antigravity-cli", "cache", "last_conversations.json"]);
    if let (Some(m), Some(dir)) = (fs::load_quiet(&last).and_then(|v| v.as_dict()), any_dir.as_deref()) {
        for w in works {
            if let Some(conv) = m.str(w) {
                agy_session(dir, &conv);
            }
        }
    }
    let _ = fs::put(&swept, format!("{}\n", time() as i64).as_bytes(), 0o600);
}

/// 今天以前的第几天（本地时间的年月日）：只给测试用
#[cfg(test)]
fn day_of(t: f64) -> (i32, i32, i32) {
    let tm = crate::py::time::localtime(t);
    (tm.year, tm.mon, tm.mday)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::py::time::mktime;

    #[test]
    fn drop_lines_keeps_the_rest() {
        let d = fs::TempDir::new().unwrap();
        let f = path::join(&d.path, "history.jsonl");
        let body = "{\"sessionId\":\"a\"}\nnot json\n{\"sessionId\":\"b\",\"x\":1}\n{\"sessionId\":\"a\"}";
        fs::put(&f, body.as_bytes(), 0o640).unwrap();
        // 链接着的：改它指向的那个文件
        let link = path::join(&d.path, "link.jsonl");
        std::os::unix::fs::symlink(&f, &link).unwrap();
        drop_lines(&link, "\"a\"", &|e| e.str("sessionId").as_deref() == Some("a"));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "not json\n{\"sessionId\":\"b\",\"x\":1}\n");
        assert!(path::islink(&link));
        assert_eq!(fs::mode_of(&f).unwrap() & 0o777, 0o640);
        // 没有要去掉的：不碰文件
        let before = std::fs::metadata(&f).unwrap().modified().unwrap();
        drop_lines(&f, "", &|_| false);
        assert_eq!(std::fs::metadata(&f).unwrap().modified().unwrap(), before);
    }

    #[test]
    fn ids_and_days() {
        assert!(uuid_like("01a2424a-ab1c-7a70-8805-e1201e5f0a30"));
        assert!(!uuid_like("01a2424a-ab1c-7a70-8805-e1201e5f0a3'"));
        assert!(!uuid_like("x"));
        let d = fs::TempDir::new().unwrap();
        let r = path::join(&d.path, "rollout-2026-12-05T02-21-59-01a2424a-ab1c-7a70-8805-e1201e5f0a30.jsonl");
        fs::put(&r, b"not json\n", 0o600).unwrap();
        assert_eq!(rollout_id(&r).as_deref(), Some("01a2424a-ab1c-7a70-8805-e1201e5f0a30"));
        fs::put(
            &r,
            b"{\"type\":\"session_meta\",\"payload\":{\"id\":\"11111111-2222-3333-4444-555555555555\",\"cwd\":\"/w\"}}\n",
            0o600,
        )
        .unwrap();
        assert_eq!(rollout_id(&r).as_deref(), Some("11111111-2222-3333-4444-555555555555"));
        assert_eq!(rollout_cwd(&r).as_deref(), Some("/w"));
        for day in ["2026/11/30", "2026/12/03", "2026/12/04", "2026/12/10", "2027/01/02"] {
            fs::makedirs(&path::join(&d.path, day)).unwrap();
        }
        let got: Vec<String> = rollout_days(&d.path, (2026, 12, 4)).iter().map(|p| p[d.path.len() + 1..].to_string()).collect();
        assert_eq!(got, ["2026/12/04", "2026/12/10", "2027/01/02"]);
        let (y, m, _) = day_of(mktime(2026, 12, 5, 12, 0, 0, -1));
        assert_eq!((y, m), (2026, 12));
        assert_eq!(sql_str("a'b"), "'a''b'");
    }
}
