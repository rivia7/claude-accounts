//! 定时任务用哪个账号（docs/dev/schedule.md「怎么挑账号」）。自动挑：模板用的那种工具的官方账号里，基础套餐（Claude Pro、ChatGPT Plus、
//! Google AI Pro 这一档和更低的）、没登录的、额度不够做完一件事的不算，剩下的照这个先后：
//! 1. 本周的额度 24 小时内重置、还剩不少的：不用就作废了（和总览里「先用这个」是同一条规则：usage.rs 的 `use_first`），先重置的先用
//! 2. 订阅这一期 7 天内到期的：只有 ChatGPT 的登录里写着到哪天（codex.rs 的 `subscription_until`），Claude、Gemini 的不知道
//! 3. 本周剩得最多的；差不多多的（同一个 10% 里）先用没开着会话的
//!
//! 额度看缓存（自己查的、Team 里别的设备同步来的，和总览里的是同一份）；要用的那一个是 [`FRESH`] 以前查的、别的设备查的，就先在这台机器上
//! 重新查一次再排（[`Auto`]），最多查 [`ASKS`] 个：登录失效了、出口不通，只有查一次才知道。指定了账号的不看套餐，只看它现在能不能用。

use super::super::local;
use super::super::template::Template;
use crate::cmd::codex::subscription_until;
use crate::cmd::past::dropped;
use crate::cmd::session::limit::{self, SessionBlock};
use crate::cmd::swarm::quota::{self, used};
use crate::cmd::usage::sync::Synced;
use crate::cmd::usage::{span, usage_latest};
use crate::core::base::SELF_PATH;
use crate::core::ctx::ctx;
use crate::core::model::{acct_id, base_order};
use crate::core::tool::{Kind, Tool, Using};
use crate::dict;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::proc::{Cmd, In, Out};
use crate::py::time::{monotonic, strftime_local, time};
use crate::py::R;

/// 自动用一个账号，它的 5 小时额度、本周额度至少还要剩这么多（百分之几）
const FIVE_LEFT: i64 = 30;
const WEEK_LEFT: i64 = 20;
/// 指定的账号：剩不到这么多就是用完了
const FIXED_LEFT: i64 = 3;
/// 本周的额度这么快就重置的先用（秒）
const RESET_SOON: f64 = 24.0 * 3600.0;
/// 订阅这一期这么快就到期的先用（秒）
const ENDS_SOON: f64 = 7.0 * 86400.0;
/// 额度是这么久以前查的，用它以前重新查一次（秒）
const FRESH: f64 = 1800.0;
/// 起一次最多重新查几个账号、一共最多查多久、一个最多等多久（秒）
const ASKS: usize = 6;
const ASKS_WAIT: f64 = 180.0;
const ASK_WAIT: f64 = 60.0;
/// 不用一个账号的原因码（PROTOCOL 9.8）
const CODES: [&str; 9] = ["dropped", "api", "login", "basic", "plan", "no_usage", "quota", "limit", "exit"];

/// 一个账号：额度怎么样，能不能自动用它
#[derive(Clone, Debug, PartialEq)]
pub struct Cand {
    /// 账号表的键、编号（`acct_id`）、给人看的名字
    pub key: String,
    pub id: String,
    pub name: String,
    pub api: bool,
    pub plan: String,
    /// 5 小时、本周的额度还剩百分之几（没有这个窗口、没查过是 None）
    pub five: Option<i64>,
    pub week: Option<i64>,
    /// 本周的额度什么时候重置
    pub resets: Option<f64>,
    /// 订阅这一期到什么时候
    pub ends: Option<f64>,
    /// 额度是多久以前查的（秒；没查过是 None）；是别的设备查的
    pub asked: Option<f64>,
    pub far: bool,
    /// 这个账号开着几个远程会话
    pub live: usize,
    /// 不自动用它的原因（原因码、一句话）；能用是 None
    pub no: Option<(&'static str, String)>,
    /// 为什么排在这里（能用的才有）
    pub why: String,
}

/// 账号的一行里跟哪几个窗口有关：5 小时、本周各取剩得最少的那个（和本周那个什么时候重置）
#[derive(Default)]
struct Left {
    five: Option<i64>,
    week: Option<i64>,
    resets: Option<f64>,
}

impl Left {
    fn five(&mut self, left: i64) {
        self.five = Some(self.five.map_or(left, |x| x.min(left)));
    }

