//! cca [codex|agy] cost [账号…] [--days] [--json]：在终端里看折合金额（docs/dev/cost.md「在终端里看」）。数字是 _gui state 的那一份
//! （gui_snapshot 里各账号的 `cost`、`cost_total`，PROTOCOL 2.2），和 Mac App、iPhone 上看到的一样；金额、token 数、缓存命中率的写法照 App
//! （fmt.rs），几句话照 Mac 的 CostTexts.swift（.claude/rules/cost.md 列着要一起改的）。
//! 不带账号：这个工具的官方账号一个一行（本周 / 今天、近 12 周 / 近 30 天的金额，近 12 周 / 近 30 天的请求数、四种 token、缓存命中率），
//! 不在账号表里的账号（这台设备的，cost_total.removed）一行，两行以上时加一行合计，下面是按模型的（各行加起来）；带账号：那个账号按周
//! （按天）一项一行、按模型、两台以上设备用过时按设备。
//! 列宽照终端的宽度收：先收起有别名的账号的邮箱，再依次去掉缓存写、输入、请求、输出、缓存读、命中率几列，最后截短名字。
//! 只读：bash 带着 CCA_RO=1 调（同 _gui state），不现读会话记录；打印完在后台统计一次（cost_kick，最多 COST_EVERY 一次）

use super::fmt::{grouped, hit, money, tokens};
use super::review::REVIEW_MODEL;
use super::sessions::{sessions_view, SessOrder, SESS_PUBLISH};
use super::{cache_hit, cost_kick, cost_on};
use crate::cmd::arity;
use crate::cmd::gui::gui_snapshot;
use crate::cmd::past::Desk;
use crate::cmd::review::{logs, Links};
use crate::cmd::settings::home_tilde;
use crate::cmd::usage::{ago, cols_of};
use crate::core::model::parse_key;
use crate::core::tool::{t, Kind, Tool};
use crate::py::obj::{Dict, V};
use crate::py::text::fit;
use crate::py::time::{localtime, time, timegm};
use crate::py::{die, exit, io, json, uni, R};
use crate::{dict, out};
use std::collections::BTreeMap;

/// 两列之间空几格
const GAP: usize = 2;
/// 账号那一列里别名、邮箱最多占几格（和 cca usage 一样）
const ALIAS_MAX: usize = 16;
const EMAIL_MAX: usize = 32;
/// 星期几（localtime 的 wday：周一是 0）
const WEEKDAYS: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];
/// cost sessions 默认列几个会话
const SESS_LIST: usize = 20;
/// 会话的账号、内容简介那一格最多几格
const SESS_ACCOUNT_MAX: usize = 24;
const SESS_TOPIC_MAX: usize = 32;

/// cca [codex|agy] cost [账号…] [--days] [--json]：`cost-show 方式 终端宽度 按周还是按天 [账号的键…]`（方式：table | json；按周还是按天：
/// week | day）。账号是 bash 认好的键（py resolve），不认识的 bash 先挡住了（第三方 API 账号也有折合金额：4.0.25 起经第一个 Team 同步）
pub fn cmd_cost_show(args: &[String]) -> R<()> {
    arity("cmd_cost_show", args, 3, usize::MAX)?;
    let snap = gui_snapshot(false)?;
    show(&snap, time(), &args[0], &args[1], &args[2], &args[3..])?;
    cost_kick(); // 在后台统计、和别的设备同步（最多 COST_EVERY 一次）：下次看到的是新的
    Ok(())
}

/// 只给测试用：`_cost-show 快照文件 现在 方式 终端宽度 按周还是按天 [账号的键…]`，照存下来的 _gui state 画（“现在”是给定的），
/// 不统计、不起后台
pub fn cmd_cost_show_from(args: &[String]) -> R<()> {
    arity("cmd_cost_show_from", args, 5, usize::MAX)?;
    let snap = match crate::py::fs::load_quiet(&args[0]) {
        Some(V::Dict(d)) => d,
        _ => return die(format!("读不了快照: {}", args[0])),
    };
    let now = args[1].parse::<f64>().map_err(|_| crate::py::Fail::Value(format!("不是时间: {}", args[1])))?;
    show(&snap, now, &args[2], &args[3], &args[4], &args[5..])
}

/// 从快照里挑出这个工具的、要看的账号，打印表格或者 JSON
fn show(snap: &Dict, now: f64, mode: &str, cols: &str, span: &str, keys: &[String]) -> R<()> {
    let tool = t();
    let Some(total) = snap.dict("cost_total") else { return unavailable() };
    let accounts = accounts_of(snap, tool.name, keys);
    if mode == "json" {
        let list: Vec<V> = accounts
            .iter()
            .map(|a| V::Dict(dict! { "alias" => a.alias.as_str(), "email" => a.email.as_str(), "cost" => a.cost.clone().map_or(V::None, V::Dict) }))
            .collect();
        let doc = dict! { "version" => 1, "kind" => "cost", "tool" => tool.name, "generated_epoch" => now, "accounts" => list, "cost_total" => total };
        out!("{}", json::dumps(&V::Dict(doc), json::FILE));
        return Ok(());
    }
    let span = if span == "day" { Span::Day } else { Span::Week };
    let room = (cols_of(cols)?.max(40) - 2) as usize; // 留 2 格，同 cca usage
    let v = View { tool, span, total, now };
    let lines = if keys.is_empty() {
        v.summary(&accounts, room)?
    } else {
        let mut lines = Vec::new();
        for (i, a) in accounts.iter().enumerate() {
            if i > 0 {
                lines.push(String::new());
            }
            lines.extend(v.detail(a, room)?);
        }
        lines
    };
    for l in lines.iter().flat_map(|l| wrap(l, room)) {
        out!("{l}");
    }
    io::flush_out();
    Ok(())
}

/// CostView::total 是 None：折合金额关掉了，或者三种工具都没有账号。同 cost-sync：stdout 是原因，退出码 2（用不了）
fn unavailable() -> R<()> {
    out!(
        "{}",
        if cost_on() {
            "还没有 Claude、ChatGPT、Gemini 账号。"
        } else {
            "折合金额关掉了（config.json 里写着 \"cost\": false）"
        }
    );
    exit(2)
}

/// cca [codex|agy] cost sessions [账号…] [--limit N] [--sort time|usd] [--json]：`cost-sessions 方式 终端宽度 最多几个 排序 [账号的键…]`
/// （方式：table | json；排序：time 最后使用的在前，usd 金额多的在前，SessOrder）。会话是这台设备上的（cost/session-usage.json，
/// sessions_view；不经 Team 同步），只要这个工具的，带账号时只要用过这几个账号的；按金额排的是近 30 天全部里金额最多的（不只是最近的那些）。
/// 统计的时间、价格表的日期照 _gui state 的 cost_total（同 cost-show）。看完在后台统计一次
pub fn cmd_cost_sessions(args: &[String]) -> R<()> {
    arity("cmd_cost_sessions", args, 4, usize::MAX)?;
    let Some(order) = SessOrder::parse(&args[3]) else { return die(format!("不认识的排序: {}（time 或 usd）", args[3])) };
    let snap = gui_snapshot(false)?;
    let now = time();
    let logged = logs();
    let rows = sessions_view(&[t().name], SESS_PUBLISH, now, order, &Links::new(&logged), &Desk::now(&logged)?);
    sessions_show(&snap, &rows, now, &args[0], &args[1], &args[2], order, &args[4..])?;
    cost_kick();
    Ok(())
}

/// 会话用过的账号（账号表里的键；不在账号表里的、认不出的不算）
fn session_keys(r: &Dict) -> Vec<String> {
    items(r, "accounts").iter().filter_map(|a| a.str("account").map(|k| k.to_string())).collect()
}

/// 挑出要看的会话（rows 是照 order 排好的），打印表格或者 JSON（PROTOCOL 3.5：sessions 是 _gui state 的 cost_sessions 那样的几项，
/// more 是没列出的个数，sort 是怎么排的）
fn sessions_show(
    snap: &Dict,
    rows: &[V],
    now: f64,
    mode: &str,
    cols: &str,
    limit: &str,
    order: SessOrder,
    keys: &[String],
) -> R<()> {
    let tool = t();
    let Some(total) = snap.dict("cost_total") else { return unavailable() };
    let limit = limit.parse::<usize>().ok().filter(|n| *n > 0).unwrap_or(SESS_LIST).min(SESS_PUBLISH);
    let picked: Vec<Dict> = rows
        .iter()
        .filter_map(|r| r.as_dict())
        .filter(|r| keys.is_empty() || session_keys(r).iter().any(|k| keys.contains(k)))
        .collect();
    let more = picked.len().saturating_sub(limit);
    let shown = &picked[..picked.len().min(limit)];
    if mode == "json" {
        let list: Vec<V> = shown.iter().map(|r| V::Dict(r.clone())).collect();
        let doc = dict! {
            "version" => 1, "kind" => "cost_sessions", "tool" => tool.name, "generated_epoch" => now, "sort" => order.name(),
            "sessions" => list, "more" => more,
        };
        out!("{}", json::dumps(&V::Dict(doc), json::FILE));
        return Ok(());
    }
    let room = (cols_of(cols)?.max(40) - 2) as usize; // 留 2 格，同 cca usage
    let v = View { tool, span: Span::Week, total, now };
    for l in v.sessions(shown, more, limit, order, keys, room)?.iter().flat_map(|l| wrap(l, room)) {
        out!("{l}");
    }
    io::flush_out();
    Ok(())
}

/// cca agy cost actual [账号…] [--json]：`cost-actual 方式 终端宽度 [账号的键…]`（方式：table | json）。实际模型（actual.rs）：近 30 天每次
/// 请求选的模型和服务器报的、实际回答的模型是否一致，读的是 _gui state 的 accounts[].actual_models、顶层 actual_models（PROTOCOL 2.2）。
/// 不带账号：这个工具的官方账号一个一段，最后是无法识别账号的（Antigravity App 里的、直接运行 agy 的）；带账号：只要这几个。
/// 只有 Antigravity 有（Tool::has_actual；别的 bash 先挡住了）。看完在后台统计一次
pub fn cmd_cost_actual(args: &[String]) -> R<()> {
    arity("cmd_cost_actual", args, 2, usize::MAX)?;
    let snap = gui_snapshot(false)?;
    actual_show(&snap, time(), &args[0], &args[1], &args[2..])?;
    cost_kick();
    Ok(())
}

