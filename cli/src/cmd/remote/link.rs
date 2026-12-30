//! 宿主那头的转接（`remote-link <会话编号>`）：会话宿主起的一个小进程，把配对过的机器经服务器接到这个会话上。
//! 联网的事都在这里，宿主自己不碰网络——这个进程卡住、崩了，会话和这台机器上的接入都不受影响（宿主过一会儿再起一个）。
//!
//! - 和服务器之间一条控制连接（`relay_host` 拿票据进数据端口）：把会话的说明封给各个允许接入的配对（ANNOUNCE），
//!   隔一阵说一声（PING），断了按退避重连（等的时间乱一点：一台机器上的会话很多时，服务器重启以后不会一起连上去）；
//! - 服务器说有接入方来了（JOIN，带一个令牌）：分出一个子进程，拿令牌另连一条上去和接入方对接，握手（核对它有
//!   配对的密钥），然后像这台机器上的接入方一样连宿主的 socket，两头对转。一个接入方一个进程：握手是阻塞着做的，
//!   一个慢的、捣乱的拖不住别人；
//! - 局域网直连（lan.rs）：开关开着时在这台机器的局域网地址上开端口、写进会话的说明；同一个局域网里的接入方直接连上来，先说握手的
//!   第一段（hello），是允许接入的配对、名额也够才分出子进程（另算：`DIRECT_PER_10S`、`YOUNG_FOR`），后面和经服务器的一模一样；
//! - 两个方向的帧都一个个看过再转（`bridge`）。对方能做什么照配对表（`peers.json`）里写的：只让看的，HELLO 上加
//!   “只看”和“不算进窗口大小”，按键、改窗口大小的都不转；不让接入的不告诉它有这个会话。宿主发给对方的只转输出、
//!   “会话结束了”、通知、会话的大小（`SIZE`：只有说过能缩放的才收得到）和分段的回放（`PAST`：只有说过认得的才收得到）：它的状态里有
//!   账号的邮箱、完整的路径、进程号，不给。配对表变了（`cca remote allow`、取消配对）几秒钟内照新的来：不该再接着的子进程结束掉，
//!   子进程自己也看着（`Standing`）；
//! - 会话共享（share.rs：不是配对过的，只给这一个会话）的也在这里接：给 Team 里设备的先互相证明（member.rs）再握手，给 Team 外面的照配对的
//!   握手、只能看。改名、结束会话、定评审的意见这几样共享的一概不转，给 Team 外面的只有终端的画面（`FLAG_SCREEN`：连标题、终端里的通知
//!   都没有）；到期了、收回了一两秒内断开。接入的名额另算（`room`）。不走局域网直连，也不推通知；
//! - 会话里推的通知（宿主写进标准输入的 `NOTIFY` 帧）：给每个允许接入的手机（配对表里 `web` 的）封一份、一个配对一帧 PUSH，
//!   服务器交给推送服务（手机锁着屏、App 没开着也收得到；只有手机解得开）。和服务器断着时攒几条，连上了再推；
//! - 标准输入是宿主留着的一根管道：宿主不在了（会话结束、宿主被强行结束）读到头，告诉服务器会话结束了就退出。
//!   这个进程自己被强行结束时，子进程看到父进程换了也跟着走（不然它们没人管着，配对表变了也照转）。
//!
//! 退出码 3：这台机器用不了中转（不在哪个 Team 里、用不了会话走的那台服务器、服务器没开中转），宿主不用再起它。
//!
//! 远程启动的转接进程（launch.rs 的 `cmd_launcher_link`）也是这样连服务器、接手机的：公共的部分是这里的 `Link`。

use super::far;
use super::lan;
use super::local::{self, Asked, Conn, Decoder, Meta, Note};
use super::peers::{self, Incoming, Peer};
use super::relay::{self, ctl_frame, ctl_next, Server, Tunnel, DEAD_AFTER, PING_EVERY};
use super::sig;
use super::{crypto, member, pty, share};
use crate::cmd::arity;
use crate::core::base::CFG;
use crate::py::fs::load_quiet;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::rand::urandom;
use crate::py::time::{monotonic, sleep, time};
use crate::py::{exit, R};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::os::fd::{AsRawFd, RawFd};
use std::time::Duration;

pub const EXIT_OFF: i32 = 3;
/// 一个会话同时最多转接几处配对过的机器（服务器那边也是这个数）
pub(super) const MAX_KIDS: usize = 4;
/// 会话共享给的另算：同一个共享同时最多几处（断了重新接上时，旧的那一处可能还没断干净；服务器那边也是这个数）。不和配对过的一起算：
/// 拿着一个链接的人一直接着几处，主人自己的手机、电脑就接不进来了
pub(super) const LENT_EACH: usize = 2;
/// 10 秒里最多为配对过的分出这么多个子进程（服务器一个劲地说“有人来了”也不跟着它转）；会话共享给的，一个共享也是最多这么多
const FORKS_PER_10S: usize = 8;
/// 局域网里直接连上来的另算（lan.rs）：10 秒里最多分出这么多个，同时转接着的（连同还在握手的）到了 MAX_KIDS 个也不分；
/// 分出以后 YOUNG_FOR 秒内（握手最多 `relay::HOST_WAIT` 秒，再留几秒收走它）不算进经服务器接入的 MAX_KIDS 里。
/// 同一个局域网里有人拿着偷看到的配对编号一直连（握不了手），挤不掉经服务器的接入
const DIRECT_PER_10S: usize = 4;
const YOUNG_FOR: f64 = relay::HOST_WAIT + 3.0;
/// 上面两样数的是最近多少秒里分出的（启动器在测试里改得短：launch.rs 的 join_gap）
pub(super) const FORKS_SECS: f64 = 10.0;
/// 一头还没写出去的超过这么多就先不读另一头
const HIGH: usize = 1024 * 1024;
/// 隔多久看一眼配对表变了没有
const PEERS_EVERY: f64 = 3.0;
/// 子进程自己隔多久看一眼（`Standing`）
const STAND_EVERY: f64 = 1.0;
/// 有读不出密钥的配对时（钥匙串一时读不出来：登录以后钥匙串还没解锁之类），隔多久再读一遍（不然它要等到配对表变了才进得来）
const SECRET_RETRY: f64 = 30.0;
/// 和服务器断着时宿主交来的通知最多攒几条、攒多久（连上了再推；再早的推过去也没用了）
const NOTES_KEPT: usize = 8;
const NOTE_KEEP: f64 = 60.0;
/// 会话的内容简介变了以后在原来的控制连接上把说明再说一遍：两次之间至少隔这么久（秒）。这中间又变了的，到点说最新的
const TOPIC_GAP: f64 = 10.0;
/// 会话的别名变了（人改的，改完要马上看到）：说明再说一遍，两次之间至少隔这么久（秒）。服务器不限 ANNOUNCE 的次数
const ALIAS_GAP: f64 = 1.0;
/// 协作的领队：隔这么久（秒）看一眼看板最新的编号（far.rs 的 `Said.board`）
const BOARD_LOOK: f64 = 2.0;
/// 一帧 ANNOUNCE 最多这么大（服务器的 `CTL_FRAME` 是 32 KB）：带上内容简介放不下时（配对多、名字和路径都长）不带它，别让整条说明都发不出去
const ANNOUNCE_MAX: usize = 30 * 1024;

