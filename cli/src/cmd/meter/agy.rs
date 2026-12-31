//! agy 的状态栏里 cca 的那一段（docs/dev/cost.md「状态栏里的本次金额」）：cca 启动的 agy 交互会话里状态栏的命令（agy.rs 的
//! `cmd_agy_statusline`）带着 `--pid cca 的进程号` 时（`agy_launch_args`：状态栏开着时加）显示「本次 $4.50 · 上下文 149K/1M 14% · 5h 10% · 周 41%」：
//! - 本次（`meter`）：cca 照 agy 的会话库自己算，和折合金额同一个算法（cost/agy.rs 读库、同一份价格表）。状态栏 JSON 里虽然有 agy
//!   照标价估的 cost，订阅的账号它一直不给（2026-12-02 实测：一个开了 16 小时的会话，4 个对话 892 次回复，一次都没给），不用它。
//!   这次运行用过的对话（状态栏 JSON 的 conversation_id，记在 live.rs 那一份的 s 里）各自的库从上次读到的地方往后读，这次运行开始
//!   （登记的 since）以后的回复照价格表加起来，一个对话一项（b 是 0，l 是这次算到的）。会话结束时（end.rs）再读一遍到最后（`finish`），
//!   终端里那一句带上几种 token 各多少
//! - 上下文（`ctx_of`）：状态栏 JSON 的 context_window 里 agy 自己算的 used_percentage（agy 自己的状态栏、/context 说的那个数）和
//!   context_window_size，token 数照它折回来
//! - 5h、周（`limits_of`）：quota 里现在这个模型那一组的 5 小时、本周额度（Claude、GPT 看 3p-5h、3p-weekly，别的（Gemini、Orchestrator）看
//!   gemini-5h、gemini-weekly）用了多少
//!
//! 本次金额关着、折合金额开着时（meter.rs 的 `Meter::Record`）命令带 `--pid 进程号 --quiet`：只记下这次用过的对话（s 的键：折合金额
//! 靠它认出账号，cost/agy.rs 的 `Traces`），不读库、什么都不显示（记下的那一份一直带 q、金额是 0，见到新的对话才写）。没有 sqlite3
//! （Linux 上可能没装）时读不了库，本次金额也当不知道：照样只记对话、带 q，状态栏上只有上下文和周。
//!
//! live.rs 那一份里多一项 f：对话 id → {i 读到哪一步（steps 的 idx）、g 读到哪个模型名（gen_metadata 的 idx：先不算的回复的那一行
//! 下次还读得到，cost/agy.rs 的 `Gens`）、m 模型编号 → 名字（回复对不上它那一次请求的那一行时才用）、
//! c 在 i 后面、已经算过的那几步（新写的一步还拿不准时 i 停在它前面，后面的照样算、下次照 c 跳过）、u 算到的美元、t 输入 / 输出 /
//! 缓存读 / 缓存写、st 读的时候库是什么样（大小、修改时间：没变就不读）}。两次状态栏同时跑也不用锁：都从记着的那一份往后读、
//! 整份换掉

use super::live;
use crate::cmd::cost::agy::{
    agy_model, conv_db, conv_dir, cost_agy, have_sqlite3, learn, new_rows, stamp, step_reply, Gens, AGY_DEFER,
};
use crate::cmd::cost::fmt::{Ctx, Tokens};
use crate::py::obj::{Dict, V};
use crate::py::time::time;
use crate::{dict, list, re};
use std::collections::HashSet;

/// 状态栏 JSON 里的对话编号（conversation_id，没有时 session_id；还没开始对话时是空的，样子不对的也当没有）
pub(crate) fn conv_of(d: &Dict) -> String {
    let sid = d.str("conversation_id").or_else(|| d.str("session_id")).map(|s| s.to_string()).unwrap_or_default();
    if re!(r"[A-Za-z0-9_-]{1,128}").fullmatch(&sid).is_some() {
        sid
    } else {
        String::new()
    }
}

