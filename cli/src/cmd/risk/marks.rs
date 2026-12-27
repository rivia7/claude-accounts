//! 手动标记（`cca risk mark`、「Claude 墓碑」页上每个账号后面的「套餐」「来源」）：cca 自己看不出来、只能由人说的两样，
//! 「Claude 墓碑」照它们分开对比（cemetery.rs 的 by_plan、by_source）：
//! - 套餐（pro / max / ultra）：账号删掉以后登录信息没了，说不出它当时是什么套餐。在用的照官方的账号信息，不看标记；
//! - 来源（own 自养 / bought 外采）：在用的也能标，不然那一组的存活率只算得到被封的。
//!
//! 存在 `~/.cca/risk/local.json` 的 `marks` 里，一个账号一条：`{"tool", "acct_h", "acct_th", "team", "team_at", "plan", "plan_at", "source",
//! "source_at"}`，和封号记录一样只有摘要，没有邮箱。每一项各记着什么时候标的，哪台设备上标得晚就照哪台的；清掉也是一次标记（值是空的），不然
//! 别的设备上的旧标记又回来了。别的设备上它自己的账号，传来的封号记录里没有摘要：照那条记录的编号记（`tomb`），只在这台设备上管用。
//!
//! 给这个账号的 Team 的别的设备也收得到（sync.rs 的墓碑槽里的 `marks`，没有 `acct_h`、`team`；旧版 cca 不看它）。收到的和以前收到的合起来存在
//! `team.<tid>.remote.json`，再往外传时带上：换了电脑、那台设备不在 Team 里了，标记也还在。
//!
//! 是哪个 Team 给的（`team` 是编号）cca 多半自己知道（cemetery.rs 的 left_of）；删掉以后说不出来的能由人选（[`set_team`]，`cca risk mark <账号>
//! team …`），选了封号记录、套餐和来源就跟着传给那个 Team。人选过的记着 `team_at`（清掉了的只有它、没有 `team`），只留在这台设备上：别的设备
//! 收到封号记录、标记，照摘要就认得出是哪个 Team 的（[`Marks::team_in`]），不用再选一次。这台设备上从来没有的账号（只有别的设备标记的封号记录）
//! 照记录看（store.rs 的 giver），看不出来的标记只留在这台设备上。

use super::digest::{account_digest, local_salt};
use super::store::{follow_team, load_local, mutate_local, remote_docs};
use crate::cmd::hub::{hubs, Hub};
use crate::cmd::usage::dicts;
use crate::dict;
use crate::py::obj::{Dict, List, V};
use crate::py::time::time;
use crate::py::R;

/// 最多留几个账号的标记（和封号记录一样多）：再多的，标得最早的先不要
pub const MARKS_MAX: usize = 256;
/// 比现在晚这么多的不认：那台设备的时间不对，认了的话以后怎么改都盖不过它
const AHEAD: f64 = 86400.0;

/// 能标的一项
pub struct Item {
    pub key: &'static str,
    pub name: &'static str,
    /// 什么时候标的
    at: &'static str,
    /// (值, 叫法)
    pub values: &'static [(&'static str, &'static str)],
}

pub const PLAN: Item =
    Item { key: "plan", name: "套餐", at: "plan_at", values: &[("pro", "Pro"), ("max", "Max"), ("ultra", "Ultra")] };
pub const SOURCE: Item =
    Item { key: "source", name: "来源", at: "source_at", values: &[("own", "自养"), ("bought", "外采")] };
pub const ITEMS: [&Item; 2] = [&PLAN, &SOURCE];

impl Item {
    /// 认得的值：命令行里写叫法（自养、Max）也行，不分大小写
    pub fn value(&self, said: &str) -> Option<&'static str> {
        self.values.iter().find(|(id, label)| said.eq_ignore_ascii_case(id) || said.eq_ignore_ascii_case(label)).map(|(id, _)| *id)
    }

    /// 给人看的叫法；没有标的是空的
    pub fn label(&self, value: &str) -> &'static str {
        self.values.iter().find(|(id, _)| *id == value).map_or("", |(_, label)| *label)
    }

    /// 几条里标得最晚的那一次：(什么时候, 标成什么；清掉了的、不认识的值是空的)
    fn newest<'a>(&self, list: impl Iterator<Item = &'a Dict>, now: f64) -> (f64, &'static str) {
        list.filter_map(|e| {
            let at = e.get(self.at).and_then(|v| v.as_num()).filter(|t| t.is_finite() && *t > 0.0 && *t <= now + AHEAD)?;
            Some((at, e.str(self.key).and_then(|v| self.value(&v)).unwrap_or("")))
        })
        .fold((0.0, ""), |best, x| if x.0 > best.0 { x } else { best })
    }
}