/// 等 secs 秒再连：乘上 0.5～1.5 之间的一个随机数。一台机器能开 100 个会话，服务器重启、网络断了一下以后各自错开着连回去
/// （服务器给同一个地址同时几个 HTTP 连接、每台设备多少个请求都限了数，一起来的话大半要被拒、再退避）
fn jitter(secs: f64) -> f64 {
    let r = urandom(2);
    secs * (0.5 + f64::from(u16::from_le_bytes([r[0], r[1]])) / 65536.0)
}

/// 一个允许接入的配对，或者共享给的一个（shared）
pub(super) struct Allowed {
    pub(super) peer: Peer,
    pub(super) secret: Vec<u8>,
    /// 会话共享给的（share.rs）；配对的是 None
    pub(super) shared: Option<Shared>,
    /// 什么时候到期（`time` 的秒数）；配对的没有期限（无穷大）
    pub(super) until: f64,
    /// 共享到会话结束为止（until 只是服务器最多记到什么时候）
    pub(super) whole: bool,
}

/// 共享给谁的
pub(super) enum Shared {
    /// Team 里的一台设备：它的公钥（握手前先互相证明）
    Team(String),
    /// 打开链接的 Team 外面的：只能看
    Link,
}

/// 和服务器之间的控制连接
pub(super) struct Ctl {
    pub(super) stream: TcpStream,
    /// 进来时那张票据的密钥：之后每个接入方的那一条连接凭它和令牌进
    pub(super) key: Vec<u8>,
    pub(super) port: u16,
    inbuf: Vec<u8>,
    pub(super) out: VecDeque<u8>,
    heard: f64,
    pinged: f64,
}

/// 子进程是给怎么来的接入方分出的：名额分开算（`room`）
#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    /// 配对过的，经服务器
    Relay,
    /// 配对过的，局域网里直接连上来的
    Direct,
    /// 会话共享给的（只经服务器）
    Lent,
}

/// 转接着一个接入方的子进程
struct Kid {
    child: libc::pid_t,
    pid: String,
    access: Incoming,
    way: Way,
    /// 什么时候分出的
    at: f64,
}

/// 最近分出过的一个子进程（退出了的也算）
struct Fork {
    at: f64,
    way: Way,
    pid: String,
}

/// 这个会话在哪：宿主的 socket；它的内容简介、别名、协作的队员这一轮怎么样了（宿主记着的：起来时从状态里拿，之后宿主变了就说 `TOPIC`、
/// `ALIAS`、`TURN`）和宿主的本事
struct Session {
    meta: Meta,
    dir: String,
    sock: String,
    said: far::Said,
}

/// 这个会话走 srv 这台服务器：只有记在它上面的配对看得到这个会话，另外加上这个会话共享给的那些
fn allowed_now(srv: &Server, sid: &str) -> (Vec<Allowed>, Vec<Peer>) {
    let paired = peers::load().into_iter().filter(|p| p.hub == srv.kind && p.incoming != Incoming::None);
    let (mut ok, mut missing) = with_secrets(paired, 16);
    let (shared, unread) = share::allowed(srv, sid);
    ok.extend(shared);
    missing.extend(unread);
    (ok, missing)
}

/// 这些配对各带上配对的密钥，最多 max 个；读不出密钥的另外交出来（`Link` 隔一阵再读）
pub(super) fn with_secrets(list: impl IntoIterator<Item = Peer>, max: usize) -> (Vec<Allowed>, Vec<Peer>) {
    let (mut ok, mut missing) = (Vec::new(), Vec::new());
    for peer in list {
        if ok.len() >= max {
            break;
        }
        match peers::secret(&peer.pid) {
            Some(secret) => ok.push(Allowed { peer, secret, shared: None, until: f64::INFINITY, whole: false }),
            None => missing.push(peer),
        }
    }
    (ok, missing)
}

/// 配对表里和转接有关的那些（变了才要动）
fn shape(a: &[Allowed]) -> Vec<(String, Incoming)> {
    a.iter().map(|x| (x.peer.pid.clone(), x.peer.incoming)).collect()
}

/// 把会话的说明（`far::dir_doc`）封给每个允许接入的配对，一帧 ANNOUNCE。太大时不带内容简介、评审意见的那几条再封一遍（`ANNOUNCE_MAX`）
fn announce(meta: &Meta, said: &far::Said, allowed: &[Allowed]) -> Vec<u8> {
    // 这几个配对都在同一台服务器（同一个 Team）上：盐只要找一次
    let salt = allowed.first().and_then(|a| far::team_salt(a.peer.hub));
    let sealed = |said: &far::Said| {
        let blobs = Dict::new();
        for a in allowed {
            let doc = match a.shared {
                Some(_) => share::doc(meta, said, a, salt.as_deref()),
                None => far::dir_doc(meta, said, a.peer.incoming, salt.as_deref()),
            };
            if let Ok(b) = crypto::dir_seal(&a.secret, &a.peer.pid, &meta.sid, &doc) {
                blobs.set(a.peer.pid.as_str(), b);
            }
        }
        json::dumps(&V::Dict(blobs), json::Fmt::new().utf8().compact())
    };
    let mut payload = sealed(said);
    if payload.len() > ANNOUNCE_MAX && (!said.topic.is_empty() || said.review.as_ref().is_some_and(|r| !r.items.is_empty())) {
        let review = said.review.clone().map(|r| local::Review { items: Vec::new(), ..r });
        payload = sealed(&far::Said { topic: String::new(), review, ..said.clone() });
    }
    ctl_frame(relay::F_ANNOUNCE, payload.as_bytes())
}

