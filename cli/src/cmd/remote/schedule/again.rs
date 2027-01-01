//! 定时任务跑过的会话也能续接（cmd/past.rs；App、手机上的「续接」都是它）：折合金额还没统计到的、关着时的也认得。在单独的分支里做的、worktree 已经
//! 收拾掉了的，续接以前照它的分支再开一次。

use super::branch;
use super::record::{self, Run};
use crate::cmd::past::{Desk, Last};
use crate::cmd::review::account_keys;
use crate::core::model::acct_id;
use crate::core::tool::{tools, Tool};
use crate::dict;
use crate::py::obj::{Dict, V};
use std::collections::HashMap;

/// 有会话记录可以接着的那些运行，新的在前
pub struct Ran(Vec<(&'static Tool, Run)>);

impl Ran {
    pub fn load() -> Ran {
        let mine = |r: Run| {
            let tool = tools().iter().find(|t| t.name == r.tool)?;
            (r.began > 0.0 && !r.session.is_empty()).then_some((tool, r))
        };
        Ran(record::load(None).into_iter().filter_map(mine).collect())
    }

    /// 是哪个账号在用（`Desk` 的 last）：`工具:会话 id` → 账号表里的键（改了别名的是现在的）、那时的名字
    pub fn last(&self) -> HashMap<String, Last> {
        let keys = if self.0.is_empty() { HashMap::new() } else { account_keys() };
        let one = |(tool, r): &(&'static Tool, Run)| {
            let key = keys.get(&(tool.name, acct_id(&r.key, tool))).cloned();
            (format!("{}:{}", tool.name, r.session), (key, Some(r.account.clone()).filter(|n| !n.is_empty())))
        };
        self.0.iter().filter(|(_, r)| !r.key.is_empty()).map(one).collect()
    }

    /// 照会话用量的那几项写（`past::sessions`）
    pub fn sessions(&self, desk: &Desk) -> Vec<Dict> {
        let one = |(tool, r): &(&'static Tool, Run)| {
            let how = if desk.gone(tool, &r.session) { V::None } else { V::Dict(desk.resume(tool, &r.session)) };
            dict! {
                "tool" => tool.name, "id" => r.session.as_str(), "topic" => r.name.as_str(), "cwd" => r.dir.as_str(),
                "last_epoch" => r.over.unwrap_or(r.at).round(), "resume" => how
            }
        };
        self.0.iter().map(one).collect()
    }
}

/// 要续接的会话的文件夹不在了：是定时任务在单独的分支里做的就再开一次。开好了是 true
pub fn back(tool: &Tool, session: &str, dir: &str) -> bool {
    let runs = record::load(None);
    runs.iter()
        .find(|r| r.tool == tool.name && r.session == session && r.dir == dir && !r.repo.is_empty())
        .is_some_and(branch::restore)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::task;
    use super::*;
    use crate::core::tool::{claude, codex};

    #[test]
    fn a_run_can_be_resumed() {
        let mut r = Run::new(&task::tests::task(&[180]), Some(1000.0), 1001.0);
        (r.tool, r.session, r.key, r.account) = ("claude".into(), "s1".into(), "gone(gone@example.com)".into(), "gone".into());
        (r.dir, r.over, r.began) = ("/work".into(), Some(1200.4), 1010.0);
        let ran = Ran(vec![(claude(), r)]);
        let desk = Desk::test(&[("claude:s1", ran.last()["claude:s1"].clone())]);
        let rows = ran.sessions(&desk);
        assert_eq!((rows[0].str("id").as_deref(), rows[0].str("cwd").as_deref()), (Some("s1"), Some("/work")));
        assert_eq!(rows[0].get("last_epoch").and_then(|v| v.as_num()), Some(1200.0));
        // 账号已经不在了：先选一个，说得出原来叫什么
        let how = rows[0].dict("resume").unwrap();
        assert_eq!((how.str("why").as_deref(), how.str("was").as_deref()), (Some("gone"), Some("gone")));
        assert!(!back(codex(), "s1", "/work"), "没有这一次");
    }
}