/// 挑出要看的账号，打印表格或者 JSON（PROTOCOL 3.5：accounts 的每一项带着 _gui state 那样的 actual_models，unattributed 是无法识别
/// 账号的那一份，带账号时是 null）
fn actual_show(snap: &Dict, now: f64, mode: &str, cols: &str, keys: &[String]) -> R<()> {
    let tool = t();
    if !tool.has_actual {
        return die(format!("{} 的会话记录里每次请求只有一个模型名：比对不出实际模型", tool.product));
    }
    let Some(total) = snap.dict("cost_total") else { return unavailable() };
    let all: Vec<Dict> = items(snap, "tools")
        .into_iter()
        .filter(|e| e.str("id").as_deref() == Some(tool.name))
        .flat_map(|e| items(&e, "accounts"))
        .filter(|a| a.str("kind").as_deref() == Some("oauth"))
        .collect();
    let picked: Vec<Dict> = if keys.is_empty() {
        all
    } else {
        keys.iter().filter_map(|k| all.iter().find(|a| a.str("key").as_deref() == Some(k.as_str())).cloned()).collect()
    };
    let shared = snap.dict("actual_models").and_then(|a| a.dict("unattributed")).filter(|_| keys.is_empty());
    if mode == "json" {
        let list: Vec<V> = picked
            .iter()
            .map(|a| V::Dict(dict! { "key" => a.at("key"), "alias" => a.at("alias"), "email" => a.at("email"), "actual_models" => a.at("actual_models") }))
            .collect();
        let doc = dict! {
            "version" => 1, "kind" => "cost_actual", "tool" => tool.name, "generated_epoch" => now, "days" => super::ACTUAL_DAYS,
            "accounts" => list, "unattributed" => shared.map_or(V::None, V::Dict),
        };
        out!("{}", json::dumps(&V::Dict(doc), json::FILE));
        return Ok(());
    }
    let room = (cols_of(cols)?.max(40) - 2) as usize; // 留 2 格，同 cca usage
    let v = View { tool, span: Span::Week, total, now };
    for l in v.actual(&picked, shared.as_ref(), !keys.is_empty(), room)?.iter().flat_map(|l| wrap(l, room)) {
        out!("{l}");
    }
    io::flush_out();
    Ok(())
}

/// 实际模型的结论的叫法（Mac、iPhone、Android 的 Texts.actualVerdict 一字不差）
fn actual_verdict(code: &str) -> &'static str {
    match code {
        "same" => "一致",
        "variant" => "变体",
        _ => "不一致",
    }
}

/// 实际模型一段的那一句（三个 App 的 Texts.actualSummary）：一共几次请求、几次与选的模型不一致
fn actual_summary(m: &Dict) -> String {
    let (n, d) = (int(m, "requests"), int(m, "differs"));
    if d > 0 {
        format!("{} 次请求，其中 {} 次与选的模型不一致", grouped(n), grouped(d))
    } else {
        format!("{} 次请求，实际回答的都是选的模型", grouped(n))
    }
}

/// 头一次到最近一次（都是所在的小时）：同一天只写一个，同一个月的后面只写日
fn actual_days(first: f64, last: f64, now: f64) -> String {
    let (a, b) = (localtime(first), localtime(last));
    let head = day_text(first, now);
    if (a.year, a.mon, a.mday) == (b.year, b.mon, b.mday) {
        head
    } else if (a.year, a.mon) == (b.year, b.mon) {
        format!("{head}–{} 日", b.mday)
    } else {
        format!("{head}–{}", day_text(last, now))
    }
}

/// 实际模型的一张表：结论、（有 App 里的请求时）来源、选的模型（一致的那几行不写：几种写法、几档并成了一行）、实际模型、请求、哪几天；
/// 放不下时先去掉哪几天，再截短选的模型、实际模型，还放不下（终端不到 45 格）就不要来源那一列。没列出的行说一句
fn actual_grid(m: &Dict, now: f64, room: usize) -> Vec<String> {
    let rows = items(m, "rows");
    let sources = rows.iter().any(|r| r.str("source").as_deref() != Some("cli"));
    let mut out = actual_table(&rows, sources, now, room);
    if sources && out.iter().any(|l| uni::width(l) > room) {
        out = actual_table(&rows, false, now, room);
    }
    if int(m, "more") > 0 {
        out.push(format!("还有 {} 种没有列出。", int(m, "more")));
    }
    out
}

/// `actual_grid` 的那张表，sources 是带不带来源那一列
fn actual_table(rows: &[Dict], sources: bool, now: f64, room: usize) -> Vec<String> {
    let mut cols: Vec<(&str, bool, u8)> = vec![("结论", false, 0)];
    if sources {
        cols.push(("来源", false, 0));
    }
    let asked_at = cols.len();
    cols.extend([("选的模型", false, 0), ("实际模型", false, 0), ("请求", true, 0), ("时间", false, 1)]);
    let mut g = Grid {
        head: cols.iter().map(|c| c.0.to_string()).collect(),
        right: cols.iter().map(|c| c.1).collect(),
        drop: cols.iter().map(|c| c.2).collect(),
        rows: Vec::new(),
        cut: vec![(asked_at, false, 8), (asked_at + 1, false, 10)],
    };
    for r in rows {
        let mut row = vec![actual_verdict(&r.str("verdict").unwrap_or_default()).to_string()];
        if sources {
            row.push(if r.str("source").as_deref() == Some("app") { "App" } else { "命令行" }.to_string());
        }
        row.extend([
            r.str("asked").map(|s| s.to_string()).unwrap_or_default(),
            r.str("actual").map(|s| s.to_string()).unwrap_or_default(),
            grouped(int(r, "requests")),
            actual_days(num(r, "first_epoch"), num(r, "last_epoch"), now),
        ]);
        g.rows.push(row);
    }
    g.lines(room)
}

/// 账号表里的一个键的叫法：「工作（bob@example.com）」，没有别名只写邮箱（同 Acct::name）
fn key_name(k: &str) -> String {
    let (alias, email) = parse_key(k);
    match (alias.is_empty(), email.is_empty()) {
        (true, _) => email.to_string(),
        (false, true) => alias.to_string(),
        (false, false) => format!("{alias}（{email}）"),
    }
}

/// 会话的账号那一格：有别名写别名、没有写邮箱，不在账号表里的写邮箱，认不出的写「无法识别账号」；用过几个账号时「工作 等 2 个」
/// （金额最多的那个在前）
fn account_cell(r: &Dict) -> String {
    let name = |a: &Dict| -> String {
        match (a.str("account"), a.str("email")) {
            (Some(k), _) => {
                let (alias, email) = parse_key(&k);
                if alias.is_empty() {
                    email.to_string()
                } else {
                    alias.to_string()
                }
            }
            (None, Some(e)) => e.to_string(),
            (None, None) => "无法识别账号".into(),
        }
    };
    let accts = items(r, "accounts");
    let s = match accts.len() {
        0 => "无法识别账号".into(),
        1 => name(&accts[0]),
        n => format!("{} 等 {n} 个", name(&accts[0])),
    };
    if uni::width(&s) > SESS_ACCOUNT_MAX {
        fit(&s, SESS_ACCOUNT_MAX, false)
    } else {
        s
    }
}

/// 会话的内容简介那一格：是并行评审自己的对话时写评的是哪个会话（Mac 的 Texts.costSessionTopic）；不知道是空的
fn topic_cell(r: &Dict) -> String {
    let s = match r.dict("review_of") {
        Some(of) => match of.str("topic") {
            Some(t) => format!("评审：{t}"),
            None => "评审".into(),
        },
        None => r.str("topic").map(|t| t.to_string()).unwrap_or_default(),
    };
    if uni::width(&s) > SESS_TOPIC_MAX {
        fit(&s, SESS_TOPIC_MAX, false)
    } else {
        s
    }
}

/// 不在账号表里的账号那一行的名字（Mac 的 Texts.costRemovedName）
const REMOVED_NAME: &str = "不在列表里的账号";

/// 不在账号表里的账号（cost_total.removed 里这个工具的那一项，这台设备的）：认得出的邮箱、一共几个账号、它的 cost
struct Removed {
    emails: Vec<String>,
    accounts: usize,
    cost: Dict,
}

/// 一个账号：别名、邮箱和它的 cost（还没有记录是 None）
struct Acct {
    alias: String,
    email: String,
    cost: Option<Dict>,
}

impl Acct {
    /// 一处写一个账号的叫法：「工作（bob@example.com）」，没有别名只写邮箱
    fn name(&self) -> String {
        match (self.alias.is_empty(), self.email.is_empty()) {
            (true, _) => self.email.clone(),
            (false, true) => self.alias.clone(),
            (false, false) => format!("{}（{}）", self.alias, self.email),
        }
    }

    /// 列表里的叫法：有别名写别名，没有写邮箱
    fn short(&self) -> &str {
        if self.alias.is_empty() {
            &self.email
        } else {
            &self.alias
        }
    }
}

/// 快照里这个工具的、有折合金额的账号（can.cost：没关掉折合金额；第三方 API 账号也有），照账号表的先后；keys 不空时只要这几个，照给的先后
fn accounts_of(snap: &Dict, tool: &str, keys: &[String]) -> Vec<Acct> {
    let entry = snap
        .list("tools")
        .map(|l| l.items())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| e.as_dict())
        .find(|e| e.str("id").as_deref() == Some(tool));
    let all: Vec<Dict> = entry
        .and_then(|e| e.list("accounts"))
        .map(|l| l.items())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| a.as_dict())
        .filter(|a| a.dict("can").is_some_and(|c| c.truthy("cost")))
        .collect();
    let pick = |a: &Dict| Acct {
        alias: a.str("alias").map(|s| s.to_string()).unwrap_or_default(),
        email: a.str("email").map(|s| s.to_string()).unwrap_or_default(),
        cost: a.dict("cost"),
    };
    if keys.is_empty() {
        return all.iter().map(pick).collect();
    }
    keys.iter().filter_map(|k| all.iter().find(|a| a.str("key").as_deref() == Some(k.as_str())).map(pick)).collect()
}

/// 按周还是按天看（App 的按周、按天）
#[derive(Clone, Copy, PartialEq, Debug)]
enum Span {
    Week,
    Day,
}

