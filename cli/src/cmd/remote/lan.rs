//! 局域网直连（4.0.2，docs/dev/remote.md「局域网直连」）：别的设备和这台机器在同一个局域网里时，不经服务器中转，直接连到会话的转接进程。
//!
//! - 宿主这头（link.rs 的 `cmd_remote_link`）：在这台机器物理网卡的私有 IPv4 地址上各开一个端口（[`Lan`]），写进会话的说明
//!   （`far::dir_doc` 的 `lan`：封给配对的，服务器看不到）。连上来的先说握手的第一段（hello，和经中转时一样）：转接进程在这里看一眼
//!   它说的是哪个配对，是允许接入的才分出子进程接着握手（`Link::direct`）；别的（不认识的配对、不是这个格式的、几秒钟没说完的）直接关掉
//! - 接入的这头（attach.rs；手机上是 CcaRemoteKit 的 `Client.link`）：说明里的地址有和这台机器的哪块网卡在同一个网段里的，先直接连
//!   （[`dial`]，连上、握手合起来一两秒），不成再照旧经服务器中转
//! - 连上以后握手、通道、帧和经中转的一模一样：端到端加密照旧，局域网里别的设备看得到的也只是密文
//!
//! 开关是 config.json 的 `remote_lan`（默认开，`cca remote lan on|off`，manage.rs 的 `lan_on`）：关了的话开着的会话十几秒内关掉端口、
//! 说明里不再写。这台 Mac 开着防火墙时不开端口：cca-core 是 ad-hoc 签名的，一开端口防火墙就弹窗问要不要允许传入的连接，每次更新以后还要再问。
//! 测试用 `CCA_REMOTE_LAN`（逗号隔开的 IPv4 地址，空的是一个都不开）换掉照网卡找的那几个地址。

use super::crypto::{self, Channel};
use super::peers::Peer;
use super::relay::{self, Tunnel};
use crate::cmd::corenet::virtual_iface;
use crate::py::proc::{env_set, environ, getenv, Cmd as Proc, In, Out};
use crate::py::time::monotonic;
use std::cell::Cell;
use std::io::{self, Read};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::time::Duration;

/// 最多在几个地址上开（说明里最多写几个；接入这头也只认这么多）
pub const MAX_ADDRS: usize = 4;
/// 隔多久看一眼开关和这台机器的地址（换了 Wi-Fi、插上网线）
const CHECK_EVERY: f64 = 10.0;
/// 防火墙开着时隔多久再问一次
const FIREWALL_AGAIN: f64 = 300.0;
/// 连上来的最多等几秒说完 hello
const HELLO_WAIT: f64 = 3.0;
/// 同时最多留几条还没说完 hello 的连接（再多就关掉最早的）
const PENDING_MAX: usize = 8;
/// 接入这头：连多久、握手等多久（同一个局域网里都是几毫秒的事）
const CONNECT_WAIT: Duration = Duration::from_millis(800);
const HANDSHAKE_WAIT: Duration = Duration::from_millis(1500);
/// 接入这头：直接连没成以后，这么久之内同一个进程里重新接时不再先试（地址对不上的局域网里每次都要白等）
const SKIP_AFTER_MISS: f64 = 60.0;
/// 容器、虚拟机的网桥（docker、VMware、VirtualBox、macOS 的共享网络……）和苹果设备之间的直连网卡：那边不是用户的手机、电脑，不开
const NOT_LAN: [&str; 14] =
    ["docker", "br-", "veth", "virbr", "vmnet", "vboxnet", "bridge", "lxc", "lxd", "cni", "podman", "awdl", "llw", "anpi"];

/// 这台机器的一块网卡上的一个 IPv4 地址
#[derive(Clone, Debug, PartialEq)]
pub struct Iface {
    pub name: String,
    pub addr: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub loopback: bool,
}

/// sockaddr 里的 IPv4 地址（调用方先看过地址族；子网掩码那一个在 macOS 上可能没写地址族、长度也短：照它自己说的长度拷，没写到的是 0）
fn v4_of(p: *const libc::sockaddr) -> Ipv4Addr {
    let mut b = [0u8; 8];
    #[cfg(target_os = "macos")]
    // SAFETY: p 不是空的（调用方看过），sa_len 是它的第一个字节
    let n = usize::from(unsafe { (*p).sa_len }).min(8);
    #[cfg(not(target_os = "macos"))]
    let n = 8;
    // SAFETY: p 指向的 sockaddr 至少有 n 个字节（macOS 上是它自己说的长度，Linux 上是完整的 sockaddr_in）
    unsafe { std::ptr::copy_nonoverlapping(p.cast::<u8>(), b.as_mut_ptr(), n) };
    Ipv4Addr::new(b[4], b[5], b[6], b[7])
}