    fn week(&mut self, left: i64, at: Option<f64>) {
        if self.week.is_none_or(|x| left < x) {
            (self.week, self.resets) = (Some(left), at);
        }
    }
}

fn left(d: &Dict) -> Option<i64> {
    used(d).map(|u| 100 - u)
}

/// 重置的时间：过了的是下一周的了，不算
fn resets(d: &Dict, now: f64) -> Option<f64> {
    d.get("resets_epoch").and_then(|v| v.as_num()).filter(|t| *t > now)
}

/// 用这个模型（空的是照工具自己的默认）时还剩多少：Claude 有的模型另有自己的本周额度；Antigravity 一组模型一份额度
fn left_for(tool: &Tool, usage: &Dict, model: &str, now: f64) -> Left {
    let (mut l, model) = (Left::default(), model.to_lowercase());
    if let Some(d) = usage.dict("five_hour") {
        left(&d).into_iter().for_each(|x| l.five(x));
    }
    if let Some(d) = usage.dict("seven_day") {
        left(&d).into_iter().for_each(|x| l.week(x, resets(&d, now)));
    }
    let dicts = |k: &str| usage.list(k).map(|x| x.items()).unwrap_or_default().into_iter().filter_map(|v| v.as_dict());
    if !model.is_empty() {
        for d in dicts("model_scoped") {
            let name = d.str("name").map(|n| n.to_lowercase()).unwrap_or_default();
            if !name.is_empty() && name.split_whitespace().all(|w| model.contains(w)) {
                left(&d).into_iter().for_each(|x| l.week(x, resets(&d, now)));
            }
        }
    }
    if tool.kind == Kind::Agy {
        let family = ["claude", "gpt"].into_iter().find(|f| model.contains(f)).unwrap_or("gemini");
        let named = |g: &Dict| g.str("name").is_some_and(|n| n.to_lowercase().contains(family));
        let any = dicts("quota_groups").any(|g| named(&g));
        for g in dicts("quota_groups").filter(|g| !any || named(g)) {
            for b in g.list("buckets").map(|x| x.items()).unwrap_or_default().into_iter().filter_map(|v| v.as_dict()) {
                let Some(x) = left(&b).filter(|_| !b.truthy("disabled")) else { continue };
                match b.str("slot").as_deref() {
                    Some("five_hour") => l.five(x),
                    Some("seven_day") => l.week(x, resets(&b, now)),
                    _ => {}
                }
            }
        }
    }
    l
}

/// 一个账号的一行（`quota::row` 的样子）→ 能不能自动用它。tier 是套餐的档位，room 是这台机器上还能不能再开一个它的会话
struct Facts<'a> {
    key: &'a str,
    row: &'a Dict,
    tier: &'a str,
    ends: Option<f64>,
    live: usize,
    dropped: bool,
    room: Option<String>,
}

fn judge(tool: &Tool, f: &Facts, model: &str, now: f64) -> Cand {
    let usage = f.row.dict("usage").unwrap_or_default();
    let l = left_for(tool, &usage, model, now);
    let mut c = Cand {
        key: f.key.to_string(),
        id: acct_id(f.key, tool),
        name: quota::shown(f.key),
        api: f.row.truthy("api"),
        plan: f.row.str("plan").map(|p| p.to_string()).unwrap_or_default(),
        five: l.five,
        week: l.week,
        resets: l.resets,
        ends: f.ends.filter(|t| *t > now),
        asked: usage.get("age_seconds").and_then(|a| a.as_num()),
        far: usage.truthy("by"),
        live: f.live,
        no: None,
        why: String::new(),
    };
    let no = |code: &'static str, text: String| Some((code, text));
    c.no = match f.row.str("login").as_deref() {
        _ if f.dropped => no("dropped", "Team 不再分配这个账号了".into()),
        _ if c.api => no("api", "第三方 API 账号：要指定它才用".into()),
        Some("email_mismatch") => no("login", "登录的不是这个邮箱".into()),
        Some("logged_in") => match f.tier {
            "advanced" | "premium" => None,
            "" => no("plan", "认不出是什么套餐".into()),
            _ => no("basic", format!("基础套餐（{}）", c.plan)),
        },
        _ => no("login", "没登录".into()),
    };
    if c.no.is_none() {
        c.no = match (c.five, c.week) {
            (None, None) => no("no_usage", "还没查到它的额度".into()),
            (_, Some(w)) if w < WEEK_LEFT => no("quota", format!("本周的额度只剩 {w}%")),
            (Some(x), _) if x < FIVE_LEFT => no("quota", format!("5 小时的额度只剩 {x}%")),
            _ => f.room.clone().map(|t| ("limit", t)),
        };
    }
    if c.no.is_none() {
        c.why = why(&c, now);
    }
    c
}

