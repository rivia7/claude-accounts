//! 会话共享（`cca remote share`）：把这台机器上的一个会话给别人接进来看、（只有 Team 里的设备）操作。谁能接、能做什么由这台机器把着
//! （宿主那头的转接进程，link.rs）：一次只给一个会话，会话结束、到期就没有了，随时能收回。它和整台机器的配对（peers.rs）分开记：
//! 配对表、`cca remote allow`、远程启动、远程管理、推送都看不到共享，没有哪条命令能把一个共享变成配对。
//!
//! - 给 Team 里的设备（[`Kind::Team`]）：从会话走的那台服务器的设备清单里挑，不用配对码、对方不用确认；「只能看」或者「能操作」。
//!   密钥两头各自由 Team 的盐算出来，接进来时对方要拿它的设备密钥证明（member.rs）
//! - 给 Team 外面的人（[`Kind::Link`]）：一个一次性的链接（`cca-remote://share?…`，10 分钟内、一台设备打开），打开的那台和这台机器
//!   照配对的做法换密钥（pair.rs）。只能看：表里没有别的写法，读出来一律当只看的
//!
//! 都在 `~/.cca/remote/share/`（700；`CCA_DIR_PRIVATE` 挡着，会话里的模型改不了谁能操作）：`shares.json`（600，没有密钥）的 `given` 是
//! 共享出去的，`taken` 是这台机器打开的链接；链接的密钥和配对的一样存在钥匙串里，打开链接时这台机器用的身份是另一把密钥
//! （`guest_ed25519`），不用它在 Team 里的那一把。Team 里的设备共享给这台机器的不记在这里：每次问服务器（far.rs）。线上的格式在
//! server/README.md「会话共享」。

use super::crypto::{self, Lent, Once};
use super::far::{self, clean, Seen};
use super::link::{Allowed, Shared};
use super::local::{self, Asked, Status};
use super::member;
use super::pair::{self, app_link, commit, wait_theirs, Invite};
use super::peers::{self, Incoming, Peer};
use super::relay::{self, Fault, Server};
use crate::cmd::arity;
use crate::cmd::hub::{keygen, HubKind, TeamTag};
use crate::cmd::secrets::keystore_name;
use crate::core::base::{Lock, RO};
use crate::core::team::teams;
use crate::dict;
use crate::py::base64::b64decode;
use crate::py::hash::to_hex;
use crate::py::io::{flush_out, read_stdin_line};
use crate::py::obj::{Dict, List, V};
use crate::py::proc::cloexec_inherited;
use crate::py::rand::urandom;
use crate::py::time::{monotonic, strftime_local, time};
use crate::py::{die, exit, fs, json, path, R};
use crate::server::sshsig;
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

/// 链接这么久没人打开就作废（服务器的 PAIR_TTL）
const LINK_FOR: f64 = 600.0;
/// 等着对方打开链接的那个进程起来、把宿主的那一份放上服务器（一次请求，最多 10 秒），最多等它这么久
const PUT_WAIT: Duration = Duration::from_secs(12);
const HOUR: i64 = 3600;
/// 给看多久：至少一分钟；链接的默认 1 小时、最长 1 天；给 Team 里设备的默认到会话结束（服务器最多替它记 7 天）
const TTL_MIN: i64 = 60;
const LINK_TTL: i64 = HOUR;
const LINK_MAX: i64 = 24 * HOUR;
const TEAM_MAX: i64 = 7 * 24 * HOUR;
/// 一个会话最多共享给几个（服务器的 `shares_sid`）
pub const PER_SESSION: usize = 8;
/// 给手机的一次最多列几台设备（最近来过的在前）
const PHONE_MEMBERS: usize = 64;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// 给 Team 里的一台设备
    Team,
    /// 经链接给 Team 外面的
    Link,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Team => "team",
            Kind::Link => "link",
        }
    }
}

/// 共享出去的一个
#[derive(Clone, PartialEq, Debug)]
pub struct Given {
    /// 编号：给 Team 设备的就是它在服务器上的编号（pid），链接的是开链接时那次配对的编号（rid），对方打开以后也不变
    pub id: String,
    pub kind: Kind,
    /// 哪个会话、它走哪台服务器
    pub sid: String,
    pub hub: HubKind,
    /// 在服务器上的编号（和配对的编号一样）；链接还没人打开时是空的
    pub pid: String,
    /// 对方那台设备：指纹、名字（链接还没人打开时是空的）；Team 里的另有公钥和算密钥用的随机数
    pub fp: String,
    pub name: String,
    key: String,
    seed: String,
    /// 能操作（只有给 Team 设备的才能是）
    pub control: bool,
    pub at: f64,
    /// 什么时候到期；链接还没人打开时是链接什么时候作废
    pub until: f64,
    /// 一直到会话结束（until 是服务器最多记到什么时候）
    pub whole: bool,
    /// 链接：对方打开以后给看多久（秒）
    ttl: i64,
}

/// 这台机器打开的一个链接：别人共享给它看的一个会话
#[derive(Clone, PartialEq, Debug)]
pub struct Taken {
    /// 编号（在那台服务器上的，和配对的编号一样）
    pub id: String,
    pub sid: String,
    /// 共享的那台机器：指纹、名字
    pub fp: String,
    pub name: String,
    /// 经哪台服务器（链接里写着的）
    pub url: String,
    pub pins: Vec<String>,
    pub alt: Vec<String>,
    pub at: f64,
    pub until: f64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Book {
    pub given: Vec<Given>,
    pub taken: Vec<Taken>,
}

/// 会话目录下放共享的目录（`local::sub_dir` 建）
const DIR: &str = "share";

fn file() -> String {
    path::join(&path::join(&local::dir(), DIR), "shares.json")
}

/// 表现在的样子：变了就是有人改过；没有这个文件是 None
pub fn stamp() -> peers::Stamp {
    peers::stamp_of(&file())
}

impl Given {
    fn of(d: &Dict) -> Option<Given> {
        let s = |k: &str| d.str(k).map(|v| v.to_string());
        let num = |k: &str| d.get(k)?.as_num().filter(|n| n.is_finite());
        let yes = |k: &str| d.get(k).and_then(|v| v.as_bool()) == Some(true);
        let kind = match &*s("kind")? {
            "team" => Kind::Team,
            "link" => Kind::Link,
            _ => return None,
        };
        let g = Given {
            id: s("id")?,
            kind,
            sid: s("sid")?,
            hub: HubKind::Team(TeamTag::new(&s("hub")?)?),
            pid: s("pid").unwrap_or_default(),
            fp: s("fp").unwrap_or_default(),
            name: s("name").unwrap_or_default(),
            key: s("key").unwrap_or_default(),
            seed: s("seed").unwrap_or_default(),
            // 给 Team 外面的只能看：表里写了什么都不算
            control: kind == Kind::Team && s("access").as_deref() == Some("control"),
            at: num("at")?,
            until: num("until")?,
            whole: yes("whole"),
            ttl: d.get("ttl").and_then(|v| v.as_int()).unwrap_or(LINK_TTL),
        };
        let ids = peers::hex32(&g.id) && peers::hex32(&g.sid) && (g.pid.is_empty() || peers::hex32(&g.pid));
        let whole = kind == Kind::Link || (!g.pid.is_empty() && member::key_is(&g.key, &g.fp));
        (ids && whole).then_some(g)
    }

    fn doc(&self) -> Dict {
        let d = dict! {
            "id" => self.id.as_str(), "kind" => self.kind.word(), "sid" => self.sid.as_str(), "hub" => self.hub.team(),
            "access" => self.incoming().word(), "at" => self.at, "until" => self.until
        };
        for (k, v) in [("pid", &self.pid), ("fp", &self.fp), ("name", &self.name), ("key", &self.key), ("seed", &self.seed)] {
            if !v.is_empty() {
                d.set(k, v.as_str());
            }
        }
        if self.whole {
            d.set("whole", true);
        }
        if self.kind == Kind::Link {
            d.set("ttl", self.ttl);
        }
        d
    }

    /// 链接还没人打开
    pub fn waiting(&self) -> bool {
        self.pid.is_empty()
    }

    fn incoming(&self) -> Incoming {
        if self.kind == Kind::Team && self.control {
            Incoming::Control
        } else {
            Incoming::View
        }
    }

    /// 转接进程拿它当对方（握手、封说明都照配对的那一套）
    fn peer(&self) -> Peer {
        end(&self.pid, &self.fp, &self.name, self.incoming(), self.hub)
    }

    /// 到什么时候（给人看的）
    fn till(&self) -> String {
        if self.whole {
            "到会话结束（最长 7 天）".into()
        } else {
            format!("到 {}", strftime_local("%m-%d %H:%M", self.until))
        }
    }

    /// 给人看的一行（`cca remote share`）；who：现在接着这个会话的那些编号（宿主说的）
    pub fn line(&self, who: &[String]) -> String {
        let access = if self.incoming() == Incoming::Control { "能操作" } else { "只能看" };
        let short = &self.id[..8];
        if self.waiting() {
            let left = strftime_local("%H:%M", self.until);
            return format!("{short}  给 Team 外面的链接，{access}，还没人打开（{left} 以前有效）");
        }
        let to = if self.kind == Kind::Link { "给 Team 外面的" } else { "给" };
        let now = if self.watched(who) { "，正在看" } else { "" };
        format!("{short}  {to}「{}」，{access}，{}{now}", self.name, self.till())
    }

    fn watched(&self, who: &[String]) -> bool {
        !self.pid.is_empty() && who.contains(&self.pid)
    }