/// 记下这一次（live.rs 的 `commit`），返回本次合计（状态栏上写的；None 是不写金额）：show 是 true（不带 --quiet）、有 sqlite3 时照会话库
/// 算（`update`，还没开始对话时是 $0）；不然只记对话编号（带 q）。这次运行没登记（`live::registered`）的不记
pub fn meter(dir: &str, id: &str, pid: i64, d: &Dict, now: f64, show: bool) -> Option<f64> {
    if !live::registered(dir, pid) {
        return None;
    }
    let sid = conv_of(d);
    let old = live::load(dir, id, pid);
    let since = if show && have_sqlite3() { live::run_since(dir, id, pid) } else { None };
    let Some(since) = since else {
        if !sid.is_empty() {
            let (doc, write) = live::fold(old.as_ref(), id, pid, &sid, 0.0, Dict::new);
            doc.set("q", true);
            let write = write || old.as_ref().is_some_and(|o| !o.truthy("q"));
            live::commit(dir, pid, old.as_ref(), &doc, write, now);
        }
        return None;
    };
    let doc = update(old.as_ref(), id, pid, since, Some(sid.as_str()).filter(|s| !s.is_empty()), now, false, &conv_dir());
    // 什么都没变（库没变、金额没变）不碰文件：Mac App 照文件变了才重读
    let write = old.as_ref().is_none_or(|o| !V::Dict(o.clone()).py_eq(&V::Dict(doc.clone())));
    Some(live::commit(dir, pid, old.as_ref(), &doc, write, now))
}

/// 会话结束时（end.rs）：再读一遍到最后（最后一次刷新状态栏以后可能还有回复；agy 已经退出了，新写的那几步不用再等），不写文件。
/// 返回本次和几种 token；只记对话的（q）、这次运行没记下的是 None
pub fn finish(dir: &str, id: &str, pid: i64) -> Option<(f64, Tokens)> {
    let old = live::load(dir, id, pid).filter(|o| !o.truthy("q"))?;
    let since = live::run_since(dir, id, pid)?;
    Some(summary(&update(Some(&old), id, pid, since, None, time(), true, &conv_dir())))
}

/// 这次运行花的（live.rs 的 usd）和几种 token 各多少（各对话的 t 加起来）
pub fn summary(doc: &Dict) -> (f64, Tokens) {
    let mut sum = Tokens::default();
    for (_, e) in doc.dict("f").map(|f| f.items()).unwrap_or_default() {
        if let Some(e) = e.as_dict() {
            let t = tokens_of(&e);
            sum = sum.plus(&Tokens { input: t[0], output: t[1], cache_read: t[2], cache_write: t[3] });
        }
    }
    (live::usd_of(doc), sum)
}

/// f 里一个对话的 t（四种 token）
fn tokens_of(e: &Dict) -> [i64; 4] {
    let mut t = [0i64; 4];
    if let Some(l) = e.list("t") {
        for (i, x) in t.iter_mut().enumerate() {
            *x = l.at(i as isize).as_int().unwrap_or(0).max(0);
        }
    }
    t
}

/// 接着读：这次运行用过的对话（记着的 s 的键，加上这一次的 sid）各自在 dir 里的库从记着的地方往后读（`read`），一个对话一项；对话
/// 太多时最早的那个并进 k（live.rs 的 SIDS_MAX）。settled：agy 已经退出了，新写的那几步不用再等
#[allow(clippy::too_many_arguments)]
fn update(old: Option<&Dict>, id: &str, pid: i64, since: f64, sid: Option<&str>, now: f64, settled: bool, dir: &str) -> Dict {
    let was = old.and_then(|o| o.dict("f")).unwrap_or_default();
    let mut k = old.and_then(|o| live::num(o, "k")).unwrap_or(0.0).max(0.0);
    let mut convs: Vec<String> =
        old.and_then(|o| o.dict("s")).map(|s| s.keys().iter().map(|c| c.to_string()).collect()).unwrap_or_default();
    if let Some(sid) = sid.filter(|sid| !convs.iter().any(|c| c == sid)) {
        convs.push(sid.to_string());
    }
    while convs.len() > live::SIDS_MAX {
        let gone = convs.remove(0);
        k += was.dict(&gone).and_then(|e| live::num(&e, "u")).unwrap_or(0.0).max(0.0);
    }
    let (s, f) = (Dict::new(), Dict::new());
    for c in &convs {
        let e = was.dict(c).map(|e| e.copy()).unwrap_or_default();
        if let Some(db) = conv_db(dir, c) {
            read(&db, &e, since, now, settled);
        }
        s.set(c.as_str(), dict! { "b" => 0.0, "l" => live::num(&e, "u").unwrap_or(0.0) });
        f.set(c.as_str(), e);
    }
    let doc = live::doc_of(old, id, pid, live::total_of(&s, k), s, k);
    if let Some(sid) = sid {
        doc.set("now", sid);
    }
    doc.set("f", f);
    doc
}

