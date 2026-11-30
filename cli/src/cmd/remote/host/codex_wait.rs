//! Codex 在等你的通知先压着，等它真的停下来等你一会儿了才推（host.rs 的 `osc_note`、`codex_tick`）。
//!
//! 宿主让 Codex 不管终端在不在前台都写这几种通知（codex.rs 的 `CODEX_NOTIFY_TUI`：手机上也要收到）。可 Codex 要你确认、问你的
//! 时候别的活照样在干，一条条当场就推、就弹：人就在终端前、马上答了的也推，一会儿一条。Codex（0.172.0 起）还往终端里报自己的
//! 状态（OSC 7501，vt.rs 的 `osc_state`：在干活、停下来等你、不干活了），宿主照它来：
//! - 要你确认的（`Until::Blocked`）：Codex 报「停下来等你」满 `CODEX_NOTE_WAIT` 秒才推，这之前它又干上活了（答了）、
//!   不干活了（答过了、这一轮做完了、退出了）就不推；
//! - 批准计划、问你的、认不出的（`Until::Idle`）：Codex 不干活满这么久才推，这之前又干上活了就不推。问你的：计划模式里的提问
//!   它报停下来等你；异步的提问它一边问一边接着干，这一轮做完了还没人答报的也只是做完了（不是停下来等你）；
//! - 有人打字（启动它的终端、接入方：vt.rs 的 `typing`）：人就在跟前。要你确认的从这时起重新算（答了它会接着干活）；
//!   别的几种不推了：答了 Codex 也不一定接着干活（计划选了不实施、异步的提问答了），看不出来，打了字就是看到了；
//! - 一段等（Codex 的状态没变、没人打字）只推一条：推过以后再来的不推。压着的时候又来一条：换成新来的这一条，还从先来的那一条
//!   算起（一条接一条来时不至于一直推不出去）；
//! - Codex 一轮做完了（notify 推来「做完了」；它和这一轮的最后一帧谁先到说不准，宿主最多等 `DONE_SETTLE`）时还压着批准计划、
//!   问你的：「做完了」咽下（`absorbs_done`：host.rs 回 `NOTIFIED`，钩子也不弹），到点推压着的这一条，一件事一条。
//!
//! 没报过状态的 Codex（旧版本；老的 VTE 终端里它也不报）照旧：认出来当场推。

use super::super::hook::Until;
use super::super::vt::ProgramState;

/// Codex 停下来等你这么久（秒）还是这样才推（和 agy 的 `AGY_ASK_WAIT` 一样：这中间答了的，人就在终端前面）。
/// 测试里用 `CCA_CODEX_NOTE_WAIT` 调短
pub const CODEX_NOTE_WAIT: f64 = 6.0;

pub struct Wait<T> {
    /// 等多久（秒）
    wait: f64,
    /// Codex 报的状态；没报过是 None：通知不压
    state: Option<ProgramState>,
    /// 这个状态从什么时候起
    entered: f64,
    /// 从什么时候起不在干活（停下来等你、不干活了之间换来换去不算）
    stopped: f64,
    /// 最近一次有人打字
    typed: f64,
    /// 这一段等已经推过一条了
    told: bool,
    held: Option<Held<T>>,
}

struct Held<T> {
    what: T,
    until: Until,
    /// 这一回压着的头一条什么时候来的
    at: f64,
    /// 压着以后 Codex 等过你没有：等过又不等了是答了，不推
    met: bool,
}

impl<T> Wait<T> {
    pub fn new(wait: f64) -> Self {
        Wait { wait, state: None, entered: 0.0, stopped: 0.0, typed: f64::NEG_INFINITY, told: false, held: None }
    }

    /// until 这一种现在算不算在等你；算的话从什么时候起
    fn since(&self, until: Until) -> Option<f64> {
        match (self.state?, until) {
            (ProgramState::Blocked, Until::Blocked) => Some(self.entered),
            (ProgramState::Blocked | ProgramState::Idle, Until::Idle) => Some(self.stopped),
            _ => None,
        }
    }