    /// 给界面 App、手机的（PROTOCOL 9.7 的 `shares[]`）
    pub fn row(&self, who: &[String]) -> Dict {
        let d = dict! {
            "id" => self.id.as_str(), "kind" => self.kind.word(), "name" => self.name.as_str(),
            "access" => self.incoming().word(), "state" => if self.waiting() { "waiting" } else { "ok" },
            "since_epoch" => self.at, "until_epoch" => if self.whole { V::None } else { V::from(self.until) },
            "watching" => self.watched(who)
        };
        if self.kind == Kind::Team {
            d.set("member", member_id(&self.fp));
        }
        d
    }
}

impl Taken {
    fn of(d: &Dict) -> Option<Taken> {
        let s = |k: &str| d.str(k).map(|v| v.to_string());
        let list = |k: &str| -> Vec<String> {
            d.list(k).map(|l| l.items().iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
        };
        let t = Taken {
            id: s("id")?,
            sid: s("sid")?,
            fp: s("fp")?,
            name: s("name")?,
            url: s("url")?,
            pins: list("pins"),
            alt: list("alt"),
            at: d.get("at")?.as_num()?,
            until: d.get("until")?.as_num()?,
        };
        (peers::hex32(&t.id) && peers::hex32(&t.sid)).then_some(t)
    }

    fn doc(&self) -> Dict {
        let list = |l: &[String]| l.iter().map(V::from).collect::<Vec<V>>();
        dict! {
            "id" => self.id.as_str(), "sid" => self.sid.as_str(), "fp" => self.fp.as_str(), "name" => self.name.as_str(),
            "url" => self.url.as_str(), "pins" => list(&self.pins), "alt" => list(&self.alt), "at" => self.at, "until" => self.until
        }
    }

    pub fn peer(&self) -> Peer {
        end(&self.id, &self.fp, &self.name, Incoming::None, HubKind::Team(TeamTag::NONE))
    }

    /// 共享它的那台服务器：这台机器在上面用的是打开链接的那把密钥
    pub fn server(&self) -> R<Result<Server, String>> {
        Ok(match guest(false)? {
            Some(g) => g.server(&self.url, &self.pins, &self.alt, &self.name),
            None => Err("打开链接用的那把密钥不在了".into()),
        })
    }
}

/// 照配对的样子写的一头（握手、封说明的那几处都收配对）：不在配对表里，也不会写进去
pub fn end(pid: &str, fp: &str, name: &str, incoming: Incoming, hub: HubKind) -> Peer {
    let (pid, fp, name) = (pid.to_string(), fp.to_string(), name.to_string());
    Peer { pid, fp, name, incoming, shown: false, at: 0.0, web: false, hub, launch: false, manage: false, resume: false }
}

/// Team 里一台设备的编号（给人看、挑的时候写）：它的公钥的 SHA-256 的前 16 个十六进制字符，照指纹算
fn member_id(fp: &str) -> String {
    let raw = fp.strip_prefix("SHA256:").and_then(|b| b64decode(&format!("{b}="), false).ok()).unwrap_or_default();
    to_hex(&raw).chars().take(16).collect()
}

pub fn load() -> Book {
    let Some(j) = fs::load_quiet(&file()).and_then(|j| j.as_dict()) else { return Book::default() };
    let rows = |k: &str| j.list(k).map(|l| l.items()).unwrap_or_default().into_iter().filter_map(|v| v.as_dict());
    Book {
        given: rows("given").filter_map(|d| Given::of(&d)).collect(),
        taken: rows("taken").filter_map(|d| Taken::of(&d)).collect(),
    }
}

/// 拿着锁改表：f 改完和原来的不一样才写；一个都没有了就删掉文件（宿主看它在不在，决定要不要起转接进程）
fn change<T>(f: impl FnOnce(&mut Book) -> T) -> R<T> {
    let _lock = Lock::acquire()?;
    // 有这个文件却读不了（权限、沙箱）：不当成空的，免得把别的共享一起写没了
    match std::fs::read(file()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let mut book = load();
    let was = book.clone();
    let out = f(&mut book);
    if book == was {
        return Ok(out);
    }
    if book == Book::default() {
        match std::fs::remove_file(file()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => return Ok(out),
        }
    }
    let (given, taken) = (List::new(), List::new());
    book.given.iter().for_each(|g| given.push(g.doc()));
    book.taken.iter().for_each(|t| taken.push(t.doc()));
    let d = local::sub_dir(DIR)?;
    let doc = dict! { "v" => 1, "given" => given, "taken" => taken };
    fs::save_json(&path::join(&d, "shares.json"), &V::Dict(doc), Some(0o600), true)?;
    Ok(out)
}

/// 这台机器打开的一个链接（没到期的）
pub fn taken(id: &str) -> Option<Taken> {
    load().taken.into_iter().find(|t| t.id == id && t.until > time())
}

/// 打开了的、没到期的链接，照服务器分开（一台问一次）
pub fn taken_servers() -> R<Vec<(Result<Server, String>, Vec<Taken>)>> {
    let now = time();
    let mut groups: Vec<Vec<Taken>> = Vec::new();
    for t in load().taken.into_iter().filter(|t| t.until > now) {
        match groups.iter_mut().find(|g| (&g[0].url, &g[0].pins) == (&t.url, &t.pins)) {
            Some(g) => g.push(t),
            None => groups.push(vec![t]),
        }
    }
    groups.into_iter().map(|g| Ok((g[0].server()?, g))).collect()
}

/// `remote list` 里一行的最后：这个会话现在共享给了谁（没有是空的）
pub fn tail(given: &[Given], sid: &str) -> String {
    let who: Vec<String> = given
        .iter()
        .filter(|g| g.sid == sid)
        .map(|g| if g.waiting() { "没人打开的链接".to_string() } else { format!("「{}」", g.name) })
        .collect();
    if who.is_empty() {
        return String::new();
    }
    format!("  共享给 {}", who.join("、"))
}

/// 这个会话有没有共享给谁（没有配对过别的机器时，宿主照它决定要不要起转接进程）
pub fn any_for(sid: &str) -> bool {
    stamp().is_some() && load().given.iter().any(|g| g.sid == sid)
}

/// 会话 sid 经 srv 共享给的那些（对方打开了的、没到期的），各带密钥；读不出密钥的另外交出来（转接进程隔一阵再读）。
/// 给 Team 设备的密钥是算的：这台机器重新加入过 Team（换了设备密钥）的话算出来的对不上，那一个不算
pub fn allowed(srv: &Server, sid: &str) -> (Vec<Allowed>, Vec<Peer>) {
    let (mut ok, mut missing) = (Vec::new(), Vec::new());
    let salt = srv.cfg().str("salt").unwrap_or_default();
    let now = time();
    for g in load().given.iter().filter(|g| g.sid == sid && g.hub == srv.kind && !g.waiting() && g.until > now) {
        let (secret, shared) = match g.kind {
            Kind::Team => {
                let p = member::share_secret(&salt, &g.seed, &srv.fp, &g.fp).filter(|p| crypto::pid_of(p) == g.pid);
                let Some(p) = p else { continue };
                (Some(p.to_vec()), Shared::Team(g.key.clone()))
            }
            Kind::Link => (peers::secret(&g.pid), Shared::Link),
        };
        match secret {
            Some(secret) => {
                ok.push(Allowed { peer: g.peer(), secret, shared: Some(shared), until: g.until, whole: g.whole });
            }
            None => missing.push(g.peer()),
        }
    }
    (ok, missing)
}

/// 转接着的一处（pid，能做什么照接上时的 may）照现在的表还作不作数：作数是到什么时候；收回了、换了能不能操作、到期了是 None。
/// 转接它的子进程自己看（link.rs 的 `Standing`）
pub fn standing(pid: &str, sid: &str, may: Incoming) -> Option<f64> {
    let row = load().given.into_iter().find(|g| g.pid == pid && g.sid == sid)?;
    (row.incoming() == may && row.until > time()).then_some(row.until)
}

/// 会话的说明里给共享的那一份：给 Team 里的设备说工具、账号的名字（和配对的一样短，带着账号摘要）、别名、内容简介；给 Team 外面的
/// 只说是哪种工具、用户起过的别名。文件夹、局域网的地址都不给，改名、结束会话、定评审的意见这几样也做不了，所以不说
pub fn doc(meta: &local::Meta, said: &far::Said, a: &Allowed, salt: Option<&str>) -> Dict {
    let full = far::dir_doc(meta, said, a.peer.incoming, salt);
    let keep: &[&str] = match a.shared {
        Some(Shared::Team(_)) => &["v", "machine", "tool", "name", "aid", "since", "access", "alias", "topic", "image"],
        _ => &["v", "machine", "tool", "since", "access", "alias"],
    };
    let d = Dict::new();
    for k in keep {
        if let Some(v) = full.get(k) {
            d.set(*k, v);
        }
    }
    // 共享到会话结束为止（服务器说的期限只是它最多记多久）
    if a.whole {
        d.set("whole", true);
    }
    d
}

/// 服务器上去掉一个（对方那边也就没有了）；没说成的原因。那里本来就没有了的算说成了
fn drop_at(srv: &Server, pid: &str, timeout: i64) -> R<Option<String>> {
    let fault = srv.post("pair_drop", &dict! { "pid" => pid }, timeout)?.err();
    Ok(fault.filter(|f| f.error != "no_pairing").map(|f| f.text))
}

/// 同 [`drop_at`]，去掉的是这台机器共享出去的一个：还没人打开的链接马上作废（不等看着它的那个进程看到表里没有了）
fn withdraw(srv: &Server, g: &Given) -> R<Option<String>> {
    if !g.waiting() {
        return drop_at(srv, &g.pid, 5);
    }
    let fault = srv.post("pair_close", &dict! { "rid" => g.id.as_str() }, 5)?.err();
    Ok(fault.filter(|f| f.error != "no_pairing").map(|f| f.text))
}

/// 会话结束了（转接进程收场时）：它的共享都去掉
pub fn over(srv: &Server, sid: &str) {
    match change(|b| take_given(b, |g| g.sid == sid)) {
        Ok(gone) => forget_all_of(&gone, Some(srv)),
        Err(e) => e.swallowed(), // 会话已经没了：没去掉的到期也没有，别的命令看到时再收拾（tidy）
    }
}

fn take_given(b: &mut Book, which: impl Fn(&Given) -> bool) -> Vec<Given> {
    let (gone, stay) = std::mem::take(&mut b.given).into_iter().partition(|g| which(g));
    b.given = stay;
    gone
}

/// 已经从表里去掉的一个：删掉链接的密钥，告诉服务器。没告诉成也接不进来了（这边没有密钥、转接进程不认），返回没告诉成的原因
fn forget(g: &Given, srv: Option<&Server>) -> Option<String> {
    if g.kind == Kind::Link && !g.waiting() {
        if let Err(e) = peers::del_secret(&g.pid) {
            e.swallowed(); // 只是留在钥匙串里，表里已经没有它了
        }
    }
    let told = match srv {
        Some(srv) => withdraw(srv, g),
        None => match relay::server_of(g.hub) {
            Ok(Ok(srv)) => withdraw(&srv, g),
            Ok(Err(why)) => Ok(Some(why)),
            Err(e) => Err(e),
        },
    };
    told.unwrap_or_else(|e| {
        e.swallowed();
        Some("这一次没说成".into())
    })
}

/// 同 [`forget`]，一起去掉几个：有一次没告诉成（多半是服务器连不上）就不再一个个等了，服务器上的到期自己没有
fn forget_all_of(gone: &[Given], srv: Option<&Server>) {
    let mut up = true;
    for g in gone {
        if up {
            up = forget(g, srv.filter(|s| s.kind == g.hub)).is_none();
        } else if g.kind == Kind::Link && !g.waiting() {
            if let Err(e) = peers::del_secret(&g.pid) {
                e.swallowed();
            }
        }
    }
}

/// 收拾表：到期的、会话已经不在了的（宿主被强行结束时转接进程来不及收）、这台机器不在那个 Team 里了的。live 是现在在的会话（没列过是 None）；
/// seen 是刚问过服务器的：它那里已经没有的（对方去掉了）也去掉。只读时什么都不做
pub fn tidy(live: Option<&[Status]>, seen: Option<&Seen>) -> R<()> {
    if *RO || stamp().is_none() {
        return Ok(());
    }
    let (now, mine) = (time(), teams());
    let lost = |g: &Given| {
        let asked = seen.and_then(|s| s.given.iter().find(|(hub, _)| *hub == g.hub));
        !g.waiting() && asked.is_some_and(|(_, pids)| !pids.contains(&g.pid))
    };
    let dead = |g: &Given| {
        let team = g.hub.team();
        let ended = live.is_some_and(|l| !l.iter().any(|s| s.meta.sid == g.sid));
        let gone = ended || !mine.iter().any(|t| t.id == team) || lost(g);
        // 刚共享的不看后面这几样：列会话、问服务器的时候可能还没有它
        g.until <= now || (gone && g.at < now - 30.0)
    };
    let over = |t: &Taken| t.until <= now || seen.is_some_and(|s| s.gone.contains(&t.id));
    let book = load();
    if !book.given.iter().any(dead) && !book.taken.iter().any(over) {
        return Ok(());
    }
    let (given, taken) = change(|b| {
        let given = take_given(b, dead);
        let (gone, stay): (Vec<Taken>, Vec<Taken>) = std::mem::take(&mut b.taken).into_iter().partition(over);
        b.taken = stay;
        (given, gone)
    })?;
    forget_all_of(&given, None);
    for t in &taken {
        peers::del_secret(&t.id)?;
    }
    Ok(())
}

/// `cca restore`（`remote-forget`）：共享出去的都收回、打开的链接都去掉，密钥也删掉
pub fn forget_all() -> R<()> {
    let book = change(std::mem::take)?;
    forget_all_of(&book.given, None);
    for t in &book.taken {
        leave(t)?;
    }
    let key = guest_file();
    for f in [format!("{key}.pub"), key] {
        match std::fs::remove_file(&f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    let _ = std::fs::remove_dir(path::join(&local::dir(), DIR)); // 空的目录留着也不碍事
    Ok(())
}

/// 已经从表里去掉的一个链接：删掉密钥，告诉那台服务器（没告诉成的原因）
fn leave(t: &Taken) -> R<Option<String>> {
    peers::del_secret(&t.id)?;
    match t.server()? {
        Ok(srv) => drop_at(&srv, &t.id, 5),
        Err(why) => Ok(Some(why)),
    }
}

// ---------------------------------------------------------------- 共享出去

/// 这台机器上编号以 prefix 开头的会话；没有、对上了好几个是 Err(退出码)（说明已经写到 stderr，和 remote-end 的一样）
fn session(prefix: &str) -> Result<Status, i32> {
    let all: Vec<Status> = local::sessions(!*RO).into_iter().filter(|s| s.meta.sid.starts_with(prefix)).collect();
    match all.as_slice() {
        [one] => Ok(one.clone()),
        [] => {
            crate::err!("这台机器上没有编号以 {prefix} 开头的会话（cca remote list 看现在有哪些；别的机器上的要在那台机器上共享）");
            Err(65)
        }
        many => {
            crate::err!("有 {} 个会话，说一下共享哪个：编号写长一点", many.len());
            many.iter().for_each(|s| crate::err!("  {}", super::manage::row(s)));
            Err(64)
        }
    }
}

/// 这个会话走的那台服务器；共享不了（没有中转、宿主是旧版的 cca、没有回应）时说原因退出
fn server_for(s: &Status) -> R<Server> {
    if s.busy {
        return die("这个会话现在没有回应（可能被挂起了、正忙）：过一会儿再试");
    }
    if !s.share {
        return die("这个会话是旧版的 cca 启动的，共享不了：重新开一个会话（可以续接这一个）再共享");
    }
    let Some(hub) = relay::session_hub(&s.meta.tool, &s.meta.key) else { return die(relay::no_home_why()) };
    match relay::server_of(hub)? {
        Ok(srv) => Ok(srv),
        Err(why) => die(format!("共享会话要经服务器中转，现在用不了：{why}")),
    }
}

/// 这台服务器不认共享的那几个请求：旧版的，或者没开中转
fn too_old(srv: &Server) -> String {
    format!("{}还不能共享会话：是旧版的，或者没开远程会话的中转（管理员更新一下：cca team deploy）", relay::label(srv.kind))
}

/// 发一个共享的请求；没成时说原因退出
fn ask_share(srv: &Server, op: &str, payload: &Dict) -> R<Dict> {
    match srv.post(op, payload, 10)? {
        Ok(j) => Ok(j),
        Err(f) if f.code == 404 && f.error == "not_found" => die(too_old(srv)),
        Err(f) => die(f.text),
    }
}

/// Team 里能共享给的一台设备
struct Member {
    id: String,
    fp: String,
    key: String,
    name: String,
    /// 多久以前（秒）来过服务器；没来过是 None
    age: Option<f64>,
}

/// 会话走的那台服务器上这个 Team 的别的设备，最近来过的在前
fn members(srv: &Server) -> R<Vec<Member>> {
    Ok(members_of(&ask_share(srv, "share_members", &Dict::new())?, &srv.fp))
}

/// 服务器回的名单里的各台（me 是这台机器自己，不算）。公钥和指纹对不上的不要。名字看着一样的几台（服务器不让重名，可是它不管看不见的字符，
/// 太长的这里也截短了）后面带上编号的前 8 位：App、手机、问同意的那一句里都只有名字，要看得出给的是哪一台
fn members_of(j: &Dict, me: &str) -> Vec<Member> {
    let mut out: Vec<Member> = Vec::new();
    for m in j.list("members").map(|l| l.items()).unwrap_or_default() {
        let Some(m) = m.as_dict() else { continue };
        let (Some(fp), Some(key)) = (m.str("fp"), m.str("key")) else { continue };
        if *fp == *me || !member::key_is(&key, &fp) {
            continue;
        }
        let id = member_id(&fp);
        let name = m.str("name").map(|n| clean(&n, 48).trim().to_string()).filter(|n| !n.is_empty());
        let age = m.get("seen_age").and_then(|v| v.as_num()).filter(|a| a.is_finite() && *a >= 0.0);
        let name = name.unwrap_or_else(|| format!("设备 {}", &id[..8]));
        out.push(Member { id, fp: fp.to_string(), key: key.to_string(), name, age });
    }
    let (mut once, mut twice) = (HashSet::new(), HashSet::new());
    for m in &out {
        if !once.insert(m.name.clone()) {
            twice.insert(m.name.clone());
        }
    }
    for m in out.iter_mut().filter(|m| twice.contains(&m.name)) {
        m.name = format!("{}（{}）", m.name, &m.id[..8]);
    }
    out.sort_by(|a, b| a.age.unwrap_or(f64::MAX).total_cmp(&b.age.unwrap_or(f64::MAX)).then_with(|| a.name.cmp(&b.name)));
    out
}

/// 照名字、编号的前几位（至少 4 个字符）找一台；没有、有好几台是 Err(说明)。写了完整的编号就是它，别的设备拿这个编号当名字也不算
fn pick<'a>(all: &'a [Member], who: &str) -> Result<&'a Member, String> {
    let id = who.to_ascii_lowercase();
    if let Some(m) = all.iter().find(|m| m.id == id) {
        return Ok(m);
    }
    let hits: Vec<&Member> = all.iter().filter(|m| m.name == who || (id.len() >= 4 && m.id.starts_with(&id))).collect();
    match hits.as_slice() {
        [one] => Ok(one),
        [] if all.is_empty() => Err("这个 Team 里没有别的设备".into()),
        [] => {
            let names: Vec<String> = all.iter().map(|m| format!("「{}」", m.name)).collect();
            Err(format!("这个 Team 里没有叫「{who}」的设备（有 {}）", names.join("、")))
        }
        _ => Err(format!("对得上「{who}」的设备有 {} 台：编号多写几位（cca remote share 会话 看得到）", hits.len())),
    }
}

/// `--for` 的写法：`30m`、`8h`、`1d`；`end` 是到会话结束（只有给 Team 里设备的能用）。(秒, 是不是到会话结束)
fn ttl_of(word: &str, kind: Kind) -> Result<(i64, bool), String> {
    if word == "end" && kind == Kind::Team {
        return Ok((TEAM_MAX, true));
    }
    let unit = match word.chars().last() {
        Some('m') => 60,
        Some('h') => HOUR,
        Some('d') => 24 * HOUR,
        _ => 0,
    };
    let n =
        word.get(..word.len().saturating_sub(1)).filter(|n| !n.is_empty() && n.len() <= 6 && n.bytes().all(|b| b.is_ascii_digit()));
    let secs = n.and_then(|n| n.parse::<i64>().ok()).map_or(0, |n| n * unit);
    let max = if kind == Kind::Link { LINK_MAX } else { TEAM_MAX };
    if (TTL_MIN..=max).contains(&secs) {
        return Ok((secs, false));
    }
    Err(match kind {
        Kind::Link => format!("--for「{word}」不对：给 Team 外面的写 30m、1h、8h、1d 这样的，最长一天"),
        Kind::Team => format!("--for「{word}」不对：写 30m、8h、1d 这样的（最长 7 天），或者 end（到会话结束）"),
    })
}

/// 手机说的「多久」能不能用（ops.rs：不能用的不起 cca）
pub fn life_ok(word: &str, kind: Kind) -> bool {
    ttl_of(word, kind).is_ok()
}

/// 给看多久（给人看的）：`8 小时`、`1 天`、`30 分钟`
fn ttl_text(ttl: i64, whole: bool) -> String {
    match ttl {
        _ if whole => "到会话结束（最长 7 天）".into(),
        t if t % (24 * HOUR) == 0 => format!("{} 天", t / (24 * HOUR)),
        t if t % HOUR == 0 => format!("{} 小时", t / HOUR),
        t => format!("{} 分钟", t / 60),
    }
}

/// 会话的编号要是完整的（bash 先用 `remote-share-find` 找出来、问过同意，再拿它来共享）
fn whole_sid(s: &str) -> R<Status> {
    if !peers::hex32(s) {
        return die("用法：会话的编号要写全（32 个字符）");
    }
    match session(s) {
        Ok(s) => Ok(s),
        Err(code) => exit(code),
    }
}

/// `remote-share-find team|link 多久 会话编号的前几位 [成员…]`：共享之前先找出是哪个会话、哪几台设备、给看多久（bash 照它问同意）。多久写空的
/// 是默认的（给 Team 里设备的到会话结束，链接 1 小时）。stdout 一行一个，用制表符隔开：`session 编号 列表里的那一行`、`for 多久 给人看的`、
/// `member 编号 名字`…。退出码：64 对上了好几个会话，65 没有这个会话，1 共享不了、没有这台设备、多久写得不对
pub fn cmd_remote_share_find(args: &[String]) -> R<()> {
    let usage = "用法：remote-share-find team|link 多久 会话编号的前几位 [成员…]";
    let [kind, word, prefix, who @ ..] = args else { return die(usage) };
    let (kind, default) = match kind.as_str() {
        "team" if !who.is_empty() => (Kind::Team, "end"),
        "link" if who.is_empty() => (Kind::Link, "1h"),
        _ => return die(usage),
    };
    let word = if word.is_empty() { default } else { word.as_str() };
    let life = match ttl_of(word, kind) {
        Ok((ttl, whole)) => ttl_text(ttl, whole),
        Err(why) => return die(why),
    };
    let prefix = prefix.to_ascii_lowercase();
    if prefix.is_empty() || !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
        crate::err!("会话写它编号的前几位（cca remote list 里每一行开头的那个）");
        return exit(64);
    }
    let s = match session(&prefix) {
        Ok(s) => s,
        Err(code) => return exit(code),
    };
    let srv = server_for(&s)?;
    let mut picked: Vec<String> = Vec::new();
    if !who.is_empty() {
        let all = members(&srv)?;
        for w in who {
            match pick(&all, w) {
                Ok(m) => {
                    let line = format!("member\t{}\t{}", m.id, m.name);
                    if !picked.contains(&line) {
                        picked.push(line);
                    }
                }
                Err(why) => return die(why),
            }
        }
    }
    crate::out!("session\t{}\t{}", s.meta.sid, super::manage::row(&s));
    crate::out!("for\t{word}\t{life}");
    picked.iter().for_each(|l| crate::out!("{l}"));
    Ok(())
}

/// `remote-share-put 会话编号 view|control 多久 成员编号…`：共享给 Team 里的这几台设备（同意 bash 问过）。多久：`end`（到会话结束）、`8h` 这样的。
/// 同一个会话再共享给同一台是换掉原来的（改「只能看 / 能操作」、改时间都这样改）。stdout 一行一台：`编号<TAB>名字`；有没成的退出码 1、
/// 只在 stderr 说哪台没成、为什么
pub fn cmd_remote_share_put(args: &[String]) -> R<()> {
    let [sid, access, word, ids @ ..] = args else {
        return die("用法：remote-share-put 会话编号 view|control 多久 成员编号…");
    };
    let control = match access.as_str() {
        "control" => true,
        "view" => false,
        _ => return die("用法：remote-share-put 会话编号 view|control 多久 成员编号…"),
    };
    let (ttl, whole) = match ttl_of(word, Kind::Team) {
        Ok(t) => t,
        Err(why) => return die(why),
    };
    let s = whole_sid(sid)?;
    let srv = server_for(&s)?;
    let Some(salt) = srv.cfg().str("salt") else { return die("还没同步到这个 Team 的配置（cca team sync）") };
    let all = members(&srv)?;
    let (mut done, mut failed) = (Vec::new(), Vec::new());
    for id in ids {
        let m = match pick(&all, id) {
            Ok(m) => m,
            Err(why) => return die(why),
        };
        let seed = to_hex(&urandom(16));
        let Some(p) = member::share_secret(&salt, &seed, &srv.fp, &m.fp) else { return die("算不出共享的密钥") };
        let pid = crypto::pid_of(&p);
        let ask = dict! {
            "sid" => sid.as_str(), "to" => m.fp.as_str(), "seed" => seed.as_str(), "pid" => pid.as_str(), "ttl" => ttl
        };
        if let Err(f) = srv.post("share_put", &ask, 10)? {
            let why = if f.code == 404 && f.error == "not_found" { too_old(&srv) } else { f.text };
            failed.push(format!("没有共享给「{}」：{why}", m.name));
            continue;
        }
        let now = time();
        let g = Given {
            id: pid.clone(),
            kind: Kind::Team,
            sid: sid.clone(),
            hub: srv.kind,
            pid: pid.clone(),
            fp: m.fp.clone(),
            name: m.name.clone(),
            key: m.key.clone(),
            seed,
            control,
            at: now,
            until: now + ttl as f64,
            whole,
            ttl,
        };
        // 服务器先记下再写表：表没写成就把服务器上的去掉，不留下一个这边不认的
        let written = change(|b| {
            b.given.retain(|x| !(x.kind == Kind::Team && x.sid == g.sid && x.fp == g.fp && x.hub == g.hub));
            b.given.push(g);
        });
        if let Err(e) = written {
            let _ = drop_at(&srv, &pid, 5);
            return Err(e);
        }
        done.push((pid, m.name.clone()));
    }
    if failed.is_empty() {
        done.iter().for_each(|(pid, name)| crate::out!("{pid}\t{name}"));
        return Ok(());
    }
    if !done.is_empty() {
        let names: Vec<String> = done.iter().map(|(_, name)| format!("「{name}」")).collect();
        failed.push(format!("{}的共享好了", names.join("、")));
    }
    crate::err!("{}", failed.join("；"));
    exit(1)
}

/// `remote-share-link 会话编号 多久`：给 Team 外面的人一个链接（同意 bash 问过）：只能看这一个会话，10 分钟内有效、只能一台设备打开一次，
/// 打开以后给看这么久。stdout 两行：`link cca-remote://share?…`、`share 编号`（`--json` 是一行 JSON，PROTOCOL 9.7）。等对方打开的事
/// 另起一个进程做（`remote-share-wait`），这条命令不等
pub fn cmd_remote_share_link(args: &[String]) -> R<()> {
    let (as_json, args) = match args {
        [flag, rest @ ..] if flag == "--json" => (true, rest),
        all => (false, all),
    };
    let [sid, word] = args else { return die("用法：remote-share-link [--json] 会话编号 多久") };
    let (ttl, _) = match ttl_of(word, Kind::Link) {
        Ok(t) => t,
        Err(why) => return die(why),
    };
    let s = whole_sid(sid)?;
    let (sid, srv) = (s.meta.sid.as_str(), server_for(&s)?);
    if load().given.iter().filter(|g| g.sid == sid && g.until > time()).count() >= PER_SESSION {
        return die(format!("这个会话已经共享给 {PER_SESSION} 个了：先收回几个（cca remote unshare）"));
    }
    let code = crypto::code_new();
    let k = crypto::pair_keys(&code);
    let share = dict! { "sid" => sid, "ttl" => ttl };
    let opened = ask_share(&srv, "pair_open", &dict! { "rid" => k.rid.as_str(), "guest" => true, "share" => share })?;
    let made = (|| -> R<(String, f64)> {
        // 旧版的服务器不认 share 这一项，照配对开了：那样对方配成的是整台机器的配对，所以不给链接
        if opened.get("share").and_then(|v| v.as_bool()) != Some(true) {
            return die(too_old(&srv));
        }
        let Some(link) = app_link("share", &srv, &crypto::code_text(&code)) else {
            return die(format!("{}的地址、证书指纹做不成链接", relay::label(srv.kind)));
        };
        let now = time();
        change(|b| {
            b.given.push(Given {
                id: k.rid.clone(),
                kind: Kind::Link,
                sid: sid.to_string(),
                hub: srv.kind,
                pid: String::new(),
                fp: String::new(),
                name: String::new(),
                key: String::new(),
                seed: String::new(),
                control: false,
                at: now,
                until: now + LINK_FOR,
                whole: false,
                ttl,
            });
        })?;
        let job = dict! { "code" => crypto::code_text(&code), "hub" => srv.kind.team(), "sid" => sid, "ttl" => ttl };
        if let Err(why) = spawn_wait(&json::dumps(&V::Dict(job), json::LINE)) {
            change(|b| b.given.retain(|g| g.id != k.rid))?;
            return die(why);
        }
        Ok((link, now + LINK_FOR))
    })();
    match made {
        Ok((link, until)) if as_json => {
            let doc = dict! {
                "version" => 1, "kind" => "remote_share_link", "session" => sid, "id" => k.rid.as_str(), "url" => link,
                "expires_epoch" => until, "seconds" => ttl
            };
            crate::out!("{}", json::dumps(&V::Dict(doc), json::LINE));
            Ok(())
        }
        Ok((link, _)) => {
            crate::out!("link {link}");
            crate::out!("share {}", k.rid);
            Ok(())
        }
        Err(e) => {
            let _ = srv.post("pair_close", &dict! { "rid" => k.rid.as_str() }, 5);
            Err(e)
        }
    }
}

/// 另起等着对方打开链接的那个进程：自己一个会话（起它的终端、界面 App 走了也不影响），要用的经标准输入给它（配对码不进命令行）。宿主的那一份由
/// 它放上服务器——里面那把只用一次的密钥只在它手里——放好了它回一行 `ok`；Err 是没放成的原因
fn spawn_wait(job: &str) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let odd = |e: std::io::Error| format!("等对方打开链接的进程起不来：{e}");
    cloexec_inherited(); // 它最多活十分钟：bash 开着的 3 号（终端、答案文件）、9 号（锁）别带给它
    let mut c = Command::new(std::env::current_exe().map_err(odd)?);
    c.arg("remote-share-wait").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    // SAFETY: fork 之后、exec 之前只调 setsid
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = c.spawn().map_err(odd)?;
    let (Some(mut to), Some(from)) = (child.stdin.take(), child.stdout.take()) else {
        return Err("等对方打开链接的进程起不来".into());
    };
    to.write_all(format!("{job}\n").as_bytes()).map_err(odd)?;
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(from).read_line(&mut line); // 读不到的当没说
        let _ = tell.send(line);
    });
    match told.recv_timeout(PUT_WAIT).as_deref().map(str::trim) {
        Ok("ok") => Ok(()),
        Ok("") => Err("等对方打开链接的进程没有起来，再试一次".into()),
        Ok(why) => Err(why.to_string()),
        Err(_) => Err("Team 的服务器一直没有回应，再试一次".into()),
    }
}

