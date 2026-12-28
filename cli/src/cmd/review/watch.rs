//! 一轮做到一半时，什么时候请评审看一次（docs/dev/review.md「一轮做到一半时」）。只管时间：会话的记录里认出来的几样（transcript.rs 的
//! [`Sign`]）交给它（[`Watch::news`]），接收进程隔几秒问一次到没到时候（[`Watch::due`]）。那时候能不能评由评审自己看：它说「还早」的，往后挪一次。
//!
//! - 离上一次评审（这一轮还没评过的从它开始算）满 `GAP`、这中间改过东西：等到测试跑完或者提交了就评；一直没等到，再过 `LATE` 也评
//! - 没问题的，下一次隔得久一点（`GROW` 倍，最多 `GAP_MAX`）；有问题的回到 `GAP`；没评成的隔 `GAP_MAX` 再试
//! - 头一次动手以前干了 `PLAN` 那么久的（看代码、想怎么做）：刚动手时先评它打算怎么做，一轮最多一次
//!
//! 一轮做完了照旧评一次，不归这里管；做完了、被打断了，这里就不数了。

use crate::py::proc::getenv;

/// 离上一次评审多久再评（秒）；没问题的下一次乘多少、最多多久
const GAP: f64 = 900.0;
const GROW: f64 = 1.5;
const GAP_MAX: f64 = 2700.0;
/// 到时候了，一直没有跑完测试、没有提交：再等多久也评（它说还早的，也是再等这么久）
const LATE: f64 = 900.0;
/// 跑完测试、提交以后马上又改了的，这么久以内还算（秒）
const NEAR: f64 = 60.0;
/// 头一次动手以前干了这么久的，先评它打算怎么做；动手以后过了这么久还评不上（上一次还没评完）就算了
const PLAN: f64 = 600.0;
const PLAN_LATE: f64 = 300.0;
/// 算干了多久：两段记录之间隔得再久最多算这么多（停在那里等用户回话的不算在干活）
const PAUSE: f64 = 300.0;
/// 隔多久看一次会话的记录
const TICK: f64 = 3.0;

/// 哪种评审
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum When {
    /// 一轮做完了
    #[default]
    End,
    /// 做到一半。early：它可以说「还早」
    Mid { early: bool },
    /// 刚要动手改：评它打算怎么做
    Plan,
}

/// 会话的记录里认出来的，照先后
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    /// 新的一轮开始了
    Began,
    /// 有新的一段
    Row,
    /// 改项目里的东西
    Wrote,
    /// 计划写好了、交给用户看（Claude Code 的计划模式）
    Planned,
    /// 测试跑完了、提交了
    Ran,
    /// 这一轮没做完就停下了（用户打断的）
    Stopped,
}

/// 中途的那一次怎样了
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    Clean,
    Found,
    /// 它说手上这一块还没做完
    Early,
    /// 工作区没有变更，没有请它看
    Nothing,
    Failed,
}

/// 正在做的一轮
#[derive(Debug, Default)]
struct Turn {
    /// 上次有新的一段是什么时候、一共干了多久
    heard: f64,
    worked: f64,
    /// 从什么时候数起（这一轮开始、上一次评完）、隔多久再评
    from: f64,
    gap: f64,
    /// 还没评过的改动里最早的一次是什么时候；正在评的那一次带去的（没评成的还算没评过）
    wrote: Option<f64>,
    held: Option<f64>,
    /// 上次跑完测试、提交是什么时候，那以后还没有再改
    ran: Option<(f64, bool)>,
    /// 要先评它打算怎么做：什么时候动的手。动过手了、评过一次了就不用再评
    plan: Option<f64>,
    began: bool,
    /// 它说过还早：什么时候说的
    early: Option<f64>,
}

impl Turn {
    /// 动手了。enough：干了多久才值得先评打算怎么做
    fn hands_on(&mut self, now: f64, enough: f64) {
        if !self.began && self.worked >= enough {
            self.plan = Some(now);
        }
        self.began = true;
    }
}

pub struct Watch {
    /// 快多少倍（测试里用）
    pace: f64,
    turn: Option<Turn>,
    /// 正在评的是这一轮的哪一种；没在评、评的是做完了的那一轮的是 None
    on: Option<When>,
}

impl Default for Watch {
    fn default() -> Watch {
        Watch { pace: 1.0, turn: None, on: None }
    }
}

impl Watch {
    /// 测试里设了 CCA_REVIEW_PACE 的快这么多倍
    pub fn new() -> Watch {
        let pace = getenv("CCA_REVIEW_PACE").and_then(|s| s.parse().ok()).filter(|p: &f64| *p >= 1.0);
        Watch { pace: pace.unwrap_or(1.0), ..Watch::default() }
    }

