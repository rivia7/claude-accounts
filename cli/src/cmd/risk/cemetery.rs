//! Claude 墓碑（`_gui state` 顶层的 `cemetery`、`cca risk cemetery [--json]`；手机上的那一份由 remote/status.rs 照它放）：Claude 账号
//! 一般能用多久——哪些被封了、被封前用了多久、花了多少。只算 Claude 的官方账号，第三方 API 账号、ChatGPT、Gemini 的不算。
//!
//! 一个账号只归一类：
//! - 已封号：有封号记录（`cca risk banned`、界面上的「标记为已封号…」）的，不管还在不在账号表里；
//! - 在用：在账号表里、没有封号记录的；
//! - 已移出或删除：cca 管过、不在账号表里了、没有封号记录的（Team 不再分配、自己删掉的）。不当成封号：不知道它们后来怎么样了，其中被封了的
//!   可以补标记（`cca risk banned <邮箱>`、界面上的「标记为已封号…」：store.rs 的 mark_left_banned，只算进这里的统计）。
//!
//! 用了多久：从第一次用它（有请求，没有用量记录时看开过的会话）算起；在用的算到现在，移出、删除的算到最后一次用它，封了的算到标记以前最后
//! 一次还能用的时候（什么时候封的没有准信，标记往往晚几天）。没有使用记录的说不出用了多久（null），不拿 0 充数，也不进统计。
//! 存活率用乘积极限法（Kaplan–Meier）估：在用的、移出删除的只算已经用过的那些天（右删失）。
//!
//! 只读（`CCA_RO=1` 下也跑）：不写文件，不碰项目目录。App 每次刷新都要算一遍，别在这里读大文件：用量借 [`CostView`] 已经读好的那一份，
//! 不在账号表里的账号的套餐只从 `.claude.json` 里挑出 oauthAccount 那一段看（[`oauth_peek`]）。

use super::digest::{account_digest, local_salt};
use super::store::{all_archived_tombstones, is_late, load_local, marked_by, own_tomb_ids, TOMBSTONE_TTL};
use crate::cmd::cost::fmt::{grouped, money};
use crate::cmd::cost::{CostView, Spent, SESSIONS_FILE};
use crate::cmd::fail_event;
use crate::cmd::hub::hubs;
use crate::cmd::usage::{claude_plan_tier, plan_label, span, usage_cached};
use crate::core::ctx::ctx;
use crate::core::model::{acct_id, ident, is_api, name_of, node_of, parse_key};
use crate::core::policy::policy_sources;
use crate::core::team::teams;
use crate::core::tool::{claude, t, Kind, Tool, Using};
use crate::dict;
use crate::out;
use crate::py::fs::read_text;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::time::{strftime_local, time};
use crate::py::{die, R};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};

const DAY: i64 = 86400;
/// 新账号最容易被封的那一段：48 小时内被封的单独数
const EARLY: i64 = 2 * DAY;

/// 「账号用了多久」分的几段：(编号, 说法, 从多久起, 不到多久)
const SPANS: [(&str, &str, i64, i64); 5] = [
    ("under_48h", "48 小时内", 0, EARLY),
    ("d2_7", "2～7 天", EARLY, 7 * DAY),
    ("d7_14", "7～14 天", 7 * DAY, 14 * DAY),
    ("d14_30", "14～30 天", 14 * DAY, 30 * DAY),
    ("over_30d", "30 天以上", 30 * DAY, i64::MAX),
];

/// 一个账号的使用记录：一共花了多少、第一次和最后一次用它
#[derive(Default)]
struct Used {
    micro: i128,
    requests: i128,
    first: Option<f64>,
    last: Option<f64>,
}

impl Used {
    /// 各台设备上的请求（折合金额统计的）；没有的（没开折合金额、还没统计过）看这台设备上开过的会话
    fn of(cv: &CostView, tool: &Tool, email: &str, aid: &str, now: f64) -> Used {
        let Spent { usd_micro: micro, requests, hours } = cv.spent(tool, email);
        let (mut first, mut last) = (hours.map(|(h, _)| h as f64), hours.map(|(_, h)| ((h + 3600) as f64).min(now)));
        if hours.is_none() || !cv.on {
            if let Some((a, b)) = session_ends(&path::join_all(&[&tool.sroot, "accounts", aid, SESSIONS_FILE])) {
                first = Some(first.map_or(a, |f| f.min(a)));
                last = Some(last.map_or(b, |l| l.max(b)));
            }
        }
        Used { micro, requests, first, last }
    }
}

/// 封号记录里另记的几样（store.rs 的 PAST_KEYS；`cca risk banned` 标记的时候算好）：账号删掉、用量记录过期（折合金额只留 14 周）以后，
/// 还说得出它用了多久、花了多少、是什么套餐。给它的那个 Team 的别的设备也收得到（sync.rs）：从来没有这个账号的设备也说得出。
/// 已经不在账号表里的（[`Left`]），key 写它的邮箱就行：账号目录只看邮箱
pub fn past_of(c: &Dict, tool: &Tool, key: &str, now: f64) -> R<Dict> {
    let _using = Using::tool(tool);
    let kinds: Vec<_> = hubs()?.iter().map(|h| h.kind).collect();
    let used = Used::of(&CostView::new(c, now, &kinds), tool, &parse_key(key).1.to_lowercase(), &acct_id(key, tool), now);
    // 查得到用量也是还能用：最近一次查到的时间
    let cached = usage_cached(key).unwrap_or(None).map(|u| u.at).filter(|at| *at <= now);
    let last = [used.last, cached].into_iter().flatten().reduce(f64::max);
    let (plan, tier) = plan_of(tool, key);
    let out = Dict::new();
    if let Some(at) = used.first {
        out.set("born_at", at.floor() as i64);
    }
    if let Some(at) = last {
        out.set("last_at", at.floor() as i64);
    }
    if used.requests > 0 {
        out.set("usd_micro", i64::try_from(used.micro).unwrap_or(i64::MAX));
        out.set("requests", i64::try_from(used.requests).unwrap_or(i64::MAX));
    }
    if !plan.is_empty() {
        out.set("plan", plan);
        out.set("plan_tier", tier);
    }
    Ok(out)
}

