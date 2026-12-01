//! 补缺口：会话记录里没有的用量，照 Claude Code 自己记的合计（cost-state）补上。
//!
//! 会话记录里每次请求有一行用量，可是有的请求不进会话记录：压缩上下文时写摘要的那一次、Haiku 的小请求，网页搜索的次数也不写
//! （回复里的 server_tool_use 一直是 0）。Claude Code 每次退出时在会话记录最后写一行 cost-state：这个会话到这时的合计（续接的
//! 会话接着以前的算），modelUsage 里按模型分输入、输出、缓存读、5 分钟和 1 小时的缓存写、网页搜索次数。cca 照会话记录、按自己的
//! 价格表算的和它逐项对得上，差的就是没进会话记录的那些（docs/dev/cost.md「补缺口」）。
//!
//! 每个主会话在 scan.json 的 ss 里有一行（键是 claude:<会话 id>）：
//! - t0：主会话记录里第一个时间（合计从哪儿算起、从头重算时会话开始得早不早都和它比）
//! - w：主会话里最近一条回复是谁的（身份；认不出是谁的是空的）
//! - m：最后一个合计以前算进来的（主会话、子代理的回复经 add() 算进来了才记：去重、35 天这些规则照旧），按模型：金额、输入、
//!   输出、缓存读、5 分钟缓存写、1 小时缓存写、网页搜索
//! - p、n：最后一个合计以后算进来的（续接以后正在运行的那一次），下一个合计到了时并进 m。主会话的回复按位置分；子代理的按时间：
//!   不早于最后一个合计以后主会话的第一条回复（n）的是这一次的
//! - b：认了的合计 [它前面最后一条回复的时间, 那时是谁, 按模型：输入、输出、缓存读、5 分钟、1 小时、网页搜索]。每一项都不比上一个
//!   小、至少有一项更大才认（同一次写了几遍、重读到以前的都不认），那条回复的时间不像样的不认（和不算的回复一样）；和上一个
//!   在同一个小时、是同一个人的换掉上一个
//! - g：已经补进 h、hm（认不出是谁的进 orphan、om）的：小时 → 身份 → 模型 → 金额、输入、输出、缓存读、缓存写
//! - f：不补的原因（以前补过的退回去）
//!
//! 主会话记录没了的会话去掉这一行（cost_scan 里和 owners 一起；补了的留在小时数据里）。
//!
//! 每一遍读完（gap_settle）：缺口 = 最后一个合计 − m，逐模型、逐项，小于 0 的算 0；按每次运行合计增加了多少分给各次运行（最后
//! 一次拿余下的），记在那次运行最后一条回复的那个小时、那时是谁的名下。金额只按模型的标价算（长上下文、快速模式、只在美国推理
//! 这些从合计里看不出来），网页搜索一次 0.01 美元。和 g 比，把差的加进去（请求数不动），再记下新的 g：重读、重算都不会重复补。
//!
//! 不补的（合计里带着这个会话以外的用量，或者不知道以前算了多少，补了会多算）：
//! - fork：derived-from 里有别的会话（分出来的、/clear 以后的新会话）
//! - unanchored：合计开始的时间（startTime）比会话记录的第一行早 GAP_ANCHOR 以上（续接别的会话、带着那边的合计）；没写的也不补
//! - partial：建这一行时文件已经读过一部分（主会话记录一度不在、这一行去掉了）；不是第一次全读、读到了 35 天以前的回复（不算了）；
//!   从头重算、要留着以前的小时数据（cost_keep_old）时，会话开始得比现在还在的最早的会话记录还早（文件可能被删掉了一部分）
//! - copied：这一行是这一遍新建的，主会话里却有别处已经算过的回复（拷来的会话记录）
//! - api：有在第三方 API 账号下的运行（不是订阅的用量，那些回复不算）
//! - 要补的金额比算进来的还多（不记在 f 里，每一遍都看）

