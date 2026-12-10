//! 队员这一轮停下时，宿主自动往看板上贴的 `result`（docs/dev/swarm.md「看板上有什么」），顺带记判别器的历史（route.rs 的 `record`）；
//! Codex 的队员起来时被「Hooks need review」拦住、宿主替它选了不信任时记的那一条（`untrusted`）；队员没起来时 `swarm_start` 贴的那一句（`NOT_UP`）。
//!
//! 宿主（remote/host.rs 的 `worker_tick`）在自己的线程里起这些：读会话记录、`git status` 可能要一会儿，不卡住终端的转发

use super::board::{self, Post, LEAD};
use super::git;
use super::reply::{self, Where};
use super::route;
use super::state;

/// 改了的文件最多列几个（多了写「等 N 个文件」）
const FILES_SHOWN: usize = 3;
/// 摘要在看板那一行里最多几个字（后面还要放改了的文件）
const SUMMARY_MAX: usize = 120;
/// 队员的会话没起来（`swarm_start` 先贴了判别器的结论、派的活，接着贴这一句：别的成员不用等它）
pub const NOT_UP: &str = "没起来，这件活没派出去";

/// 宿主说的这一轮
pub struct Stopped<'a> {
    /// done、failed、ask、ended
    pub state: &'a str,
    /// 出错时宿主记下的说明（通知带来的）
    pub why: &'a str,
    /// 通知带来的会话编号（找 Codex、agy 的记录用）
    pub reference: &'a str,
    /// 出错的是额度用完了（宿主照会话记录认过）
    pub limit: bool,
    /// 这一轮干了多久（秒）
    pub secs: f64,
}

/// 贴一条 `result`。done 要读它的回复：读不到、这一轮还没写完时返回 false（宿主过一会儿再起）；last 是最后一次（读不到也贴，
/// 只说做完了）。贴上了、或者不用贴（不是协作的队员了、记录没了）返回 true
pub fn post_result(id: &str, name: &str, s: &Stopped, last: bool) -> bool {
    let Some(sw) = state::load(id) else { return true };
    let Some(w) = sw.workers.iter().rev().find(|w| w.name == name) else { return true };
    let mut full = String::new();
    let text = match s.state {
        "done" => {
            let r = reply::read(&Where {
                tool: &w.tool,
                key: &w.key,
                dir: &w.dir,
                session: &w.session,
                reference: s.reference,
                marker: &reply::marker(id, name),
                since: w.since,
            });
            let r = match r {
                Some(r) if !r.open => Some(r),
                _ if !last => return false,
                _ => None,
            };
            let summary = r.as_ref().map(|r| summary_of(&r.text)).unwrap_or_default();
            if let Some(r) = r {
                full = r.text;
            }
            let mut line = if summary.is_empty() { "做完了".to_string() } else { format!("做完了：{summary}") };
            if !w.branch.is_empty() {
                if let Some(files) = git::pending(&w.dir) {
                    line.push_str(&files_text(&files));
                }
            }
            line
        }
        "failed" if s.limit => "额度用完了，停下了".to_string(),
        "failed" if !s.why.trim().is_empty() => format!("出错停下了：{}", board::one_line(s.why, SUMMARY_MAX).0),
        "failed" => "出错停下了".to_string(),
        "ask" => "在等用户确认（要人接进它的会话里答）".to_string(),
        "ended" => "结束了".to_string(),
        _ => return true,
    };
    let _ = board::post(
        id,
        &Post { by: name, tool: &w.tool, model: &w.model, kind: "result", text: &text, full: &full, ..Post::default() },
    );
    if matches!(s.state, "done" | "failed" | "ended") {
        route::record(&w.kind, &w.tool, &w.model, s.state, s.secs, false);
    }
    true
}

/// Codex 的队员起来时停在「Hooks need review」上，宿主替它选了「Continue without trusting」（决定 1）：贴给领队一句（swarm_wait 马上返回）
pub fn untrusted(id: &str, name: &str) {
    let Some(sw) = state::load(id) else { return };
    let Some(w) = sw.workers.iter().rev().find(|w| w.name == name) else { return };
    let text = "（cca 记的）Codex 起来时问「Hooks need review」：cca 替它选了 Continue without trusting（没信任过的钩子都不运行），它可能看不到看板、贴不了";
    let _ = board::post(id, &Post { by: name, tool: &w.tool, model: &w.model, kind: "post", to: LEAD, text, ..Post::default() });
}

/// 回复里的摘要：写了「摘要：」的那一行（加粗、列表的记号去掉），没写的取第一个不空的行
fn summary_of(text: &str) -> String {
    let strip = |l: &str| -> String {
        let l = l.trim().trim_start_matches(['#', '>', '-', '*', '•', ' ']).trim();
        l.replace("**", "").replace("__", "").trim().to_string()
    };
    let lines: Vec<String> = text.lines().map(strip).filter(|l| !l.is_empty()).collect();
    let tagged = lines.iter().find_map(|l| {
        ["摘要：", "摘要:", "Summary:", "summary:"].iter().find_map(|p| l.strip_prefix(p)).map(|r| r.trim().to_string())
    });
    let pick = tagged.filter(|t| !t.is_empty()).or_else(|| lines.first().cloned()).unwrap_or_default();
    board::one_line(&pick, SUMMARY_MAX).0
}

/// `git status --porcelain` 的几行 → 「；改了 a、b 等 N 个文件」（没改的是「；没改文件」）
fn files_text(lines: &[String]) -> String {
    let files: Vec<String> = lines
        .iter()
        .filter_map(|l| l.get(3..))
        .map(|p| p.rsplit(" -> ").next().unwrap_or(p).trim_matches('"').to_string())
        .filter(|p| !p.is_empty())
        .collect();
    match files.len() {
        0 => "；没改文件".to_string(),
        n if n > FILES_SHOWN => format!("；改了 {} 等 {n} 个文件", files[..FILES_SHOWN].join("、")),
        _ => format!("；改了 {}", files.join("、")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summaries() {
        assert_eq!(summary_of("**摘要：** parse() 改成返回 Result\n\n细节……"), "parse() 改成返回 Result");
        assert_eq!(summary_of("\n## 做完了\n- 改了 a"), "做完了");
        assert_eq!(summary_of("好的。\n摘要: 都过了"), "都过了");
        assert_eq!(summary_of(""), "");
        assert_eq!(summary_of(&"长".repeat(300)).chars().count(), SUMMARY_MAX);
    }

    #[test]
    fn changed_files() {
        let l = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(files_text(&[]), "；没改文件");
        assert_eq!(files_text(&l(&[" M src/a.rs", "?? b.txt"])), "；改了 src/a.rs、b.txt");
        assert_eq!(files_text(&l(&["R  old.rs -> new.rs"])), "；改了 new.rs");
        assert_eq!(files_text(&l(&[" M a", " M b", " M c", " M d", " M e"])), "；改了 a、b、c 等 5 个文件");
    }
}
