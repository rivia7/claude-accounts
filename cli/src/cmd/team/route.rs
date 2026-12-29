//! Team 的服务器有几个地址时走哪一个（docs/dev/team.md「入口」）：服务器自己的那一个，加上管理员加的入口——别的机器上转连接的
//! 小程序（`cca-core team-entry`），这台设备连不上服务器、连得上入口时经它走。证书还是服务器的那一张（入口只转字节、看不到内容），
//! 所以钉住的指纹不变；没有指纹的服务器（托管平台、反向代理后面的）没有入口。这一份只管先后和记性：
//!
//! - 服务器自己的地址排在最前面，然后是上次通的那一个，然后是别的
//! - 试过连不上的歇一阵（30 分钟起、每次加倍、最多一天），歇着的排到最后。只是排到最后：一个都不通时照样全试一遍，
//!   记错了也不会再也不试
//! - 记在 `teams/<编号>/route.json`：`{"v": 1, "api": 记录, "relay": 记录}`，接口（HTTPS 的请求）和数据端口（远程会话）各记各的
//!   （防火墙可能只拦其中一个）；记录是 `{"url": 上次通的, "at": 什么时候换成它的, "down": {地址: {"n": 连着几次没通, "at": 最近一次}}}`。
//!   只在变了的时候写；只读（CCA_RO）时只看不写；还没加入的 Team（配置里没有 `route`）不记

use crate::cmd::presence::{url_ok, PRESENCE_URL_RE};
use crate::core::base::RO;
use crate::dict;
use crate::py::fs::{load_quiet, save_json};
use crate::py::obj::{Dict, V};
use crate::py::time::time;
use crate::py::{path, text, R};
use std::collections::BTreeMap;

/// 入口最多这么多个（服务器的 `MAX_TEAM_ENTRIES` 也是它）
pub const ALT_MAX: usize = 8;
/// 连不上的地址第一次歇多久（秒），以后每次加倍，最多 REST_MAX
const REST: i64 = 1800;
const REST_MAX: i64 = 86400;

/// route.json 里各记各的两条路
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lane {
    /// 接口：HTTPS 的请求（`presence_post`）
    Api,
    /// 数据端口：远程会话的连接（`remote/relay.rs` 的 `dial`）
    Relay,
}

impl Lane {
    fn key(self) -> &'static str {
        match self {
            Lane::Api => "api",
            Lane::Relay => "relay",
        }
    }
}

/// 别的地址的写法对不对：都是 https://地址:端口，最多 ALT_MAX 个，没有重复的（配置、邀请、手机的链接里都照它查）
pub fn alt_ok(list: &[String]) -> bool {
    list.len() <= ALT_MAX && list.iter().all(|u| url_ok(u)) && list.iter().enumerate().all(|(i, u)| !list[..i].contains(u))
}

/// 地址里的主机和端口（`https://[2001:db8::1]:18445` → `2001:db8::1`、18445）；写法不对是 None
pub fn host_port(url: &str) -> Option<(String, u16)> {
    let m = PRESENCE_URL_RE.match_(url)?;
    let port = m.name("port").and_then(text::to_int).and_then(|n| u16::try_from(n).ok()).filter(|n| *n > 0)?;
    let host = m.name("host")?;
    Some((host.trim_start_matches('[').trim_end_matches(']').to_string(), port))
}

/// 记着的：上次通的地址、什么时候换成它的、歇着的地址（连着几次没通、最近一次是什么时候）
#[derive(Clone, PartialEq, Debug, Default)]
struct Rec {
    url: String,
    at: i64,
    down: BTreeMap<String, (i64, i64)>,
}

impl Rec {
    fn of(j: Option<Dict>) -> Rec {
        let Some(j) = j else { return Rec::default() };
        let mut down = BTreeMap::new();
        for (url, d) in j.dict("down").map(|d| d.items()).unwrap_or_default() {
            let Some(d) = d.as_dict() else { continue };
            if let (Some(n), Some(at)) = (d.get("n").and_then(|n| n.as_int()), d.get("at").and_then(|a| a.as_int())) {
                if n > 0 {
                    down.insert(url.to_string(), (n, at));
                }
            }
        }
        Rec {
            url: j.str("url").map(|u| u.to_string()).unwrap_or_default(),
            at: j.get("at").and_then(|a| a.as_int()).unwrap_or(0),
            down,
        }
    }

    fn doc(&self) -> Dict {
        let down = Dict::new();
        for (url, (n, at)) in &self.down {
            down.set(url.as_str(), dict! { "n" => *n, "at" => *at });
        }
        dict! { "url" => self.url.as_str(), "at" => self.at, "down" => down }
    }

    /// 这个地址还歇着：记着没通，还没到再试的时候（钟被往回拨了的不算歇着）
    fn resting(&self, url: &str, now: i64) -> bool {
        self.down.get(url).is_some_and(|(n, at)| (0..rest(*n)).contains(&(now - at)))
    }
}

