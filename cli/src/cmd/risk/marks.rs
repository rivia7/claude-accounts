//! 手动标记（`cca risk mark`、「Claude 墓碑」页上每个账号后面的「套餐」「来源」）：cca 自己看不出来、只能由人说的两样，
//! 「Claude 墓碑」照它们分开对比（cemetery.rs 的 by_plan、by_source）：
//! - 套餐（pro / max / ultra）：账号删掉以后登录信息没了，说不出它当时是什么套餐。在用的照官方的账号信息，不看标记；
//! - 来源（own 自养 / bought 外采）：在用的也能标，不然那一组的存活率只算得到被封的。
//!
//! 存在 `~/.cca/risk/local.json` 的 `marks` 里，一个账号一条：`{"tool", "acct_h", "acct_th", "team", "plan", "plan_at", "source", "source_at"}`，
//! 和封号记录一样只有摘要，没有邮箱。每一项各记着什么时候标的，哪台设备上标得晚就照哪台的；清掉也是一次标记（值是空的），不然别的设备上的
//! 旧标记又回来了。
//!
//! 给这个账号的 Team 的别的设备也收得到（sync.rs 的墓碑槽里的 `marks`，没有 `acct_h`、`team`；旧版 cca 不看它）。收到的和以前收到的合起来存在
//! `team.<tid>.remote.json`，再往外传时带上：换了电脑、那台设备不在 Team 里了，标记也还在。

use super::digest::{account_digest, local_salt, risk_dir};
use super::store::{load_local, mutate_local};
use crate::cmd::hub::{hubs, Hub};
use crate::dict;
use crate::py::fs::load_quiet;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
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
    teams: Vec<String>,
}

impl Ident {
    /// 一条封号记录、一条标记说的是不是它
    pub fn is(&self, e: &Dict) -> bool {
        self.here.as_deref().is_some_and(|h| e.str("acct_h").as_deref() == Some(h))
            || e.str("acct_th").is_some_and(|h| self.teams.iter().any(|x| **x == *h))
    }

    /// 只有封号记录、不知道是哪个账号的：照记录里的摘要认
    pub fn of_record(tb: &Dict) -> Ident {
        let text = |k: &str| tb.str(k).map(|s| s.to_string()).filter(|s| !s.is_empty());
        Ident { here: text("acct_h"), teams: text("acct_th").into_iter().collect() }
    }
}

/// 认账号要的盐：这台设备的、各个 Team 的
pub struct Salts {
    here: String,
    teams: Vec<String>,
}

impl Salts {
    pub fn load() -> Salts {
        let teams = hubs().unwrap_or_default().iter().map(Hub::salt).filter(|s| !s.is_empty()).collect();
        Salts { here: local_salt(), teams }
    }

    /// 这个账号（邮箱小写，没有邮箱的是账号目录名）
    pub fn ident(&self, tool: &str, who: &str) -> Ident {
        Ident {
            here: account_digest(&self.here, tool, who),
            teams: self.teams.iter().filter_map(|s| account_digest(s, tool, who)).collect(),
        }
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
    pub fn load(local: &Dict, tool: &str, now: f64) -> Marks {
        let mut list = entries(local);
        for h in hubs().unwrap_or_default() {
            let file = path::join(&risk_dir(), &h.kind.file("remote.json"));
            list.extend(load_quiet(&file).and_then(|v| v.as_dict()).map(|d| entries(&d)).unwrap_or_default());
        }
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
}

fn entries(doc: &Dict) -> Vec<Dict> {
    doc.list("marks").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).collect()
}

/// 要标的那个账号
pub struct Target {
    who: Ident,
    /// 给过它的 Team（编号）和照它的盐算的摘要：别的设备照它收
    team: Option<(String, String)>,
}

impl Target {
    /// 一个账号（邮箱小写，没有邮箱的是账号目录名），hub 是给它的那个 Team 的
    pub fn account(tool: &str, who: &str, hub: Option<&Hub>) -> Target {
        let team = hub.and_then(|h| Some((h.kind.team(), account_digest(&h.salt(), tool, who)?)));
        Target { who: Salts::load().ident(tool, who), team }
    }

    /// 只有封号记录、不知道是哪个账号的；tid 是记录从哪个 Team 来的（编号）
    pub fn record(tb: &Dict, tid: Option<String>) -> Target {
        Target { who: Ident::of_record(tb), team: tid.zip(tb.str("acct_th").map(|h| h.to_string())).filter(|(_, h)| !h.is_empty()) }
    }
}

/// 记下一个账号的标记；changes：哪一项标成什么（空的是清掉）
pub fn set(tool: &str, target: &Target, changes: &[(&Item, &str)]) -> R<()> {
    let seen = Marks::load(&load_local(), tool, time());
    mutate_local(|d, now| {
        let mut all = entries(d);
        let old = all.iter().position(|e| e.str("tool").as_deref() == Some(tool) && target.who.is(e));
        let e = old.map(|i| all.remove(i)).unwrap_or_default();
        e.set("tool", tool);
        if let Some(h) = &target.who.here {
            e.set("acct_h", h.as_str());
        }
        if let Some((tid, th)) = &target.team {
            e.set("team", tid.as_str());
            e.set("acct_th", th.as_str());
        }
        for (item, value) in changes {
            // 总比看到过的晚一点：几台设备的时间差几分钟，刚标的也算数
            let last = item.newest(seen.list.iter().filter(|x| target.who.is(x)), now).0;
            e.set(item.key, *value);
            e.set(item.at, now.max(last + 0.001));
        }
        all.push(e);
        d.set("marks", listed(all));
        prune(d);
    })?;
    super::sync::sync_kick(true);
    crate::cmd::remote::status_kick();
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
        Ident { here: None, teams: vec![th.to_string()] }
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
    fn the_oldest_marks_go_first() {
        let d = doc((0..MARKS_MAX + 3).map(|i| mark(&format!("{i:04}"), &Dict::new())).collect());
        prune(&d);
        let left = entries(&d);
        assert_eq!((left.len(), left[0].str("acct_th").as_deref()), (MARKS_MAX, Some("0003")));
    }
}