use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// 合计开始的时间（cost-state 的 startTime）最多可以比会话记录的第一行早这么多秒（进程先起来、后写第一行）。实测正常的会话
/// 大多在 10 分钟以内（晚了 15～62 分钟的 3 个照样不补，少补约 5.5 美元），带着别的会话的合计的早了一天以上
const GAP_ANCHOR: f64 = 600.0;
/// 不补的原因（f）
const FORK: &str = "fork";
const UNANCHORED: &str = "unanchored";
const PARTIAL: &str = "partial";
const COPIED: &str = "copied";
const API: &str = "api";
/// 账本里计数的上限（和 counts_ok 一样）
const GAP_MAX: i64 = 1_000_000_000_000_000;

/// 一个合计：模型 → 输入、输出、缓存读、5 分钟缓存写、1 小时缓存写、网页搜索次数
type Totals = BTreeMap<String, [i64; 6]>;
/// 算进来的：模型 → 金额（百万分之一美元）、输入、输出、缓存读、5 分钟缓存写、1 小时缓存写、网页搜索次数
type Counted = BTreeMap<String, [i64; 7]>;
/// 补的：(小时, 身份, 模型) → 金额、输入、输出、缓存读、缓存写（h 里的第 0、2～5 项）
type Filled = BTreeMap<(i64, String, String), [i64; 5]>;

/// 列表里的 N 个整数（缺的、不是整数的算 0）
fn ints<const N: usize>(x: &V) -> [i64; N] {
    let mut out = [0; N];
    if let Some(l) = x.as_list() {
        for (o, v) in out.iter_mut().zip(l.items()) {
            *o = v.as_int().unwrap_or(0);
        }
    }
    out
}

pub(super) fn int_list(xs: &[i64]) -> V {
    V::List(List::from_vec(xs.iter().map(|x| V::Int(*x)).collect()))
}

/// {模型: [N 个整数]} → 有序的表
pub(super) fn by_model<const N: usize>(d: Option<Dict>) -> BTreeMap<String, [i64; N]> {
    d.map(|d| d.items().into_iter().map(|(m, x)| (m.to_string(), ints::<N>(&x))).collect()).unwrap_or_default()
}

pub(super) fn model_dict<const N: usize>(m: &BTreeMap<String, [i64; N]>) -> Dict {
    let d = Dict::new();
    for (k, v) in m {
        d.set(k.as_str(), int_list(v));
    }
    d
}

/// 身份的写法：空的（认不出是谁的）或者 cost_ident_ok
fn who_ok(w: &str) -> bool {
    w.is_empty() || cost_ident_ok(w)
}

/// scan.json 里账本的一行的样子（cost_load_scan 核对，不对就从头重算：g 对不上的话会重复补）
pub(super) fn row_ok(r: &V) -> bool {
    let Some(r) = r.as_dict() else { return false };
    let ints_ok = |x: &V, n: usize| {
        x.as_list().is_some_and(|l| l.len() == n && l.items().iter().all(|x| matches!(x, V::Int(i) if (0..=GAP_MAX).contains(i))))
    };
    let models_ok = |x: &V, n: usize| x.as_dict().is_some_and(|d| d.items().iter().all(|(m, x)| model_name_ok(m) && ints_ok(x, n)));
    let num = |k: &str| r.get(k).map(|x| x.as_num().is_some());
    let boundary = |e: &V| {
        e.as_list().is_some_and(|e| {
            e.len() == 3 && e.at(0).as_num().is_some() && e.at(1).as_str().is_some_and(who_ok) && models_ok(&e.at(2), 6)
        })
    };
    let filled = |g: &V| {
        g.as_dict().is_some_and(|g| {
            g.items().iter().all(|(h, ids)| {
                COST_HOUR_RE.matches(h)
                    && ids.as_dict().is_some_and(|ids| ids.items().iter().all(|(w, ms)| who_ok(w) && models_ok(ms, 5)))
            })
        })
    };
    num("t0") != Some(false)
        && num("n") != Some(false)
        && r.get("w").is_some_and(|w| w.as_str().is_some_and(who_ok))
        && r.get("f").is_none_or(|f| f.is_str())
        && r.get("m").is_some_and(|m| models_ok(&m, 7))
        && r.get("p").is_none_or(|p| models_ok(&p, 7))
        && r.get("b").is_some_and(|b| b.as_list().is_some_and(|b| b.items().iter().all(boundary)))
        && r.get("g").is_some_and(|g| filled(&g))
}