/// 一条封号记录：在这台设备上标记的（own），或者别的设备标记、经 Team 传来的
struct Stone {
    tb: Dict,
    own: bool,
    at: f64,
}

/// 封号记录和认账号要的盐。一个账号可以有几条（几台设备、几个 Team 各一条）：认出来以后都算它的，剩下的是不认识的账号的
struct Stones {
    list: Vec<Stone>,
    taken: HashSet<usize>,
    tool: &'static Tool,
    /// 这台设备的盐（acct_h）、各个 Team 的盐（acct_th）
    salts: (String, Vec<String>),
}

impl Stones {
    fn load(tool: &'static Tool, now: f64) -> Stones {
        let local = load_local();
        let all = all_archived_tombstones(&local, tool.name, now);
        if all.is_empty() {
            return Stones { list: Vec::new(), taken: HashSet::new(), tool, salts: (String::new(), Vec::new()) };
        }
        let mine = own_tomb_ids(&local);
        let list = all
            .into_iter()
            .map(|tb| Stone {
                own: tb.str("id").is_some_and(|id| mine.contains(&*id)),
                at: tb.get("banned_at").and_then(|v| v.as_num()).unwrap_or(now),
                tb,
            })
            .collect();
        let team_salts = hubs().unwrap_or_default().iter().map(|h| h.salt()).filter(|s| !s.is_empty()).collect();
        Stones { list, taken: HashSet::new(), tool, salts: (local_salt(), team_salts) }
    }

    /// 这个账号（邮箱小写，没有邮箱的是账号目录名）的封号记录
    fn of(&mut self, who: &str, now: f64) -> Option<Banned> {
        if self.list.is_empty() {
            return None;
        }
        let here = account_digest(&self.salts.0, self.tool.name, who);
        let teams: Vec<String> = self.salts.1.iter().filter_map(|s| account_digest(s, self.tool.name, who)).collect();
        let hits: Vec<usize> = (0..self.list.len())
            .filter(|i| {
                let tb = &self.list[*i].tb;
                here.as_deref().is_some_and(|h| tb.str("acct_h").as_deref() == Some(h))
                    || tb.str("acct_th").is_some_and(|h| teams.iter().any(|x| **x == *h))
            })
            .collect();
        self.taken.extend(&hits);
        Banned::of(hits.iter().map(|i| &self.list[*i]).collect(), now)
    }

    /// 还没认出是哪个账号的那些
    fn rest(&self, now: f64) -> Vec<Banned> {
        (0..self.list.len()).filter(|i| !self.taken.contains(i)).filter_map(|i| Banned::of(vec![&self.list[i]], now)).collect()
    }
}

/// 一个账号被封的情况（几条封号记录合起来的）
struct Banned {
    id: String,
    /// 这台设备上标记的那一条的编号：只有它在这里撤得掉
    own_id: Option<String>,
    /// 记录里的叫法（标记的时候的别名；没有别名的是遮过的邮箱）：删掉的、认不出是哪个的账号用它
    hint: String,
    /// 标记的时间（几条里最早的）
    at: f64,
    /// 还在 30 天保护期里：别的账号不能用它用过的出口
    protected: bool,
    nodes: Vec<String>,
    reason: String,
    plan: (String, String),
    /// 标记的时候算好的那几样（past_of）
    past: Used,
}

impl Banned {
    fn of(mut hits: Vec<&Stone>, now: f64) -> Option<Banned> {
        // 这台设备上标记的在前（只有它带着原因、用了多久那几样），再照标记的先后
        hits.sort_by(|a, b| b.own.cmp(&a.own).then(a.at.total_cmp(&b.at)));
        let main = hits.first()?;
        let s = |k: &str| main.tb.str(k).map(|s| s.to_string()).unwrap_or_default();
        let num = |k: &str| main.tb.get(k).and_then(|v| v.as_num()).filter(|x| x.is_finite() && *x > 0.0);
        let mut nodes: Vec<String> = Vec::new();
        for n in hits.iter().flat_map(|h| h.tb.list("nodes").map(|l| l.strs()).unwrap_or_default()) {
            if !n.is_empty() && !nodes.iter().any(|x| **x == *n) {
                nodes.push(n.to_string());
            }
        }
        let reason = match (s("reason_detail"), marked_by(&main.tb, main.own)) {
            (why, _) if !why.is_empty() => why,
            (_, by) if !by.is_empty() => format!("在「{by}」上标记"),
            _ => "在别的设备上标记".to_string(),
        };
        Some(Banned {
            id: s("id"),
            own_id: main.own.then(|| s("id")),
            hint: s("hint"),
            at: hits.iter().map(|h| h.at).fold(f64::INFINITY, f64::min),
            protected: hits.iter().any(|h| !is_late(&h.tb) && now - h.at <= TOMBSTONE_TTL),
            nodes,
            reason,
            plan: (s("plan"), s("plan_tier")),
            past: Used {
                micro: num("usd_micro").unwrap_or(0.0) as i128,
                requests: num("requests").unwrap_or(0.0) as i128,
                first: num("born_at"),
                last: num("last_at"),
            },
        })
    }
}

/// 不在用了的一个账号（tombs、retired 的一项）
struct Gone {
    /// 账号目录名；认不出是哪个账号的封号记录是它的编号
    id: String,
    /// 还在账号表里的是它的键
    key: Option<String>,
    /// 不在账号表里、哪个 Team 给过它（编号）：手机上照它分是哪个配对看得到的（remote/status.rs 的 cemetery_for）
    team: Option<String>,
    status: &'static str,
    name: String,
    email: String,
    plan: (String, String),
    nodes: Vec<String>,
    reason: String,
    own_id: Option<String>,
    protected: bool,
    used: Used,
    /// 用到什么时候；没有使用记录、也没有封号的时间是 None
    end: Option<f64>,
}