/// 排在哪一档：0 本周的额度快作废了，1 订阅这一期快到期了，2 别的
fn class(c: &Cand, now: f64) -> usize {
    if c.week.is_some() && c.resets.is_some_and(|t| t - now <= RESET_SOON) {
        0
    } else if c.ends.is_some_and(|t| t - now <= ENDS_SOON) {
        1
    } else {
        2
    }
}

fn why(c: &Cand, now: f64) -> String {
    let week = c.week.map(|w| format!("本周还剩 {w}%"));
    match (class(c, now), c.resets, c.ends) {
        (0, Some(t), _) => {
            format!("本周的额度 {}后重置，还剩 {}%", span(t - now).unwrap_or_default(), c.week.unwrap_or(0))
        }
        (1, _, Some(t)) => {
            let day = strftime_local("%m-%d", t);
            format!("订阅这一期 {day} 到期{}", week.map(|w| format!("，{w}")).unwrap_or_default())
        }
        _ => week.or_else(|| c.five.map(|x| format!("5 小时的额度还剩 {x}%"))).unwrap_or_default(),
    }
}

/// 能用的排好先后放在前面，用不了的照原来的先后跟在后面
pub fn rank(all: Vec<Cand>, now: f64) -> Vec<Cand> {
    let (mut ok, no): (Vec<Cand>, Vec<Cand>) = all.into_iter().partition(|c| c.no.is_none());
    let left = |c: &Cand| c.week.or(c.five).unwrap_or(0);
    // 稳定的排序：一样的照账号表的先后
    ok.sort_by(|a, b| {
        let by = |c: &Cand| match class(c, now) {
            0 => c.resets.unwrap_or(f64::INFINITY),
            1 => c.ends.unwrap_or(f64::INFINITY),
            _ => 0.0,
        };
        class(a, now)
            .cmp(&class(b, now))
            .then(by(a).total_cmp(&by(b)))
            .then((left(b) / 10).cmp(&(left(a) / 10)))
            .then(a.live.cmp(&b.live))
            .then(left(b).cmp(&left(a)))
            .then(b.five.unwrap_or(100).cmp(&a.five.unwrap_or(100)))
    });
    ok.extend(no);
    ok
}

/// 会话限制：这个账号再开一个会话是不是要等（开着的到上限了、刚开过好几个）
fn room(tool: &Tool, key: &str) -> Option<String> {
    match limit::precheck_block(tool, key) {
        Err((SessionBlock::AccountFull { .. }, _)) => Some("开着的会话已经到上限".into()),
        // 只差几秒的不算：起的时候会等
        _ => None,
    }
}

/// 这种工具的全部账号，照排好的先后（用不了的在后面）。model 是模板设的模型
pub fn all(tool: &'static Tool, model: &str) -> R<Vec<Cand>> {
    let now = time();
    let _u = Using::tool(tool);
    let (cfg, table, _) = ctx()?;
    let (gone, synced, sessions) = (dropped(&cfg), Synced::load(), local::sessions(false));
    let mut out = Vec::new();
    for key in base_order(&cfg, &table, tool) {
        let row = quota::row(tool, &key, &synced)?;
        let sub = usage_latest(&key, true, &synced)?.and_then(|x| x.rl.get("plan")).filter(|p| p.truthy()).unwrap_or(V::None);
        let official = row.str("login").as_deref() == Some("logged_in");
        let facts = Facts {
            key: &key,
            row: &row,
            tier: if official { tool.plan_tier(&key, &sub)? } else { "" },
            ends: if official && tool.kind == Kind::Codex { subscription_until(&key) } else { None },
            live: sessions.iter().filter(|s| s.meta.tool == tool.name && s.meta.key == *key).count(),
            dropped: gone.contains(&(tool.name, acct_id(&key, tool))),
            room: if official { room(tool, &key) } else { None },
        };
        out.push(judge(tool, &facts, model, now));
    }
    Ok(rank(out, now))
}

/// 重新查一次额度，顺便看出来的
#[derive(Clone, Debug, PartialEq)]
enum Found {
    /// 没什么不对（没查成、看不出为什么的也算：照缓存里的）
    Fine,
    /// 查不到它的额度，说不清是登录失效了还是一时没查到（Claude Code 只说没有：PROTOCOL 3.1 的 `nolimits`）：别的都用不了再用它
    Doubt,
    /// 现在用不了（原因码、一句话）
    Bad(&'static str, &'static str),
}