/// cost-state 那一行里按模型的合计（模型名照回复的写法：cost_model）；没有 modelUsage、一个模型都没有的是 None
fn totals_of(d: &Dict) -> Option<Totals> {
    let mut out = Totals::new();
    for (name, u) in d.dict("modelUsage")?.items() {
        let Some(u) = u.as_dict() else { continue };
        let model = cost_model(Some(&V::from(&*name)));
        if model.is_empty() || model == "<synthetic>" {
            continue;
        }
        let n = |k: &str| cost_int(u.get(k));
        let (mut w5, w1) = (n("cacheCreationEphemeral5mInputTokens"), n("cacheCreationEphemeral1hInputTokens"));
        if w5 == 0 && w1 == 0 {
            w5 = n("cacheCreationInputTokens");
        }
        let add = [n("inputTokens"), n("outputTokens"), n("cacheReadInputTokens"), w5, w1, n("webSearchRequests")];
        let e = out.entry(model).or_insert([0; 6]);
        for (x, a) in e.iter_mut().zip(add) {
            *x += a;
        }
    }
    (!out.is_empty()).then_some(out)
}

/// new 是 last 以后的又一个合计：每个模型的每一项都不比它小（没有少了的模型）、至少有一项更大
fn grew(last: &Totals, new: &Totals) -> bool {
    let mut more = new.keys().any(|m| !last.contains_key(m));
    for (m, l) in last {
        let Some(n) = new.get(m) else { return false };
        for (a, b) in l.iter().zip(n) {
            if b < a {
                return false;
            }
            more |= b > a;
        }
    }
    more
}

/// 缺口（最后一个合计 − 算进来的，逐模型、逐项，小于 0 的算 0）分给各次运行：按每次运行合计增加了多少（runs 是认了的合计，
/// 一个比一个大），最后一次拿余下的。返回每次运行的那一份
fn shares(runs: &[Totals], counted: &Counted) -> Vec<Totals> {
    let mut out = vec![Totals::new(); runs.len()];
    let Some(last) = runs.last() else { return out };
    for (m, total) in last {
        let have = counted.get(m).copied().unwrap_or([0; 7]);
        for c in 0..6 {
            let gap = (total[c] - have[c + 1]).max(0);
            let (mut left, mut prev) = (gap, 0);
            for (k, run) in runs.iter().enumerate() {
                if left == 0 {
                    break;
                }
                let now = run.get(m).map_or(0, |r| r[c]);
                let part =
                    if k + 1 == runs.len() { left } else { (gap as i128 * (now - prev).max(0) as i128 / total[c] as i128) as i64 };
                prev = now;
                left -= part;
                if part > 0 {
                    out[k].entry(m.clone()).or_insert([0; 6])[c] += part;
                }
            }
        }
    }
    out
}

/// 补的这一份折多少钱：只按模型的标价（看不出长上下文、快速模式、只在美国推理），网页搜索一次 CLAUDE_WEB_SEARCH；价格表里
/// 没有、也估不出的模型是 0（和回复一样：没有公开价格的不算钱）
fn flat_micro(model: &str, t: &[i64; 6]) -> i64 {
    let Some((key, _)) = claude_priced_by(model) else { return 0 };
    let Some((_, [pin, p5, p1, pr, pout])) = CLAUDE_PRICES.iter().find(|(name, _)| *name == key) else { return 0 };
    let tokens = t[0] as f64 * pin + t[1] as f64 * pout + t[2] as f64 * pr + t[3] as f64 * p5 + t[4] as f64 * p1;
    num::half_up(tokens + t[5] as f64 * CLAUDE_WEB_SEARCH)
}