impl Gone {
    fn life(&self) -> Option<i64> {
        life(self.used.first, self.end?)
    }

    fn doc(&self, cost: bool) -> Dict {
        let life = self.life();
        let text = |s: &Option<String>| s.as_deref().map_or(V::None, V::from);
        dict! {
            "id" => self.id.as_str(),
            "key" => text(&self.key),
            "team" => text(&self.team),
            "tombstone_id" => text(&self.own_id),
            "status" => self.status,
            "reason" => self.reason.as_str(),
            "name" => self.name.as_str(),
            "email" => self.email.as_str(),
            "plan" => self.plan.0.as_str(),
            "plan_tier" => self.plan.1.as_str(),
            "nodes" => self.nodes.iter().map(|n| V::from(n.as_str())).collect::<Vec<V>>(),
            "born_epoch" => life.and(self.used.first).map_or(V::None, secs),
            "end_epoch" => self.end.map_or(V::None, secs),
            "lifespan_secs" => life.map_or(V::None, V::Int),
            "under_48h" => life.is_some_and(|l| l < EARLY),
            "usd" => amount(&self.used, cost),
            "requests" => count(&self.used, cost),
            "protected" => self.protected,
        }
    }
}

/// 封号记录说的是哪个账号（Gone 的前几项）
struct Who {
    id: String,
    key: Option<String>,
    team: Option<String>,
    name: String,
    email: String,
}

/// 在用的一个账号（active 的一项）
struct Active {
    key: String,
    name: String,
    email: String,
    plan: (String, String),
    node: String,
    used: Used,
    /// 用了多久；没有使用记录是 None
    age: Option<i64>,
}

impl Active {
    fn doc(&self, cost: bool) -> Dict {
        dict! {
            "key" => self.key.as_str(),
            "name" => self.name.as_str(),
            "email" => self.email.as_str(),
            "plan" => self.plan.0.as_str(),
            "plan_tier" => self.plan.1.as_str(),
            "node" => self.node.as_str(),
            "born_epoch" => self.age.and(self.used.first).map_or(V::None, secs),
            "age_secs" => self.age.map_or(V::None, V::Int),
            "under_48h" => self.age.is_some_and(|a| a < EARLY),
            "usd" => amount(&self.used, cost),
            "requests" => count(&self.used, cost),
        }
    }
}

/// cca 管过、不在账号表里了的一个账号（和折合金额里「不在账号表里的账号」同一份名单）
pub struct Left {
    /// 账号目录名
    pub id: String,
    pub email: String,
    /// 原来的别名、节点：移出账号表的（parked）记着，删掉了的是空的
    alias: String,
    node: String,
    /// 哪个 Team 给的（编号）：移出的记着，删掉了的看它现在还在哪个 Team 的配置里；不是 Team 给的、不知道的是 None
    pub team: Option<String>,
    /// 登录信息还留着（移出账号表的）；删掉了的是 false
    kept: bool,
}

impl Left {
    /// 界面上的叫法：原来的别名，没有的是邮箱
    pub fn name(&self) -> &str {
        if self.alias.is_empty() {
            &self.email
        } else {
            &self.alias
        }
    }

    /// 账号表里的键那样的写法：「别名(邮箱)」或者邮箱
    pub fn key(&self) -> String {
        if self.alias.is_empty() {
            self.email.clone()
        } else {
            format!("{}({})", self.alias, self.email)
        }
    }
}

/// 不在账号表里了的账号。c 是 config.json 的内容，cv 是读好的折合金额
fn left_of(c: &Dict, tool: &Tool, cv: &CostView) -> Vec<Left> {
    let table = tool.tab().unwrap_or_default().items();
    let listed: HashSet<String> = table.iter().filter(|(_, v)| !is_api(v)).map(|(k, _)| parse_key(k).1.to_lowercase()).collect();
    let (parked, given) = (tool.state(c, false).dict("parked").unwrap_or_default(), policy_sources(tool));
    let one = |email: String| {
        let id = ident(&email);
        let kept = parked.dict(&id);
        let (alias, node, tid) = match &kept {
            Some(p) => (parse_key(&p.str("key").unwrap_or_default()).0, node_of(&p.at("node")).to_string(), p.str("team")),
            None => (String::new(), String::new(), given.str(&email)),
        };
        let team = tid.map(|t| t.to_string()).filter(|t| !t.is_empty());
        Left { id, email, alias, node, team, kept: kept.is_some() }
    };
    cv.managed_of(tool).into_iter().filter(|e| !listed.contains(e)).map(one).collect()
}

/// 同上，自己读折合金额（一条命令里只要这份名单的：`cca risk banned|unban`、手机上请的）
pub fn left_accounts(c: &Dict, tool: &Tool) -> R<Vec<Left>> {
    let kinds: Vec<_> = hubs()?.iter().map(|h| h.kind).collect();
    let _using = Using::tool(tool);
    Ok(left_of(c, tool, &CostView::new(c, time(), &kinds)))
}

/// `cca risk banned|unban` 后面写的是哪个不在账号表里了的账号：邮箱、账号目录名、原来的别名（不分大小写）。别名会换给别的账号用，
/// 几个账号叫过同一个名字时说不准：给出来的不止一个
pub fn left_named(c: &Dict, tool: &Tool, who: &str) -> R<Vec<Left>> {
    let q = who.to_lowercase();
    let (mut exact, mut nick) = (Vec::new(), Vec::new());
    for x in left_accounts(c, tool)? {
        if x.email == q || x.id == q {
            exact.push(x);
        } else if x.alias.to_lowercase() == q {
            nick.push(x);
        }
    }
    Ok(if exact.is_empty() { nick } else { exact })
}

/// 这个账号（邮箱小写）有封号记录了吗：这台设备上标记的、经 Team 传来的都算，撤销了的不算
pub fn is_banned(tool: &'static Tool, email: &str) -> bool {
    let now = time();
    Stones::load(tool, now).of(email, now).is_some()
}