impl Span {
    /// cost 里那一串时段、按模型的那一段的键
    fn key(self) -> &'static str {
        match self {
            Span::Week => "weeks",
            Span::Day => "days",
        }
    }

    /// 还没过完的那一项、整段：「本周」「近 12 周」，「今天」「近 30 天」
    fn now_word(self) -> &'static str {
        match self {
            Span::Week => "本周",
            Span::Day => "今天",
        }
    }

    fn range_word(self) -> &'static str {
        match self {
            Span::Week => "近 12 周",
            Span::Day => "近 30 天",
        }
    }

    /// summary 里的几项：(这一项, 整段, 平均, 平均了几项, 缓存命中率)
    fn summary_keys(self) -> [&'static str; 5] {
        match self {
            Span::Week => ["current_usd", "weeks_usd", "average_usd", "average_weeks", "weeks_cache_hit"],
            Span::Day => ["today_usd", "days_usd", "average_day_usd", "average_days", "days_cache_hit"],
        }
    }
}

/// 一段里加起来的：金额、请求数、其中没有公开价格的、四种 token（输入、输出、缓存读、缓存写）
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Sum {
    usd: f64,
    requests: i64,
    unpriced: i64,
    tok: [i64; 4],
}

impl Sum {
    /// 一项（weeks[]、days[]、models[] 的一段）：PROTOCOL 2.2 的 usd、requests、unpriced_requests、tokens
    fn of(d: &Dict) -> Sum {
        let t = d.dict("tokens").unwrap_or_default();
        Sum {
            usd: num(d, "usd"),
            requests: int(d, "requests"),
            unpriced: int(d, "unpriced_requests"),
            tok: ["input", "output", "cache_read", "cache_write"].map(|k| int(&t, k)),
        }
    }

    fn add(&mut self, o: &Sum) {
        self.usd += o.usd;
        self.requests += o.requests;
        self.unpriced += o.unpriced;
        for (a, b) in self.tok.iter_mut().zip(o.tok) {
            *a += b;
        }
    }

    /// 缓存命中率：token 加起来以后和 cca 一样算（cost.rs 的 cache_hit）；没有输入是 None
    fn hit(&self) -> Option<f64> {
        let [i, o, r, w] = self.tok.map(i128::from);
        cache_hit(&[0, 0, i, o, r, w, 0]).as_num()
    }

    /// 请求数、四种 token、命中率那几格（没有请求、没有 token 时空着；只有补上的用量、没有请求时请求数空着，同 App）
    fn cells(&self, hit_rate: Option<f64>) -> Vec<String> {
        if self.requests == 0 && self.tok == [0; 4] {
            return vec![String::new(); 6];
        }
        let mut v = vec![if self.requests > 0 { grouped(self.requests) } else { String::new() }];
        v.extend(self.tok.iter().map(|n| tokens(*n)));
        v.push(hit(hit_rate));
        v
    }

    /// 金额那一格（Mac 的 Texts.costModelMoney）：都没有公开价格的写「没有公开价格」；按同系列的标价估算的前面加「≈」
    fn money_cell(&self, estimated: bool) -> String {
        if self.all_unpriced() {
            return "没有公开价格".into();
        }
        format!("{}{}", if estimated { "≈ " } else { "" }, money(self.usd))
    }

    /// 都是没有公开价格的模型的请求（Mac 的 CostModelRange.allUnpriced）
    fn all_unpriced(&self) -> bool {
        self.usd == 0.0 && self.requests > 0 && self.unpriced >= self.requests
    }

    /// 没有请求、没有金额（Mac 的 CostModelRange.isEmpty）
    fn empty(&self) -> bool {
        self.requests == 0 && self.usd == 0.0
    }
}

fn num(d: &Dict, k: &str) -> f64 {
    d.get(k).and_then(|v| v.as_num()).filter(|x| x.is_finite()).unwrap_or(0.0)
}

fn num_opt(d: &Dict, k: &str) -> Option<f64> {
    d.get(k).and_then(|v| v.as_num()).filter(|x| x.is_finite())
}

fn int(d: &Dict, k: &str) -> i64 {
    d.get(k).and_then(|v| v.as_int()).unwrap_or(0).max(0)
}

fn items(d: &Dict, k: &str) -> Vec<Dict> {
    d.list(k).map(|l| l.items()).unwrap_or_default().into_iter().filter_map(|x| x.as_dict()).collect()
}

/// 一张表：表头和各行；各列靠右与否，放不下时第几个去掉（0：不去掉；数小的先去）
struct Grid {
    head: Vec<String>,
    right: Vec<bool>,
    drop: Vec<u8>,
    rows: Vec<Vec<String>>,
    /// 去掉了能去的列还放不下时依次截短哪几列：(第几列, 截的时候留后面的（目录：「…/claude-accounts/cli」）, 最少留几格)。默认第一列：名字
    cut: Vec<(usize, bool, usize)>,
}

impl Grid {
    /// 名字一列（靠左）加上金额、请求数、token、命中率这类（靠右）：cols 是 (表头, 放不下时第几个去掉)
    fn new(name: &str, cols: &[(&str, u8)]) -> Grid {
        let mut head = vec![name.to_string()];
        head.extend(cols.iter().map(|(h, _)| h.to_string()));
        let mut right = vec![false];
        right.extend(cols.iter().map(|_| true));
        let mut drop = vec![0];
        drop.extend(cols.iter().map(|(_, d)| *d));
        Grid { head, right, drop, rows: Vec::new(), cut: vec![(0, false, 6)] }
    }

    /// 会话用量（cost sessions）：最后使用、账号、内容（topics 是 false 时没有：一个都不知道）、目录（dirs 是 false 时没有：Antigravity 的会话库里
    /// 没有目录）、金额、请求、四种 token、命中率、模型；去掉的先后是缓存写、输入、模型、请求、输出、缓存读、命中率，再放不下依次截短目录
    /// （留后面的）、内容、账号
    fn sessions(topics: bool, dirs: bool) -> Grid {
        let mut cols: Vec<(&str, bool, u8)> = vec![("最后使用", false, 0), ("账号", false, 0)];
        let mut cut = vec![(1, false, 6)];
        for (has, name, tail) in [(topics, "内容", false), (dirs, "目录", true)] {
            if has {
                cut.insert(0, (cols.len(), tail, 10));
                cols.push((name, false, 0));
            }
        }
        cols.extend([
            ("金额", true, 0),
            ("请求", true, 4),
            ("输入", true, 2),
            ("输出", true, 5),
            ("缓存读", true, 6),
            ("缓存写", true, 1),
            ("命中率", true, 7),
            ("模型", false, 3),
        ]);
        Grid {
            head: cols.iter().map(|c| c.0.to_string()).collect(),
            right: cols.iter().map(|c| c.1).collect(),
            drop: cols.iter().map(|c| c.2).collect(),
            rows: Vec::new(),
            cut,
        }
    }

    /// 金额、请求、四种 token、命中率：去掉的先后是缓存写、输入、请求、输出、缓存读、命中率
    fn figures(name: &str, money_cols: &[&str]) -> Grid {
        let mut cols: Vec<(&str, u8)> = money_cols.iter().map(|h| (*h, 0)).collect();
        cols.extend([("请求", 3), ("输入", 2), ("输出", 4), ("缓存读", 5), ("缓存写", 1), ("命中率", 6)]);
        Grid::new(name, &cols)
    }

    fn widths(&self) -> Vec<usize> {
        (0..self.head.len())
            .map(|i| self.rows.iter().map(|r| uni::width(&r[i])).chain([uni::width(&self.head[i])]).max().unwrap_or(0))
            .collect()
    }

    fn width_of(w: &[usize], keep: &[bool]) -> usize {
        let cols: Vec<usize> = w.iter().zip(keep).filter(|(_, k)| **k).map(|(w, _)| *w).collect();
        cols.iter().sum::<usize>() + GAP * cols.len().saturating_sub(1)
    }

    /// 一列都不去掉就放得下
    fn fits(&self, room: usize) -> bool {
        Grid::width_of(&self.widths(), &vec![true; self.head.len()]) <= room
    }

    /// 排好的各行（表头在前）：放不下时照 drop 一列一列去掉，还放不下照 cut 依次截短
    fn lines(&self, room: usize) -> Vec<String> {
        let mut w = self.widths();
        let mut keep = vec![true; w.len()];
        while Grid::width_of(&w, &keep) > room {
            match (0..w.len()).filter(|i| keep[*i] && self.drop[*i] > 0).min_by_key(|i| self.drop[*i]) {
                Some(i) => keep[i] = false,
                None => break,
            }
        }
        let mut over = Grid::width_of(&w, &keep).saturating_sub(room);
        for (i, _, least) in &self.cut {
            let less = w[*i].saturating_sub(*least).min(over);
            w[*i] -= less;
            over -= less;
        }
        std::iter::once(&self.head).chain(self.rows.iter()).map(|r| self.line(r, &w, &keep)).collect()
    }

    fn line(&self, r: &[String], w: &[usize], keep: &[bool]) -> String {
        let mut cells = Vec::new();
        for i in (0..r.len()).filter(|i| keep[*i]) {
            let s = match uni::width(&r[i]) > w[i] {
                false => r[i].clone(),
                true if self.cut.iter().any(|(c, tail, _)| *c == i && *tail) => fit_tail(&r[i], w[i]),
                true => fit(&r[i], w[i], false),
            };
            let pad = " ".repeat(w[i].saturating_sub(uni::width(&s)));
            cells.push(if self.right[i] { format!("{pad}{s}") } else { format!("{s}{pad}") });
        }
        cells.join(&" ".repeat(GAP)).trim_end().to_string()
    }
}

/// 要画的：哪个工具、按周还是按天、cost_total（统计的时间、价格表的日期、认不出账号的）、“现在”
struct View<'a> {
    tool: &'a Tool,
    span: Span,
    total: Dict,
    now: f64,
}

