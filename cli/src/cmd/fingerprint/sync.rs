//! 平时和别的设备对一遍检测结果（docs/dev/fingerprint.md「同步」）。Team 给的账号，上次检测的结论、哪台设备正在检测都在那个 Team 的
//! 同步服务器上（limit.rs 的 `Rec`）；limit.rs 只在要检测的时候问它，平时靠这里：隔几分钟在后台对一遍（`sync_kick` 起的
//! `cca _fp-sync`），一台服务器一次问完它给的账号，挨个比：
//! - 服务器上的新：拿过来写进 fingerprint.json（`import`），App、手机照它换
//! - 这台设备上的新（检测完那一下没传成）：补传。只有查得了这个账号的设备（管理员设备）传
//! - 别的设备正在检测的记进 claims.json，检测完了去掉（_gui state 的 fingerprint_busy）
//! - 这台设备占着、其实没在检测的（检测到一半关机了）：放开
//!
//! 一轮最多两个请求（64 个账号以内），没有 Team 给的账号时一个都没有。

use super::lease::{other, team_name};
use super::limit::{
    env_secs, fetch, fp_file, import, local, member_of, note_claims, off, put_all, running_here, shared_by, summary_dict, Claim,
    Got, Last, Rec, Shared,
};
use crate::cmd::arity;
use crate::cmd::hub::{hubs, Hub};
use crate::cmd::presence::{flock, spawn_background};
use crate::core::base::CFG;
use crate::core::policy::policy_sources;
use crate::core::tool::{tools, Tool, Using};
use crate::py::fs;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::time::{sleep, time};
use crate::py::R;

/// 离上一轮不到这么久不再对（几处都会来起；App 开着账号页时一分钟来一次，要比它短）。CCA_FP_SYNC 只给测试用（EVERY_IDLE、AGAIN 也用它）
const GAP: f64 = 45.0;
/// 上报进程（设备统计：这台设备上开着 Team 的账号的会话时在）多久起一轮
pub const EVERY: f64 = 180.0;
/// 远程启动的后台进程多久起一轮：没开着 App、没有会话的电脑，手机上看到的靠它
const EVERY_IDLE: f64 = 600.0;
/// 检测完没传成时在后台接着传：每一次先隔这么久
const AGAIN: [f64; 5] = [5.0, 20.0, 60.0, 300.0, 900.0];
/// 一个请求最多等多久（秒）
const TIMEOUT: i64 = 15;
/// ~/.cca/fingerprint 里：{"tried": 上一轮什么时候开始的, "synced": 上次每台服务器都问到、放上去了的那一轮什么时候开始的, "failed": 上一轮
/// 没问到、没放成的 Team}。查「怎么没同步」看它
const FILE: &str = "sync.json";

fn state() -> Dict {
    fs::load_quiet(&fp_file(FILE)).and_then(|v| v.as_dict()).unwrap_or_default()
}

fn at(st: &Dict, k: &str) -> f64 {
    st.get(k).and_then(|v| v.as_num()).unwrap_or(0.0)
}

/// 离上一轮够久了（钟往回拨过的也算）
fn due(st: &Dict, now: f64) -> bool {
    !(0.0..env_secs("CCA_FP_SYNC", GAP)).contains(&(now - at(st, "tried")))
}

/// 远程启动的后台进程隔多久起一轮（EVERY_IDLE）
pub fn every_idle() -> f64 {
    env_secs("CCA_FP_SYNC", EVERY_IDLE)
}

/// 在后台对一遍（不到时候、这台设备不在哪个 Team 里就不起）。调它的：上报进程（EVERY 一次）、远程启动的后台进程（EVERY_IDLE 一次）、
/// `cca devices`（App 开着时一两分钟问一次，点开账号页马上问）、查完用量、会话结束、`cca ls` 和选账号的菜单（除了会话结束，都经 presence.rs 的
/// `records_kick`，和额度、账号风控的记录一起）。静默
pub fn sync_kick() {
    if off() || !due(&state(), time()) || hubs().unwrap_or_default().is_empty() {
        return;
    }
    spawn_background(&["_fp-sync"]);
}

/// 检测完的结论没传成（limit.rs 的 `finish`）：在后台接着传
pub(super) fn retry_kick() {
    if !off() {
        spawn_background(&["_fp-sync", "retry"]);
    }
}

