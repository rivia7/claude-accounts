//! 一次命令行会话现在花了多少：账号目录下的 `live/cli-<cca 的进程号>.json`，跟着会话的登记 `cli-<进程号>.json`（session.rs）：
//! 登记在才写（状态栏的命令，claude.rs）、一起删（bash 的 session_close；cca 被 kill -9 留下的由下一次 session-open 清掉）。放在
//! 子目录里：金额每变一分改写一次，账号目录本身却有人盯着（设备统计的上报进程等登记的增删，presence.rs 的 `presence_wait`），
//! 写在那里会每次回复都叫醒它。读它的：_gui state 账号的 cli（session.rs 的 `cli_marks_usd`、`cli_view`）、手机上的账号状态（同一份
//! 快照，remote/status.rs 的 `row_of`）、会话结束时终端里那一句（end.rs）。
//!
//! ```text
//! {"v": 1, "tool": "claude", "id": 账号目录名, "pid": cca 的进程号, "usd": 本次合计,
//!  "s": {会话 id: {"b": 第一次看到时的合计, "l": 最近的合计, "tr": 会话记录, "z": 那时会话记录多大,
//!                  "c0": 那时最后一条 cost-state（没有是 null）}},
//!  "k": 挤出去的会话花的, "kick": 上次（或者排着的那次）叫手机那边更新的时间,
//!  "hs": 这次运行在哪个远程会话里（会话的编号；不在会话宿主里的没有）,
//!  "now": 现在开着的是哪个会话（s 里的一个键；4.2.5 及以前没有这一项：`current` 当最后加进来的那个）,
//!  "q": true（agy 的 `--quiet`、读不了会话库：只记会话，不说金额，agy.rs）, "f": {…}（Codex、agy 读到哪了，codex.rs、agy.rs）}
//! ```
//! 本次 = k + 各会话（l − b）之和：续接的会话一打开就带着以前的合计（实测 2.1.332），所以从这一次第一次看到的算起；一次运行里
//! /clear、/resume 换了会话 id 的各算各的。Claude Code 的状态栏给的是会话的合计（`record`），Codex、agy 的是 cca 自己照会话记录、
//! 会话库算的（codex.rs、agy.rs：b 是 0，l 是这次算到的）。托管的会话那一行照 hs 找自己的金额（session.rs 的 `cli_view`、remote 的 `list_doc`）。

use crate::cmd::session::same_run;
use crate::dict;
use crate::py::fs::{load_quiet, save_json};
use crate::py::obj::{Dict, V};
use crate::py::{path, R};
use std::os::unix::fs::DirBuilderExt;

/// 一次运行里最多记这么多个会话 id，再多的把最早的那个并进 k
pub const SIDS_MAX: usize = 50;
/// 叫手机那边更新（remote/status.rs 的 `status_kick_after`）最少隔这么久（秒）：每次回复都刷新一次状态栏，不能每次都叫
const KICK_EVERY: f64 = 60.0;
/// 放这些文件的子目录（账号目录下）
pub const DIR: &str = "live";

/// 这个进程号的那一份在哪
pub fn path_of(dir: &str, pid: i64) -> String {
    path::join_all(&[dir, DIR, &format!("cli-{pid}.json")])
}

/// 读一份：格式、工具、账号目录名、进程号对得上（和登记一样：session.rs 的 `same_run`），usd 是不小于 0 的数；不然是 None
pub fn load(dir: &str, id: &str, pid: i64) -> Option<Dict> {
    let j = load_quiet(&path_of(dir, pid)).and_then(|j| j.as_dict())?;
    let ok = same_run(&j, id, pid)
        && j.get("usd").and_then(|u| u.as_num()).is_some_and(|u| u.is_finite() && u >= 0.0)
        && j.get("s").is_some_and(|s| s.is_dict());
    ok.then_some(j)
}