/// 从第一次用它到 end 有多久；没有使用记录、end 比第一次用它还早（记录对不上）是 None
fn life(first: Option<f64>, end: f64) -> Option<i64> {
    first.filter(|f| *f <= end).map(|f| (end - f).round() as i64)
}

fn secs(at: f64) -> V {
    V::Int(at.floor() as i64)
}

/// 花了多少（美元，两位小数）；折合金额关着是 null
fn amount(u: &Used, cost: bool) -> V {
    if cost {
        V::Float(usd(u.micro))
    } else {
        V::None
    }
}

fn count(u: &Used, cost: bool) -> V {
    if cost {
        V::Int(i64::try_from(u.requests).unwrap_or(i64::MAX))
    } else {
        V::None
    }
}

fn usd(micro: i128) -> f64 {
    (micro as f64 / 1e4).round() / 100.0
}

/// 占百分之几（一位小数）；of 是 0 时说不出来
fn pct(n: usize, of: usize) -> V {
    if of == 0 {
        V::None
    } else {
        V::Float((n as f64 / of as f64 * 1000.0).round() / 10.0)
    }
}

/// `cca risk cemetery [--json]`
pub fn cmd_risk_cemetery(args: &[String]) -> R<()> {
    const USE: &str = "用法：cca risk cemetery [--json]";
    if t().kind != Kind::Claude {
        let msg = "Claude 墓碑只统计 Claude 账号";
        fail_event("unsupported", msg);
        return die(format!("{msg}：cca risk cemetery"));
    }
    let as_json = match args {
        [] => false,
        [a] if a == "--json" => true,
        _ => {
            fail_event("bad_args", USE);
            return die(USE);
        }
    };
    let (c, _, _) = ctx()?;
    let now = time();
    let kinds: Vec<_> = hubs()?.iter().map(|h| h.kind).collect();
    let doc = build_claude_cemetery(&c, &CostView::new(&c, now, &kinds), now);
    if as_json {
        let head = dict! { "version" => 1, "kind" => "cemetery", "generated_at" => now };
        head.update(&doc);
        out!("{}", json::dumps(&V::Dict(head), json::FILE));
        return Ok(());
    }
    render(&doc)
}

/// 终端里看的：先后、说法和 App 的那一页一样
fn render(doc: &Dict) -> R<()> {
    let n = |d: &Dict, k: &str| d.get(k).and_then(|v| v.as_int()).unwrap_or(0);
    let f = |k: &str| doc.get(k).and_then(|v| v.as_num());
    let share = |k: &str| match f(k) {
        None => "—".to_string(),
        Some(p) if p.fract() == 0.0 => format!("{p:.0}%"),
        Some(p) => format!("{p:.1}%"),
    };
    let rows =
        |k: &str| -> Vec<Dict> { doc.list(k).map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).collect() };
    if n(doc, "total_accounts") == 0 {
        out!("还没有 Claude 账号（第三方 API 账号不算在内）");
        return Ok(());
    }
    let (active, banned, retired) = (n(doc, "active_accounts"), n(doc, "banned_accounts"), n(doc, "retired_accounts"));
    let mut head = if banned > 0 {
        format!("{active} 个在用 · {banned} 个已封号")
    } else {
        format!("{active} 个在用，还没有账号被封")
    };
    if retired > 0 {
        head.push_str(&format!("；另有 {retired} 个已移出或删除，不算封号"));
    }
    out!("Claude 账号：{head}");
    out!(
        "  存活率：48 小时 {} · 7 天 {} · 14 天 {} · 30 天 {}",
        share("survival_48h_pct"),
        share("survival_7d_pct"),
        share("survival_14d_pct"),
        share("survival_30d_pct")
    );
    if banned > 0 {
        if let (Some(mid), Some(lo), Some(hi)) =
            (f("median_lifespan_secs"), f("shortest_lifespan_secs"), f("longest_lifespan_secs"))
        {
            let early = match n(doc, "early_accounts") {
                0 => "没有".to_string(),
                e => format!("{e} 个，占已封号的 {}", share("early_pct")),
            };
            out!("  48 小时内被封：{early}");
            let unknown = n(doc, "unknown_accounts");
            let mut used = if banned - unknown > 1 {
                format!("中位数 {}，最短 {}，最长 {}", span(mid)?, span(lo)?, span(hi)?)
            } else {
                span(mid)?
            };
            if unknown > 0 {
                used.push_str(&format!("；另有 {unknown} 个没有使用记录，不算在内"));
            }
            out!("  被封前用了多久：{used}");
        } else {
            out!("  没有使用记录，不知道被封前用了多久");
        }
        if let Some(all) = f("banned_usd") {
            let each = f("banned_average_usd").map_or("没有用量记录".to_string(), |a| {
                format!("平均每个 {}，共 {} 次请求", money(a), grouped(n(doc, "banned_requests")))
            });
            out!("  封号前的折合金额：{}（{each}）", money(all));
        }
    }
    let parts: Vec<String> = rows("buckets")
        .iter()
        .filter(|b| n(b, "banned") + n(b, "active") > 0)
        .map(|b| format!("{} 封号 {} / 在用 {}", b.str("label").unwrap_or_default(), n(b, "banned"), n(b, "active")))
        .collect();
    if !parts.is_empty() {
        out!("  账号用了多久：{}", parts.join(" · "));
    }
    for (title, list) in [("已封号", "tombs"), ("在用", "active"), ("已移出或删除", "retired")] {
        let list = rows(list);
        if !list.is_empty() {
            out!("\n{title}（{}）：", list.len());
        }
        for r in &list {
            out!("  {}", row(r)?);
        }
    }
    if retired > 0 {
        out!("\n已移出或删除的里面有被封了的，运行 cca risk banned <邮箱> 标记一下，就会算进来");
    }
    Ok(())
}

