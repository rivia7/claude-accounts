//! agy 的本次金额（docs/dev/cost.md「状态栏里的本次金额」）：cca 启动的 agy 交互会话里状态栏的命令（agy.rs 的 `cmd_agy_statusline`）
//! 带着 `--pid cca 的进程号` 时（`agy_launch_args`：状态栏开着时加），照状态栏 JSON 里的 cost.total_usd（这个对话到现在花的，
//! 连子代理的；agy 报了花费以后才有）记进 live.rs 的那一份，状态栏里显示「本次 $x」：额度 agy 自己的状态栏里有，不重复。一次运行里换了
//! 对话（conversation_id）的各算各的，续接的对话从这次第一次看到的合计算起（和 Claude Code 的一样）。
//!
//! 本次金额关着、折合金额开着时（meter.rs 的 `Meter::Record`）命令带 `--pid 进程号 --quiet`：照样记下这次用过的对话（那一份的 s 的键：
//! 折合金额靠它认出账号，cost/agy.rs 的 `Traces`），花费当没报过（一直带 q，哪里都不说金额）。
//!
//! 这次运行里还没见过 cost 时记下起点（当 0），可不说金额（live.rs 的 q）：哪个版本、哪种套餐报不报花费没在真的 agy 上看过，一直
//! 不报的不能说成 $0

use super::live;
use crate::py::obj::Dict;
use crate::re;

/// 用户自己的状态栏命令最多等这么久（秒）：agy 5 秒不完就杀掉状态栏的命令，cca 的那一段得赶在那以前输出
pub const USER_WAIT: f64 = 4.0;

/// 状态栏 JSON 里的对话编号（conversation_id，没有时 session_id；样子不对的当没有）和这个对话到现在的合计（cost.total_usd；agy 还没报
/// 花费时没有）
fn seen(d: &Dict) -> (String, Option<f64>) {
    let sid = d.str("conversation_id").or_else(|| d.str("session_id")).map(|s| s.to_string()).unwrap_or_default();
    let sid = if re!(r"[A-Za-z0-9_-]{1,128}").fullmatch(&sid).is_some() { sid } else { String::new() };
    let total = d.dict("cost").and_then(|c| live::num(&c, "total_usd")).filter(|x| *x >= 0.0);
    (sid, total)
}