/// 写一份（600）；子目录还没有时建上（700）
pub fn save(dir: &str, pid: i64, doc: &Dict) -> R<()> {
    match std::fs::DirBuilder::new().mode(0o700).create(path::join(dir, DIR)) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e.into()),
        _ => {}
    }
    save_json(&path_of(dir, pid), &V::Dict(doc.clone()), Some(0o600), false)
}

/// 这次运行现在开着的会话（会话 id）；还没有会话是 None。续接以前看它开没开着（cmd/past.rs）
pub fn current(j: &Dict) -> Option<String> {
    let s = j.dict("s")?;
    match j.str("now").filter(|n| s.has(n)) {
        Some(n) => Some(n.to_string()),
        None => s.keys().last().map(|k| k.to_string()),
    }
}

/// 本次合计（load 核对过的一份）
pub fn usd_of(j: &Dict) -> f64 {
    j.get("usd").and_then(|u| u.as_num()).unwrap_or(0.0)
}

/// 一个数（不是有限的数是 None）
pub fn num(d: &Dict, k: &str) -> Option<f64> {
    d.get(k).and_then(|v| v.as_num()).filter(|x| x.is_finite())
}

/// 一个会话这次花的：最近的减去第一次看到的（不小于 0）
pub fn spent(e: &Dict) -> f64 {
    (num(e, "l").unwrap_or(0.0) - num(e, "b").unwrap_or(0.0)).max(0.0)
}

/// 金额四舍五入到分（手机上显示的、要不要写都照它）
pub fn cents(usd: f64) -> i64 {
    (usd * 100.0).round() as i64
}

/// 这次运行登记着（session.rs 的 `cli-<进程号>.json` 在）：登记不上、已经结束了的不记
pub fn registered(dir: &str, pid: i64) -> bool {
    path::isfile(&path::join(dir, &format!("cli-{pid}.json")))
}

/// 这次运行开始的时候（会话的登记 cli-<进程号>.json 的 since）：cca 自己照会话记录算本次的（Codex、agy）只算这以后的请求。登记对不上、
/// 没有是 None
pub fn run_since(dir: &str, id: &str, pid: i64) -> Option<f64> {
    let j = load_quiet(&path::join(dir, &format!("cli-{pid}.json")))?.as_dict()?;
    if !same_run(&j, id, pid) {
        return None;
    }
    num(&j, "since")
}

/// 这一次看到的会话 id 和合计并进记着的那一份（old：没有、对不上的是 None）：这个会话 id 第一次见时记下 first()（它没给 b 时 b 是
/// 这时的合计），之后只更新最近的（l；比上次的还小时把已经花的并进 k，从这里重新算起）。返回新的一份和要不要写：第一次见到这个
/// 会话 id、换回了以前的会话、重新算起、挤掉了最早的会话、本次的分数变了才写（每次回复都刷新一次状态栏，金额没变的那几次不碰文件：
/// Mac App 照文件变了才重读）。下一次从写下的那一份接着算：重新算起这些金额没变的也得写，不然下一次拿着旧的 l 又重新算一遍，本次就停在
/// 那里了
pub fn fold(old: Option<&Dict>, id: &str, pid: i64, sid: &str, total: f64, first: impl FnOnce() -> Dict) -> (Dict, bool) {
    let s = old.and_then(|o| o.dict("s")).map(|s| s.copy()).unwrap_or_default();
    let mut k = old.and_then(|o| num(o, "k")).unwrap_or(0.0).max(0.0);
    let mut changed = !s.has(sid) || old.and_then(current).as_deref() != Some(sid);
    let e = match s.dict(sid) {
        Some(e) => e.copy(),
        None => {
            let e = first();
            if num(&e, "b").is_none() {
                e.set("b", total);
            }
            e
        }
    };
    if num(&e, "l").is_some_and(|l| total < l) {
        k += spent(&e);
        e.set("b", total);
        changed = true;
    }
    e.set("l", total);
    s.set(sid, e);
    while s.len() > SIDS_MAX {
        let oldest = s.keys()[0].clone();
        if let Some(x) = s.pop(&oldest).and_then(|v| v.as_dict()) {
            k += spent(&x);
        }
        changed = true;
    }
    let usd = total_of(&s, k);
    let write = changed || old.is_none_or(|o| cents(usd_of(o)) != cents(usd));
    let doc = doc_of(old, id, pid, usd, s, k);
    doc.set("now", sid);
    (doc, write)
}