/// 列表里的一行：叫什么（邮箱）、套餐、用了多久、花了多少、节点、为什么
fn row(r: &Dict) -> R<String> {
    let s = |k: &str| r.str(k).map(|s| s.to_string()).unwrap_or_default();
    let num = |k: &str| r.get(k).and_then(|v| v.as_num());
    let day = |k: &str| num(k).map(|at| strftime_local("%Y-%m-%d", at));
    let mut bits = vec![s("plan")];
    bits.push(match (num("age_secs"), num("lifespan_secs")) {
        (Some(age), _) => format!("已用 {}", span(age)?),
        (_, Some(life)) => format!("用了 {}", span(life)?),
        _ => "没有使用记录".to_string(),
    });
    match (day("born_epoch"), day("end_epoch")) {
        (Some(a), None) => bits.push(format!("从 {a} 开始")),
        (Some(a), Some(b)) if a != b => bits.push(format!("{a} 到 {b}")),
        (None, Some(b)) if s("status") == "banned" => bits.push(format!("{b} 标记")),
        (_, Some(b)) => bits.push(b),
        _ => {}
    }
    if let (Some(usd), Some(count)) = (num("usd"), num("requests").filter(|c| *c > 0.0)) {
        bits.push(format!("{}（{} 次请求）", money(usd), grouped(count as i64)));
    }
    let nodes = r.list("nodes").map(|l| l.strs()).unwrap_or_default();
    let node = if nodes.is_empty() { s("node") } else { nodes.join("、") };
    if !node.is_empty() {
        bits.push(format!("节点 {node}"));
    }
    bits.push(s("reason"));
    bits.retain(|b| !b.is_empty());
    let (name, email) = (s("name"), s("email"));
    let who = if email.is_empty() || email == name { name } else { format!("{name}（{email}）") };
    Ok(format!("{who}  {}", bits.join(" · ")))
}

/// `_gui state` 顶层的 cemetery（PROTOCOL 2.2）。c 是 config.json 的内容，cv 是这一次读好的折合金额
pub fn build_claude_cemetery(c: &Dict, cv: &CostView, now: f64) -> Dict {
    let tool = claude();
    let _using = Using::tool(tool);
    let mut stones = Stones::load(tool, now);
    let mut active: Vec<Active> = Vec::new();
    let (mut tombs, mut retired): (Vec<Gone>, Vec<Gone>) = (Vec::new(), Vec::new());

    // 封了的：用量照现在统计到的和标记的时候记下的挑多的那一份，时间照两份里更早、更晚的
    let fallen = |b: Banned, who: Who, plan: (String, String), node: String, live: Used| {
        let first = [live.first, b.past.first].into_iter().flatten().reduce(f64::min);
        let last = [live.last, b.past.last].into_iter().flatten().reduce(f64::max).map(|at| at.min(b.at));
        let (micro, requests) =
            if b.past.requests > live.requests { (b.past.micro, b.past.requests) } else { (live.micro, live.requests) };
        let mut nodes = b.nodes;
        if nodes.is_empty() && !node.is_empty() {
            nodes.push(node);
        }
        // 删掉了的只剩邮箱：标记的时候有别名的还用那个别名
        let name = if who.name == who.email && !b.hint.is_empty() && !b.hint.contains("***@") { b.hint } else { who.name };
        Gone {
            id: who.id,
            key: who.key,
            team: who.team,
            status: "banned",
            name,
            email: who.email,
            plan: if plan.0.is_empty() { b.plan } else { plan },
            nodes,
            reason: b.reason,
            own_id: b.own_id,
            protected: b.protected,
            used: Used { micro, requests, first, last },
            end: Some(last.unwrap_or(b.at)),
        }
    };

    // 账号表里的
    for (k, v) in tool.tab().unwrap_or_default().items() {
        if is_api(&v) {
            continue;
        }
        let (id, email) = (acct_id(&k, tool), parse_key(&k).1.to_lowercase());
        let used = Used::of(cv, tool, &email, &id, now);
        let (plan, node) = (plan_of(tool, &k), node_of(&v).to_string());
        match stones.of(if email.is_empty() { &id } else { &email }, now) {
            Some(b) => {
                let who = Who { id, key: Some(k.to_string()), team: None, name: name_of(&k), email };
                tombs.push(fallen(b, who, plan, node, used));
            }
            None => {
                active.push(Active { key: k.to_string(), name: name_of(&k), email, plan, node, age: life(used.first, now), used })
            }
        }
    }

    // 不在账号表里了的
    let mut names: Option<HashMap<String, String>> = None;
    for x in left_of(c, tool, cv) {
        let name = x.name().to_string();
        let Left { id, email, node, team, kept, .. } = x;
        // 登录信息还留着的（移出的），套餐照它那一份
        let plan = if kept {
            peek_plan(&path::join_all(&[&tool.sroot, "accounts", &id, "claude", ".claude.json"]))
        } else {
            Default::default()
        };
        let used = Used::of(cv, tool, &email, &id, now);
        if let Some(b) = stones.of(&email, now) {
            tombs.push(fallen(b, Who { id, key: None, team, name, email }, plan, node, used));
            continue;
        }
        let team_name = team.as_ref().and_then(|tid| {
            let names = names.get_or_insert_with(|| teams().into_iter().map(|t| (t.id, t.name)).collect());
            names.get(tid).cloned()
        });
        let (status, reason) = match (kept, team_name) {
            (true, Some(t)) => ("parked", format!("Team「{t}」不再分配，已移出账号列表")),
            (true, None) => ("parked", "已移出账号列表，登录信息还留着".to_string()),
            (false, Some(t)) => ("removed", format!("Team「{t}」给的，已从账号列表删除")),
            (false, None) => ("removed", "已从账号列表删除".to_string()),
        };
        retired.push(Gone {
            id,
            key: None,
            team,
            status,
            name,
            email,
            plan,
            nodes: if node.is_empty() { Vec::new() } else { vec![node] },
            reason,
            own_id: None,
            protected: false,
            end: used.last,
            used,
        });
    }

    // 不认识的账号的封号记录（Team 里别的设备标记的、这台设备没有的账号）：只有记录里遮过的叫法，说不出用了多久、花了多少
    for b in stones.rest(now) {
        let id = b.id.clone();
        let name =
            if b.hint.is_empty() { format!("封号记录 #{}", id.chars().take(8).collect::<String>()) } else { b.hint.clone() };
        let who = Who { id, key: None, team: None, name, email: String::new() };
        tombs.push(fallen(b, who, Default::default(), String::new(), Used::default()));
    }

    // 不在用了的照最后的时间，新的在前（没有时间的在最后）；在用的照用了多久，久的在前（没用过的在最后）
    let recent = |a: &Gone, b: &Gone| {
        b.end.partial_cmp(&a.end).unwrap_or(Ordering::Equal).then_with(|| a.name.cmp(&b.name)).then_with(|| a.id.cmp(&b.id))
    };
    tombs.sort_by(recent);
    retired.sort_by(recent);
    active.sort_by(|a, b| b.age.cmp(&a.age).then_with(|| a.name.cmp(&b.name)).then_with(|| a.key.cmp(&b.key)));
    summary(&active, &tombs, &retired, cv.on)
}

