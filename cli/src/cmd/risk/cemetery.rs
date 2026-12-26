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
//! 存活率用乘积极限法（Kaplan–Meier）估：在用的、移出删除的只算已经用过的那些天（右删失）。`curve` 是整条曲线：每次有账号被封以后还剩百分之几，
//! App 照它画。
//!
//! 套餐、来源（自养 / 外采）：各项统计另按它们分组（`by_plan`、`by_source`）。来源只能由人标；套餐照官方的账号信息、标记封号时记下的，删掉了的账号
//! 往往说不出，也由人标（`cca risk mark`，marks.rs）。
//!
//! 是哪个 Team 给的（`team`）：封号记录、标记照它传给那个 Team 的别的设备。移出、删除了的看它现在在哪个 Team 的配置里、以前经哪个 Team 同步过
//! 折合金额；都看不出来的（`team_markable`）能由人选，选过的、别的设备那边选过的照那个（[`left_of`]）。
//!
//! 只读（`CCA_RO=1` 下也跑）：不写文件，不碰项目目录。App 每次刷新都要算一遍，别在这里读大文件：用量借 [`CostView`] 已经读好的那一份，
//! 不在账号表里的账号的套餐只从 `.claude.json` 里挑出 oauthAccount 那一段看（[`oauth_peek`]）。

mod show;

use super::marks::{any_without_team, fill_teams, Ident, Mark, Marks, Salts, PLAN};
use super::store::{all_archived_tombstones, is_late, load_local, marked_by, own_tomb_ids, remote_docs, TOMBSTONE_TTL};
use crate::cmd::cost::{CostView, Spent, SESSIONS_FILE};
use crate::cmd::fail_event;
use crate::cmd::hub::hubs;
use crate::cmd::team::plans::Paint;
use crate::cmd::usage::{claude_plan_tier, plan_label, usage_cached};
use crate::core::base::CFG;
use crate::core::ctx::ctx;
use crate::core::model::{acct_id, ident, is_api, name_of, node_of, parse_key, table_quiet};
use crate::core::policy::policy_sources;
use crate::core::team::teams;
use crate::core::tool::{claude, t, Kind, Tool, Using};
use crate::dict;
use crate::out;
use crate::py::fs::{load_quiet, read_text};
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::time::time;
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

/// 按套餐分的几组：(编号, 叫法)。前三个一直列着，后两个有账号才列
const PLAN_GROUPS: [(&str, &str); 5] =
    [("pro", "Pro"), ("max", "Max"), ("ultra", "Ultra"), ("other", "其他套餐"), (UNKNOWN, "没标记")];
/// 按来源分的几组：前两个一直列着
const SOURCE_GROUPS: [(&str, &str); 3] = [("own", "自养"), ("bought", "外采"), (UNKNOWN, "没标记")];
/// 说不出是什么套餐、没标过来源的
const UNKNOWN: &str = "unknown";

/// 一个账号的套餐：叫法、档位（和账号页一样）；marked：是人标的
#[derive(Clone, Default)]
struct Plan {
    name: String,
    tier: String,
    marked: bool,
}

impl Plan {
    /// 看不出来的（空的、「—」）是空的
    fn named(name: String, tier: &str) -> Plan {
        if name.is_empty() || name == "—" {
            Plan::default()
        } else {
            Plan { name, tier: tier.to_string(), marked: false }
        }
    }

    /// 人标的那个（marks::PLAN 的值）；没标的是 None
    fn marked(id: &str) -> Option<Plan> {
        let tier = match id {
            "pro" => "standard",
            "max" => "advanced",
            "ultra" => "premium",
            _ => return None,
        };
        Some(Plan { name: PLAN.label(id).to_string(), tier: tier.to_string(), marked: true })
    }

    /// 按套餐对比时算哪一组（PLAN_GROUPS）
    fn group(&self) -> &'static str {
        let low = self.name.to_lowercase();
        match low.strip_prefix("claude ").unwrap_or(&low).split(' ').next().unwrap_or("") {
            "" => UNKNOWN,
            "pro" => "pro",
            "ultra" => "ultra",
            "max" if self.tier == "premium" => "ultra",
            "max" => "max",
            _ => "other",
        }
    }
}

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
    let plan = plan_of(tool, key);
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
    if !plan.name.is_empty() {
        out.set("plan", plan.name);
        out.set("plan_tier", plan.tier);
    }
    Ok(out)
}

/// 一条封号记录：在这台设备上标记的（own），或者别的设备标记、经 Team 传来的
struct Stone {
    tb: Dict,
    own: bool,
    at: f64,
}