/// 一个对话的库从记着的地方往后读（e 是 f 里这个对话的那一项，就地改）：这次运行开始以后的回复照价格表（cost/agy.rs 的 `cost_agy`，
/// 模型名取这个库的 gen_metadata 里它自己那一次请求的那一行，和折合金额一样）加进 u、t。新写的、还拿不准的那一步（不是回复的、模型名还没写下的，AGY_DEFER 以内；settled 时不等）
/// 以后再看：i 停在它前面，后面算过的记在 c 里、下次跳过。库没变（st）不读；库还没有、读不了的下次再看
fn read(db: &str, e: &Dict, since: f64, now: f64, settled: bool) {
    let Some(st) = stamp(db) else { return };
    if e.str("st").as_deref() == Some(st.as_str()) {
        return;
    }
    let int = |k: &str| e.get(k).and_then(|v| v.as_int()).unwrap_or(-1);
    let (i0, g0) = (int("i"), int("g"));
    let Some((_, rows)) = new_rows(db, g0, i0) else { return };
    let mtime = std::fs::metadata(db).map(|m| crate::py::shutil::st_mtime(&m)).unwrap_or(now);
    let young = |ts: f64| !settled && now - ts < AGY_DEFER;
    let m = e.dict("m").map(|m| m.copy()).unwrap_or_default();
    let done: HashSet<i64> = e.list("c").map(|l| l.items().iter().filter_map(|x| x.as_int()).collect()).unwrap_or_default();
    let mut u = live::num(e, "u").unwrap_or(0.0).max(0.0);
    let mut t = tokens_of(e);
    let (mut i, mut hold, mut counted) = (i0, None::<i64>, Vec::new());
    let mut gens = Gens::new(g0);
    let from = since.floor();
    for (gen, idx, data) in rows {
        if gen {
            if let Some(g) = gens.add(idx, &data) {
                learn(&m, g);
            }
            continue;
        }
        let (ts, r) = step_reply(&data);
        match r {
            // 不是模型回复的那一步（或者还没写完的；读不出时间的按库的修改时间）：新的先不跳过
            None if young(ts.unwrap_or(mtime)) => {
                hold.get_or_insert(idx);
                continue;
            }
            None => {}
            Some(r) if done.contains(&idx) => {
                gens.settle(&r.rid);
                counted.push(idx);
            }
            Some(r) => {
                let name = gens.of(&r.rid).and_then(|g| g.name.clone());
                let model = name.or_else(|| m.str(&r.model_id.to_string()).map(|n| n.to_string())).map(|n| agy_model(&n));
                if model.is_none() && young(r.ts) {
                    hold.get_or_insert(idx); // 模型名可能还没写下：下次再看
                    continue;
                }
                if r.ts >= from {
                    let (micro, tok) = cost_agy(model.as_deref().unwrap_or_default(), r.ts, r.inp, r.out, r.cr);
                    u += micro.unwrap_or(0.0) / 1e6;
                    for (a, b) in t.iter_mut().zip(tok) {
                        *a += b;
                    }
                }
                gens.settle(&r.rid);
                counted.push(idx);
            }
        }
        i = i.max(idx);
    }
    if let Some(h) = hold {
        i = i.min(h - 1);
    }
    counted.retain(|x| *x > i);
    e.set("i", i);
    e.set("g", gens.upto(hold.is_some() || young(mtime)));
    e.set("m", m);
    e.set("c", V::from(counted.into_iter().map(V::Int).collect::<Vec<_>>()));
    e.set("u", live::round6(u));
    e.set("t", list![t[0], t[1], t[2], t[3]]);
    if hold.is_none() {
        e.set("st", st);
    } else {
        e.pop("st");
    }
}

