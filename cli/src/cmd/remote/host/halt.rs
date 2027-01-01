//! 停下来了、通知却没说是怎么停的（没有人看着的会话：定时任务的 job.rs，协作的队员 host.rs 的 `Worker`）：照它的会话记录最后那几条看
//! （swarm/reply.rs 的 `halt`）。
//! - 你打断了它：按了 Esc，在确认框上选了「不许」。Claude Code 这时候什么钩子都不发，停在确认框上时标题本来就是停着的样子；Codex 做到一半被打断
//!   只报停着。不认的话会一直算在等你、在干活。一个字都还没回就按 Esc 的，那句话退回输入框里，记录里什么都没有：认不出来，照停了很久的算；
//! - 停在确认框上，却没有钩子来说：你的设置里关了钩子（`disableAllHooks`）的 Claude Code。

use super::ear::Ear;
use crate::cmd::swarm::reply::{self, Halt};
use std::time::SystemTime;

/// 刚停下的先等这么久（秒）：这一轮的最后几条可能还没写进去，看到的是上一轮的
const SETTLE: f64 = 2.0;
/// 隔这么久看一眼
const EVERY: f64 = 1.0;
/// 停着、有个工具一直没有结果，这么久了也没人来说（有钩子的，框一出来它就说了）：当它在等你确认。最多等到 `Pause::quiet` 的一半
const ASKED: f64 = 60.0;

/// 停在哪了
pub(super) const ON_ASK: &str = "停在确认上";
pub(super) const ON_START: &str = "打开了，但一直没开始做，停在";

/// 停在哪了，后面接屏幕上最后几行（屏幕上还什么都没有的不接）
pub(super) fn said(at: &str, lines: &str) -> String {
    if lines.is_empty() {
        return at.trim_end_matches("，停在").to_string();
    }
    format!("{at}：\n{lines}")
}

/// 写成一行（通知里、给领队看的）
pub(super) fn in_line(said: &str) -> String {
    said.replacen("：\n", "：", 1).replace('\n', " ")
}

/// 会话现在的样子
pub(super) struct Pause<'a> {
    pub(super) tool: &'a str,
    pub(super) ear: &'a Ear,
    /// 算到哪一步了
    pub(super) state: &'a str,
    /// 交进去的那句话开始做了（没开始的，记录里说的是上一轮）
    pub(super) began: bool,
    /// 程序报停着多久了，屏幕多久没动了（秒，醒着的时间）
    pub(super) idle: f64,
    pub(super) still: f64,
    /// 停着这么久、看不出来是怎么停的，就当它做完了
    pub(super) quiet: f64,
    /// 会话记录的编号（通知带来的，没来是空的）
    pub(super) reference: &'a str,
}

#[derive(Default)]
pub(super) struct Look {
    /// 下一次看的时候（monotonic）
    at: f64,
    /// 会话记录的编号，它是哪一份（找到了就记着；换了对话的编号跟着变）
    file: Option<(String, String)>,
    /// 上一次看的时候它多大、什么时候改的，看出来的
    seen: Option<((u64, Option<SystemTime>), Option<Halt>)>,
}