/// 一次运行的那一份：格式、工具、账号目录名、进程号、本次合计、各会话、挤出去的；叫手机的时间（kick）、在哪个远程会话里（hs）、现在开着的
/// 会话（now：换了的由调用方另写）照旧的那一份接着
pub fn doc_of(old: Option<&Dict>, id: &str, pid: i64, usd: f64, s: Dict, k: f64) -> Dict {
    let doc = dict! { "v" => 1, "tool" => crate::core::tool::t().name, "id" => id, "pid" => pid, "usd" => usd, "s" => s, "k" => round6(k) };
    for key in ["kick", "hs", "now"] {
        if let Some(v) = old.and_then(|o| o.get(key)) {
            doc.set(key, v);
        }
    }
    doc
}

/// 手机上的「本次」变了以后什么时候叫手机那边更新（`status_kick_after`：有手机配对才真的起），返回再等几秒：离上次叫过（kick）有
/// KICK_EVERY 了就马上（0）；不到时排一次到那时的（`_remote-status --after`：到时候放的是那时的状态，这中间又变了的也带上）；已经
/// 排着一次的不再排（None）。要叫时记下这一次在什么时候（kick）
pub fn due_kick(doc: &Dict, now: f64) -> Option<f64> {
    let last = num(doc, "kick").unwrap_or(f64::NEG_INFINITY);
    if last > now {
        return None;
    }
    let at = now.max(last + KICK_EVERY);
    doc.set("kick", at);
    Some(at - now)
}

/// 把一次运行新的那一份（doc）写下，返回本次合计。write 是 false 时不碰文件。第一次写的时候记下这个进程在哪个远程会话里（hs：会话的
/// 编号，remote 的 `host_of_me`），手机上显示的变了（头一回记下、本次的分数变了）时叫手机那边（`due_kick`）
pub fn commit(dir: &str, pid: i64, old: Option<&Dict>, doc: &Dict, write: bool, now: f64) -> f64 {
    if write {
        if old.is_none() {
            if let Some(h) = crate::cmd::remote::host_of_me() {
                doc.set("hs", h);
            }
        }
        // 不说金额的（q：agy 只记会话的，agy.rs）不叫；从不说到说了的要叫
        let shown = !doc.truthy("q") && old.is_none_or(|o| o.truthy("q") || cents(usd_of(o)) != cents(usd_of(doc)));
        let kick = if shown { due_kick(doc, now) } else { None };
        if save(dir, pid, doc).is_ok() {
            if let Some(wait) = kick {
                crate::cmd::remote::status_kick_after(wait); // 有手机配对时：手机上账号的「本次」跟着变
            }
        }
    }
    usd_of(doc)
}

/// 记下一个会话这一次的合计（Claude Code、agy 的状态栏给的，sid 是会话 id；`fold`、`commit`），返回本次合计。这次运行没登记
/// （`registered`）、没有会话 id 时不记，是 None（不知道从哪算起，不显示金额）
pub fn record(dir: &str, id: &str, pid: i64, sid: &str, total: f64, first: impl FnOnce() -> Dict, now: f64) -> Option<f64> {
    if sid.is_empty() || !registered(dir, pid) {
        return None;
    }
    let old = load(dir, id, pid);
    let (doc, write) = fold(old.as_ref(), id, pid, sid, total, first);
    Some(commit(dir, pid, old.as_ref(), &doc, write, now))
}