/// 三类账号的各项统计和明细
fn summary(active: &[Active], tombs: &[Gone], retired: &[Gone], cost: bool) -> Dict {
    let mut dead: Vec<i64> = tombs.iter().filter_map(Gone::life).collect();
    dead.sort_unstable();
    let alive: Vec<i64> = active.iter().filter_map(|a| a.age).collect();
    // 每个账号观察到用了多久、是不是封了：没封的（在用、移出、删除）只知道至少能用这么久
    let mut seen: Vec<(i64, bool)> = dead.iter().map(|s| (*s, true)).collect();
    seen.extend(alive.iter().chain(&retired.iter().filter_map(Gone::life).collect::<Vec<i64>>()).map(|s| (*s, false)));
    let survival = |days: i64| kaplan_meier_pct(&seen, days * DAY).map_or(V::None, V::Float);
    let median = match dead.len() {
        0 => V::None,
        n if n % 2 == 1 => V::Int(dead[n / 2]),
        n => V::Int((dead[n / 2 - 1] + dead[n / 2]) / 2),
    };
    let early = dead.iter().filter(|s| **s < EARLY).count();
    let total = tombs.iter().fold(Used::default(), |mut all, g| {
        all.micro += g.used.micro;
        all.requests += g.used.requests;
        all
    });
    let spent = tombs.iter().filter(|g| g.used.requests > 0).count();
    let within = |list: &[i64], from: i64, to: i64| list.iter().filter(|s| (from..to).contains(s)).count() as i64;
    let docs = |list: &[Gone]| List::from_vec(list.iter().map(|g| V::Dict(g.doc(cost))).collect());
    dict! {
        "total_accounts" => (active.len() + tombs.len() + retired.len()) as i64,
        "active_accounts" => active.len() as i64,
        "banned_accounts" => tombs.len() as i64,
        "retired_accounts" => retired.len() as i64,
        // 已封号里说不出用了多久的：下面几项都没算它们
        "unknown_accounts" => (tombs.len() - dead.len()) as i64,
        "early_accounts" => early as i64,
        "early_pct" => pct(early, dead.len()),
        "survival_48h_pct" => survival(2),
        "survival_7d_pct" => survival(7),
        "survival_14d_pct" => survival(14),
        "survival_30d_pct" => survival(30),
        "median_lifespan_secs" => median,
        "shortest_lifespan_secs" => dead.first().map_or(V::None, |s| V::Int(*s)),
        "longest_lifespan_secs" => dead.last().map_or(V::None, |s| V::Int(*s)),
        "banned_usd" => amount(&total, cost),
        // 平均只算有用量记录的那几个
        "banned_average_usd" => if cost && spent > 0 { V::Float(usd(total.micro / spent as i128)) } else { V::None },
        "banned_requests" => count(&total, cost),
        "buckets" => SPANS
            .iter()
            .map(|(id, label, from, to)| {
                V::Dict(dict! {
                    "id" => *id, "label" => *label, "banned" => within(&dead, *from, *to), "active" => within(&alive, *from, *to),
                })
            })
            .collect::<Vec<V>>(),
        "active" => active.iter().map(|a| V::Dict(a.doc(cost))).collect::<Vec<V>>(),
        "tombs" => docs(tombs),
        "retired" => docs(retired),
    }
}

/// 乘积极限法（Kaplan–Meier）：用满 horizon 秒还没被封的占百分之几（0～100，一位小数）。samples 是 (用了多久, 是不是封了)；没封的
/// 只算到它用过的那么久（右删失）。没有一个账号用到过 horizon、又没有全部被封时说不准：None（不虚报 100%）
fn kaplan_meier_pct(samples: &[(i64, bool)], horizon: i64) -> Option<f64> {
    let reached = samples.iter().any(|(s, _)| *s >= horizon);
    let all_banned = !samples.is_empty() && samples.iter().all(|(_, banned)| *banned);
    if !reached && !all_banned {
        return None;
    }
    let mut times: Vec<i64> = samples.iter().filter(|(s, banned)| *banned && *s <= horizon).map(|(s, _)| *s).collect();
    times.sort_unstable();
    times.dedup();
    let left = times.iter().fold(1.0, |left, at| {
        let risk = samples.iter().filter(|(s, _)| s >= at).count();
        let died = samples.iter().filter(|(s, banned)| *banned && s == at).count();
        left * (risk - died) as f64 / risk as f64
    });
    Some((left * 1000.0).round() / 10.0)
}

/// 账号表里的账号的套餐（叫法、档位），和账号页一样；看不出来是空的
fn plan_of(tool: &Tool, key: &str) -> (String, String) {
    let sub = usage_cached(key).ok().flatten().and_then(|u| u.rl.get("plan")).filter(|p| p.truthy()).unwrap_or(V::None);
    named_plan(tool.plan(key, &sub).unwrap_or_default(), tool.plan_tier(key, &sub).unwrap_or_default())
}