/// `remote-share-wait`（内部用）：把宿主的那一份放上服务器，在标准输出上回一行（`ok`，或者没放成的原因），然后等对方打开链接，打开了就换好
/// 密钥、写进表里（转接进程几秒钟内就让它接进来）。stdin 一行 JSON：配对码、哪台服务器、哪个会话、给看多久。表里没有这一个了（收回了、
/// 会话结束了）、过期了就作废它、退出
pub fn cmd_remote_share_wait(args: &[String]) -> R<()> {
    arity("cmd_remote_share_wait", args, 0, 0)?;
    let job = json::loads(&read_stdin_line()).ok().and_then(|v| v.as_dict());
    let got = job.and_then(|j| {
        let code = crypto::code_bytes(&j.str("code")?)?;
        Some((code, TeamTag::new(&j.str("hub")?)?, j.str("sid")?.to_string(), j.get("ttl")?.as_int()?))
    });
    let Some((code, tag, sid, ttl)) = got else { return die("用法：remote-share-wait（从标准输入读）") };
    let k = crypto::pair_keys(&code);
    let say = |line: &str| {
        crate::out!("{line}");
        flush_out();
    };
    let ready = (|| -> R<Result<(Server, Lent, Once), String>> {
        let srv = match relay::server_of(HubKind::Team(tag))? {
            Ok(srv) => srv,
            Err(why) => return Ok(Err(why)),
        };
        let Some(once) = Once::new() else { return Ok(Err("算不出临时的密钥".into())) };
        let mine = Lent {
            fp: srv.fp.clone(),
            nonce: urandom(32),
            name: peers::machine_name(),
            x: once.public.clone(),
            share: Some((sid, ttl)),
        };
        let put = srv.post("pair_put", &dict! { "rid" => k.rid.as_str(), "m" => mine.seal(&k)? }, 10)?;
        Ok(put.map(|_| (srv, mine, once)).map_err(|f| f.text))
    })();
    let (srv, mine, once) = match ready {
        Ok(Ok(x)) => x,
        // 起它的那条命令去说、去收拾（表里那一行、服务器上开着的那一次）
        Ok(Err(why)) | Err(crate::py::Fail::Die(why)) => {
            say(&why);
            return exit(1);
        }
        Err(e) => return Err(e),
    };
    say("ok");
    let done = settle(&srv, &k, &mine, once);
    if !matches!(done, Ok(true)) {
        // 没配成：表里不留，服务器上的作废（对方这时打开马上知道）
        change(|b| b.given.retain(|g| !(g.id == k.rid && g.waiting())))?;
        let _ = srv.post("pair_close", &dict! { "rid" => k.rid.as_str() }, 5);
    }
    done.map(|_| ())
}