impl View<'_> {
    /// 不带账号：标题、各账号一行、不在账号表里的账号一行（两行以上加合计）、按模型的（各行加起来）、几句说明
    fn summary(&self, accounts: &[Acct], room: usize) -> R<Vec<String>> {
        let span = self.span;
        let mut out = vec![self.title(&format!("{} 账号的折合金额", self.tool.label))?];
        let removed = self.removed();
        if accounts.is_empty() && removed.is_none() {
            out.push(format!("还没有 {} 的账号（{} add）。", self.tool.label, self.tool.cmd));
            return Ok(out);
        }
        let used: Vec<(&Acct, &Dict)> = accounts.iter().filter_map(|a| a.cost.as_ref().map(|c| (a, c))).collect();
        if used.is_empty() && removed.is_none() {
            out.push(self.empty_text());
        } else {
            // 账号一格：别名、邮箱各占一小列（和 cca usage 一样）；放不下时有别名的只写别名
            let aw = used.iter().map(|(a, _)| uni::width(&a.alias)).max().unwrap_or(0).min(ALIAS_MAX);
            let ew = used.iter().map(|(a, _)| uni::width(&a.email)).max().unwrap_or(0).min(EMAIL_MAX);
            let label = |a: &Acct, emails: bool| -> String {
                if !emails || a.alias.is_empty() || a.email.is_empty() {
                    return a.short().to_string();
                }
                format!("{}{}{}", fit(&a.alias, aw, true), " ".repeat(GAP), fit(&a.email, ew, false))
            };
            let [cur_k, total_k, _, _, hit_k] = span.summary_keys();
            // 各行：(名字一格, 它的 cost)；不在账号表里的那一行在最后（同 App 各组最后那一行）
            let rows = |emails: bool| -> Vec<(String, &Dict)> {
                let mut rows: Vec<(String, &Dict)> = used.iter().map(|(a, c)| (label(a, emails), *c)).collect();
                rows.extend(removed.as_ref().map(|r| (REMOVED_NAME.to_string(), &r.cost)));
                rows
            };
            let grid = |emails: bool| -> Grid {
                let mut g = Grid::figures("账号", &[span.now_word(), span.range_word()]);
                let mut all = Sum::default();
                let (mut cur_all, mut total_all) = (0.0, 0.0);
                let rows = rows(emails);
                for (name, c) in &rows {
                    let s = c.dict("summary").unwrap_or_default();
                    let sum = range_sum(c, span);
                    all.add(&sum);
                    cur_all += num(&s, cur_k);
                    total_all += num(&s, total_k);
                    let mut row = vec![name.clone(), money(num(&s, cur_k)), money(num(&s, total_k))];
                    row.extend(sum.cells(num_opt(&s, hit_k)));
                    g.rows.push(row);
                }
                if rows.len() >= 2 {
                    let mut row = vec!["合计".to_string(), money(cur_all), money(total_all)];
                    row.extend(all.cells(all.hit()));
                    g.rows.push(row);
                }
                g
            };
            let wide = grid(true);
            out.extend(if aw > 0 && ew > 0 && !wide.fits(room) { grid(false).lines(room) } else { wide.lines(room) });
            let detail = if span == Span::Day { " --days" } else { "" };
            out.push(format!(
                "请求数、token 和缓存命中率是{}的；{}的明细：{} cost 账号{detail}",
                span.range_word(),
                if span == Span::Day { "每天" } else { "每周" },
                self.tool.cmd
            ));
            if let Some(r) = &removed {
                out.push(removed_note(&r.emails, r.accounts));
            }
            let fresh: Vec<&str> = accounts.iter().filter(|a| a.cost.is_none()).map(Acct::short).collect();
            if !fresh.is_empty() {
                out.push(format!("还没有记录：{}。", names(&fresh)));
            }
            let mut costs: Vec<&Dict> = used.iter().map(|(_, c)| *c).collect();
            costs.extend(removed.as_ref().map(|r| &r.cost));
            let models = combined(&costs, span);
            if !models.is_empty() {
                out.push(String::new());
                out.extend(self.models(&models, room));
            }
            out.push(String::new());
            if let Some(u) = self.unattributed() {
                out.push(u);
            }
        }
        out.push(self.footnote());
        Ok(out)
    }

    /// 带账号：标题、App 图下面那一行、各项一行、按模型的、按设备的（两台以上用过它时）、几句说明
    fn detail(&self, a: &Acct, room: usize) -> R<Vec<String>> {
        let span = self.span;
        // 「工作（bob@example.com）的折合金额」「bob@example.com 的折合金额」：英文和中文之间空一格
        let name = a.name();
        let sep = if name.ends_with('）') { "" } else { " " };
        let mut out = vec![self.title(&format!("{name}{sep}的折合金额"))?];
        let Some(c) = &a.cost else {
            out.push(self.empty_text());
            out.push(self.footnote());
            return Ok(out);
        };
        let s = c.dict("summary").unwrap_or_default();
        out.push(caption(&s, span));
        if range_sum(c, span).empty() {
            out.push(format!("最{}没有用量。", span.range_word())); // Mac 的 Texts.costNoUsage
        } else {
            out.extend(self.periods(c, room));
            let models: Vec<Model> = items(c, "models")
                .iter()
                .map(|m| {
                    let r = m.dict(span.key()).unwrap_or_default();
                    let priced_as = m.str("priced_as").map(|s| s.to_string());
                    Model { name: m.get("model").unwrap_or(V::None), priced_as, sum: Sum::of(&r), hit: num_opt(&r, "cache_hit") }
                })
                .filter(|m| !m.sum.empty())
                .collect();
            if !models.is_empty() {
                out.push(String::new());
                out.extend(self.models(&if span == Span::Day { by_money(models) } else { models }, room));
            }
            out.extend(self.devices(c, room));
        }
        out.push(String::new());
        if let Some(since) = num_opt(c, "since_epoch") {
            out.push(self.since(since));
        }
        out.extend(self.notes(c));
        let unpriced: Vec<String> = c
            .list("unpriced_models")
            .map(|l| l.items())
            .unwrap_or_default()
            .iter()
            .filter_map(|m| m.as_str().map(String::from))
            .collect();
        if !unpriced.is_empty() {
            // Mac 的 Texts.costUnpriced：请求数是近 12 周的
            let n = int(&s, "unpriced_requests");
            out.push(format!(
                "这些模型没有公开价格，只统计了请求数：{}{}",
                unpriced.join("、"),
                if n > 0 { format!("（近 12 周 {} 次请求）", grouped(n)) } else { String::new() }
            ));
        }
        out.push(self.footnote());
        Ok(out)
    }

    /// 各项一行（按周 13 项、按天 30 项，cca 给的先后）。整个在第一条记录（since_epoch）以前的不列（不是 0，是没有记录：
    /// 下面「从 … 开始有记录」说了）；第一条记录落在里面的那一项可能偏小，标上「*」，下面说一句
    fn periods(&self, c: &Dict, room: usize) -> Vec<String> {
        let mut g = Grid::figures(if self.span == Span::Week { "周" } else { "日" }, &["金额"]);
        let since = num_opt(c, "since_epoch");
        let mut partial = false;
        for p in items(c, self.span.key()) {
            if since.is_some_and(|s| num(&p, "end_epoch") <= s) {
                continue;
            }
            let sum = Sum::of(&p);
            let mut name = self.period_label(&p);
            if p.truthy("partial") {
                name.push_str(" *");
                partial = true;
            }
            let mut row = vec![name, money(sum.usd)];
            row.extend(sum.cells(sum.hit()));
            g.rows.push(row);
        }
        let mut out = g.lines(room);
        if partial {
            out.push("* 这一项开始时还没有记录，可能偏小".into()); // Mac 的 Texts.costBarDetail
        }
        out
    }

    /// 两台以上设备用过这个账号时按设备的：金额、命中率（cca 不给每台设备的请求数、token）。3.7.4 及以前的 cca 只为诊断列出来的
    /// （`used` 是 false）不列，同 App
    fn devices(&self, c: &Dict, room: usize) -> Vec<String> {
        let devices: Vec<Dict> =
            items(c, "devices").into_iter().filter(|d| !matches!(d.get("used"), Some(V::Bool(false)))).collect();
        if devices.len() < 2 {
            return Vec::new();
        }
        let span = self.span;
        let [cur_k, total_k, _, _, hit_k] = span.summary_keys();
        let mut g = Grid::new("设备", &[(span.now_word(), 0), (span.range_word(), 0), ("命中率", 1)]);
        for d in &devices {
            let ds = d.dict("summary").unwrap_or_default();
            g.rows.push(vec![device_name(d), money(num(&ds, cur_k)), money(num(&ds, total_k)), hit(num_opt(&ds, hit_k))]);
        }
        let mut out = vec![String::new(), format!("按设备 · {}", span.range_word())];
        out.extend(g.lines(room));
        out
    }

    /// 第一行：「Claude 账号的折合金额（按周）· 3 分钟前统计」
    fn title(&self, what: &str) -> R<String> {
        let how = if self.span == Span::Week { "按周" } else { "按天" };
        let fresh = self.freshness()?;
        Ok(if fresh.is_empty() { format!("{what}（{how}）") } else { format!("{what}（{how}）· {fresh}") })
    }

    /// 多久以前统计的（Mac 的 Texts.costFreshness）：正在做第一次统计「正在统计…」，还没统计过「尚未统计」
    fn freshness(&self) -> R<String> {
        let scan = self.total.dict("scan").unwrap_or_default();
        Ok(match scan.str("state").as_deref() {
            Some("scanning") => "正在统计…".into(),
            Some("never") => "尚未统计".into(),
            _ => match num_opt(&scan, "updated_epoch") {
                Some(at) if self.now - at < 60.0 => "刚刚统计".into(),
                Some(at) => format!("{}前统计", ago(self.now - at)?),
                None => String::new(),
            },
        })
    }

    /// 还没有记录（Mac 的 Texts.costEmpty）；还没统计过时说怎么马上统计
    fn empty_text(&self) -> String {
        let scan = self.total.dict("scan").unwrap_or_default();
        match scan.str("state").as_deref() {
            Some("scanning") => "正在统计：第一次要把会话记录全读一遍，可能要一会儿，稍后再看。".into(),
            Some("never") => "尚未统计：运行 cca cost sync 马上统计（第一次要把会话记录全读一遍，可能要一会儿）。".into(),
            _ => format!("还没有记录：用 {} 工作后会显示在这里。", self.tool.product),
        }
    }

    /// 按模型的那一张：小标题「按模型 · 近 12 周」、各模型一行；有按同系列的标价估算的新模型时说一句
    fn models(&self, models: &[Model], room: usize) -> Vec<String> {
        let mut g = Grid::figures("模型", &["金额"]);
        for m in models {
            let mut row = vec![model_name(&m.name), m.sum.money_cell(m.priced_as.is_some())];
            row.extend(m.sum.cells(m.hit));
            g.rows.push(row);
        }
        let mut out = vec![format!("按模型 · {}", self.span.range_word())];
        out.extend(g.lines(room));
        out.extend(estimated(models));
        out
    }

    /// cost_total.removed 里这个工具的那一项（这台设备上不在账号表里的账号）；没有、格式不对时是 None
    fn removed(&self) -> Option<Removed> {
        let r = items(&self.total, "removed").into_iter().find(|r| r.str("tool").as_deref() == Some(self.tool.name))?;
        let cost = r.dict("cost")?;
        let emails: Vec<String> =
            r.list("emails").map(|l| l.items()).unwrap_or_default().iter().filter_map(|e| e.as_str().map(String::from)).collect();
        let accounts = (int(&r, "accounts") as usize).max(emails.len()).max(1);
        Some(Removed { emails, accounts, cost })
    }

    /// 认不出是哪个账号的用量（所有设备的，不分工具）：有时说一句，不算进合计（3.9.13 起；3.9.8～3.9.12 算进了 cost_total 的合计，这张表
    /// 读的总是同一个 cca 给的 _gui state，不用照 counted 分开说）
    fn unattributed(&self) -> Option<String> {
        let s = self.total.dict("unattributed")?.dict("cost")?.dict("summary")?;
        let usd = num(&s, self.span.summary_keys()[1]);
        if usd <= 0.0 {
            return None;
        }
        Some(format!("{}另有 {} 无法识别属于哪个账号（不分工具），未计入。", self.span.range_word(), money(usd)))
    }

    /// 实际模型（cost actual）：标题、说明，账号一个一段（那一句、一张表；没有记录的带账号看时说一句，不带账号时不列），无法识别账号的
    /// 一段（shared），最后是只比对名字的那一句。字照三个 App 的 Texts.actual…
    fn actual(&self, accounts: &[Dict], shared: Option<&Dict>, named: bool, room: usize) -> R<Vec<String>> {
        let fresh = self.freshness()?;
        let what = format!("{} 账号的实际模型（近 {} 天）", self.tool.label, super::ACTUAL_DAYS);
        let mut out = vec![if fresh.is_empty() { what } else { format!("{what}· {fresh}") }];
        // 这个工具一个账号都没有、也没有认不出账号的：同 summary
        if accounts.is_empty() && shared.is_none() && !named {
            out.push(format!("还没有 {} 的账号（{} add）。", self.tool.label, self.tool.cmd));
            return Ok(out);
        }
        out.push("每次请求选的模型，和服务器报的、实际回答的模型是否一致。".into());
        let mut any = false;
        for a in accounts {
            let name = key_name(&a.str("key").unwrap_or_default());
            match a.dict("actual_models") {
                Some(m) => {
                    out.extend([String::new(), format!("{name} · {}", actual_summary(&m))]);
                    out.extend(actual_grid(&m, self.now, room));
                    any = true;
                }
                None if named => {
                    out.extend([String::new(), format!("{name} · 近 {} 天没有请求记录。", super::ACTUAL_DAYS)]);
                    any = true;
                }
                None => {}
            }
        }
        if let Some(m) = shared {
            out.extend([String::new(), format!("无法识别账号 · {}", actual_summary(m))]);
            out.extend(actual_grid(m, self.now, room));
            out.push(format!(
                "{} 里的请求、直接运行 agy 的请求：各 {} 账号共用同一份会话库，无法识别属于哪个账号。",
                self.tool.app_label, self.tool.label
            ));
            any = true;
        }
        if !any {
            let scan = self.total.dict("scan").unwrap_or_default();
            out.push(String::new());
            out.push(match scan.str("state").as_deref() {
                Some("scanning" | "never") => self.empty_text(),
                _ => format!("近 {} 天没有请求记录：用 {} 工作后会显示在这里。", super::ACTUAL_DAYS, self.tool.product),
            });
            return Ok(out);
        }
        out.extend([
            String::new(),
            format!(
                "只比对服务器报的模型名：名称一致不代表没有「降智」，那个用 {} fingerprint 查。变体是名称比选的模型多出几段的版本（多半是灰度、试验中的）。",
                self.tool.cmd
            ),
        ]);
        Ok(out)
    }

    /// 这台设备上的会话用量（cost sessions，App、手机上叫「会话用量」：别叫「最近的会话」，免得当成能接入的远程会话）：标题、一个会话一行、几句说明（没列出的、补上的用量、估算的模型、按谁的价格折算）
    fn sessions(&self, rows: &[Dict], more: usize, limit: usize, order: SessOrder, keys: &[String], room: usize) -> R<Vec<String>> {
        // 默认最后使用的在前（第一列就是它，不再说）；按金额排时写明
        let span = match order {
            SessOrder::Recent => "（这台设备，近 30 天）",
            SessOrder::Usd => "（这台设备，近 30 天，金额多的在前）",
        };
        let what = if keys.is_empty() {
            format!("{} 账号的会话用量{span}", self.tool.label)
        } else {
            let name = keys.iter().map(|k| key_name(k)).collect::<Vec<String>>().join("、");
            let sep = if name.ends_with('）') { "" } else { " " };
            format!("{name}{sep}的会话用量{span}")
        };
        let fresh = self.freshness()?;
        // 「（这台设备，近 30 天）· 刚刚统计」：全角的括号后面不再空一格（同 title）
        let mut out = vec![if fresh.is_empty() { what } else { format!("{what}· {fresh}") }];
        if rows.is_empty() {
            let scan = self.total.dict("scan").unwrap_or_default();
            out.push(match scan.str("state").as_deref() {
                Some("scanning" | "never") => self.empty_text(),
                _ => {
                    let whose = match keys.len() {
                        0 => format!(" {} ", self.tool.product),
                        1 => "这个账号".into(),
                        _ => "这几个账号".into(),
                    };
                    format!("近 30 天这台设备上还没有{whose}的会话。")
                }
            });
            out.push(self.footnote());
            return Ok(out);
        }
        let dirs = rows.iter().any(|r| r.str("cwd").is_some());
        let topics = rows.iter().any(|r| !topic_cell(r).is_empty());
        let mut g = Grid::sessions(topics, dirs);
        let (mut est, mut gap): (Vec<(String, String)>, bool) = (Vec::new(), false);
        for r in rows {
            let models = items(r, "models");
            let mut priced = false;
            for m in &models {
                if let (Some(name), Some(base)) = (m.str("model"), m.str("priced_as")) {
                    priced = true;
                    if !est.iter().any(|(n, _)| **n == *name) {
                        est.push((name.to_string(), base.to_string()));
                    }
                }
            }
            let sum = Sum::of(r);
            let mut row = vec![past_time(num(r, "last_epoch"), self.now), account_cell(r)];
            if topics {
                row.push(topic_cell(r));
            }
            if dirs {
                row.push(r.str("cwd").map(|c| home_tilde(&c)).unwrap_or_default());
            }
            row.push(sum.money_cell(priced));
            row.extend(sum.cells(num_opt(r, "cache_hit")));
            row.push(models.first().map(|m| model_name(&m.get("model").unwrap_or(V::None))).unwrap_or_default());
            g.rows.push(row);
            gap |= num(r, "gap_usd") > 0.0;
        }
        out.extend(g.lines(room));
        if more > 0 {
            out.push(format!("还有 {more} 个会话没列出（--limit {} 列出全部）。", limit + more));
        }
        if gap {
            out.push("金额里有照 Claude Code 自己记的合计补上的用量（会话记录里没有的那部分）。".into());
        }
        let est: Vec<(&str, &str)> = est.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        out.extend(estimated_notes(&est));
        out.push(String::new());
        out.push(self.footnote());
        Ok(out)
    }

    /// 一直写着的那句（Mac 的 Texts.costFootnote）：按谁的价格折算、价格表是哪天的，不是实际花费
    fn footnote(&self) -> String {
        let who = match self.tool.kind {
            Kind::Claude => "Anthropic",
            Kind::Codex => "OpenAI",
            Kind::Agy => "Google",
        };
        // 价格表的日期（Mac 的 Texts.costPricesDate）：认不出就原样
        let date = self.total.str("prices_date").map(|s| match date_parts(&s) {
            Some((y, m, d)) => format!("（价格表 {y} 年 {m} 月 {d} 日）"),
            None => format!("（价格表 {s}）"),
        });
        format!("按 {who} 官方 API 的价格折算{}，不是实际花费：订阅并不按此收费。", date.unwrap_or_default())
    }

    /// 从什么时候开始有记录（Mac 的 Texts.costSince）
    fn since(&self, epoch: f64) -> String {
        let since = format!("从 {}开始有记录。", day_text(epoch, self.now));
        match self.tool.kind {
            Kind::Codex => since + "Codex 0.157 及以后的会话才带有账号信息，更早的无法统计。",
            Kind::Agy => since + "只有用 cca 启动的 Antigravity 会话能识别账号，直接运行 agy 的会计入「无法识别账号」。",
            Kind::Claude => since,
        }
    }

    /// 同步的状态、还没算进来的设备、很久没同步上来的设备（Mac 的 Texts.costNotes，看所有设备时）
    fn notes(&self, c: &Dict) -> Vec<String> {
        let mut out = Vec::new();
        let sync = c.dict("sync").unwrap_or_default();
        match sync.str("state").as_deref() {
            Some("not_logged_in") => out.push("这台设备未登录这个账号，显示的是上次同步的数据".to_string()),
            Some("pending") => out.push("尚未与其他设备同步".into()),
            Some("local_only") => {
                out.push("只统计了这台设备：这个账号不是 Team 分配的，或这台设备无法使用那个 Team 的服务器".into())
            }
            Some("off") => out.push("只统计了这台设备：这台设备关闭了设备统计".into()),
            Some("ok") | None => {}
            Some(_) => out.push(format!("上次同步失败{}", sync.str("message").map(|m| format!("：{m}")).unwrap_or_default())),
        }
        let missing: Vec<String> =
            items(&sync, "missing").iter().map(|m| m.str("name").map(|s| s.to_string()).unwrap_or_default()).collect();
        if !missing.is_empty() {
            let refs: Vec<&str> = missing.iter().map(String::as_str).collect();
            out.push(format!("还有 {} 台设备未统计在内（{}，可能 cca 版本太旧）", missing.len(), names(&refs)));
        }
        for d in items(c, "devices") {
            if d.truthy("stale") && !d.truthy("revoked") && !d.truthy("me") {
                let name = d.str("name").map(|s| s.to_string()).unwrap_or_default();
                out.push(match num_opt(&d, "synced_epoch") {
                    Some(at) => format!("{name} {} 之后的数据还没同步过来", past_time(at, self.now)),
                    None => format!("{name} 最近的用量还没同步过来"),
                });
            }
        }
        out
    }

    /// 一项的叫法：还没过完的「本周至今」「今天」；按周「11 月 4 日–11 日」，按天「11 月 6 日 周五」（Mac 的 Texts.costRange）
    fn period_label(&self, p: &Dict) -> String {
        if p.truthy("current") {
            return format!("{}{}", self.span.now_word(), if self.span == Span::Week { "至今" } else { "" });
        }
        match self.span {
            Span::Week => week_range(num(p, "start_epoch"), num(p, "end_epoch"), self.now),
            Span::Day => day_label(p, self.now),
        }
    }
}