/// 连着 n 次没通以后歇多久
fn rest(n: i64) -> i64 {
    REST.saturating_mul(1i64 << (n - 1).clamp(0, 16)).min(REST_MAX)
}

/// 先后：没歇着的在前（服务器自己的、上次通的、别的），歇着的在后（上次通的先）。urls 的第一个是服务器自己的地址
fn order_of(urls: &[String], rec: &Rec, now: i64) -> Vec<String> {
    let mut natural: Vec<&String> = Vec::new();
    let last = urls.iter().find(|u| **u == rec.url);
    for u in urls.first().into_iter().chain(last).chain(urls) {
        if !natural.contains(&u) {
            natural.push(u);
        }
    }
    let (mut out, mut later) = (Vec::new(), Vec::new());
    for u in natural {
        if rec.resting(u, now) {
            later.push(u.clone());
        } else {
            out.push(u.clone());
        }
    }
    // 都歇着（断网了一阵）：上次通的那个先
    if out.is_empty() {
        if let Some(i) = last.and_then(|l| later.iter().position(|u| u == l)) {
            let l = later.remove(i);
            later.insert(0, l);
        }
    }
    out.extend(later);
    out
}

/// 试完一轮以后记着的该是什么样（good：通了的那个；failed：这一轮连不上的）。没变是 None
fn settled(urls: &[String], rec: &Rec, good: Option<&str>, failed: &[String], now: i64) -> Option<Rec> {
    let mut new = rec.clone();
    new.down.retain(|u, _| urls.contains(u));
    for u in failed.iter().filter(|u| urls.contains(u)) {
        match new.down.get(u).copied() {
            // 还歇着时又试了一次（别的都不通，轮到它）：不重复记，不然断网时每个请求都要写一次
            Some(_) if new.resting(u, now) => {}
            Some((n, _)) => drop(new.down.insert(u.clone(), (n.saturating_add(1), now))),
            None => drop(new.down.insert(u.clone(), (1, now))),
        }
    }
    if let Some(g) = good.filter(|g| urls.iter().any(|u| u == g)) {
        new.down.remove(g);
        // 还没记过的当作一直走服务器自己的地址：它通了不用写
        let current = if new.url.is_empty() { urls.first().map_or("", |u| u.as_str()) } else { new.url.as_str() };
        if current != g {
            new.url = g.to_string();
            new.at = now;
        }
    }
    (new != *rec).then_some(new)
}

/// 一台服务器的几个地址和记着的那一份
pub struct Routes {
    /// route.json；没有的不记（还没加入的 Team）
    path: Option<String>,
    lane: Lane,
    /// 第一个是服务器自己的地址
    urls: Vec<String>,
    rec: Rec,
}

impl Routes {
    /// 照 `presence_post` 用的配置：`url`、`pins`，加上 `alt`（别的地址）、`route`（route.json 在哪）。没有指纹的服务器不看 alt
    pub fn of(cfg: &Dict, lane: Lane) -> Routes {
        let mut urls = vec![cfg.at("url").py_str()];
        if cfg.list("pins").is_some_and(|p| !p.is_empty()) {
            for u in cfg.list("alt").map(|l| l.items()).unwrap_or_default() {
                if let Some(u) = u.as_str().filter(|u| url_ok(u) && !urls.iter().any(|x| x == u)) {
                    if urls.len() <= ALT_MAX {
                        urls.push(u.to_string());
                    }
                }
            }
        }
        // 只有一个地址的不读文件（没有入口的 Team 和以前一样，一次都不多读）
        let path = cfg.str("route").map(|p| p.to_string()).filter(|_| urls.len() > 1);
        let rec = Rec::of(path.as_deref().and_then(load).and_then(|j| j.dict(lane.key())));
        Routes { path, lane, urls, rec }
    }

    /// 服务器自己的地址
    pub fn primary(&self) -> &str {
        self.urls.first().map_or("", |u| u.as_str())
    }

    /// 这一次照什么先后试
    pub fn order(&self) -> Vec<String> {
        order_of(&self.urls, &self.rec, time().trunc() as i64)
    }

    /// 试完了：good 是通了的那个（没有是 None），failed 是连不上的那几个。变了才写；写不了不算错（只是下次再试一遍）
    pub fn settle(&self, good: Option<&str>, failed: &[String]) -> R<()> {
        let Some(p) = self.path.as_deref().filter(|_| !*RO) else { return Ok(()) };
        // 重读一次：另一条路（另一个进程）可能刚写过
        let doc = load(p).unwrap_or_else(|| dict! { "v" => 1 });
        let rec = Rec::of(doc.dict(self.lane.key()));
        let Some(new) = settled(&self.urls, &rec, good, failed, time().trunc() as i64) else { return Ok(()) };
        // Team 的目录没了（刚退出）：不把它建回来
        if !path::isdir(&path::dirname(p)) {
            return Ok(());
        }
        doc.set(self.lane.key(), new.doc());
        match save_json(p, &V::Dict(doc), Some(0o600), true) {
            Err(e) if !e.is_os() => Err(e),
            _ => Ok(()),
        }
    }
}