/// 等对方打开、换好密钥、写进表里；false：不等了（收回了、会话没了、过期了、对方没确认）。mine 是放上去的那一份，once 是里面那把公钥的私钥
fn settle(srv: &Server, k: &crypto::PairKeys, mine: &Lent, once: Once) -> R<bool> {
    let until = monotonic() + LINK_FOR;
    let row = || load().given.into_iter().find(|g| g.id == k.rid && g.waiting());
    let theirs = loop {
        // 一次等几秒：中间看一眼还要不要等
        let Some(g) = row() else { return Ok(false) };
        let gone = local::ask_status(&local::dir(), &format!("{}.sock", local::short(&g.sid))) == Asked::Gone;
        if gone || time() >= g.until || monotonic() >= until {
            return Ok(false);
        }
        match wait_theirs(srv, &k.rid, (monotonic() + 5.0).min(until))? {
            Ok(Some(t)) => break t,
            Ok(None) => {}
            Err(_) => return Ok(false),
        }
    };
    let Some(Lent { fp, nonce, name, x, .. }) = Lent::open(k, "b", &theirs.m) else { return Ok(false) };
    // 等的这几秒里收回了：不和对方配
    if fp != theirs.fp || fp == srv.fp || row().is_none() {
        return Ok(false);
    }
    let p = crypto::pair_secret(&k.kc, &mine.nonce, &nonce, &srv.fp, &fp);
    let Some(p) = once.mix("share", &x, &p, &mine.x, &x) else { return Ok(false) };
    let pid = crypto::pid_of(&p);
    if !peers::put_secret(&pid, &p)? {
        return die(format!("共享的密钥存不进{}", keystore_name()));
    }
    if !matches!(commit(srv, &k.rid, &pid), Ok(Ok(true))) {
        peers::del_secret(&pid)?;
        return Ok(false);
    }
    let name = clean(&name, 48).trim().to_string();
    let name = if name.is_empty() { format!("设备 {}", &pid[..6]) } else { name };
    let written = change(|b| {
        let g = b.given.iter_mut().find(|g| g.id == k.rid && g.waiting())?;
        let (sid, now) = (g.sid.clone(), time());
        (g.pid, g.fp, g.name, g.at, g.until) = (pid.clone(), fp.clone(), name, now, now + g.ttl as f64);
        // 同一台设备以前打开过这个会话的另一个链接：服务器上换掉了，这边也不留
        Some(take_given(b, |g| g.kind == Kind::Link && g.sid == sid && g.fp == fp && g.pid != pid))
    });
    match written {
        Ok(Some(old)) => {
            old.iter().try_for_each(|g| peers::del_secret(&g.pid))?;
            Ok(true)
        }
        // 刚好收回了、写不成：这一把不留，服务器上的也去掉
        other => {
            peers::del_secret(&pid)?;
            let _ = drop_at(srv, &pid, 5);
            other.map(|_| false)
        }
    }
}

