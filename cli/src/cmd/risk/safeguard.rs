//! 每个 Claude 账号触发 SafeGuard 的次数：今天、本周、本月、一共，和按次数退避的提醒（docs/dev/risk.md「SafeGuard」）。怎么数、存在哪见
//! cost/guard.rs；这里只读它存好的，`CCA_RO=1` 时也能用。
//!
//! 退避（`backoff`）：第一次触发建议先停 15 分钟，之后每多一次翻一倍（30 分钟、1 小时……最多 24 小时）；安静满一天降一级。只提醒，不拦、不问。
//! 通知也跟着退避：到第 1、2、4、8 级才弹（`alert`），别的时候只在状态栏、列表里看得到。
//!
//! 官方没说过触发多了会怎样：不写成会封号；也不建议换个账号接着发。

use super::settings::RiskSettings;
use crate::cmd::cost::guard::{Book, Hits, Step};
use crate::cmd::cost::{cost_kick_now, cost_local_day, cost_mtime, cost_on, guard, my_dv, API_WHO};
use crate::cmd::fail_event;
use crate::cmd::table::account_named;
use crate::core::ctx::ctx;
use crate::core::model::{acct_id, is_api, name_of, parse_key, table_quiet};
use crate::core::tool::{claude, t, Kind, Tool};
use crate::py::obj::{Dict, List, V};
use crate::py::proc::getenv;
use crate::py::time::{localtime, mktime, strftime_local, time};
use crate::py::uni::width;
use crate::py::{die, json, R};
use crate::{dict, out};
use std::io::{Read, Seek, SeekFrom};

/// 第一次建议停多久、最多停多久（分钟）
const FIRST_MINS: i64 = 15;
const MOST_MINS: i64 = 24 * 60;
/// 最多到第几级（15 分钟翻七倍就过了 24 小时）
const TOP: u32 = 8;
/// 安静满这么久降一级（毫秒）
const CALM: i64 = 86_400_000;
/// 一起派出去的几个子代理常常前后脚都被拦：这么久以内的只升一级（毫秒）
const BURST: i64 = 60_000;

/// 第 level 级建议停多久（分钟）
fn minutes_at(level: u32) -> i64 {
    (FIRST_MINS << (level.clamp(1, TOP) - 1)).min(MOST_MINS)
}

/// 按次数退避到哪了。时间都是毫秒
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Backoff {
    /// 现在第几级（0：没有触发过，或者安静了好几天）
    pub level: u32,
    /// 建议停到什么时候；过了的、没有的是 None
    pub until: Option<i64>,
    /// 最近一次触发建议停多久（分钟）
    pub minutes: i64,
    /// 再触发一次建议停多久（分钟）
    pub next: i64,
    /// 最近一次该弹通知的是哪一次触发
    pub alert: Option<i64>,
}

/// at 是触发的时间（从早到晚）
pub fn backoff(at: impl Iterator<Item = i64>, now: i64) -> Backoff {
    let calm = |from: i64, to: i64| ((to - from).max(0) / CALM).min(i64::from(TOP)) as u32;
    let mut b = Backoff::default();
    let (mut last, mut step): (Option<i64>, Option<i64>) = (None, None);
    for ms in at {
        if step.is_none_or(|s| ms - s >= BURST) {
            let was = b.level.saturating_sub(last.map_or(0, |l| calm(l, ms)));
            b.level = (was + 1).min(TOP);
            b.minutes = minutes_at(b.level);
            if b.level > was && b.level.is_power_of_two() {
                b.alert = Some(ms);
            }
            step = Some(ms);
        }
        b.until = b.until.max(Some(ms + b.minutes * 60_000));
        last = Some(ms);
    }
    b.level = b.level.saturating_sub(last.map_or(0, |l| calm(l, now)));
    b.next = minutes_at(b.level + 1);
    b.until = b.until.filter(|u| *u > now);
    b
}

/// 今天、这一周（周一起）、这个月从什么时候到什么时候（本地时间，秒）
pub struct Spans {
    pub day: (f64, f64),
    pub week: (f64, f64),
    pub month: (f64, f64),
}

impl Spans {
    pub fn at(now: f64) -> Spans {
        let lt = localtime(now);
        let first = |add: i32| mktime(lt.year, lt.mon + add, 1, 0, 0, 0, -1);
        Spans {
            day: (cost_local_day(now, 0), cost_local_day(now, 1)),
            week: (cost_local_day(now, -lt.wday), cost_local_day(now, 7 - lt.wday)),
            month: (first(0), first(1)),
        }
    }
}

