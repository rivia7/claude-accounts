//! 领队的队员现在怎么样。定时任务的会话没有人看着，宿主照它定这一次做完了没有（remote/host/job.rs）：领队自己停下了，队员可能还在干活，也可能
//! 停下来等人确认

use super::{mcp, state};
use crate::cmd::remote::local::{self, Asked};

/// 停下来等人的一个队员
#[derive(Clone, Debug, PartialEq)]
pub struct Waiting {
    pub name: String,
    /// 它用的账号：`工具:账号表的键`；它的会话的编号
    pub who: String,
    pub sid: String,
    /// 它的第几次变化：停下来一次是一个
    pub seq: i64,
    /// 在等什么
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crew {
    /// 还有在干活的（宿主一时没答的也算）
    pub busy: bool,
    /// 停下来等人的，照开的先后
    pub asks: Vec<Waiting>,
    /// 有人正接着哪个队员看
    pub seen: bool,
}

/// 问一圈（没答的一个等半秒）。没有这次协作的是一个队员都没有
pub fn crew(id: &str) -> Crew {
    let mut out = Crew::default();
    for w in state::load(id).iter().flat_map(|s| s.live()) {
        match local::ask_status(&local::dir(), &mcp::sock_of(w)) {
            Asked::Alive(st) if st.meta.sid == w.sid => {
                out.seen |= st.viewers > 0;
                match st.turn {
                    Some(t) if t.state == "ask" => {
                        let who = format!("{}:{}", w.tool, w.key);
                        out.asks.push(Waiting { name: w.name.clone(), who, sid: w.sid.clone(), seq: t.seq, why: t.why });
                    }
                    Some(t) if matches!(t.state, "done" | "failed" | "ended") => {}
                    _ => out.busy = true,
                }
            }
            Asked::Busy => out.busy = true,
            Asked::Alive(_) | Asked::Gone => {}
        }
    }
    out
}