// ---------------------------------------------------------------- 打开别人的链接

/// 打开链接用的身份
struct Guest {
    key: String,
    /// 公钥：`ssh-ed25519 AAAA…`
    line: String,
    fp: String,
}

fn guest_file() -> String {
    path::join(&path::join(&local::dir(), DIR), "guest_ed25519")
}

/// 打开链接用的那把密钥；还没有的话 make 时现做一把
fn guest(make: bool) -> R<Option<Guest>> {
    let key = guest_file();
    let read = || {
        let line = std::fs::read_to_string(format!("{key}.pub")).ok()?;
        let line = line.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
        let fp = sshsig::key_fp(&sshsig::key_blob(&line)?);
        path::isfile(&key).then(|| Guest { key: key.clone(), line, fp })
    };
    if let Some(g) = read() {
        return Ok(Some(g));
    }
    if !make {
        return Ok(None);
    }
    let _lock = Lock::acquire()?;
    if read().is_none() {
        local::sub_dir(DIR)?;
        keygen(&key, "cca-guest")?;
    }
    Ok(read())
}

impl Guest {
    fn server(&self, url: &str, pins: &[String], alt: &[String], name: &str) -> Result<Server, String> {
        let list = |l: &[String]| l.iter().map(V::from).collect::<Vec<V>>();
        let cfg = dict! {
            "url" => url, "pins" => list(pins), "alt" => list(alt), "key" => self.key.as_str(), "fp" => self.fp.as_str(),
            "hub" => "team", "name" => name
        };
        Server::of(HubKind::Team(TeamTag::NONE), cfg)
    }
}

