//! Codex 的本次金额（docs/dev/cost.md「状态栏里的本次金额」）。Codex 的底栏只能显示它自带的几项（花了多少的那两项只有企业版的
//! 工作区有），cca 照会话记录自己算：状态栏开着时（codex.rs 的 `codex_launch_args`）Codex 每一轮做完了起的 notify 带着
//! `--run 账号目录名 cca 的进程号`（remote/hook.rs 的 `codex_hook` 交给 `on_turn`），这里接着上次读到的地方读这个对话的会话记录和
//! 它的子代理的，照折合金额的算法（cost.rs 的 `codex_step`）把这次运行开始以后的请求加起来，记进 live.rs 的那一份（一个对话
//! 一项：b 是 0，l 是它和它的子代理算到的）。会话结束时（end.rs）再读一遍到最后（`finish`），终端里那一句带上几种 token 各多少。
//!
//! 会话记录在共享的 ~/.codex/sessions/年/月/日/ 下面（`rollout-…-<对话编号>.jsonl`，一个对话可能分在几份里）。哪几份是这次运行的：
//! 第一行 session_meta 的 id 是 notify 说的那个对话，或者 parent_thread_id 一层层指到它（子代理）；子代理、主对话的 notify 谁先来
//! 都一样，都记在最上面那一层的对话名下。只看这次运行期间写过的（开始前一天到现在后一天的日期目录里、修改时间不早于开始的），续接的
//! 对话在更早的目录里的那一份按文件名找。
//!
//! live.rs 那一份里多一项 f：会话记录的路径 → {i 对话编号, p 上一层（子代理的 parent_thread_id，没有是空的）}，算进来的再有 o 读到
//! 哪了（字节，一行的开头）、c 读的时候的状态（`codex_step` 的 cur）、u 算到的美元、t 四种 token。两个 notify 同时来也不用锁：每次
//! 都从记着的那一份往后读、整份换掉，后写的那一份照样对得上（只是晚一点）

use super::live;
use crate::cmd::cost::codex_step;
use crate::cmd::cost::fmt::Tokens;
use crate::core::tool::{codex, Using};
use crate::list;
use crate::py::fs;
use crate::py::json;
use crate::py::obj::Dict;
use crate::py::path;
use crate::py::time::{strftime_local, time};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;

/// 会话记录的第一行（session_meta，带着整段的系统提示）最多读这么多
const META_MAX: u64 = 1 << 20;
/// 记着的会话记录最多这么多份（这次运行期间这台机器上写过的），多了先丢和这次无关的
const FILES_MAX: usize = 500;
/// 子代理最多认几层
const DEPTH_MAX: usize = 8;

/// Codex 一轮做完了（notify 说的对话编号是 thread）：接着读、记下（live.rs 的 `commit`：本次变了时叫手机那边）。这次运行没登记的不记
pub fn on_turn(id: &str, pid: i64, thread: &str) {
    tally(id, pid, thread, true);
}

/// 同 `on_turn`，返回本次合计。always 是 false 时（自定义底栏 codex_line.rs，每秒问一次）只在第一次、本次的分数变了、多了对话或者会话记录时写：
/// 别的时候不碰文件（Mac App 照文件变了才重读），下一次从记着的那一份接着读（多读一截，算出来一样）。这次运行没登记的是 None
pub fn tally(id: &str, pid: i64, thread: &str, always: bool) -> Option<f64> {
    let _u = Using::tool(codex());
    let dir = codex().account_dir(id)?;
    let since = live::run_since(&dir, id, pid)?;
    let old = live::load(&dir, id, pid);
    let now = time();
    let doc = update(old.as_ref(), id, pid, since, Some(thread), now, &sessions());
    let write = always
        || old.as_ref().is_none_or(|o| {
            live::cents(live::usd_of(o)) != live::cents(live::usd_of(&doc))
                || ["s", "f"].iter().any(|k| o.dict(k).map(|d| d.len()) != doc.dict(k).map(|d| d.len()))
        });
    Some(live::commit(&dir, pid, old.as_ref(), &doc, write, now))
}

/// 会话结束时（end.rs）：再读一遍到最后（最后一轮的 notify 可能比会话记录写完还早，被打断的那一轮没有 notify），不写文件。这次运行
/// 一次 notify 都没记下的是 None
pub fn finish(dir: &str, id: &str, pid: i64) -> Option<Dict> {
    let old = live::load(dir, id, pid)?;
    let since = live::run_since(dir, id, pid)?;
    Some(update(Some(&old), id, pid, since, None, time(), &sessions()))
}