/// 连上服务器的控制连接：登记成 sid 这个会话，连上以后先说 first（ANNOUNCE：会话的说明是这里封的，启动器的是 launch.rs 封的）。
/// Err(Some(秒))：这么久以后再试；Err(None)：用不了，退出
fn connect_as(srv: &Server, sid: &str, allowed: &[Allowed], first: Vec<u8>, fails: u32) -> R<Result<Ctl, Option<f64>>> {
    let pids: Vec<V> = allowed.iter().map(|a| V::from(a.peer.pid.as_str())).collect();
    let backoff = (5.0 * f64::from(1u32 << fails.min(5))).min(120.0);
    let t = match srv.ticket("relay_host", &crate::dict! { "sid" => sid, "pids" => pids })? {
        Ok(t) => t,
        Err(f) if f.code == 404 && f.error == "not_found" => return Ok(Err(None)),
        // 服务器不认这台机器、不认这些配对（对方都取消了）：等久一点（配对表变了会马上再试）
        Err(f) if f.code == 403 || f.code == 404 => return Ok(Err(Some(600.0))),
        Err(_) => return Ok(Err(Some(backoff))),
    };
    let Ok(stream) = srv.dial(t.port, "host", &t.tid, &t.key, 6.0) else { return Ok(Err(Some(backoff))) };
    if stream.set_nonblocking(true).is_err() {
        return Ok(Err(Some(backoff)));
    }
    let now = monotonic();
    let mut ctl = Ctl { stream, key: t.key, port: t.port, inbuf: Vec::new(), out: VecDeque::new(), heard: now, pinged: now };
    ctl.out.extend(first);
    Ok(Ok(ctl))
}

/// 控制连接的这一轮：ready（poll 说有动静）时读进来、交出完整的帧；该说一声了说一声；把要说的写出去。断了（读写出错、太久没动静）是 Err
fn ctl_step(c: &mut Ctl, ready: bool) -> Result<Vec<(u8, Vec<u8>)>, ()> {
    let got = if ready { frames(c).map_err(|_| ())? } else { Vec::new() };
    let now = monotonic();
    if now - c.pinged >= PING_EVERY {
        c.pinged = now;
        c.out.extend(ctl_frame(relay::F_PING, b""));
    }
    if now - c.heard > DEAD_AFTER || local::write_queue(&mut c.stream, &mut c.out).is_err() {
        return Err(());
    }
    Ok(got)
}

/// 读控制连接上现在有的，交出完整的帧；连接没了是 Err
fn frames(ctl: &mut Ctl) -> io::Result<Vec<(u8, Vec<u8>)>> {
    let mut buf = [0u8; 4096];
    loop {
        match ctl.stream.read(&mut buf) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => ctl.inbuf.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
        if ctl.inbuf.len() > 256 * 1024 {
            return Err(io::Error::other("控制连接上来的太多了"));
        }
    }
    let mut out = Vec::new();
    while let Some(f) = ctl_next(&mut ctl.inbuf) {
        out.push(f);
    }
    ctl.heard = monotonic();
    Ok(out)
}

/// 一条通知封给每个允许接入的手机：一个配对一帧 PUSH（`{"pid", "id", "note"}`，note 只有那个手机解得开；id 是宿主给的编号，
/// 服务器交给推送服务时当它的 collapse id）。手机没登记推送、服务器没开推送的，服务器自己不理
fn push_note(ctl: &mut Ctl, meta: &Meta, allowed: &[Allowed], n: &Note) {
    let doc = crate::dict! {
        "v" => 1, "id" => n.id.as_str(), "sid" => meta.sid.as_str(), "at" => time() as i64,
        "title" => n.title.as_str(), "subtitle" => n.subtitle.as_str(), "body" => n.body.as_str(),
    };
    for a in allowed.iter().filter(|a| a.peer.web) {
        if let Ok(blob) = crypto::note_seal(&a.secret, &a.peer.pid, &doc) {
            let j = crate::dict! { "pid" => a.peer.pid.as_str(), "id" => n.id.as_str(), "note" => blob };
            ctl.out.extend(ctl_frame(relay::F_PUSH, json::dumps(&V::Dict(j), json::Fmt::new().compact()).as_bytes()));
        }
    }
}

/// 告诉服务器会话结束了（写不出去就算了：它过一分钟自己也会清掉）
fn bye(mut ctl: Ctl) {
    ctl.out.extend(ctl_frame(relay::F_BYE, b""));
    let _ = ctl.stream.set_nonblocking(false);
    let _ = ctl.stream.set_write_timeout(Some(Duration::from_secs(2)));
    let (a, b) = ctl.out.as_slices();
    let _ = ctl.stream.write_all(a).and_then(|()| ctl.stream.write_all(b));
}

/// 这一处还作不作数，转接着它的子进程自己看：分出它的那个进程也看（`Link::refresh`），可那个进程正在和服务器换票据、连端口的时候会停上
/// 几十秒，收回了、改成只看了、到期了的不该跟着它等
struct Standing {
    looked: f64,
    /// 配对表、共享的表上一次的样子（还没看过是 None）
    stamp: Option<(peers::Stamp, peers::Stamp)>,
    /// 照那时的表作数到什么时候（`time` 的秒数；配对的没有期限，不作数了是负无穷）
    until: f64,
}

impl Standing {
    fn new() -> Standing {
        Standing { looked: f64::NEG_INFINITY, stamp: None, until: f64::NEG_INFINITY }
    }

    /// 隔 STAND_EVERY 秒看一眼：表变了照新的来，没变只看到期了没有。不作数了是 false
    fn holds(&mut self, a: &Allowed, sid: &str) -> bool {
        let now = monotonic();
        if now - self.looked < STAND_EVERY {
            return true;
        }
        self.looked = now;
        let s = (peers::stamp(), share::stamp());
        if self.stamp != Some(s) {
            self.stamp = Some(s);
            let (pid, may) = (a.peer.pid.as_str(), a.peer.incoming);
            self.until = match a.shared {
                Some(_) => share::standing(pid, sid, may).unwrap_or(f64::NEG_INFINITY),
                None if peers::load().iter().any(|p| p.pid == pid && p.hub == a.peer.hub && p.incoming == may) => f64::INFINITY,
                None => f64::NEG_INFINITY,
            };
        }
        self.until > time()
    }
}