/// 打开一个共享链接（`remote-pair-join` 读到的是它，不是配对码）：和共享的那台机器换好密钥，记到到期为止。
/// stdout 一行，用制表符隔开：`share 编号 会话的编号 那台机器的名字`
pub fn open_link(text: &str) -> R<()> {
    let Some(Invite { url, pins, alt, code, machine, team }) = pair::link_read(text) else {
        return die("这个共享链接不对：整个复制过来（cca-remote://share? 开头的一长串），别少了后面的");
    };
    let Some(me) = guest(true)? else { return die("做不出打开链接用的密钥（ssh-keygen 用不了？）") };
    let whose = if machine.is_empty() { team } else { machine };
    let srv = match me.server(&url, &pins, &alt, &whose) {
        Ok(srv) => srv,
        Err(why) => return die(why),
    };
    let k = crypto::pair_keys(&code);
    let Some(once) = Once::new() else { return die("算不出临时的密钥") };
    let mine = Lent { fp: srv.fp.clone(), nonce: urandom(32), name: peers::machine_name(), x: once.public.clone(), share: None };
    let m = mine.seal(&k)?;
    let used = "这个链接用不了了：过期了（10 分钟内有效）、已经打开过一次，或者对方收回了。让对方再给一个";
    // 服务器说没有这个链接（了）；别的照服务器说的
    let why = |f: Fault| if matches!(f.code, 403 | 404 | 409) { used.to_string() } else { f.text };
    if let Err(f) = srv.post("pair_put", &dict! { "rid" => k.rid.as_str(), "m" => m, "pub" => me.line.as_str() }, 10)? {
        return die(why(f));
    }
    let theirs = match wait_theirs(&srv, &k.rid, monotonic() + 30.0)? {
        Ok(Some(t)) => t,
        Ok(None) => return die(used),
        Err(f) => return die(why(f)),
    };
    let Some(Lent { fp, nonce, name, x, share: Some((sid, ttl)) }) = Lent::open(&k, "a", &theirs.m) else {
        return die("对方放上来的内容打不开，或者不是共享的链接：让对方再给一个");
    };
    if fp != theirs.fp || fp == srv.fp {
        return die("服务器说的那台设备和对方自己说的不一样：没有打开");
    }
    let p = crypto::pair_secret(&k.kc, &nonce, &mine.nonce, &fp, &srv.fp);
    let Some(p) = once.mix("share", &x, &p, &x, &mine.x) else { return die("对方给的临时密钥不对：没有打开") };
    let pid = crypto::pid_of(&p);
    if !peers::put_secret(&pid, &p)? {
        return die(format!("共享的密钥存不进{}：没有打开", keystore_name()));
    }
    let done = commit(&srv, &k.rid, &pid);
    if !matches!(done, Ok(Ok(true))) {
        peers::del_secret(&pid)?;
        return die(done?.map_or_else(why, |_| "对方那台机器没有回应：没有打开，让对方再给一个链接".into()));
    }
    let name = Some(clean(&name, 48).trim().to_string()).filter(|n| !n.is_empty()).unwrap_or(whose);
    let (now, ttl) = (time(), ttl.min(LINK_MAX) as f64);
    let t = Taken { id: pid.clone(), sid: sid.clone(), fp, name: name.clone(), url, pins, alt, at: now, until: now + ttl };
    let old = change(|b| {
        // 同一台机器的同一个会话打开过：服务器上换掉了原来的
        let (old, stay): (Vec<Taken>, Vec<Taken>) =
            std::mem::take(&mut b.taken).into_iter().partition(|x| x.fp == t.fp && x.sid == t.sid && x.url == t.url);
        b.taken = stay;
        b.taken.push(t);
        old
    });
    match old {
        Ok(old) => old.iter().try_for_each(|o| peers::del_secret(&o.id))?,
        Err(e) => {
            peers::del_secret(&pid)?;
            return Err(e);
        }
    }
    crate::out!("share\t{pid}\t{sid}\t{name}");
    Ok(())
}

// ---------------------------------------------------------------- 看、收回

/// 这台机器上走 hub 那台服务器的会话里编号是 sid 的那个（手机看得到的只有这些）
pub fn session_on(hub: HubKind, sid: &str) -> Option<Status> {
    let s = local::sessions(false).into_iter().find(|s| s.meta.sid == sid)?;
    (relay::session_hub(&s.meta.tool, &s.meta.key) == Some(hub)).then_some(s)
}

/// 走 hub 那台服务器的会话的共享里编号是 id 的那个：它是哪个会话的
pub fn given_on(hub: HubKind, id: &str) -> Option<String> {
    load().given.into_iter().find(|g| g.id == id && g.hub == hub).map(|g| g.sid)
}

/// 这个会话现在共享给了谁（PROTOCOL 9.7 的 `shares`；手机做完一样以后照它换掉列表）
pub fn rows(s: &Status) -> List {
    let out = List::new();
    let now = time();
    load().given.iter().filter(|g| g.sid == s.meta.sid && g.until > now).for_each(|g| out.push(g.row(&s.who)));
    out
}

/// 给手机的那一份（server/README.md「启动器」的 share_list）：能共享给哪几台、现在共享给了谁；没问到服务器时 members 是 null、error 是原因
pub fn phone_doc(s: &Status) -> R<Dict> {
    let doc = session_doc(s)?;
    let at = |k: &str| doc.get(k).unwrap_or(V::None);
    let mut members = at("members");
    let all = members.as_list().map(|l| l.items()).unwrap_or_default();
    let more = all.len().saturating_sub(PHONE_MEMBERS);
    if more > 0 {
        let few = List::new();
        all.into_iter().take(PHONE_MEMBERS).for_each(|m| few.push(m));
        members = V::List(few);
    }
    Ok(dict! {
        "team" => at("team_name"), "members" => members, "more" => more, "shares" => at("shares"), "error" => at("error")
    })
}

/// 一个会话的共享（PROTOCOL 9.7）：给界面 App 挑成员、看共享给了谁用的。members 是 null：没问到服务器，原因在 error 里
fn session_doc(s: &Status) -> R<Dict> {
    let (members, error) = match relay::session_hub(&s.meta.tool, &s.meta.key).map(relay::server_of).transpose()? {
        _ if s.busy => (V::None, V::from("这个会话现在没有回应（可能被挂起了、正忙）")),
        _ if !s.share => (V::None, V::from("这个会话是旧版的 cca 启动的，共享不了：重新开一个会话（可以续接这一个）再共享")),
        None => (V::None, V::from(relay::no_home_why())),
        Some(Err(why)) => (V::None, V::from(why)),
        Some(Ok(srv)) => {
            match members(&srv) {
                Ok(all) => {
                    let rows = List::new();
                    for m in &all {
                        rows.push(dict! { "id" => m.id.as_str(), "name" => m.name.as_str(), "seen_age" => m.age.map_or(V::None, V::from) });
                    }
                    (V::List(rows), V::None)
                }
                Err(crate::py::Fail::Die(why)) => (V::None, V::from(why)),
                Err(e) => return Err(e),
            }
        }
    };
    let team = relay::session_hub(&s.meta.tool, &s.meta.key).map_or(V::None, |k| V::from(relay::team_name(k)));
    Ok(dict! {
        "version" => 1, "kind" => "remote_share", "session" => s.meta.sid.as_str(), "team_name" => team, "members" => members,
        "shares" => rows(s), "error" => error
    })
}