/// 按模型的一行：模型名（null 是没按模型记下的那一部分）、暂按哪个模型的价格估算、这一段的几样、缓存命中率
struct Model {
    name: V,
    priced_as: Option<String>,
    sum: Sum,
    hit: Option<f64>,
}

/// 表下面说「不在列表里的账号」那一行是什么：「不在列表里的账号：」接着 Mac 的 Texts.costRemovedNote（哪几种账号、计入了合计、
/// 经 Team 同步过的含别的设备上的，后面列出邮箱；不经 cca 登录的账号不算）
fn removed_note(emails: &[String], accounts: usize) -> String {
    let who = if emails.is_empty() {
        String::new()
    } else {
        let more = if accounts > emails.len() { format!(" 等 {accounts} 个") } else { String::new() };
        format!("：{}{more}", emails.join("、"))
    };
    format!(
        "{REMOVED_NAME}：删掉的、Team 不再分配而移出的账号的用量也计入合计（经 Team 同步过的账号含别的设备上的）{who}。别的设备上有、这台设备没有的第三方 API 账号也算在这里。不经 cca 登录的账号不计入。"
    )
}

/// 各行按模型的加起来（不带账号时那一张：各账号的、不在账号表里的）：按金额、请求数从多到少，再按模型名；没按模型记下的在最后
fn combined(costs: &[&Dict], span: Span) -> Vec<Model> {
    let mut by: BTreeMap<Option<String>, (Sum, Option<String>)> = BTreeMap::new();
    for c in costs {
        for m in items(c, "models") {
            let name = m.get("model").and_then(|x| x.as_str().map(String::from));
            let e = by.entry(name).or_default();
            e.0.add(&Sum::of(&m.dict(span.key()).unwrap_or_default()));
            if e.1.is_none() {
                e.1 = m.str("priced_as").map(|s| s.to_string());
            }
        }
    }
    let models: Vec<Model> = by
        .into_iter()
        .filter(|(_, (s, _))| !s.empty())
        .map(|(name, (sum, priced_as))| Model { name: name.map_or(V::None, V::from), priced_as, hit: sum.hit(), sum })
        .collect();
    by_money(models)
}