/// `cca usage --json` 说的原因码（PROTOCOL 3.1）
fn found(code: &str) -> Found {
    match code {
        "auth" => Found::Bad("login", "登录失效了，要重新登录"),
        "login" => Found::Bad("login", "没登录"),
        "mismatch" => Found::Bad("login", "登录的不是这个邮箱"),
        "route" | "port" | "trace" | "region" => Found::Bad("exit", "出口现在用不了"),
        "nolimits" => Found::Doubt,
        _ => Found::Fine,
    }
}

/// 重新查一个账号的额度（和 App 里点「刷新用量」是同一条命令）：查到的在缓存里，返回它能不能用
fn refresh(tool: &Tool, key: &str) -> Found {
    let mut argv: Vec<&str> = vec![&SELF_PATH];
    if tool.name != "claude" {
        argv.push(tool.name);
    }
    argv.extend(["usage", key, "--json"]);
    let r = Cmd::new(&argv).stdin(In::Null).stdout(Out::Capture).stderr(Out::Null).timeout(ASK_WAIT).run();
    let said = r.ok().and_then(|r| json::loads(&r.out()).ok()).and_then(|d| d.as_dict());
    let row = said.and_then(|d| d.list("accounts")).and_then(|l| l.items().first().and_then(|a| a.as_dict()));
    found(&row.and_then(|a| a.str("error_code")).unwrap_or_default())
}

/// 要用它以前该不该重新查一次：很久以前查的；别的设备查的（数字对，这台机器上的登录还在不在看不出来）
fn stale(c: &Cand) -> bool {
    c.far || c.asked.is_none_or(|a| a > FRESH)
}

/// 自动挑：一次给一个（[`Auto::next`]），没起来的再要下一个。查过哪些、查出来怎么样、给过哪些都记着
pub struct Auto<'a> {
    tool: &'static Tool,
    model: &'a str,
    /// 这个任务前几次试过、没起来的账号（`acct_id`，早的在前）：没试过的先用
    late: &'a [String],
    asked: Vec<(String, Found)>,
    given: Vec<String>,
    /// 还能花多久重新查额度（秒）
    left: f64,
}

impl<'a> Auto<'a> {
    pub fn new(t: &'a Template, late: &'a [String]) -> Auto<'a> {
        let model = t.model.as_deref().unwrap_or("");
        Auto { tool: t.tool(), model, late, asked: Vec::new(), given: Vec::new(), left: ASKS_WAIT }
    }

    /// 全部账号，照现在知道的排好（给过的不算）
    pub fn all(&self) -> R<Vec<Cand>> {
        Ok(self.order(all(self.tool, self.model)?))
    }

    fn order(&self, mut v: Vec<Cand>) -> Vec<Cand> {
        v.retain(|c| !self.given.contains(&c.key));
        let of = |key: &str| self.asked.iter().find(|(k, _)| k == key).map(|(_, f)| f);
        for c in &mut v {
            if let Some(Found::Bad(code, text)) = of(&c.key) {
                c.no = Some((code, text.to_string()));
            }
        }
        // 稳定的排序：一样的还照 [`rank`] 的先后
        v.sort_by_key(|c| match self.late.iter().position(|id| *id == c.id) {
            _ if c.no.is_some() => (3, 0),
            _ if of(&c.key) == Some(&Found::Doubt) => (2, 0),
            Some(i) => (1, i),
            None => (0, 0),
        });
        v
    }

    /// 下一个：能用的里头排在最前的，额度、登录都是刚在这台机器上看过的。没有了是 None
    pub fn next(&mut self) -> R<Option<Cand>> {
        loop {
            let v = self.all()?;
            let new = |c: &&Cand| !self.asked.iter().any(|(k, _)| *k == c.key);
            // 没有能用的时，查的是没查过额度的、说额度不够却是旧的（可能已经重置了）
            let want = match v.first().filter(|c| c.no.is_none()) {
                Some(c) => Some(c).filter(|c| stale(c) && new(c)),
                None => {
                    let short = |c: &&Cand| c.no.as_ref().is_some_and(|(code, _)| ["no_usage", "quota"].contains(code));
                    v.iter().filter(short).filter(|c| c.asked.is_none_or(|a| a > FRESH)).find(new)
                }
            };
            match want.map(|c| c.key.clone()) {
                Some(key) if self.asked.len() < ASKS && self.left > 0.0 => {
                    let from = monotonic();
                    let f = refresh(self.tool, &key);
                    self.left -= monotonic() - from;
                    self.asked.push((key, f));
                }
                _ => {
                    let first = v.into_iter().next().filter(|c| c.no.is_none());
                    self.given.extend(first.iter().map(|c| c.key.clone()));
                    return Ok(first);
                }
            }
        }
    }
}

