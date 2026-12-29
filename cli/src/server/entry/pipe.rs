//! 入口转连接的循环（`cca-core team-entry` 平常就在这里面）。
//!
//! 一个线程：`libc::poll` 看着监听的套接字、所有连接和一个叫醒用的套接字；套接字都不阻塞。设备连进来一条，就往 Team 的服务器
//! （`--to`）连一条，先对服务器说入口的那一行（`Key::hello`），然后两条原样对接：里面是什么这里不看。
//!
//! - 连服务器（要查名字、要等）在另起的线程里做，连好了交回来（`Shared::dialed`）：一台连不上的服务器拖不住别的连接
//! - 一头说完了（读到头）：还没转给另一头的先写完，再把“说完了”传过去（关掉写的那一半），另一头照样可以接着说；两头都说完、
//!   都写完了才算结束。一头出了错：两头一起关掉
//! - 一头写不动：先不读另一头（让发的那一头自己慢下来），攒着的最多 `queue`
//! - 上限（同时几条、同一个 IP 几条）只是为了这台机器自己不被占满；真的限额在服务器上照设备的地址算。时限也只是兜底：
//!   服务器、设备各自有更短的
//! - 隔一会儿问服务器一声（ping）：管理员看得到这个入口最近一次连上来是什么时候；连不上、不认的在日志里说（同样的话不重复说）

use super::{dial, ping, Key, Kind, Pinged, LEAD};
use crate::py::fail::os_error_text;
use crate::py::{time, R};
use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// 一次最多读这么多
const CHUNK: usize = 65536;

/// 几个上限和时限（测试里换小的）
#[derive(Clone, Copy, Debug)]
pub struct Knobs {
    /// 同时转几条连接（和服务器的数据端口一样多）
    pub conn_max: usize,
    /// 同一个 IP 同时几条
    pub conn_ip: usize,
    /// 同时最多几条正在连服务器的
    pub dials: usize,
    /// 一头还没转出去的超过这么多，就先不从另一头读
    pub queue: usize,
    /// 连服务器最多等多久。比设备连数据端口等回话的最短时限（宿主 6 秒：cmd/remote/relay.rs 的 dial）短：连不上服务器时先告诉
    /// 设备一声，它才来得及换别的地址
    pub dial_wait: Duration,
    /// 两头这么久（秒）都没有字节的断开。要比服务器上最长的那个时限（直推的手机收通知的连接：`LISTEN_IDLE`）长
    pub idle: f64,
    /// 一头已经说完了：这么久（秒）没有字节就断开
    pub linger: f64,
    /// 多久（秒）问服务器一声（起来时先问一次；NaN：不问，测试用）
    pub ping_every: f64,
    /// 没有动静时多久醒一次，毫秒
    pub poll_ms: i32,
}

impl Knobs {
    pub const DEFAULT: Knobs = Knobs {
        conn_max: super::super::RELAY_CONN,
        conn_ip: super::super::RELAY_CONN_IP,
        dials: 64,
        queue: super::super::RELAY_QUEUE,
        dial_wait: Duration::from_secs(4),
        idle: 1200.0,
        linger: 30.0,
        ping_every: 60.0,
        poll_ms: 1000,
    };
}

/// 起来要的几样
pub struct Cfg {
    /// 转到哪里：(主机, 端口)
    pub to: (String, u16),
    pub key: Arc<Key>,
    /// Team 的编号
    pub team: String,
    pub knobs: Knobs,
}

/// 一条连接的一头
struct Side {
    sock: TcpStream,
    /// 要写给它、还没写出去的
    out: VecDeque<u8>,
    /// 它说完了（读到头了）
    eof: bool,
    /// 已经告诉它“对面说完了”（关掉了写的那一半）
    fin: bool,
    /// 对面写不动：先不读这一头
    paused: bool,
}

impl Side {
    fn new(sock: TcpStream) -> Side {
        Side { sock, out: VecDeque::new(), eof: false, fin: false, paused: false }
    }

    /// 现在想看它的什么：说完了的、停着的不读；有没写完的才看能不能写。0 是不看它
    fn wants(&self) -> libc::c_short {
        let read = if self.eof || self.paused { 0 } else { libc::POLLIN };
        read | if self.out.is_empty() { 0 } else { libc::POLLOUT }
    }
}