/// 按金额、请求数从多到少（一样多照原来的先后），没按模型记下的在最后（按天看时 App 也这样重排）
fn by_money(mut models: Vec<Model>) -> Vec<Model> {
    models.sort_by(|a, b| {
        a.name.is_none().cmp(&b.name.is_none()).then(b.sum.usd.total_cmp(&a.sum.usd)).then(b.sum.requests.cmp(&a.sum.requests))
    });
    models
}

/// 模型的叫法（Mac 的 Texts.costModelName）
fn model_name(name: &V) -> String {
    match name.as_str() {
        None => "未按模型记录的".into(),
        Some("") => "未记录模型名".into(),
        Some(m) => m.to_string(),
    }
}

/// 设备的叫法（Mac 的 Texts.costDeviceName）：这台设备「studio-mac（这台）」，撤销了的「old-mini（已撤销）」
fn device_name(d: &Dict) -> String {
    let name = d.str("name").map(|s| s.to_string()).unwrap_or_default();
    if d.truthy("me") {
        name + "（这台）"
    } else if d.truthy("revoked") {
        name + "（已撤销）"
    } else {
        name
    }
}

/// 有按同系列的标价估算的新模型、按设置里的模型估算的自动审查时（Mac 的 Texts.costEstimated）：这一段里没有用量、都没算钱的不算
fn estimated(models: &[Model]) -> Vec<String> {
    let est: Vec<(&str, &str)> = models
        .iter()
        .filter(|m| !m.sum.empty() && !m.sum.all_unpriced())
        .filter_map(|m| Some((m.name.as_str()?, m.priced_as.as_deref()?)))
        .collect();
    estimated_notes(&est)
}

/// estimated 的那几句：est 是 (模型, 按哪个模型的价格估算)。价格表里还没有的新模型一句；Codex 的自动审查（官方没有公开价格，按设置里的
/// 模型估算：cost/review.rs）另一句，说怎么换
fn estimated_notes(est: &[(&str, &str)]) -> Vec<String> {
    let (review, new): (Vec<_>, Vec<_>) = est.iter().partition(|(m, _)| *m == REVIEW_MODEL);
    let mut out = Vec::new();
    match new.as_slice() {
        [] => {}
        [(model, base)] => out.push(format!("检测到新模型 {model}：cca 的价格表中还没有它，暂按 {base} 的价格估算（≈）")),
        _ => {
            let all: Vec<&str> = new.iter().map(|(m, _)| *m).collect();
            out.push(format!("检测到新模型 {}：cca 的价格表中还没有，暂按同系列的价格估算（≈）", all.join("、")));
        }
    }
    if let Some((_, base)) = review.first() {
        out.push(format!("Codex 的自动审查（{REVIEW_MODEL}）官方没有公开价格，按 {base} 的价格估算（≈）；换一个：cca cost review"));
    }
    out
}

/// 一个账号这一段（近 12 周、近 30 天）加起来的
fn range_sum(c: &Dict, span: Span) -> Sum {
    let mut s = Sum::default();
    for p in items(c, span.key()) {
        s.add(&Sum::of(&p));
    }
    s
}

/// 图下面那一行（Mac 的 Texts.costCaption）：按周「本周 $483.51 · 平均每周 $988.78（7 周）· 近 12 周合计 $8,052 · 缓存命中 97.3%」
fn caption(s: &Dict, span: Span) -> String {
    let [cur, total, avg, n, hit_k] = span.summary_keys();
    let unit = if span == Span::Week { "周" } else { "天" };
    let mut parts = vec![format!("{} {}", span.now_word(), money(num(s, cur)))];
    if let Some(a) = num_opt(s, avg) {
        let n = int(s, n);
        parts.push(format!("平均每{unit} {}{}", money(a), if n > 0 { format!("（{n} {unit}）") } else { String::new() }));
    }
    parts.push(format!("{}合计 {}", span.range_word(), money(num(s, total))));
    if let Some(h) = num_opt(s, hit_k) {
        parts.push(format!("缓存命中 {}", hit(Some(h))));
    }
    parts.join(" · ")
}

/// 行首不放的标点（折行时连前一个字一起挪到下一行）
const CLOSING: &[&str] = &["，", "。", "、", "：", "；", "）", "」", "！", "？", "…"];

/// 一行按终端的宽度折开（表格的行已经放得下，原样）。「 · 」隔开的几项（App 图下面那一行这种）在隔开处折，行尾留「 ·」；
/// 别的按字折：连着的英文、数字、金额不拆开（比一整行还长时才按字拆），行首不放「，。）」这类标点
fn wrap(s: &str, room: usize) -> Vec<String> {
    if uni::width(s) <= room {
        return vec![s.to_string()];
    }
    if !s.contains(" · ") {
        return wrap_words(s, room);
    }
    let mut lines = Vec::new();
    let mut cur = String::new();
    for part in s.split(" · ") {
        let next = if cur.is_empty() { part.to_string() } else { format!("{cur} · {part}") };
        // 留出行尾「 ·」的两格
        if cur.is_empty() || uni::width(&next) + 2 <= room {
            cur = next;
        } else {
            lines.push(format!("{cur} ·"));
            cur = part.to_string();
        }
    }
    lines.push(cur);
    lines.iter().flat_map(|l| wrap_words(l, room)).collect()
}

/// 按字折行（wrap 的后一半）
fn wrap_words(s: &str, room: usize) -> Vec<String> {
    if uni::width(s) <= room {
        return vec![s.to_string()];
    }
    // 拆成不再拆开的小段：连着的 ASCII 非空白字符是一段，别的一个字一段
    let word = |c: char| c.is_ascii() && !c.is_ascii_whitespace();
    let mut units: Vec<String> = Vec::new();
    for c in s.chars() {
        match units.last_mut() {
            Some(u) if word(c) && u.chars().last().is_some_and(word) => u.push(c),
            _ => units.push(c.to_string()),
        }
    }
    let width = |l: &[String]| l.iter().map(|u| uni::width(u)).sum::<usize>();
    let mut lines: Vec<String> = Vec::new();
    let mut line: Vec<String> = Vec::new();
    for u in units {
        if line.is_empty() && u == " " {
            continue; // 折行处的空格不要
        }
        if width(&line) + uni::width(&u) <= room {
            line.push(u);
            continue;
        }
        // 放不下：折到下一行。行首不放的标点连前面的字一起挪下去（这一行至少留一段）
        let mut carry = vec![u];
        while CLOSING.contains(&carry[0].as_str()) && line.len() > 1 {
            carry.insert(0, line.pop().unwrap_or_default());
        }
        if !line.is_empty() {
            lines.push(line.concat().trim_end().to_string());
        }
        line = Vec::new();
        for u in carry {
            // 一段比一整行还长：按字拆
            let mut rest = u.as_str();
            while width(&line) + uni::width(rest) > room {
                let avail = room - width(&line);
                let (mut used, mut cut) = (0, 0);
                for (i, c) in rest.char_indices() {
                    let w = if uni::is_wide(c) { 2 } else { 1 };
                    if used + w > avail {
                        break;
                    }
                    used += w;
                    cut = i + c.len_utf8();
                }
                if cut > 0 {
                    line.push(rest[..cut].to_string());
                    rest = &rest[cut..];
                }
                lines.push(line.concat().trim_end().to_string());
                line = Vec::new();
            }
            if !(line.is_empty() && rest == " ") && !rest.is_empty() {
                line.push(rest.to_string());
            }
        }
    }
    if !line.is_empty() {
        lines.push(line.concat().trim_end().to_string());
    }
    lines
}

/// 「a、b、c」，再多写「a、b、c 等」
fn names(list: &[&str]) -> String {
    if list.len() <= 3 {
        list.join("、")
    } else {
        format!("{} 等", list[..3].join("、"))
    }
}

/// cca 给的本地日期 YYYY-MM-DD：(年, 月, 日)；格式不对是 None
fn date_parts(s: &str) -> Option<(i64, i64, i64)> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let (y, m, d) = (s[..4].parse().ok()?, s[5..7].parse().ok()?, s[8..].parse().ok()?);
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then_some((y, m, d))
}

/// 「11 月 3 日」，不是今年的带年份（Mac 的 Texts.dayText）
fn day_text(t: f64, now: f64) -> String {
    let (a, n) = (localtime(t), localtime(now));
    let day = format!("{} 月 {} 日", a.mon, a.mday);
    if a.year == n.year {
        day
    } else {
        format!("{} 年 {day}", a.year)
    }
}