/// 子进程里：转接一个接入方（tun：和它之间的通道，经服务器的或者局域网里直接连上来的；a：它是哪个配对），到一头断了为止。
/// 分出它的那个进程（parent）不在了、这一处不作数了（`Standing`）就走
fn bridge(mut tun: Tunnel, a: &Allowed, parent: libc::pid_t, at: &Session) -> io::Result<()> {
    let mut conn = Conn::new(local::connect(&at.dir, &at.sock)?)?;
    // 告诉宿主这一处是谁（列表里说得出「正在看」；旧版的宿主不认，不理）
    conn.send(&local::frame(local::WHO, a.peer.pid.as_bytes()));
    let control = a.peer.incoming == Incoming::Control;
    // 改名、结束会话、定评审的意见：只给配对的（能操作的），共享的一概不转
    let owner = control && a.shared.is_none();
    // 给 Team 外面的：只有终端的画面，通知、内容简介、评审的意见都不给
    let outside = matches!(a.shared, Some(Shared::Link));
    let mut standing = Standing::new();
    let (mut from_far, mut from_host) = (Decoder::default(), Decoder::default());
    let mut greeted = false;
    const BAD: libc::c_short = libc::POLLERR | libc::POLLHUP | libc::POLLNVAL;
    // 接入方那头没了：告诉宿主断开了。宿主那头没了（会话结束、这一处被它断开）：把它最后说的写给接入方再走
    fn far_gone(conn: &mut Conn) -> io::Result<()> {
        conn.send(&local::frame(local::DETACH, b""));
        conn.drain(1.0);
        Ok(())
    }
    fn host_gone(tun: &mut Tunnel) -> io::Result<()> {
        tun.drain(2.0);
        Ok(())
    }
    loop {
        let ev = |read: bool, write: bool| if read { libc::POLLIN } else { 0 } | if write { libc::POLLOUT } else { 0 };
        let mut fds = [
            libc::pollfd { fd: tun.fd(), events: ev(conn.pending() < HIGH, tun.pending() > 0), revents: 0 },
            libc::pollfd { fd: conn.fd(), events: ev(tun.pending() < HIGH, conn.pending() > 0), revents: 0 },
        ];
        // SAFETY: fds 是有效的数组
        unsafe { libc::poll(fds.as_mut_ptr(), 2, 1000) };
        // SAFETY: getppid 没有参数、不会失败
        if unsafe { libc::getppid() } != parent || !standing.holds(a, &at.meta.sid) {
            return far_gone(&mut conn);
        }
        // 接入方发来的：只让看的，按键、改窗口大小的不转（它的窗口多小都不该影响会话）；问宿主状态的谁都不转；结束会话的（END）只转
        // 能操作的、说过 HELLO 的（终端里起的、远程启动的会话都是：能操作的本来就能在里面让程序退出；旧版只转远程启动的）；
        // 起会话的（LAUNCH）、远程管理的（MANAGE）：只在启动器的通道上有用（launch.rs、ops.rs），也不转。改别名（RENAME）、定评审的意见交不交
        // （REVIEW_SET）只转能操作的（不用先 HELLO：手机改个名字不用接进会话），贴图片（IMAGE）只转能操作的、接进来了的。
        // 会话共享给的（`owner` 是 false）：能操作的也只转按键、改窗口大小、贴图片
        if fds[0].revents & (libc::POLLIN | BAD) != 0 {
            match tun.recv() {
                Ok(Some(data)) => from_far.push(&data),
                Ok(None) | Err(_) => return far_gone(&mut conn),
            }
            loop {
                match from_far.next() {
                    Ok(Some((local::HELLO, mut p))) if !greeted && p.len() >= 2 => {
                        greeted = true;
                        if !control {
                            p[1] |= local::FLAG_READ_ONLY | local::FLAG_PASSIVE;
                        }
                        if outside {
                            p[1] |= local::FLAG_SCREEN;
                        }
                        conn.send(&local::frame(local::HELLO, &p));
                    }
                    Ok(Some((kind @ (local::INPUT | local::RESIZE | local::IMAGE), p))) if greeted && control => {
                        conn.send(&local::frame(kind, &p))
                    }
                    Ok(Some((kind @ (local::RENAME | local::REVIEW_SET), p))) if owner => conn.send(&local::frame(kind, &p)),
                    Ok(Some((local::DETACH, p))) if greeted => conn.send(&local::frame(local::DETACH, &p)),
                    Ok(Some((local::END, p))) if greeted && owner => conn.send(&local::frame(local::END, &p)),
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(()) => return far_gone(&mut conn),
                }
            }
        }
        // 宿主发来的：只转输出、“会话结束了”、通知（会话里的钩子推的，宿主清理过）、会话的大小（给能缩放的接入方）、内容简介（会话的说明里
        // 本来就给了这个配对）、并行评审等着定的意见（看得到终端的都看得到它们）和给这一处的回话（图片贴进去了没有、现在的别名、意见定下了没有）。
        // 会话共享给的：评审、改名的都不给；给 Team 外面的只有终端的画面（输出、大小、会话结束了）
        if fds[1].revents & (libc::POLLIN | BAD) != 0 {
            match conn.recv() {
                Ok(Some(data)) => from_host.push(&data),
                Ok(None) | Err(_) => return host_gone(&mut tun),
            }
            loop {
                match from_host.next() {
                    Ok(Some((kind @ (local::OUTPUT | local::EXIT | local::SIZE | local::PAST), p))) => {
                        tun.send(&local::frame(kind, &p))
                    }
                    Ok(Some((kind @ (local::NOTIFY | local::TOPIC | local::PASTED), p))) if !outside => {
                        tun.send(&local::frame(kind, &p))
                    }
                    Ok(Some((kind @ (local::RENAMED | local::REVIEW | local::REVIEWED), p))) if a.shared.is_none() => {
                        tun.send(&local::frame(kind, &p))
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(()) => return host_gone(&mut tun),
                }
            }
        }
        if !tun.tick() || tun.flush().is_err() {
            return far_gone(&mut conn);
        }
        if conn.flush().is_err() {
            return host_gone(&mut tun);
        }
    }
}

fn stop<'a>(kids: impl IntoIterator<Item = &'a Kid>) {
    for k in kids {
        // SAFETY: 给自己分出来的子进程发信号；它已经没了时出错，不管
        unsafe { libc::kill(k.child, libc::SIGTERM) };
    }
}

/// 宿主刚起来、正忙时可能一下没答：多问几次
fn find_session(sid: &str) -> Option<Session> {
    let (dir, sock) = (local::dir(), format!("{}.sock", local::short(sid)));
    for _ in 0..10 {
        match local::ask_status(&dir, &sock) {
            Asked::Alive(st) if st.meta.sid == sid => return Some(Session { said: far::Said::of(&st), meta: st.meta, dir, sock }),
            Asked::Alive(_) | Asked::Gone => return None,
            Asked::Busy => sleep(0.1),
        }
    }
    None
}

/// config.json 里局域网直连开着（manage.rs 的 `lan_on`；读不了的当默认的：开着）
fn lan_wanted() -> bool {
    super::manage::lan_on(&load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default())
}