/// 一个账号触发过几次
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    pub today: i64,
    pub week: i64,
    pub month: i64,
    pub total: i64,
    /// 最近一次（毫秒）
    pub last: Option<i64>,
    /// 各类几次（多的在前；没写类别的是空的，在最后；太早、只剩一个数的不在里面）
    pub kinds: Vec<(String, i64)>,
    pub back: Backoff,
}

impl Tally {
    pub fn of(h: &Hits, sp: &Spans, now: f64) -> Tally {
        let since = |from: f64| h.at.range((from * 1000.0) as i64..).count() as i64;
        let mut kinds: Vec<(String, i64)> = Vec::new();
        for k in h.at.values() {
            match kinds.iter_mut().find(|(x, _)| x == k) {
                Some((_, n)) => *n += 1,
                None => kinds.push((k.clone(), 1)),
            }
        }
        kinds.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0)));
        Tally {
            today: since(sp.day.0),
            week: since(sp.week.0),
            month: since(sp.month.0),
            total: h.total(),
            last: h.at.keys().next_back().copied(),
            kinds,
            back: backoff(h.at.keys().copied(), (now * 1000.0) as i64),
        }
    }

    /// `_gui state` 里账号的 safeguard（PROTOCOL 2.2）
    pub fn doc(&self) -> Dict {
        let sec = |ms: Option<i64>| ms.map_or(V::None, |ms| V::Float(ms as f64 / 1000.0));
        let kinds: Vec<V> = self
            .kinds
            .iter()
            .map(|(k, n)| V::Dict(dict! { "code" => k.as_str(), "text" => kind_text(k), "count" => *n }))
            .collect();
        dict! {
            "today" => self.today, "week" => self.week, "month" => self.month, "total" => self.total,
            "last_epoch" => sec(self.last), "kinds" => kinds, "level" => i64::from(self.back.level),
            "pause" => self.back.until.map(|u| dict! { "minutes" => self.back.minutes, "until_epoch" => u as f64 / 1000.0 }),
            "next_minutes" => self.back.next, "alert_epoch" => sec(self.back.alert),
        }
    }

    /// 「今天 1 次 · 本周 3 次 · 本月 5 次 · 历史 12 次」
    fn line(&self) -> String {
        format!("今天 {} 次 · 本周 {} 次 · 本月 {} 次 · 历史 {} 次", self.today, self.week, self.month, self.total)
    }
}

/// 类别（API 的 `stop_details.category`，Claude Code 记在 `apiRefusalCategory`；官方的说明：platform.claude.com 的 Refusal categories）给人看的
/// 说法；认不出的原样。多账号协作说队员被拦了也用它
pub fn kind_text(k: &str) -> String {
    match k {
        "" => "没写类别",
        "cyber" => "网络安全",
        "cryptanalysis" => "密码破解",
        "bio" => "生物",
        "frontier_llm" => "前沿大模型研发",
        "reasoning_extraction" => "套取思考过程",
        "general_harms" => "其他有害内容",
        other => other,
    }
    .to_string()
}

/// 「15 分钟」「2 小时」
pub fn minutes_text(m: i64) -> String {
    if m >= 60 && m % 60 == 0 {
        format!("{} 小时", m / 60)
    } else {
        format!("{m} 分钟")
    }
}

/// 建议停到几点：今天的只写时间，明天的说明天
pub fn until_text(ms: i64, now: f64) -> String {
    let at = ms as f64 / 1000.0;
    let day = cost_local_day(at, 0);
    if day == cost_local_day(now, 0) {
        strftime_local("%H:%M", at)
    } else if day == cost_local_day(now, 1) {
        strftime_local("明天 %H:%M", at)
    } else {
        strftime_local("%m-%d %H:%M", at)
    }
}

/// 「今天第 3 次，」；今天还没有（半夜触发的，这会儿过了零点）的不说
pub fn nth_today(n: i64) -> String {
    if n > 0 {
        format!("今天第 {n} 次，")
    } else {
        String::new()
    }
}

/// 一个 Claude 账号在记录里的键：`claude:邮箱`，第三方 API 账号是 `claude:api.<账号目录名>`
pub fn slot_of(k: &str, v: &V) -> String {
    if is_api(v) {
        format!("claude:{API_WHO}{}", acct_id(k, claude()))
    } else {
        format!("claude:{}", parse_key(k).1.to_lowercase())
    }
}