/// 合计：挤出去的（k）加上各会话的
pub fn total_of(s: &Dict, k: f64) -> f64 {
    round6(s.items().iter().filter_map(|(_, e)| e.as_dict()).map(|e| spent(&e)).sum::<f64>() + k.max(0.0))
}

/// 留六位小数（金额加来加去的浮点尾巴不进文件、不进 _gui state）
pub fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::py::obj::V;

    fn sight(b: f64) -> impl FnOnce() -> Dict {
        move || dict! { "tr" => "/t.jsonl", "z" => 0, "x" => b }
    }

    /// 像 record 那样：fold 说要写才写下，下一次从写下的那一份接着算；返回这一次的本次和写没写
    fn step(disk: &mut Option<Dict>, sid: &str, total: f64) -> (f64, bool) {
        let (d, w) = fold(disk.as_ref(), "a1", 42, sid, total, sight(0.0));
        let usd = usd_of(&d);
        if w {
            *disk = Some(d);
        }
        (usd, w)
    }

    #[test]
    fn per_run_from_the_first_value_seen() {
        // 续接的会话一打开就带着以前的 $5：本次从 5 算起
        let (d, w) = fold(None, "a1", 42, "s1", 5.0, sight(0.0));
        assert!(w);
        assert_eq!(usd_of(&d), 0.0);
        assert_eq!(d.dict("s").unwrap().dict("s1").unwrap().str("tr").as_deref(), Some("/t.jsonl"));
        for (k, v) in [("v", V::Int(1)), ("tool", V::from("claude")), ("id", V::from("a1")), ("pid", V::Int(42))] {
            assert!(d.get(k).is_some_and(|x| x.py_eq(&v)), "{k}");
        }
        let (d2, w) = fold(Some(&d), "a1", 42, "s1", 5.004, || panic!("只在第一次见到时记"));
        assert!(!w, "不到一分：不写");
        assert!((usd_of(&d2) - 0.004).abs() < 1e-9);
        let mut disk = Some(d);
        let (usd, w) = step(&mut disk, "s1", 6.25);
        assert!(w && (usd - 1.25).abs() < 1e-9);
        // /clear 换了会话 id：各算各的，新的从它第一次的值算起；新的会话 id 要写（记下它从哪算起）
        let (usd, w) = step(&mut disk, "s2", 0.0);
        assert!(w && (usd - 1.25).abs() < 1e-9);
        assert!((step(&mut disk, "s2", 0.5).0 - 1.75).abs() < 1e-9);
        // 第一次见时给了 b（agy：这次运行里新开的对话从 0 算起）：照它的
        let (d, _) = fold(disk.as_ref(), "a1", 42, "s3", 0.3, || dict! { "b" => 0.0 });
        assert!((usd_of(&d) - 2.05).abs() < 1e-9);
    }

    #[test]
    fn a_total_that_drops_starts_over_and_is_written() {
        // 同一个会话 id 的合计掉回去了（不该有）：已经花的留着，从这里重新算；金额没变也要写下，不然下一次拿着旧的 l 又重新算一遍
        let mut disk = None;
        let got: Vec<f64> = [5.0, 5.4, 0.0, 0.3, 1.0, 5.5].iter().map(|t| step(&mut disk, "s1", *t).0).collect();
        for (a, b) in got.iter().zip([0.0, 0.4, 0.4, 0.7, 1.4, 5.9]) {
            assert!((a - b).abs() < 1e-9, "{got:?}");
        }
        assert!((num(disk.as_ref().unwrap(), "k").unwrap() - 0.4).abs() < 1e-9);
    }

    /// 现在开着的是哪个会话：/clear 换了新的、/resume 换回以前的都跟着变（换回来金额没变也写下）；旧版写的没有 now，当最后加进来的那个
    #[test]
    fn the_session_open_now() {
        let mut disk = None;
        for (sid, wrote) in [("s1", true), ("s1", false), ("s2", true), ("s1", true), ("s1", false)] {
            assert_eq!(step(&mut disk, sid, 1.0).1, wrote, "{sid}");
            assert_eq!(disk.as_ref().and_then(current).as_deref(), Some(sid));
        }
        let old = disk.unwrap();
        old.pop("now");
        assert_eq!(current(&old).as_deref(), Some("s2"));
        assert_eq!(current(&dict! { "s" => Dict::new(), "now" => "gone" }), None);
    }

    #[test]
    fn many_sessions_fold_into_k() {
        let mut disk = None;
        for i in 0..(SIDS_MAX + 3) {
            step(&mut disk, &format!("s{i}"), 0.0);
            step(&mut disk, &format!("s{i}"), 0.1);
        }
        let d = disk.unwrap();
        assert_eq!(d.dict("s").unwrap().len(), SIDS_MAX);
        assert!(!d.dict("s").unwrap().has("s0") && d.dict("s").unwrap().has("s52"));
        assert!((num(&d, "k").unwrap() - 0.3).abs() < 1e-9);
        assert!((usd_of(&d) - 0.1 * (SIDS_MAX + 3) as f64).abs() < 1e-6);
    }

    #[test]
    fn kicks_at_most_once_a_minute_and_the_last_change_too() {
        let d = Dict::new();
        assert_eq!(due_kick(&d, 1000.0), Some(0.0), "开头马上叫（手机上看到在用）");
        assert_eq!(due_kick(&d, 1010.0), Some(50.0), "不到一分钟：排到上次以后一分钟（最后一次变化也送得到）");
        assert_eq!(due_kick(&d, 1020.0), None, "已经排着一次：到时候放的是那时的状态");
        assert_eq!(due_kick(&d, 1070.0), Some(50.0), "排着的那次放过了：再隔一分钟");
        assert_eq!(due_kick(&d, 1300.0), Some(0.0));
        assert_eq!(num(&d, "kick"), Some(1300.0));
    }

    #[test]
    fn kick_time_and_host_carry_over() {
        let old = dict! { "kick" => 7.0, "hs" => "0123456789abcdef0123456789abcdef" };
        let d = doc_of(Some(&old), "a1", 42, 0.5, Dict::new(), 0.0);
        assert_eq!((num(&d, "kick"), d.str("hs").as_deref()), (Some(7.0), Some("0123456789abcdef0123456789abcdef")));
    }

    #[test]
    fn file_names() {
        assert_eq!(path_of("/a", 7), "/a/live/cli-7.json");
    }

    #[test]
    fn sums() {
        let s = Dict::new();
        s.set("x", dict! { "b" => 1.5, "l" => 2.25 });
        s.set("y", dict! { "b" => 3.0, "l" => 2.0 }); // 掉回去了：不算负的
        s.set("z", dict! { "b" => 0, "l" => 0.1 });
        assert!((total_of(&s, 1.0) - 1.85).abs() < 1e-9);
        assert_eq!(total_of(&Dict::new(), -2.0), 0.0);
        assert_eq!(round6(0.1 + 0.2), 0.3);
    }

    #[test]
    fn saved_in_its_own_directory() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("cca-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.to_str().unwrap();
        let doc = dict! { "v" => 1, "tool" => "claude", "id" => "a1", "pid" => 42, "usd" => 1.25, "s" => Dict::new() };
        save(d, 42, &doc).unwrap();
        save(d, 42, &doc).unwrap(); // 目录已经有了也照写
        let mode = |p: &str| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&path::join(d, DIR)), mode(&path_of(d, 42))), (0o700, 0o600));
        assert_eq!(load(d, "a1", 42).map(|j| usd_of(&j)), Some(1.25));
        assert!(load(d, "a1", 43).is_none() && load(d, "b2", 42).is_none(), "进程号、账号对不上的不认");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