/// 这个会话现在该补的（不补的会话是空的）
fn plan(row: &Dict) -> Filled {
    let mut out = Filled::new();
    if row.has("f") {
        return out;
    }
    let (mut runs, mut at) = (Vec::new(), Vec::new());
    for e in row.list("b").map(|b| b.items()).unwrap_or_default() {
        let Some(e) = e.as_list() else { continue };
        let hour = hour_floor(e.at(0).as_num().unwrap_or(0.0));
        at.push((hour, e.at(1).py_str()));
        runs.push(by_model::<6>(e.at(2).as_dict()));
    }
    let counted = by_model::<7>(row.dict("m"));
    for ((hour, who), part) in at.into_iter().zip(shares(&runs, &counted)) {
        for (m, t) in part {
            let e = out.entry((hour, who.clone(), m.clone())).or_insert([0; 5]);
            for (x, a) in e.iter_mut().zip([flat_micro(&m, &t), t[0], t[1], t[2], t[3] + t[4]]) {
                *x += a;
            }
        }
    }
    out.retain(|_, e| e.iter().any(|x| *x != 0));
    // 要补的比算进来的还多：合计里多半带着别的会话的（没认出来的分出来的会话、拷来的记录），不补
    let filled: i64 = out.values().map(|e| e[0]).sum();
    let have: i64 = counted.values().map(|e| e[0]).sum();
    if filled > have {
        out.clear();
    }
    out
}

/// g：小时 → 身份 → 模型 → 5 项
pub(super) fn filled_of(g: Option<Dict>) -> Filled {
    let mut out = Filled::new();
    for (hour, ids) in g.map(|g| g.items()).unwrap_or_default() {
        for (who, ms) in ids.as_dict().map(|d| d.items()).unwrap_or_default() {
            for (m, x) in by_model::<5>(ms.as_dict()) {
                out.insert((text::to_int(&hour).unwrap_or(0), who.to_string(), m), x);
            }
        }
    }
    out
}

fn filled_dict(f: &Filled) -> Dict {
    let g = Dict::new();
    for ((hour, who, m), x) in f {
        sub_dict(&sub_dict(&g, &hour.to_string()), who).set(m.as_str(), int_list(x));
    }
    g
}

/// 补的变化（d：金额、输入、输出、缓存读、缓存写）加进那个小时：h、hm 里那个身份的（认不出是谁的进 orphan、om），每一项不小于 0，
/// 都变成 0 了的那一项去掉
fn apply(j: &Dict, (hour, who, model): &(i64, String, String), d: [i64; 5]) {
    let key = hour.to_string();
    let (rows, mrows) = hour_tables(j, who);
    let models = sub_dict(&mrows, &key);
    for (t, k) in [(&rows, key.as_str()), (&models, model.as_str())] {
        let r = t.setdefault(k, list![0, 0, 0, 0, 0, 0, 0]).as_list().expect("scan.json 核对过");
        for (i, x) in [0usize, 2, 3, 4, 5].into_iter().zip(d) {
            r.set(i, (r.at(i as isize).as_int().unwrap_or(0) + x).max(0));
        }
        if r.items().iter().all(|x| x.as_int() == Some(0)) {
            t.pop(k);
        }
    }
    if models.is_empty() {
        mrows.pop(&key);
    }
}

impl CostScan {
    /// 读一个 Claude 会话记录文件里新增的部分以前：找到这个会话的账本那一行（主会话的没有就建：从文件中间开始读的不知道以前算了
    /// 多少，是 partial）
    pub(super) fn gap_open(&mut self, kind: FileKind, sid: &str, start: i64) {
        self.gap_row = None;
        self.gap_new = false;
        self.gap_t0 = false;
        self.gap_keys.clear();
        if kind == FileKind::Rollout {
            return;
        }
        let ss = self.j.dict("ss").expect("scan.json 核对过");
        let key = format!("claude:{sid}");
        let row = match ss.dict(&key) {
            Some(row) => row,
            None if kind == FileKind::Main => {
                let row = dict! { "w" => "", "m" => Dict::new(), "b" => List::new(), "g" => Dict::new() };
                if start > 0 {
                    row.set("f", PARTIAL);
                }
                ss.set(key.as_str(), &row);
                self.gap_fresh.insert(sid.to_string());
                row
            }
            None => return,
        };
        self.gap_new = self.gap_fresh.contains(sid);
        self.gap_t0 = kind == FileKind::Main && !row.has("t0") && !row.has("f");
        self.gap_row = Some(row);
    }

