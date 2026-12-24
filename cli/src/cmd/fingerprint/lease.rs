//! 一次只有一台设备在检测（docs/dev/fingerprint.md「一次只有一台设备」）：同一个 Team 里的设备，同一时间最多一台在检测（查的是哪个
//! 账号、是不是 Team 给的都一样；这台设备上的那一层是 queue.rs）。每个 Team 的服务器上一份「正在检测」的记录：op keys，格式、密钥、
//! 认证和账号的那一份一样（limit.rs 的 `Rec`，只用 claim：哪台设备、从几点占到几点、自动还是主动），编号是
//! presence_aid(盐, "cca-fp-v1", "fleet")（账号的是 "cca-fp-v1:<工具>" 加邮箱，碰不上）。
//!
//! fp-sample 排到了这台设备、隔够了以后拿（`take`）：
//! 1. 问这台设备在的每个 Team 的服务器：有别的设备占着、没过时候（CLAIM_FOR）的，排着队等它（LOCK 里记上等的是哪台），隔 WAIT 再看；
//! 2. 都没有：每台上写上自己占着，等一会儿（SETTLE）再问，每台都说最后写的是自己才算拿到；有一台不是，就是别的设备同时来了：放开自己
//!    写的，随机等一会儿从头来；
//! 3. 联不上哪台服务器：隔 RETRY 再试，TRIES 次都不行就不检测（`Gate::Offline`：不知道那个 Team 里别的设备是不是正在检测）。
//!
//! 问完放开（`Lease` 的 drop：最后写的还是自己时写上不占着）；没放开就没了的（被杀掉）过了 CLAIM_FOR 不算数。没有 Team（设备统计
//! 关着时 hubs 也是空的）时没什么要拿的。

use super::limit::{env_secs, fetch, here, put, Claim, Gate, Got, Rec, Shared, CLAIM_FOR, LABEL, SETTLE};
use crate::cmd::hub::{hubs, Hub};
use crate::cmd::keyshare::team_keys;
use crate::cmd::presence::presence_aid;
use crate::py::time::{sleep, time};

/// 记录的编号用的「邮箱」（presence_aid(盐, LABEL, FLEET)）
const FLEET: &str = "fleet";
/// 等别的设备检测完时多久看一眼（上下随机四分之一：几台设备不一起来）；CCA_FP_WAIT 只给测试用（RETRY 也用它）
const WAIT: f64 = 20.0;
/// 联不上服务器、和别的设备同时来了时隔多久再试
const RETRY: f64 = 5.0;
/// 联不上服务器时最多试几次
const TRIES: usize = 3;

/// 一台服务器是哪个 Team 的（名字：Gate::Offline 照它说）
pub(super) fn team_name(h: &Hub) -> String {
    h.cfg.str("name").map(|n| n.to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "Team".to_string())
}

/// 各台服务器上的那一份（hubs 的先后；盐坏了、算不出来的是 None：那个 Team 别的也用不了）
pub(super) fn records(hs: &[Hub]) -> Vec<Option<Shared<'_>>> {
    hs.iter()
        .map(|h| {
            let salt = h.cfg.str("salt")?.to_string();
            Some(Shared { hub: h, aid: presence_aid(&salt, LABEL, FLEET).ok()?, keys: team_keys(&salt, LABEL).ok()? })
        })
        .collect()
}

/// 隔多久：base 上下随机四分之一（系统的随机源）
fn jitter(base: f64) -> f64 {
    let b = crate::py::rand::urandom(4);
    let r = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64 / u32::MAX as f64;
    base * (0.75 + 0.5 * r)
}

/// 等 secs 秒；stop() 是真的（被打断了）时不等了，是 false
fn nap(secs: f64, stop: &dyn Fn() -> bool) -> bool {
    let until = time() + secs;
    loop {
        if stop() {
            return false;
        }
        let left = until - time();
        if left <= 0.0 {
            return true;
        }
        sleep(left.min(0.5));
    }
}

/// 别的设备占着、没过时候的：最后写的不是这台设备，写着占着（最后写的总是写自己占着或者不占：limit.rs 的 Got）
pub(super) fn other(g: Option<&Got>, now: f64) -> Option<Claim> {
    g.filter(|g| !g.me).and_then(|g| g.rec.as_ref()?.claim.clone()).filter(|c| c.until > now)
}

/// 拿着的：drop 时放开
pub struct Lease<'a> {
    held: Vec<Shared<'a>>,
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        release(&self.held);
    }
}

/// 放开：最后写的还是这台设备、写着占着的，写上不占着（别的设备后来写过的不动）
fn release(list: &[Shared]) {
    for s in list {
        let mine = fetch(s.hub, &[s], 8)
            .is_some_and(|(got, _)| got.get(&s.aid).is_some_and(|g| g.me && g.rec.as_ref().is_some_and(|r| r.claim.is_some())));
        if mine {
            put(s, &Rec::default(), 8);
        }
    }
}

