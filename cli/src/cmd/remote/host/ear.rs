//! 会话里的程序现在怎么样：在干活、停着、停下来等你。没有人看着的会话照它认：定时任务的（job.rs 的 `Track`）、协作的队员（host.rs 的 `Worker`）。
//! 两处说的合起来（[`Ear`]），只照听到的算，不碰文件：
//! - 程序自己往终端里报的（[`Sign`]）：Claude Code 终端标题前面的记号（干活时 ◐ ◑ 来回换，停着是 ✳：停在确认框上也是停着），Codex、Antigravity 的
//!   OSC 7501（agy 要 `AGY_CLI_OSC7501=on`，bash 的 `agy_env` 给这两种会话带着）；
//! - 三种工具的钩子推给宿主的通知带着的 `kind`、`ref`（`NOTIFY_REQ`，host.rs 的 `note_kind`）：Claude Code、agy 的做完了、出错了、在等你照它，Codex
//!   的照它自己报的。程序还说在干活的先留着，停下来才算：Claude Code 的 Stop 钩子跑着时（用户自己的钩子可能很久，也可能让它接着做）标题还是干活的
//!   样子。
//!
//! 只看记号是哪一种，不看它动不动：终端不在前面、用户设了减少动画时 Claude Code 的记号停在 ◐ 上不换，照样在干活（2.1.358 实测），停下来才换成 ✳。

use super::super::vt::{osc_state_by, osc_title, Class, Part, Seg};

/// 程序自己报的
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Sign {
    Busy,
    /// 停着（Claude Code：做完了、还没开始、停在确认框上，分不出来）
    Idle,
    /// 停下来等你（OSC 7501 的 blocked）
    Asks,
    /// Codex 的 done、error（agy 的 done 一轮中途也会报，照停着算，做完了照它的通知）
    Done,
    Failed,
    /// 说了，但不认识（Claude Code 的标题没有记号，或者以后换了别的）：在不在干活不知道，照它的钩子说的
    Other,
}

/// Claude Code 终端标题（hook.rs 的 `claude_topic`）前面的记号；标题是空的（退出时）不算
fn claude_sign(title: &str) -> Option<Sign> {
    let mark = title.split_whitespace().next()?;
    Some(match mark.trim_end_matches('\u{fe0f}') {
        // 只能用 ASCII 时是 > 和 *
        "\u{25d0}" | "\u{25d1}" | "\u{25d2}" | "\u{25d3}" | ">" => Sign::Busy,
        "\u{2733}" | "*" => Sign::Idle,
        _ => Sign::Other,
    })
}

/// Codex、agy 报的那个词
fn osc_sign(tool: &str, seq: &[u8]) -> Option<Sign> {
    let codex = tool == "codex";
    Some(match osc_state_by(seq, if codex { "codex" } else { "antigravity" })? {
        "working" => Sign::Busy,
        "blocked" => Sign::Asks,
        "done" if codex => Sign::Done,
        "error" if codex => Sign::Failed,
        _ => Sign::Idle,
    })
}

/// 会话的一段输出里程序报的；不是在报的是 None
pub(super) fn sign_of(tool: &str, seg: Seg, bytes: &[u8]) -> Option<Sign> {
    if seg.class != Class::Effect || seg.part != Part::Whole {
        return None;
    }
    match tool {
        "claude" => osc_title(bytes).and_then(|t| claude_sign(&t)),
        tool => osc_sign(tool, bytes),
    }
}