/// `remote-link 会话编号`（`remote-link --launcher Team 编号 会话编号`：启动器的转接进程，launch.rs）
pub fn cmd_remote_link(args: &[String]) -> R<()> {
    if args.first().is_some_and(|a| a == "--launcher") {
        return super::launch::cmd_launcher_link(&args[1..]);
    }
    arity("cmd_remote_link", args, 1, 1)?;
    let Some(mut at) = find_session(&args[0]) else { return exit(1) };
    // 会话走哪台服务器照它的账号：是哪个 Team 给的账号就走那个 Team 的服务器，别的走这台机器的家（加入的第一个 Team 的；
    // 不在哪个 Team 里时没有，这个会话不经中转）
    let Some(hub) = relay::session_hub(&at.meta.tool, &at.meta.key) else { return exit(EXIT_OFF) };
    let Ok(srv) = relay::server_of(hub)? else { return exit(EXIT_OFF) };
    let sid = at.meta.sid.clone();
    let mut link = Link::new(srv, &sid)?;
    let mut lan = lan::Lan::default();
    let (mut from_host, mut notes) = (Decoder::default(), VecDeque::<(f64, Note)>::new());
    let mut buf = [0u8; 4096];
    // 现在的控制连接上说过的内容简介、别名，什么时候说的（`TOPIC_GAP`）
    let (mut told, mut told_at) = (far::Said::default(), f64::NEG_INFINITY);
    // 宿主不在了（会话结束了）：不是被叫停的
    let mut over = false;
    // 协作的领队：隔 `BOARD_LOOK` 秒看一眼看板最新的编号（说明里带着，手机看到变了再要）
    let lead_of = at.meta.swarm.as_ref().filter(|s| !s.worker).map(|s| s.id.clone());
    let mut board_at = f64::NEG_INFINITY;
    loop {
        let now = monotonic();
        if let Some(id) = lead_of.as_deref().filter(|_| now - board_at >= BOARD_LOOK) {
            board_at = now;
            at.said.board = crate::cmd::swarm::board_latest(id);
        }
        link.reap();
        link.refresh(now, |srv| allowed_now(srv, &sid));
        // 现在共享给了几个：变了会换一条控制连接（refresh），连上时说的那一份里就是新的
        at.said.shared = link.allowed.iter().filter(|a| a.shared.is_some()).count();
        // 局域网直连：开关开着、有允许接入的配对时开端口（共享给的不走它）；开着的地址变了，说明跟着换（连着的话下面再说一遍，没连着的连上了先说）
        if lan.refresh(now, || link.allowed.iter().any(|a| a.shared.is_none()) && lan_wanted()) {
            at.said.lan = lan.addrs();
        }
        // 连上以后先说 ANNOUNCE（带着现在的内容简介、别名、局域网的地址），攒着的通知下面接着推
        let was = link.ctl.is_some();
        if !link.connect_if_due(now, |allowed| announce(&at.meta, &at.said, allowed))? {
            return exit(EXIT_OFF);
        }
        if !was && link.ctl.is_some() {
            (told, told_at) = (at.said.clone(), now);
        }
        let mut waited = lan.fds();
        let Some(woke) = link.wait_with(&mut waited) else { break };
        // 宿主交来的通知；读到头（出错、帧不对）是宿主不在了：这一轮的推完再走
        let mut host_gone = false;
        if woke.stdin {
            match pty::read_some(0, &mut buf) {
                Some(Ok(n)) if n > 0 => from_host.push(&buf[..n]),
                None => {}
                _ => host_gone = true,
            }
            loop {
                match from_host.next() {
                    Ok(Some((local::NOTIFY, p))) => {
                        if let Some(n) = Note::parse(&p).filter(|n| Note::id_ok(&n.id)) {
                            notes.push_back((now, n));
                        }
                    }
                    Ok(Some((local::TOPIC, p))) => at.said.topic = local::topic_text(&String::from_utf8_lossy(&p)),
                    Ok(Some((local::ALIAS, p))) => at.said.alias = local::alias_text(&String::from_utf8_lossy(&p)),
                    Ok(Some((local::TURN, p))) => at.said.turn = local::Turn::from_json(&p),
                    Ok(Some((local::REVIEW, p))) => at.said.review = local::Review::from_json(&p),
                    Ok(Some(_)) => {}
                    Ok(None) => break,
                    Err(()) => {
                        host_gone = true;
                        break;
                    }
                }
            }
            while notes.len() > NOTES_KEPT {
                notes.pop_front();
            }
        }
        match link.ctl.as_mut() {
            Some(c) => {
                for (_, n) in notes.drain(..) {
                    push_note(c, &at.meta, &link.allowed, &n);
                }
                // 内容简介、别名、局域网的地址、协作的队员这一轮、评审等着定的意见变了：在这条控制连接上把说明再说一遍（服务器整份换掉），两次之间
                // 至少隔 TOPIC_GAP 秒——别名是人改的、地址变了旧的就连不上了、队员做完了在等你、评审有意见等你定（别的机器、手机上要马上看到），隔得
                // 够久了马上说（`ALIAS_GAP`）
                let turned = |s: &far::Said| s.turn.as_ref().map(|t| (t.state, t.limit));
                let quick = at.said.alias != told.alias
                    || at.said.lan != told.lan
                    || turned(&at.said) != turned(&told)
                    || at.said.board != told.board
                    || at.said.review != told.review;
                let gap = if quick { ALIAS_GAP } else { TOPIC_GAP };
                if at.said != told && now - told_at >= gap {
                    c.out.extend(announce(&at.meta, &at.said, &link.allowed));
                    (told, told_at) = (at.said.clone(), now);
                }
            }
            None => notes.retain(|(t, _)| now - t < NOTE_KEEP),
        }
        if host_gone {
            over = true;
            break;
        }
        // 局域网里直接连上来、说完了 hello 的；子进程里关掉开着的端口、别的连接（`Link::others`）
        let mut hellos = lan.step(waited.iter().any(|p| p.revents != 0), monotonic());
        link.others = lan.raw_fds();
        link.others.extend(hellos.iter().map(|h| h.stream.as_raw_fd()));
        if !woke.joins.is_empty() {
            link.reap(); // 刚断开的那一处先收走，不占着名额
        }
        for p in &woke.joins {
            link.join(p, |_| (), |j, ()| j.tunnel().and_then(|t| bridge(t, j.a, j.parent, &at)).map_or(1, |()| 0));
        }
        while !hellos.is_empty() {
            let h = hellos.remove(0);
            let fd = h.stream.as_raw_fd();
            link.others.retain(|x| *x != fd);
            link.direct(h, |t, a, parent| bridge(t, a, parent, &at).map_or(1, |()| 0));
        }
    }
    // 收场：告诉服务器会话结束了；子进程把宿主最后说的（“会话结束了”）转完自己会走。会话结束了，它的共享也就没有了
    let srv = link.finish();
    if over {
        share::over(&srv, &sid);
    }
    Ok(())
}

/// 转接进程退出了、没起来时过多久再起（会话宿主、远程启动的后台进程都这样管它）：一次比一次久（5、10、20、40 秒，最多一分钟），
/// 上一次跑了一分钟以上的从头算
#[derive(Default)]
pub(super) struct Respawn {
    started: f64,
    /// 什么时候再起（宿主也拿它记什么时候再看一眼）
    pub(super) next: f64,
    fails: u32,
}