/// 自动挑现在会用哪个、别的为什么不用：排好的全部账号，头一个是刚看过的（`cca schedule pick`）
pub fn auto(t: &Template) -> R<Vec<Cand>> {
    let mut a = Auto::new(t, &[]);
    let first = a.next()?;
    Ok(first.into_iter().chain(a.all()?).collect())
}

/// 指定的账号（id 是 `acct_id`）：不看套餐，只看现在能不能用；没有这个账号了是 None
pub fn fixed(t: &Template, id: &str) -> R<Option<Cand>> {
    let (tool, model) = (t.tool(), t.model.as_deref().unwrap_or(""));
    let find = || -> R<Option<Cand>> { Ok(all(tool, model)?.into_iter().find(|c| c.id == id)) };
    let Some(mut c) = find()? else { return Ok(None) };
    if !c.api && stale(&c) && !matches!(c.no, Some(("login" | "dropped", _))) {
        let f = refresh(tool, &c.key);
        c = find()?.unwrap_or(c);
        if let Found::Bad(code, text) = f {
            c.no = Some((code, text.into()));
        }
    }
    let out = [("5 小时", c.five), ("本周", c.week)].into_iter().find(|(_, x)| x.is_some_and(|x| x < FIXED_LEFT));
    c.no = match c.no.take() {
        Some((code @ ("login" | "dropped" | "limit" | "exit"), text)) => Some((code, text)),
        _ => out.map(|(n, _)| ("quota", format!("{n}的额度用完了"))),
    };
    c.why = "指定的账号".into();
    Ok(Some(c))
}

/// 自动挑一个都没有：为什么（最值得说的那个原因）
#[derive(Debug, PartialEq)]
pub struct Nobody {
    pub code: &'static str,
    pub text: String,
    /// 话里说的是哪个账号（账号表的键；没说是空的）
    pub who: String,
}

/// 自动挑一个都没有，为什么。账号只说 see 的那几个（手机看不到的不说：phone.rs）
pub fn nobody(all: &[Cand], see: impl Fn(&Cand) -> bool) -> Nobody {
    let of = |code: &str| all.iter().filter(|c| c.no.as_ref().is_some_and(|(x, _)| *x == code)).collect::<Vec<_>>();
    let (quota, limit, unknown) = (of("quota"), of("limit"), of("no_usage"));
    if !quota.is_empty() {
        let more = if quota.len() > 1 { format!("等 {} 个账号", quota.len()) } else { String::new() };
        let first = quota.iter().find(|c| see(c));
        let said = first.map(|c| {
            let text = c.no.as_ref().map(|(_, t)| t.as_str()).unwrap_or_default();
            format!("（「{}」{more}：{text}）", c.name)
        });
        let who = first.map(|c| c.key.clone()).unwrap_or_default();
        return Nobody { code: "quota", text: format!("额度都不够了{}", said.unwrap_or_default()), who };
    }
    let (code, text) = if all.is_empty() {
        ("no_account", "还没有这种工具的账号")
    } else if !limit.is_empty() {
        ("limit", "能用的账号开着的会话都到上限了")
    } else if !of("exit").is_empty() {
        ("exit", "账号的出口现在都用不了")
    } else if !unknown.is_empty() {
        ("no_usage", "没查到账号的额度")
    } else if !of("plan").is_empty() {
        ("no_account", "认不出账号是什么套餐：先用它开一次会话，或者指定一个账号")
    } else if !of("basic").is_empty() {
        ("no_account", "只有基础套餐的账号：自动挑不用它们，要用就指定一个")
    } else {
        ("no_account", "没有能用的账号（要登录着的官方账号）")
    };
    Nobody { code, text: text.into(), who: String::new() }
}

impl Cand {
    /// 给界面和 `cca schedule pick --json` 的（PROTOCOL 9.8）
    pub fn doc(&self) -> Dict {
        let (code, text) = self.no.clone().unwrap_or(("", String::new()));
        dict! {
            "account" => self.name.as_str(), "key" => self.key.as_str(), "id" => self.id.as_str(), "plan" => self.plan.as_str(),
            "usable" => self.no.is_none(), "code" => code, "why" => if code.is_empty() { self.why.as_str() } else { text.as_str() },
            "five_hour_left" => self.five, "weekly_left" => self.week, "weekly_resets_epoch" => self.resets,
            "subscription_ends_epoch" => self.ends, "age_seconds" => self.asked.map(|a| a as i64), "sessions" => self.live as i64
        }
    }