/// 封号记录、人标的套餐和来源，和认账号要的盐。一个账号可以有几条封号记录（几台设备、几个 Team 各一条）：认出来以后都算它的，剩下的是不认识的账号的
struct Stones {
    list: Vec<Stone>,
    taken: HashSet<usize>,
    tool: &'static Tool,
    marks: Marks,
    /// 一条记录、标记都没有时不用认：None
    salts: Option<Salts>,
    /// 这台设备经哪几个 Team 和别的设备同步：(编号, 名字)，照加入的先后
    teams: Vec<(String, String)>,
}

impl Stones {
    fn load(tool: &'static Tool, now: f64) -> Stones {
        let local = load_local();
        let hubs = hubs().unwrap_or_default();
        let docs = remote_docs(&hubs);
        let teams = hubs.iter().map(|h| (h.kind.team(), h.cfg.at("name").py_str())).collect();
        let marks = Marks::new(&local, &docs, tool.name, now);
        let mine = own_tomb_ids(&local);
        let list: Vec<Stone> = all_archived_tombstones(&local, &docs, tool.name, now)
            .into_iter()
            .map(|tb| Stone {
                own: tb.str("id").is_some_and(|id| mine.contains(&*id)),
                at: tb.get("banned_at").and_then(|v| v.as_num()).unwrap_or(now),
                tb,
            })
            .collect();
        let salts = (!list.is_empty() || !marks.is_empty()).then(|| Salts::of(&hubs));
        Stones { list, taken: HashSet::new(), tool, marks, salts, teams }
    }

    /// cca 自己说不准的账号（邮箱小写）是哪个 Team 给的：照人选的；没选过的照封号记录、标记里的摘要（在别的设备上选过、那边知道的）
    fn team_said(&self, email: &str) -> Option<String> {
        let who = self.salts.as_ref()?.ident(self.tool.name, email);
        match self.marks.team_picked(&who) {
            Some(tid) => Some(tid).filter(|t| !t.is_empty()),
            None => self.list.iter().find_map(|s| who.team_in(&s.tb)).map(str::to_string).or_else(|| self.marks.team_in(&who)),
        }
    }

    /// 这个账号（邮箱小写，没有邮箱的是账号目录名）的封号记录，和它标成了什么
    fn of(&mut self, who: &str, now: f64) -> (Option<Banned>, Mark) {
        let Some(salts) = &self.salts else { return Default::default() };
        let who = salts.ident(self.tool.name, who);
        let hits: Vec<usize> = (0..self.list.len()).filter(|i| who.is(&self.list[*i].tb)).collect();
        self.taken.extend(&hits);
        (Banned::of(hits.iter().map(|i| &self.list[*i]).collect(), now), self.marks.of(&who))
    }