/// `cca _fp-sync [retry]`（后台）：对一遍；retry 是有结论没传成，隔一会儿对一遍（AGAIN），传成了为止。出什么错都不说：下一轮再来
pub fn cmd_fp_sync(args: &[String]) -> R<()> {
    arity("cmd_fp_sync", args, 0, 1)?;
    if args.first().is_none_or(|a| a != "retry") {
        once(false);
        return Ok(());
    }
    let from = time();
    for wait in AGAIN {
        sleep(env_secs("CCA_FP_SYNC", wait));
        // 这一会儿里别处对过一遍、都成了：那一份也传上去了
        if at(&state(), "synced") > from || once(true) {
            break;
        }
    }
    Ok(())
}

/// 对一遍。同时只有一个；刚对过的（几处差不多同时起的）不再对，force 时照样对。对了、每台服务器都成了是 true
fn once(force: bool) -> bool {
    if !path::isfile(&CFG) {
        return true; // cca restore 过了：别把 ~/.cca 建回来
    }
    let _ = fs::makedirs(&path::dirname(&fp_file(FILE)));
    let Ok(lock) = std::fs::OpenOptions::new().append(true).create(true).open(fp_file("sync.lock")) else { return false };
    if !flock(&lock, libc::LOCK_EX | libc::LOCK_NB) {
        return false;
    }
    let (st, now) = (state(), time());
    if !force && !due(&st, now) {
        return false;
    }
    st.set("tried", now);
    save(&st);
    let (changed, failed) = round();
    if failed.is_empty() {
        st.set("synced", now);
        st.pop("failed");
    } else {
        st.set("failed", V::List(List::from_vec(failed.iter().map(|n| V::from(n.as_str())).collect())));
    }
    save(&st);
    if changed {
        crate::cmd::remote::status_kick(); // 手机上的账号跟着换（App 看着 fingerprint.json、claims.json）
    }
    failed.is_empty()
}

fn save(st: &Dict) {
    if path::isfile(&CFG) {
        let _ = fs::save_json(&fp_file(FILE), &V::Dict(st.clone()), Some(0o600), false);
    }
}

/// 要对的一个账号；checks：这台设备查得了它（不是那个 Team 的成员设备）
struct Item<'a> {
    tool: &'static Tool,
    key: String,
    s: Shared<'a>,
    checks: bool,
}

/// 三种工具的账号表里 Team 给的账号（这台设备上没登录的也要：账号页上一样看得到结论）
fn items(hs: &[Hub]) -> Vec<Item<'_>> {
    let mut out = Vec::new();
    for tool in tools() {
        let Some(table) = fs::load_quiet(&tool.table).and_then(|v| v.as_dict()) else { continue };
        let _using = Using::tool(tool);
        let src = policy_sources(tool);
        for (k, v) in table.items() {
            if let Some(s) = shared_by(hs, &src, tool, &k, &v) {
                out.push(Item { tool, key: k.to_string(), s, checks: member_of(&src, &k, &v).is_none() });
            }
        }
    }
    out
}

/// 对一轮：（这台设备上有没有变——结论、谁在检测，没问到、没放成的 Team）
fn round() -> (bool, Vec<String>) {
    let hs = hubs().unwrap_or_default();
    let all = items(&hs);
    let (mut changed, mut failed) = (false, Vec::new());
    for h in &hs {
        let list: Vec<&Item> = all.iter().filter(|i| std::ptr::eq(i.s.hub, h)).collect();
        if list.is_empty() {
            continue;
        }
        let Some((mut got, _)) = fetch(h, &list.iter().map(|i| &i.s).collect::<Vec<_>>(), TIMEOUT) else {
            failed.push(team_name(h));
            continue;
        };
        if !path::isfile(&CFG) {
            break; // 问的这一会儿里 cca restore 了
        }
        let now = time();
        // 解不开的（伪造的、更新的 cca 换了写法）：不认，也不去盖掉它
        let list: Vec<&Item> = list.into_iter().filter(|i| got.get(&i.s.aid).is_none_or(|g| g.rec.is_some())).collect();
        let mut busy: Vec<(&Tool, &str, Option<Claim>)> = Vec::new();
        for i in &list {
            let g = got.get(&i.s.aid);
            changed |= g.and_then(|g| g.rec.as_ref()).is_some_and(|r| import(i.tool, &i.key, r));
            busy.push((i.tool, i.key.as_str(), other(g, now)));
        }
        changed |= note_claims(&busy.iter().map(|(tool, key, c)| (*tool, *key, c.as_ref())).collect::<Vec<_>>());
        // 放完照存着的再看一遍：放的这一会儿里刚好有一个检测完（fp-store 先存下、再放上去），它放的可能被这里旧的盖掉了，那就再放一次
        loop {
            let give: Vec<(&Item, Rec)> = list
                .iter()
                // 这台设备上正在检测的（排着队的也算）不放：检测完它自己放
                .filter(|i| i.checks && running_here(i.tool, &i.key).is_none())
                .filter_map(|i| {
                    let (last, doc) = local(i.tool, &i.key);
                    offer(got.get(&i.s.aid), &last, doc.as_ref(), now).map(|r| (*i, r))
                })
                .collect();
            if give.is_empty() {
                break;
            }
            if !put_all(h, &give.iter().map(|(i, r)| (&i.s, r)).collect::<Vec<_>>(), TIMEOUT) {
                failed.push(team_name(h));
                break;
            }
            got.extend(give.into_iter().map(|(i, r)| (i.s.aid.clone(), Got { rec: Some(r), me: true })));
        }
    }
    (changed, failed)
}