    /// 还在补的那一行（不补的、没有的是 None）
    fn gap_live(&self) -> Option<Dict> {
        self.gap_row.clone().filter(|r| !r.has("f"))
    }

    /// 主会话记录里还没找到第一个时间时，每一行看一下（"timestamp" 第一次出现的地方）
    pub(super) fn gap_first(&mut self, raw: &[u8]) {
        const KEY: &[u8] = b"\"timestamp\":\"";
        let Some(i) = raw.windows(KEY.len()).position(|w| w == KEY) else { return };
        let rest = &raw[i + KEY.len()..];
        let Some(end) = rest.iter().take(40).position(|b| *b == b'"') else { return };
        let Ok(text_) = std::str::from_utf8(&rest[..end]) else { return };
        let Ok(Some(ts)) = cost_ts(Some(&V::from(text_))) else { return };
        if let Some(row) = &self.gap_row {
            row.set("t0", ts);
        }
        self.gap_t0 = false;
    }

    /// 主会话里的一行 cost-state（cur 是这个文件读到哪、ts 是它前面最后一条回复的时间）
    pub(super) fn gap_cost_state(&mut self, cur: &Dict, raw: &[u8]) -> R<()> {
        let Some(row) = self.gap_live() else { return Ok(()) };
        let d = line_doc(raw)?;
        if d.str("type").as_deref() != Some("cost-state") {
            return Ok(());
        }
        // 这个文件里前面还没有回复（不知道算在哪次运行），或者那条回复的时间不像样（不算的回复也记进 cur：补的会记在不像样的
        // 小时上，scan.json 下一遍就核对不过了）：这一个不认，下一个合计照样补上
        let t = cur.get("ts").and_then(|t| t.as_num()).filter(|t| self.ts_ok(*t));
        let (Some(t), Some(now)) = (t, totals_of(&d)) else { return Ok(()) };
        let b = row.list("b").expect("scan.json 核对过");
        let prev = b.items().last().and_then(|e| e.as_list());
        if !grew(&by_model::<6>(prev.as_ref().and_then(|e| e.at(2).as_dict())), &now) {
            return Ok(());
        }
        let start = d.get("startTime").and_then(|s| s.as_num()).map(|ms| ms / 1000.0);
        let t0 = row.get("t0").and_then(|t| t.as_num());
        if !matches!((start, t0), (Some(s), Some(t0)) if s >= t0 - GAP_ANCHOR) {
            row.set("f", UNANCHORED);
            return Ok(());
        }
        // 上一次以后算进来的都是这一次以前的了
        if let Some(p) = row.pop("p").and_then(|p| p.as_dict()) {
            let m = sub_dict(&row, "m");
            for (model, x) in p.items() {
                add_counts(&m, &model, &x);
            }
        }
        row.pop("n");
        let who = row.str("w").unwrap_or_default();
        let entry = list![t, &*who, model_dict(&now)];
        match prev {
            Some(e) if e.at(0).as_num().map(hour_floor) == Some(hour_floor(t)) && e.at(1).as_str() == Some(&*who) => {
                b.set(b.len() - 1, entry)
            }
            _ => b.push(entry),
        }
        Ok(())
    }

    /// 主会话里的一行 derived-from：有别的会话（分出来的、/clear 以后的）就不补
    pub(super) fn gap_derived(&mut self, sid: &str, raw: &[u8]) -> R<()> {
        let Some(row) = self.gap_live() else { return Ok(()) };
        let d = line_doc(raw)?;
        if d.str("type").as_deref() != Some("derived-from") {
            return Ok(());
        }
        let ids = d.list("sessions").map(|l| l.items()).unwrap_or_default();
        if ids.iter().any(|s| s.as_dict().and_then(|s| s.str("id")).is_some_and(|id| &*id != sid)) {
            row.set("f", FORK);
        }
        Ok(())
    }