fn named_plan(plan: String, tier: &str) -> (String, String) {
    if plan.is_empty() || plan == "—" {
        Default::default()
    } else {
        (plan, tier.to_string())
    }
}

/// 不在账号表里、登录信息还留着的账号的套餐：照它的 `.claude.json`
fn peek_plan(file: &str) -> (String, String) {
    let oa = read_text(file).ok().and_then(|raw| oauth_peek(&raw)).unwrap_or_default();
    named_plan(plan_label(&oa, &V::None), claude_plan_tier(&oa, &V::None))
}

/// `.claude.json` 里 oauthAccount 那一段。这个文件几百 KB（各个项目的历史都在里面），账号多时整份解析很慢：照着引号、括号把那一段挑出来，
/// 只解析它。没登录、写法不认识是 None
fn oauth_peek(raw: &str) -> Option<Dict> {
    const KEY: &str = "\"oauthAccount\"";
    let rest = raw[raw.find(KEY)? + KEY.len()..].trim_start().strip_prefix(':')?.trim_start();
    if !rest.starts_with('{') {
        return None;
    }
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    for (i, b) in rest.bytes().enumerate() {
        match b {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b'{' if !quoted => depth += 1,
            b'}' if !quoted => {
                depth -= 1;
                if depth == 0 {
                    return json::loads(&rest[..=i]).ok()?.as_dict();
                }
            }
            _ => {}
        }
    }
    None
}