/// 这台机器开着的网卡上的 IPv4 地址（getifaddrs）
pub fn ifaces() -> Vec<Iface> {
    let mut out = Vec::new();
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: head 交给 getifaddrs 填；成功了最后用 freeifaddrs 还回去
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return out;
    }
    let mut at = head;
    while !at.is_null() {
        // SAFETY: at 是 getifaddrs 给的链表里的一项，freeifaddrs 以前一直有效
        let ifa = unsafe { &*at };
        at = ifa.ifa_next;
        let flag = |f: libc::c_int| ifa.ifa_flags & (f as libc::c_uint) != 0;
        if !flag(libc::IFF_UP) || ifa.ifa_addr.is_null() || ifa.ifa_netmask.is_null() || ifa.ifa_name.is_null() {
            continue;
        }
        // SAFETY: ifa_addr 不是空的
        if libc::c_int::from(unsafe { (*ifa.ifa_addr).sa_family }) != libc::AF_INET {
            continue;
        }
        // SAFETY: ifa_name 是以 0 结尾的字符串
        let name = unsafe { std::ffi::CStr::from_ptr(ifa.ifa_name) }.to_string_lossy().into_owned();
        out.push(Iface { name, addr: v4_of(ifa.ifa_addr), mask: v4_of(ifa.ifa_netmask), loopback: flag(libc::IFF_LOOPBACK) });
    }
    // SAFETY: head 是 getifaddrs 给的
    unsafe { libc::freeifaddrs(head) };
    out
}

/// 能开端口的地址：物理网卡上的私有 IPv4 地址（10/8、172.16/12、192.168/16），去掉回环、虚拟网卡（VPN、Tailscale 这些，
/// corenet 的 `VIRTUAL_IFACE_RE`）和 `NOT_LAN` 的那几种，最多 MAX_ADDRS 个
pub fn lan_addrs(list: &[Iface]) -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    for i in list {
        let bridge = NOT_LAN.iter().any(|p| i.name.starts_with(p));
        if i.loopback || !i.addr.is_private() || virtual_iface(&i.name) || bridge || out.contains(&i.addr) {
            continue;
        }
        out.push(i.addr);
        if out.len() >= MAX_ADDRS {
            break;
        }
    }
    out
}

/// 这次要开在哪些地址上：测试给了 `CCA_REMOTE_LAN` 就照它（逗号隔开；空的、写错的一个都不开），不然照网卡找
fn wanted_addrs() -> Vec<Ipv4Addr> {
    match getenv("CCA_REMOTE_LAN") {
        Some(v) => v.split(',').filter_map(|a| a.trim().parse().ok()).take(MAX_ADDRS).collect(),
        None => lan_addrs(&ifaces()),
    }
}