/// 按周的一项的起止：在本地零点结束的（按日历切的周）写到前一天；同一个月的后面只写日
fn week_range(start: f64, end: f64, now: f64) -> String {
    let e = localtime(end);
    let last = if end.fract() == 0.0 && e.hour == 0 && e.min == 0 && e.sec == 0 { end - 1.0 } else { end };
    let (a, b) = (localtime(start), localtime(last));
    let head = day_text(start, now);
    if a.year == b.year && a.mon == b.mon {
        if a.mday == b.mday {
            head
        } else {
            format!("{head}–{} 日", b.mday)
        }
    } else {
        format!("{head}–{}", day_text(last, now))
    }
}

/// 按天的一项：「11 月 6 日 周五」，照 cca 给的日期（没有时取这一项的正中间）
fn day_label(p: &Dict, now: f64) -> String {
    if let Some((y, m, d)) = p.str("date").and_then(|s| date_parts(&s)) {
        let wd = (timegm(y, m, d, 0, 0, 0).div_euclid(86400) + 3).rem_euclid(7) as usize; // 1970-01-01 是周四（周一是 0）
        let day = if y == i64::from(localtime(now).year) { format!("{m} 月 {d} 日") } else { format!("{y} 年 {m} 月 {d} 日") };
        return format!("{day} 周{}", WEEKDAYS[wd]);
    }
    let mid = (num(p, "start_epoch") + num(p, "end_epoch")) / 2.0;
    format!("{} 周{}", day_text(mid, now), WEEKDAYS[localtime(mid).wday.rem_euclid(7) as usize])
}

/// 放不下时留后面的、前面写「…」（目录：「…/claude-accounts/cli」）
fn fit_tail(s: &str, w: usize) -> String {
    if uni::width(s) <= w {
        return s.to_string();
    }
    let (mut tail, mut used) = (Vec::new(), 1); // 「…」占一格
    for c in s.chars().rev() {
        let cw = if uni::is_wide(c) { 2 } else { 1 };
        if used + cw > w {
            break;
        }
        tail.push(c);
        used += cw;
    }
    format!("…{}", tail.into_iter().rev().collect::<String>())
}