impl Look {
    /// 停在哪了；没到看的时候、看不出来、它自己已经说了的是 None。find：会话记录是哪一份
    pub(super) fn halt(&mut self, now: f64, p: &Pause, find: impl FnOnce() -> Option<String>) -> Option<Halt> {
        // 在不在干活不知道的（0.172.0 以前的 Codex 什么都不报）看屏幕
        let rest = match (p.ear.idle(), p.ear.knows()) {
            (true, _) if p.began => p.idle,
            (_, false) => p.still,
            _ => return None,
        };
        if !matches!(p.state, "working" | "ask") || rest < SETTLE || now < self.at {
            return None;
        }
        self.at = now + EVERY;
        if self.file.as_ref().is_none_or(|(was, _)| was != p.reference) {
            (self.file, self.seen) = (find().map(|f| (p.reference.to_string(), f)), None);
        }
        let (_, file) = self.file.as_ref()?;
        let m = std::fs::metadata(file).ok()?;
        let stamp = (m.len(), m.modified().ok());
        // 没变过的不再读
        if self.seen.is_none_or(|(was, _)| was != stamp) {
            self.seen = Some((stamp, reply::halt(p.tool, file)));
        }
        let found = self.seen.and_then(|(_, h)| h)?;
        let silent = p.state == "working" && p.ear.idle() && rest >= ASKED.min(p.quiet / 2.0);
        (found == Halt::Cut || silent).then_some(found)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::ear::Sign;
    use super::*;

    #[test]
    fn where_it_stopped() {
        assert_eq!([said(ON_START, "1"), said(ON_ASK, "1")], ["打开了，但一直没开始做，停在：\n1", "停在确认上：\n1"]);
        assert_eq!([said(ON_START, ""), said(ON_ASK, "")], ["打开了，但一直没开始做", "停在确认上"]);
        assert_eq!(in_line(&said(ON_ASK, "1. 是\n2. 否")), "停在确认上：1. 是 2. 否");
    }

    #[test]
    fn looks_only_when_it_has_to() {
        let dir = std::env::temp_dir().join(format!("cca-halt-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.jsonl");
        let (path, put) = (file.to_str().unwrap().to_string(), |s: &str| std::fs::write(&file, s).unwrap());
        let call = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash"}]}}"#;
        let cut = r#"{"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]}}"#;
        let (mut ear, mut look) = (Ear::default(), Look::default());
        ear.sign(Sign::Idle);
        fn at<'a>(ear: &'a Ear, state: &'a str, idle: f64) -> Pause<'a> {
            Pause { tool: "claude", ear, state, began: true, idle, still: 0.0, quiet: 1800.0, reference: "" }
        }
        let find = || Some(path.clone());
        assert_eq!(look.halt(10.0, &at(&ear, "ask", 5.0), || None), None, "还找不到会话记录");
        put(&format!("{call}\n"));
        assert_eq!(look.halt(10.5, &at(&ear, "working", 99.0), find), None, "隔一秒才看一眼");
        assert_eq!(look.halt(11.0, &at(&ear, "working", ASKED - 1.0), find), None, "钩子也许马上就来说");
        assert_eq!(look.halt(12.0, &at(&ear, "ask", 99.0), find), None, "已经在等你了");
        assert_eq!(look.halt(13.0, &at(&ear, "working", ASKED), find), Some(Halt::Asks));
        put(&format!("{call}\n{cut}\n"));
        assert_eq!(look.halt(14.0, &at(&ear, "ask", 1.0), || None), None, "刚停下：可能还没写完");
        assert_eq!(look.halt(14.0, &at(&ear, "ask", 9.0), || None), Some(Halt::Cut), "记着是哪一份，变了再读");
        assert_eq!(look.halt(15.0, &at(&ear, "done", 9.0), || None), None);
        // 又交进去一句、还没开始做：记录里的是上一轮的
        assert_eq!(look.halt(15.0, &Pause { began: false, ..at(&ear, "working", 9.0) }, || None), None);
        ear.sign(Sign::Busy);
        assert_eq!(look.halt(15.0, &at(&ear, "working", 9.0), || None), None, "在干活");
        // 在不在干活不知道的：屏幕也停着才看，只认打断
        let quiet = Ear::default();
        assert_eq!(look.halt(16.0, &at(&quiet, "working", 9.0), || None), None);
        assert_eq!(look.halt(16.0, &Pause { still: 9.0, began: false, ..at(&quiet, "working", 0.0) }, || None), Some(Halt::Cut));
        put(&format!("{call}\n"));
        assert_eq!(look.halt(17.0, &Pause { still: 99.0, ..at(&quiet, "working", 99.0) }, || None), None);
        // 换了对话：不再看原来那一份
        assert_eq!(look.halt(18.0, &Pause { reference: "x", still: 9.0, ..at(&quiet, "ask", 9.0) }, || None), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