/// 一个账号怎么认：这台设备的盐算的摘要（acct_h）、各个 Team 的盐算的（acct_th；别的设备传来的只有它）
#[derive(Default)]
pub struct Ident {
    here: Option<String>,
    /// (Team 的编号, 摘要)
    teams: Vec<(String, String)>,
    /// 只有封号记录的：记录的编号
    tomb: Option<String>,
}

impl Ident {
    /// 一条封号记录、一条标记说的是不是它
    pub fn is(&self, e: &Dict) -> bool {
        let same = |mine: &Option<String>, k: &str| mine.as_deref().is_some_and(|x| e.str(k).as_deref() == Some(x));
        same(&self.here, "acct_h") || same(&self.tomb, "tomb") || self.team_in(e).is_some()
    }

    /// 在一条标记里写上照什么认它：这台设备算的摘要；没有的（只有别的设备标记的封号记录）照记录里的那个，那也没有的照记录的编号
    fn sign(&self, e: &Dict) {
        let th = self.teams.first().map(|(_, th)| th);
        let ways = [("acct_h", self.here.as_ref()), ("acct_th", th), ("tomb", self.tomb.as_ref())];
        if let Some((k, v)) = ways.into_iter().find_map(|(k, v)| Some((k, v?))) {
            e.set(k, v.as_str());
        }
    }

    /// 一条封号记录、一条标记说的是它，而且摘要是照哪个 Team 的盐算的：那个 Team 的编号（别的设备传来的里面没写是哪个 Team）
    pub fn team_in(&self, e: &Dict) -> Option<&str> {
        let th = e.str("acct_th")?;
        self.teams.iter().find(|(_, x)| **x == *th).map(|(tid, _)| tid.as_str())
    }

    /// 只有封号记录、不知道是哪个账号的：照记录里的摘要认
    pub fn of_record(tb: &Dict) -> Ident {
        let text = |k: &str| tb.str(k).map(|s| s.to_string()).filter(|s| !s.is_empty());
        let team = text("team").unwrap_or_default();
        Ident { here: text("acct_h"), teams: text("acct_th").map(|th| (team, th)).into_iter().collect(), tomb: text("id") }
    }
}

/// 认账号要的盐：这台设备的、各个 Team 的
pub struct Salts {
    here: String,
    /// (Team 的编号, 盐)，照加入的先后
    teams: Vec<(String, String)>,
}

impl Salts {
    pub fn load() -> Salts {
        Salts::of(&hubs().unwrap_or_default())
    }

    /// 同上，用得了的同步服务器（hub.rs 的 hubs()）已经读好了的
    pub fn of(hubs: &[Hub]) -> Salts {
        let teams = hubs.iter().map(|h| (h.kind.team(), h.salt())).filter(|(_, s)| !s.is_empty()).collect();
        Salts { here: local_salt(), teams }
    }

    /// 这个账号（邮箱小写，没有邮箱的是账号目录名）
    pub fn ident(&self, tool: &str, who: &str) -> Ident {
        Ident {
            here: account_digest(&self.here, tool, who),
            teams: self.teams.iter().filter_map(|(tid, s)| Some((tid.clone(), account_digest(s, tool, who)?))).collect(),
            tomb: None,
        }
    }

    /// 要标的一个账号；team 是给它的那个 Team（编号）
    pub fn target(&self, tool: &str, who: &str, team: Option<&str>) -> Target {
        let who = self.ident(tool, who);
        let team = who.teams.iter().find(|(tid, _)| Some(tid.as_str()) == team).cloned();
        Target { who, team }
    }
}

/// 一个账号标成了什么；没标的是空的
#[derive(Default, Debug, PartialEq)]
pub struct Mark {
    pub plan: &'static str,
    pub source: &'static str,
}

/// 一种工具的账号的标记：这台设备上标的，和经 Team 收到的
pub struct Marks {
    list: Vec<Dict>,
    now: f64,
}