/// 读好的记录，问一个账号一次一次地问
pub struct Guards {
    /// 数着（折合金额关着时会话记录没人读，也就数不了）
    pub on: bool,
    /// 触发以后提醒
    pub warn: bool,
    book: Book,
    me: Option<String>,
    spans: Spans,
    now: f64,
}

impl Guards {
    pub fn load(now: f64) -> Guards {
        Guards {
            on: cost_on(),
            warn: RiskSettings::current().reminds(),
            book: Book::load(now),
            me: my_dv(),
            spans: Spans::at(now),
            now,
        }
    }

    fn hits(&self, k: &str, v: &V) -> Hits {
        self.book.of(&slot_of(k, v), self.me.as_deref())
    }

    /// 账号表里的一个 Claude 账号（别的工具的没有这一说：None；关着折合金额时以前数过的照样有）。关着提醒时次数照给，不建议停：
    /// 列表、启动前、App、手机、通知都照它，不用各看各的开关
    pub fn tally(&self, tool: &Tool, k: &str, v: &V) -> Option<Tally> {
        (tool.kind == Kind::Claude).then(|| {
            let mut x = Tally::of(&self.hits(k, v), &self.spans, self.now);
            x.back.until = x.back.until.filter(|_| self.warn);
            x
        })
    }

    /// 正在建议停一停的
    fn paused(&self, tool: &Tool, k: &str, v: &V) -> Option<(Tally, i64)> {
        let tally = self.tally(tool, k, v)?;
        let until = tally.back.until?;
        Some((tally, until))
    }

    /// `cca ls`、菜单里那个账号后面的短标签；不用提醒的是 None
    pub fn glance(&self, tool: &Tool, k: &str, v: &V) -> Option<String> {
        self.paused(tool, k, v).map(|(_, until)| format!("触发 SafeGuard，建议停到 {}", until_text(until, self.now)))
    }

    fn at_start(&self, tool: &Tool, k: &str, v: &V) -> Option<String> {
        self.paused(tool, k, v).map(|(tally, until)| {
            format!(
                "「{}」触发了 SafeGuard，{}建议停到 {} 再用；别把同样的内容再发一遍，换个说法或者开一个新会话",
                name_of(k),
                nth_today(tally.today),
                until_text(until, self.now)
            )
        })
    }

    /// `cca risk` 的报告里那个账号下面的一行；没触发过的不说
    pub fn report_line(&self, tool: &Tool, k: &str, v: &V) -> Option<String> {
        let x = self.tally(tool, k, v).filter(|x| x.total > 0)?;
        let pause = x.back.until.map(|u| format!("，建议停到 {}", until_text(u, self.now))).unwrap_or_default();
        Some(format!("触发 SafeGuard：{}{pause}（cca risk safeguard）", x.line()))
    }

    /// `_gui state` 顶层的 safeguard（PROTOCOL 2.2）
    pub fn doc(&self) -> Dict {
        let nobody = Tally::of(&self.book.nobody(), &self.spans, self.now);
        let counts = dict! { "today" => nobody.today, "week" => nobody.week, "month" => nobody.month, "total" => nobody.total };
        dict! {
            "on" => self.on, "warn" => self.warn, "since_epoch" => self.book.since,
            "day_ends_epoch" => self.spans.day.1, "week_ends_epoch" => self.spans.week.1, "month_ends_epoch" => self.spans.month.1,
            "unattributed" => counts,
        }
    }
}

/// 启动前说的那一句（risk-preflight）。没人看着的会话（多账号协作的队员、定时任务、并行评审、iPhone 登录辅助）不说
pub fn at_start(tool: &Tool, k: &str, v: &V) -> Option<String> {
    let alone = ["CCA_SWARM_WORKER", "CCA_SCHEDULED", "CCA_REVIEWER", "CCA_IOS_HELPER"]
        .iter()
        .any(|n| getenv(n).is_some_and(|x| !x.is_empty()));
    if alone || tool.kind != Kind::Claude {
        return None;
    }
    Guards::load(time()).at_start(tool, k, v)
}

// --- 状态栏 ----------------------------------------------------------------------------------------------------------