/// 这台设备上第一次、最后一次用这个账号开会话的时间（账号目录的 sessions.jsonl：一行一个 `{"sid", "at", …}`，照先后）。只读头尾，
/// 不整份读；没有、读不出来是 None
fn session_ends(file: &str) -> Option<(f64, f64)> {
    const CHUNK: u64 = 4096;
    let at = |line: &str| json::loads(line).ok()?.as_dict()?.get("at")?.as_num().filter(|x| x.is_finite() && *x > 0.0);
    let mut f = std::fs::File::open(file).ok()?;
    let size = f.metadata().ok()?.len();
    let (mut head, mut tail) = (Vec::new(), Vec::new());
    (&mut f).take(CHUNK).read_to_end(&mut head).ok()?;
    f.seek(SeekFrom::Start(size.saturating_sub(CHUNK))).ok()?;
    f.take(CHUNK).read_to_end(&mut tail).ok()?;
    let first = String::from_utf8_lossy(&head).lines().find_map(at)?;
    let last = String::from_utf8_lossy(&tail).lines().rev().find_map(at)?;
    Some((first, last.max(first)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;

    fn used(first: Option<i64>, last: Option<i64>, requests: i128) -> Used {
        Used { micro: requests * 10_000, requests, first: first.map(|x| x as f64), last: last.map(|x| x as f64) }
    }

    /// 从 0 用到 secs 的账号（None：没有使用记录）
    fn gone(status: &'static str, secs: Option<i64>, requests: i128) -> Gone {
        Gone {
            id: format!("{status}-{secs:?}-{requests}"),
            key: None,
            team: None,
            status,
            name: "甲".into(),
            email: String::new(),
            plan: Default::default(),
            nodes: Vec::new(),
            reason: String::new(),
            own_id: None,
            protected: false,
            used: used(secs.map(|_| 0), secs, requests),
            end: secs.map(|s| s as f64).or(Some(9e9)),
        }
    }

    fn alive(secs: Option<i64>) -> Active {
        let used = used(secs.map(|_| 0), secs, 1);
        Active {
            key: "k".into(),
            name: "乙".into(),
            email: String::new(),
            plan: Default::default(),
            node: String::new(),
            age: secs,
            used,
        }
    }

    #[test]
    fn kaplan_meier_counts_the_unbanned_only_while_they_were_seen() {
        // 10 小时、5 天被封的各一个，一个刚用了 12 小时，一个用了 35 天
        let samples = [(10 * HOUR, true), (5 * DAY, true), (12 * HOUR, false), (35 * DAY, false)];
        assert_eq!(kaplan_meier_pct(&samples, 2 * DAY), Some(75.0), "10 小时那时有 4 个，封了 1 个");
        assert_eq!(kaplan_meier_pct(&samples, 7 * DAY), Some(37.5), "5 天那时只剩 2 个（用了 12 小时的不算了），封了 1 个");
        assert_eq!(kaplan_meier_pct(&samples, 30 * DAY), Some(37.5));
        // 都没用到那么久：说不准，不写成 100%
        let fresh = [(20 * HOUR, false), (15 * HOUR, false)];
        assert_eq!((kaplan_meier_pct(&fresh, 2 * DAY), kaplan_meier_pct(&[], 2 * DAY)), (None, None));
        // 都在一天里被封了：后面一定是 0
        let wiped = [(2 * HOUR, true), (18 * HOUR, true)];
        assert_eq!((kaplan_meier_pct(&wiped, 2 * DAY), kaplan_meier_pct(&wiped, 30 * DAY)), (Some(0.0), Some(0.0)));
    }

    #[test]
    fn moved_out_accounts_are_not_bans() {
        // 一个 24 小时被封，两个用了 3 天、20 天以后移出、删除，一个在用 40 天
        let doc = summary(
            &[alive(Some(40 * DAY))],
            &[gone("banned", Some(DAY), 10)],
            &[gone("parked", Some(3 * DAY), 5), gone("removed", Some(20 * DAY), 7)],
            true,
        );
        let n = |k: &str| doc.get(k).and_then(|v| v.as_num());
        assert_eq!(
            (n("total_accounts"), n("active_accounts"), n("banned_accounts"), n("retired_accounts")),
            (Some(4.0), Some(1.0), Some(1.0), Some(2.0))
        );
        assert_eq!((n("early_accounts"), n("early_pct")), (Some(1.0), Some(100.0)));
        assert_eq!((n("survival_48h_pct"), n("survival_30d_pct")), (Some(75.0), Some(75.0)), "移出、删除的不拉低存活率");
        assert_eq!((n("median_lifespan_secs"), n("longest_lifespan_secs")), (Some(DAY as f64), Some(DAY as f64)), "只看封了的");
        assert_eq!((n("banned_requests"), n("banned_usd")), (Some(10.0), Some(0.1)), "移出、删除的花的不算进封号前的");
        let bars: f64 =
            doc.list("buckets").unwrap().items().iter().map(|b| b.as_dict().unwrap().at("banned").as_num().unwrap()).sum();
        assert_eq!(bars, 1.0);
    }

    #[test]
    fn unknown_lifespans_stay_out_of_the_numbers() {
        let doc = summary(
            &[alive(None)],
            &[gone("banned", None, 0), gone("banned", Some(9 * DAY), 4)],
            &[gone("removed", None, 0)],
            true,
        );
        let n = |k: &str| doc.get(k).and_then(|v| v.as_num());
        assert_eq!(
            (n("banned_accounts"), n("unknown_accounts"), n("early_accounts"), n("early_pct")),
            (Some(2.0), Some(1.0), Some(0.0), Some(0.0))
        );
        assert_eq!(n("shortest_lifespan_secs"), Some(9.0 * DAY as f64), "没有使用记录的不当成 0");
        assert_eq!(n("banned_average_usd"), n("banned_usd"), "平均只算有用量记录的");
        assert_eq!(n("survival_7d_pct"), Some(100.0));
        let first = doc.list("tombs").unwrap().items()[0].as_dict().unwrap();
        assert!(matches!((first.at("lifespan_secs"), first.at("born_epoch")), (V::None, V::None)));
        // 折合金额关着：金额、请求数都是 null，不写成 0
        let off = summary(&[alive(Some(DAY))], &[gone("banned", Some(DAY), 4)], &[], false);
        for k in ["banned_usd", "banned_average_usd", "banned_requests"] {
            assert!(matches!(off.at(k), V::None), "{k}");
        }
    }

    #[test]
    fn several_records_of_one_account_are_one_ban() {
        let stone = |own: bool, at: f64, extra: &Dict| {
            let tb = dict! { "id" => format!("{at}"), "by" => "mini", "nodes" => vec![V::from("US-A")] };
            tb.update(extra);
            Stone { tb, own, at }
        };
        let day = DAY as f64;
        let mine = stone(
            true,
            50.0 * day,
            &dict! { "reason_detail" => "官方返回 X", "born_at" => 45.0 * day, "nodes" => vec![V::from("US-B"), V::from("US-A")] },
        );
        let theirs = stone(false, 48.0 * day, &Dict::new());
        let b = Banned::of(vec![&theirs, &mine], 85.0 * day).unwrap();
        assert_eq!(
            (b.at, b.protected, b.reason.as_str()),
            (48.0 * day, false, "官方返回 X"),
            "照最早标记的时间，说明照这台设备上的"
        );
        assert_eq!((b.own_id.as_deref(), b.nodes.join(",")), (Some(b.id.as_str()), "US-B,US-A".to_string()));
        assert_eq!(b.past.first, Some(45.0 * day));
        let far = Banned::of(vec![&theirs], 50.0 * day).unwrap();
        assert_eq!(
            (far.own_id, far.protected, far.reason.as_str()),
            (None, true, "在「mini」上标记"),
            "别的设备标记的在这里撤不掉"
        );
        // 移出或删除以后才补的标记：算封了，但没有 30 天保护期；另有正式的一条时照正式的
        let late = stone(true, 49.0 * day, &dict! { "late" => true });
        assert!(!Banned::of(vec![&late], 50.0 * day).unwrap().protected);
        assert!(Banned::of(vec![&late, &theirs], 50.0 * day).unwrap().protected);
        // 4.1.21 及以前记的设备名都是「本机」：别的设备传来的说不出是哪台，这台设备上标记的换成它的名字
        let old = |own: bool| Banned::of(vec![&stone(own, day, &dict! { "by" => "本机" })], day).unwrap().reason;
        assert_eq!(old(false), "在别的设备上标记");
        assert_eq!(old(true), format!("在「{}」上标记", crate::cmd::remote::machine_name()));
        assert!(Banned::of(Vec::new(), 0.0).is_none());
    }

    #[test]
    fn oauth_account_is_picked_without_parsing_the_rest() {
        let raw = r#"{"history": ["say \"oauthAccount\": {\"x\": 1}"], "bad": nonsense,
            "oauthAccount" : {"emailAddress": "alice@example.com", "note": "a } \" { b \\", "deep": {"k": {}}, "planDisplayName": "Pro"}, "x": {"#;
        let oa = oauth_peek(raw).expect("找得到");
        assert_eq!(
            (oa.str("emailAddress").as_deref(), oa.str("planDisplayName").as_deref()),
            (Some("alice@example.com"), Some("Pro"))
        );
        for no in ["", "{}", r#"{"oauthAccount": null}"#, r#"{"oauthAccount": {"a": 1"#, r#"{"oauthAccount""#] {
            assert!(oauth_peek(no).is_none(), "{no}");
        }
    }

    #[test]
    fn first_and_last_session_from_a_long_file() {
        let dir = std::env::temp_dir().join(format!("cca-cemetery-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sessions.jsonl");
        let lines: Vec<String> = (0..400)
            .map(|i| format!("{{\"sid\":\"0123456789-{i}\",\"at\":{}.5,\"source\":\"startup\"}}", 1_795_000_000 + i))
            .collect();
        std::fs::write(&file, format!("坏的一行\n{}\n写到一半{{\"sid", lines.join("\n"))).unwrap();
        assert_eq!(session_ends(file.to_str().unwrap()), Some((1_795_000_000.5, 1_795_000_399.5)));
        std::fs::write(&file, "").unwrap();
        assert_eq!(session_ends(file.to_str().unwrap()), None);
        assert_eq!(session_ends(dir.join("none").to_str().unwrap()), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