impl Respawn {
    pub(super) fn started(&mut self, now: f64) {
        self.started = now;
    }

    /// 它退出了（或者没起来）
    pub(super) fn failed(&mut self, now: f64) {
        self.fails = if now - self.started > 60.0 { 0 } else { self.fails + 1 };
        self.next = now + (5.0 * f64::from(1u32 << self.fails.min(4))).min(60.0);
    }
}

/// 转接进程的公共部分（会话的 `cmd_remote_link`、远程启动的 launch.rs 的 `cmd_launcher_link`）：在一台服务器上登记成一个会话，
/// 照配对表允许的配对开一条控制连接（断了按退避再连），配对表变了几秒钟内照新的来；接入方来了（JOIN）分出子进程去接
pub(super) struct Link {
    srv: Server,
    sid: String,
    wake: libc::c_int,
    /// 允许接入的配对（各带配对的密钥）
    pub(super) allowed: Vec<Allowed>,
    /// 该接却读不出密钥的配对：隔 SECRET_RETRY 秒再读（read_at：上一次读的时候）
    pub(super) missing: Vec<Peer>,
    read_at: f64,
    /// 配对表、共享的表上一次的样子（还没看过是 None）、什么时候看的
    stamp: Option<(peers::Stamp, peers::Stamp)>,
    checked: f64,
    pub(super) ctl: Option<Ctl>,
    kids: Vec<Kid>,
    /// 最近 10 秒里分出过的子进程（`forked` 去掉再早的）
    forks: VecDeque<Fork>,
    /// 那 10 秒（FORKS_SECS）
    pub(super) forks_secs: f64,
    /// 子进程里另外要关掉的（局域网直连开着的端口、别的连接：调用方每一轮照现在的给）。留着的话这个进程关了它们，对面也看不出来
    pub(super) others: Vec<RawFd>,
    /// 控制连接什么时候再连、接连失败了几次
    next_try: f64,
    fails: u32,
}

/// 这一轮等到的（`Link::wait`）
pub(super) struct Woke {
    /// 标准输入上有动静（读它的是调用方）
    pub(super) stdin: bool,
    /// 服务器说有接入方来了（JOIN 的内容；交给 `Link::join`）
    pub(super) joins: Vec<Vec<u8>>,
}

/// 子进程要接的那一个接入方（`Link::join` 交给子进程的）
pub(super) struct Join<'a> {
    srv: &'a Server,
    ctl: &'a Ctl,
    pub(super) sid: &'a str,
    token: &'a str,
    pub(super) a: &'a Allowed,
    /// 分出它的进程：不在了，子进程也该走
    pub(super) parent: libc::pid_t,
}

impl Join<'_> {
    /// 拿令牌另连一条上去，和接入方握手（核对它有配对的密钥）
    pub(super) fn tunnel(&self) -> io::Result<Tunnel> {
        let mut stream = self.srv.dial(self.ctl.port, "join", self.token, &self.ctl.key, 10.0)?;
        let a = self.a;
        let chan = match &a.shared {
            // 共享给 Team 里的设备：先要它拿设备密钥证明（光算得出密钥的不认）
            Some(Shared::Team(key)) => member::handshake_host(&mut stream, self.srv, &a.peer, key, &a.secret, self.sid)?,
            _ => {
                let allowed = |pid: &str| (pid == a.peer.pid).then(|| (&a.peer, a.secret.clone()));
                relay::handshake_host(&mut stream, self.sid, &self.srv.fp, allowed)?.0
            }
        };
        Tunnel::new(stream, chan)
    }
}

impl Link {
    /// 登记成 sid 这个会话（还没连：`connect_if_due`）；收结束的信号
    pub(super) fn new(srv: Server, sid: &str) -> R<Link> {
        let wake = sig::install()?;
        Ok(Link {
            srv,
            sid: sid.to_string(),
            wake,
            allowed: Vec::new(),
            missing: Vec::new(),
            read_at: f64::NEG_INFINITY,
            stamp: None,
            checked: f64::NEG_INFINITY,
            ctl: None,
            kids: Vec::new(),
            forks: VecDeque::new(),
            forks_secs: FORKS_SECS,
            others: Vec::new(),
            next_try: 0.0,
            fails: 0,
        })
    }

    /// 收走退出了的子进程，交出正常退出的那些的退出码
    pub(super) fn reap(&mut self) -> Vec<i32> {
        let mut codes = Vec::new();
        self.kids.retain(|k| {
            let mut status = 0;
            // SAFETY: status 是有效的；child 是自己分出来的子进程
            let r = unsafe { libc::waitpid(k.child, &mut status, libc::WNOHANG) };
            if r == k.child && libc::WIFEXITED(status) {
                codes.push(libc::WEXITSTATUS(status));
            }
            r == 0
        });
        codes
    }

    /// 隔 PEERS_EVERY 秒看一眼配对表、共享的表。变了（有读不出密钥的配对时，隔 SECRET_RETRY 秒也算）、有共享到期了就照新的（allowed_now
    /// 算的：允许的、读不出密钥的）来：不该再接着的子进程（不让了、改成只看了、取消配对了）结束掉，它们留着等收走；换一条控制连接（新的票据上是
    /// 新的那几个配对），旧的直接断开，一个都不让了就告诉服务器会话没了。这一轮看了是 true（调用方隔一阵要看的别的也跟着看）
    pub(super) fn refresh(&mut self, now: f64, allowed_now: impl FnOnce(&Server) -> (Vec<Allowed>, Vec<Peer>)) -> bool {
        if now - self.checked < PEERS_EVERY {
            return false;
        }
        self.checked = now;
        let s = (peers::stamp(), share::stamp());
        let over = self.allowed.iter().any(|a| a.until <= time());
        if self.stamp != Some(s) || over || (!self.missing.is_empty() && now - self.read_at >= SECRET_RETRY) {
            (self.stamp, self.read_at) = (Some(s), now);
            let (fresh, missing) = allowed_now(&self.srv);
            self.missing = missing;
            if shape(&fresh) != shape(&self.allowed) {
                let keep = shape(&fresh);
                stop(self.kids.iter().filter(|k| !keep.contains(&(k.pid.clone(), k.access))));
                self.allowed = fresh;
                if let Some(old) = self.ctl.take() {
                    if self.allowed.is_empty() {
                        bye(old);
                    }
                }
                (self.next_try, self.fails) = (now, 0);
            } else {
                // 和转接无关的变了（启动器：开关了远程启动、远程管理，launch.rs 照它重新说一遍说明）：换成新的，连接照旧
                self.allowed = fresh;
            }
        }
        true
    }