    /// 认出了一条通知。返回的是要当场推的（Codex 没报过状态）；压着的、这一段等推过了不推的是 None
    pub fn note(&mut self, what: T, until: Until, now: f64) -> Option<T> {
        if self.state.is_none() {
            return Some(what);
        }
        let met = self.since(until).is_some();
        if met && self.told {
            return None;
        }
        let at = self.held.as_ref().map_or(now, |h| h.at);
        self.held = Some(Held { what, until, at, met });
        None
    }

    /// Codex 报了状态（和上一次一样的不算变：做完了、空闲都是 `Idle`）
    pub fn state(&mut self, s: ProgramState, now: f64) {
        let was = self.state.replace(s);
        if was == Some(s) {
            return;
        }
        self.entered = now;
        if s != ProgramState::Working && was.is_none_or(|w| w == ProgramState::Working) {
            self.stopped = now;
        }
        self.told = false;
        let Some((until, met)) = self.held.as_ref().map(|h| (h.until, h.met)) else { return };
        if self.since(until).is_some() {
            if let Some(h) = self.held.as_mut() {
                h.met = true;
            }
        } else if met || (until == Until::Blocked && s == ProgramState::Idle) {
            self.held = None;
        }
    }

    /// 有人打了字：人就在跟前。压着的要你确认的从这时起重新算，别的几种不推了（看到了）；这一段等也重新算（之后再来的、
    /// 没人理的照样推）
    pub fn typed(&mut self, now: f64) {
        self.typed = now;
        self.told = false;
        if self.held.as_ref().is_some_and(|h| h.until == Until::Idle) {
            self.held = None;
        }
    }

    /// Codex 报过自己的状态没有：没报过的通知当场推，notify 推来的「做完了」也不等（host.rs 的 `done_tick`）
    pub fn reports(&self) -> bool {
        self.state.is_some()
    }

    /// Codex 一轮做完了的那一条（notify 推来的「做完了」，宿主等这一轮的最后一帧再问：host.rs 的 `done_tick`）要不要咽下：
    /// Codex 已经不干活了、还压着一条批准计划、问你的（`Until::Idle`）——这一轮停在等你决定上，到点推压着的那一条就够了，
    /// 不然先「做完了」、6 秒后再来一条（一件事两条）。咽下以后照旧：没人理到点推，有人打了字（看到了）不推
    pub fn absorbs_done(&self) -> bool {
        self.state.is_some_and(|s| s != ProgramState::Working) && self.held.as_ref().is_some_and(|h| h.until == Until::Idle)
    }

    /// 压着的那一条什么时候到点（Codex 现在不算在等你的：没有）
    pub fn deadline(&self) -> Option<f64> {
        let h = self.held.as_ref()?;
        Some(self.since(h.until)?.max(h.at).max(self.typed) + self.wait)
    }

    /// 到点了的那一条（拿走；这一段等算推过了）
    pub fn due(&mut self, now: f64) -> Option<T> {
        if !self.deadline().is_some_and(|d| now >= d) {
            return None;
        }
        self.told = true;
        self.held.take().map(|h| h.what)
    }