/// Codex 的会话记录都在这下面（共享的，各账号的 CODEX_HOME 里的 sessions 链到它）
fn sessions() -> String {
    path::join(&codex().master, "sessions")
}

/// 这次运行花的（live.rs 的 usd）和几种 token 各多少（算进来的那几份会话记录的 t 加起来）
pub fn summary(doc: &Dict) -> (f64, Tokens) {
    let mut sum = Tokens::default();
    for (_, e) in doc.dict("f").map(|f| f.items()).unwrap_or_default() {
        if let Some(t) = e.as_dict().and_then(|e| e.list("t")) {
            let n = |i: isize| t.at(i).as_int().unwrap_or(0).max(0);
            sum = sum.plus(&Tokens { input: n(0), output: n(1), cache_read: n(2), cache_write: n(3) });
        }
    }
    (live::usd_of(doc), sum)
}

/// 接着读：在 root（`sessions`）下面找这次运行期间写过的会话记录（`find`），是这次的对话（以前 notify 说过的、这一次的 thread）和它们的
/// 子代理的从记着的地方往后读（`step`），一个对话一项
fn update(old: Option<&Dict>, id: &str, pid: i64, since: f64, thread: Option<&str>, now: f64, root: &str) -> Dict {
    let f = old.and_then(|o| o.dict("f")).map(|f| f.copy()).unwrap_or_default();
    find(root, &f, since, now, thread);
    let mut up: HashMap<String, String> = HashMap::new();
    for (_, e) in f.items() {
        let Some(e) = e.as_dict() else { continue };
        let (i, p) = (e.str("i").unwrap_or_default(), e.str("p").unwrap_or_default());
        if !i.is_empty() && !p.is_empty() && *i != *p {
            up.insert(i.to_string(), p.to_string());
        }
    }
    let top = |x: &str| {
        let mut x = x.to_string();
        for _ in 0..DEPTH_MAX {
            match up.get(&x) {
                Some(p) => x = p.clone(),
                None => break,
            }
        }
        x
    };
    let s = Dict::new();
    let seen = old.and_then(|o| o.dict("s")).map(|s| s.keys()).unwrap_or_default();
    for r in seen.iter().map(|k| top(k)).chain(thread.map(top)) {
        if !r.is_empty() && !s.has(&r) {
            s.set(r.as_str(), crate::dict! { "b" => 0.0, "l" => 0.0 });
        }
    }
    for (p, e) in f.items() {
        let Some(e) = e.as_dict() else { continue };
        let Some(slot) = s.dict(&top(&e.str("i").unwrap_or_default())) else { continue };
        let e = e.copy();
        step(&p, &e, since);
        slot.set("l", live::round6(live::num(&slot, "l").unwrap_or(0.0) + live::num(&e, "u").unwrap_or(0.0)));
        f.set(p, e);
    }
    prune(&f);
    let k = old.and_then(|o| live::num(o, "k")).unwrap_or(0.0).max(0.0);
    let doc = live::doc_of(old, id, pid, live::total_of(&s, k), s, k);
    if let Some(thread) = thread {
        doc.set("now", top(thread));
    }
    doc.set("f", f);
    doc
}

/// 找这次运行期间写过的会话记录，新见到的记下它是哪个对话的（`identity`）：开始前一天到现在后一天的日期目录里、修改时间不早于开始的
/// （按本地日期分的目录；隔 6 小时取一次日期，夏令时那天也不漏）。thread 的那一份不在这些目录里时（续接的是更早的对话）整个 sessions
/// 下面按文件名找
fn find(root: &str, f: &Dict, since: f64, now: f64, thread: Option<&str>) {
    let mut days: Vec<String> = Vec::new();
    let mut at = since - 86400.0;
    while at <= now + 86400.0 {
        let d = strftime_local("%Y/%m/%d", at);
        if !days.contains(&d) {
            days.push(d);
        }
        at += 21600.0;
    }
    for d in days {
        let dir = path::join(root, &d);
        for n in fs::listdir_sorted(&dir).unwrap_or_default() {
            let p = path::join(&dir, &n);
            if !rollout(&n) || f.has(&p) {
                continue;
            }
            let fresh = std::fs::metadata(&p).is_ok_and(|m| (m.mtime() as f64) >= since.floor() - 1.0);
            if let Some(e) = fresh.then(|| identity(&p)).flatten() {
                f.set(p.as_str(), e);
            }
        }
    }
    let Some(thread) = thread.filter(|t| !t.is_empty()) else { return };
    let mine = |e: &crate::py::obj::V| e.as_dict().and_then(|e| e.str("i")).is_some_and(|i| &*i == thread);
    if f.items().iter().any(|(_, e)| mine(e)) {
        return;
    }
    let mut found = Vec::new();
    named(root, &format!("-{thread}.jsonl"), 0, &mut found);
    for p in found {
        if let Some(e) = (!f.has(&p)).then(|| identity(&p)).flatten() {
            f.set(p.as_str(), e);
        }
    }
}