/// 拿（见这个文件开头）：拿到了是 Ok；被打断了（stop）是 Err(None)；联不上哪个 Team 的服务器是 Err(Some(Gate::Offline))。
/// waiting(哪台) 在开始等一台设备时调（fp-sample 记进 LOCK：App、手机照它说在等谁）。kind 是 auto | manual
pub fn take<'a>(
    hs: &'a [Hub],
    kind: &str,
    stop: &dyn Fn() -> bool,
    waiting: &mut dyn FnMut(&str),
) -> Result<Lease<'a>, Option<Gate>> {
    let list: Vec<Shared<'a>> = records(hs).into_iter().flatten().collect();
    let (wait, retry) = (env_secs("CCA_FP_WAIT", WAIT), env_secs("CCA_FP_WAIT", RETRY));
    let mut fails = 0;
    let mut said = String::new();
    // 联不上 h：再试，还是不行就不检测
    let down = |h: &Hub, fails: &mut usize| -> Result<(), Option<Gate>> {
        *fails += 1;
        if *fails >= TRIES {
            return Err(Some(Gate::Offline { team: team_name(h) }));
        }
        if nap(retry, stop) {
            Ok(())
        } else {
            Err(None)
        }
    };
    loop {
        if stop() {
            return Err(None);
        }
        // 1. 问一遍：这台设备在各台上叫什么、有没有别的设备占着
        let now = time();
        let mut names = Vec::new();
        let mut busy: Option<Claim> = None;
        let mut lost: Option<&Hub> = None;
        for s in &list {
            match fetch(s.hub, &[s], 8) {
                Some((got, me)) => {
                    names.push(if me.is_empty() { here() } else { me });
                    busy = busy.or_else(|| other(got.get(&s.aid), now));
                }
                None => {
                    lost = Some(s.hub);
                    break;
                }
            }
        }
        if let Some(h) = lost {
            down(h, &mut fails)?;
            continue;
        }
        fails = 0;
        if let Some(c) = busy {
            if c.by != said {
                waiting(&c.by);
                said = c.by;
            }
            if !nap(jitter(wait), stop) {
                return Err(None);
            }
            continue;
        }
        // 2. 都写上自己占着，等一会儿再问：每台上最后写的都是自己才算拿到
        let mut wrote = 0;
        for (s, by) in list.iter().zip(&names) {
            let c = Claim { by: by.clone(), at: now, until: now + CLAIM_FOR, kind: kind.to_string() };
            if !put(s, &Rec { claim: Some(c), ..Rec::default() }, 8) {
                break;
            }
            wrote += 1;
        }
        if wrote == list.len() {
            sleep(env_secs("CCA_FP_SETTLE", SETTLE));
            if list.iter().all(|s| fetch(s.hub, &[s], 8).is_some_and(|(got, _)| got.get(&s.aid).is_some_and(|g| g.me))) {
                return Ok(Lease { held: list });
            }
        }
        // 别的设备同时来了、有一台写不进去：放开自己写的，随机等一会儿从头来
        release(&list[..wrote]);
        if let Some(s) = list.get(wrote) {
            down(s.hub, &mut fails)?;
        } else if !nap(jitter(retry), stop) {
            return Err(None);
        }
    }
}

/// 同一个 Team 里正在检测的别的设备的名字（fp-queue：终端里开始前说一句要等它）；没有、联不上是 None
pub fn holder() -> Option<String> {
    let hs = hubs().unwrap_or_default();
    let now = time();
    records(&hs).iter().flatten().find_map(|s| fetch(s.hub, &[s], 5).and_then(|(got, _)| other(got.get(&s.aid), now)).map(|c| c.by))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::hub::{HubKind, TeamTag};
    use crate::py::obj::Dict;

    #[test]
    fn one_record_per_team_apart_from_the_accounts() {
        let salt = "ab".repeat(16);
        let cfg = Dict::new();
        cfg.set("salt", salt.as_str());
        let hs = [Hub { kind: HubKind::Team(TeamTag::new(&"0".repeat(32)).unwrap()), cfg }];
        let r = records(&hs);
        let s = r[0].as_ref().expect("盐好好的");
        assert_eq!(s.aid, presence_aid(&salt, "cca-fp-v1", "fleet").unwrap());
        assert_ne!(s.aid, presence_aid(&salt, "cca-fp-v1:claude", "fleet").unwrap(), "和账号的那一份碰不上");
        assert_eq!(team_name(&hs[0]), "Team", "没有名字时");
        let bad = [Hub { kind: HubKind::Team(TeamTag::new(&"0".repeat(32)).unwrap()), cfg: Dict::new() }];
        assert!(records(&bad)[0].is_none(), "没有盐：算不出来");
    }

    #[test]
    fn whose_claim_counts() {
        let now = 1000.0;
        let c = |until: f64| Claim { by: "mini".into(), at: 900.0, until, kind: "auto".into() };
        let got = |me: bool, claim: Option<Claim>| Got { rec: Some(Rec { claim, ..Rec::default() }), me };
        assert_eq!(other(Some(&got(false, Some(c(1500.0)))), now).map(|c| c.by), Some("mini".to_string()), "别的设备占着");
        assert!(other(Some(&got(true, Some(c(1500.0)))), now).is_none(), "自己上次没放开的：不用等");
        assert!(other(Some(&got(false, Some(c(999.0)))), now).is_none(), "过了时候的不算");
        assert!(other(Some(&got(false, None)), now).is_none(), "放开了");
        assert!(other(None, now).is_none(), "服务器上还没有");
    }

    #[test]
    fn waits_are_spread() {
        for _ in 0..50 {
            let j = jitter(20.0);
            assert!((15.0..=25.0).contains(&j), "{j}");
        }
    }
}