impl Marks {
    /// local 是 local.json，docs 是经各个 Team 收到的（store.rs 的 remote_docs）
    pub fn new(local: &Dict, docs: &[Dict], tool: &str, now: f64) -> Marks {
        let mut list: Vec<Dict> = std::iter::once(local).chain(docs).flat_map(entries).collect();
        list.retain(|e| e.str("tool").as_deref() == Some(tool));
        Marks { list, now }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn of(&self, who: &Ident) -> Mark {
        let one = |item: &Item| item.newest(self.list.iter().filter(|e| who.is(e)), self.now).1;
        Mark { plan: one(&PLAN), source: one(&SOURCE) }
    }

    /// 人选的它是哪个 Team 给的（编号）：选了又清掉的是空的，没选过是 None
    pub fn team_picked(&self, who: &Ident) -> Option<String> {
        let e = self.list.iter().find(|e| e.has("team_at") && who.is(e))?;
        Some(e.str("team").map(|t| t.to_string()).unwrap_or_default())
    }

    /// 照标记看得出它是哪个 Team 给的（Ident::team_in）
    pub fn team_in(&self, who: &Ident) -> Option<String> {
        self.list.iter().find_map(|e| who.team_in(e)).map(str::to_string)
    }
}

fn entries(doc: &Dict) -> Vec<Dict> {
    dicts(doc, "marks")
}

/// 要标的那个账号
pub struct Target {
    who: Ident,
    /// 给过它的 Team（编号）和照它的盐算的摘要：别的设备照它收
    team: Option<(String, String)>,
}

impl Target {
    /// 一个账号（邮箱小写，没有邮箱的是账号目录名），team 是给它的那个 Team（编号）
    pub fn account(tool: &str, who: &str, team: Option<&str>) -> Target {
        Salts::load().target(tool, who, team)
    }

    /// 知道是哪个 Team 给的
    pub fn given(&self) -> bool {
        self.team.is_some()
    }