/// 该变成什么了：`working`、`done`、`ask`、`failed`，和那一句
pub(super) type Now = (&'static str, String);

#[derive(Default)]
pub(super) struct Ear {
    /// 程序上一次报的；没报过是 None
    sign: Option<Sign>,
    /// 钩子说了（做完了、在等你、出错了），程序还说在干活：停下来才算
    hold: Option<Now>,
}

impl Ear {
    pub(super) fn idle(&self) -> bool {
        self.sign == Some(Sign::Idle)
    }

    /// 知道它在不在干活：报过，报的也认识
    pub(super) fn knows(&self) -> bool {
        !matches!(self.sign, None | Some(Sign::Other))
    }

    /// 程序报的。返回变了没有，变了的该算什么（没有要改的是 None）
    pub(super) fn sign(&mut self, s: Sign) -> (bool, Option<Now>) {
        let was = self.sign.replace(s);
        if was == Some(s) {
            return (false, None);
        }
        let now = match s {
            Sign::Busy => {
                self.hold = None;
                Some(("working", String::new()))
            }
            // 等着你的收起来了、又没接着干（按 Esc 不答了）：这一轮停在这里
            Sign::Idle => self.hold.take().or_else(|| (was == Some(Sign::Asks)).then(|| ("done", String::new()))),
            Sign::Other => self.hold.take(),
            Sign::Asks => {
                let why = self.hold.take().filter(|(k, _)| *k == "ask").map(|(_, w)| w).unwrap_or_default();
                Some(("ask", why))
            }
            Sign::Done | Sign::Failed => {
                self.hold = None;
                Some((if s == Sign::Done { "done" } else { "failed" }, String::new()))
            }
        };
        (true, now)
    }

    /// 钩子说的：done、ask、failed。该算什么；程序还说在干活的先留着，是 None
    pub(super) fn told(&mut self, kind: &'static str, why: String) -> Option<Now> {
        if self.sign == Some(Sign::Busy) {
            self.hold = Some((kind, why));
            return None;
        }
        Some((kind, why))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_programs_say() {
        assert_eq!(claude_sign("\u{25d0} 修登录"), Some(Sign::Busy));
        assert_eq!(claude_sign("\u{25d1} Claude Code"), Some(Sign::Busy));
        assert_eq!(claude_sign("\u{2733} Claude Code"), Some(Sign::Idle));
        assert_eq!(claude_sign("\u{2733}\u{fe0f} x"), Some(Sign::Idle));
        assert_eq!((claude_sign("> x"), claude_sign("* x")), (Some(Sign::Busy), Some(Sign::Idle)));
        assert_eq!(
            (claude_sign("Claude Code"), claude_sign("\u{2b22} x"), claude_sign(" ")),
            (Some(Sign::Other), Some(Sign::Other), None)
        );
        let osc = |tool: &str, body: &str| osc_sign(tool, format!("\x1b]7501;{body}\x07").as_bytes());
        assert_eq!(osc("codex", "state=working:app=codex"), Some(Sign::Busy));
        assert_eq!(osc("codex", "state=blocked:app=codex:kind=permission"), Some(Sign::Asks));
        assert_eq!(osc("codex", "state=done:app=codex"), Some(Sign::Done));
        assert_eq!(osc("codex", "state=error:app=codex"), Some(Sign::Failed));
        assert_eq!(osc("codex", "state=done:app=antigravity"), None, "里面套着的别的程序报的");
        assert_eq!(osc("agy", "state=working:app=antigravity"), Some(Sign::Busy));
        assert_eq!(osc("agy", "state=done:app=antigravity:msg=TEFC"), Some(Sign::Idle), "一轮中途也会报 done");
        assert_eq!(osc("agy", "?"), None);
    }

    /// 走到哪一步：报的、钩子说的一个个来，每一步该算什么
    fn steps(e: &mut Ear, all: &[(Result<Sign, &'static str>, Option<&'static str>)]) {
        for (i, (what, want)) in all.iter().enumerate() {
            let got = match what {
                Ok(s) => e.sign(*s).1,
                Err(kind) => e.told(kind, String::new()),
            };
            assert_eq!(got.map(|(state, _)| state), *want, "第 {i} 步");
        }
    }

    #[test]
    fn both_together() {
        // Claude Code：停在确认框上、答了接着干、Stop 钩子说完了标题还在转
        let mut e = Ear::default();
        steps(
            &mut e,
            &[
                (Ok(Sign::Idle), None),
                (Ok(Sign::Busy), Some("working")),
                (Ok(Sign::Idle), None),
                (Err("ask"), Some("ask")),
                (Ok(Sign::Busy), Some("working")),
                (Err("done"), None),
                (Ok(Sign::Busy), None),
                (Ok(Sign::Idle), Some("done")),
                (Ok(Sign::Idle), None),
            ],
        );
        // Codex：按 Esc 不答了；出错了
        let asks = [(Ok(Sign::Busy), Some("working")), (Ok(Sign::Asks), Some("ask")), (Ok(Sign::Idle), Some("done"))];
        steps(&mut Ear::default(), &asks);
        steps(
            &mut Ear::default(),
            &[(Ok(Sign::Busy), Some("working")), (Ok(Sign::Failed), Some("failed")), (Ok(Sign::Idle), None)],
        );
        // 先说要问什么、再报停下来等你，反过来也行
        let mut e = Ear::default();
        e.sign(Sign::Busy);
        assert_eq!(e.told("ask", "运行：rm".into()), None);
        assert_eq!(e.sign(Sign::Asks).1, Some(("ask", "运行：rm".into())));
        assert_eq!(e.told("ask", "改文件：a".into()), Some(("ask", "改文件：a".into())));
        // 没有记号的（终端标题关了）：当场算
        assert_eq!(Ear::default().told("done", "好了".into()), Some(("done", "好了".into())));
    }

    #[test]
    fn marks_nobody_knows() {
        // 停着的样子换了：钩子说的马上算，不算停着（不然停久了当它做完了）；认得的又来了照旧
        let mut e = Ear::default();
        steps(
            &mut e,
            &[
                (Ok(Sign::Busy), Some("working")),
                (Err("done"), None),
                (Ok(Sign::Other), Some("done")),
                (Err("ask"), Some("ask")),
                (Ok(Sign::Busy), Some("working")),
                (Ok(Sign::Other), None),
            ],
        );
        assert!(!e.idle());
        // 一直停在同一个记号上（终端不在前面）：还在干活
        let mut e = Ear::default();
        steps(&mut e, &[(Ok(Sign::Busy), Some("working")), (Err("done"), None), (Ok(Sign::Busy), None)]);
        assert_eq!(e.sign(Sign::Idle).1.map(|(s, _)| s), Some("done"));
    }
}