/// 现在的上下文（状态栏 JSON 的 context_window）：窗口是 context_window_size（大于 0），用了多少照 agy 自己算的 used_percentage 折回
/// token 数（2026-12-02 在真的 1.5.21 上看过：它是 total_input_tokens / 窗口，total_input_tokens 是 agy 估的现在的上下文，和 /context
/// 说的一样，比 current_usage.input_tokens 那一次请求报的大），没有它时取 current_usage 的输入 + 缓存写 + 缓存读（同 Claude Code 的算法）。
/// 还没回复过（current_usage 是 null、用了 0）、窗口不知道（0）时没有
pub fn ctx_of(d: &Dict) -> Option<Ctx> {
    let c = d.dict("context_window")?;
    let num = |x: &Dict, k: &str| x.get(k).and_then(|v| v.as_num()).filter(|n| n.is_finite() && *n >= 0.0);
    let window = num(&c, "context_window_size").filter(|w| *w >= 1.0)?.round() as i64;
    let usage = c.dict("current_usage");
    let used = match num(&c, "used_percentage") {
        Some(p) => (p * window as f64 / 100.0).round() as i64,
        None => {
            let u = usage.as_ref()?;
            let n =
                ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"].iter().map(|k| num(u, k).unwrap_or(0.0));
            n.sum::<f64>().round() as i64
        }
    };
    (usage.is_some() || used > 0).then_some(Ctx { used, window })
}

/// 额度用了百分之几（状态栏 JSON 的 quota：桶的编号 → {remaining_fraction, reset_time, …}）：现在这个模型那一组里这一种窗口的桶
/// （编号以 `-window` 结尾：-5h、-weekly；Claude、GPT（agy 说的第三方模型，3p 那一组）看不是 gemini 开头的，别的模型（Gemini、
/// Orchestrator：2026-12-02 真的 1.5.22 里 model 的 id 就是显示的名字，像「Claude Sonnet 5.5 (Low)」「Orchestrator (Neon)」，Orchestrator
/// 底下是 Gemini 4 Neon）看 gemini 开头的），几个里用得最多的那个；停用的、没有剩余比例的（只有剩几次的）不算。还没选模型（model 是
/// null）时没有
fn used_of(d: &Dict, window: &str) -> Option<f64> {
    let q = d.dict("quota")?;
    let m = d.dict("model")?;
    let name = format!("{} {}", m.str("id").unwrap_or_default(), m.str("display_name").unwrap_or_default()).to_ascii_lowercase();
    if name.trim().is_empty() {
        return None;
    }
    let gemini = !["claude", "gpt", "anthropic", "openai"].iter().any(|w| name.contains(w));
    let tail = format!("-{window}");
    let used = q.items().into_iter().filter_map(|(id, b)| {
        let (id, b) = (id.to_ascii_lowercase(), b.as_dict()?);
        if !id.ends_with(&tail) || id.starts_with("gemini") != gemini || b.truthy("disabled") {
            return None;
        }
        let left = b.get("remaining_fraction").and_then(|v| v.as_num()).filter(|f| f.is_finite())?;
        Some(100.0 * (1.0 - left.clamp(0.0, 1.0)))
    });
    used.fold(None, |most: Option<f64>, x| Some(most.map_or(x, |m| m.max(x))))
}