    /// 只有封号记录、不知道是哪个账号的；tid 是哪个 Team 给的（编号），看不出来是 None
    pub fn record(tb: &Dict, tid: Option<String>) -> Target {
        Target { who: Ident::of_record(tb), team: tid.zip(tb.str("acct_th").map(|h| h.to_string())).filter(|(_, h)| !h.is_empty()) }
    }
}

/// 记下一个账号的标记；changes：哪一项标成什么（空的是清掉）
pub fn set(tool: &str, target: &Target, changes: &[(&Item, &str)]) -> R<()> {
    let seen = Marks::new(&load_local(), &remote_docs(&hubs().unwrap_or_default()), tool, time());
    change(tool, target, |e, _, now| {
        // 不知道是哪个 Team 给的：以前记着的留着
        if target.given() {
            give(e, target.team.as_ref());
        }
        for (item, value) in changes {
            // 总比看到过的晚一点：几台设备的时间差几分钟，刚标的也算数
            let last = item.newest(seen.list.iter().filter(|x| target.who.is(x)), now).0;
            e.set(item.key, *value);
            e.set(item.at, now.max(last + 0.001));
        }
    })
}

/// 人选的：一个 cca 说不准是哪个 Team 给的账号（target.team 是选的那个；None 是清掉）。它的封号记录跟着改，以后传给那个 Team
pub fn set_team(tool: &str, target: &Target) -> R<()> {
    change(tool, target, |e, d, now| {
        give(e, target.team.as_ref());
        e.set("team_at", now);
        follow_team(d, tool, &target.who, target.team.as_ref(), now);
    })
}

/// 改一个账号的那一条标记（没有的新写一条；edit 收到的是它、整份 local.json、现在的时间），挪到最后；然后马上同步一次，手机上的重新放一次
fn change(tool: &str, target: &Target, edit: impl FnOnce(&Dict, &Dict, f64)) -> R<()> {
    mutate_local(|d, now| {
        let mut all = entries(d);
        let old = all.iter().position(|e| e.str("tool").as_deref() == Some(tool) && target.who.is(e));
        let e = old.map(|i| all.remove(i)).unwrap_or_default();
        e.set("tool", tool);
        target.who.sign(&e);
        edit(&e, d, now);
        all.push(e);
        d.set("marks", listed(all));
    })?;
    super::sync::changed();
    Ok(())
}

/// 一条封号记录、标记改成 team（编号、照它的盐算的摘要）给的；None 是哪个都不是
pub(super) fn give(e: &Dict, team: Option<&(String, String)>) {
    match team {
        Some((tid, th)) => {
            e.set("team", tid.as_str());
            e.set("acct_th", th.as_str());
        }
        None => {
            e.pop("team");
            e.pop("acct_th");
        }
    }
}

/// 还没写着是哪个 Team 给的那些封号记录、标记（标记的时候说不出来，或者就不是 Team 给的）
fn without_team(d: &Dict, tool: &str) -> Vec<Dict> {
    let mut all = [dicts(d, "tombstones"), entries(d)].concat();
    all.retain(|e| e.str("tool").as_deref() == Some(tool) && !e.truthy("team"));
    all
}

/// 有没有还没写着是哪个 Team 给的
pub fn any_without_team(d: &Dict, tool: &str) -> bool {
    !without_team(d, tool).is_empty()
}

/// 现在说得出是哪个 Team 给的了（known）的那些，封号记录、标记里补上。没有要补的不写文件
pub fn fill_teams(tool: &str, known: &[Target]) -> R<()> {
    let fill = |d: &Dict| -> usize {
        let hits = without_team(d, tool).into_iter().filter_map(|e| known.iter().find(|t| t.who.is(&e)).map(|t| (e, t)));
        hits.map(|(e, t)| give(&e, t.team.as_ref())).count()
    };
    if fill(&load_local()) > 0 {
        mutate_local(|d, _| {
            fill(d);
        })?;
    }
    Ok(())
}

/// local.json 里的只留最近标的 MARKS_MAX 个账号（标过的挪到最后）
pub fn prune(d: &Dict) {
    let mut all = entries(d);
    if all.len() > MARKS_MAX {
        d.set("marks", listed(all.split_off(all.len() - MARKS_MAX)));
    }
}

fn listed(all: Vec<Dict>) -> List {
    List::from_vec(all.into_iter().map(V::Dict).collect())
}

/// 传给一个 Team（编号）的别的设备的：这台设备上标的里它给的账号，和以前从它收到的（prev：那个 Team 的 remote.json）
pub fn outgoing(local: &Dict, prev: Option<&Dict>, team: &str, now: f64) -> List {
    let mine = entries(local).into_iter().filter(|e| e.str("team").as_deref() == Some(team));
    merged(mine.chain(prev.map(entries).unwrap_or_default()), now)
}

/// 从一个 Team 的别的设备收到的（docs：它们的墓碑槽），和以前收到的合起来：存进 remote.json 的那一份
pub fn incoming(docs: &[Dict], prev: Option<&Dict>, now: f64) -> List {
    merged(docs.iter().chain(prev).flat_map(entries), now)
}

/// 一个账号合成一条，每一项照标得最晚的；只有别的设备认得的那几样（照 Team 的盐算的摘要）
fn merged(list: impl Iterator<Item = Dict>, now: f64) -> List {
    let mut by: std::collections::BTreeMap<(String, String), Vec<Dict>> = Default::default();
    for e in list {
        let text = |k: &str| e.str(k).map(|s| s.to_string()).filter(|s| !s.is_empty() && s.len() <= 32);
        if let Some(who) = text("tool").zip(text("acct_th")) {
            by.entry(who).or_default().push(e);
        }
    }
    let mut all: Vec<(f64, Dict)> = Vec::new();
    for ((tool, th), es) in by {
        let (d, mut last) = (dict! { "tool" => tool, "acct_th" => th }, 0.0f64);
        for item in ITEMS {
            let (at, value) = item.newest(es.iter(), now);
            if at > 0.0 {
                d.set(item.key, value);
                d.set(item.at, at);
                last = last.max(at);
            }
        }
        if last > 0.0 {
            all.push((last, d));
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.truncate(MARKS_MAX);
    listed(all.into_iter().map(|(_, d)| d).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_800_000_000.0;

    fn mark(th: &str, more: &Dict) -> Dict {
        let d = dict! { "tool" => "claude", "acct_th" => th };
        d.update(more);
        d
    }

    fn ident(th: &str) -> Ident {
        Ident { teams: vec![("t1".to_string(), th.to_string())], ..Default::default() }
    }

    fn doc(list: Vec<Dict>) -> Dict {
        dict! { "marks" => listed(list) }
    }

    #[test]
    fn values_by_id_or_by_name() {
        assert_eq!((PLAN.value("ULTRA"), PLAN.value("Max"), PLAN.value("free")), (Some("ultra"), Some("max"), None));
        assert_eq!((SOURCE.value("自养"), SOURCE.value("bought"), SOURCE.value("")), (Some("own"), Some("bought"), None));
        assert_eq!((SOURCE.label("bought"), PLAN.label("max"), PLAN.label("")), ("外采", "Max", ""));
    }

    #[test]
    fn the_latest_mark_of_each_item_wins() {
        let a = mark("aa", &dict! { "plan" => "max", "plan_at" => 100.0, "source" => "own", "source_at" => 300.0 });
        let b = mark("aa", &dict! { "plan" => "ultra", "plan_at" => 200.0, "source" => "bought", "source_at" => 200.0 });
        let far = mark("aa", &dict! { "plan" => "pro", "plan_at" => NOW + 2.0 * AHEAD });
        let marks = |list: Vec<Dict>| Marks { list, now: NOW };
        let m = marks(vec![a.copy(), b.copy(), far, mark("bb", &dict! { "plan" => "pro", "plan_at" => 900.0 })]);
        assert_eq!(m.of(&ident("aa")), Mark { plan: "ultra", source: "own" }, "两样分开比，时间不对的不算");
        assert_eq!(m.of(&ident("cc")), Mark::default());
        // 清掉也是一次标记：比它早的不再算
        let cleared = mark("aa", &dict! { "plan" => "", "plan_at" => 400.0 });
        assert_eq!(marks(vec![a, cleared, b]).of(&ident("aa")), Mark { plan: "", source: "own" });
        // 不认识的值（以后的版本加的）当作没标
        assert_eq!(marks(vec![mark("aa", &dict! { "source" => "rented", "source_at" => 1.0 })]).of(&ident("aa")), Mark::default());
    }

    #[test]
    fn marks_travel_only_to_their_team_and_survive_a_lost_device() {
        let mine = |th: &str, team: &str, at: f64| {
            mark(th, &dict! { "acct_h" => "0011", "team" => team, "source" => "own", "source_at" => at })
        };
        let local = doc(vec![mine("aa", "t1", 10.0), mine("bb", "t2", 10.0), mine("cc", "", 10.0)]);
        let ths = |l: &List| -> Vec<String> {
            l.items().iter().map(|x| x.as_dict().unwrap().str("acct_th").unwrap().to_string()).collect()
        };
        let sent = outgoing(&local, None, "t1", NOW);
        assert_eq!(ths(&sent), ["aa"]);
        let one = sent.items()[0].as_dict().unwrap();
        for no in ["acct_h", "team", "plan", "plan_at"] {
            assert!(one.get(no).is_none(), "{no}");
        }
        // 收到的一头：和以前收到的合起来，再传时带上
        let before = doc(vec![
            mark("dd", &dict! { "plan" => "max", "plan_at" => 5.0 }),
            mark("aa", &dict! { "source" => "bought", "source_at" => 20.0 }),
        ]);
        let got = incoming(&[dict! { "marks" => sent }], Some(&before), NOW);
        assert_eq!(ths(&got), ["aa", "dd"], "新标的在前");
        let m = Marks { list: entries(&dict! { "marks" => got.clone() }), now: NOW };
        assert_eq!((m.of(&ident("aa")).source, m.of(&ident("dd")).plan), ("bought", "max"));
        assert_eq!(ths(&outgoing(&Dict::new(), Some(&dict! { "marks" => got }), "t1", NOW)), ["aa", "dd"]);
        // 坏的不要；太多的只留最近标的
        let bad = doc(vec![mark("", &dict! { "plan" => "max", "plan_at" => 5.0 }), mark("ee", &dict! { "plan" => "max" })]);
        assert!(incoming(&[bad], None, NOW).is_empty());
        let many: Vec<Dict> =
            (1..=MARKS_MAX + 9).map(|i| mark(&format!("{i:04}"), &dict! { "plan" => "pro", "plan_at" => i as f64 })).collect();
        let kept = incoming(&[doc(many)], None, NOW);
        assert_eq!((kept.len(), ths(&kept)[0].as_str()), (MARKS_MAX, "0265"));
    }

    #[test]
    fn the_team_a_person_picks() {
        let salts = Salts { here: "00".repeat(16), teams: vec![("t1".into(), "11".repeat(16)), ("t2".into(), "22".repeat(16))] };
        let who = salts.ident("claude", "one@example.com");
        let marks = |list: Vec<Dict>| Marks { list, now: NOW };
        let e = |team: Option<&str>| {
            let e = dict! { "tool" => "claude", "acct_h" => who.here.as_deref().unwrap() };
            give(&e, salts.target("claude", "one@example.com", team).team.as_ref());
            e
        };
        // 没标过的、cca 自己记下的：不是人选的，照摘要看得出是哪个 Team
        assert_eq!((marks(vec![]).team_picked(&who), marks(vec![]).team_in(&who)), (None, None));
        let told = marks(vec![mark("zz", &Dict::new()), e(Some("t2"))]);
        assert_eq!((told.team_picked(&who), told.team_in(&who).as_deref()), (None, Some("t2")));
        // 别的设备传来的只有摘要
        let far = mark(&who.teams[0].1, &dict! { "source" => "own", "source_at" => 1.0 });
        assert_eq!(marks(vec![far.copy()]).team_in(&who).as_deref(), Some("t1"));
        // 人选的；清掉了的也算选过：不再照别的设备的认
        let picked = e(Some("t2"));
        picked.set("team_at", 5.0);
        assert_eq!(marks(vec![far.copy(), picked]).team_picked(&who).as_deref(), Some("t2"));
        let cleared = e(None);
        cleared.set("team_at", 6.0);
        assert_eq!(marks(vec![far, cleared]).team_picked(&who).as_deref(), Some(""));
        assert!(!salts.target("claude", "one@example.com", Some("t9")).given(), "不在一起同步的 Team 选不了");
        // 选的 Team 只记在这台设备上
        let sent = outgoing(
            &doc(vec![mark("aa", &dict! { "team" => "t1", "team_at" => 5.0, "source" => "own", "source_at" => 5.0 })]),
            None,
            "t1",
            NOW,
        );
        let one = sent.items()[0].as_dict().unwrap();
        assert!(sent.len() == 1 && !one.has("team") && !one.has("team_at"));
    }

    #[test]
    fn marks_on_a_record_without_digests() {
        // 别的设备上它自己的账号：传来的记录里没有摘要，照记录的编号认，不传给哪个 Team
        let tb = |id: &str, th: &str| dict! { "id" => id, "tool" => "claude", "acct_th" => th };
        let signed = |tb: &Dict| {
            let e = dict! { "tool" => "claude", "source" => "own", "source_at" => 1.0 };
            Target::record(tb, None).who.sign(&e);
            e
        };
        let e = signed(&tb("r1", ""));
        assert!(e.str("tomb").as_deref() == Some("r1") && !e.has("acct_th") && !e.has("acct_h"));
        let marks = Marks { list: vec![e.clone()], now: NOW };
        let source = |tb: &Dict| marks.of(&Ident::of_record(tb)).source;
        assert_eq!((source(&tb("r1", "")), source(&tb("r2", "")), source(&tb("r2", "aa"))), ("own", "", ""));
        assert_eq!(source(&tb("r1", "aa")), "own", "那边后来知道了是哪个 Team 给的");
        assert!(outgoing(&doc(vec![e]), None, "t1", NOW).is_empty());
        // 有摘要、看不出是哪个 Team 给的：照摘要认（同一个账号的别的记录也认得），一样不传
        let e = signed(&tb("r1", "aa"));
        assert!(e.str("acct_th").as_deref() == Some("aa") && !e.has("tomb") && !e.has("team"));
        assert!(Ident::of_record(&tb("r2", "aa")).is(&e) && outgoing(&doc(vec![e]), None, "t1", NOW).is_empty());
    }

    #[test]
    fn entries_without_a_team() {
        let e = |tool: &str, team: &str| dict! { "tool" => tool, "acct_h" => "h1", "team" => team };
        let d = doc(vec![e("claude", ""), e("claude", "t1")]);
        d.set("tombstones", listed(vec![e("claude", ""), e("codex", ""), dict! { "tool" => "claude" }]));
        assert_eq!(without_team(&d, "claude").len(), 3);
        assert!(any_without_team(&d, "codex") && !any_without_team(&d, "agy") && !any_without_team(&Dict::new(), "claude"));
    }

    #[test]
    fn the_oldest_marks_go_first() {
        let d = doc((0..MARKS_MAX + 3).map(|i| mark(&format!("{i:04}"), &Dict::new())).collect());
        prune(&d);
        let left = entries(&d);
        assert_eq!((left.len(), left[0].str("acct_th").as_deref()), (MARKS_MAX, Some("0003")));
    }
}