/// 会话记录的文件名（压缩过的 .jsonl.zst 不会再往后写，不看）
fn rollout(name: &str) -> bool {
    name.starts_with("rollout-") && name.ends_with(".jsonl")
}

/// sessions 下面文件名以 suffix 结尾的会话记录（年 / 月 / 日三层）
fn named(dir: &str, suffix: &str, depth: usize, out: &mut Vec<String>) {
    for n in fs::listdir_sorted(dir).unwrap_or_default() {
        let p = path::join(dir, &n);
        if depth < 3 && !n.starts_with('.') && path::isdir(&p) {
            named(&p, suffix, depth + 1, out);
        } else if depth == 3 && rollout(&n) && n.ends_with(suffix) {
            out.push(p);
        }
    }
}

/// 会话记录是哪个对话的：第一行 session_meta 的 id 和 parent_thread_id（子代理才有）。还没写第一行、读不了的是 None（下次再看）
fn identity(p: &str) -> Option<Dict> {
    let file = std::fs::File::open(p).ok()?;
    let mut line = Vec::new();
    BufReader::new(file.take(META_MAX)).read_until(b'\n', &mut line).ok()?;
    let d = json::loads_file_bytes(&line).ok()?.as_dict()?;
    let m = d.dict("payload").filter(|_| d.str("type").as_deref() == Some("session_meta"))?;
    let i = m.str("id").filter(|i| !i.is_empty())?;
    let parent = m.str("parent_thread_id").map(|x| x.to_string()).unwrap_or_default();
    Some(crate::dict! { "i" => &*i, "p" => parent })
}

/// 一份会话记录从 o 往后读到最后一个完整的行：这次运行开始以后的请求（cost.rs 的 `codex_step`；读的状态记在 c）加进 u、t。文件
/// 变短了（被改写了）从头读
fn step(p: &str, e: &Dict, since: f64) {
    let Ok(mut file) = std::fs::File::open(p) else { return };
    let Ok(len) = file.metadata().map(|m| m.len()) else { return };
    let mut o = live::num(e, "o").unwrap_or(0.0).max(0.0) as u64;
    let mut c = e.dict("c").map(|c| c.copy()).unwrap_or_default();
    let mut u = live::num(e, "u").unwrap_or(0.0).max(0.0);
    let mut t = [0i64; 4];
    if let Some(l) = e.list("t") {
        for (i, x) in t.iter_mut().enumerate() {
            *x = l.at(i as isize).as_int().unwrap_or(0).max(0);
        }
    }
    if len < o {
        (o, c, u, t) = (0, Dict::new(), 0.0, [0; 4]);
    }
    if file.seek(SeekFrom::Start(o)).is_err() {
        return;
    }
    let from = since.floor();
    let mut r = BufReader::new(file.take(len - o));
    let mut line = Vec::new();
    loop {
        line.clear();
        if !matches!(r.read_until(b'\n', &mut line), Ok(n) if n > 0) || line.last() != Some(&b'\n') {
            break; // 读完了；最后一行还没写完的下次再读
        }
        o += line.len() as u64;
        let raw = line.strip_suffix(b"\n").unwrap_or(&line);
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        if let Ok(Some(q)) = codex_step(&c, raw) {
            if q.ts >= from {
                u += q.micro.unwrap_or(0.0) / 1e6;
                for (a, b) in t.iter_mut().zip(q.tok) {
                    *a += b;
                }
            }
        }
    }
    e.set("o", o as i64);
    e.set("c", c);
    e.set("u", live::round6(u));
    e.set("t", list![t[0], t[1], t[2], t[3]]);
}

