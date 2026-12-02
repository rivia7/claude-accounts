//! `session-end-line 账号 cca 的进程号`：会话结束后（工具退出了、删掉登记以前，bash 的 run_account）终端里那一句：这次花了多少、
//! 几种 token 各多少（前面的「本次」是 bash 加的）。照状态栏的命令、Codex 的 notify 记下的算（live.rs）：没记下的（打印模式、--version
//! 这些不画状态栏的，状态栏关着的、第三方 API 账号）、什么都没花的什么都不输出。Claude Code 的 token 数照会话记录里的 cost-state
//! （`one`），Codex 的照会话记录里的每一次请求（meter/codex.rs），agy 的照会话库里的每一次回复（meter/agy.rs）

use super::claude::{last_cost_state, CostState};
use super::live;
use crate::cmd::arity;
use crate::cmd::cost::fmt::{self, Tokens};
use crate::core::model::{acct_id, adir};
use crate::core::tool::{t, Kind};
use crate::out;
use crate::py::obj::{Dict, V};
use crate::py::R;

pub fn cmd_session_end_line(args: &[String]) -> R<()> {
    arity("cmd_session_end_line", args, 2, 2)?;
    let Ok(pid) = args[1].parse::<i64>() else { return Ok(()) };
    let key = args[0].as_str();
    let (dir, id) = (adir(key), acct_id(key, t()));
    let (usd, tokens) = match t().kind {
        // Codex：再读一遍到最后（meter/codex.rs），token 数是会话记录里的
        Kind::Codex => {
            let Some(j) = super::codex::finish(&dir, &id, pid) else { return Ok(()) };
            let (usd, t) = super::codex::summary(&j);
            (usd, Some(t))
        }
        // agy：照会话库再读一遍到最后（meter/agy.rs），token 数是会话库里的；只记会话的（q）不说
        Kind::Agy => {
            let Some((usd, t)) = super::agy::finish(&dir, &id, pid) else { return Ok(()) };
            (usd, Some(t))
        }
        Kind::Claude => {
            let Some(j) = live::load(&dir, &id, pid).filter(|j| !j.truthy("q")) else { return Ok(()) };
            summary(&j)
        }
    };
    if usd < 0.005 && tokens.is_none_or(|t| t.is_zero()) {
        return Ok(());
    }
    out!("{}", fmt::end_line(usd, tokens.as_ref()));
    Ok(())
}

/// 这次花了多少、几种 token 各多少：一个会话 id 一个会话 id 地算（`one`）再加起来；有一个的 token 数不知道就都不写
pub fn summary(j: &Dict) -> (f64, Option<Tokens>) {
    let mut usd = live::num(j, "k").unwrap_or(0.0).max(0.0);
    let mut tokens = Some(Tokens::default());
    for (_, e) in j.dict("s").map(|s| s.items()).unwrap_or_default() {
        let Some(e) = e.as_dict() else { continue };
        let (u, t) = one(&e);
        usd += u;
        tokens = tokens.zip(t).map(|(a, b)| a.plus(&b));
    }
    (usd, tokens)
}

/// 一个会话这次花的：会话记录里有这次退出时写的 cost-state（第一次见到它的时候文件多大，那以后的位置上）、它减去当时最后一条（c0）
/// 算出的金额和状态栏看到的对得上（不少于它，多出来的不超过一点：状态栏最后一次刷新以后、退出的时候可能还有一点）时用它，token 数
/// 也只有它有；不然只有状态栏看到的金额（被 kill -9、从别的会话分出来带着那边的合计……）
fn one(e: &Dict) -> (f64, Option<Tokens>) {
    let seen = live::spent(e);
    let z = live::num(e, "z").unwrap_or(0.0).max(0.0) as u64;
    let base = match e.get("c0") {
        Some(V::Dict(c)) => CostState::from_dict(&c),
        Some(_) => None,                    // 会话记录不空，却没找到上一次的：不知道从哪减
        None => Some(CostState::default()), // 新的会话（会话记录还没有）
    };
    let tr = e.str("tr").map(|s| s.to_string()).unwrap_or_default();
    let end = base.filter(|_| !tr.is_empty()).and_then(|b| last_cost_state(&tr, z).map(|c| (b, c)));
    let Some((base, end)) = end else { return (seen, None) };
    let usd = end.usd - base.usd;
    if usd + 0.005 < seen || usd > seen + (seen * 0.1).max(0.05) {
        return (seen, None);
    }
    (usd.max(0.0), Some(end.tokens.minus(&base.tokens)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict;

    #[test]
    fn sums_runs_and_trusts_cost_state_only_when_it_agrees() {
        let dir = std::env::temp_dir().join(format!("cca-endline-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cs = |usd: f64, n: i64| {
            format!(
                r#"{{"type":"cost-state","totalCostUSD":{usd},"modelUsage":{{"m":{{"inputTokens":{n},"outputTokens":{n},"cacheReadInputTokens":{n},"cacheCreationInputTokens":{n}}}}}}}"#
            )
        };
        // 续接的会话：打开时最后一条是上次的（$1、各 100），这次退出时写了 $1.5、各 160
        let old = format!("{}\n", cs(1.0, 100));
        let a = dir.join("a.jsonl");
        std::fs::write(&a, format!("{old}{{\"type\":\"x\"}}\n{}\n", cs(1.5, 160))).unwrap();
        let c0 = dict! { "usd" => 1.0, "in" => 100, "out" => 100, "cr" => 100, "cw" => 100 };
        let ea = dict! { "b" => 1.0, "l" => 1.49, "tr" => a.to_str().unwrap(), "z" => old.len() as i64, "c0" => c0 };
        assert_eq!(one(&ea), (0.5, Some(Tokens { input: 60, output: 60, cache_read: 60, cache_write: 60 })));
        // 新的会话（c0 没有）：从 0 算
        let b = dir.join("b.jsonl");
        std::fs::write(&b, format!("{}\n", cs(0.25, 7))).unwrap();
        let eb = dict! { "b" => 0.0, "l" => 0.25, "tr" => b.to_str().unwrap(), "z" => 0 };
        assert_eq!(one(&eb), (0.25, Some(Tokens { input: 7, output: 7, cache_read: 7, cache_write: 7 })));
        // 这次没写 cost-state（被 kill -9）：只有状态栏看到的
        let ec = dict! { "b" => 2.0, "l" => 2.75, "tr" => a.to_str().unwrap(), "z" => std::fs::metadata(&a).unwrap().len() as i64, "c0" => V::None };
        assert_eq!(one(&ec), (0.75, None));
        // 对不上（从别的会话分出来，cost-state 带着那边的 $40）：只有状态栏看到的
        let ed = dict! { "b" => 40.0, "l" => 40.5, "tr" => b.to_str().unwrap(), "z" => 0 };
        std::fs::write(&b, format!("{}\n", cs(40.5, 7))).unwrap();
        assert_eq!(one(&ed), (0.5, None));
        let j = dict! { "k" => 0.1, "s" => dict! { "a" => ea.clone(), "c" => ec } };
        let (usd, t) = summary(&j);
        assert!((usd - 1.35).abs() < 1e-9 && t.is_none());
        let j = dict! { "s" => dict! { "a" => ea } };
        assert_eq!(summary(&j).1, Some(Tokens { input: 60, output: 60, cache_read: 60, cache_write: 60 }));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