/// 这台 Mac 开着防火墙（`socketfilterfw --getglobalstate` 没说关着；问不到也当开着：不弹窗要紧）。别的系统上没有这种弹窗，不看
/// （挡住了的话接入方连不上，照旧经服务器中转）。照旧按名字起：PATH 后面补上它在的目录（回归换成 PATH 上的假命令）
fn firewall_on() -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let mut env = environ();
    let path = format!("{}:/usr/libexec/ApplicationFirewall", getenv("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()));
    env_set(&mut env, "PATH", &path);
    let asked =
        Proc::new(["socketfilterfw", "--getglobalstate"]).stdin(In::Null).stdout(Out::Capture).stderr(Out::Null).timeout(5.0);
    match asked.env(env).run() {
        Ok(done) if done.rc == 0 => firewall_said_on(&done.out()),
        _ => true,
    }
}

/// `socketfilterfw --getglobalstate` 说的：`Firewall is disabled. (State = 0)` 是关着，别的（`State = 1`、只放行必要的服务的 `State = 2`）都算开着
fn firewall_said_on(out: &str) -> bool {
    !(out.contains("State = 0") || out.contains("is disabled"))
}

/// 连上来、还没说完 hello 的
struct Pending {
    stream: TcpStream,
    got: Vec<u8>,
    until: f64,
}

/// 连上来、说完了 hello 的（[`Lan::step`] 交出来，`Link::direct` 看是不是允许接入的配对）
pub struct Hello {
    pub stream: TcpStream,
    /// 握手的第一段（`crypto::HELLO_LEN` 个字节）
    pub hello: Vec<u8>,
    /// 它说的配对
    pub pid: String,
}

/// 宿主这头：开着的端口、连上来还没说完 hello 的连接。都是不阻塞的，转接进程的那一圈（`Link::wait_with`）一起等
#[derive(Default)]
pub struct Lan {
    listeners: Vec<TcpListener>,
    /// 开在哪些地址上（写进会话的说明）
    addrs: Vec<SocketAddrV4>,
    pending: Vec<Pending>,
    /// 上一次看开关、地址的时候（还没看过是 None）
    checked: Option<f64>,
    /// 防火墙开着：这以前不再问
    blocked_until: f64,
}

impl Lan {
    /// 隔 CHECK_EVERY 秒看一眼：want（开关开着、有允许接入的配对）时照这台机器现在的地址开端口，地址变了重新开（端口也换了），
    /// 不要了都关掉。开着的地址变了是 true：会话的说明要再说一遍（`addrs`）
    pub fn refresh(&mut self, now: f64, want: impl FnOnce() -> bool) -> bool {
        self.refresh_on(now, || if want() { wanted_addrs() } else { Vec::new() }, firewall_on)
    }

    /// 同 [`Lan::refresh`]：要开在哪些地址上（wanted）、防火墙开没开着（firewall：要开新的端口时才问）由调用方给
    fn refresh_on(&mut self, now: f64, wanted: impl FnOnce() -> Vec<Ipv4Addr>, firewall: impl FnOnce() -> bool) -> bool {
        if self.checked.is_some_and(|t| now - t < CHECK_EVERY) {
            return false;
        }
        self.checked = Some(now);
        let mut wanted = wanted();
        let have: Vec<Ipv4Addr> = self.addrs.iter().map(|a| *a.ip()).collect();
        if wanted == have {
            return false;
        }
        if !wanted.is_empty() && (now < self.blocked_until || firewall()) {
            if now >= self.blocked_until {
                self.blocked_until = now + FIREWALL_AGAIN;
            }
            wanted.clear();
        }
        let before = std::mem::take(&mut self.addrs);
        self.listeners.clear();
        if wanted.is_empty() {
            self.pending.clear(); // 关了（开关、防火墙）：还没说完的也不等了
        }
        for ip in wanted {
            let Ok(l) = TcpListener::bind((ip, 0)) else { continue };
            if let (Ok(()), Ok(SocketAddr::V4(at))) = (l.set_nonblocking(true), l.local_addr()) {
                self.listeners.push(l);
                self.addrs.push(at);
            }
        }
        self.addrs != before
    }

    /// 开在哪些地址上（`IP:端口`，写进会话的说明）
    pub fn addrs(&self) -> Vec<String> {
        self.addrs.iter().map(SocketAddrV4::to_string).collect()
    }

    /// 这一轮要一起等的（交给 `Link::wait_with`）：开着的端口、还没说完的连接
    pub fn fds(&self) -> Vec<libc::pollfd> {
        self.raw_fds().into_iter().map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect()
    }

    /// 开着的端口、还没说完的连接（分出的子进程里关掉：留着的话这边关了它们，对面也看不出来）
    pub fn raw_fds(&self) -> Vec<RawFd> {
        self.listeners.iter().map(AsRawFd::as_raw_fd).chain(self.pending.iter().map(|p| p.stream.as_raw_fd())).collect()
    }

    /// 等过一轮以后（ready：端口上有人连上来了）：收下连上来的，读各条连接说的；说完了 hello 的交出去。
    /// 不是这个格式的、读到头的、太久没说完的关掉；同时等着的太多时关掉最早的
    pub fn step(&mut self, ready: bool, now: f64) -> Vec<Hello> {
        if ready {
            for l in &self.listeners {
                while let Ok((s, _)) = l.accept() {
                    if s.set_nonblocking(true).is_ok() {
                        let _ = s.set_nodelay(true);
                        self.pending.push(Pending { stream: s, got: Vec::new(), until: now + HELLO_WAIT });
                    }
                }
            }
            while self.pending.len() > PENDING_MAX {
                self.pending.remove(0);
            }
        }
        let mut out = Vec::new();
        let mut keep = Vec::new();
        for mut p in std::mem::take(&mut self.pending) {
            match read_hello(&mut p) {
                Some(true) => {
                    if let Some(pid) = Channel::hello_pid(&p.got) {
                        out.push(Hello { stream: p.stream, hello: p.got, pid });
                    }
                }
                Some(false) if now < p.until => keep.push(p),
                _ => {}
            }
        }
        self.pending = keep;
        out
    }
}

/// 读这条连接现在有的（最多读到 hello 的长度：后面的是子进程的事）。Some(true)：说完了；Some(false)：还没说完；
/// None：读到头、出错了，或者开头不是 hello（`CR` 1 版本号）
fn read_hello(p: &mut Pending) -> Option<bool> {
    let mut buf = [0u8; crypto::HELLO_LEN];
    loop {
        let need = crypto::HELLO_LEN - p.got.len();
        if need == 0 {
            return Some(true);
        }
        match p.stream.read(&mut buf[..need]) {
            Ok(0) => return None,
            Ok(n) => p.got.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Some(false),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
        let head = [b'C', b'R', 1, crypto::VER];
        if p.got.iter().zip(head).any(|(a, b)| *a != b) {
            return None;
        }
    }
}

thread_local! {
    /// 接入这头：上一次直接连没成的时候（`SKIP_AFTER_MISS`）
    static MISSED: Cell<f64> = const { Cell::new(f64::NEG_INFINITY) };
}

/// ip 和这台机器的哪块网卡（虚拟网卡不算）在同一个网段里
pub fn near(ip: Ipv4Addr, mine: &[Iface]) -> bool {
    let ip = u32::from(ip);
    mine.iter().any(|i| {
        let mask = u32::from(i.mask);
        mask != 0 && !virtual_iface(&i.name) && ip & mask == u32::from(i.addr) & mask
    })
}

/// 接入这头：会话的说明里的地址（addrs）有和这台机器的哪块网卡在同一个网段里的，直接连过去、握手（sid、peer、secret、my_fp 和经中转时一样）。
/// 连上了是通道；没有这样的地址、连不上、握手没成都是 None（调用方经服务器中转）。没成的话 SKIP_AFTER_MISS 秒内同一个进程里不再先试。
/// 什么都不往终端上说（重新接时终端在原始模式里）
pub fn dial(addrs: &[SocketAddrV4], sid: &str, peer: &Peer, secret: &[u8], my_fp: &str) -> Option<Tunnel> {
    if addrs.is_empty() || monotonic() - MISSED.get() < SKIP_AFTER_MISS {
        return None;
    }
    let mine = ifaces();
    let near: Vec<&SocketAddrV4> = addrs.iter().filter(|a| near(*a.ip(), &mine)).take(MAX_ADDRS).collect();
    if near.is_empty() {
        return None;
    }
    for at in near {
        let Ok(mut s) = TcpStream::connect_timeout(&SocketAddr::V4(*at), CONNECT_WAIT) else { continue };
        let _ = s.set_nodelay(true);
        let made = s
            .set_write_timeout(Some(HANDSHAKE_WAIT))
            .and_then(|()| relay::handshake_viewer_in(&mut s, peer, secret, sid, my_fp, HANDSHAKE_WAIT));
        if let Ok(t) = made.and_then(|chan| Tunnel::new(s, chan)) {
            return Some(t);
        }
    }
    MISSED.set(monotonic());
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(name: &str, addr: [u8; 4], mask: [u8; 4]) -> Iface {
        Iface { name: name.into(), addr: addr.into(), mask: mask.into(), loopback: name.starts_with("lo") }
    }

    #[test]
    fn which_addresses_get_a_port() {
        let list = [
            iface("lo0", [127, 0, 0, 1], [255, 0, 0, 0]),
            iface("en0", [192, 168, 1, 20], [255, 255, 255, 0]),
            iface("utun3", [10, 8, 0, 2], [255, 255, 255, 0]),
            iface("en7", [203, 0, 113, 9], [255, 255, 255, 0]),
            iface("bridge100", [192, 168, 64, 1], [255, 255, 255, 0]),
            iface("docker0", [172, 17, 0, 1], [255, 255, 0, 0]),
            iface("en1", [10, 0, 0, 5], [255, 0, 0, 0]),
            iface("en1", [10, 0, 0, 5], [255, 0, 0, 0]),
            iface("eth0", [172, 20, 10, 2], [255, 255, 255, 240]),
        ];
        let want: Vec<Ipv4Addr> = vec![[192, 168, 1, 20].into(), [10, 0, 0, 5].into(), [172, 20, 10, 2].into()];
        assert_eq!(lan_addrs(&list), want, "回环、VPN、公网地址、网桥、容器的不开，重复的只开一个");
        let many: Vec<Iface> = (1..=6).map(|i| iface(&format!("en{i}"), [192, 168, i, 2], [255, 255, 255, 0])).collect();
        assert_eq!(lan_addrs(&many).len(), MAX_ADDRS);
    }

    #[test]
    fn same_network() {
        let mine = [
            iface("en0", [192, 168, 1, 20], [255, 255, 255, 0]),
            iface("utun3", [10, 8, 0, 2], [255, 255, 255, 0]),
            iface("lo0", [127, 0, 0, 1], [255, 0, 0, 0]),
            iface("en9", [172, 16, 0, 9], [0, 0, 0, 0]),
        ];
        assert!(near([192, 168, 1, 77].into(), &mine));
        assert!(!near([192, 168, 2, 77].into(), &mine));
        assert!(!near([10, 8, 0, 9].into(), &mine), "VPN 那一段不算局域网");
        assert!(!near([172, 16, 5, 5].into(), &mine), "掩码是 0 的不算");
        assert!(near([127, 0, 0, 1].into(), &mine), "回环（测试里宿主开在 127.0.0.1 上）");
    }

    #[test]
    fn firewall_words() {
        assert!(!firewall_said_on("Firewall is disabled. (State = 0)\n"));
        assert!(firewall_said_on("Firewall is enabled. (State = 1)\n"));
        assert!(firewall_said_on("Firewall is blocking all non-essential incoming connections. (State = 2)\n"));
        assert!(firewall_said_on(""));
    }

    #[test]
    fn this_machine_has_interfaces() {
        let all = ifaces();
        assert!(
            all.iter().any(|i| i.loopback && i.addr == Ipv4Addr::LOCALHOST && i.mask == Ipv4Addr::new(255, 0, 0, 0)),
            "{all:?}"
        );
    }

    /// 接入这头：对面是宿主（先读 hello 再接着握手，和 `Link::direct` 一样）时连上了；不在这台机器哪个网段里的不连；连不上的很快放弃，
    /// 之后 SKIP_AFTER_MISS 秒内这个进程（这条线程）不再先试
    #[test]
    fn dialing_directly() {
        use crate::cmd::hub::{HubKind, TeamTag};
        use crate::cmd::remote::peers::Incoming;
        use std::io::Write;
        let p = [5u8; 32];
        let pid = crypto::pid_of(&p);
        let sid = "00112233445566778899aabbccddeeff";
        let peer = |fp: &str| Peer {
            pid: pid.clone(),
            fp: fp.into(),
            name: "x".into(),
            incoming: Incoming::Control,
            shown: true,
            at: 0.0,
            web: false,
            hub: HubKind::Team(TeamTag::new(&"ab".repeat(16)).expect("是个 Team 的编号")),
            launch: false,
            manage: false,
            resume: false,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let SocketAddr::V4(at) = listener.local_addr().unwrap() else { panic!("不是 IPv4") };
        let host_peer = peer("SHA256:viewer");
        let host = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut hello = vec![0u8; crypto::HELLO_LEN];
            s.read_exact(&mut hello).unwrap();
            let allowed = |q: &str| (q == host_peer.pid).then(|| (&host_peer, p.to_vec()));
            let (chan, _) = relay::handshake_host_from(&mut s, &hello, sid, "SHA256:host", allowed).unwrap();
            let mut t = Tunnel::new(s, chan).unwrap();
            t.send(b"direct");
            t.drain(5.0);
            std::thread::sleep(Duration::from_millis(200));
        });
        let far: SocketAddrV4 = "203.0.113.5:4000".parse().unwrap();
        let mut t = dial(&[far, at], sid, &peer("SHA256:host"), &p, "SHA256:viewer").expect("直接连上了");
        let mut got = Vec::new();
        let end = monotonic() + 5.0;
        while got.len() < 6 && monotonic() < end {
            if let Ok(Some(b)) = t.recv() {
                got.extend(b);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(got, b"direct");
        host.join().unwrap();
        // 不在网段里的：一下都不连，也不算没成
        let started = monotonic();
        assert!(dial(&[far], sid, &peer("SHA256:host"), &p, "SHA256:viewer").is_none());
        assert!(monotonic() - started < 0.2 && MISSED.get() < 0.0);
        // 端口没人开着：很快放弃，之后不再先试（对面开着也不连）
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let SocketAddr::V4(closed) = closed else { panic!("不是 IPv4") };
        assert!(dial(&[closed], sid, &peer("SHA256:host"), &p, "SHA256:viewer").is_none());
        assert!(monotonic() - started < 2.0 && MISSED.get() > 0.0);
        let again = TcpListener::bind("127.0.0.1:0").unwrap();
        let SocketAddr::V4(open) = again.local_addr().unwrap() else { panic!("不是 IPv4") };
        assert!(dial(&[open], sid, &peer("SHA256:host"), &p, "SHA256:viewer").is_none());
        again.set_nonblocking(true).unwrap();
        assert!(again.accept().is_err(), "SKIP_AFTER_MISS 以内连都没连");
        let mut w = TcpStream::connect(open).unwrap();
        w.write_all(b"x").unwrap();
    }

    /// 开着的端口上连上来的：说完 hello 的交出来（带着它说的配对），格式不对的、说一半就关了的、太久没说完的关掉
    #[test]
    fn hellos_are_read_before_anything_else() {
        use std::io::Write;
        let mut lan = Lan::default();
        let local = || vec![Ipv4Addr::LOCALHOST];
        assert!(!lan.refresh_on(100.0, local, || true), "防火墙开着：不开");
        assert!(lan.addrs().is_empty());
        assert!(!lan.refresh_on(111.0, local, || panic!("FIREWALL_AGAIN 以内不再问")));
        assert!(lan.refresh_on(401.0, local, || false));
        assert!(!lan.refresh_on(402.0, Vec::new, || false), "CHECK_EVERY 以内不再看");
        let at: SocketAddrV4 = lan.addrs()[0].parse().unwrap();
        assert_eq!(*at.ip(), Ipv4Addr::LOCALHOST);
        let p = [9u8; 32];
        let pid = crypto::pid_of(&p);
        let mut chan = Channel::new(crypto::Role::Viewer, &p, &pid, &"ab".repeat(16), "SHA256:h", "SHA256:v").unwrap();
        let hello = chan.hello();
        let mut good = TcpStream::connect(at).unwrap();
        good.write_all(&hello[..10]).unwrap();
        let mut bad = TcpStream::connect(at).unwrap();
        bad.write_all(b"GET / HTTP/1.1\r\n").unwrap();
        let slow = TcpStream::connect(at).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(lan.step(true, 402.0).is_empty(), "都还没说完");
        assert_eq!(lan.pending.len(), 2, "不是 hello 的关掉了");
        good.write_all(&hello[10..]).unwrap();
        good.write_all(b"after").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let got = lan.step(false, 403.0);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].pid.as_str(), got[0].hello.as_slice()), (pid.as_str(), hello.as_slice()));
        let mut rest = [0u8; 5];
        let mut s = got.into_iter().next().unwrap().stream;
        s.set_nonblocking(false).unwrap();
        s.read_exact(&mut rest).unwrap();
        assert_eq!(&rest, b"after", "hello 后面的留给子进程");
        assert_eq!(lan.pending.len(), 1);
        assert!(lan.step(false, 406.0).is_empty());
        assert!(lan.pending.is_empty(), "HELLO_WAIT 秒没说完的关掉");
        drop(slow);
        // 开关关了：端口关掉，说明里不再写
        assert!(lan.refresh(420.0, || false));
        assert!(lan.addrs().is_empty() && lan.fds().is_empty());
        // 正好有别的测试在起子进程时，关掉的端口还会多开一小会儿（tests/kit/fsx.rs 的 settle_port）：等它真的关上
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while TcpStream::connect_timeout(&SocketAddr::V4(at), Duration::from_secs(2)).is_ok() {
            assert!(std::time::Instant::now() < until, "关掉的端口还连得上");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