    /// 客户端退出了：压着的不要了
    pub fn clear(&mut self) {
        self.held = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ProgramState::{Blocked, Idle, Working};

    /// 要你确认的；批准计划、问你的、认不出的
    const ASK: Until = Until::Blocked;
    const PLAN: Until = Until::Idle;

    #[derive(Clone, Copy, Debug)]
    enum Ev {
        State(ProgramState),
        Note(u32, Until),
        Typed,
    }
    use Ev::{Note, State, Typed};

    /// 时间都是 0.25 秒的整数倍。每一格先看到点了没有（宿主每一轮先看），再收这一格的事：推出去的 (什么时候, 哪一条)
    fn run(evs: &[(f64, Ev)], end: f64) -> Vec<(f64, u32)> {
        let mut w = Wait::new(6.0);
        let mut out = Vec::new();
        for k in 0..=(end * 4.0) as u32 {
            let t = f64::from(k) / 4.0;
            out.extend(w.due(t).map(|id| (t, id)));
            for (_, ev) in evs.iter().filter(|(at, _)| *at == t) {
                match *ev {
                    State(s) => w.state(s, t),
                    Note(id, until) => out.extend(w.note(id, until, t).map(|id| (t, id))),
                    Typed => w.typed(t),
                }
            }
        }
        out
    }

    #[test]
    fn when_codex_waiting_is_told() {
        assert_eq!(run(&[(0.0, Note(1, ASK)), (1.0, Note(2, PLAN))], 20.0), [(0.0, 1), (1.0, 2)], "没报过状态：当场推");
        // Codex 先写通知、同一帧（或下一帧）才报停下来等你
        let ask = [(0.0, State(Working)), (1.0, Note(1, ASK)), (1.25, State(Blocked))];
        assert_eq!(run(&[&ask[..], &[(3.0, State(Working))]].concat(), 30.0), [], "确认得快：不推");
        assert_eq!(run(&[&ask[..], &[(7.0, State(Working))]].concat(), 30.0), [], "停下来等你不到 6 秒：不推");
        assert_eq!(run(&ask, 30.0), [(7.25, 1)], "没人理：停下来等你满 6 秒推");
        assert_eq!(
            run(&[&ask[..], &[(4.0, Note(2, ASK)), (9.0, Note(3, ASK)), (20.0, Note(4, PLAN))]].concat(), 30.0),
            [(7.25, 2)],
            "压着的时候又来一条：推新来的，还从头一条算起；推过以后同一段等里再来的不推"
        );
        assert_eq!(
            run(&[&ask[..], &[(5.0, Typed), (12.0, Note(2, ASK)), (15.0, Typed), (16.0, Note(3, ASK))]].concat(), 40.0),
            [(11.0, 1), (22.0, 3)],
            "有人打字从打字起重新算；推过以后有人打过字，再来的照样推"
        );
        assert_eq!(
            run(&[&ask[..], &[(7.0, State(Working)), (8.0, Note(2, ASK)), (8.0, State(Blocked))]].concat(), 30.0),
            [(14.0, 2)],
            "答了一个、又来一个：重新算"
        );
        // 异步的提问：一边问一边干，这一轮做完了报的是 done（没人答也是），答没答它不报
        let question = [(0.0, State(Working)), (1.0, Note(1, PLAN)), (20.0, State(Idle))];
        assert_eq!(run(&question, 40.0), [(26.0, 1)], "做完了没人理：不干活满 6 秒推");
        assert_eq!(run(&[&question[..], &[(5.0, Typed)]].concat(), 40.0), [], "干着活的时候有人打了字（答了、看到了）：不推");
        assert_eq!(run(&[&question[..], &[(23.0, Typed)]].concat(), 40.0), [], "做完了以后有人打字：不推");
        assert_eq!(run(&[&question[..], &[(22.0, State(Working))]].concat(), 40.0), [], "又干上活了（答了，接着干）：不推");
        // 批准计划：这一轮做完了才问（不算停下来等你）
        let plan = [(0.0, State(Working)), (10.0, Note(1, PLAN)), (10.0, State(Idle))];
        assert_eq!(run(&plan, 30.0), [(16.0, 1)]);
        assert_eq!(run(&[&plan[..], &[(13.0, State(Working))]].concat(), 30.0), [], "又干上活了：不推");
        assert_eq!(run(&[&plan[..], &[(12.0, Typed)]].concat(), 30.0), [], "有人打了字（选了不实施：还是不干活）：不推");
        assert_eq!(run(&[&plan[..], &[(12.0, State(Idle))]].concat(), 30.0), [(16.0, 1)], "做完了 → 空闲：都是不干活，不算变");
        assert_eq!(run(&[&plan[..], &[(12.0, State(Blocked))]].concat(), 30.0), [(16.0, 1)], "不干活 → 停下来等你：照样不干活");
        assert_eq!(
            run(&[(0.0, State(Idle)), (1.0, Note(1, ASK)), (2.0, State(Working)), (10.0, State(Blocked))], 30.0),
            [(16.0, 1)],
            "空闲时来的确认：干着活还压着，停下来等你了再算"
        );
        let mut w = Wait::new(6.0);
        w.state(Working, 0.0);
        assert_eq!(w.note(1, ASK, 1.0), None);
        w.state(Blocked, 1.0);
        assert_eq!(w.deadline(), Some(7.0));
        w.clear();
        assert_eq!((w.deadline(), w.due(100.0)), (None, None), "客户端退出了：压着的不要了");
    }

    #[test]
    fn done_while_a_decision_waits() {
        let mut w = Wait::new(6.0);
        assert!(!w.reports(), "没报过状态：宿主不等");
        w.state(Working, 0.0);
        assert!(w.reports());
        assert!(!w.absorbs_done(), "什么都没压着");
        assert_eq!(w.note(1, PLAN, 10.0), None);
        assert!(!w.absorbs_done(), "还在干活：不是这一轮做完了");
        w.state(Idle, 10.0);
        assert!(w.absorbs_done(), "批准计划和做完了同一帧：「做完了」咽下");
        assert_eq!(w.due(16.0), Some(1), "到点照推压着的那一条");
        assert!(!w.absorbs_done(), "推过了：不再咽");
        let mut w = Wait::new(6.0);
        w.state(Working, 0.0);
        assert_eq!(w.note(1, PLAN, 1.0), None, "异步的提问：一边问一边干");
        w.state(Idle, 20.0);
        assert!(w.absorbs_done());
        w.typed(21.0);
        assert!(!w.absorbs_done(), "有人打了字（看到了）：压着的不要了，也不咽");
        let mut w = Wait::new(6.0);
        w.state(Working, 0.0);
        assert_eq!(w.note(1, ASK, 1.0), None);
        w.state(Blocked, 1.0);
        assert!(!w.absorbs_done(), "要你确认的停在 blocked：这一轮没做完");
        let mut w = Wait::new(6.0);
        assert_eq!(w.note(1, PLAN, 0.0), Some(1));
        assert!(!w.absorbs_done(), "没报过状态的 Codex：当场推了，不咽");
    }

    /// 随机的时间线：和一份照着规矩一格格算的（往回翻状态变过的记录找「从什么时候起在等」，每格看到没到点）对照，
    /// 再直接查推出去的每一条：之前满 6 秒一直在等、没人打字，上一次推了以后头一条来了满 6 秒；两条之间状态变过或者有人
    /// 打过字。时间线完了以后再空等一阵：在等的都推出去了
    #[test]
    fn against_a_step_by_step_model() {
        const W: usize = 24; // 6 秒 = 24 格
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut rnd = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let waiting = |s: Option<ProgramState>, u: Until| matches!((s, u), (Some(Blocked), _) | (Some(Idle), Until::Idle));
        // 一共推了几条、推过两条以上的时间线有几条（太少的话这个测试测不出什么）
        let (mut emitted, mut twice) = (0, 0);
        for _ in 0..1000 {
            let steps = 40 + rnd(160) as usize;
            let sparse = 1 + rnd(8); // 有的忙、有的闲：闲的才等得满 6 秒
            let mut evs: Vec<Vec<Ev>> = vec![Vec::new(); steps + W + 2];
            evs[0].push(State(Working));
            for (k, here) in evs.iter_mut().enumerate().take(steps).skip(1) {
                for _ in 0..if rnd(sparse) == 0 { rnd(3) } else { 0 } {
                    here.push(match rnd(20) {
                        0..=4 => State([Working, Blocked, Idle][rnd(3) as usize]),
                        5..=8 => Note(k as u32 * 10 + here.len() as u32, if rnd(3) == 0 { PLAN } else { ASK }),
                        9 => Typed,
                        _ => continue,
                    });
                }
            }
            // 这一份：一格格
            let mut w = Wait::new(6.0);
            let mut got = Vec::new();
            // 照着规矩算的。状态每一次变都记着（同一格里变了又变的也是）：(哪一格, 变成什么)
            let mut want = Vec::new();
            let mut changes: Vec<(usize, ProgramState)> = Vec::new();
            let (mut told, mut typed, mut held) = (false, 0, None::<(u32, Until, usize, bool)>);
            for (k, here) in evs.iter().enumerate() {
                let t = k as f64 / 4.0;
                got.extend(w.due(t).map(|id| (k, id)));
                let state = changes.last().map(|c| c.1);
                if let Some((id, until, at, _)) = held {
                    // 现在在等的话，这一段等是从哪一格起的
                    let from = changes.iter().rev().take_while(|c| waiting(Some(c.1), until)).last().map(|c| c.0);
                    if from.is_some_and(|from| k >= from.max(at).max(typed) + W) {
                        want.push((k, id));
                        (told, held) = (true, None);
                    }
                }
                let mut state = state;
                for ev in here {
                    match *ev {
                        State(s) => {
                            w.state(s, t);
                            if state != Some(s) {
                                state = Some(s);
                                changes.push((k, s));
                                told = false;
                                if let Some(h) = held.as_mut() {
                                    if waiting(state, h.1) {
                                        h.3 = true;
                                    } else if h.3 || (h.1 == ASK && s == Idle) {
                                        held = None;
                                    }
                                }
                            }
                        }
                        Note(id, until) => {
                            assert_eq!(w.note(id, until, t), None, "一开头就报了状态：都压着");
                            let met = waiting(state, until);
                            if !(met && told) {
                                held = Some((id, until, held.map_or(k, |h| h.2), met));
                            }
                        }
                        Typed => {
                            w.typed(t);
                            (typed, told) = (k, false);
                            // 批准计划这一类：有人打字就是看到了，不推
                            if held.is_some_and(|h| h.1 == PLAN) {
                                held = None;
                            }
                        }
                    }
                }
            }
            assert_eq!(got, want, "{evs:?}");
            (emitted, twice) = (emitted + got.len(), twice + usize::from(got.len() >= 2));
            assert_eq!(w.deadline(), None, "时间线完了又空等了 6 秒多：在等的都推出去了 {evs:?}");
            // 第 j 格收完事以后的状态
            let after = |j: usize| changes.iter().rev().find(|c| c.0 <= j).map(|c| c.1);
            // 上一次推（同一格里先看到点、再收事：那一格来的、变的算在后面）以后
            let mut prev: Option<usize> = None;
            for &(k, id) in &got {
                let from = prev.unwrap_or(0);
                let (arrived, until) = (from..k)
                    .find_map(|j| evs[j].iter().find_map(|e| matches!(e, Note(n, _) if *n == id).then_some((j, e))))
                    .map(|(j, e)| (j, if let Note(_, u) = *e { u } else { unreachable!() }))
                    .expect("推的是上一次推了以后才来的");
                let first = (from..=arrived).find(|j| evs[*j].iter().any(|e| matches!(e, Note(..)))).unwrap_or(arrived);
                assert!(first + W <= k, "上一次推了以后头一条来了不到 6 秒就推了：{k} {id} {evs:?}");
                assert!(evs[k + 1 - W..k].iter().all(|h| !h.iter().any(|e| matches!(e, Typed))), "6 秒里有人打过字：{k} {evs:?}");
                let all_along = waiting(after(k - W), until)
                    && changes.iter().filter(|c| k - W < c.0 && c.0 < k).all(|c| waiting(Some(c.1), until));
                assert!(all_along, "6 秒里没一直在等：{k} {id} {evs:?}");
                if until == PLAN {
                    let pos = evs[arrived].iter().position(|e| matches!(e, Note(n, _) if *n == id)).unwrap_or(0);
                    let typed_after =
                        evs[arrived][pos..].iter().chain(evs[arrived + 1..k].iter().flatten()).any(|e| matches!(e, Typed));
                    assert!(!typed_after, "批准计划这一类来了以后有人打过字还推了：{k} {id} {evs:?}");
                }
                if let Some(prev) = prev {
                    let moved = evs[prev..k].iter().any(|h| h.iter().any(|e| matches!(e, Typed)))
                        || changes.iter().any(|c| prev <= c.0 && c.0 < k);
                    assert!(moved, "同一段等推了两条：{prev} {k} {evs:?}");
                }
                prev = Some(k);
            }
        }
        assert!(emitted >= 400 && twice >= 80, "随机的时间线推得太少，测不出什么：一共 {emitted} 条，推过两条以上的 {twice} 条");
    }
}