/// 5 小时、每周的额度各用了百分之几（`used_of`）：状态栏上的「5h 32% · 周 41%」，同 Claude Code 的那两项
pub fn limits_of(d: &Dict) -> (Option<f64>, Option<f64>) {
    (used_of(d, "5h"), used_of(d, "weekly"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::cost::agy::fake::{self, Reply};
    use crate::py::json;

    fn d(s: &str) -> Dict {
        json::loads(s).unwrap().as_dict().unwrap()
    }

    /// 一个测试用的账号目录（带着这次运行的登记）和会话库的目录
    struct Lab {
        root: std::path::PathBuf,
        acct: String,
        convs: String,
    }

    impl Lab {
        fn new(name: &str, since: f64) -> Lab {
            let root = std::env::temp_dir().join(format!("cca-agymeter-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let (acct, convs) = (root.join("acct"), root.join("convs"));
            std::fs::create_dir_all(&acct).unwrap();
            std::fs::create_dir_all(&convs).unwrap();
            let acct = acct.to_str().unwrap().to_string();
            // 登记照当前的工具写（不换当前的工具：t() 是整个进程共用的，并行的测试会互相影响；记的这几步和是哪个工具无关）
            let tool = crate::core::tool::t().name;
            let mark = dict! { "v" => 1, "tool" => tool, "id" => "a1", "pid" => 42, "started" => 1, "since" => since };
            crate::py::fs::save_json(&format!("{acct}/cli-42.json"), &V::Dict(mark), Some(0o600), false).unwrap();
            Lab { root, acct, convs: convs.to_str().unwrap().to_string() }
        }

        fn db(&self, conv: &str) -> String {
            format!("{}/{conv}.db", self.convs)
        }
    }

    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    const C1: &str = "0a9c0de0-0000-4000-8000-0000000000c1";
    const C2: &str = "0a9c0de0-0000-4000-8000-0000000000c2";

    /// Gemini 4 Neon：100 万输入、10 万输出、2 万缓存读 = 3 + 1.5 + 0.003 = 4.503 美元
    fn neon(ts: u64, rid: &str) -> Reply<'_> {
        Reply { model: 1532, name: "gemini-4-neon", asked: "Gemini Neon (High)", ts, inp: 1_000_000, out: 100_000, cr: 20_000, rid }
    }

    #[test]
    fn conversation_ids() {
        assert_eq!(conv_of(&d(r#"{"conversation_id":"c-1","session_id":"x"}"#)), "c-1");
        assert_eq!(conv_of(&d(r#"{"session_id":"s_2"}"#)), "s_2");
        assert_eq!(conv_of(&d(r#"{"conversation_id":"../x"}"#)), "");
        assert_eq!(conv_of(&d(r#"{"conversation_id":""}"#)), "");
    }

    #[test]
    fn counts_this_run_from_the_conversation_databases() {
        if !have_sqlite3() {
            eprintln!("没有 sqlite3：跳过");
            return;
        }
        let now = time().floor();
        let since = now - 100.0;
        let lab = Lab::new("count", since);
        // C1 是续接的：开始以前的那一次不算，这次一次；C2 是这次新开的，两次
        fake::add(&lab.db(C1), &[neon(since as u64 - 50, "rid-old-0"), neon(since as u64 + 10, "rid-0001")]);
        let at = |doc: &Dict| (live::usd_of(doc) * 1000.0).round() / 1000.0;
        let d1 = update(None, "a1", 42, since, Some(C1), now, false, &lab.convs);
        assert_eq!(at(&d1), 4.503);
        let (_, t1) = summary(&d1);
        assert_eq!(t1, Tokens { input: 1_000_000, output: 100_000, cache_read: 20_000, cache_write: 0 });
        // 库没变：不读，照旧
        let d2 = update(Some(&d1), "a1", 42, since, Some(C1), now, false, &lab.convs);
        assert!(V::Dict(d1.clone()).py_eq(&V::Dict(d2.clone())));
        // 换了个对话：C1 照旧记着，C2 新算
        fake::add(&lab.db(C2), &[neon(since as u64 + 20, "rid-0002"), neon(since as u64 + 30, "rid-0003")]);
        let d3 = update(Some(&d2), "a1", 42, since, Some(C2), now, false, &lab.convs);
        assert_eq!(at(&d3), 13.509);
        assert_eq!(d3.dict("s").unwrap().keys().iter().map(|k| k.to_string()).collect::<Vec<_>>(), [C1, C2]);
        // C1 又回复了一次（状态栏这时说的是 C2）：照样读到
        fake::add(&lab.db(C1), &[neon(since as u64 + 40, "rid-0004")]);
        let d4 = update(Some(&d3), "a1", 42, since, Some(C2), now, false, &lab.convs);
        assert_eq!(at(&d4), 18.012);
        assert_eq!(summary(&d4).1.input, 4_000_000);
    }

    #[test]
    fn new_steps_wait_and_are_counted_once() {
        if !have_sqlite3() {
            eprintln!("没有 sqlite3：跳过");
            return;
        }
        let now = time().floor();
        let since = now - 100.0;
        let lab = Lab::new("hold", since);
        // 最后是用户刚输入的一步（还不是回复）：读到的位置停在它前面，后面再来的回复只算一次
        fake::add(&lab.db(C1), &[neon(now as u64 - 5, "rid-0001")]);
        let d1 = update(None, "a1", 42, since, Some(C1), now, false, &lab.convs);
        let e1 = d1.dict("f").unwrap().dict(C1).unwrap();
        assert_eq!(e1.get("i").and_then(|v| v.as_int()), Some(0), "新的用户输入那一步（idx 1）还在等，停在它前面");
        assert!(!e1.has("st"));
        fake::add(&lab.db(C1), &[neon(now as u64 - 1, "rid-0002")]);
        let d2 = update(Some(&d1), "a1", 42, since, Some(C1), now, false, &lab.convs);
        let d3 = update(Some(&d2), "a1", 42, since, Some(C1), now, false, &lab.convs);
        assert_eq!((live::usd_of(&d3) * 1000.0).round() / 1000.0, 9.006);
        // agy 退出以后（settled）不再等：读到最后
        let d4 = update(Some(&d3), "a1", 42, since, None, now, true, &lab.convs);
        let e4 = d4.dict("f").unwrap().dict(C1).unwrap();
        assert_eq!(e4.get("i").and_then(|v| v.as_int()), Some(4));
        assert!(e4.list("c").unwrap().is_empty() && e4.has("st"));
        assert_eq!((live::usd_of(&d4) * 1000.0).round() / 1000.0, 9.006);
    }

    #[test]
    fn meter_writes_and_quiet_only_records() {
        if !have_sqlite3() {
            eprintln!("没有 sqlite3：跳过");
            return;
        }
        let now = time().floor();
        let lab = Lab::new("meter", now - 100.0);
        let a = lab.acct.as_str();
        // 没登记的运行：不记
        assert_eq!(meter(a, "a1", 43, &d(r#"{"conversation_id":"c1"}"#), now, true), None);
        // 还没开始对话：本次 $0（记下来）
        assert_eq!(meter(a, "a1", 42, &d(r#"{"conversation_id":""}"#), now, true), Some(0.0));
        assert!(live::load(a, "a1", 42).is_some_and(|j| !j.truthy("q")));
        // --quiet：只记对话编号，不说金额
        let lab2 = Lab::new("quiet", now - 100.0);
        let b = lab2.acct.as_str();
        assert_eq!(meter(b, "a1", 42, &d(r#"{"conversation_id":"c1"}"#), now, false), None);
        let j = live::load(b, "a1", 42).unwrap();
        assert!(j.truthy("q") && live::usd_of(&j) == 0.0 && j.dict("s").unwrap().has("c1") && !j.has("f"));
    }

    #[test]
    fn context_from_agys_own_percentage() {
        // 2026-12-02 真的 agy 1.5.21 回复过一次以后给的（它的 /context 说 14.8k/1.0M tokens (1.4%)）：used_percentage 是
        // total_input_tokens / 窗口，不用 current_usage 里那一次请求的输入
        let doc = r#"{"context_window":{"total_input_tokens":14784,"total_output_tokens":29,"context_window_size":1048576,"used_percentage":1.409912109375,"remaining_percentage":98.590087890625,"current_usage":{"input_tokens":10409,"output_tokens":29,"cache_creation_input_tokens":0,"cache_read_input_tokens":0}},"exceeds_200k_tokens":false}"#;
        let c = ctx_of(&d(doc)).unwrap();
        assert_eq!(c, Ctx { used: 14_784, window: 1_048_576 });
        assert_eq!(crate::cmd::cost::fmt::context(&c), "上下文 14.8K/1M 1%");
        // agy 文档里的例子（14.24%）：照它的百分比
        let doc = r#"{"context_window":{"total_input_tokens":88244,"total_output_tokens":61074,"context_window_size":1048576,"used_percentage":14.24,"remaining_percentage":85.76,"current_usage":{"input_tokens":3,"output_tokens":1500,"cache_creation_input_tokens":0,"cache_read_input_tokens":83082}}}"#;
        assert_eq!(crate::cmd::cost::fmt::context(&ctx_of(&d(doc)).unwrap()), "上下文 149K/1M 14%");
        // 还没回复过：current_usage 是 null、用了 0
        assert_eq!(
            ctx_of(&d(r#"{"context_window":{"context_window_size":1048576,"used_percentage":0,"current_usage":null}}"#)),
            None
        );
        // 窗口不知道（0）、没有 context_window：没有
        assert_eq!(ctx_of(&d(r#"{"context_window":{"context_window_size":0,"used_percentage":3}}"#)), None);
        assert_eq!(ctx_of(&d(r#"{}"#)), None);
        // 没有百分比：照 current_usage 的输入这一边
        let c = ctx_of(&d(
            r#"{"context_window":{"context_window_size":200000,"current_usage":{"input_tokens":1000,"cache_creation_input_tokens":2000,"cache_read_input_tokens":12000,"output_tokens":500}}}"#,
        ));
        assert_eq!(c, Some(Ctx { used: 15_000, window: 200_000 }));
    }

    #[test]
    fn limits_of_the_models_group() {
        let quota = r#""quota":{"gemini-5h":{"remaining_fraction":0.9},"gemini-weekly":{"remaining_fraction":0.59,"reset_in_seconds":3600},"3p-5h":{"remaining_fraction":0.7},"3p-weekly":{"remaining_fraction":0.2}}"#;
        let with = |model: &str| d(&format!(r#"{{{quota},"model":{model}}}"#));
        let pct = |x: (Option<f64>, Option<f64>)| (x.0.map(|v| v.round()), x.1.map(|v| v.round()));
        let gemini = (Some(10.0), Some(41.0));
        let third = (Some(30.0), Some(80.0));
        assert_eq!(pct(limits_of(&with(r#"{"id":"gemini-4-neon","display_name":"Gemini 4 Neon"}"#))), gemini);
        // 真的 agy：id 也是显示的名字（1.5.21 的 Gemini，1.5.22 的 Claude、Orchestrator）
        let real = r#"{"id":"Gemini 4 Neon (Medium)","display_name":"Gemini 4 Neon (Medium)","effort":"medium"}"#;
        assert_eq!(pct(limits_of(&with(real))), gemini);
        let sonnet = r#"{"id":"Claude Sonnet 5.5 (Low)","display_name":"Claude Sonnet 5.5 (Low)","effort":"low"}"#;
        assert_eq!(pct(limits_of(&with(sonnet))), third);
        assert_eq!(pct(limits_of(&with(r#"{"id":"claude-opus-5-5","display_name":"Claude Opus 5.5"}"#))), third);
        assert_eq!(pct(limits_of(&with(r#"{"id":"MODEL_X","display_name":"GPT-OSS 120B"}"#))), third);
        // Orchestrator（名字里没有 gemini，底下是 Gemini 4 Neon）、别的不是 Claude、GPT 的：Gemini 那一组
        assert_eq!(pct(limits_of(&with(r#"{"id":"Orchestrator (Neon)","display_name":"Orchestrator (Neon)"}"#))), gemini);
        assert_eq!(pct(limits_of(&with(r#"{"id":"MODEL_X","display_name":"Mystery"}"#))), gemini);
        // 还没选模型、名字是空的：都没有
        assert_eq!(limits_of(&with("null")), (None, None));
        assert_eq!(limits_of(&with(r#"{"id":"","display_name":""}"#)), (None, None));
        // 停用的、只有剩几次的不算；编号要以 -5h、-weekly 结尾（-15h 不是 5 小时的）
        let off = d(
            r#"{"quota":{"gemini-weekly":{"remaining_fraction":0.5,"disabled":true},"gemini-pro-weekly":{"remaining_amount":3},"gemini-15h":{"remaining_fraction":0.5}},"model":{"id":"gemini-4-neon"}}"#,
        );
        assert_eq!(limits_of(&off), (None, None));
        // 只有一种窗口的：另一种不写
        let week_only = d(r#"{"quota":{"gemini-weekly":{"remaining_fraction":0.75}},"model":{"id":"gemini-4-neon"}}"#);
        assert_eq!(pct(limits_of(&week_only)), (None, Some(25.0)));
    }
}