/// 会话记录最后这么多字节里找刚被拦下来的
const TAIL: u64 = 256 << 10;
/// 多久以内的才算刚发生（毫秒）
const FRESH: i64 = 10 * 60_000;
/// 看到了还没数进去的，隔这么久才又起一次统计（秒）
const KICK_GAP: f64 = 15.0;

/// 会话记录的末尾里触发的那几次：[(第一行、最后一行的时间（毫秒）, 类别)]，最后一项是开头那一次可能不全（从中间读起的）
fn tail_hits(tr: &str) -> Vec<(i64, i64, String, bool)> {
    let read = || -> std::io::Result<(Vec<u8>, bool)> {
        let mut f = std::fs::File::open(tr)?;
        let size = f.metadata()?.len();
        let from = size.saturating_sub(TAIL);
        f.seek(SeekFrom::Start(from))?;
        let mut buf = Vec::new();
        f.take(TAIL).read_to_end(&mut buf)?;
        Ok((buf, from > 0))
    };
    let Ok((buf, cut)) = read() else { return Vec::new() };
    if !guard::marked(&buf) {
        return Vec::new();
    }
    let mut out: Vec<(i64, i64, String, bool)> = Vec::new();
    // 还没完的那一次在不在 out 的最后；从中间读起的，看到接着往下走以前说不准前面还有没有
    let (mut open, mut unsure) = (false, cut);
    for line in buf.split(|b| *b == b'\n').skip(usize::from(cut)) {
        if !guard::marked(line) && !((open || unsure) && guard::talk(line)) {
            continue;
        }
        let Some(d) = json::loads_file_bytes(line).ok().and_then(|v| v.as_dict()) else { continue };
        match guard::step(&d) {
            Step::Over => (open, unsure) = (false, false),
            Step::Hit(kind) => {
                let Some(ms) = guard::stamp_ms(&d) else { continue };
                if !open {
                    out.push((ms, ms, String::new(), unsure));
                    (open, unsure) = (true, false);
                }
                let last = out.last_mut().expect("刚放进去的");
                last.1 = last.1.max(ms);
                if last.2.is_empty() {
                    last.2 = kind;
                }
            }
            Step::Other => {}
        }
    }
    out
}

/// 状态栏里 cca 那一段前面的提醒：id 是账号目录名，tr 是会话记录。会话里刚被拦下来、还没数进去的也算上（同时起一次统计），
/// 不用等下一轮
pub fn line_note(id: &str, tr: &str) -> Option<String> {
    let now = time();
    if !cost_on() || !RiskSettings::current().reminds() {
        return None;
    }
    let table = table_quiet(claude())?; // 状态栏的命令不读账号表：现读
    let (k, v) = table.items().into_iter().find(|(k, _)| acct_id(k, claude()) == id)?;
    let g = Guards::load(now);
    let mut h = g.hits(&k, &v);
    let ms = (now * 1000.0) as i64;
    let mut new: Option<i64> = None;
    for (first, last, kind, unsure) in tail_hits(tr) {
        // 开头不全的：它的第一行在前面，一小时以内数过的就当是同一次
        let from = if unsure { first - 3_600_000 } else { first };
        if last > ms - FRESH && h.at.range(from..=last).next().is_none() {
            h.add(first, &kind);
            new = Some(last);
        }
    }
    // 上一次统计是在它以前起的，或者起过了还没数到（那时有别的统计在跑）
    let due =
        |last: i64| cost_mtime("last").is_none_or(|at| (at * 1000.0) as i64 <= last || !(0.0..KICK_GAP).contains(&(now - at)));
    if new.is_some_and(due) {
        cost_kick_now();
    }
    let t = Tally::of(&h, &g.spans, now);
    t.back.until.map(|u| format!("触发 SafeGuard，{}建议停到 {}", nth_today(t.today), until_text(u, now)))
}

// --- 终端里看 --------------------------------------------------------------------------------------------------------

const USE: &str = "用法：cca risk safeguard [账号…] [--json]";

/// 从 since 起（本地日期）
fn since_text(since: Option<f64>) -> String {
    since.map_or(String::new(), |s| strftime_local("%Y-%m-%d", s))
}