/// 对接着的一对：设备那一头、服务器那一头
struct Pair {
    client: Side,
    /// 还在连服务器的时候没有（这时不读设备那一头：它发来的先留在系统的缓冲里）
    up: Option<Side>,
    /// 设备的地址
    ip: String,
    /// 最后一次有字节是什么时候（单调时钟）
    seen: f64,
}

/// (这一头, 另一头)；还在连服务器的是 None
fn sides(p: &mut Pair, is_up: bool) -> Option<(&mut Side, &mut Side)> {
    let Pair { client, up, .. } = p;
    let up = up.as_mut()?;
    Some(if is_up { (up, client) } else { (client, up) })
}

/// 那一头说完了、要转给 to 的也都写出去了：把“说完了”传给 to
fn pass_fin(eof: bool, to: &mut Side) {
    if eof && to.out.is_empty() && !to.fin {
        let _ = to.sock.shutdown(Shutdown::Write);
        to.fin = true;
    }
}

/// 别的线程交回来的东西
struct Shared {
    /// 连好了（或者没连上）的：(哪一对, 结果)
    dialed: Mutex<Vec<(u64, io::Result<TcpStream>)>>,
    /// 问了一声的结果
    pinged: Mutex<Option<Pinged>>,
    /// 叫醒转连接的线程用的那一对的一头
    wake_w: UnixStream,
}

