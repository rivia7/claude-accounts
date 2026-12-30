//! 会话共享（级别 6 起，server/README.md「会话共享」）：宿主把**一个**会话给另一台设备看。
//!
//! 和配对（`edges`）分开记，在 remote.json 的 `shares` 里：推送、账号的状态、启动器、别的会话都只认配对，共享的编号在它们那里什么都
//! 不是；旧版的服务器读到这一份也不会把它当成一个配对（不认识的键原样留着）。没共享过什么时不写这一项。
//!
//! 两种：给 Team 里的一台设备（share_put：两头各自从 Team 的盐算出密钥，这里只转交一个随机数和对方的公钥），经一次性链接给外面的
//! （pair_open 带 share：配成了记在这里，不记成配对）。只看还是能操作服务器不知道、也管不着，那是宿主把关的（辅助程序的
//! cmd/remote/share.rs、link.rs）；服务器管的是给谁、哪一个会话、到什么时候：宿主那头漏了也接不进别的会话、过了期。

use super::ops::{done, fail, hex32, Reply};
use super::{Remote, Roster};
use crate::py::num;
use crate::py::obj::{Dict, List, V};
use crate::py::R;
use crate::server::wire;
use crate::server::{API, SHARE_TTL};

/// 一个共享
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Share {
    /// 共享出来的那台设备（宿主）的指纹
    pub(super) a: String,
    /// 给谁的：名单里的设备，或者打开了链接的访客
    pub(super) b: String,
    /// 只给这一个会话
    pub(super) sid: String,
    /// 给 Team 里的设备的：两头算密钥用的随机数（经链接的没有：密钥是从链接里来的）
    pub(super) seed: Option<String>,
    /// 什么时候共享的、到什么时候（服务器的时间）
    pub(super) at: f64,
    pub(super) exp: f64,
}

impl Share {
    /// remote.json 里的那一项：缺了哪样、样子不对的不要（宁可少一个共享）
    pub(super) fn loaded(d: &Dict) -> Option<Share> {
        let fp = |k: &str| d.str(k).filter(|s| wire::fp_re().matches(s)).map(|s| s.to_string());
        let time = |k: &str| d.get(k).and_then(|v| v.as_num()).filter(|t| t.is_finite());
        let seed = match d.get("seed") {
            None | Some(V::None) => None,
            Some(v) => Some(hex32(Some(v))?.to_string()),
        };
        let sid = hex32(d.get("sid"))?.to_string();
        Some(Share { a: fp("a")?, b: fp("b")?, sid, seed, at: time("at")?, exp: time("exp")? })
    }

    pub(super) fn to_v(&self) -> V {
        let d = crate::dict! { "a" => &self.a, "b" => &self.b, "sid" => &self.sid };
        if let Some(n) = &self.seed {
            d.set("seed", n.as_str());
        }
        d.set("at", self.at);
        d.set("exp", self.exp);
        V::Dict(d)
    }

    /// 是不是它的一头
    pub(super) fn has(&self, fp: &str) -> bool {
        self.a == fp || self.b == fp
    }

    /// 另一头
    pub(super) fn other(&self, fp: &str) -> &str {
        if self.a == fp {
            &self.b
        } else {
            &self.a
        }
    }
}

/// 多久过期：整数，在 `SHARE_TTL` 里
fn ttl_of(v: Option<V>) -> Option<i64> {
    v?.as_int().filter(|t| (SHARE_TTL.0..=SHARE_TTL.1).contains(t))
}

/// pair_open 的 share：`{"sid", "ttl"}`（哪个会话、多久）；样子不对是 None
pub(super) fn asked(v: &V) -> Option<(String, i64)> {
    let d = v.as_dict()?;
    Some((hex32(d.get("sid"))?.to_string(), ttl_of(d.get("ttl"))?))
}

impl Remote {
    /// 宿主 a 能不能再共享一个（b：给谁的；经链接的开着的时候还不知道）：能是 None，不能是要回的那一句。同一个会话原来就给着同一台的
    /// 那一个会被换掉，不算
    pub(super) fn share_full(&self, a: &str, b: Option<&str>, sid: &str) -> Option<Reply> {
        let kept = || self.shares.values().filter(|s| !(s.a == a && s.sid == sid && b == Some(s.b.as_str())));
        let mine = kept().filter(|s| s.a == a).count();
        if mine >= self.lim.shares_dev || kept().filter(|s| s.a == a && s.sid == sid).count() >= self.lim.shares_sid {
            return Some(fail(429, "shares"));
        }
        if b.is_some_and(|b| kept().filter(|s| s.b == b).count() >= self.lim.shares_dev) {
            return Some(fail(429, "their_shares"));
        }
        (kept().count() >= self.lim.shares_max).then(|| fail(507, "full"))
    }