/// 过去的一个时刻（Mac 的 Texts.pastTime）：今天的写钟点，昨天「昨天 15:00」，一周内「周四 15:00」，再早写日期
fn past_time(t: f64, now: f64) -> String {
    let (a, n) = (localtime(t), localtime(now));
    let clock = format!("{:02}:{:02}", a.hour, a.min);
    let days = (timegm(i64::from(n.year), i64::from(n.mon), i64::from(n.mday), 0, 0, 0)
        - timegm(i64::from(a.year), i64::from(a.mon), i64::from(a.mday), 0, 0, 0))
    .div_euclid(86400);
    match days {
        d if d <= 0 => clock,
        1 => format!("昨天 {clock}"),
        d if d < 7 => format!("周{} {clock}", WEEKDAYS[a.wday.rem_euclid(7) as usize]),
        _ => day_text(t, now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::py::time::mktime;

    fn d(text: &str) -> Dict {
        json::loads(text).unwrap().as_dict().unwrap()
    }

    /// 本地时间的某个整点（用例照这个进程的时区算，换了时区也成立）
    fn at(y: i32, m: i32, day: i32, h: i32) -> f64 {
        mktime(y, m, day, h, 0, 0, -1)
    }

    /// 日期的写法和 Mac 的 Texts.dayText、CostTexts.costRange、Texts.pastTime 一样
    #[test]
    fn dates_like_the_app() {
        let now = at(2026, 11, 13, 15);
        assert_eq!(day_text(at(2026, 11, 3, 12), now), "11 月 3 日");
        assert_eq!(day_text(at(2025, 10, 3, 12), now), "2025 年 10 月 3 日");
        // 按日历切的周在本地零点结束：写到前一天；额度窗口切的不在零点结束
        assert_eq!(week_range(at(2026, 11, 3, 0), at(2026, 11, 10, 0), now), "11 月 3 日–9 日");
        assert_eq!(week_range(at(2026, 11, 4, 9), at(2026, 11, 11, 9), now), "11 月 4 日–11 日");
        assert_eq!(week_range(at(2026, 10, 27, 0), at(2026, 11, 3, 0), now), "10 月 27 日–11 月 2 日");
        assert_eq!(week_range(at(2025, 12, 29, 0), at(2026, 1, 5, 0), now), "2025 年 12 月 29 日–1 月 4 日");
        assert_eq!(week_range(at(2026, 11, 6, 0), at(2026, 11, 6, 20), now), "11 月 6 日");
        // 按天：照 cca 给的日期（2026-11-06 是周五），没有日期时取这一项的正中间
        assert_eq!(day_label(&d(r#"{"date": "2026-11-06"}"#), now), "11 月 6 日 周五");
        assert_eq!(day_label(&d(r#"{"date": "2025-12-28"}"#), now), "2025 年 12 月 28 日 周日");
        let p = d(&format!(r#"{{"start_epoch": {}, "end_epoch": {}}}"#, at(2026, 11, 9, 0), at(2026, 11, 10, 0)));
        assert_eq!(day_label(&p, now), "11 月 9 日 周一");
        assert_eq!(past_time(at(2026, 11, 13, 9) + 300.0, now), "09:05");
        assert_eq!(past_time(at(2026, 11, 12, 18), now), "昨天 18:00");
        assert_eq!(past_time(at(2026, 11, 10, 9), now), "周二 09:00");
        assert_eq!(past_time(at(2026, 11, 3, 9), now), "11 月 3 日");
        assert_eq!(date_parts("2026-11-25"), Some((2026, 11, 25)));
        assert_eq!((date_parts("2026-13-01"), date_parts("2026-1-01"), date_parts("")), (None, None, None));
    }

    /// App 图下面那一行（Mac 的 CostTexts.costCaption）：平均算不出来、缓存命中率没有时不写
    #[test]
    fn caption_like_the_app() {
        let s =
            d(r#"{"current_usd": 48.35, "average_usd": 98.78, "average_weeks": 7, "weeks_usd": 8052.4, "weeks_cache_hit": 0.9736,
                      "today_usd": 3.91, "average_day_usd": null, "average_days": 0, "days_usd": 420.0, "days_cache_hit": null}"#);
        assert_eq!(caption(&s, Span::Week), "本周 $48.35 · 平均每周 $98.78（7 周） · 近 12 周合计 $8,052 · 缓存命中 97.3%");
        assert_eq!(caption(&s, Span::Day), "今天 $3.91 · 近 30 天合计 $420");
    }

    /// 金额、请求数、token、命中率那几格：没有公开价格、估算的、只有补上的用量（请求数空着）、什么都没有
    #[test]
    fn cells_like_the_app() {
        let s = Sum { usd: 0.0, requests: 316, unpriced: 316, tok: [0; 4] };
        assert!(s.all_unpriced() && !s.empty());
        assert_eq!(s.money_cell(false), "没有公开价格");
        let s = Sum { usd: 12.5, requests: 0, unpriced: 0, tok: [100, 50, 900, 0] };
        assert_eq!(s.money_cell(true), "≈ $12.50");
        assert_eq!(s.hit(), Some(0.9));
        assert_eq!(s.cells(s.hit()), ["", "100", "50", "900", "0", "90%"]);
        assert_eq!(Sum::default().cells(None), vec![String::new(); 6]);
        let mut all = Sum { usd: 1.0, requests: 2, unpriced: 1, tok: [1, 2, 3, 4] };
        all.add(&Sum { usd: 2.0, requests: 3, unpriced: 0, tok: [10, 20, 30, 40] });
        assert_eq!(all, Sum { usd: 3.0, requests: 5, unpriced: 1, tok: [11, 22, 33, 44] });
        assert_eq!(model_name(&V::None), "未按模型记录的");
        assert_eq!(model_name(&V::from("")), "未记录模型名");
    }

    /// 放不下时先去掉缓存写、输入、请求，再去掉输出、缓存读、命中率，最后截短名字；每一行都不超过给的宽度
    #[test]
    fn narrow_terminals_drop_columns_in_order() {
        let mut g = Grid::figures("账号", &["本周", "近 12 周"]);
        let row = ["a-rather-long-account-alias", "$12.30", "$1,234", "8,804", "120K", "802K", "210M", "4M", "97.3%"];
        g.rows.push(row.iter().map(|s| s.to_string()).collect());
        let order = ["缓存写", "输入", "请求", "输出", "缓存读", "命中率"];
        let full = uni::width(&g.lines(1000)[1]);
        assert!(g.fits(full) && !g.fits(full - 1));
        let mut dropped = 0;
        for room in (24..=full).rev() {
            let lines = g.lines(room);
            assert!(lines.iter().all(|l| uni::width(l) <= room), "{room}: {lines:?}");
            let gone = order.iter().take_while(|h| !lines[0].contains(**h)).count();
            assert!(order[gone..].iter().all(|h| lines[0].contains(*h)), "先后不对（{room}）：{}", lines[0]);
            assert!(gone >= dropped, "去掉的列又回来了（{room}）");
            dropped = gone;
        }
        assert_eq!(dropped, order.len());
        let narrow = g.lines(24);
        assert!(narrow[1].starts_with("a-rat…") && narrow[1].contains("$1,234"), "{narrow:?}");
    }

    /// 会话那一张：能去的列都去掉了还放不下，依次截短目录（留后面的）、内容、账号；没有简介、没有目录的没有那一列
    #[test]
    fn sessions_shorten_in_order() {
        let (who, what, dir) = ("a-long-account-alias", "修复登录以后回不到原来那一页", "~/Projects/claude-accounts/cli");
        let mut g = Grid::sessions(true, true);
        let rest = ["$12.30", "8,804", "1", "2", "3", "4", "97.3%", "claude-opus-5-5"];
        g.rows.push(["昨天 18:00", who, what, dir].iter().chain(&rest).map(|s| s.to_string()).collect());
        let full = uni::width(&g.lines(1000)[1]);
        let mut seen = Vec::new();
        for room in (50..=full).rev() {
            let lines = g.lines(room);
            assert!(lines.iter().all(|l| uni::width(l) <= room), "{room}: {lines:?}");
            let whole = [dir, what, who].map(|s| lines[1].contains(s));
            assert!(whole[0] <= whole[1] && whole[1] <= whole[2], "先后不对（{room}）：{}", lines[1]);
            if seen.last() != Some(&whole) {
                seen.push(whole);
            }
        }
        assert_eq!(seen, [[true; 3], [false, true, true], [false, false, true], [false; 3]]);
        let narrow = &g.lines(50)[1];
        assert!(narrow.contains("…ccounts/cli") || narrow.contains("nts/cli"), "目录留后面的：{narrow}");
        for (topics, dirs) in [(true, false), (false, true), (false, false)] {
            let head = &Grid::sessions(topics, dirs).lines(200)[0];
            assert_eq!((head.contains("内容"), head.contains("目录")), (topics, dirs), "{head}");
        }
    }

    /// 内容简介那一格：评审自己的对话说的是评的哪个会话；太长的截短
    #[test]
    fn topic_cells() {
        assert_eq!(topic_cell(&d(r#"{"topic": "修复登录"}"#)), "修复登录");
        assert_eq!(topic_cell(&d(r#"{"topic": null}"#)), "");
        assert_eq!(topic_cell(&d(r#"{"topic": null, "review_of": {"session": "s", "topic": "修复登录"}}"#)), "评审：修复登录");
        assert_eq!(topic_cell(&d(r#"{"topic": null, "review_of": {"session": "s", "topic": null}}"#)), "评审");
        let long = topic_cell(&d(&format!(r#"{{"topic": "{}"}}"#, "长".repeat(40))));
        assert!(long.ends_with('…') && uni::width(&long) <= SESS_TOPIC_MAX, "{long}");
    }

    /// 说明文字按终端的宽度折行：每行放得下、内容一字不少；英文、金额不拆开，行首没有「，。）」
    #[test]
    fn prose_wraps_to_the_terminal() {
        let foot = "按 Anthropic 官方 API 的价格折算（价格表 2026 年 11 月 25 日），不是实际花费：订阅并不按此收费。";
        let cap = "本周 $48.35 · 平均每周 $98.78（7 周） · 近 12 周合计 $8,052 · 缓存命中 97.3%";
        let long = format!("还没有记录：{}。", "averyveryveryveryverylongaliaswithoutanyspaces@example.com");
        for room in [10, 20, 38, 50, 78] {
            for s in [foot, cap, long.as_str()] {
                let lines = wrap(s, room);
                assert!(lines.iter().all(|l| uni::width(l) <= room), "{room}: {lines:?}");
                assert!(lines.iter().all(|l| !l.is_empty() && !l.starts_with(' ') && !l.ends_with(' ')), "{room}: {lines:?}");
                let joined: String = lines.concat().chars().filter(|c| *c != ' ' && *c != '·').collect();
                let want: String = s.chars().filter(|c| *c != ' ' && *c != '·').collect();
                assert_eq!(joined, want, "{room}");
                if room >= 20 {
                    assert!(lines.iter().all(|l| !CLOSING.iter().any(|p| l.starts_with(p))), "{room}: {lines:?}");
                }
            }
        }
        assert_eq!(wrap(foot, 200), [foot]);
        assert_eq!(
            wrap(foot, 38),
            ["按 Anthropic 官方 API 的价格折算（价格", "表 2026 年 11 月 25 日），不是实际花", "费：订阅并不按此收费。"]
        );
        assert_eq!(wrap(cap, 50), ["本周 $48.35 · 平均每周 $98.78（7 周） ·", "近 12 周合计 $8,052 · 缓存命中 97.3%"]);
        assert!(wrap(&long, 38).iter().any(|l| l.contains("averyvery")), "比一整行还长的才按字拆");
    }

    /// 按模型的那一张下面那一句（Mac 的 CostTexts.costEstimated）：这一段里没有用量、都没算钱的不算
    #[test]
    fn estimated_models() {
        let m = |name: &str, base: Option<&str>, usd: f64, requests: i64, unpriced: i64| Model {
            name: V::from(name),
            priced_as: base.map(String::from),
            sum: Sum { usd, requests, unpriced, tok: [0; 4] },
            hit: None,
        };
        assert!(estimated(&[m("claude-opus-5-5", None, 9.0, 3, 0)]).is_empty());
        assert_eq!(
            estimated(&[m("claude-opus-5-6", Some("claude-opus-5-5"), 9.0, 3, 0), m("x", Some("y"), 0.0, 2, 2)]),
            ["检测到新模型 claude-opus-5-6：cca 的价格表中还没有它，暂按 claude-opus-5-5 的价格估算（≈）"]
        );
        assert_eq!(
            estimated(&[m("claude-opus-5-6", Some("claude-opus-5-5"), 9.0, 3, 0), m("gpt-7-sol", Some("gpt-6.2-sol"), 1.0, 1, 0)]),
            ["检测到新模型 claude-opus-5-6、gpt-7-sol：cca 的价格表中还没有，暂按同系列的价格估算（≈）"]
        );
        // Codex 的自动审查另说一句（只有它时不说「检测到新模型」）；这一段里都没算钱的不说
        let review = || m("codex-auto-review", Some("gpt-6-luna"), 2.0, 4, 0);
        assert_eq!(
            estimated(&[review()]),
            ["Codex 的自动审查（codex-auto-review）官方没有公开价格，按 gpt-6-luna 的价格估算（≈）；换一个：cca cost review"]
        );
        let both = estimated(&[m("gpt-7-sol", Some("gpt-6.2-sol"), 1.0, 1, 0), review()]);
        assert_eq!(both.len(), 2);
        assert!(both[0].starts_with("检测到新模型 gpt-7-sol：") && both[1].starts_with("Codex 的自动审查"), "{both:?}");
        assert!(estimated(&[m("codex-auto-review", Some("gpt-6-luna"), 0.0, 3, 3)]).is_empty());
    }

    /// 实际模型（cca agy cost actual）：那一句、结论的叫法、哪几天和三个 App 的 Texts.actualSummary、actualVerdict、actualDays 一字不差
    /// （macos/Tests/ContractTests/ActualModelsTests.swift、Android 的 ActualModelsTest 钉着同样的句子）；一张表：有 App 里的请求时多一列
    /// 来源，一致的不写选的模型；窄终端先去掉时间，再截短选的模型、实际模型，还放不下就不要来源
    #[test]
    fn actual_like_the_app() {
        let now = at(2026, 11, 7, 17);
        assert_eq!(actual_summary(&d(r#"{"requests": 1840, "differs": 49}"#)), "1,840 次请求，其中 49 次与选的模型不一致");
        assert_eq!(actual_summary(&d(r#"{"requests": 7, "differs": 0}"#)), "7 次请求，实际回答的都是选的模型");
        assert_eq!(["same", "variant", "other", "zz_new"].map(actual_verdict), ["一致", "变体", "不一致", "不一致"]);
        let (a, b, c) = (at(2026, 11, 5, 9), at(2026, 11, 7, 16), at(2026, 10, 11, 9));
        assert_eq!(actual_days(b, b + 3000.0, now), "11 月 7 日");
        assert_eq!(actual_days(a, at(2026, 11, 6, 16), now), "11 月 5 日–6 日");
        assert_eq!(actual_days(c, b, now), "10 月 11 日–11 月 7 日");
        assert_eq!(actual_days(at(2025, 10, 3, 9), b, now), "2025 年 10 月 3 日–11 月 7 日");
        // 无法识别账号的那一份：有 Antigravity App 里的
        let shared = d(&format!(
            r#"{{"days": 30, "requests": 1215, "differs": 3, "more": 2, "rows": [
            {{"source": "app", "asked": "Gemini Carbon (High)", "actual": "gemini-4-carbon-ultra-b", "verdict": "variant", "requests": 3, "first_epoch": {a}, "last_epoch": {b}}},
            {{"source": "app", "asked": null, "actual": "gemini-4-carbon", "verdict": "same", "requests": 1180, "first_epoch": {c}, "last_epoch": {b}}},
            {{"source": "cli", "asked": null, "actual": "gemini-4-neon", "verdict": "same", "requests": 32, "first_epoch": {b}, "last_epoch": {b}}}]}}"#
        ));
        assert_eq!(
            actual_grid(&shared, now, 118),
            [
                "结论  来源    选的模型              实际模型                  请求  时间",
                "变体  App     Gemini Carbon (High)  gemini-4-carbon-ultra-b      3  11 月 5 日–7 日",
                "一致  App                           gemini-4-carbon          1,180  10 月 11 日–11 月 7 日",
                "一致  命令行                        gemini-4-neon               32  11 月 7 日",
                "还有 2 种没有列出。",
            ]
        );
        assert_eq!(
            actual_grid(&shared, now, 60),
            [
                "结论  来源    选的模型        实际模型                  请求",
                "变体  App     Gemini Carbon…  gemini-4-carbon-ultra-b      3",
                "一致  App                     gemini-4-carbon          1,180",
                "一致  命令行                  gemini-4-neon               32",
                "还有 2 种没有列出。",
            ]
        );
        assert_eq!(
            actual_grid(&shared, now, 44)[..2],
            ["结论  来源    选的模型  实际模型        请求", "变体  App     Gemini …  gemini-4-car…      3"]
        );
        assert_eq!(
            actual_grid(&shared, now, 38),
            [
                "结论  选的模型  实际模型          请求",
                "变体  Gemini …  gemini-4-carbo…      3",
                "一致            gemini-4-carbon  1,180",
                "一致            gemini-4-neon       32",
                "还有 2 种没有列出。",
            ]
        );
        // 一个账号的：都是命令行的，没有来源那一列
        let own = d(&format!(
            r#"{{"days": 30, "requests": 49, "differs": 49, "more": 0, "rows": [
            {{"source": "cli", "asked": "Gemini Neon (High)", "actual": "gemini-4-carbon", "verdict": "other", "requests": 12, "first_epoch": {a}, "last_epoch": {a}}},
            {{"source": "cli", "asked": "Gemini Carbon (High)", "actual": "gemini-4-carbon-ultra-b", "verdict": "variant", "requests": 37, "first_epoch": {c}, "last_epoch": {b}}}]}}"#
        ));
        assert_eq!(
            actual_grid(&own, now, 118),
            [
                "结论    选的模型              实际模型                 请求  时间",
                "不一致  Gemini Neon (High)    gemini-4-carbon            12  11 月 5 日",
                "变体    Gemini Carbon (High)  gemini-4-carbon-ultra-b    37  10 月 11 日–11 月 7 日",
            ]
        );
        for room in [38, 40, 44, 60, 118] {
            for m in [&shared, &own] {
                assert!(actual_grid(m, now, room).iter().all(|l| uni::width(l) <= room), "{room}");
            }
        }
    }
}