/// `cca risk safeguard [账号…] [--json]`
pub fn cmd_risk_safeguard(args: &[String]) -> R<()> {
    if t().kind != Kind::Claude {
        let msg = "SafeGuard 是 Claude 的，只统计 Claude 账号";
        fail_event("unsupported", msg);
        return die(format!("{msg}：cca risk safeguard"));
    }
    let as_json = args.iter().any(|a| a == "--json");
    let names: Vec<&String> = args.iter().filter(|a| *a != "--json").collect();
    if names.iter().any(|a| a.starts_with('-') || a.is_empty()) {
        fail_event("bad_args", USE);
        return die(USE);
    }
    let (_, table, _) = ctx()?;
    let mut keys: Vec<String> = Vec::new();
    for n in &names {
        let k = account_named(&table, n)?;
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    if names.is_empty() {
        keys = table.keys().iter().map(|k| k.to_string()).collect();
    }
    let g = Guards::load(time());
    let rows: Vec<(String, Tally)> = keys.into_iter().filter_map(|k| g.tally(t(), &k, &table.at(&k)).map(|x| (k, x))).collect();
    if as_json {
        let accounts: Vec<V> = rows
            .iter()
            .map(|(k, x)| {
                let d = dict! { "key" => k.as_str(), "name" => name_of(k) };
                d.update(&x.doc());
                V::Dict(d)
            })
            .collect();
        let doc = dict! { "version" => 1, "kind" => "safeguard", "generated_at" => g.now };
        doc.update(&g.doc());
        doc.set("accounts", List::from_vec(accounts));
        out!("{}", json::dumps(&V::Dict(doc), json::FILE));
        return Ok(());
    }
    for line in page(&g, &rows, names.is_empty()) {
        out!("{line}");
    }
    Ok(())
}

/// 补到 w 格宽（汉字两格）；right 靠右
fn pad(s: &str, w: usize, right: bool) -> String {
    let gap = " ".repeat(w.saturating_sub(width(s)));
    if right {
        format!("{gap}{s}")
    } else {
        format!("{s}{gap}")
    }
}

/// 一行一行的，行末没有换行。all：没点名，看的是全部账号
fn page(g: &Guards, rows: &[(String, Tally)], all: bool) -> Vec<String> {
    let mut out = Vec::new();
    if !g.on {
        out.push("折合金额关着，会话记录没人读，现在不计数（运行 cca cost on 打开）；下面是以前数到的".to_string());
    } else if g.book.since.is_none() {
        out.push("还没有统计过：运行 cca cost sync 统计一次，已经有的会话记录也会数上".to_string());
    }
    if rows.is_empty() {
        out.push("还没有 Claude 账号".to_string());
        return out;
    }
    let since = since_text(g.book.since);
    let head = if since.is_empty() { String::new() } else { format!("（从 {since} 起）") };
    out.push(format!("触发 SafeGuard 的次数{head}"));
    out.push(String::new());
    let titles = ["账号", "今天", "本周", "本月", "历史", "最近一次", "类别"];
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|(k, x)| {
            let kinds: Vec<String> = x.kinds.iter().map(|(k, n)| format!("{} {n}", kind_text(k))).collect();
            vec![
                name_of(k),
                x.today.to_string(),
                x.week.to_string(),
                x.month.to_string(),
                x.total.to_string(),
                x.last.map_or("—".to_string(), |ms| strftime_local("%m-%d %H:%M", ms as f64 / 1000.0)),
                kinds.join("、"),
            ]
        })
        .collect();
    let wide: Vec<usize> =
        (0..titles.len()).map(|i| cells.iter().map(|r| width(&r[i])).chain([width(titles[i])]).max().unwrap_or(0)).collect();
    let line = |r: &[&str]| -> String {
        let cols: Vec<String> = r.iter().enumerate().map(|(i, s)| pad(s, wide[i], (1..=4).contains(&i))).collect();
        format!("  {}", cols.join("  ").trim_end())
    };
    out.push(line(&titles));
    for r in &cells {
        out.push(line(&r.iter().map(String::as_str).collect::<Vec<_>>()));
    }
    if all {
        let n = g.book.nobody().total();
        if n > 0 {
            out.push(format!("  另有 {n} 次认不出是哪个账号的"));
        }
    }
    let paused: Vec<&(String, Tally)> = rows.iter().filter(|(_, x)| x.back.until.is_some()).collect();
    if !paused.is_empty() {
        out.push(String::new());
        for (k, x) in &paused {
            out.push(format!(
                "「{}」建议停到 {}（停 {}）；再触发一次建议停 {}",
                name_of(k),
                until_text(x.back.until.unwrap_or(0), g.now),
                minutes_text(x.back.minutes),
                minutes_text(x.back.next)
            ));
        }
        out.extend(ADVICE.iter().map(|a| format!("  · {a}")));
    }
    out.push(String::new());
    out.push(format!(
        "只数 Claude Code 里被拦下来的，网页和 Claude App 里的对话看不到。触发以后的提醒：{}（cca risk set safeguard on|off）",
        if g.warn { "开" } else { "关" }
    ));
    out
}