    /// 上面那一份读回来：手机上看用哪个账号的，照 `cca schedule pick --json` 说的答（phone.rs），它刚查出来的（登录失效了、出口用不了）只有它知道。
    /// 排先后才用的几项（`far`、`api`）不在里面
    pub fn read(d: &Dict) -> Option<Cand> {
        let text = |k: &str| d.str(k).map(|s| s.to_string());
        let num = |k: &str| d.get(k).and_then(|v| v.as_num()).filter(|x| x.is_finite());
        let (code, said) = (text("code")?, text("why")?);
        let no = if d.truthy("usable") { None } else { Some((*CODES.iter().find(|c| **c == code)?, said.clone())) };
        Some(Cand {
            key: text("key")?,
            id: text("id")?,
            name: text("account")?,
            api: code == "api",
            plan: text("plan").unwrap_or_default(),
            five: num("five_hour_left").map(|x| x as i64),
            week: num("weekly_left").map(|x| x as i64),
            resets: num("weekly_resets_epoch"),
            ends: num("subscription_ends_epoch"),
            asked: num("age_seconds"),
            far: false,
            live: num("sessions").map_or(0, |x| x as usize),
            why: if no.is_none() { said } else { String::new() },
            no,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::core::tool::tools;

    const NOW: f64 = 1_800_000_000.0;

    fn d(s: &str) -> Dict {
        json::loads(s).unwrap().as_dict().unwrap()
    }

    fn tool(name: &str) -> &'static Tool {
        tools().iter().find(|t| t.name == name).unwrap()
    }

    fn claude(five: f64, week: f64, resets_in: f64) -> Dict {
        d(&format!(
            r#"{{"login":"logged_in","api":false,"plan":"Max 20x","usage":{{"age_seconds":60,
                "five_hour":{{"utilization":{five},"reset":false}},
                "seven_day":{{"utilization":{week},"reset":false,"resets_epoch":{}}}}}}}"#,
            NOW + resets_in
        ))
    }

    fn cand(key: &str, row: &Dict, tier: &str, live: usize) -> Cand {
        let f = Facts { key, row, tier, ends: None, live, dropped: false, room: None };
        judge(tool("claude"), &f, "", NOW)
    }

    fn code(c: &Cand) -> &'static str {
        c.no.as_ref().map_or("", |(x, _)| *x)
    }

    #[test]
    fn who_can_be_picked() {
        let row = claude(10.0, 40.0, 3.0 * 86400.0);
        assert_eq!(code(&cand("a@example.com", &row, "premium", 0)), "");
        assert_eq!(code(&cand("a@example.com", &row, "advanced", 0)), "");
        assert_eq!(code(&cand("a@example.com", &row, "standard", 0)), "basic");
        assert_eq!(code(&cand("a@example.com", &row, "entry", 0)), "basic");
        assert_eq!(code(&cand("a@example.com", &row, "", 0)), "plan");
        assert_eq!(code(&cand("a@example.com", &claude(71.0, 40.0, 1.0), "premium", 0)), "quota");
        assert_eq!(code(&cand("a@example.com", &claude(70.0, 80.0, 1.0), "premium", 0)), "");
        assert_eq!(code(&cand("a@example.com", &claude(0.0, 81.0, 1.0), "premium", 0)), "quota");
        assert_eq!(code(&cand("a@example.com", &d(r#"{"login":"logged_out"}"#), "", 0)), "login");
        assert_eq!(code(&cand("a@example.com", &d(r#"{"login":"api","api":true}"#), "", 0)), "api");
        assert_eq!(code(&cand("a@example.com", &d(r#"{"login":"logged_in","plan":"Max 5x"}"#), "advanced", 0)), "no_usage");
        let f = Facts { key: "a", row: &row, tier: "premium", ends: None, live: 0, dropped: true, room: None };
        assert_eq!(code(&judge(tool("claude"), &f, "", NOW)), "dropped");
        let f = Facts { dropped: false, room: Some("开着的会话已经到上限".into()), ..f };
        assert_eq!(code(&judge(tool("claude"), &f, "", NOW)), "limit");
    }

    #[test]
    fn the_order() {
        let c = |key: &str, week: f64, resets: f64, live| cand(key, &claude(0.0, week, resets), "premium", live);
        let day = 86400.0;
        let mut ends = c("ends", 60.0, 5.0 * day, 0);
        ends.ends = Some(NOW + 3.0 * day);
        let v = vec![
            c("basic", 0.0, day * 5.0, 0),
            c("most", 12.0, day * 5.0, 0),
            c("busy", 11.0, day * 5.0, 2),
            c("later", 50.0, day * 0.9, 0),
            c("sooner", 75.0, day * 0.2, 0),
            ends,
            c("out", 95.0, day * 0.1, 0),
        ];
        let mut v = rank(v, NOW);
        v.iter_mut().for_each(|x| x.why = why(x, NOW));
        let keys: Vec<&str> = v.iter().map(|x| x.key.as_str()).collect();
        // 快重置的先（先重置的在前），再是订阅快到期的，再是剩得多的（同一档里没开着会话的先），用不了的最后
        assert_eq!(keys, ["sooner", "later", "ends", "basic", "most", "busy", "out"]);
        assert!(v[0].why.starts_with("本周的额度") && v[0].why.ends_with("后重置，还剩 25%"), "{}", v[0].why);
        assert!(v[2].why.contains("到期，本周还剩 40%"), "{}", v[2].why);
        assert_eq!(v[3].why, "本周还剩 100%");
    }

    /// 写给手机那条路读的：读回来还是那几个（排先后才用的不在里面）；不认识的原因码、缺了东西的不算
    #[test]
    fn the_printed_ones_read_back() {
        let mut ends = cand("ends(a@example.com)", &claude(10.0, 40.0, 3.0 * 86400.0), "premium", 2);
        (ends.ends, ends.why) = (Some(NOW + 86400.0), "本周还剩 60%".into());
        let out = cand("b@example.com", &claude(10.0, 95.0, 1.0), "premium", 0);
        let api = cand("c@example.com", &d(r#"{"login":"api","api":true}"#), "", 0);
        let gone = Cand { no: Some(("login", "登录失效了，要重新登录".into())), ..ends.clone() };
        for c in [ends, out, api, gone] {
            let back = Cand::read(&d(&json::dumps(&V::Dict(c.doc()), json::LINE))).unwrap();
            let why = if c.no.is_none() { c.why.clone() } else { String::new() };
            assert_eq!(back, Cand { why, far: false, ..c });
        }
        let row = |more: &str| {
            let head = r#""account":"a","key":"a","id":"a""#;
            Cand::read(&d(&format!("{{{head},{more}}}"))).map(|c| c.no)
        };
        assert_eq!(row(r#""usable":true,"code":"","why":"x""#), Some(None));
        assert_eq!(row(r#""usable":false,"code":"exit","why":"x""#), Some(Some(("exit", "x".into()))));
        assert_eq!((row(r#""usable":false,"code":"what","why":"x""#), row(r#""usable":true"#)), (None, None));
    }

    #[test]
    fn what_asking_again_says() {
        assert_eq!(["", "timeout", "error", "noclient"].map(found), [Found::Fine, Found::Fine, Found::Fine, Found::Fine]);
        assert_eq!(found("nolimits"), Found::Doubt);
        let code = |x: &str| match found(x) {
            Found::Bad(code, _) => code,
            _ => "",
        };
        assert_eq!(["auth", "login", "mismatch"].map(code), ["login"; 3]);
        assert_eq!(["route", "port", "trace", "region"].map(code), ["exit"; 4]);
        // 刚查过的不再查；别的设备刚查过的要：它说不了这台机器上的登录还在不在
        let mut row = claude(10.0, 40.0, 86400.0 * 3.0);
        assert!(!stale(&cand("a", &row, "premium", 0)));
        row.dict("usage").unwrap().set("by", "mini");
        assert!(stale(&cand("a", &row, "premium", 0)));
        row = claude(10.0, 40.0, 86400.0 * 3.0);
        row.dict("usage").unwrap().set("age_seconds", 1801);
        assert!(stale(&cand("a", &row, "premium", 0)));
    }

    #[test]
    fn who_is_next() {
        let day = 86400.0;
        let all = || {
            rank(
                (0..6)
                    .map(|i| cand(&format!("{i}@example.com"), &claude(0.0, 10.0 * f64::from(i), day * 5.0), "premium", 0))
                    .collect(),
                NOW,
            )
        };
        let id = |i: usize| all()[i].id.clone();
        let late = [id(1), id(0)];
        let mut a = Auto { tool: tool("claude"), model: "", late: &late, asked: Vec::new(), given: Vec::new(), left: 1.0 };
        let keys = |a: &Auto| a.order(all()).iter().map(|c| c.key[..1].to_string()).collect::<String>();
        // 前几次没起来的排到后面，早的在前
        assert_eq!(keys(&a), "234510");
        // 说不清的再往后；用不了的最后，带着原因；给过的不再给
        let key = |i: usize| format!("{i}@example.com");
        a.asked = vec![(key(2), Found::Doubt), (key(3), found("auth")), (key(4), Found::Fine)];
        assert_eq!(keys(&a), "451023");
        a.given = vec![key(4), key(1)];
        assert_eq!(keys(&a), "5023");
        assert_eq!(a.order(all())[3].no.as_ref().unwrap().1, "登录失效了，要重新登录");
    }

    #[test]
    fn a_window_that_already_reset() {
        // 缓存里的窗口过了重置的时间：用量当 0，什么时候再重置不知道
        let row = d(&format!(
            r#"{{"login":"logged_in","plan":"Max 20x","usage":{{"age_seconds":90000,"five_hour":null,
                "seven_day":{{"utilization":97,"reset":true,"resets_epoch":{}}}}}}}"#,
            NOW - 60.0
        ));
        let c = cand("a", &row, "premium", 0);
        assert_eq!((c.week, c.resets, code(&c)), (Some(100), None, ""));
    }

    #[test]
    fn the_models_own_limit() {
        let u = d(
            r#"{"seven_day":{"utilization":20},"model_scoped":[{"name":"Fable","utilization":90},{"name":"Sonnet","utilization":5}]}"#,
        );
        let week = |m: &str| left_for(tool("claude"), &u, m, NOW).week;
        assert_eq!(week(""), Some(80));
        assert_eq!(week("claude-fable-5-2"), Some(10));
        assert_eq!(week("sonnet"), Some(80));
        assert_eq!(week("opus"), Some(80));
    }

    #[test]
    fn antigravity_groups() {
        let u = d(r#"{"quota_groups":[
            {"name":"Gemini models","buckets":[{"slot":"five_hour","utilization":10},{"slot":"seven_day","utilization":30,"resets_epoch":1800003600}]},
            {"name":"Claude and GPT models","buckets":[{"slot":"five_hour","utilization":0},{"slot":"seven_day","utilization":88},
             {"slot":"seven_day","utilization":100,"disabled":true}]}]}"#);
        let l = |m: &str| {
            let l = left_for(tool("agy"), &u, m, NOW);
            (l.five, l.week, l.resets)
        };
        assert_eq!(l(""), (Some(90), Some(70), Some(1_800_003_600.0)));
        assert_eq!(l("gemini-4-pro"), l(""));
        assert_eq!(l("claude-opus-5-6"), (Some(100), Some(12), None));
        assert_eq!(l("gpt-oss"), l("claude"));
    }

    #[test]
    fn why_nobody() {
        let row = claude(0.0, 95.0, 1.0);
        let why = |all: &[Cand], see: &str| {
            let n = nobody(all, |c| see.is_empty() || c.name == see);
            (n.code, n.text, n.who)
        };
        assert_eq!(why(&[], "").0, "no_account");
        let out = cand("work(a@example.com)", &row, "premium", 0);
        let said = ("quota", "额度都不够了（「work」：本周的额度只剩 5%）".to_string(), "work(a@example.com)".to_string());
        assert_eq!(why(std::slice::from_ref(&out), ""), said);
        // 看不到的账号不说
        assert_eq!(why(std::slice::from_ref(&out), "home"), ("quota", "额度都不够了".into(), String::new()));
        let basic = cand("b@example.com", &row, "standard", 0);
        assert_eq!(why(&[basic.clone(), out.clone(), out], "").1, "额度都不够了（「work」等 2 个账号：本周的额度只剩 5%）");
        let mut off = cand("c@example.com", &claude(0.0, 0.0, 1.0), "premium", 0);
        off.no = Some(("exit", "出口现在用不了".into()));
        assert_eq!(why(&[basic.clone(), off], "").0, "exit", "过一会儿可能就通了：再试");
        assert!(why(std::slice::from_ref(&basic), "").1.starts_with("只有基础套餐"));
        let mut unknown = cand("d@example.com", &row, "", 0);
        unknown.no = Some(("plan", "认不出是什么套餐".into()));
        let (code, text, _) = why(&[basic, unknown], "");
        assert_eq!(code, "no_account", "等也等不来：不再试");
        assert!(text.starts_with("认不出账号是什么套餐") && text.contains("先用它开一次会话"), "{text}");
    }
}