    /// 记下一个共享：同一个会话原来就给着同一台的换掉（改了只看还是能操作、多久：重新共享一次）
    pub(super) fn share_add(&mut self, pid: &str, s: Share) {
        let same = |x: &Share| x.a == s.a && x.b == s.b && x.sid == s.sid;
        let old: Vec<String> = self.shares.iter().filter(|(_, x)| same(x)).map(|(p, _)| p.to_string()).collect();
        for p in &old {
            self.drop_share(p);
        }
        self.shares.insert(pid, s);
    }

    /// 拿掉一个共享：会话不再给它看（正接着的由中转的线程断开：`has_edge`），访客什么都不剩的也删掉
    pub(super) fn drop_share(&mut self, pid: &str) {
        self.shares.remove(pid);
        self.unlist(pid);
        self.prune_guests();
    }

    /// 到期的共享拿掉。每个请求先来一次，中转的线程每秒也来一次（正接着的到点就断）。存不了只在日志里说：下次读到时照样过期
    pub(in crate::server) fn expire(&mut self, now: f64) {
        let old: Vec<String> = self.shares.iter().filter(|(_, s)| s.exp <= now).map(|(p, _)| p.to_string()).collect();
        for p in &old {
            self.drop_share(p);
        }
        if !old.is_empty() {
            if let Err(e) = self.save() {
                crate::err!("cca-presence: 配对的记录存不了（{e}）");
            }
        }
    }

    /// 这个编号的共享，fp 是它的一头才给
    pub(super) fn share_of(&self, pid: &str, fp: &str) -> Option<&Share> {
        self.shares.get(pid).filter(|s| s.has(fp))
    }

    /// relay_list 里共享的那一行：另一头是谁，是哪个会话、还剩多少秒。`out`：是自己共享出去的；给 Team 里的设备的另带算密钥的随机数、
    /// 另一头的公钥（名单里的：两头照它验对方的签名）
    pub(super) fn share_row(&self, s: &Share, fp: &str, now: f64, who: &dyn Roster) -> V {
        let peer = s.other(fp);
        let share = crate::dict! { "sid" => &s.sid, "left" => num::round((s.exp - now).max(0.0)) };
        if s.a == fp {
            share.set("out", true);
        }
        if let Some(n) = &s.seed {
            share.set("seed", n.as_str());
            share.set("key", who.key(peer));
        }
        V::Dict(crate::dict! { "fp" => peer, "name" => who.name(peer), "share" => share })
    }

    /// share_members（名单里的设备发的）：能共享给哪几台——名单里别的设备：指纹、公钥、名字、多少秒没动静了（没记着是 null）
    pub(super) fn share_members(&self, fp: &str, now: f64, who: &dyn Roster) -> Reply {
        let rows = List::new();
        for m in who.members(now).into_iter().filter(|m| m.fp != fp) {
            rows.push(crate::dict! { "fp" => &m.fp, "key" => &m.key, "name" => &m.name, "seen_age" => m.age });
        }
        (200, V::Dict(crate::dict! { "v" => API, "ok" => true, "members" => rows }))
    }

    /// share_put（宿主发的）：把会话 sid 给名单里的另一台设备 to 看，ttl 秒以后到期。pid 是两头各自算出来的编号，seed 是算它用的
    /// 随机数（对方经 relay_list 拿到）。对方不用答应：它那头列得出来，不想要就 pair_drop
    pub(super) fn share_put(&mut self, fp: &str, j: &Dict, now: f64, who: &dyn Roster) -> R<Reply> {
        let ids = (hex32(j.get("sid")), hex32(j.get("pid")), hex32(j.get("seed")));
        let to = j.str("to").filter(|t| wire::fp_re().matches(t) && **t != *fp);
        let ((Some(sid), Some(pid), Some(seed)), Some(to), Some(ttl)) = (ids, to, ttl_of(j.get("ttl"))) else {
            return Ok(fail(400, "bad"));
        };
        if who.name(&to).is_none() {
            return Ok(fail(404, "no_device"));
        }
        if self.has_edge(&pid) {
            return Ok(fail(409, "mismatch"));
        }
        if let Some(full) = self.share_full(fp, Some(&to), &sid) {
            return Ok(full);
        }
        let share = Share {
            a: fp.to_string(),
            b: to.to_string(),
            sid: sid.to_string(),
            seed: Some(seed.to_string()),
            at: now,
            exp: now + ttl as f64,
        };
        self.share_add(&pid, share);
        self.save()?;
        Ok(done())
    }
}