fn load(p: &str) -> Option<Dict> {
    load_quiet(p)?.as_dict().filter(|j| j.get("v").is_some_and(|v| v.py_eq(&V::Int(1))))
}

/// 现在经哪个地址（接口那一条路上次通的）：是入口时给出它，是服务器自己的、还没记过是 None。给界面看的，只读文件
pub fn via(route: &str, primary: &str, alt: &[String]) -> Option<String> {
    let rec = Rec::of(load(route)?.dict(Lane::Api.key()));
    alt.iter().find(|u| **u == rec.url && u.as_str() != primary).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list;
    use crate::py::fs::TempDir;

    const A: &str = "https://a.example.com:18443";
    const B: &str = "https://b.example.com:18445";
    const C: &str = "https://192.0.2.10:18445";

    fn urls(list: &[&str]) -> Vec<String> {
        list.iter().map(|u| u.to_string()).collect()
    }

    fn rec(url: &str, down: &[(&str, i64, i64)]) -> Rec {
        Rec { url: url.into(), at: 5, down: down.iter().map(|(u, n, at)| (u.to_string(), (*n, *at))).collect() }
    }

    #[test]
    fn shapes() {
        assert!(alt_ok(&[]) && alt_ok(&urls(&[B, C])));
        assert!(!alt_ok(&urls(&[B, B])), "重复的");
        assert!(!alt_ok(&urls(&["http://b.example.com:18445"])) && !alt_ok(&urls(&["https://b.example.com"])));
        let many: Vec<String> = (0..=ALT_MAX).map(|i| format!("https://192.0.2.{i}:18445")).collect();
        assert!(alt_ok(&many[..ALT_MAX]) && !alt_ok(&many));
        assert_eq!(host_port(B), Some(("b.example.com".into(), 18445)));
        assert_eq!(host_port("https://[2001:db8::1]:443/"), Some(("2001:db8::1".into(), 443)));
        assert_eq!(host_port("https://b.example.com"), None);
        assert_eq!(host_port("https://b.example.com:0"), None);
        assert_eq!([rest(1), rest(2), rest(3), rest(6), rest(7), rest(60)], [1800, 3600, 7200, 57600, 86400, 86400]);
    }

    /// 机器 1 连不上服务器 A、连得上入口 B：先试 A（没通）、B 通了；以后先走 B，A 歇够了再试一次，还不通就歇得更久
    #[test]
    fn the_order_follows_what_worked() {
        let all = urls(&[A, B, C]);
        let fresh = Rec::default();
        assert_eq!(order_of(&all, &fresh, 100), all);
        let r1 = settled(&all, &fresh, Some(B), &urls(&[A]), 100).unwrap();
        assert_eq!(r1, Rec { url: B.into(), at: 100, down: [(A.to_string(), (1, 100))].into() });
        assert_eq!(order_of(&all, &r1, 200), urls(&[B, C, A]));
        // 照这个先后 B 通了：什么都没变，不写
        assert_eq!(settled(&all, &r1, Some(B), &[], 200), None);
        // 30 分钟以后 A 歇够了：先试它一次（能直连就不绕路）
        assert_eq!(order_of(&all, &r1, 100 + 1799), urls(&[B, C, A]));
        assert_eq!(order_of(&all, &r1, 100 + 1800), urls(&[A, B, C]));
        let r2 = settled(&all, &r1, Some(B), &urls(&[A]), 1900).unwrap();
        assert_eq!(r2, Rec { url: B.into(), at: 100, down: [(A.to_string(), (2, 1900))].into() });
        assert_eq!(order_of(&all, &r2, 1900 + 3599), urls(&[B, C, A]));
        assert_eq!(order_of(&all, &r2, 1900 + 3600), urls(&[A, B, C]));
        // A 又通了：回到直连，不通的记录清掉
        let r3 = settled(&all, &r2, Some(A), &[], 6000).unwrap();
        assert_eq!(r3, Rec { url: A.into(), at: 6000, down: BTreeMap::new() });
        assert_eq!(order_of(&all, &r3, 6001), all);
    }

    /// 一个都不通（断网）：全试一遍，各记一次；还歇着时再试不重复记；网好了上次通的那个先
    #[test]
    fn nothing_works_for_a_while() {
        let all = urls(&[A, B, C]);
        let r = rec(B, &[(A, 3, 1000)]);
        assert_eq!(order_of(&all, &r, 1100), urls(&[B, C, A]));
        let off = settled(&all, &r, None, &urls(&[B, C, A]), 1100).unwrap();
        assert_eq!(off, rec(B, &[(A, 3, 1000), (B, 1, 1100), (C, 1, 1100)]));
        // 都歇着：上次通的 B 先，别的照原来的先后
        assert_eq!(order_of(&all, &off, 1200), urls(&[B, A, C]));
        assert_eq!(settled(&all, &off, None, &urls(&[B, A, C]), 1200), None, "还歇着的不重复记");
        let back = settled(&all, &off, Some(B), &[], 1300).unwrap();
        assert_eq!(back, rec(B, &[(A, 3, 1000), (C, 1, 1100)]));
        // 钟被往回拨了：记着的时间在以后，不算歇着
        assert_eq!(order_of(&all, &off, 10), urls(&[A, B, C]));
    }

    /// 地址换了（管理员去掉了一个入口、服务器搬了）：不在名单里的记录清掉，上次通的不在了就照名单的先后
    #[test]
    fn addresses_come_and_go() {
        let r = rec(B, &[(A, 1, 100), (C, 2, 100)]);
        let now = urls(&[A, C]);
        assert_eq!(order_of(&now, &r, 200), urls(&[A, C]), "都歇着，上次通的不在了");
        let r2 = settled(&now, &r, Some(C), &[], 200).unwrap();
        assert_eq!(r2, Rec { url: C.into(), at: 200, down: [(A.to_string(), (1, 100))].into() });
        // 不在名单里的地址通了、没通都不记
        assert_eq!(settled(&now, &r2, Some(B), &urls(&[B]), 300), None);
        assert_eq!(order_of(&[], &r2, 300), Vec::<String>::new());
    }

    #[test]
    fn the_file() {
        let dir = TempDir::new().unwrap();
        let p = format!("{}/route.json", dir.path);
        let cfg = dict! { "url" => A, "pins" => list!["sha256//x"], "alt" => list![B, "nope", A, B, C], "route" => p.as_str() };
        let api = Routes::of(&cfg, Lane::Api);
        assert_eq!((api.primary(), api.order()), (A, urls(&[A, B, C])));
        // 通的就是服务器自己的地址、没有不通的：不写文件
        api.settle(Some(A), &[]).unwrap();
        assert!(!path::exists(&p));
        api.settle(Some(B), &urls(&[A])).unwrap();
        assert_eq!(Routes::of(&cfg, Lane::Api).order(), urls(&[B, C, A]));
        assert_eq!(via(&p, A, &urls(&[B, C])), Some(B.to_string()));
        // 数据端口各记各的，写的时候不动接口的那一份
        let relay = Routes::of(&cfg, Lane::Relay);
        assert_eq!(relay.order(), urls(&[A, B, C]));
        relay.settle(Some(C), &urls(&[A, B])).unwrap();
        assert_eq!(Routes::of(&cfg, Lane::Relay).order(), urls(&[C, A, B]));
        assert_eq!(Routes::of(&cfg, Lane::Api).order(), urls(&[B, C, A]));
        let saved = load(&p).unwrap();
        assert_eq!(saved.keys().iter().map(|k| k.to_string()).collect::<Vec<_>>(), ["v", "api", "relay"]);
        // 文件坏了：当成没记过，下次写的时候换成好的
        std::fs::write(&p, "{").unwrap();
        assert_eq!(Routes::of(&cfg, Lane::Api).order(), urls(&[A, B, C]));
        assert_eq!(via(&p, A, &urls(&[B])), None);
        Routes::of(&cfg, Lane::Api).settle(Some(B), &urls(&[A])).unwrap();
        assert_eq!(via(&p, A, &urls(&[B])), Some(B.to_string()));
        assert_eq!(via(&p, A, &[]), None, "那个入口已经不在名单里了");
        // 没有指纹的服务器（照证书机构验的）没有入口；没有 route 的不记
        let ca = dict! { "url" => A, "pins" => list![], "alt" => list![B], "route" => p.as_str() };
        assert_eq!(Routes::of(&ca, Lane::Api).order(), urls(&[A]));
        let unsaved = dict! { "url" => A, "pins" => list!["sha256//x"], "alt" => list![B] };
        let r = Routes::of(&unsaved, Lane::Api);
        assert_eq!(r.order(), urls(&[A, B]));
        r.settle(Some(B), &urls(&[A])).unwrap();
        // Team 的目录没了：不建回来
        let gone = format!("{}/gone/route.json", dir.path);
        let cfg = dict! { "url" => A, "pins" => list!["sha256//x"], "alt" => list![B], "route" => gone.as_str() };
        Routes::of(&cfg, Lane::Api).settle(Some(B), &urls(&[A])).unwrap();
        assert!(!path::exists(&format!("{}/gone", dir.path)));
    }
}