    /// 主会话里的一条回复是谁的（身份；认不出是谁的是空的）：之后的合计记在他名下
    pub(super) fn gap_who(&self, who: &V) {
        if let Some(row) = &self.gap_row {
            row.set("w", if who.truthy() { format!("claude:{}", who.py_str()) } else { String::new() });
        }
    }

    /// 在第三方 API 账号下的回复（不算）：这个会话不补
    pub(super) fn gap_api(&self) {
        if let Some(row) = self.gap_live() {
            row.set("f", API);
        }
    }

    /// 一条没算进来的回复（add 返回了 false）：这一遍新建的那一行碰到不算了的老回复、主会话里有别处算过的回复，就不知道以前
    /// 算了多少
    pub(super) fn gap_check(&mut self, kind: FileKind, ts: f64, key: (u8, u64)) {
        if !self.gap_new {
            return;
        }
        let Some(row) = self.gap_live() else { return };
        if !self.first && ts < self.cut {
            row.set("f", PARTIAL);
        } else if kind == FileKind::Main && self.seen.has(key.0, key.1) && !self.gap_keys.contains(&key.1) {
            row.set("f", COPIED);
        }
    }

    /// 算进来了的一条回复（add 返回了 true）记进账本：最后一个合计以后的进 p，以前的进 m
    pub(super) fn gap_count(&mut self, kind: FileKind, ts: f64, key: (u8, u64), model: &str, micro: Option<f64>, u: &Dict) {
        if self.gap_new && kind == FileKind::Main {
            self.gap_keys.insert(key.1);
        }
        let Some(row) = self.gap_live() else { return };
        let pend = if kind == FileKind::Main {
            let after = row.list("b").is_some_and(|b| !b.is_empty());
            if after && !row.has("n") {
                row.set("n", ts);
            }
            after
        } else {
            row.get("n").and_then(|n| n.as_num()).is_some_and(|n| ts >= n)
        };
        let t = claude_tokens(u);
        let add = [micro.map_or(0, num::half_up), t[0], t[1], t[2], t[3], t[4], claude_searches(u)];
        add_counts(&sub_dict(&row, if pend { "p" } else { "m" }), model, &int_list(&add));
    }