/// 一个账号要往服务器上放的（got：服务器上的，还没有是 None；last、doc：这台设备上存着的）：这台设备上的新是它的结论；这台设备占着、没放开的
/// 是去掉占着的那一份；都不是，或者别的设备正占着（它检测完会放上更新的；没检测成就放开，那时再补传），是 None
fn offer(got: Option<&Got>, last: &Last, doc: Option<&Dict>, now: f64) -> Option<Rec> {
    if other(got, now).is_some() {
        return None;
    }
    let rec = got.and_then(|g| g.rec.clone()).unwrap_or_default();
    match doc {
        Some(d) if last.at > rec.last.at => Some(Rec { last: last.clone(), result: Some(summary_dict(d)), claim: None }),
        _ if rec.claim.is_some() && got.is_some_and(|g| g.me) => Some(Rec { claim: None, ..rec }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict;

    #[test]
    fn what_this_device_puts_on_the_server() {
        let now = 10_000.0;
        let last = |at: f64| Last { at, by: "mini".into(), kind: "auto".into() };
        let doc = dict! { "checked_epoch" => 5000.0, "models" => List::new() };
        let claim = |until: f64| Some(Claim { by: "air".into(), at: 9000.0, until, kind: "manual".into() });
        let got = |at: f64, claim: Option<Claim>, me: bool| Got { rec: Some(Rec { last: last(at), result: None, claim }), me };
        let give = |g: Option<Got>, mine: f64| offer(g.as_ref(), &last(mine), (mine > 0.0).then_some(&doc), now);
        // 这台的新、服务器上还没有：放上去，谁查的、什么时候查的照存着的
        for g in [None, Some(got(4000.0, None, false))] {
            let r = give(g, 5000.0).expect("这台的新：补传");
            assert_eq!((r.last, r.claim), (last(5000.0), None));
            assert_eq!(r.result.and_then(|d| d.get("checked_epoch")).and_then(|x| x.as_num()), Some(5000.0));
        }
        // 一样新、服务器上的新、这台还没检测过：不放
        assert!(give(Some(got(5000.0, None, true)), 5000.0).is_none());
        assert!(give(Some(got(6000.0, None, false)), 5000.0).is_none());
        assert!(give(None, 0.0).is_none());
        // 别的设备正占着：不动它；占着的过了时候：照常
        assert!(give(Some(got(4000.0, claim(11_000.0), false)), 5000.0).is_none());
        assert!(give(Some(got(4000.0, claim(9_999.0), false)), 5000.0).is_some_and(|r| r.claim.is_none()));
        // 这台设备占着没放开（没在检测）：放开，结论照服务器上的；还是这台的新时连结论一起放
        let r = give(Some(got(6000.0, claim(11_000.0), true)), 5000.0).expect("放开");
        assert_eq!((r.last, r.claim), (last(6000.0), None));
        let r = give(Some(got(4000.0, claim(11_000.0), true)), 5000.0).expect("补传、放开");
        assert_eq!((r.last, r.claim), (last(5000.0), None));
        // 别的设备占着、过了时候：不是这台占的，不替它放开
        assert!(give(Some(got(6000.0, claim(9_999.0), false)), 5000.0).is_none());
    }

    #[test]
    fn rounds_are_spaced() {
        let st = |tried: f64| dict! { "tried" => tried };
        assert!(due(&Dict::new(), 1000.0), "还没对过");
        assert!(!due(&st(1000.0), 1000.0 + GAP - 1.0) && due(&st(1000.0), 1000.0 + GAP));
        assert!(due(&st(1000.0), 900.0), "钟往回拨过");
    }
}