/// 触发以后怎么办
const ADVICE: [&str; 3] = [
    "别把同样的内容再发一遍：换个说法，或者开一个新会话",
    "觉得是误判：在 Claude Code 里输入 /feedback 反馈给 Anthropic",
    "做的是正当的网络安全、生命科学研究：可以向 Anthropic 申请验证，通过后会少拦一些",
];

/// 开关改了以后说的
pub fn switch_text(on: bool) -> String {
    if on {
        "触发 SafeGuard 后会提醒：越频繁，建议停得越久".into()
    } else {
        "触发 SafeGuard 后不再提醒，次数照样统计".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;
    const HOUR: i64 = 60 * MIN;
    const T0: i64 = 1_798_424_810_000;

    fn at(ms: &[i64], now: i64) -> Backoff {
        backoff(ms.iter().map(|m| T0 + m), T0 + now)
    }

    #[test]
    fn every_hit_doubles_the_pause() {
        assert_eq!((1..=9).map(minutes_at).collect::<Vec<_>>(), [15, 30, 60, 120, 240, 480, 960, 1440, 1440]);
        assert_eq!(at(&[], 0), Backoff { next: 15, ..Backoff::default() });
        let one = at(&[0], MIN);
        assert_eq!(one, Backoff { level: 1, until: Some(T0 + 15 * MIN), minutes: 15, next: 30, alert: Some(T0) });
        // 第三次：一小时；通知只在第 1、2、4、8 级
        let hits = [0, 5 * MIN, 40 * MIN];
        let three = at(&hits, 41 * MIN);
        assert_eq!((three.level, three.minutes, three.next, three.until), (3, 60, 120, Some(T0 + 100 * MIN)));
        assert_eq!(three.alert, Some(T0 + 5 * MIN));
        // 过了建议停的时候：不提醒了，级别还记着
        assert_eq!((at(&hits, 100 * MIN).until, at(&hits, 100 * MIN).level), (None, 3));
        // 前面一次建议停得更久的不缩短
        let many: Vec<i64> = (0..12).map(|i| i * 2 * MIN).collect();
        let b = at(&many, 30 * MIN);
        assert_eq!((b.level, b.minutes, b.until, b.alert), (8, 1440, Some(T0 + 22 * MIN + 24 * HOUR), Some(T0 + 14 * MIN)));
    }

    #[test]
    fn quiet_days_step_down() {
        let hits = [0, 5 * MIN, 40 * MIN];
        let end = 40 * MIN;
        assert_eq!(at(&hits, end + 23 * HOUR).level, 3);
        assert_eq!(at(&hits, end + 24 * HOUR).level, 2);
        assert_eq!((at(&hits, end + 60 * HOUR).level, at(&hits, end + 60 * HOUR).next), (1, 30));
        assert_eq!(at(&hits, end + 900 * HOUR).level, 0);
        // 安静两天以后又触发：从第 2 级数起，也通知
        let again = [0, 5 * MIN, 40 * MIN, end + 49 * HOUR];
        let b = at(&again, end + 49 * HOUR);
        assert_eq!((b.level, b.minutes, b.alert), (2, 30, Some(T0 + end + 49 * HOUR)));
        // 时钟往回拨过：不会算出负的
        assert_eq!(at(&[5 * MIN], 0).level, 1);
    }

    #[test]
    fn a_burst_of_subagents_is_one_step() {
        let b = at(&[0, 300, 900, 20_000], 30_000);
        assert_eq!((b.level, b.minutes, b.until, b.alert), (1, 15, Some(T0 + 20_000 + 15 * MIN), Some(T0)));
        assert_eq!(at(&[0, 59_999, 60_000], 61_000).level, 2);
    }

    #[test]
    fn counts_follow_the_calendar() {
        // 2026-12-28 是周一
        let now = mktime(2026, 12, 28, 12, 0, 0, -1);
        let sp = Spans::at(now);
        assert_eq!((sp.day.0, sp.day.1), (mktime(2026, 12, 28, 0, 0, 0, -1), mktime(2026, 12, 29, 0, 0, 0, -1)));
        assert_eq!((sp.week.0, sp.week.1), (sp.day.0, mktime(2027, 1, 4, 0, 0, 0, -1)));
        assert_eq!((sp.month.0, sp.month.1), (mktime(2026, 12, 1, 0, 0, 0, -1), mktime(2027, 1, 1, 0, 0, 0, -1)));
        let mut h = Hits { older: 7, ..Hits::default() };
        for (t_, k) in [
            (mktime(2026, 11, 30, 23, 59, 59, -1), "bio"),
            (mktime(2026, 12, 1, 0, 0, 0, -1), "cyber"),
            (mktime(2026, 12, 27, 23, 0, 0, -1), ""),
            (mktime(2026, 12, 28, 0, 0, 0, -1), "cyber"),
            (now - 60.0, "cyber"),
        ] {
            h.add((t_ * 1000.0) as i64, k);
        }
        let x = Tally::of(&h, &sp, now);
        assert_eq!((x.today, x.week, x.month, x.total), (2, 2, 4, 12));
        assert_eq!(x.kinds, [("cyber".to_string(), 3), ("bio".to_string(), 1), (String::new(), 1)]);
        assert_eq!(x.line(), "今天 2 次 · 本周 2 次 · 本月 4 次 · 历史 12 次");
        // 周三看：周一的还算这一周
        let wed = now + 2.0 * 86400.0;
        let x = Tally::of(&h, &Spans::at(wed), wed);
        assert_eq!((x.today, x.week, x.month), (0, 2, 4));
        let d = x.doc();
        assert_eq!((d.at("today").as_int(), d.at("total").as_int(), d.at("pause").is_none()), (Some(0), Some(12), true));
    }

    #[test]
    fn times_read_naturally() {
        let now = mktime(2026, 12, 28, 23, 50, 0, -1);
        let ms = |h: i32, m: i32, d: i32| (mktime(2026, 12, d, h, m, 0, -1) * 1000.0) as i64;
        assert_eq!(until_text(ms(23, 55, 28), now), "23:55");
        assert_eq!(until_text(ms(0, 5, 29), now), "明天 00:05");
        assert_eq!(until_text(ms(9, 30, 30), now), "12-30 09:30");
        assert_eq!([15, 60, 90, 1440].map(minutes_text), ["15 分钟", "1 小时", "90 分钟", "24 小时"]);
        assert_eq!([0, 3].map(nth_today), ["", "今天第 3 次，"]);
    }

    #[test]
    fn the_tail_of_a_transcript() {
        let f = std::env::temp_dir().join(format!("cca-safeguard-{}.jsonl", std::process::id()));
        let tr = f.to_str().unwrap();
        let retry = |s: &str| {
            format!(
                r#"{{"type":"user","isMeta":true,"refusalRetry":true,"message":{{"content":"x"}},"timestamp":"2026-12-28T02:{s}Z"}}"#
            )
        };
        let fall = r#"{"type":"system","subtype":"model_refusal_fallback","trigger":"refusal","apiRefusalCategory":"cyber","timestamp":"2026-12-28T02:27:00.000Z"}"#;
        let reply = r#"{"type":"assistant","message":{"model":"claude-opus-4-8","stop_reason":"end_turn"},"timestamp":"2026-12-28T02:28:00.000Z"}"#;
        std::fs::write(&f, format!("{reply}\n{}\n{fall}\n{reply}\n{}\n", retry("26:50.460"), retry("30:00.000"))).unwrap();
        let hits = tail_hits(tr);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0], (1_798_424_810_460, 1_798_424_820_000, "cyber".to_string(), false));
        assert_eq!((hits[1].0, hits[1].3), (1_798_425_000_000, false));
        // 很长的一行把第一行挤到读的那一段外面：说不准前面还有没有
        let blob = format!(r#"{{"type":"api-request-blob","x":"{}"}}"#, "y".repeat(TAIL as usize));
        std::fs::write(&f, format!("{}\n{blob}\n{fall}\n{reply}\n", retry("26:50.460"))).unwrap();
        assert_eq!(tail_hits(tr), [(1_798_424_820_000, 1_798_424_820_000, "cyber".to_string(), true)]);
        std::fs::write(&f, format!("{reply}\n")).unwrap();
        assert!(tail_hits(tr).is_empty());
        std::fs::remove_file(&f).unwrap();
        assert!(tail_hits(tr).is_empty());
    }
}