    /// 隔多久看一次
    pub fn tick(&self) -> f64 {
        (TICK / self.pace).max(0.05)
    }

    /// 记录里新读到的
    pub fn news(&mut self, signs: &[Sign], now: f64) {
        let [gap, pause, enough] = [GAP, PAUSE, PLAN].map(|s| s / self.pace);
        for sign in signs {
            if matches!(sign, Sign::Began | Sign::Stopped) {
                self.over();
            }
            if *sign == Sign::Stopped {
                continue;
            }
            let t = self.turn.get_or_insert_with(|| Turn { heard: now, from: now, gap, ..Turn::default() });
            t.worked += (now - t.heard).min(pause);
            t.heard = now;
            match sign {
                Sign::Wrote => {
                    t.hands_on(now, enough);
                    t.wrote.get_or_insert(now);
                    if let Some((_, last)) = &mut t.ran {
                        *last = false;
                    }
                }
                // 计划交给用户看的时候还不够久的：真动手的时候再看
                Sign::Planned if t.worked >= enough => t.hands_on(now, enough),
                Sign::Ran => t.ran = Some((now, true)),
                Sign::Planned | Sign::Row | Sign::Began | Sign::Stopped => {}
            }
        }
    }

    /// 这一轮做完了、停下了、不评了：不数了，下一次有新的一段重新数
    pub fn over(&mut self) {
        (self.turn, self.on) = (None, None);
    }

    /// 现在该不该评一次、评哪种
    pub fn due(&self, now: f64) -> Option<When> {
        let t = self.turn.as_ref().filter(|_| self.on.is_none())?;
        let [late, near, plan_late] = [LATE, NEAR, PLAN_LATE].map(|s| s / self.pace);
        if t.plan.is_some_and(|at| now - at <= plan_late) {
            return Some(When::Plan);
        }
        let first = t.wrote?;
        let mark = t.ran.is_some_and(|(at, last)| last || now - at <= near);
        match t.early {
            Some(at) => (mark || now - at >= late).then_some(When::Mid { early: false }),
            None => {
                let from = t.from + t.gap;
                (now >= from && (mark || now >= from.max(first) + late)).then_some(When::Mid { early: true })
            }
        }
    }

    /// 开始评了
    pub fn started(&mut self, when: When) {
        let Some(t) = self.turn.as_mut().filter(|_| when != When::End) else { return };
        self.on = Some(when);
        (t.held, t.ran, t.plan, t.began) = (t.wrote.take(), None, None, true);
    }