/// 记下这一次（live.rs 的 `fold`、`commit`），返回本次合计。这次运行没登记、没有对话编号、还没见过 cost 时是 None（不显示金额）。
/// show 是 false（--quiet）时花费当没报过：只记对话编号，记下的那一份一直带 q、金额是 0，见到新的对话才写
pub fn meter(dir: &str, id: &str, pid: i64, d: &Dict, now: f64, show: bool) -> Option<f64> {
    let (sid, total) = seen(d);
    let total = total.filter(|_| show);
    if sid.is_empty() || !live::registered(dir, pid) {
        return None;
    }
    let old = live::load(dir, id, pid);
    let (doc, mut write) = live::fold(old.as_ref(), id, pid, &sid, total.unwrap_or(0.0), Dict::new);
    let quiet = total.is_none() && old.as_ref().is_none_or(|o| o.truthy("q"));
    if quiet {
        doc.set("q", true);
    }
    write |= old.as_ref().is_some_and(|o| o.truthy("q") != quiet);
    let usd = live::commit(dir, pid, old.as_ref(), &doc, write, now);
    (!quiet).then_some(usd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict;
    use crate::py::json;

    fn d(s: &str) -> Dict {
        json::loads(s).unwrap().as_dict().unwrap()
    }

    #[test]
    fn reads_the_conversation_and_its_total() {
        assert_eq!(
            seen(&d(r#"{"conversation_id":"c-1","session_id":"x","cost":{"total_usd":0.5,"estimated":true}}"#)),
            ("c-1".into(), Some(0.5))
        );
        assert_eq!(seen(&d(r#"{"session_id":"s_2"}"#)), ("s_2".into(), None));
        assert_eq!(seen(&d(r#"{"conversation_id":"../x","cost":{"total_usd":-1}}"#)), (String::new(), None));
    }

    #[test]
    fn quiet_until_a_cost_is_seen() {
        let dir = std::env::temp_dir().join(format!("cca-agymeter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ds = dir.to_str().unwrap();
        // 不换当前的工具（t() 是整个进程共用的，并行的测试会互相影响）：记的这几步和是哪个工具无关
        // 没登记的运行：不记
        assert_eq!(meter(ds, "a1", 42, &d(r#"{"conversation_id":"c1","cost":{"total_usd":1}}"#), 1000.0, true), None);
        let mark = dict! { "v" => 1, "tool" => "agy", "id" => "a1", "pid" => 42, "started" => 1, "since" => 1.0 };
        crate::py::fs::save_json(&format!("{ds}/cli-42.json"), &crate::py::obj::V::Dict(mark), Some(0o600), false).unwrap();
        // 还没报过花费：记下起点（0），不说金额
        assert_eq!(meter(ds, "a1", 42, &d(r#"{"conversation_id":"c1"}"#), 1000.0, true), None);
        assert!(live::load(ds, "a1", 42).unwrap().truthy("q"));
        // 报了：从 0 算起（这次运行里新开的对话）
        assert_eq!(meter(ds, "a1", 42, &d(r#"{"conversation_id":"c1","cost":{"total_usd":0.25}}"#), 1001.0, true), Some(0.25));
        assert!(!live::load(ds, "a1", 42).unwrap().has("q"));
        // 换了个对话、它还没报：照样说（这次已经花了）
        assert_eq!(meter(ds, "a1", 42, &d(r#"{"conversation_id":"c2"}"#), 1002.0, true), Some(0.25));
        // 续接的对话第一次就带着以前的 $3：从 3 算起
        assert_eq!(meter(ds, "a1", 42, &d(r#"{"conversation_id":"c3","cost":{"total_usd":3}}"#), 1003.0, true), Some(0.25));
        assert_eq!(meter(ds, "a1", 42, &d(r#"{"conversation_id":"c3","cost":{"total_usd":3.5}}"#), 1004.0, true), Some(0.75));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn quiet_records_only_the_conversations() {
        use std::time::{Duration, SystemTime};
        let dir = std::env::temp_dir().join(format!("cca-agyquiet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ds = dir.to_str().unwrap();
        let mark = dict! { "v" => 1, "tool" => "agy", "id" => "a1", "pid" => 42, "started" => 1, "since" => 1.0 };
        crate::py::fs::save_json(&format!("{ds}/cli-42.json"), &crate::py::obj::V::Dict(mark), Some(0o600), false).unwrap();
        let p = live::path_of(ds, 42);
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let mtime = || std::fs::metadata(&p).unwrap().modified().unwrap();
        let convs = |j: &Dict| j.dict("s").unwrap().keys().iter().map(|k| k.to_string()).collect::<Vec<_>>();
        // 报了花费也不记金额、不说：只记下对话编号（带 q）
        assert_eq!(meter(ds, "a1", 42, &d(r#"{"conversation_id":"c1","cost":{"total_usd":0.5}}"#), 1000.0, false), None);
        let j = live::load(ds, "a1", 42).unwrap();
        assert!(j.truthy("q") && live::usd_of(&j) == 0.0 && convs(&j) == ["c1"]);
        // 同一个对话、花费又变了：不写
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(old).unwrap();
        assert_eq!(meter(ds, "a1", 42, &d(r#"{"conversation_id":"c1","cost":{"total_usd":2}}"#), 1001.0, false), None);
        assert_eq!(mtime(), old);
        // 换了对话：记上
        assert_eq!(meter(ds, "a1", 42, &d(r#"{"conversation_id":"c2","cost":{"total_usd":1}}"#), 1002.0, false), None);
        let j = live::load(ds, "a1", 42).unwrap();
        assert!(mtime() != old && j.truthy("q") && live::usd_of(&j) == 0.0 && convs(&j) == ["c1", "c2"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