/// `remote-share-list [--json] [会话编号的前几位]`：共享出去的（和共享给这台机器的）；说了会话的，另外列出能共享给哪几台设备
pub fn cmd_remote_share_list(args: &[String]) -> R<()> {
    let (mut as_json, mut prefix) = (false, None);
    for a in args {
        match a.as_str() {
            "--json" if !as_json => as_json = true,
            p if prefix.is_none() && !p.is_empty() && p.bytes().all(|b| b.is_ascii_hexdigit()) => {
                prefix = Some(p.to_ascii_lowercase())
            }
            _ => {
                crate::err!("用法：cca remote share [--json] [会话编号的前几位]");
                return exit(64);
            }
        }
    }
    let live = local::sessions(!*RO);
    tidy(Some(&live), None)?;
    let Some(prefix) = prefix else {
        let given = load().given;
        if as_json {
            let rows = List::new();
            for g in &given {
                let who = live.iter().find(|s| s.meta.sid == g.sid).map(|s| s.who.clone()).unwrap_or_default();
                let row = g.row(&who);
                row.set("session", g.sid.as_str());
                rows.push(row);
            }
            let doc = dict! { "version" => 1, "kind" => "remote_shares", "shares" => rows };
            crate::out!("{}", json::dumps(&V::Dict(doc), json::LINE));
            return Ok(());
        }
        if given.is_empty() {
            crate::out!("没有共享出去的会话（cca remote share 会话编号 看能共享给哪几台设备）");
        }
        for s in live.iter().filter(|s| given.iter().any(|g| g.sid == s.meta.sid)) {
            crate::out!("{}", super::manage::row(s));
            given.iter().filter(|g| g.sid == s.meta.sid).for_each(|g| crate::out!("    {}", g.line(&s.who)));
        }
        relay::servers()?.iter().for_each(say_mine);
        return Ok(());
    };
    let s = match session(&prefix) {
        Ok(s) => s,
        Err(code) => return exit(code),
    };
    if as_json {
        crate::out!("{}", json::dumps(&V::Dict(session_doc(&s)?), json::LINE));
        return Ok(());
    }
    crate::out!("{}", super::manage::row(&s));
    let given: Vec<Given> = load().given.into_iter().filter(|g| g.sid == s.meta.sid).collect();
    given.iter().for_each(|g| crate::out!("    {}", g.line(&s.who)));
    let srv = server_for(&s)?;
    let all = members(&srv)?;
    if all.is_empty() {
        crate::out!("「{}」里没有别的设备", relay::team_name(srv.kind));
    } else {
        crate::out!("「{}」里能共享给：", relay::team_name(srv.kind));
    }
    for m in &all {
        let seen = match m.age {
            None => "还没来过".to_string(),
            Some(a) if a < 180.0 => "在线".to_string(),
            Some(a) if a < 3600.0 => format!("{} 分钟前在线", (a / 60.0) as i64),
            Some(a) if a < 86400.0 => format!("{} 小时前在线", (a / 3600.0) as i64),
            Some(a) => format!("{} 天前在线", (a / 86400.0) as i64),
        };
        crate::out!("    {}  {}  {seen}", &m.id[..8], m.name);
    }
    say_mine(&srv);
    Ok(())
}

/// 这台设备自己的核对码（就是它的编号，写全：只写前几位的话，管着服务器的人凑得出一把前几位一样的密钥）：别人要让它操作会话时，问的那句话里
/// 写着他们看到的，两边对得上才是它（设备的名单是服务器说的）
fn say_mine(srv: &Server) {
    crate::out!(
        "这台设备在「{}」里的核对码：{}（别人要让它操作会话时，拿它核对是不是这一台）",
        relay::team_name(srv.kind),
        member_id(&srv.fp)
    );
}