    /// 评完了。评着的时候这一轮已经做完、停下了的不管
    pub fn finished(&mut self, how: How, now: f64) {
        let Some(when) = self.on.take() else { return };
        let [gap, most] = [GAP, GAP_MAX].map(|s| s / self.pace);
        let Some(t) = &mut self.turn else { return };
        let held = t.held.take();
        (t.from, t.early) = (now, None);
        match (when, how) {
            // 评的是打算怎么做：已经改了的还没评
            (When::Plan, _) => t.wrote = held.or(t.wrote),
            (_, How::Clean) => t.gap = (t.gap * GROW).min(most),
            (_, How::Found) => t.gap = gap,
            (_, How::Nothing) => {}
            (_, How::Early) => {
                t.wrote = held.or(t.wrote);
                t.early = (when == When::Mid { early: true }).then_some(now);
            }
            (_, How::Failed) => (t.wrote, t.gap) = (held.or(t.wrote), most),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: f64 = 60.0;
    const MID: Option<When> = Some(When::Mid { early: true });

    /// 第几分钟来了什么
    fn at(w: &mut Watch, min: f64, signs: &[Sign]) {
        w.news(signs, min * MIN);
    }

    /// 一分钟一段，从第 from 到第 to 分钟：头一次说该评了是第几分钟、哪种
    fn first(w: &mut Watch, from: u32, to: u32) -> Option<(u32, When)> {
        (from..=to).find_map(|m| {
            w.news(&[Sign::Row], f64::from(m) * MIN);
            w.due(f64::from(m) * MIN).map(|when| (m, when))
        })
    }

    /// 评一次：第几分钟开始、第几分钟评完、怎样
    fn review(w: &mut Watch, when: When, from: f64, to: f64, how: How) {
        assert_eq!(w.due(from * MIN), Some(when), "第 {from} 分钟该评");
        w.started(when);
        assert_eq!(w.due(from * MIN), None, "正在评");
        w.finished(how, to * MIN);
    }

    /// 短的一轮、什么都没改的一轮不评；改过的满一刻钟以后等测试跑完，等不到再过一刻钟也评
    #[test]
    fn waits_for_a_test_run_or_a_while() {
        let mut w = Watch::default();
        assert_eq!(w.due(9e9), None, "还没有在做的一轮");
        at(&mut w, 0.0, &[Sign::Row]);
        assert_eq!(first(&mut w, 1, 200), None, "一直只看不改");
        w.over();
        at(&mut w, 0.0, &[Sign::Row]);
        at(&mut w, 2.0, &[Sign::Wrote, Sign::Row, Sign::Ran]);
        assert_eq!(first(&mut w, 3, 14), None, "还没到时候");
        assert_eq!(first(&mut w, 15, 15), Some((15, When::Mid { early: true })), "早先跑完的，那以后没再改");
        at(&mut w, 15.5, &[Sign::Wrote]);
        assert_eq!(w.due(15.6 * MIN), None, "又改了：等下一次");
        assert_eq!(first(&mut w, 16, 29), None);
        assert_eq!(w.due(30.0 * MIN), MID, "一直没等到");
        // 跑完马上又改了的，一分钟以内还算
        at(&mut w, 20.0, &[Sign::Ran, Sign::Wrote]);
        assert_eq!((w.due(20.9 * MIN), w.due(21.1 * MIN)), (MID, None));
        // 到了时候才头一次改的：从那时起再等一刻钟，不是一改就评
        let mut w = Watch::default();
        at(&mut w, 0.0, &[Sign::Row]);
        at(&mut w, 500.0, &[Sign::Wrote]);
        assert_eq!((w.due(514.0 * MIN), w.due(515.0 * MIN)), (None, MID));
    }

    /// 没问题的越隔越久，有问题的回到一刻钟；没评成的隔得最久，带去的改动还算没评过
    #[test]
    fn the_gap_follows_the_results() {
        let mut w = Watch::default();
        let mut now = 0.0;
        let go = |w: &mut Watch, now: &mut f64, how: How| {
            at(w, *now, &[Sign::Wrote]);
            let due = (1..100).map(f64::from).find(|m| {
                at(w, *now + m, &[Sign::Ran]);
                w.due((*now + m) * MIN).is_some()
            });
            let gap = due.unwrap();
            review(w, When::Mid { early: true }, *now + gap, *now + gap + 3.0, how);
            *now += gap + 3.0;
            gap
        };
        let gaps: Vec<f64> = [How::Clean, How::Clean, How::Clean, How::Clean, How::Found, How::Nothing, How::Failed]
            .map(|h| go(&mut w, &mut now, h))
            .into();
        // 22.5 分钟：一分钟看一次的话是第 23 分钟
        assert_eq!(gaps, [15.0, 23.0, 34.0, 45.0, 45.0, 15.0, 15.0]);
        // 没评成：不用再改，过 45 分钟（再等一刻钟）就再试
        assert_eq!((w.due((now + 59.0) * MIN), w.due((now + 60.0) * MIN)), (None, MID));
        // 新的一轮从头数
        w.over();
        assert_eq!(go(&mut w, &mut now, How::Clean), 15.0);
    }

    /// 它说还早：等下一次测试跑完，或者再过一刻钟；第二次不能再说（说了的照平常那样再等）
    #[test]
    fn too_early_moves_it_back_once() {
        let late = When::Mid { early: false };
        for (ran, due) in [(Some(20.0), 20.0), (None, 33.0)] {
            let mut w = Watch::default();
            at(&mut w, 0.0, &[Sign::Row, Sign::Wrote]);
            at(&mut w, 16.0, &[Sign::Ran]);
            review(&mut w, When::Mid { early: true }, 16.0, 18.0, How::Early);
            assert_eq!((w.due(18.0 * MIN), w.due((due - 0.1) * MIN)), (None, None), "{ran:?}");
            if let Some(m) = ran {
                at(&mut w, m, &[Sign::Ran]);
            }
            assert_eq!(w.due(due * MIN), Some(late), "{ran:?}");
            review(&mut w, late, due, due + 1.0, How::Early);
            assert_eq!((w.due((due + 30.9) * MIN), w.due((due + 31.0) * MIN)), (None, MID), "那一段还没评过");
        }
        // 评着的时候跑完的也算
        let mut w = Watch::default();
        at(&mut w, 0.0, &[Sign::Wrote]);
        at(&mut w, 15.0, &[Sign::Ran]);
        w.started(When::Mid { early: true });
        at(&mut w, 16.0, &[Sign::Wrote, Sign::Ran]);
        w.finished(How::Early, 17.0 * MIN);
        assert_eq!(w.due(17.0 * MIN), Some(late));
    }

    /// 动手以前干得久的，先评打算怎么做，一轮一次；动手早的、停在那里等人的、上一次还没评完等得太久的不评。计划交给用户看也算动手
    #[test]
    fn the_plan_is_looked_at_before_the_first_change() {
        let look = |w: &mut Watch, to: u32| {
            at(w, 0.0, &[Sign::Row]);
            assert_eq!(first(w, 1, to), None);
        };
        for sign in [Sign::Wrote, Sign::Planned] {
            let mut w = Watch::default();
            look(&mut w, 9);
            at(&mut w, 10.0, &[sign]);
            assert_eq!((w.due(15.0 * MIN), w.due(15.1 * MIN)), (Some(When::Plan), None), "评不上就算了");
            review(&mut w, When::Plan, 10.0, 12.0, How::Clean);
            at(&mut w, 13.0, &[Sign::Wrote, Sign::Planned, Sign::Ran]);
            // 隔多久不变；动手时已经改了的也算在下一次里
            assert_eq!((w.due(26.9 * MIN), w.due(27.0 * MIN)), (None, MID));
        }
        let mut w = Watch::default();
        look(&mut w, 8);
        at(&mut w, 9.0, &[Sign::Planned]);
        assert_eq!(w.due(9.0 * MIN), None, "还不够久");
        at(&mut w, 12.0, &[Sign::Wrote]);
        assert_eq!(w.due(12.0 * MIN), Some(When::Plan), "计划交得早，真动手时再看");
        let mut w = Watch::default();
        look(&mut w, 3);
        at(&mut w, 4.0, &[Sign::Wrote]);
        at(&mut w, 14.0, &[Sign::Wrote]);
        assert_eq!(w.due(14.0 * MIN), None, "动手早的");
        let mut w = Watch::default();
        look(&mut w, 3);
        at(&mut w, 700.0, &[Sign::Wrote]);
        assert_eq!(w.due(700.0 * MIN), None, "停在那里等人的不算在干活");
        // 没评成的：已经改了的照样算没评过
        let mut w = Watch::default();
        look(&mut w, 11);
        at(&mut w, 12.0, &[Sign::Wrote]);
        review(&mut w, When::Plan, 12.0, 13.0, How::Failed);
        assert_eq!((w.due(42.9 * MIN), w.due(43.0 * MIN)), (None, MID));
    }

    /// 被打断的、做完的不数了：正在评的那一次评完了也不影响下一轮
    #[test]
    fn a_stopped_turn_is_over() {
        let mut w = Watch::default();
        at(&mut w, 0.0, &[Sign::Wrote]);
        at(&mut w, 14.0, &[Sign::Ran, Sign::Stopped]);
        assert_eq!(w.due(99.0 * MIN), None);
        // 打断以后接着说的是新的一轮，从那时数起。闲着的时候记录里多出来的几行也不算进后来的一轮
        for signs in [&[Sign::Row, Sign::Stopped, Sign::Row, Sign::Wrote][..], &[Sign::Began, Sign::Row, Sign::Wrote]] {
            at(&mut w, 16.0, &[Sign::Row]);
            at(&mut w, 20.0, signs);
            at(&mut w, 21.0, &[Sign::Ran]);
            assert_eq!((w.due(34.9 * MIN), w.due(35.0 * MIN)), (None, MID));
        }
        w.started(When::Mid { early: true });
        w.over();
        at(&mut w, 36.0, &[Sign::Wrote]);
        w.finished(How::Found, 50.0 * MIN);
        assert_eq!((w.due(65.9 * MIN), w.due(66.0 * MIN)), (None, MID), "从第 36 分钟数起，再等一刻钟");
        // 评的是做完了的那一轮：不动这一轮的
        w.started(When::End);
        assert_eq!(w.due(66.0 * MIN), MID);
        w.finished(How::Clean, 66.0 * MIN);
        assert_eq!(w.due(66.0 * MIN), MID);
    }

    /// 测试里快多少倍
    #[test]
    fn a_faster_pace_scales_everything() {
        let mut w = Watch { pace: 900.0, ..Watch::default() };
        w.news(&[Sign::Wrote, Sign::Ran], 0.0);
        assert_eq!((w.due(0.9), w.due(1.0), w.tick()), (None, MID, 0.05));
    }
}