/// 记着的会话记录太多时先丢和这次无关的（没算进来的：没有 o）
fn prune(f: &Dict) {
    let extra = f.len().saturating_sub(FILES_MAX);
    if extra == 0 {
        return;
    }
    let idle: Vec<_> = f.items().into_iter().filter(|(_, e)| !e.as_dict().is_some_and(|e| e.has("o"))).map(|(k, _)| k).collect();
    for k in idle.into_iter().take(extra) {
        f.pop(&k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一行 token_count：这一次请求 in 个输入（其中 cached 个读缓存）、out 个输出，累计到 tot
    fn tc(ts: &str, tot: i64, inp: i64, cached: i64, out: i64) -> String {
        format!(
            r#"{{"timestamp":"{ts}","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"total_tokens":{tot}}},"last_token_usage":{{"input_tokens":{inp},"cached_input_tokens":{cached},"output_tokens":{out}}}}}}}}}"#
        )
    }

    fn meta(id: &str, parent: Option<&str>) -> String {
        let p = parent.map(|p| format!(r#","parent_thread_id":"{p}""#)).unwrap_or_default();
        format!(
            r#"{{"timestamp":"2026-11-30T00:00:00.000Z","type":"session_meta","payload":{{"id":"{id}","model_provider":"openai"{p}}}}}"#
        )
    }

    const MODEL: &str = r#"{"timestamp":"2026-11-30T00:00:00.000Z","type":"turn_context","payload":{"model":"gpt-5.3-codex"}}"#;

    #[test]
    fn counts_this_run_with_its_subagents() {
        let home = std::env::temp_dir().join(format!("cca-codexmeter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let now = time();
        let day = path::join(home.to_str().unwrap(), &format!("sessions/{}", strftime_local("%Y/%m/%d", now)));
        std::fs::create_dir_all(&day).unwrap();
        let ts = |s: f64| crate::py::time::strftime_utc("%Y-%m-%dT%H:%M:%S.000Z", s);
        let since = now - 100.0;
        // 主对话 T：续接的（开始以前的那一次请求不算），这次两次请求；子代理 S（parent 是 T）一次；不相干的 X 一次
        let main = path::join(&day, "rollout-2026-11-30T00-00-00-T.jsonl");
        let body =
            [meta("T", None), MODEL.into(), tc(&ts(since - 50.0), 10, 1000, 0, 100), tc(&ts(since + 10.0), 20, 2000, 1000, 200)];
        std::fs::write(&main, body.join("\n") + "\n").unwrap();
        let sub = path::join(&day, "rollout-2026-11-30T00-00-01-S.jsonl");
        std::fs::write(&sub, [meta("S", Some("T")), MODEL.into(), tc(&ts(since + 20.0), 5, 500, 0, 50)].join("\n") + "\n").unwrap();
        let other = path::join(&day, "rollout-2026-11-30T00-00-02-X.jsonl");
        std::fs::write(&other, [meta("X", None), MODEL.into(), tc(&ts(since + 30.0), 7, 700, 0, 70)].join("\n") + "\n").unwrap();
        let root = path::join(home.to_str().unwrap(), "sessions");
        // 不换当前的工具（t() 是整个进程共用的，并行的测试会互相影响）：算的这几步和是哪个工具无关
        let d1 = update(None, "a1", 42, since, Some("T"), now, &root);
        let (usd1, t1) = summary(&d1);
        assert_eq!(t1, Tokens { input: 1000 + 500, output: 250, cache_read: 1000, cache_write: 0 });
        assert!(usd1 > 0.0);
        assert_eq!(d1.dict("s").unwrap().keys().iter().map(|k| k.to_string()).collect::<Vec<_>>(), ["T"]);
        // 子代理的 notify 记在主对话名下；主对话又做了一次请求（还没写完的半行不算）
        let mut f = std::fs::OpenOptions::new().append(true).open(&main).unwrap();
        use std::io::Write;
        write!(f, "{}\n{{\"timestamp\":", tc(&ts(since + 40.0), 30, 100, 0, 10)).unwrap();
        let d2 = update(Some(&d1), "a1", 42, since, Some("S"), now, &root);
        let (usd2, t2) = summary(&d2);
        assert_eq!(t2.input, 1500 + 100);
        assert!(usd2 > usd1);
        assert_eq!(d2.dict("s").unwrap().len(), 1);
        // 同一份再读一遍：没有新的就不变
        let d3 = update(Some(&d2), "a1", 42, since, None, now, &root);
        assert_eq!(summary(&d3), (usd2, t2));
        // 不相干的那一份记着它是谁，但不算
        let fx = d3.dict("f").unwrap();
        assert!(fx.dict(&other).is_some_and(|e| !e.has("o")));
        assert!(fx.dict(&main).is_some_and(|e| e.has("o")));
        std::fs::remove_dir_all(&home).unwrap();
    }
}