/// `remote-share-drop 编号的前几位`：收回共享。写的是共享的编号就收回那一个，是会话的编号就收回这个会话的全部；是别人共享给这台机器的就
/// 不要了（对方那边也看得到没有了）。stdout 一行一个：收回了什么；服务器没告诉成的另说一句。退出码 65：没有对得上的，64：对上了好几个
pub fn cmd_remote_share_drop(args: &[String]) -> R<()> {
    arity("cmd_remote_share_drop", args, 1, 1)?;
    let id = args[0].to_ascii_lowercase();
    if id.len() < 4 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        crate::err!("用法：cca remote unshare 共享的编号（或者会话的编号）的前几位，至少 4 个字符");
        return exit(64);
    }
    let book = load();
    let many = |n: usize| {
        crate::err!("有 {n} 个对得上「{id}」：编号写长一点");
        exit(64)
    };
    // 共享出去的：先照共享的编号，再照会话的（一个会话的全部）
    let by_id: Vec<&Given> = book.given.iter().filter(|g| g.id.starts_with(&id)).collect();
    let by_sid: Vec<&Given> = book.given.iter().filter(|g| g.sid.starts_with(&id)).collect();
    let hit = match (by_id.as_slice(), by_sid.as_slice()) {
        ([_], _) => by_id,
        ([], all) if !all.is_empty() && all.iter().all(|g| g.sid == all[0].sid) => by_sid,
        ([], []) => Vec::new(),
        (a, b) => return many(a.len().max(b.len())),
    };
    if !hit.is_empty() {
        let ids: Vec<String> = hit.iter().map(|g| g.id.clone()).collect();
        for g in change(|b| take_given(b, |g| ids.contains(&g.id)))? {
            let why = forget(&g, None);
            let what = if g.waiting() { "没人打开的链接".to_string() } else { format!("给「{}」的", g.name) };
            let tail = why.map(|w| format!("（服务器没告诉成：{w}；对方已经接不进来了）")).unwrap_or_default();
            crate::out!("{what}{tail}");
        }
        return Ok(());
    }
    // 这台机器打开的链接
    let mine: Vec<&Taken> = book.taken.iter().filter(|t| t.id.starts_with(&id) || t.sid.starts_with(&id)).collect();
    match mine.as_slice() {
        [t] => {
            change(|b| b.taken.retain(|x| x.id != t.id))?;
            let tail = leave(t)?.map(|w| format!("（服务器没告诉成：{w}）")).unwrap_or_default();
            crate::out!("「{}」共享给这台机器的{tail}", t.name);
            return Ok(());
        }
        [] => {}
        many_ => return many(many_.len()),
    }
    // Team 里的设备共享给这台机器的：在服务器上
    let seen = far::fetch_all(&[], true, 8)?;
    let far: Vec<&far::Far> = seen.sessions.iter().filter(|f| f.pid.starts_with(&id) || f.sid.starts_with(&id)).collect();
    match far.as_slice() {
        [f] => {
            let Ok(way) = f.way(&[])? else { return die("那台服务器现在用不了") };
            match drop_at(&way.srv, &f.pid, 6)? {
                Some(why) => die(why),
                None => {
                    crate::out!("「{}」共享给这台机器的", f.peer);
                    Ok(())
                }
            }
        }
        [] => {
            crate::err!("没有编号以 {id} 开头的共享（cca remote share 看有哪些）");
            exit(65)
        }
        far => many(far.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::remote::local::{Meta, Review, SwarmTag};
    use crate::py::base64::b64encode;

    const SID: &str = "0123456789abcdef0123456789abcdef";

    /// 一把公钥（内容随便）：(指纹, 那一行)
    fn key(b: u8) -> (String, String) {
        let blob = [&[0, 0, 0, 11][..], b"ssh-ed25519", &[0, 0, 0, 32], &[b; 32]].concat();
        (sshsig::key_fp(&blob), format!("ssh-ed25519 {}", b64encode(&blob)))
    }

    fn given(kind: Kind, control: bool) -> Given {
        let (fp, line) = key(7);
        let team = kind == Kind::Team;
        Given {
            id: "ab".repeat(16),
            kind,
            sid: SID.into(),
            hub: HubKind::Team(TeamTag::new(&"cd".repeat(16)).unwrap()),
            pid: "ab".repeat(16),
            fp,
            name: "书房的 Mac".into(),
            key: if team { line } else { String::new() },
            seed: if team { "0f".repeat(16) } else { String::new() },
            control,
            at: 1000.0,
            until: 1794000000.0,
            whole: team,
            ttl: LINK_TTL,
        }
    }

    /// 表里的写法；给 Team 外面的，表里写了能操作也只当只看的
    #[test]
    fn a_link_is_view_only_whatever_the_file_says() {
        for g in [given(Kind::Team, false), given(Kind::Team, true), given(Kind::Link, false)] {
            let g = Given { ttl: LINK_TTL, ..g };
            assert_eq!(Given::of(&g.doc()), Some(g.clone()));
            let p = g.peer();
            assert_eq!(p.incoming, if g.control { Incoming::Control } else { Incoming::View });
            assert!(!p.web && !p.launch && !p.manage, "推送、远程启动、远程管理都没有");
        }
        let d = given(Kind::Link, false).doc();
        for word in ["control", "none", "admin"] {
            d.set("access", word);
            let g = Given::of(&d).unwrap();
            assert!(!g.control && g.peer().incoming == Incoming::View, "{word}");
            assert_eq!(g.row(&[]).str("access").as_deref(), Some("view"));
        }
        // 就算内存里的写错了（control 是 true），给出去的也还是只看
        let wrong = Given { control: true, ..given(Kind::Link, false) };
        assert_eq!((wrong.incoming(), wrong.doc().str("access").as_deref()), (Incoming::View, Some("view")));
        // 给 Team 设备的没说清能不能操作：只看
        let d = given(Kind::Team, true).doc();
        for v in [V::None, V::from("CONTROL"), V::from(true)] {
            d.set("access", v);
            assert!(!Given::of(&d).unwrap().control);
        }
    }

    /// 样子不对的一项不算（不崩、不当成别的）
    #[test]
    fn rows_that_do_not_add_up() {
        let (_, other) = key(8);
        for (k, bad) in [
            ("id", V::from("../../x")),
            ("sid", V::from("AB".repeat(16))),
            ("pid", V::from("xx")),
            ("hub", V::from("x")),
            ("hub", V::None),
            ("kind", V::from("peer")),
            ("at", V::from("x")),
            ("until", V::from(f64::NAN)),
            ("key", V::from(other.as_str())), // 不是这个指纹的公钥
            ("key", V::None),
        ] {
            let d = given(Kind::Team, true).doc();
            d.set(k, bad);
            assert!(Given::of(&d).is_none(), "{k}");
        }
        // 链接还没人打开：没有编号、指纹；给 Team 设备的一定要有
        let d = given(Kind::Link, false).doc();
        ["pid", "fp", "name"].iter().for_each(|k| drop(d.pop(k)));
        assert!(Given::of(&d).is_some_and(|g| g.waiting()));
        let d = given(Kind::Team, false).doc();
        d.pop("pid");
        assert!(Given::of(&d).is_none());
        let t = Taken {
            id: "ab".repeat(16),
            sid: SID.into(),
            fp: "SHA256:x".into(),
            name: "studio".into(),
            url: "https://team.example.com:18443".into(),
            pins: vec!["sha256//x".into()],
            alt: Vec::new(),
            at: 1.0,
            until: 2.0,
        };
        assert_eq!(Taken::of(&t.doc()), Some(t.clone()));
        assert_eq!(t.peer().incoming, Incoming::None);
        let d = t.doc();
        d.set("sid", "x");
        assert!(Taken::of(&d).is_none());
    }

    #[test]
    fn how_long() {
        for (word, kind, want) in [
            ("end", Kind::Team, Some((TEAM_MAX, true))),
            ("30m", Kind::Team, Some((1800, false))),
            ("8h", Kind::Link, Some((8 * HOUR, false))),
            ("1d", Kind::Link, Some((24 * HOUR, false))),
            ("7d", Kind::Team, Some((TEAM_MAX, false))),
            ("end", Kind::Link, None), // 给 Team 外面的总有期限
            ("2d", Kind::Link, None),
            ("8d", Kind::Team, None),
            ("0m", Kind::Team, None),
            ("-1h", Kind::Team, None),
            ("8", Kind::Team, None),
            ("h", Kind::Team, None),
            ("", Kind::Team, None),
            ("1时", Kind::Team, None),
            ("9999999h", Kind::Team, None),
        ] {
            assert_eq!(ttl_of(word, kind).ok(), want, "{word} {kind:?}");
        }
        for (word, want) in
            [("30m", "30 分钟"), ("90m", "90 分钟"), ("60m", "1 小时"), ("8h", "8 小时"), ("24h", "1 天"), ("36h", "36 小时")]
        {
            assert_eq!(ttl_text(ttl_of(word, Kind::Team).unwrap().0, false), want, "{word}");
        }
    }

    #[test]
    fn picking_a_member() {
        let m = |b: u8, name: &str| {
            let (fp, key) = key(b);
            Member { id: member_id(&fp), fp, key, name: name.into(), age: None }
        };
        let mut all = [m(1, "studio"), m(2, "书房"), m(3, "书房")];
        assert_eq!(all[0].id.len(), 16);
        assert_eq!(pick(&all, "studio").unwrap().fp, all[0].fp);
        assert_eq!(pick(&all, &all[2].id[..6].to_uppercase()).unwrap().fp, all[2].fp, "编号的前几位，大小写随意");
        assert!(pick(&all, "书房").is_err_and(|e| e.contains("2 台")));
        assert!(pick(&all, &all[1].id[..3]).is_err(), "太短的不认");
        assert!(pick(&all, "nobody").is_err_and(|e| e.contains("studio")));
        assert!(pick(&[], "studio").is_err());
        // 起的名字是别的设备的编号：写完整的编号还是那一台，只写前几位的不替用户猜
        all[2].name = all[1].id.clone();
        assert_eq!(pick(&all, &all[1].id).unwrap().fp, all[1].fp);
        all[2].name = all[1].id[..8].to_string();
        assert!(pick(&all, &all[1].id[..8]).is_err_and(|e| e.contains("2 台")));
    }

    /// 服务器回的名单：自己、公钥对不上指纹的不算，最近来过的在前；名字看着一样的（夹着看不见的字符、长得截短了以后一样）带上编号，
    /// 照着写挑得到，只写名字的不猜
    #[test]
    fn who_is_on_the_list() {
        let row = |b: u8, name: &str, age: V| {
            let (fp, key) = key(b);
            dict! { "fp" => fp, "key" => key, "name" => name, "seen_age" => age }
        };
        let fake = row(6, "fake", V::None);
        fake.set("key", key(7).1);
        let long = "x".repeat(60);
        let rows = List::new();
        for r in [
            row(1, "这台自己", V::Int(0)),
            row(2, "书房", V::None),
            row(3, "书\u{200b}房", V::Int(5)),
            row(4, &format!("{long}a"), V::Int(90)),
            row(5, &format!("{long}b"), V::Int(80)),
            fake,
            row(8, "\u{202e}", V::Int(7)),
            row(9, "studio", V::Int(9000)),
        ] {
            rows.push(r);
        }
        let all = members_of(&dict! { "members" => rows }, &key(1).0);
        let id = |b: u8| member_id(&key(b).0)[..8].to_string();
        let long = &long[..48];
        let want = [
            (3, format!("书房（{}）", id(3))),
            (8, format!("设备 {}", id(8))),
            (5, format!("{long}（{}）", id(5))),
            (4, format!("{long}（{}）", id(4))),
            (9, "studio".to_string()),
            (2, format!("书房（{}）", id(2))),
        ];
        let got: Vec<(String, String)> = all.iter().map(|m| (m.fp.clone(), m.name.clone())).collect();
        assert_eq!(got, want.map(|(b, name)| (key(b).0, name)));
        assert!(all.iter().all(|m| m.name.chars().count() <= 64), "App、手机最多显示 64 个字");
        assert_eq!(pick(&all, &all[0].name).unwrap().fp, key(3).0);
        assert!(pick(&all, "书房").is_err_and(|e| e.contains(&all[0].name) && e.contains(&all[5].name)));
    }

    /// 会话的说明里给共享的那一份只有这几样：文件夹、局域网的地址、改名、结束、评审、协作都不给；给 Team 外面的连账号、内容简介也没有
    #[test]
    fn what_a_share_is_told() {
        let meta = Meta {
            sid: SID.into(),
            pid: 1,
            tool: "codex".into(),
            key: "工作(alice@example.com)".into(),
            name: "工作".into(),
            cwd: "/secret/place".into(),
            since: 1794000000.0,
            headless: true,
            swarm: Some(SwarmTag { id: "00112233".into(), worker: false, name: String::new() }),
        };
        let said = far::Said {
            topic: "修登录".into(),
            alias: "前端".into(),
            rename: true,
            image: true,
            lan: vec!["192.0.2.7:4000".into()],
            board: 3,
            review: Some(Review { to: "ChatGPT".into(), n: 1, items: vec![(1, "x".into())], by: "Claude".into() }),
            ..far::Said::default()
        };
        let told = |g: Given, shared: Shared| {
            let a = Allowed { peer: g.peer(), secret: vec![1; 32], shared: Some(shared), until: g.until, whole: g.whole };
            let d = doc(&meta, &said, &a, Some(&"5a".repeat(16)));
            let text = json::dumps(&V::Dict(d.clone()), json::Fmt::new().utf8());
            for never in ["secret/place", "example.com", "192.0.2.7", "board", "Claude"] {
                assert!(!text.contains(never), "{never}：{text}");
            }
            d.items().into_iter().map(|(k, _)| k.to_string()).collect::<Vec<_>>()
        };
        let team = ["v", "machine", "tool", "name", "aid", "since", "access", "alias", "topic"];
        let shared = || Shared::Team(String::new());
        assert_eq!(told(given(Kind::Team, false), shared()), [&team[..], &["whole"]].concat());
        assert_eq!(told(given(Kind::Team, true), shared()), [&team[..], &["image", "whole"]].concat());
        assert_eq!(told(given(Kind::Link, false), Shared::Link), ["v", "machine", "tool", "since", "access", "alias"]);
    }

    #[test]
    fn lines_for_people() {
        let g = given(Kind::Team, true);
        assert_eq!(g.line(&[]), "abababab  给「书房的 Mac」，能操作，到会话结束（最长 7 天）");
        assert_eq!(g.line(&["ab".repeat(16)]), "abababab  给「书房的 Mac」，能操作，到会话结束（最长 7 天），正在看");
        let l = given(Kind::Link, false);
        assert!(l.line(&[]).starts_with("abababab  给 Team 外面的「书房的 Mac」，只能看，到 "));
        let w = Given { pid: String::new(), ..l.clone() };
        assert!(w.waiting() && w.line(&[]).contains("还没人打开"));
        assert_eq!(w.row(&[String::new()]).at("watching").as_bool(), Some(false));
        assert_eq!(tail(&[g, w], SID), "  共享给 「书房的 Mac」、没人打开的链接");
        assert_eq!(tail(&[], SID), "");
    }
}