    /// 还没认出是哪个账号的那些；说的是同一个账号的几条（几台设备各标记了一次）合成一个
    fn rest(&self, now: f64) -> Vec<(Banned, Mark)> {
        let mut found: Vec<(Ident, Vec<&Stone>)> = Vec::new();
        for s in (0..self.list.len()).filter(|i| !self.taken.contains(i)).map(|i| &self.list[i]) {
            match found.iter_mut().find(|(who, _)| who.is(&s.tb)) {
                Some((_, same)) => same.push(s),
                None => found.push((Ident::of_record(&s.tb), vec![s])),
            }
        }
        found.into_iter().filter_map(|(who, same)| Some((Banned::of(same, now)?, self.marks.of(&who)))).collect()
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
    plan: Plan,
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
            plan: Plan::named(s("plan"), &s("plan_tier")),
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
    /// 是哪个 Team 给的能由人选（Left::team_open）
    team_open: bool,
    status: &'static str,
    name: String,
    email: String,
    plan: Plan,
    /// 自养还是外采（marks::SOURCE 的值）；没标的是空的
    source: &'static str,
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
            "team_markable" => self.team_open,
            "tombstone_id" => text(&self.own_id),
            "status" => self.status,
            "reason" => self.reason.as_str(),
            "name" => self.name.as_str(),
            "email" => self.email.as_str(),
            "plan" => self.plan.name.as_str(),
            "plan_tier" => self.plan.tier.as_str(),
            "plan_marked" => self.plan.marked,
            "plan_group" => self.plan.group(),
            "source" => source_group(self.source),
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
#[derive(Default)]
struct Who {
    id: String,
    key: Option<String>,
    team: Option<String>,
    team_open: bool,
    name: String,
    email: String,
}

/// 在用的一个账号（active 的一项）
struct Active {
    key: String,
    name: String,
    email: String,
    plan: Plan,
    source: &'static str,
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
            "plan" => self.plan.name.as_str(),
            "plan_tier" => self.plan.tier.as_str(),
            "plan_marked" => self.plan.marked,
            "plan_group" => self.plan.group(),
            "source" => source_group(self.source),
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
    /// 哪个 Team 给的（编号，见 left_of）；不是 Team 给的、不知道的是 None
    pub team: Option<String>,
    /// cca 自己说不准是哪个 Team 给的：能由人选（`cca risk mark <账号> team …`），选过的能改、能清掉
    pub team_open: bool,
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

/// 不在账号表里了的账号。c 是 config.json 的内容，cv 是读好的折合金额，stones 是读好的封号记录和标记。还在账号表里的不在这里找 Team：现在没有
/// Team 给它就是自己的，以前经哪个 Team 同步过都不算。
///
/// 是哪个 Team 给的，照先后：移出的时候记着的、现在哪个 Team 的配置里有它（这台设备还在那个 Team 里才算）；以前经哪个 Team 同步过折合金额。都没有
/// 的说不准（team_open）：照人选的，没选过的照封号记录、标记里的摘要
fn left_of(c: &Dict, tool: &Tool, cv: &CostView, stones: &Stones) -> Vec<Left> {
    // 读不出账号表：不知道哪些还在，谁都不算不在了
    let Some(table) = table_quiet(tool).map(|t| t.items()) else { return Vec::new() };
    let listed: HashSet<String> = table.iter().filter(|(_, v)| !is_api(v)).map(|(k, _)| parse_key(k).1.to_lowercase()).collect();
    let (parked, given) = (tool.state(c, false).dict("parked").unwrap_or_default(), policy_sources(tool));
    let joined = std::cell::LazyCell::new(|| teams().into_iter().map(|t| t.id).collect::<Vec<_>>()); // 哪个账号都用不着时不读
    let one = |email: String| {
        let id = ident(&email);
        let kept = parked.dict(&id);
        let (alias, node, tid) = match &kept {
            Some(p) => (parse_key(&p.str("key").unwrap_or_default()).0, node_of(&p.at("node")).to_string(), p.str("team")),
            None => (String::new(), String::new(), given.str(&email)),
        };
        let told = tid.map(|t| t.to_string()).filter(|t| !t.is_empty());
        let sure = told.clone().filter(|t| joined.contains(t)).or_else(|| cv.synced_via(tool, &email));
        let team_open = sure.is_none() && !stones.teams.is_empty();
        let team = sure.or_else(|| stones.team_said(&email)).or(told);
        Left { id, email, alias, node, team, team_open, kept: kept.is_some() }
    };
    cv.managed_of(tool).into_iter().filter(|e| !listed.contains(e)).map(one).collect()
}

/// 同上，自己读折合金额、封号记录（一条命令里只要这份名单的：`cca risk banned|unban`、手机上请的）
pub fn left_accounts(c: &Dict, tool: &'static Tool) -> R<Vec<Left>> {
    let now = time();
    left_with(c, tool, &Stones::load(tool, now), now)
}

fn left_with(c: &Dict, tool: &Tool, stones: &Stones, now: f64) -> R<Vec<Left>> {
    let kinds: Vec<_> = hubs()?.iter().map(|h| h.kind).collect();
    let _using = Using::tool(tool);
    Ok(left_of(c, tool, &CostView::new(c, now, &kinds), stones))
}

/// 标记的时候说不出是哪个 Team 给的、现在说得出来了的账号：封号记录、标记里补上，接着就传给那个 Team 的别的设备（sync.rs 每次同步以前看一遍）。
/// 没有这样的记录、标记时不读别的
pub fn settle_teams() -> R<()> {
    let tool = claude();
    if !any_without_team(&load_local(), tool.name) {
        return Ok(());
    }
    // 设置读不出来：移出的时候记着的是哪个 Team 看不到，这一轮不补
    let Some(c) = load_quiet(&CFG).and_then(|c| c.as_dict()) else { return Ok(()) };
    let (salts, _using) = (Salts::load(), Using::tool(tool));
    let mut known = Vec::new();
    for x in left_accounts(&c, tool)? {
        known.push(salts.target(tool.name, &x.email, x.team.as_deref()));
    }
    // 标记的时候还不是、后来 Team 也给了的
    for (email, tid) in policy_sources(tool).items() {
        known.push(salts.target(tool.name, &email, tid.as_str()));
    }
    known.retain(|x| x.given());
    fill_teams(tool.name, &known)
}

/// `cca risk banned|unban` 后面写的是哪个不在账号表里了的账号：邮箱、账号目录名、原来的别名（不分大小写）。别名会换给别的账号用，
/// 几个账号叫过同一个名字时说不准：给出来的不止一个
pub fn left_named(c: &Dict, tool: &'static Tool, who: &str) -> R<Vec<Left>> {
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
    Stones::load(tool, now).of(email, now).0.is_some()
}

/// 认不出是哪个账号的封号记录（Team 里别的设备标记的、这台设备没有的账号）的编号
pub fn strangers(c: &Dict, tool: &'static Tool) -> R<Vec<String>> {
    let now = time();
    let Some(table) = table_quiet(tool) else { return Ok(Vec::new()) }; // 读不出账号表：说不准哪些是不认识的
    let mut stones = Stones::load(tool, now);
    for (k, v) in table.items() {
        if !is_api(&v) {
            stones.of(&who_of(&k, tool), now);
        }
    }
    for x in left_with(c, tool, &stones, now)? {
        stones.of(&x.email, now);
    }
    Ok(stones.rest(now).into_iter().map(|(b, _)| b.id).collect())
}

/// 账号表里的账号照什么认：邮箱（小写），没有邮箱的是账号目录名
pub fn who_of(key: &str, tool: &Tool) -> String {
    Some(parse_key(key).1.to_lowercase()).filter(|e| !e.is_empty()).unwrap_or_else(|| acct_id(key, tool))
}

/// 来源算哪一组（SOURCE_GROUPS）
fn source_group(source: &'static str) -> &'static str {
    if source.is_empty() {
        UNKNOWN
    } else {
        source
    }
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

/// `cca risk cemetery [--json]`（bash 看过输出是终端才另带 --color）
pub fn cmd_risk_cemetery(args: &[String]) -> R<()> {
    const USE: &str = "用法：cca risk cemetery [--json]";
    if t().kind != Kind::Claude {
        let msg = "Claude 墓碑只统计 Claude 账号";
        fail_event("unsupported", msg);
        return die(format!("{msg}：cca risk cemetery"));
    }
    let (mut as_json, mut color) = (false, false);
    for a in args {
        match a.as_str() {
            "--json" => as_json = true,
            "--color" => color = true,
            _ => return super::no("bad_args", USE),
        }
    }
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
    for line in show::page(&doc, Paint::of(color))? {
        out!("{line}");
    }
    Ok(())
}

/// `_gui state` 顶层的 cemetery（PROTOCOL 2.2）。c 是 config.json 的内容，cv 是这一次读好的折合金额
pub fn build_claude_cemetery(c: &Dict, cv: &CostView, now: f64) -> Dict {
    let tool = claude();
    let _using = Using::tool(tool);
    let mut stones = Stones::load(tool, now);
    // 不在用了的：人标的套餐盖过记下的（记下的可能是升级以前的）
    let plan_for = |mark: &Mark, known: Plan| Plan::marked(mark.plan).unwrap_or(known);
    let mut active: Vec<Active> = Vec::new();
    let (mut tombs, mut retired): (Vec<Gone>, Vec<Gone>) = (Vec::new(), Vec::new());

    // 封了的：用量照现在统计到的和标记的时候记下的挑多的那一份，时间照两份里更早、更晚的
    let fallen = |b: Banned, mark: Mark, who: Who, plan: Plan, node: String, live: Used| {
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
            team_open: who.team_open,
            status: "banned",
            name,
            email: who.email,
            plan: plan_for(&mark, if plan.name.is_empty() { b.plan } else { plan }),
            source: mark.source,
            nodes,
            reason: b.reason,
            own_id: b.own_id,
            protected: b.protected,
            used: Used { micro, requests, first, last },
            end: Some(last.unwrap_or(b.at)),
        }
    };

    // 账号表里的
    for (k, v) in table_quiet(tool).unwrap_or_default().items() {
        if is_api(&v) {
            continue;
        }
        let (id, email) = (acct_id(&k, tool), parse_key(&k).1.to_lowercase());
        let used = Used::of(cv, tool, &email, &id, now);
        let (plan, node) = (plan_of(tool, &k), node_of(&v).to_string());
        let (banned, mark) = stones.of(&who_of(&k, tool), now);
        if let Some(b) = banned {
            let who = Who { id, key: Some(k.to_string()), name: name_of(&k), email, ..Default::default() };
            tombs.push(fallen(b, mark, who, plan, node, used));
            continue;
        }
        active.push(Active {
            key: k.to_string(),
            name: name_of(&k),
            email,
            // 在用的照官方的，说不出来（没登录过）才看人标的
            plan: if plan.name.is_empty() { plan_for(&mark, plan) } else { plan },
            source: mark.source,
            node,
            age: life(used.first, now),
            used,
        });
    }

    // 不在账号表里了的
    let mut names: Option<HashMap<String, String>> = None;
    for x in left_of(c, tool, cv, &stones) {
        let name = x.name().to_string();
        let Left { id, email, node, team, team_open, kept, .. } = x;
        // 登录信息还留着的（移出的），套餐照它那一份
        let plan = if kept {
            peek_plan(&path::join_all(&[&tool.sroot, "accounts", &id, "claude", ".claude.json"]))
        } else {
            Default::default()
        };
        let used = Used::of(cv, tool, &email, &id, now);
        let (banned, mark) = stones.of(&email, now);
        if let Some(b) = banned {
            tombs.push(fallen(b, mark, Who { id, key: None, team, team_open, name, email }, plan, node, used));
            continue;
        }
        // 人选的那个不写在原因里：旁边有它的标记，移出的时候也不是它不再分配的
        let team_name = team.as_ref().filter(|_| !team_open).and_then(|tid| {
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
            team_open,
            status,
            name,
            email,
            plan: plan_for(&mark, plan),
            source: mark.source,
            nodes: if node.is_empty() { Vec::new() } else { vec![node] },
            reason,
            own_id: None,
            protected: false,
            end: used.last,
            used,
        });
    }

    // 不认识的账号的封号记录（Team 里别的设备标记的、这台设备没有的账号）：只有记录里遮过的叫法，说不出用了多久、花了多少
    for (b, mark) in stones.rest(now) {
        let id = b.id.clone();
        let name =
            if b.hint.is_empty() { format!("封号记录 #{}", id.chars().take(8).collect::<String>()) } else { b.hint.clone() };
        let who = Who { id, name, ..Default::default() };
        tombs.push(fallen(b, mark, who, Plan::default(), String::new(), Used::default()));
    }

    // 不在用了的照最后的时间，新的在前（没有时间的在最后）；在用的照用了多久，久的在前（没用过的在最后）
    let recent = |a: &Gone, b: &Gone| {
        b.end.partial_cmp(&a.end).unwrap_or(Ordering::Equal).then_with(|| a.name.cmp(&b.name)).then_with(|| a.id.cmp(&b.id))
    };
    tombs.sort_by(recent);
    retired.sort_by(recent);
    active.sort_by(|a, b| b.age.cmp(&a.age).then_with(|| a.name.cmp(&b.name)).then_with(|| a.key.cmp(&b.key)));
    let doc = summary(&active, &tombs, &retired, cv.on);
    // 能选的 Team（team_markable 的那些账号）
    let teams = stones.teams.iter().map(|(id, name)| V::Dict(dict! { "id" => id.as_str(), "name" => name.as_str() }));
    doc.set("teams", teams.collect::<Vec<V>>());
    doc
}

/// 几个账号合起来的统计：全部的，或者按套餐、来源分出来的一组
struct Tally {
    /// 在用、已封号、已移出或删除的各几个
    n: (usize, usize, usize),
    /// 封了的用了多久，从短到长（说不出的不在里面）
    dead: Vec<i64>,
    /// 每个账号观察到用了多久、是不是封了：没封的（在用、移出、删除）只知道至少能用这么久
    seen: Vec<(i64, bool)>,
    /// 封了的一共花了多少，其中有用量记录的几个
    total: Used,
    spent: usize,
}

impl Tally {
    fn of(active: &[&Active], tombs: &[&Gone], retired: &[&Gone]) -> Tally {
        let mut dead: Vec<i64> = tombs.iter().filter_map(|g| g.life()).collect();
        dead.sort_unstable();
        let mut seen: Vec<(i64, bool)> = dead.iter().map(|s| (*s, true)).collect();
        seen.extend(active.iter().filter_map(|a| a.age).chain(retired.iter().filter_map(|g| g.life())).map(|s| (s, false)));
        let total = tombs.iter().fold(Used::default(), |mut all, g| {
            all.micro += g.used.micro;
            all.requests += g.used.requests;
            all
        });
        let spent = tombs.iter().filter(|g| g.used.requests > 0).count();
        Tally { n: (active.len(), tombs.len(), retired.len()), dead, seen, total, spent }
    }

    /// 全部的和每一组都是这几样（App 选中一组时，整页的数字跟着换）
    fn doc(&self, cost: bool) -> Dict {
        let survival = |days: i64| kaplan_meier_pct(&self.seen, days * DAY).map_or(V::None, V::Float);
        let dead = &self.dead;
        let early = dead.iter().filter(|s| **s < EARLY).count();
        let median = match dead.len() {
            0 => V::None,
            n if n % 2 == 1 => V::Int(dead[n / 2]),
            n => V::Int((dead[n / 2 - 1] + dead[n / 2]) / 2),
        };
        let curve = kaplan_meier(&self.seen);
        dict! {
            "total_accounts" => (self.n.0 + self.n.1 + self.n.2) as i64,
            "active_accounts" => self.n.0 as i64,
            "banned_accounts" => self.n.1 as i64,
            "retired_accounts" => self.n.2 as i64,
            // 已封号里说不出用了多久的：下面几项都没算它们
            "unknown_accounts" => (self.n.1 - dead.len()) as i64,
            "early_accounts" => early as i64,
            "early_pct" => pct(early, dead.len()),
            "survival_48h_pct" => survival(2),
            "survival_7d_pct" => survival(7),
            "survival_14d_pct" => survival(14),
            "survival_30d_pct" => survival(30),
            "curve" => curve.iter().map(|(s, p)| V::Dict(dict! { "secs" => *s, "pct" => percent(*p) })).collect::<Vec<V>>(),
            "median_lifespan_secs" => median,
            "shortest_lifespan_secs" => dead.first().map_or(V::None, |s| V::Int(*s)),
            "longest_lifespan_secs" => dead.last().map_or(V::None, |s| V::Int(*s)),
            "banned_usd" => amount(&self.total, cost),
            // 平均只算有用量记录的那几个
            "banned_average_usd" => if cost && self.spent > 0 { V::Float(usd(self.total.micro / self.spent as i128)) } else { V::None },
            "banned_requests" => count(&self.total, cost),
        }
    }
}

/// 三类账号的各项统计和明细
fn summary(active: &[Active], tombs: &[Gone], retired: &[Gone], cost: bool) -> Dict {
    // 挑出一组的那些再统计；id 是 None 的是全部
    let tally = |id: Option<&str>, of_active: fn(&Active) -> &'static str, of_gone: fn(&Gone) -> &'static str| {
        let mine = |group: &'static str| id.is_none_or(|id| id == group);
        let (a, t, r): (Vec<&Active>, Vec<&Gone>, Vec<&Gone>) = (
            active.iter().filter(|x| mine(of_active(x))).collect(),
            tombs.iter().filter(|x| mine(of_gone(x))).collect(),
            retired.iter().filter(|x| mine(of_gone(x))).collect(),
        );
        Tally::of(&a, &t, &r)
    };
    // 分成几组：头几个（keep）一直列着，别的有账号才列
    let split =
        |groups: &[(&str, &str)], keep: usize, of_active: fn(&Active) -> &'static str, of_gone: fn(&Gone) -> &'static str| {
            let all = groups.iter().enumerate().map(|(i, (id, label))| (i, *id, *label, tally(Some(*id), of_active, of_gone)));
            let shown = all.filter(|(i, _, _, one)| *i < keep || one.n != (0, 0, 0));
            shown
                .map(|(_, id, label, one)| {
                    let d = dict! { "id" => id, "label" => label };
                    d.update(&one.doc(cost));
                    V::Dict(d)
                })
                .collect::<Vec<V>>()
        };
    let (by_plan, by_source): (fn(&Active) -> &'static str, fn(&Active) -> &'static str) =
        (|a| a.plan.group(), |a| source_group(a.source));
    let all = tally(None, by_plan, |g| g.plan.group());
    let alive: Vec<i64> = active.iter().filter_map(|a| a.age).collect();
    let within = |list: &[i64], from: i64, to: i64| list.iter().filter(|s| (from..to).contains(s)).count() as i64;
    let docs = |list: &[Gone]| List::from_vec(list.iter().map(|g| V::Dict(g.doc(cost))).collect());
    let out = all.doc(cost);
    out.update(&dict! {
        "buckets" => SPANS
            .iter()
            .map(|(id, label, from, to)| {
                V::Dict(dict! {
                    "id" => *id, "label" => *label, "banned" => within(&all.dead, *from, *to), "active" => within(&alive, *from, *to),
                })
            })
            .collect::<Vec<V>>(),
        "by_plan" => split(&PLAN_GROUPS, 3, by_plan, |g| g.plan.group()),
        "by_source" => split(&SOURCE_GROUPS, 2, by_source, |g| source_group(g.source)),
        "active" => active.iter().map(|a| V::Dict(a.doc(cost))).collect::<Vec<V>>(),
        "tombs" => docs(tombs),
        "retired" => docs(retired),
    });
    out
}

/// 乘积极限法（Kaplan–Meier）的整条曲线：每次有账号被封的时候 (用了多久, 从那以后还剩几成)，照先后。samples 是 (用了多久, 是不是封了)；
/// 没封的只算到它用过的那么久（右删失）
fn kaplan_meier(samples: &[(i64, bool)]) -> Vec<(i64, f64)> {
    let mut times: Vec<i64> = samples.iter().filter(|(_, banned)| *banned).map(|(s, _)| *s).collect();
    times.sort_unstable();
    times.dedup();
    let mut left = 1.0;
    let one = |at: i64| {
        let risk = samples.iter().filter(|(s, _)| *s >= at).count();
        let died = samples.iter().filter(|(s, banned)| *banned && *s == at).count();
        left *= (risk - died) as f64 / risk as f64;
        (at, left)
    };
    times.into_iter().map(one).collect()
}

/// 用满 horizon 秒还没被封的占百分之几（0～100，一位小数）。没有一个账号用到过 horizon、又没有全部被封时说不准：None（不虚报 100%）
fn kaplan_meier_pct(samples: &[(i64, bool)], horizon: i64) -> Option<f64> {
    let reached = samples.iter().any(|(s, _)| *s >= horizon);
    let all_banned = !samples.is_empty() && samples.iter().all(|(_, banned)| *banned);
    if !reached && !all_banned {
        return None;
    }
    Some(percent(kaplan_meier(samples).iter().take_while(|(s, _)| *s <= horizon).last().map_or(1.0, |(_, left)| *left)))
}

/// 几成写成百分之几（一位小数）
fn percent(part: f64) -> f64 {
    (part * 1000.0).round() / 10.0
}

/// 账号表里的账号的套餐，和账号页一样；看不出来是空的
fn plan_of(tool: &Tool, key: &str) -> Plan {
    let sub = usage_cached(key).ok().flatten().and_then(|u| u.rl.get("plan")).filter(|p| p.truthy()).unwrap_or(V::None);
    Plan::named(tool.plan(key, &sub).unwrap_or_default(), tool.plan_tier(key, &sub).unwrap_or_default())
}

/// 说得出是什么套餐的账号（在用的照官方的账号信息）不用人标：`cca risk mark` 用它
pub fn plan_known(tool: &Tool, key: &str) -> bool {
    !plan_of(tool, key).name.is_empty()
}

/// 不在账号表里、登录信息还留着的账号的套餐：照它的 `.claude.json`
fn peek_plan(file: &str) -> Plan {
    let oa = read_text(file).ok().and_then(|raw| oauth_peek(&raw)).unwrap_or_default();
    Plan::named(plan_label(&oa, &V::None), claude_plan_tier(&oa, &V::None))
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
            team_open: false,
            status,
            name: "甲".into(),
            email: String::new(),
            plan: Default::default(),
            source: "",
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
            source: "",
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
        // 整条曲线：每次有账号被封掉一级，照先后；同时封了两个的是一级
        assert_eq!(kaplan_meier(&samples), [(10 * HOUR, 0.75), (5 * DAY, 0.375)]);
        assert_eq!(kaplan_meier(&[(DAY, true), (DAY, true), (2 * DAY, false), (2 * DAY, false)]), [(DAY, 0.5)]);
        assert!(kaplan_meier(&fresh).is_empty());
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
    fn plans_fall_into_groups() {
        let of = |name: &str, tier: &str| Plan::named(name.to_string(), tier).group();
        for (name, tier, group) in [
            ("", "", UNKNOWN),
            ("—", "", UNKNOWN),
            ("Pro", "standard", "pro"),
            ("Claude Pro", "standard", "pro"),
            ("Max", "advanced", "max"),
            ("Max 5x", "advanced", "max"),
            ("Max 20x", "premium", "ultra"),
            ("Ultra", "premium", "ultra"),
            ("Free", "entry", "other"),
            ("Team", "standard", "other"),
        ] {
            assert_eq!(of(name, tier), group, "{name} {tier}");
        }
        for (id, label) in PLAN.values {
            let plan = Plan::marked(id).unwrap();
            assert_eq!((plan.name.as_str(), plan.group(), plan.marked), (*label, *id, true), "人标的");
        }
        assert!(Plan::marked("").is_none() && Plan::marked("other").is_none());
    }

    #[test]
    fn groups_by_plan_and_by_source() {
        // 封了的：Max 自养 1 天、Max 外采 10 天、Pro 没标来源 3 天、一个什么都不知道的；在用的：Ultra 自养 40 天；移出的：Team 外采 5 天
        let marked = |id: &str| Plan::marked(id).unwrap();
        let ban = |days: i64, plan: &str, source: &'static str| Gone {
            plan: marked(plan),
            source,
            ..gone("banned", Some(days * DAY), days as i128)
        };
        let team = Plan::named("Team".to_string(), "standard");
        let doc = summary(
            &[Active { plan: marked("ultra"), source: "own", ..alive(Some(40 * DAY)) }],
            &[ban(1, "max", "own"), ban(10, "max", "bought"), ban(3, "pro", ""), gone("banned", None, 0)],
            &[Gone { plan: team, source: "bought", ..gone("parked", Some(5 * DAY), 2) }],
            true,
        );
        let groups =
            |doc: &Dict, k: &str| -> Vec<Dict> { doc.list(k).unwrap().items().iter().map(|g| g.as_dict().unwrap()).collect() };
        let ids = |doc: &Dict, k: &str| groups(doc, k).iter().map(|g| g.str("id").unwrap().to_string()).collect::<Vec<_>>();
        let n = |g: &Dict, k: &str| g.get(k).and_then(|v| v.as_num());
        assert_eq!(ids(&doc, "by_plan"), ["pro", "max", "ultra", "other", "unknown"]);
        assert_eq!(ids(&doc, "by_source"), ["own", "bought", "unknown"]);
        // 每个账号正好在一组里；每一组和全部的是同样的几项
        for k in ["by_plan", "by_source"] {
            for x in
                ["total_accounts", "active_accounts", "banned_accounts", "retired_accounts", "unknown_accounts", "banned_requests"]
            {
                assert_eq!(groups(&doc, k).iter().filter_map(|g| n(g, x)).sum::<f64>(), n(&doc, x).unwrap(), "{k} {x}");
            }
            for g in groups(&doc, k) {
                let same = |k: &str| k == "id" || k == "label" || doc.get(k).is_some();
                assert!(g.keys().iter().all(|k| same(k)) && g.len() == 20, "{:?}", g.keys());
            }
        }
        let max = &groups(&doc, "by_plan")[1];
        assert_eq!(
            (n(max, "total_accounts"), n(max, "early_pct"), n(max, "median_lifespan_secs")),
            (Some(2.0), Some(50.0), Some(5.5 * DAY as f64))
        );
        assert_eq!(
            (n(max, "survival_48h_pct"), n(max, "survival_7d_pct"), n(max, "survival_30d_pct")),
            (Some(50.0), Some(50.0), Some(0.0))
        );
        let step = |v: &V| v.as_dict().map(|d| (d.at("secs").as_int().unwrap(), d.at("pct").as_num().unwrap())).unwrap();
        assert_eq!(max.list("curve").unwrap().items().iter().map(step).collect::<Vec<_>>(), [(DAY, 50.0), (10 * DAY, 0.0)]);
        let ultra = &groups(&doc, "by_plan")[2];
        assert_eq!((n(ultra, "survival_30d_pct"), ultra.list("curve").unwrap().len()), (Some(100.0), 0));
        let own = &groups(&doc, "by_source")[0];
        assert_eq!(
            (n(own, "active_accounts"), n(own, "banned_accounts"), n(own, "survival_30d_pct")),
            (Some(1.0), Some(1.0), Some(50.0))
        );
        // 明细里各写着是哪一组的
        let first = |k: &str| doc.list(k).unwrap().items()[0].as_dict().unwrap();
        let of = |d: Dict| {
            (d.str("plan_group").unwrap().to_string(), d.str("source").unwrap().to_string(), d.at("plan_marked").truthy())
        };
        assert_eq!(of(first("active")), ("ultra".into(), "own".into(), true));
        assert_eq!(of(first("retired")), ("other".into(), "bought".into(), false));
        // 没有账号的组：头几个照样列着，「其他套餐」「没标记」不列
        let few = summary(&[Active { plan: marked("pro"), source: "own", ..alive(Some(DAY)) }], &[], &[], true);
        assert_eq!(
            (ids(&few, "by_plan"), ids(&few, "by_source")),
            (vec!["pro".into(), "max".into(), "ultra".into()], vec!["own".into(), "bought".into()])
        );
        assert!(matches!(groups(&few, "by_plan")[1].at("survival_48h_pct"), V::None), "没有账号的说不准，不是 0");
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
    fn records_of_an_unknown_account_are_one_grave() {
        // 这台设备没有过的账号，两台设备各标记了一次（一次正式的，一次删掉以后补的）：照摘要合成一个；说不出是谁的各算各的
        let stone = |id: &str, th: &str, at: f64, late: bool| {
            let tb = dict! { "id" => id, "tool" => "claude", "hint" => id, "late" => late };
            if !th.is_empty() {
                tb.set("acct_th", th);
            }
            Stone { tb, own: false, at }
        };
        let (now, day) = (100.0 * DAY as f64, DAY as f64);
        let mut stones = Stones {
            list: vec![
                stone("a1", "aa", 90.0 * day, true),
                stone("b1", "", 91.0 * day, false),
                stone("a2", "aa", 92.0 * day, false),
                stone("b2", "", 93.0 * day, false),
                stone("cc", "cc", 94.0 * day, false),
            ],
            taken: HashSet::new(),
            tool: claude(),
            marks: Marks::new(&Dict::new(), &[], "claude", now),
            salts: None,
            teams: Vec::new(),
        };
        let seen = |s: &Stones| -> Vec<(String, bool)> { s.rest(now).into_iter().map(|(b, _)| (b.id, b.protected)).collect() };
        let one = |id: &str| (id.to_string(), true);
        assert_eq!(seen(&stones), [one("a1"), one("b1"), one("b2"), one("cc")], "保护期照正式的那一条");
        stones.taken.insert(4);
        assert_eq!(seen(&stones).len(), 3, "认出来了的不在里面");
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