    /// 一遍读完：每个会话现在该补的和以前补的（g）比，差的加进小时数据，记下新的
    pub(super) fn gap_settle(&mut self) {
        // 从头重算、要留着以前的小时数据时（cost_keep_old：早于现在还在的最早的会话记录的小时照以前的）：开始得比这还早的会话，
        // 有的文件（子代理的）可能已经被 Claude Code 删掉了，算进来的少了它们、合计里却有，补的会和留着的以前的小时重复：不补
        let kept = self.j.dict("old").is_some_and(|o| ["h", "orphan"].iter().any(|k| o.get(k).is_some_and(|x| x.truthy())));
        let lo = self.oldest.iter().find(|(t, _)| *t == "claude").map(|(_, m)| *m).filter(|_| kept);
        let ss = self.j.dict("ss").expect("scan.json 核对过");
        for (_, row) in ss.items() {
            let Some(row) = row.as_dict() else { continue };
            if lo.is_some_and(|lo| !row.has("f") && row.get("t0").and_then(|t| t.as_num()).is_some_and(|t0| t0 < lo)) {
                row.set("f", PARTIAL);
            }
            let want = plan(&row);
            let had = filled_of(row.dict("g"));
            if want == had {
                continue;
            }
            let keys: BTreeSet<&(i64, String, String)> = want.keys().chain(had.keys()).collect();
            for k in keys {
                let (w, h) = (want.get(k).copied().unwrap_or([0; 5]), had.get(k).copied().unwrap_or([0; 5]));
                let d = [w[0] - h[0], w[1] - h[1], w[2] - h[2], w[3] - h[3], w[4] - h[4]];
                if d != [0; 5] {
                    apply(&self.j, k, d);
                }
            }
            row.set("g", filled_dict(&want));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tot(rows: &[(&str, [i64; 6])]) -> Totals {
        rows.iter().map(|(m, x)| (m.to_string(), *x)).collect()
    }

    #[test]
    fn totals_from_cost_state() {
        let d = json::loads(
            r#"{"type":"cost-state","startTime":1796000000000,"modelUsage":{
                "claude-opus-5-5":{"inputTokens":10,"outputTokens":20,"thinkingTokens":5,"cacheReadInputTokens":30,
                  "cacheCreationInputTokens":40,"cacheCreationEphemeral5mInputTokens":15,"cacheCreationEphemeral1hInputTokens":25,
                  "webSearchRequests":2,"costUSD":1.5},
                "claude-opus-5-5[1m]":{"inputTokens":1,"outputTokens":1,"cacheReadInputTokens":1,"cacheCreationInputTokens":7},
                "<synthetic>":{"inputTokens":9},
                "claude-haiku-5-5-20261001":{"inputTokens":3,"outputTokens":true}}}"#,
        )
        .unwrap()
        .as_dict()
        .unwrap();
        // 同一个模型的几种写法加在一起；没分 5 分钟、1 小时的缓存写都算 5 分钟的；不是整数的算 0
        assert_eq!(
            totals_of(&d),
            Some(tot(&[("claude-opus-5-5", [11, 21, 31, 22, 25, 2]), ("claude-haiku-5-5", [3, 0, 0, 0, 0, 0])]))
        );
        assert_eq!(totals_of(&json::loads(r#"{"type":"cost-state","modelUsage":{}}"#).unwrap().as_dict().unwrap()), None);
    }

    #[test]
    fn grew_only_forward() {
        let a = tot(&[("m", [1, 1, 1, 1, 1, 0])]);
        assert!(grew(&Totals::new(), &a));
        assert!(!grew(&a, &a), "同一个合计写了两遍");
        assert!(grew(&a, &tot(&[("m", [1, 1, 1, 1, 1, 1])])));
        assert!(grew(&a, &tot(&[("m", [1, 1, 1, 1, 1, 0]), ("h", [0, 0, 0, 0, 0, 0])])), "多了一个模型");
        assert!(!grew(&a, &tot(&[("m", [2, 2, 2, 2, 0, 9])])), "有一项变小了（重读到以前的、合计重新算起）");
        assert!(!grew(&a, &tot(&[("h", [9, 9, 9, 9, 9, 9])])), "少了一个模型");
    }

    #[test]
    fn shares_follow_each_run() {
        // 三次运行：输入的合计 100 → 100 → 400，算进来 250：缺口 150 按 100 : 0 : 300 分，最后一次拿余下的
        let runs = [tot(&[("m", [100, 0, 0, 0, 0, 1])]), tot(&[("m", [100, 0, 0, 0, 0, 1])]), tot(&[("m", [400, 7, 0, 0, 0, 3])])];
        let counted: Counted = [("m".to_string(), [0, 250, 7, 0, 0, 0, 0])].into_iter().collect();
        let s = shares(&runs, &counted);
        assert_eq!(s[0], tot(&[("m", [37, 0, 0, 0, 0, 1])]));
        assert_eq!(s[1], Totals::new());
        assert_eq!(s[2], tot(&[("m", [113, 0, 0, 0, 0, 2])]), "输出算够了：不补；网页搜索 3 次按 1 : 0 : 2");
        // 算进来的比合计还多：不补，也不扣
        let over: Counted = [("m".to_string(), [0, 999, 999, 0, 0, 0, 9])].into_iter().collect();
        assert!(shares(&runs, &over).iter().all(|s| s.is_empty()));
    }

    #[test]
    fn flat_price() {
        // opus 5.5：输入 4、输出 20、缓存读 0.2、5 分钟 5、1 小时 8 美元 / 百万；网页搜索一次 0.01 美元
        assert_eq!(flat_micro("claude-opus-5-5", &[1000, 100, 1000, 100, 100, 0]), 4000 + 2000 + 200 + 500 + 800);
        assert_eq!(flat_micro("claude-opus-5-5", &[0, 0, 0, 0, 0, 3]), 30000);
        assert_eq!(flat_micro("claude-opus-5-6", &[1000, 0, 0, 0, 0, 0]), 4000, "新版本按同系列的估");
        assert_eq!(flat_micro("claude-new-9", &[1000, 0, 0, 0, 0, 1]), 0, "没有公开价格");
    }

    #[test]
    fn plan_splits_by_run_and_guards() {
        let hour = 1796000400.0_f64; // 不是整点
        let row = dict! {
            "w" => "claude:aaaaaaaa",
            "m" => dict! { "claude-opus-5-5" => list![8000, 1000, 100, 0, 0, 0, 0] },
            "b" => list![
                list![hour, "claude:aaaaaaaa", dict! { "claude-opus-5-5" => list![1000, 100, 0, 0, 0, 0] }],
                list![hour + 7200.0, "claude:bbbbbbbb", dict! { "claude-opus-5-5" => list![1500, 100, 0, 0, 0, 0], "claude-haiku-5-5" => list![200, 10, 0, 0, 0, 0] }],
            ],
            "g" => Dict::new(),
        };
        let h0 = (hour as i64) / 3600 * 3600;
        let want: Filled = [
            ((h0, "claude:aaaaaaaa".to_string(), "claude-opus-5-5".to_string()), [1332, 333, 0, 0, 0]),
            ((h0 + 7200, "claude:bbbbbbbb".to_string(), "claude-haiku-5-5".to_string()), [25, 200, 10, 0, 0]),
            ((h0 + 7200, "claude:bbbbbbbb".to_string(), "claude-opus-5-5".to_string()), [668, 167, 0, 0, 0]),
        ]
        .into_iter()
        .collect();
        // 少算的 500 个输入按两次运行合计增加的 1000 : 500 分（不看每次各算进来多少：不用为每次运行另记）；Haiku 的小请求
        // 都在第二次；各记在那次运行的小时、那时的账号下
        assert_eq!(plan(&row), want);
        row.set("f", FORK);
        assert!(plan(&row).is_empty());
        row.pop("f");
        row.set("m", dict! { "claude-opus-5-5" => list![100, 1000, 100, 0, 0, 0, 0] });
        assert!(plan(&row).is_empty(), "要补的比算进来的还多");
        assert!(row_ok(&V::Dict(row.clone())));
        row.set("g", dict! { "1796000400" => dict! { "claude:x" => Dict::new() } });
        assert!(!row_ok(&V::Dict(row)), "身份的样子不对");
    }

    #[test]
    fn apply_adds_and_removes() {
        let j = cost_fresh();
        let k = (3600, "claude:aaaaaaaa".to_string(), "claude-opus-5-5".to_string());
        apply(&j, &k, [100, 10, 1, 0, 5]);
        let h = j.dict("h").unwrap().dict("claude:aaaaaaaa").unwrap();
        assert!(h.at("3600").py_eq(&V::from(list![100, 0, 10, 1, 0, 5, 0])));
        let m = j.dict("hm").unwrap().dict("claude:aaaaaaaa").unwrap().dict("3600").unwrap();
        assert!(m.at("claude-opus-5-5").py_eq(&V::from(list![100, 0, 10, 1, 0, 5, 0])));
        apply(&j, &k, [-100, -10, -1, 0, -9]);
        assert!(h.is_empty() && j.dict("hm").unwrap().dict("claude:aaaaaaaa").unwrap().is_empty(), "退回去：都是 0 的去掉");
        apply(&j, &(3600, String::new(), "m".to_string()), [1, 0, 0, 0, 0]);
        assert!(j.dict("orphan").unwrap().has("3600") && j.dict("om").unwrap().has("3600"), "认不出是谁的");
    }
}