    /// 没连着、有允许的配对、到时候了：连上服务器，先说 first 封的（ANNOUNCE）。false：这台机器用不了中转（子进程都结束掉了；
    /// 调用方退出，退出码 EXIT_OFF）
    pub(super) fn connect_if_due(&mut self, now: f64, first: impl FnOnce(&[Allowed]) -> Vec<u8>) -> R<bool> {
        if self.ctl.is_some() || self.allowed.is_empty() || now < self.next_try {
            return Ok(true);
        }
        match connect_as(&self.srv, &self.sid, &self.allowed, first(&self.allowed), self.fails)? {
            Ok(c) => {
                self.ctl = Some(c);
                self.fails = 0;
            }
            Err(Some(wait)) => {
                self.fails += 1;
                self.next_try = now + jitter(wait);
            }
            Err(None) => {
                stop(&self.kids);
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// 等一会儿（最多 1 秒）：信号、标准输入、控制连接。收到要结束的信号是 None。控制连接这一轮照常读写（`ctl_step`），
    /// 断了按退避再连
    pub(super) fn wait(&mut self) -> Option<Woke> {
        self.wait_with(&mut [])
    }

    /// 同 [`Link::wait`]，另外一起等 extra（局域网直连的端口、连接：等完了各项的 revents 填好交回去）
    pub(super) fn wait_with(&mut self, extra: &mut [libc::pollfd]) -> Option<Woke> {
        let ctl_fd = self.ctl.as_ref().map_or(-1, |c| c.stream.as_raw_fd());
        let ctl_out = self.ctl.as_ref().is_some_and(|c| !c.out.is_empty());
        let mut fds = vec![
            libc::pollfd { fd: self.wake, events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: ctl_fd, events: libc::POLLIN | if ctl_out { libc::POLLOUT } else { 0 }, revents: 0 },
        ];
        fds.extend_from_slice(extra);
        // SAFETY: fds 是有效的数组（长度照实给）；被信号打断就是要它马上回来
        unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, 1000) };
        for (x, got) in extra.iter_mut().zip(&fds[3..]) {
            x.revents = got.revents;
        }
        if fds[0].revents != 0 || sig::pending() {
            let got = sig::take(self.wake);
            if [libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGQUIT].into_iter().any(|s| got.has(s)) {
                return None;
            }
        }
        let mut woke = Woke { stdin: fds[1].revents != 0, joins: Vec::new() };
        if let Some(c) = self.ctl.as_mut() {
            let ready = fds[2].revents & (libc::POLLIN | libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0;
            match ctl_step(c, ready) {
                Ok(list) => woke.joins = list.into_iter().filter(|(kind, _)| *kind == relay::F_JOIN).map(|(_, p)| p).collect(),
                Err(()) => {
                    self.ctl = None;
                    self.fails += 1;
                    self.next_try = monotonic() + jitter((2.0 * f64::from(1u32 << self.fails.min(5))).min(60.0));
                }
            }
        }
        Some(woke)
    }

    /// 服务器说有接入方来了（JOIN：令牌、配对编号）：是允许的配对（或者共享给的）、还有余地（`room`）时，
    /// 分出一个子进程做 run（退出码是它返回的；admit 在这一头先看一眼、记一笔，交出给子进程的）。不然不理：接入方那头等一会儿，
    /// 服务器告诉它这边没来
    pub(super) fn join<T>(&mut self, payload: &[u8], admit: impl FnOnce(&Allowed) -> T, run: impl FnOnce(&Join, T) -> i32) {
        let now = monotonic();
        recent(&mut self.forks, now, self.forks_secs);
        let close = self.closing();
        let Some(ctl) = self.ctl.as_ref() else { return };
        let Some(j) = std::str::from_utf8(payload).ok().and_then(|s| json::loads(s).ok()).and_then(|j| j.as_dict()) else { return };
        let (Some(token), Some(pid)) = (j.str("token").filter(|t| peers::hex32(t)), j.str("pid")) else { return };
        let Some(a) = self.allowed.iter().find(|a| *a.peer.pid == *pid) else { return };
        let way = if a.shared.is_some() { Way::Lent } else { Way::Relay };
        if !room(&self.kids, &self.forks, way, &pid, now) {
            return;
        }
        let given = admit(a);
        self.forks.push_back(Fork { at: now, way, pid: pid.to_string() });
        let (srv, sid) = (&self.srv, self.sid.as_str());
        let kid = |parent| run(&Join { srv, ctl, sid, token: &token, a, parent }, given);
        if let Some(child) = fork_kid(&close, kid) {
            self.kids.push(Kid { child, pid: pid.to_string(), access: a.peer.incoming, way, at: now });
        }
    }

    /// 局域网里直接连上来、说完了 hello 的（lan.rs）：和 JOIN 一样，是允许接入的配对、还有余地（`room`）时分出一个子进程接着握手
    /// （hello 已经读过了），成了做 run（交给它通道、对上的配对、分出它的进程；退出码是它返回的）。不然直接关掉：接入方照旧经服务器中转
    pub(super) fn direct(&mut self, h: lan::Hello, run: impl FnOnce(Tunnel, &Allowed, libc::pid_t) -> i32) {
        let (now, way) = (monotonic(), Way::Direct);
        recent(&mut self.forks, now, self.forks_secs);
        let close = self.closing();
        // 会话共享给的不从这里进（说明里没给它们局域网的地址）
        let Some(a) = self.allowed.iter().find(|a| a.peer.pid == h.pid && a.shared.is_none()) else { return };
        if !room(&self.kids, &self.forks, way, &a.peer.pid, now) {
            return;
        }
        self.forks.push_back(Fork { at: now, way, pid: a.peer.pid.clone() });
        let (sid, fp) = (self.sid.as_str(), self.srv.fp.as_str());
        let lan::Hello { stream: mut s, hello, .. } = h;
        let kid = move |parent| {
            let allowed = |pid: &str| (pid == a.peer.pid).then(|| (&a.peer, a.secret.clone()));
            let made = s.set_nonblocking(false).and_then(|()| relay::handshake_host_from(&mut s, &hello, sid, fp, allowed));
            match made.and_then(|(chan, _)| Tunnel::new(s, chan)) {
                Ok(t) => run(t, a, parent),
                Err(_) => 1,
            }
        };
        if let Some(child) = fork_kid(&close, kid) {
            self.kids.push(Kid { child, pid: a.peer.pid.clone(), access: a.peer.incoming, way, at: now });
        }
    }

    /// 分出的子进程里要关掉的：控制连接、调用方说的别的（`others`）
    fn closing(&self) -> Vec<RawFd> {
        self.ctl.iter().map(|c| c.stream.as_raw_fd()).chain(self.others.iter().copied()).collect()
    }

    /// 收场：告诉服务器会话结束了；子进程把手上的做完自己会走，等它们一会儿（3 秒），还没走的结束掉。交出那台服务器
    pub(super) fn finish(mut self) -> Server {
        if let Some(c) = self.ctl.take() {
            bye(c);
        }
        let end = monotonic() + 3.0;
        while !self.kids.is_empty() && monotonic() < end {
            sleep(0.05);
            self.reap();
        }
        stop(&self.kids);
        self.srv
    }
}

/// 分出过的子进程只留最近 secs 秒的
fn recent(forks: &mut VecDeque<Fork>, now: f64, secs: f64) {
    while forks.front().is_some_and(|f| now - f.at > secs) {
        forks.pop_front();
    }
}

/// 还能不能为 pid 再分出一个子进程（kids：转接着的；forks：最近 10 秒里分出过的）。三样分开算，谁也占不掉谁的：
/// - 配对过的经服务器来：转接着的（局域网里直接连上来、分出不到 YOUNG_FOR 秒的不算）没到 MAX_KIDS 个、最近分出的没到 FORKS_PER_10S 个
/// - 局域网里直接连上来：转接着的（连同还在握手的）没到 MAX_KIDS 个、最近分出的没到 DIRECT_PER_10S 个
/// - 会话共享给的：这一个共享转接着的没到 LENT_EACH 个、最近分出的没到 FORKS_PER_10S 个
fn room(kids: &[Kid], forks: &VecDeque<Fork>, way: Way, pid: &str, now: f64) -> bool {
    let busy = |which: &dyn Fn(&Kid) -> bool| kids.iter().filter(|k| which(k)).count();
    let lately = forks.iter().filter(|f| f.way == way && (way != Way::Lent || f.pid == pid)).count();
    match way {
        Way::Relay => {
            busy(&|k| k.way == Way::Relay || (k.way == Way::Direct && now - k.at >= YOUNG_FOR)) < MAX_KIDS && lately < FORKS_PER_10S
        }
        Way::Direct => busy(&|k| k.way != Way::Lent) < MAX_KIDS && lately < DIRECT_PER_10S,
        Way::Lent => busy(&|k| k.way == Way::Lent && k.pid == pid) < LENT_EACH && lately < FORKS_PER_10S,
    }
}

/// 为一个接入方分出一个子进程做 run（交给它的是分出它的那个进程的编号：那个进程不在了，子进程也该走），子进程做完直接 _exit，
/// 退出码是 run 返回的。close：子进程里先关掉的（`Link::closing`）。分不出来是 None
fn fork_kid(close: &[RawFd], run: impl FnOnce(libc::pid_t) -> i32) -> Option<libc::pid_t> {
    // SAFETY: getpid 没有参数、不会失败
    let me = unsafe { libc::getpid() };
    // SAFETY: 这个进程只有一条线程；子进程里只用自己这一份内存、新开的连接，做完直接 _exit（不跑父进程的收尾）
    match unsafe { libc::fork() } {
        0 => {
            sig::reset();
            // 关掉从父进程带来的控制连接、局域网直连的端口和别的连接（父进程那一份不受影响；不关的话父进程断开它们时对面看不到）。
            // 之后这个子进程不再读写它们（控制连接只用里面记着的端口和票据密钥），最后是 _exit，不会再关一次
            for fd in close {
                // SAFETY: 关的是从父进程带来的、这个子进程不再用的
                unsafe { libc::close(*fd) };
            }
            let code = run(me);
            // SAFETY: 子进程到此为止
            unsafe { libc::_exit(code) }
        }
        child if child > 0 => Some(child),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 配对过的、局域网里直接连上来的、会话共享给的：名额各算各的
    #[test]
    fn seats_do_not_crowd_each_other_out() {
        let kid = |way, pid: &str, at| Kid { child: 0, pid: pid.into(), access: Incoming::View, way, at };
        let fork = |way, pid: &str| Fork { at: 100.0, way, pid: pid.into() };
        let none = VecDeque::new();
        // 两个共享各接着两处：它们自己满了，配对过的四处一处不少，别的共享照样
        let mut kids: Vec<Kid> = ["s1", "s1", "s2", "s2"].iter().map(|p| kid(Way::Lent, p, 100.0)).collect();
        let open = |kids: &[Kid], way, pid: &str| room(kids, &none, way, pid, 101.0);
        assert!(!open(&kids, Way::Lent, "s1") && !open(&kids, Way::Lent, "s2") && open(&kids, Way::Lent, "s3"));
        assert!(open(&kids, Way::Relay, "p1") && open(&kids, Way::Direct, "p1"));
        kids.extend((0..MAX_KIDS - 1).map(|_| kid(Way::Relay, "p1", 100.0)));
        assert!(open(&kids, Way::Relay, "p2") && open(&kids, Way::Direct, "p2"));
        // 直接连上来的头一阵不算进经服务器的，过了握手的时限就算；直接连上来的自己总是算
        kids.push(kid(Way::Direct, "p1", 100.0));
        assert!(open(&kids, Way::Relay, "p2") && !open(&kids, Way::Direct, "p2"));
        assert!(!room(&kids, &none, Way::Relay, "p2", 100.0 + YOUNG_FOR));
        assert!(room(&kids, &none, Way::Lent, "s3", 100.0 + YOUNG_FOR), "配对过的满了，共享的照旧");
        // 一阵子里分出过几次：也各算各的（同一个共享算在一起）
        let mut forks: VecDeque<Fork> = (0..FORKS_PER_10S).map(|_| fork(Way::Lent, "s1")).collect();
        let open = |forks: &VecDeque<Fork>, way, pid: &str| room(&[], forks, way, pid, 101.0);
        assert!(!open(&forks, Way::Lent, "s1") && open(&forks, Way::Lent, "s2"));
        assert!(open(&forks, Way::Relay, "p1") && open(&forks, Way::Direct, "p1"));
        forks.extend((0..DIRECT_PER_10S).map(|_| fork(Way::Direct, "p1")));
        assert!(open(&forks, Way::Relay, "p1") && !open(&forks, Way::Direct, "p2"));
        forks.extend((0..FORKS_PER_10S).map(|_| fork(Way::Relay, "p1")));
        assert!(!open(&forks, Way::Relay, "p2") && open(&forks, Way::Lent, "s2"));
        recent(&mut forks, 110.0, FORKS_SECS);
        assert_eq!(forks.len(), 2 * FORKS_PER_10S + DIRECT_PER_10S);
        recent(&mut forks, 110.5, FORKS_SECS);
        assert!(forks.is_empty());
    }

    #[test]
    fn waits_are_spread_out() {
        let got: Vec<f64> = (0..200).map(|_| jitter(4.0)).collect();
        assert!(got.iter().all(|w| (2.0..6.0).contains(w)), "{got:?}");
        assert!(got.iter().any(|w| *w < 3.0) && got.iter().any(|w| *w > 5.0), "错开了：{got:?}");
    }
}