impl Shared {
    fn wake(&self) {
        let mut w = &self.wake_w;
        let _ = w.write(&[0]); // 满了：已经有没读走的，照样会醒
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn pollfd(sock: &impl AsRawFd, events: libc::c_short) -> libc::pollfd {
    libc::pollfd { fd: sock.as_raw_fd(), events, revents: 0 }
}

/// 测试里叫它停下
#[cfg(test)]
pub type Stop = Arc<std::sync::atomic::AtomicBool>;

struct Forward {
    l: TcpListener,
    cfg: Cfg,
    shared: Arc<Shared>,
    wake_r: UnixStream,
    /// 编号 → 一对连接
    pairs: HashMap<u64, Pair>,
    last_id: u64,
    /// 每个 IP 现在几条
    per_ip: HashMap<String, usize>,
    /// 正在连服务器的有几条
    dialing: usize,
    scratch: Vec<u8>,
    /// 上一次问服务器是什么时候；是不是正问着
    ping_at: f64,
    pinging: bool,
    /// 日志里上一次说的是哪一句
    said: Option<String>,
    #[cfg(test)]
    stop: Option<Stop>,
}

/// 在 l 上一直接连接、转到 cfg.to（不返回）。起不来（叫醒用的套接字建不了）是 Err
pub fn run(l: TcpListener, cfg: Cfg) -> R<()> {
    forward(
        l,
        cfg,
        #[cfg(test)]
        None,
    )?
    .serve();
    Ok(())
}

/// 测试里：stop 成了 true 就返回
#[cfg(test)]
pub fn run_until(l: TcpListener, cfg: Cfg, stop: Stop) -> R<()> {
    forward(l, cfg, Some(stop))?.serve();
    Ok(())
}

fn forward(l: TcpListener, cfg: Cfg, #[cfg(test)] stop: Option<Stop>) -> R<Forward> {
    l.set_nonblocking(true)?;
    let (wake_r, wake_w) = UnixStream::pair()?;
    wake_r.set_nonblocking(true)?;
    wake_w.set_nonblocking(true)?;
    Ok(Forward {
        l,
        cfg,
        shared: Arc::new(Shared { dialed: Mutex::new(Vec::new()), pinged: Mutex::new(None), wake_w }),
        wake_r,
        pairs: HashMap::new(),
        last_id: 0,
        per_ip: HashMap::new(),
        dialing: 0,
        scratch: vec![0; CHUNK],
        ping_at: f64::NEG_INFINITY,
        pinging: false,
        said: None,
        #[cfg(test)]
        stop,
    })
}

impl Forward {
    fn serve(&mut self) {
        let mut swept = f64::NEG_INFINITY;
        let (mut fds, mut ids): (Vec<libc::pollfd>, Vec<(u64, bool)>) = (Vec::new(), Vec::new());
        loop {
            #[cfg(test)]
            if self.stop.as_ref().is_some_and(|stop| stop.load(std::sync::atomic::Ordering::SeqCst)) {
                return;
            }
            fds.clear();
            ids.clear();
            fds.push(pollfd(&self.l, libc::POLLIN));
            fds.push(pollfd(&self.wake_r, libc::POLLIN));
            for (id, p) in &self.pairs {
                let Some(up) = &p.up else { continue };
                for (side, is_up) in [(&p.client, false), (up, true)] {
                    let events = side.wants();
                    if events != 0 {
                        fds.push(pollfd(&side.sock, events));
                        ids.push((*id, is_up));
                    }
                }
            }
            // SAFETY: fds 是有效的数组，长度就是传进去的那个；poll 只往各项的 revents 里写
            let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, self.cfg.knobs.poll_ms) };
            if n < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                time::sleep(0.2);
                continue;
            }
            let now = time::monotonic();
            if n > 0 {
                for (i, fd) in fds.iter().enumerate() {
                    if fd.revents == 0 {
                        continue;
                    }
                    match (i, ids.get(i.wrapping_sub(2))) {
                        (0, _) => self.accept(now),
                        (1, _) => self.woken(now),
                        (_, Some((id, is_up))) => self.ready(*id, *is_up, fd.events, fd.revents, now),
                        _ => {}
                    }
                }
            }
            if now - swept >= 1.0 {
                swept = now;
                self.sweep(now);
            }
        }
    }

    /// 接进来一条（一次接一条，还有的话下一轮接着接）：往服务器连一条（在另起的线程里）。满了的直接关掉：设备换一个地址连
    fn accept(&mut self, now: f64) {
        let Ok((sock, addr)) = self.l.accept() else { return };
        let k = self.cfg.knobs;
        let ip = addr.ip().to_canonical().to_string();
        let full = self.pairs.len() >= k.conn_max || self.dialing >= k.dials;
        if full || self.per_ip.get(&ip).copied().unwrap_or(0) >= k.conn_ip || sock.set_nonblocking(true).is_err() {
            return;
        }
        let _ = sock.set_nodelay(true);
        self.last_id += 1;
        let id = self.last_id;
        *self.per_ip.entry(ip.clone()).or_insert(0) += 1;
        self.pairs.insert(id, Pair { client: Side::new(sock), up: None, ip, seen: now });
        self.dialing += 1;
        let (shared, to) = (Arc::clone(&self.shared), self.cfg.to.clone());
        let spawned = std::thread::Builder::new().name("dial".into()).spawn(move || {
            let got = dial(&to, k.dial_wait);
            lock(&shared.dialed).push((id, got));
            shared.wake();
        });
        if spawned.is_err() {
            self.dialing = self.dialing.saturating_sub(1);
            self.drop_pair(id);
        }
    }

    /// 别的线程交了东西回来：连好了的、问了一声的结果
    fn woken(&mut self, now: f64) {
        let mut buf = [0u8; 256];
        let mut r = &self.wake_r;
        let _ = r.read(&mut buf);
        let dialed = std::mem::take(&mut *lock(&self.shared.dialed));
        for (id, got) in dialed {
            self.dialing = self.dialing.saturating_sub(1);
            self.dialed(id, got, now);
        }
        let pinged = lock(&self.shared.pinged).take();
        if let Some(got) = pinged {
            self.pinging = false;
            self.say(&got);
        }
    }

    /// 往服务器的那一条连好了：先排上入口的那一行，两条对接起来。没连上：告诉设备一声（它换一个地址连）、关掉
    fn dialed(&mut self, id: u64, got: io::Result<TcpStream>, now: f64) {
        // 设备那一头已经没了：got 里的连接跟着关掉
        let Some(p) = self.pairs.get_mut(&id) else { return };
        let up = got.and_then(|sock| sock.set_nonblocking(true).map(|()| sock));
        match (up, self.cfg.key.hello(&self.cfg.team, Kind::Pipe, &p.ip, time::time())) {
            (Ok(sock), Ok(hello)) => {
                let mut side = Side::new(sock);
                side.out.extend(hello);
                (p.up, p.seen) = (Some(side), now);
            }
            (Err(e), _) => {
                let mut w = &p.client.sock;
                let _ = w.write(format!("{LEAD}ERR upstream\n").as_bytes());
                self.drop_pair(id);
                self.say(&Pinged::Unreachable(os_error_text(&e)));
            }
            (Ok(_), Err(_)) => self.drop_pair(id),
        }
    }

    /// 一条连接有动静。出错、挂断时读和写都算有动静，再照当初想看的筛一遍；先写后读（和 relay.rs 一样）
    fn ready(&mut self, id: u64, is_up: bool, wanted: libc::c_short, got: libc::c_short, now: f64) {
        if wanted & libc::POLLOUT != 0 && got & !libc::POLLIN != 0 && !self.writable(id, is_up, now) {
            return self.drop_pair(id);
        }
        if wanted & libc::POLLIN != 0 && got & !libc::POLLOUT != 0 && !self.readable(id, is_up, now) {
            return self.drop_pair(id);
        }
        self.settle(id);
    }

    /// 能读了：读到的排给另一头。false：出了错，这一对不要了
    fn readable(&mut self, id: u64, is_up: bool, now: f64) -> bool {
        let queue = self.cfg.knobs.queue;
        let Some(p) = self.pairs.get_mut(&id) else { return true };
        let Some((x, y)) = sides(p, is_up) else { return true };
        let mut r = &x.sock;
        let moved = match r.read(&mut self.scratch) {
            Ok(0) => {
                x.eof = true;
                false
            }
            Ok(n) => {
                y.out.extend(self.scratch.get(..n).unwrap_or_default());
                x.paused = y.out.len() > queue;
                true
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => false,
            Err(_) => return false,
        };
        if moved {
            p.seen = now;
        }
        true
    }

    /// 能写了。没写出去的在一个环形的缓冲区里：是前后两段，前一段全写出去了才接着写后一段。false：出了错，这一对不要了
    fn writable(&mut self, id: u64, is_up: bool, now: f64) -> bool {
        let queue = self.cfg.knobs.queue;
        let Some(p) = self.pairs.get_mut(&id) else { return true };
        let Some((x, y)) = sides(p, is_up) else { return true };
        let (head, tail) = x.out.as_slices();
        let mut w = &x.sock;
        let n = match w.write(head) {
            Ok(n) if n == head.len() && !tail.is_empty() => n.saturating_add(w.write(tail).unwrap_or(0)),
            Ok(n) => n,
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => return true,
            Err(_) => return false,
        };
        x.out.drain(..n.min(x.out.len()));
        // 写出去不少了：另一头接着读
        if y.paused && x.out.len() < queue / 2 {
            y.paused = false;
        }
        if n > 0 {
            p.seen = now;
        }
        true
    }

    /// 有过动静以后收拾一下：一头说完了、要转给另一头的也都写出去了，就把“说完了”传过去；两头都说完、都写完了：这一对结束
    fn settle(&mut self, id: u64) {
        let Some(p) = self.pairs.get_mut(&id) else { return };
        let Pair { client, up, .. } = p;
        let Some(up) = up.as_mut() else { return };
        pass_fin(client.eof, up);
        pass_fin(up.eof, client);
        if client.eof && up.eof && client.out.is_empty() && up.out.is_empty() {
            self.drop_pair(id);
        }
    }

    /// 不要这一对了：两头都关掉
    fn drop_pair(&mut self, id: u64) {
        let Some(p) = self.pairs.remove(&id) else { return };
        match self.per_ip.get_mut(&p.ip) {
            Some(n) if *n > 1 => *n -= 1,
            _ => {
                self.per_ip.remove(&p.ip);
            }
        }
    }

    /// 每秒一次：太久没有字节的断开；到点了问服务器一声
    fn sweep(&mut self, now: f64) {
        let k = self.cfg.knobs;
        let old: Vec<u64> = self
            .pairs
            .iter()
            .filter(|(_, p)| {
                // 还在连服务器的：连的那条线程自己有时限，到时会交回来
                let Some(up) = &p.up else { return false };
                now - p.seen > if p.client.eof || up.eof { k.linger } else { k.idle }
            })
            .map(|(id, _)| *id)
            .collect();
        for id in old {
            self.drop_pair(id);
        }
        if !self.pinging && now - self.ping_at >= k.ping_every {
            (self.ping_at, self.pinging) = (now, true);
            let (shared, to) = (Arc::clone(&self.shared), self.cfg.to.clone());
            let (key, team) = (Arc::clone(&self.cfg.key), self.cfg.team.clone());
            let spawned = std::thread::Builder::new().name("ping".into()).spawn(move || {
                let got = ping(&to, &key, &team, k.dial_wait);
                *lock(&shared.pinged) = Some(got);
                shared.wake();
            });
            self.pinging = spawned.is_ok();
        }
    }

    /// 连服务器的结果在日志里说一句；和上一次说的一样就不说
    fn say(&mut self, got: &Pinged) {
        let line = got.said(&format!("{}:{}", self.cfg.to.0, self.cfg.to.1), &self.cfg.key);
        if self.said.as_deref() != Some(&line) {
            crate::err!("{line}");
            self.said = Some(line);
        }
    }
}
