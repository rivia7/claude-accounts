//! 队员这一轮停下时，宿主自动往看板上贴的 `result`（docs/dev/swarm.md「看板上有什么」），顺带记判别器的历史（route.rs 的 `record`）；
//! Codex 的队员起来时被「Hooks need review」拦住、宿主替它选了不信任时记的那一条（`untrusted`）；队员没起来时 `swarm_start` 贴的那一句（`NOT_UP`）。
//!
//! 宿主（remote/host.rs 的 `worker_tick`）在自己的线程里起这些：读会话记录、`git status` 可能要一会儿，不卡住终端的转发

use super::board::{self, Post, LEAD};
use super::git;
use super::reply::{self, Flag};
use super::route;
use super::state;

/// 改了的文件最多列几个（多了写「等 N 个文件」）
const FILES_SHOWN: usize = 3;
/// 摘要在看板那一行里最多几个字（后面还要放改了的文件）
const SUMMARY_MAX: usize = 120;
/// 这一轮是用户打断的（`Reply::cut`）
pub const CUT: &str = "没做完：用户打断了它（按了 Esc，或者在确认框上选了不许）";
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
    let marker = reply::marker(id, name);
    let at = reply::at(w, s.reference, &marker);
    let mut full = String::new();
    // 被 Claude 的 safeguards 拦下（只有 Claude Code 的记录有）：做完的照读到的回复，停下等人选的、出错的另读一次
    let mut flag: Option<Flag> = None;
    let mut cut = false;
    let text = match s.state {
        "done" => {
            let r = match reply::read(&at) {
                Some(r) if !r.open => Some(r),
                _ if !last => return false,
                _ => None,
            };
            flag = r.as_ref().and_then(|r| r.flag.clone());
            let room = SUMMARY_MAX.saturating_sub(flag.as_ref().map_or(0, |f| f.said().chars().count()));
            let summary = r.as_ref().map(|r| summary_of(&r.text, room)).unwrap_or_default();
            if let Some(r) = r {
                (full, cut) = (r.text, r.cut);
            }
            let mut line = match summary.is_empty() {
                _ if cut => CUT.to_string(),
                true => "做完了".to_string(),
                false => format!("做完了：{summary}"),
            };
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
    if w.tool == "claude" && matches!(s.state, "ask" | "failed") {
        flag = reply::read(&at).and_then(|r| r.flag);
    }
    let text = match &flag {
        Some(f) if s.state == "ask" && f.paused => format!("{}（要人接进它的会话里选）：{SWITCH_TOOLS}", f.said()),
        Some(f) => format!("{}；{text}", f.said()),
        None => text,
    };
    let _ = board::post(
        id,
        &Post { by: name, tool: &w.tool, model: &w.model, kind: "result", text: &text, full: &full, ..Post::default() },
    );
    // 被用户打断的说不上做得好不好：判别器不记
    if matches!(s.state, "done" | "failed" | "ended") && !cut {
        route::record(&w.kind, &w.tool, &w.model, s.state, s.secs, false);
    }
    if let Some(f) = &flag {
        route::record_flag(id, name, &w.kind, &w.tool, &w.model, &f.category, &f.id);
    }
    true
}

/// 被 Claude 的 safeguards 拦下、停下等人选时给的办法（看板上那一条、swarm_wait 的 hint）
pub const SWITCH_TOOLS: &str = "这件活可以换 ChatGPT、Gemini 的队员做";

/// Codex 的队员起来时停在「Hooks need review」上，宿主替它选了「Continue without trusting」（决定 1）：贴给领队一句（swarm_wait 马上返回）
pub fn untrusted(id: &str, name: &str) {
    let Some(sw) = state::load(id) else { return };
    let Some(w) = sw.workers.iter().rev().find(|w| w.name == name) else { return };
    let text = "（cca 记的）Codex 起来时问「Hooks need review」：cca 替它选了 Continue without trusting（没信任过的钩子都不运行），它可能看不到看板、贴不了";
    let _ = board::post(id, &Post { by: name, tool: &w.tool, model: &w.model, kind: "post", to: LEAD, text, ..Post::default() });
}

/// 回复里的摘要：写了「摘要：」的那一行（加粗、列表的记号去掉），没写的取第一个不空的行
fn summary_of(text: &str, max: usize) -> String {
    let strip = |l: &str| -> String {
        let l = l.trim().trim_start_matches(['#', '>', '-', '*', '•', ' ']).trim();
        l.replace("**", "").replace("__", "").trim().to_string()
    };
    let lines: Vec<String> = text.lines().map(strip).filter(|l| !l.is_empty()).collect();
    let tagged = lines.iter().find_map(|l| {
        ["摘要：", "摘要:", "Summary:", "summary:"].iter().find_map(|p| l.strip_prefix(p)).map(|r| r.trim().to_string())
    });
    let pick = tagged.filter(|t| !t.is_empty()).or_else(|| lines.first().cloned()).unwrap_or_default();
    board::one_line(&pick, max).0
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
        assert_eq!(summary_of("**摘要：** parse() 改成返回 Result\n\n细节……", SUMMARY_MAX), "parse() 改成返回 Result");
        assert_eq!(summary_of("\n## 做完了\n- 改了 a", SUMMARY_MAX), "做完了");
        assert_eq!(summary_of("好的。\n摘要: 都过了", SUMMARY_MAX), "都过了");
        assert_eq!(summary_of("", SUMMARY_MAX), "");
        assert_eq!(summary_of(&"长".repeat(300), SUMMARY_MAX).chars().count(), SUMMARY_MAX);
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
