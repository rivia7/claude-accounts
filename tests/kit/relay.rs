//! 远程会话经服务器中转的那几份测试共用的夹具（原来 tests/remote_relay.py 里、team_relay、web_relay、web_demo 也拿去用的那些；
//! docs/dev/remote.md、server/README.md「远程会话的中转」）。把辅助程序和服务器都当黑盒，协议的另一头照文档自己说（kit::spec）。
//!
//! - 帧的类型和读写连接的几个小函数：[`ctl`] / [`read_ctl`]（控制连接上的帧）、[`frame`]（通道里的帧）、[`connect`]、[`dial`]
//!   （连数据端口、说开场白）、[`recv`]、[`read_line`]、[`read_exact`]、[`read_all`]、[`sendall`]。读的那几个认的是 `Read`：
//!   别的像连接的东西（网页端测试的 WebSocket）也能交给它们
//! - [`Sniffer`]：设备和数据端口之间的转发器，经过的字节都记下来——服务器（和路上的人）看得到的就是这些
//! - [`RelayServer`]：一个真的服务器进程（Team「测试组」的同步服务器；用哪一份照 kit::server），开着中转
//! - [`Base`]：每个用例的准备（原来的 Base.setUp）——临时目录、证书、Team、转发器、服务器；在它上面建设备（[`Base::device`]）、
//!   照文档发请求（[`Base::call`]、[`Base::good`]）、照文档配对（[`Base::spec_pair`]）、跑真的 cca 脚本（[`Base::cca`]、
//!   [`Base::app_session`]：界面 App 的提问会话）
//! - 设备上的东西：[`work`]、[`client`]、[`helper`]、[`helper_cmd`]、[`term`]、[`session`]（宿主里的会话）、[`peers`]、[`secret`]、
//!   [`past_sessions`]（以前的会话）
//! - [`Entry`]：一个真的入口进程（Team 的服务器前面只转连接的那一个），登记在服务器上；[`Base::far_url`] 是一个连不上的
//!   服务器地址（扮演连不上服务器、连得上入口的设备）
//! - [`Popen`]：一个接着管道的子进程（等它的一行输出、之后收齐剩下的；原来的 subprocess.Popen）；[`pgrep`]
//! - [`SpecPeer`]、[`Reader`]：照文档自己说话的另一头（原来的 PyPeer、Reader）；[`Near`]：这台机器上接着宿主的一处，等它推来的通知
//! - 用例里写断言用的小东西：[`secs`]、[`names`]、[`only`]、[`has`]、[`matches`]、[`parsed`]、[`cols`] / [`rows_of`]、[`walk`]、[`named_like`]
//!
//! 和原来不一样的几处（都是 Rust 里本来的样子）：
//! - 连接、终端离开作用域就关掉，所以没有 `SOCKS` / `close_socks()`、`self.terms`：用例里把它们声明在 [`Base`] 后面
//!   （后声明的先收场：连接和终端先关，再停服务器、转发器）；要提前关就 `drop`
//! - 转发器是这个进程里的几条线（原来另起一个进程，只因为 Python 开伪终端要 fork）
//! - 设备的 ~/bin 里多一个指着辅助程序的链接（[`helper`]）：在终端里起的、cca 脚本起的辅助程序，命令行里于是带着测试的临时目录
//!   ——按命令行找进程的地方只找得到这个用例自己的，运行器也认得出没收场的
//!
//! ```ignore
//! let fx = Base::new(t);                                   // 用例完了自己收场
//! let (a, b) = (fx.device("box"), fx.device("laptop"));
//! fx.machines(&[&a, &b]);                                  // 管理员在服务器上登记这两台
//! let (p, pid) = fx.spec_pair(&a, &b);                     // 照文档配对：密钥、配对编号
//! let t = fx.good(&a, "relay_host", &obj! { "sid" => sid.as_str(), "pids" => list![pid.as_str()] });
//! let (mut host, ok) = dial(fx.srv.data_port(), "host", t["tid"].str(), &crypto::b64_decode(t["tkey"].str()).unwrap());
//! assert_eq!(read_line(&mut host), ok);
//! ```

use crate::fleet::{self, Device, ServerProc, Team};
use crate::fsx;
use crate::harness::{self, Ctx};
use crate::json::{self, Style, Value};
use crate::proc::{Child, Cmd, Stdio};
use crate::sandbox::{self, Ran};
use crate::server;
use crate::spec::{self, Channel};
use crate::term::{self, Term};
use crate::{crypto, list, obj, pki, py};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

// 控制连接（宿主那头的转接进程和服务器之间）上的帧的类型
/// 服务器 → 宿主：有人要接入（带着令牌）
pub const F_JOIN: u8 = 0x02;
pub const F_PING: u8 = 0x06;
pub const F_PONG: u8 = 0x07;
/// 宿主 → 服务器：会话的说明（每个配对一份密文）
pub const F_ANNOUNCE: u8 = 0x08;
/// 宿主 → 服务器：会话结束了
pub const F_BYE: u8 = 0x09;

// 直推的手机收通知的那一条（级别 4，角色 listen）上的帧；PING、PONG、BYE 和控制连接上的一样
/// 服务器 → 手机：进来以后的头一帧 `{"v", "queued"}`（信箱里有几条）
pub const F_LISTEN: u8 = 0x0b;
/// 服务器 → 手机：一条通知 `{"pid", "id", "note", "age"}`
pub const F_NOTE: u8 = 0x0c;
/// 手机 → 服务器：收到了这几条 `{"ids": [...]}`
pub const F_ACK: u8 = 0x0d;

// 通道里（两头之间、加密的）的帧的类型
pub const HELLO: u8 = 0x01;
pub const INPUT: u8 = 0x02;
pub const RESIZE: u8 = 0x03;
pub const DETACH: u8 = 0x04;
/// 结束会话（`cca remote end`）：别的机器上只有能操作的、会话又是远程启动的（无头的）时转接那头才转
pub const END: u8 = 0x07;
pub const WELCOME: u8 = 0x11;
pub const OUTPUT: u8 = 0x12;
pub const EXIT: u8 = 0x13;
/// 宿主 → 接入方：一条通知（JSON `{"title", "subtitle", "body", "id"}`）
pub const NOTIFY: u8 = 0x16;
/// 会话现在的大小（列数、行数，各两个字节）：只给 HELLO 的标志带了 4（能缩放）的接入方
pub const SIZE: u8 = 0x17;
/// 回放的一段（列数、行数各两个字节，后面是输出）：这一段是会话照这个大小时写的。只给 HELLO 的标志带了 8 的接入方，代替回放的那一个 OUTPUT
pub const PAST: u8 = 0x1f;
/// 接入方 → 宿主：给会话起别名（UTF-8，空的是去掉；不用先 HELLO）。只有能操作的配对的转接那头才转
pub const RENAME: u8 = 0x0c;
/// 接入方 → 宿主：贴图片的一帧（`总长(4) 偏移(4) 数据`，大端；HELLO 以后）。只有能操作的配对的转接那头才转
pub const IMAGE: u8 = 0x0d;
/// 宿主 → 接入方：图片贴上了没有（一个字节：0 贴上了、1 太大、2 不是认得的图片、3 会话里的程序不收图片、4 存不下）
pub const PASTED: u8 = 0x1c;
/// 宿主 → 接入方：改好了，内容是现在的别名
pub const RENAMED: u8 = 0x1d;
/// 宿主 → 接入方：会话现在的内容简介（UTF-8，宿主清理过；空的是没有）。说过 HELLO 以后说一次，变了再说
pub const TOPIC: u8 = 0x1b;
/// 接入方 → 宿主：定并行评审等着的意见交不交给会话里的模型（JSON `{"send": 交不交, "ids": [编号…]}`；不用先 HELLO）。只有能操作的配对的转接那头才转
pub const REVIEW_SET: u8 = 0x10;
/// 宿主 → 接入方：并行评审有等着定的意见（JSON `{"to", "n", "items": [{"id", "text"}]}`；空的是没有了）。说过 HELLO 以后有就说一次，变了再说
pub const REVIEW: u8 = 0x22;
/// 宿主 → 说 REVIEW_SET 的那一处：定下了没有（一个字节：0 定了、1 说的那几条已经不在等了、2 这个会话没开评审或者评审没有回应）
pub const REVIEWED: u8 = 0x23;

/// 接着宿主的一处（照 server/README.md「两头之间的通道」的帧另写的）：说过 HELLO，等它推来的通知
pub struct Near {
    sock: UnixStream,
    got: Vec<u8>,
}

impl Near {
    /// cca：那台设备的 ~/.cca
    pub fn new(t: &mut Ctx, cca: &Path, sid: &str) -> Near {
        // 临时目录的路径可能太长，socket 的地址放不下：经一个短的链接连
        let link = PathBuf::from(format!("/tmp/cca-near-{}-{}", std::process::id(), &sid[..8]));
        std::os::unix::fs::symlink(cca.join("remote"), &link).expect("建短的链接");
        let gone = link.clone();
        t.defer(move || {
            let _ = std::fs::remove_file(gone);
        });
        let mut sock = UnixStream::connect(link.join(format!("{}.sock", &sid[..12]))).expect("连上宿主");
        sock.set_read_timeout(Some(Duration::from_secs(20))).expect("设读的时限");
        sock.write_all(&frame(HELLO, &[1, 0, 0, 80, 0, 24])).expect("说 HELLO");
        Near { sock, got: Vec::new() }
    }

    /// 下一条通知；别的帧不要
    pub fn note(&mut self) -> Value {
        loop {
            while let Some(len) = self.got.get(1..5).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize) {
                if self.got.len() < 5 + len {
                    break;
                }
                let f: Vec<u8> = self.got.drain(..5 + len).collect();
                if f[0] == NOTIFY {
                    return json::parse(&String::from_utf8_lossy(&f[5..])).expect("通知是 JSON");
                }
            }
            let some = recv(&mut self.sock, 4096);
            assert!(!some.is_empty(), "宿主关掉了连接");
            self.got.extend(some);
        }
    }
}

/// 一张图片拆成的 IMAGE 帧（每帧最多 chunk 个字节的数据）：照 server/README.md 自己拼的
pub fn image_frames(data: &[u8], chunk: usize) -> Vec<Vec<u8>> {
    let total = (data.len() as u32).to_be_bytes();
    data.chunks(chunk.max(1))
        .enumerate()
        .map(|(i, part)| frame(IMAGE, &[&total[..], &((i * chunk) as u32).to_be_bytes()[..], part].concat()))
        .collect()
}
/// 接入方 → 启动器：照模板起一个会话（JSON，3.7.6 起）
pub const LAUNCH: u8 = 0x09;
/// 接入方 → 启动器：要那台机器做一样事（远程管理，JSON）
pub const MANAGE: u8 = 0x0a;
/// 启动器 → 接入方：起成了没有（JSON）
pub const LAUNCHED: u8 = 0x18;
/// 启动器 → 接入方：做了没有（JSON）
pub const MANAGED: u8 = 0x19;

/// [`dial`] 的连接等多久算超时（原来 create_connection 的 timeout=20）
pub const DIAL_WAIT: Duration = Duration::from_secs(20);
/// [`Popen`] 等一行输出最多等多久（原来的 readline 没有时限：卡住了要等到用例超时才知道）
pub const LINE_WAIT: Duration = Duration::from_secs(60);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// 路径当参数、当环境变量的值用（临时目录都是 UTF-8 的）
fn text(path: &Path) -> String {
    path.to_str().unwrap_or_else(|| panic!("路径不是 UTF-8：{}", path.display())).to_string()
}

// ---- 连接上的读写 ----

/// 连 127.0.0.1:port；连、读、写各最多等 timeout（`socket.create_connection(('127.0.0.1', port), timeout=…)`）。连不上就 panic
pub fn connect(port: u16, timeout: Duration) -> TcpStream {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let s = TcpStream::connect_timeout(&addr, timeout).unwrap_or_else(|e| panic!("连不上 127.0.0.1:{port}：{e}"));
    s.set_read_timeout(Some(timeout)).unwrap_or_else(|e| panic!("设不了读的时限：{e}"));
    s.set_write_timeout(Some(timeout)).unwrap_or_else(|e| panic!("设不了写的时限：{e}"));
    s
}

/// 读一次（`s.recv(n)`）：有多少给多少、最多 n 个字节；那头关了（或者把连接断了）是空的。到了连接的时限还没有东西就 panic
/// （原来是抛 timeout：用例失败）
pub fn recv<R: Read>(s: &mut R, n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    loop {
        match s.read(&mut buf) {
            Ok(got) => {
                buf.truncate(got);
                return buf;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                panic!("等到时限，连接上还是没有东西可读（{e}）")
            }
            Err(e) => panic!("连接读不了：{e}"),
        }
    }
}

/// 读到换行为止（带着换行）；那头先关了就是读到的那些
pub fn read_line<R: Read>(s: &mut R) -> Vec<u8> {
    let mut out = Vec::new();
    while !out.ends_with(b"\n") {
        let c = recv(s, 1);
        if c.is_empty() {
            break;
        }
        out.extend_from_slice(&c);
    }
    out
}

/// 读满 n 个字节；那头先关了就是读到的那些
pub fn read_exact<R: Read>(s: &mut R, n: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let c = recv(s, n - out.len());
        if c.is_empty() {
            break;
        }
        out.extend_from_slice(&c);
    }
    out
}

/// 读到那头关上为止
pub fn read_all<R: Read>(s: &mut R) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let c = recv(s, 65536);
        if c.is_empty() {
            return out;
        }
        out.extend_from_slice(&c);
    }
}

/// 全写出去（`s.sendall(data)`）；写不出去就 panic
pub fn sendall<W: Write>(s: &mut W, data: &[u8]) {
    s.write_all(data).unwrap_or_else(|e| panic!("连接写不进去：{e}"));
}

/// 控制连接上的一帧：类型(1) 长度(2，大端) 内容
pub fn ctl(kind: u8, payload: &[u8]) -> Vec<u8> {
    let len = u16::try_from(payload.len()).unwrap_or_else(|_| panic!("控制连接上的一帧放不下 {} 个字节", payload.len()));
    [&[kind][..], &len.to_be_bytes(), payload].concat()
}

/// 读控制连接上的一帧：(类型, 内容)；头三个字节都没读全（那头关了）是 (None, 空的)
pub fn read_ctl<R: Read>(s: &mut R) -> (Option<u8>, Vec<u8>) {
    let head = read_exact(s, 3);
    if head.len() < 3 {
        return (None, Vec::new());
    }
    (Some(head[0]), read_exact(s, u16::from_be_bytes([head[1], head[2]]) as usize))
}

/// 通道里的一帧：类型(1) 长度(4，大端) 内容
pub fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let len = u32::try_from(payload.len()).unwrap_or_else(|_| panic!("一帧放不下 {} 个字节", payload.len()));
    [&[kind][..], &len.to_be_bytes(), payload].concat()
}

/// 连数据端口、说开场白（role：host / view 用票据的编号和密钥，join 用令牌和控制连接那张票据的密钥）。
/// 返回 (连接, 服务器该回的那一行)。连接的时限是 [`DIAL_WAIT`]
pub fn dial(port: u16, role: &str, ident: &str, key: &[u8]) -> (TcpStream, Vec<u8>) {
    let mut s = connect(port, DIAL_WAIT);
    let (line, ok) = spec::relay_line(role, ident, key);
    sendall(&mut s, &line);
    (s, ok)
}

// ---- 转发器 ----

/// 转发器手里的一对连接（设备那头、服务器那头），收场时拿来断开
type Pair = (u64, TcpStream, TcpStream);

/// 设备和数据端口之间的转发器：在 127.0.0.1 上另听一个端口，接进来一条就连到服务器的数据端口（端口现读 d/rport：服务器重启、
/// 换了数据端口也照转），两个方向经过的字节都追加到 d/sniffed 里。[`Sniffer::snapshot`] 是到现在为止经过的全部字节。
/// 离开作用域时停掉（正转着的都断开）
pub struct Sniffer {
    /// 经过的字节记在这个文件里（d/sniffed）
    pub capture: PathBuf,
    /// 它听的端口（也写在 d/sport 里）
    pub port: u16,
    stop: Arc<AtomicBool>,
    pairs: Arc<Mutex<Vec<Pair>>>,
    accept: Option<JoinHandle<()>>,
}

impl Sniffer {
    /// 起转发器：服务器的数据端口到时候从 d/rport 读
    pub fn start(d: &Path) -> Sniffer {
        let capture = d.join("sniffed");
        fsx::write(&capture, b"");
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap_or_else(|e| panic!("转发器在 127.0.0.1 上绑不了端口：{e}"));
        let port = listener.local_addr().unwrap_or_else(|e| panic!("问不到转发器绑上的端口：{e}")).port();
        fsx::write(d.join("sport.tmp"), port.to_string());
        std::fs::rename(d.join("sport.tmp"), d.join("sport")).unwrap_or_else(|e| panic!("写不了 {}/sport：{e}", d.display()));
        let out = OpenOptions::new().append(true).open(&capture).unwrap_or_else(|e| panic!("打不开 {}：{e}", capture.display()));
        let out = Arc::new(Mutex::new(out));
        let stop = Arc::new(AtomicBool::new(false));
        let pairs: Arc<Mutex<Vec<Pair>>> = Arc::new(Mutex::new(Vec::new()));
        let rport_file = d.join("rport");
        let (stopping, known) = (stop.clone(), pairs.clone());
        let accept = std::thread::spawn(move || {
            let mut next = 0u64;
            loop {
                let conn = listener.accept();
                if stopping.load(Ordering::SeqCst) {
                    break;
                }
                let Ok((c, _)) = conn else {
                    std::thread::sleep(Duration::from_millis(10));
                    continue;
                };
                // 服务器的数据端口：接进来一条才读；读不到、连不上就把这一条关掉
                let upstream = std::fs::read_to_string(&rport_file)
                    .ok()
                    .and_then(|t| t.trim().parse::<u16>().ok())
                    .and_then(|p| TcpStream::connect(("127.0.0.1", p)).ok());
                let Some(u) = upstream else { continue };
                let (id, out, known) = (next, out.clone(), known.clone());
                next += 1;
                std::thread::spawn(move || pipe_pair(id, c, u, &out, &known));
            }
        });
        Sniffer { capture, port, stop, pairs, accept: Some(accept) }
    }

    /// 到现在为止经过的全部字节（两个方向的，照经过的先后）
    pub fn snapshot(&self) -> Vec<u8> {
        fsx::read(&self.capture)
    }

    /// 停掉：不再接新的，正转着的都断开（原来是杀掉那个进程）。停过了再停什么都不做
    pub fn close(&mut self) {
        if self.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        // 接连接的那条线正等在 accept 上：连它一下，它醒过来看到要停了
        drop(TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], self.port)), Duration::from_secs(5)));
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
        for (_, c, u) in locked(&self.pairs).drain(..) {
            let _ = c.shutdown(Shutdown::Both);
            let _ = u.shutdown(Shutdown::Both);
        }
    }
}

impl Drop for Sniffer {
    fn drop(&mut self) {
        self.close();
    }
}

/// 一对连接对接起来：两个方向各一条线，都转完了把两条连接关上
fn pipe_pair(id: u64, c: TcpStream, u: TcpStream, out: &Arc<Mutex<File>>, known: &Arc<Mutex<Vec<Pair>>>) {
    let (Ok(c_back), Ok(u_back)) = (c.try_clone(), u.try_clone()) else { return };
    if let (Ok(c_kept), Ok(u_kept)) = (c.try_clone(), u.try_clone()) {
        locked(known).push((id, c_kept, u_kept));
    }
    let back_out = out.clone();
    let back = std::thread::spawn(move || pump(&u_back, &c_back, &back_out));
    pump(&c, &u, out);
    let _ = back.join();
    // 登记表里还留着这两条连接的另一份：光是离开作用域关不掉，明着关
    let _ = c.shutdown(Shutdown::Both);
    let _ = u.shutdown(Shutdown::Both);
    locked(known).retain(|(i, _, _)| *i != id);
}

/// 一个方向：从 a 读、记下来、写给 b；a 读到头（或者哪头出了错）就把 b 的写、a 的读关上
fn pump(mut a: &TcpStream, mut b: &TcpStream, out: &Mutex<File>) {
    let mut buf = vec![0u8; 65536];
    loop {
        let n = match a.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let _ = locked(out).write_all(&buf[..n]);
        if b.write_all(&buf[..n]).is_err() {
            break;
        }
    }
    let _ = b.shutdown(Shutdown::Write);
    let _ = a.shutdown(Shutdown::Read);
}

// ---- 服务器 ----

/// [`RelayServer`] 怎么起（原来 RelayServer 的那几个带默认值的参数）
#[derive(Clone, Debug)]
pub struct RelayOpts {
    /// 开不开中转（默认开）；false：没开，和旧版服务器一样
    pub relay: bool,
    /// 告诉客户端连这个端口（转发器的）；None：不说，客户端直接连数据端口
    pub sniff: Option<u16>,
    /// 监听这个端口（重启时用回原来的：设备记着的服务器地址里写着它）；0 是随便挑一个
    pub port: u16,
    /// 后面多带的参数（网页端的那几个）
    pub extra: Vec<String>,
}

impl Default for RelayOpts {
    fn default() -> RelayOpts {
        RelayOpts { relay: true, sniff: None, port: 0, extra: Vec::new() }
    }
}

impl RelayOpts {
    /// 默认的那一套：开着中转、不经转发器、端口随便挑、不多带参数
    pub fn new() -> RelayOpts {
        RelayOpts::default()
    }

    /// 开不开中转（`relay=False`）
    pub fn relay(mut self, relay: bool) -> RelayOpts {
        self.relay = relay;
        self
    }

    /// 告诉客户端连这个转发器的端口（`sniff=…`：服务器带上 `--relay-port`）
    pub fn sniff(mut self, sniff: &Sniffer) -> RelayOpts {
        self.sniff = Some(sniff.port);
        self
    }

    /// 监听这个端口（`port=…`）
    pub fn port(mut self, port: u16) -> RelayOpts {
        self.port = port;
        self
    }

    /// 后面多带几个参数（`extra=…`）
    pub fn extra<S: Into<String>>(mut self, args: impl IntoIterator<Item = S>) -> RelayOpts {
        self.extra.extend(args.into_iter().map(Into::into));
        self
    }
}

/// 一个真的服务器进程（Team「测试组」的同步服务器：根公钥是 d 下的 root.pub，[`Base`] 建的；证书是 d 下的 cert.pem、key.pem）。
/// 名单、配对记在 d 下的文件里（state.json、remote.json）：重启以后照旧。数据端口换了没关系，转发器每次现读。
/// 离开作用域时停掉
pub struct RelayServer {
    /// 它的目录
    pub d: PathBuf,
    /// 底下的进程（`srv.proc.poll()`：还在运行是 None）
    pub proc: ServerProc,
    /// 监听的端口
    pub port: u16,
    /// 数据端口（中转的）；没开中转是 None。要拿来连的用 [`RelayServer::data_port`]
    pub rport: Option<u16>,
}

impl RelayServer {
    /// 照 opts 起，等它写下端口（开着中转的话还有数据端口）；没起来就退出了马上 panic（哪条命令、退出码、它说的话）
    pub fn start(d: &Path, opts: &RelayOpts) -> RelayServer {
        for name in ["port", "rport", "wport"] {
            let _ = std::fs::remove_file(d.join(name));
        }
        let root = spec::pub_line(&fsx::read_text(d.join("root.pub")));
        let mut args: Vec<String> = Vec::new();
        args.extend(["--listen".to_string(), format!("127.0.0.1:{}", opts.port)]);
        args.extend(["--port-file".to_string(), text(&d.join("port"))]);
        args.extend(["--cert".to_string(), text(&d.join("cert.pem")), "--key".to_string(), text(&d.join("key.pem"))]);
        args.extend(["--team-root".to_string(), root]);
        args.extend(["--state".to_string(), text(&d.join("state.json"))]);
        args.extend(["--ttl", "60", "--idle", "600"].map(String::from));
        if opts.relay {
            args.extend(["--relay-listen".to_string(), "127.0.0.1:0".to_string()]);
            args.extend(["--relay-port-file".to_string(), text(&d.join("rport"))]);
        }
        if let Some(port) = opts.sniff {
            args.extend(["--relay-port".to_string(), port.to_string()]);
        }
        args.extend(opts.extra.iter().cloned());
        let mut proc = ServerProc::spawn(&args, &[]);
        let port = port_in(&proc.wait_file(&d.join("port"), "服务器起来", fleet::WAIT));
        let rport = opts.relay.then(|| port_in(&proc.wait_file(&d.join("rport"), "数据端口起来", fleet::WAIT)));
        RelayServer { d: d.to_path_buf(), proc, port, rport }
    }

    /// 数据端口（`srv.rport`）；没开中转就 panic
    pub fn data_port(&self) -> u16 {
        self.rport.unwrap_or_else(|| panic!("这台服务器没开中转：没有数据端口"))
    }

    /// 停掉（TERM；5 秒还不退出就杀掉）。停过了再停什么都不做
    pub fn stop(&mut self) {
        if self.proc.poll().is_some() {
            return;
        }
        self.proc.signal(libc::SIGTERM);
        if self.proc.wait(Duration::from_secs(5)).is_none() {
            self.proc.kill();
        }
    }
}

impl Drop for RelayServer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 端口文件里写的端口
fn port_in(written: &str) -> u16 {
    written.trim().parse().unwrap_or_else(|_| panic!("端口文件里写的不是端口：{written:?}"))
}

// ---- 接着管道的子进程 ----

/// 一路输出：另一条线一直在读，读到的攒在这里
#[derive(Default)]
struct Pipe {
    /// (到现在为止读到的, 读到头了没有)
    got: Mutex<(Vec<u8>, bool)>,
}

impl Pipe {
    fn drain(mut from: File) -> Arc<Pipe> {
        let pipe = Arc::new(Pipe::default());
        let sink = pipe.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match from.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => locked(&sink.got).0.extend_from_slice(&buf[..n]),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            locked(&sink.got).1 = true;
        });
        pipe
    }

    /// 从第 at 个字节起的一行（带着换行）；读到头了、最后一行没有换行就是剩下的那些（可能是空的）。到 end 还没有是 None
    fn line(&self, at: usize, end: Instant) -> Option<Vec<u8>> {
        loop {
            {
                let got = locked(&self.got);
                if let Some(nl) = got.0[at..].iter().position(|b| *b == b'\n') {
                    return Some(got.0[at..=at + nl].to_vec());
                }
                if got.1 {
                    return Some(got.0[at..].to_vec());
                }
            }
            if Instant::now() >= end {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// 等到读到头（最多到 end），给出从第 at 个字节起的全部；第二项：读到头了没有
    fn rest(&self, at: usize, end: Instant) -> (Vec<u8>, bool) {
        loop {
            {
                let got = locked(&self.got);
                if got.1 {
                    return (got.0[at..].to_vec(), true);
                }
            }
            if Instant::now() >= end {
                return (locked(&self.got).0[at..].to_vec(), false);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// 到现在为止读到的，当文字（出错的说明里用）
    fn so_far(&self) -> String {
        String::from_utf8_lossy(&locked(&self.got).0).into_owned()
    }
}

/// 管道里读到的当文字（`text=True`）；不是 UTF-8 就 panic（Python 那边解码就出错了）
fn utf8(bytes: Vec<u8>, what: &str) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| panic!("{what}不是 UTF-8：{:?}", String::from_utf8_lossy(e.as_bytes())))
}

/// 一个起来了的子进程，标准输出、标准错误接着管道（原来的 `subprocess.Popen(…, stdin=DEVNULL, stdout=PIPE, stderr=PIPE, text=True)`）：
/// 先等它的一行（[`Popen::out_line`]：配对码），做完别的再收齐剩下的（[`Popen::communicate`]）。两路输出另有线一直在读：
/// 说得再多也不会把它卡住。离开作用域时还没退出的话停掉（TERM，2 秒后 KILL）
pub struct Popen {
    child: Child,
    out: Arc<Pipe>,
    err: Arc<Pipe>,
    /// 标准输出、标准错误各读走了多少
    out_at: usize,
    err_at: usize,
}

impl Popen {
    /// 起 cmd（环境、参数、当前目录照它的；标准输入是 /dev/null，两路输出在这里接成管道）。起不来就 panic
    pub fn spawn(cmd: &mut Cmd) -> Popen {
        let mut child = cmd.stdin(Stdio::Null).stdout(Stdio::Piped).stderr(Stdio::Piped).spawn().unwrap_or_else(|e| panic!("{e}"));
        let out = Pipe::drain(child.stdout.take().expect("标准输出接着管道"));
        let err = Pipe::drain(child.stderr.take().expect("标准错误接着管道"));
        Popen { child, out, err, out_at: 0, err_at: 0 }
    }

    /// 进程号
    pub fn pid(&self) -> i32 {
        self.child.pid()
    }

    fn take_line(&mut self, stderr: bool) -> String {
        let (pipe, at, what) =
            if stderr { (&self.err, &mut self.err_at, "标准错误") } else { (&self.out, &mut self.out_at, "标准输出") };
        let Some(line) = pipe.line(*at, Instant::now() + LINE_WAIT) else {
            panic!(
                "等了 {} 秒，{what}上还是没有下一行。标准输出到现在：{:?}，标准错误：{:?}",
                LINE_WAIT.as_secs(),
                self.out.so_far(),
                self.err.so_far()
            )
        };
        *at += line.len();
        utf8(line, what)
    }

    /// 标准输出的下一行（带着换行；`p.stdout.readline()`）；它关了标准输出、没有更多了是空的。最多等 [`LINE_WAIT`]，没等到就 panic
    pub fn out_line(&mut self) -> String {
        self.take_line(false)
    }

    /// 标准错误的下一行（`p.stderr.readline()`）
    pub fn err_line(&mut self) -> String {
        self.take_line(true)
    }

    /// 还在运行是 None；退出了：退出码（Python 的 returncode：被信号杀掉的是负的信号号）
    pub fn poll(&mut self) -> Option<i32> {
        self.child.try_wait().ok().flatten().map(|exit| exit.py())
    }

    /// 等它退出，最多等 limit（`p.wait(秒)`）：给出退出码；到时限还没退出就 panic，带上它到那时说的话
    pub fn wait(&mut self, limit: Duration) -> i32 {
        match self.child.wait_timeout(limit).unwrap_or_else(|e| panic!("{e}")) {
            Some(exit) => exit.py(),
            None => panic!(
                "进程 {} 过了 {} 秒还没退出。标准输出到现在：{:?}，标准错误：{:?}",
                self.pid(),
                limit.as_secs_f64(),
                self.out.so_far(),
                self.err.so_far()
            ),
        }
    }

    /// 等它退出、把两路输出收齐（`p.communicate(timeout=秒)`）：(退出码, 标准输出里还没读走的, 标准错误里还没读走的)。
    /// 到时限还没退出、输出还没到头就 panic
    pub fn communicate(&mut self, limit: Duration) -> (i32, String, String) {
        let end = Instant::now() + limit;
        let code = self.wait(limit);
        let (out, out_done) = self.out.rest(self.out_at, end);
        let (err, err_done) = self.err.rest(self.err_at, end);
        assert!(
            out_done && err_done,
            "进程 {} 退出了，它的输出过了 {} 秒还没到头（有别的进程拿着管道）",
            self.pid(),
            limit.as_secs_f64()
        );
        self.out_at += out.len();
        self.err_at += err.len();
        (code, utf8(out, "标准输出"), utf8(err, "标准错误"))
    }

    /// 标准输出里还没读走的（`p.stdout.read()`）。它还没关标准输出的话最多等 2 秒，给出到那时为止的
    pub fn out_rest(&mut self) -> String {
        let (out, _) = self.out.rest(self.out_at, Instant::now() + Duration::from_secs(2));
        self.out_at += out.len();
        String::from_utf8_lossy(&out).into_owned()
    }

    /// 标准错误里还没读走的（`p.stderr.read()`：出错的说明里用）。它还没关标准错误的话最多等 2 秒，给出到那时为止的
    pub fn err_rest(&mut self) -> String {
        let (err, _) = self.err.rest(self.err_at, Instant::now() + Duration::from_secs(2));
        self.err_at += err.len();
        String::from_utf8_lossy(&err).into_owned()
    }

    /// 给它发一个信号（`p.terminate()` 是 `libc::SIGTERM`）；已经退出了的不发
    pub fn signal(&self, sig: i32) {
        self.child.signal(sig).unwrap_or_else(|e| panic!("给进程 {} 发不了信号 {sig}：{e}", self.pid()));
    }

    /// 杀掉（KILL）、收走
    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// 停掉：还没退出的话发 TERM，等 2 秒，还不退出就 KILL，收走（cmd 设了新会话的，连它那个进程组一起）。
    /// 离开作用域时做的就是这个
    pub fn stop(&mut self) {
        let _ = self.child.stop();
    }
}

/// 命令行里找得到 pattern 的进程（就是 `pgrep -f pattern` 找的那些；pattern 是正则，路径这样要照字面找的先转义）：它们的
/// 进程号。并行跑的别的测试也起辅助程序：pattern 里要带上只有这个用例才有的东西（会话的编号、临时目录里的路径：[`helper`]）。
/// 自己看进程表（[`crate::proc::processes`]），不起 pgrep：最小安装的 Linux 上没有它
pub fn pgrep(pattern: &str) -> Vec<i32> {
    let re = regex::Regex::new(pattern).unwrap_or_else(|e| panic!("pgrep 的正则写错了：{pattern}：{e}"));
    let table = crate::proc::processes().unwrap_or_else(|e| panic!("进程表看不了：{e}"));
    table.into_iter().filter(|(_, command)| re.is_match(command)).map(|(pid, _)| pid).collect()
}

/// 进程 pid 的父进程；问不到是 0。Linux 上读 /proc/<pid>/stat（busybox 的 ps 不认 `-o ppid= -p`）：
/// "pid (comm) state ppid …"，comm 里可以有空格和括号，从最后一个 ) 往后数
#[cfg(target_os = "linux")]
fn parent_of(pid: i32) -> i32 {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return 0 };
    stat.rsplit_once(')').and_then(|(_, rest)| rest.split_whitespace().nth(1)).and_then(|ppid| ppid.parse().ok()).unwrap_or(0)
}

/// 进程 pid 的父进程（`ps -o ppid= -p pid`）；问不到是 0
#[cfg(not(target_os = "linux"))]
fn parent_of(pid: i32) -> i32 {
    let mut ps = Cmd::new("/bin/ps");
    ps.args(["-o", "ppid=", "-p", &pid.to_string()]).timeout(secs(30));
    ps.output().map(|out| out.out().trim().parse().unwrap_or(0)).unwrap_or(0)
}

/// 会话 sid（完整编号的前几位也行）的转接进程：(管着的那一个, 它给每个接入方分出来的)。命令行一样，父进程不在里面的那个是管着的
pub fn link_procs(sid: &str) -> (i32, Vec<i32>) {
    let all = pgrep(&format!("remote-link {sid}"));
    let main = all.iter().copied().find(|pid| !all.contains(&parent_of(*pid)));
    let main = main.unwrap_or_else(|| panic!("没有会话 {sid} 的转接进程：{all:?}"));
    (main, all.into_iter().filter(|pid| *pid != main).collect())
}

/// `os.kill(pid, sig)`；pid 是刚问到的（[`pgrep`]、[`link_procs`]）
pub fn signal(pid: i32, sig: i32) {
    // SAFETY: kill 只是发信号
    let rc = unsafe { libc::kill(pid, sig) };
    assert!(rc == 0, "给 {pid} 发信号 {sig}：{}", io::Error::last_os_error());
}

// ---- 每个用例的准备 ----

/// 每个用例的准备（原来的 Base.setUp）：临时目录 d（前缀 cca-relay-），里面是服务器的证书、Team「测试组」（根密钥 d/root：
/// 测试扮演管理员，在服务器上登记、移除设备）、转发器、服务器（告诉客户端连转发器的端口）。离开作用域时先停服务器、再停转发器；
/// 临时目录等用例完了由运行器删
pub struct Base {
    /// 临时目录：服务器的文件、各台设备的 HOME（d/<名字>）都在里面
    pub d: PathBuf,
    /// Team「测试组」
    pub team: Team,
    /// 设备和数据端口之间的转发器
    pub sniff: Sniffer,
    /// 服务器。重启：`fx.srv.stop(); fx.srv = RelayServer::start(&fx.d, &RelayOpts::new().sniff(&fx.sniff).port(port));`
    pub srv: RelayServer,
    /// 服务器证书的公钥指纹（设备钉住它）
    pub pin: String,
    /// 答案文件、事件文件、答案表编到第几个了
    n: AtomicUsize,
}

impl Base {
    /// 开着中转的服务器，不多带参数
    pub fn new(t: &mut Ctx) -> Base {
        Base::with(t, true, |_| Vec::new())
    }

    /// relay：服务器开不开中转（原来的类属性 relay）；extra：服务器多带的参数（原来子类的 server_extra(d)：拿到临时目录，
    /// 可以先在里面放好要用的文件；网页端的测试用）
    pub fn with(t: &mut Ctx, relay: bool, extra: impl FnOnce(&Path) -> Vec<String>) -> Base {
        Base::in_dir(&t.tmp("cca-relay-"), relay, extra)
    }

    /// 同 [`Base::with`]，建在给的目录 d 里（已经有、空的；路径要是解过链接的）：不在运行器里用的时候（在本机跑起来看的小工具）
    /// 自己管这个目录
    pub fn in_dir(d: &Path, relay: bool, extra: impl FnOnce(&Path) -> Vec<String>) -> Base {
        pki::make_cert(d);
        let team = Team::new(d);
        let sniff = Sniffer::start(d);
        let extra = extra(d);
        let srv = RelayServer::start(d, &RelayOpts::new().relay(relay).sniff(&sniff).extra(extra));
        let pin = pki::openssl_pin(d.join("cert.pem"));
        Base { d: d.to_path_buf(), team, sniff, srv, pin, n: AtomicUsize::new(0) }
    }

    /// 设备记着的服务器地址
    pub fn url(&self) -> String {
        format!("https://127.0.0.1:{}", self.srv.port)
    }

    /// 服务器在一台连不上它的设备眼里的地址：同一个端口，主机换成 IPv6 的本机地址——服务器、转发器只听 127.0.0.1，连它马上就是
    /// 连不上（数据端口也一样：设备连的是这个主机上票据里说的端口）。这样的设备只能经入口（[`Entry`]）走
    pub fn far_url(&self) -> String {
        format!("https://[::1]:{}", self.srv.port)
    }

    /// 一台在 Team 里的设备（Team 给它 alice 的 Claude 账号：alice 的会话经这个 Team 的服务器中转）；登记到服务器上用
    /// [`Base::machines`]。它的 HOME 是 d/<名字>，里面有 work/（会话起在这里）、假客户端（[`client`]）、
    /// 指着辅助程序的链接（[`helper`]）；环境里多一个 TERM=xterm-256color
    pub fn device(&self, name: &str) -> Device {
        let mut dev = self.device_unjoined(name);
        dev.join(&self.team, &self.url(), &[self.pin.as_str()]);
        dev
    }

    /// 同 [`Base::device`]，但还没加入 Team（原来的 join=False）：之后自己
    /// `dev.join(&fx.team, &fx.url(), &[fx.pin.as_str()])` 或者 `join_with`
    pub fn device_unjoined(&self, name: &str) -> Device {
        let mut dev = Device::new(&self.d.join(name), name, &obj! { Device::KEY => "US-A" });
        dev.env.insert("TERM".to_string(), "xterm-256color".to_string());
        std::fs::create_dir(work(&dev)).unwrap_or_else(|e| panic!("建 {}：{e}", work(&dev).display()));
        term::write_client(&dev.home);
        helper(&dev);
        dev
    }

    /// 服务器上 Team 的名单正好是这几台设备（管理员登记上没登记的、移除别的）
    pub fn machines(&self, devs: &[&Device]) {
        self.team.only(self.srv.port, devs);
    }

    /// 服务器回给不在名单里的设备的：403 unknown_device，带着这个 Team 在服务器上的这一份记录的编号（设备拿它分清是被移除了、
    /// 还是服务器的记录清掉了）。访客的请求不认时回的也是这一个：分不出是没有这个访客、还是签名不对
    pub fn unknown(&self) -> (u16, Value) {
        let (st, j) = self.team.admin(self.srv.port, "team_members", &Value::Null);
        assert_eq!(st, 200, "{j}");
        (403, obj! { "error" => "unknown_device", "gen" => &j["gen"] })
    }

    /// dev 照文档自己签一个请求发给服务器（不经 cca）：(状态码, 回的 JSON)。extra 是请求里另外的几项（null 就是没有）
    pub fn call(&self, dev: &Device, op: &str, extra: &Value) -> (u16, Value) {
        dev.post(self.srv.port, op, extra)
    }

    /// 同 [`Base::call`]，该成的：不是 200 就 panic，返回回的 JSON
    #[track_caller]
    pub fn good(&self, dev: &Device, op: &str, extra: &Value) -> Value {
        let (st, j) = self.call(dev, op, extra);
        assert_eq!(st, 200, "{op}：{j}");
        j
    }

    /// 两台设备照文档配对（a 显示配对码）。返回 (密钥, 配对编号)（原来的 py_pair）
    pub fn spec_pair(&self, a: &Device, b: &Device) -> ([u8; 32], String) {
        let c = crypto::random(10);
        let (kc, keys, rid) = spec::pair_keys(&c);
        let (na, nb) = (crypto::random(32), crypto::random(32));
        let rid = rid.as_str();
        self.good(a, "pair_open", &obj! { "rid" => rid });
        self.good(a, "pair_put", &obj! { "rid" => rid, "m" => spec::pair_msg(&keys, rid, "a", a.fp(), &na, &a.name) });
        self.good(b, "pair_put", &obj! { "rid" => rid, "m" => spec::pair_msg(&keys, rid, "b", b.fp(), &nb, &b.name) });
        let (ja, jb) = (self.good(a, "pair_get", &obj! { "rid" => rid }), self.good(b, "pair_get", &obj! { "rid" => rid }));
        assert_eq!(
            (ja["fp"].str(), ja["name"].str(), jb["fp"].str(), jb["name"].str()),
            (b.fp(), b.name.as_str(), a.fp(), a.name.as_str())
        );
        let from_b = spec::pair_open(&keys, rid, "b", &ja["m"]).expect("b 放的那一份认证得过");
        assert_eq!(from_b["fp"].str(), b.fp());
        let from_a = spec::pair_open(&keys, rid, "a", &jb["m"]).expect("a 放的那一份认证得过");
        assert_eq!(from_a["n"].str(), crypto::hex(&na));
        let (p, pid) = spec::pair_secret(&kc, &na, &nb, a.fp(), b.fp());
        let commit = obj! { "rid" => rid, "pid" => pid.as_str() };
        assert_eq!(self.good(a, "pair_commit", &commit)["done"], Value::Bool(false));
        assert_eq!(self.good(b, "pair_commit", &commit)["done"], Value::Bool(true));
        assert_eq!(self.good(a, "pair_get", &obj! { "rid" => rid, "until" => "done" })["done"], Value::Bool(true));
        (p, pid)
    }

    /// 服务器记着的配对（d/remote.json 的 edges：{配对编号: {a, b, …}}）；还没有这个文件是 {}
    pub fn edges(&self) -> Value {
        edges_in(&self.d)
    }

    // --- bash 这一层：真的 cca 脚本（仓库里的那一份），辅助程序是设备 ~/bin 里的那个链接 ---

    /// 在 dev 上跑 cca 脚本时的环境：设备的环境，加上 CCA_HELPER（[`helper`]）、LANG=en_US.UTF-8、TERM=dumb，再加 more
    /// （同名的以 more 为准）
    pub fn shell_env(&self, dev: &Device, more: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut env = dev.env.clone();
        env.insert("CCA_HELPER".to_string(), text(&helper(dev)));
        env.insert("LANG".to_string(), "en_US.UTF-8".to_string());
        env.insert("TERM".to_string(), "dumb".to_string());
        for (k, v) in more {
            env.insert(k.to_string(), v.to_string());
        }
        env
    }

    fn next(&self) -> usize {
        self.n.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// 写一个答案文件（终端里的回答，一行一个；给 CCA_TTY），返回它的路径
    pub fn answers(&self, lines: &[&str]) -> String {
        let f = self.d.join(format!("answers.{}", self.next()));
        fsx::write(&f, lines.iter().map(|line| format!("{line}\n")).collect::<String>());
        text(&f)
    }

    /// `/bin/bash <仓库>/cca 参数…` 这条命令（还没起），环境是 [`Base::shell_env`]（dev, more），标准输入是 /dev/null。
    /// 要一边跑一边看它输出的交给 [`Popen::spawn`]
    pub fn cca_cmd(&self, dev: &Device, argv: &[&str], more: &[(&str, &str)]) -> Cmd {
        let mut cmd = Cmd::new("/bin/bash");
        cmd.arg(harness::repo().join("cca")).args(argv).envs(self.shell_env(dev, more)).stdin(Stdio::Null);
        cmd
    }

    /// 在 dev 上运行 `cca 参数…`（不带回答、不带事件文件），等它跑完（最多 120 秒）：退出码、标准输出、标准错误
    pub fn cca(&self, dev: &Device, argv: &[&str]) -> Ran {
        self.cca_with(dev, argv, None, None)
    }

    /// 同 [`Base::cca`]；answers：终端里的回答（一行一个，写成答案文件给 CCA_TTY）；events：事件文件（先清空，给 CCA_EVENTS）
    pub fn cca_with(&self, dev: &Device, argv: &[&str], answers: Option<&[&str]>, events: Option<&Path>) -> Ran {
        let mut cmd = self.cca_cmd(dev, argv, &[]);
        if let Some(lines) = answers {
            cmd.env("CCA_TTY", self.answers(lines));
        }
        if let Some(events) = events {
            fsx::write(events, "");
            cmd.env("CCA_EVENTS", events);
        }
        sandbox::ran(cmd.timeout(Duration::from_secs(120)))
    }

    /// 界面 App 那样开一条提问会话（cca-test gui-session 扮演 App：读事件文件里的提问、照答案表 table 从答案管道回答；
    /// opts 是它的选项，比如 `&["--eof-at", "remote.pair"]`）：在 dev 上运行 `cca 参数…`，环境里多 CCA_EVENTS 和 CCA_PROMPT=1。
    /// 返回 (进程, 事件文件)；进程的退出码就是 cca 的。它离开作用域时还没完的话停掉：答案管道跟着关上，cca 按取消收场
    pub fn app_session(&self, dev: &Device, table: &Value, argv: &[&str], opts: &[&str]) -> (Popen, PathBuf) {
        let n = self.next();
        let (ev, ans) = (self.d.join(format!("ev.{n}.jsonl")), self.d.join(format!("table.{n}.json")));
        fsx::write(&ev, "");
        fsx::write(&ans, json::dumps(table, &Style::default()));
        let mut cmd = Cmd::new(harness::tool());
        cmd.arg("gui-session").arg(&ev).arg(&ans).args(opts).args(["--", "/bin/bash"]).arg(harness::repo().join("cca")).args(argv);
        cmd.envs(self.shell_env(dev, &[("CCA_EVENTS", &text(&ev)), ("CCA_PROMPT", "1")]));
        (Popen::spawn(&mut cmd), ev)
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        // 先停服务器、再停转发器（原来收尾的先后）
        self.srv.stop();
        self.sniff.close();
    }
}

// ---- Team 的入口 ----

/// 一个真的入口进程（`cca-core team-entry`，docs/dev/team.md「入口」）：在 127.0.0.1 上另听一个端口，进来的连接原样转到服务器的
/// 数据端口上（不经转发器）。它的公钥拿根密钥登记在服务器上。离开作用域时停掉：声明在 [`Base`] 后面
pub struct Entry {
    /// 底下的进程
    pub proc: ServerProc,
    /// 它听的端口（接口、数据都走它）
    pub port: u16,
    /// 它的公钥（登记到服务器上的那一个）
    pub key: String,
}

impl Entry {
    /// 起一个入口进程（密钥、端口文件在 fx.d 下，名字里带 name），转到 to（`主机:端口`）；不登记：服务器还不认它
    pub fn spawn(fx: &Base, name: &str, to: &str) -> Entry {
        let (keyfile, port_file) = (fx.d.join(format!("entry-{name}.key")), fx.d.join(format!("entry-{name}.port")));
        let head = server::entry_argv();
        let mut show = Cmd::new(&head[0]);
        show.arg(&head[1]).arg("--key").arg(&keyfile).arg("--pubkey");
        let key = show.output().unwrap_or_else(|e| panic!("{e}")).check().out().trim().to_string();
        let args = ["--listen", "127.0.0.1:0", "--to", to, "--key", &text(&keyfile), "--team-root", &fx.team.root, "--port-file"];
        let args: Vec<String> = args.iter().map(|a| a.to_string()).chain([text(&port_file)]).collect();
        let mut proc = ServerProc::spawn_with(head, &args, &[]);
        let port = port_in(&proc.wait_file(&port_file, "入口起来", fleet::WAIT));
        Entry { proc, port, key }
    }

    /// 起一个转到服务器的数据端口的入口，连同 also（已经起来的别的入口）一起登记到服务器上——名单是整份换的
    pub fn start(fx: &Base, name: &str, also: &[&Entry]) -> Entry {
        let entry = Entry::spawn(fx, name, &format!("127.0.0.1:{}", fx.srv.data_port()));
        let rows: Vec<Value> =
            also.iter().copied().chain([&entry]).map(|e| obj! { "key" => e.key.as_str(), "name" => "127.0.0.1" }).collect();
        let (st, j) = fx.team.admin(fx.srv.port, "team_entries", &obj! { "entries" => rows });
        assert_eq!(st, 200, "登记入口：{j}");
        entry
    }

    /// 设备记着的入口的地址：`https://127.0.0.1:端口`
    pub fn url(&self) -> String {
        format!("https://{}", self.host())
    }

    /// `127.0.0.1:端口`（给人看的、二维码里的写法）
    pub fn host(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }
}

/// 目录是 d 的那台服务器记着的配对（d/remote.json 的 edges）；还没有这个文件是 {}
pub fn edges_in(d: &Path) -> Value {
    let p = d.join("remote.json");
    if p.exists() {
        fsx::read_json(&p)["edges"].clone()
    } else {
        obj! {}
    }
}

/// 事件文件里的事件，一行一个（空行不算）
pub fn events(path: &Path) -> Vec<Value> {
    let text = fsx::read_text(path);
    let lines = py::splitlines(&text).into_iter().filter(|line| !line.trim().is_empty());
    lines.map(|line| json::parse(line).unwrap_or_else(|e| panic!("事件文件里有一行不是 JSON（{e}）：{line}"))).collect()
}

// ---- 用例里写断言用的小东西（remote_relay、web_relay、team_relay 三个模块共用） ----

pub fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// 对象的键，照里面的先后（`list(d)`）
pub fn names(v: &Value) -> Vec<String> {
    v.obj().keys().map(str::to_string).collect()
}

/// 列表里正好一项（`(row,) = …`）
pub fn only(v: &Value) -> &Value {
    let rows = v.list();
    assert_eq!(rows.len(), 1, "该正好一项：{v}");
    &rows[0]
}

/// 字节里有没有这一截（`needle in out`）
pub fn has(hay: &[u8], needle: impl AsRef<[u8]>) -> bool {
    term::find(hay, needle).is_some()
}

/// Python 的 re.search(pattern, text) 找不找得到。正则照原来的写；只有末尾的 $ 换一种写法：Python 里它在最后那个换行的
/// 前面也算数，regex 这个库的 $ 只认真正的末尾
pub fn matches(pattern: &str, text: &str) -> bool {
    let pattern = match pattern.strip_suffix('$') {
        Some(head) => format!("{head}\n?\\z"),
        None => pattern.to_string(),
    };
    regex::Regex::new(&pattern).unwrap_or_else(|e| panic!("正则 {pattern:?} 写得不对：{e}")).is_match(text)
}

/// `json.loads(text)`
pub fn parsed(text: &str) -> Value {
    json::parse(text).unwrap_or_else(|e| panic!("不是 JSON（{e}）：{text}"))
}

/// 对象里这几个键的值，照给的先后排成一个数组（原来拿元组比的地方：`(d['a'], d['b']) == (…)`）
pub fn cols(row: &Value, keys: &[&str]) -> Value {
    Value::List(keys.iter().map(|k| row[*k].clone()).collect())
}

/// 数组里每一项的这几个键（`[(p['a'], p['b']) for p in rows]`）
pub fn rows_of(rows: &Value, keys: &[&str]) -> Vec<Value> {
    rows.list().iter().map(|row| cols(row, keys)).collect()
}

/// 目录底下所有的文件和目录（一层层往下走，不跟着链接走）
pub fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return found };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            found.extend(walk(&path));
        }
        found.push(path);
    }
    found
}

/// 文件名是不是以 prefix 开头
pub fn named_like(path: &Path, prefix: &str) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(prefix))
}

// ---- 设备上的东西 ----

/// 设备上会话起在哪个目录：~/work（原来的 dev.work）
pub fn work(dev: &Device) -> PathBuf {
    dev.home.join("work")
}

/// 设备上的假客户端（cca-test fake-client 写成的脚本，见 kit::term::write_client；原来是 `python3 ~/client.py`）：
/// `remote-host 工具 账号的键 名字 -- 这个路径 参数…`
pub fn client(dev: &Device) -> PathBuf {
    dev.home.join("client")
}

/// 设备 ~/bin 里指着辅助程序的链接（还没有就建上）：留在后台、开着终端的那些辅助程序经它起，命令行里就带着这台设备的 HOME
/// （测试的临时目录）
pub fn helper(dev: &Device) -> PathBuf {
    let link = dev.home.join("bin").join("cca-core");
    if link.symlink_metadata().is_err() {
        std::os::unix::fs::symlink(harness::helper(), &link).unwrap_or_else(|e| panic!("建 {}：{e}", link.display()));
    }
    link
}

/// 远程管理的测试里启动器替手机运行的「cca」（tests/remote_launch.rs、tests/ios_kit.rs 的 a_phone_manages_the_host）：参数、带没带同意、
/// 用的哪个事件文件记进 ~/manage.log；重置 bob 的额度、删除 Team 不再分配的 bob 没同意时记一条 consent 事件，别名是 locked 时说 alias_locked，remote off 要别的同意，打开状态栏里的本次金额、
/// 改 ChatGPT 的模型检测阈值、改会话限制、换并行评审的账号、换代理中转时说 cca 说的那句（会话限制同样的再改一次说本来就是），路由器上的优选 IP 要同意重载，测速没测成，~/slow 在时统计折合金额、检测 alice 的模型要 8 秒
pub const MANAGE_CCA: &str = r#"printf '%s |grant=%s |events=%s\n' "$*" "${CCA_GRANT:-}" "${CCA_EVENTS##*.}" >> "$HOME/manage.log"
ev() { printf '%s\n' "$1" >> "$CCA_EVENTS"; }
case "$*" in
	"codex reset bob@example.com --json")
		[ -n "${CCA_GRANT:-}" ] && exit 0
		ev '{"v":1,"ev":"consent","item":"reset_credit","scope":"s","grant":"g","title":"重置 bob@example.com 的额度","question":"现在用掉一次重置机会吗？","detail":"会用掉一次（现在还剩 2 次），经 127.0.0.1:7901 查的","severity":"warn","default":"no"}'
		ev '{"v":1,"ev":"fail","code":"consent","message":"要先同意"}'
		exit 1 ;;
	*" locked")
		ev '{"v":1,"ev":"fail","code":"alias_locked","message":"alice(alice@example.com) 的别名是 Team 定的"}'
		exit 4 ;;
	"team dropped delete codex:bob@example.com")
		# 删除 Team 不再分配的账号：和 cca rm 一样，cca 不交互时要同意 dropped_delete（范围是账号目录名）；带着同意来了才删，做完说删了哪个
		if [ -n "${CCA_GRANT:-}" ]; then
			ev '{"v":1,"ev":"result","code":"team_dropped","tool":null,"key":null,"message":"已删除 ChatGPT 账号 bob@example.com"}'
			exit 0
		fi
		ev '{"v":1,"ev":"consent","item":"dropped_delete","scope":"s","grant":"g","title":"删除账号","question":"删除 ChatGPT 账号 bob@example.com？","detail":"会退出登录，删除它的登录凭证、浏览器资料等账号专属的数据；共享的会话、记忆和设置不受影响。以后 Team 再分配时需要重新登录。","severity":"warn","default":"no"}'
		ev '{"v":1,"ev":"fail","code":"error","message":"要先同意：在终端里运行 cca team dropped（会先问你）"}'
		exit 1 ;;
	"team reset-aliases "*" --hub "*)
		# 一起恢复默认别名：cca 不交互时要同意 alias_reset（范围是那张单子的编号）；带着这个范围的同意来了才改（有一个这次没改成）
		if [ "${CCA_GRANT:-}" = alias_reset:0123456789abcdef ]; then
			ev '{"v":1,"ev":"fail","code":"alias_invalid","message":"有 1 个账号这次没改：ChatGPT 账号 客厅-1（dave@example.com）：「书房-1」已经是 书房-1（eve@example.com） 的别名"}'
			ev '{"v":1,"ev":"result","code":"alias_reset","tool":"claude","key":null,"message":"1 个账号的别名改回了 Team 给的，以后跟着 Team 改：登录、资料和端口都不变"}'
			exit 0
		fi
		ev '{"v":1,"ev":"consent","item":"alias_reset","scope":"0123456789abcdef","grant":"alias_reset:0123456789abcdef","title":"恢复默认别名","question":"把这 1 个账号的别名改回 Team 给的？","detail":"要改的：Claude 账号 alice（alice@example.com） → 设计-1。以后跟着 Team 改别名；登录、资料和端口都不变。","severity":"warn","default":"yes"}'
		ev '{"v":1,"ev":"fail","code":"consent","message":"要先同意"}'
		exit 1 ;;
	"browser backup alice(alice@example.com)")
		ev '{"v":1,"ev":"result","code":"browser_backup","tool":"claude","key":"alice(alice@example.com)","message":"在这台 Mac 上备份好了 alice(alice@example.com) 的浏览器资料（554 B）"}'
		exit 0 ;;
	"codex browser backup bob@example.com")
		ev '{"v":1,"ev":"fail","code":"browser_open","message":"bob@example.com 的 Chrome 还开着：先退出它（在那个窗口里按 ⌘Q），再备份"}'
		exit 1 ;;
	"browser restore alice(alice@example.com) 20261201-000000")
		ev '{"v":1,"ev":"fail","code":"browser_none","message":"alice(alice@example.com) 没有 20261201-000000 这份备份"}'
		exit 1 ;;
	"browser restore alice(alice@example.com) "*)
		# 用一份备份换掉现在的资料：cca 不交互时要同意 browser_restore（范围是账号目录名:备份的编号）；带着同意来了才换
		if [ -n "${CCA_GRANT:-}" ]; then
			ev '{"v":1,"ev":"result","code":"browser_restore","tool":"claude","key":"alice(alice@example.com)","message":"alice(alice@example.com) 的浏览器资料换成了 2026-12-16 12:14 的备份"}'
			exit 0
		fi
		ev '{"v":1,"ev":"consent","item":"browser_restore","scope":"s","grant":"g","title":"恢复 alice(alice@example.com) 的浏览器资料","question":"用 2026-12-16 12:14 的这份手动备份（554 B）换掉 alice(alice@example.com) 现在的浏览器资料吗？","detail":"登录状态、Local Storage、书签、历史都换成那时候的；现在的先自动备份一份，换错了还能换回来。这个账号的 Chrome 要关着","severity":"warn","default":"yes"}'
		ev '{"v":1,"ev":"fail","code":"error","message":"要先同意：在终端里运行 cca browser restore alice 20261216-121459（会先问你）"}'
		exit 1 ;;
	"browser config team alice(alice@example.com)")
		# 浏览器改用 Team 定的配置：cca 不交互时要同意 browser_config（范围是账号目录名:team）；带着同意来了才换
		if [ -n "${CCA_GRANT:-}" ]; then
			ev '{"v":1,"ev":"result","code":"browser_config","tool":"claude","key":"alice(alice@example.com)","message":"alice(alice@example.com) 的浏览器换成了「书房组」定的配置，下次打开时生效"}'
			exit 0
		fi
		ev '{"v":1,"ev":"consent","item":"browser_config","scope":"s","grant":"g","title":"更换 alice(alice@example.com) 的浏览器配置","question":"让 alice(alice@example.com) 的浏览器改用「书房组」定的配置吗？","detail":"从 MacBook Pro (14-inch, 2024) · Apple M4 Pro 换成 MacBook Air (13-inch, 2025) · Apple M4。网站会当成换了一台电脑，可能要重新验证登录；Cookie、书签这些不动，以后能换回来","severity":"warn","default":"yes"}'
		ev '{"v":1,"ev":"fail","code":"error","message":"要先同意：在终端里运行 cca browser config team alice（会先问你）"}'
		exit 1 ;;
	"browser config set alice(alice@example.com) --model apple-m6-mini-12c --macos 26.7.4")
		ev '{"v":1,"ev":"fail","code":"browser_config_bad","message":"Mac mini (2026) · Apple M6 装不了 macOS 26.7.4：它最早的是 macOS 27.0.0"}'
		exit 1 ;;
	"browser config set alice(alice@example.com) --model host")
		# 用那台 Mac 的真实硬件（过验证）：不带系统，范围是账号目录名:set:host:-
		if [ -n "${CCA_GRANT:-}" ]; then
			ev '{"v":1,"ev":"result","code":"browser_config","tool":"claude","key":"alice(alice@example.com)","message":"alice(alice@example.com) 的浏览器定成了 真实硬件（每台 Mac 用自己的），下次打开时换上"}'
			exit 0
		fi
		ev '{"v":1,"ev":"consent","item":"browser_config","scope":"s","grant":"g","title":"指定 alice(alice@example.com) 的浏览器","question":"把 alice(alice@example.com) 的浏览器换成 真实硬件 吗？","detail":"现在是 MacBook Air (13-inch, 2025) · Apple M4 · 10 核 · 8 核 GPU · macOS 15.8.4。网站会当成换了一台电脑，可能要重新验证登录；Cookie、书签这些不动。改的是「书房组」给它定的那一份：拿到这个账号的每台 Mac 下次打开它时都换上","severity":"warn","default":"yes"}'
		ev '{"v":1,"ev":"fail","code":"error","message":"要先同意：在终端里运行 cca browser config set alice（会先问你）"}'
		exit 1 ;;
	"browser config set alice(alice@example.com) --model "*)
		# 给它指定机型和系统：同上，范围是账号目录名:set:机型:版本
		if [ -n "${CCA_GRANT:-}" ]; then
			ev '{"v":1,"ev":"result","code":"browser_config","tool":"claude","key":"alice(alice@example.com)","message":"alice(alice@example.com) 的浏览器定成了 MacBook Pro (14-inch, 2024) · Apple M4 · 10 核 · 10 核 GPU · macOS 27.3.0，下次打开时换上"}'
			exit 0
		fi
		ev '{"v":1,"ev":"consent","item":"browser_config","scope":"s","grant":"g","title":"指定 alice(alice@example.com) 的浏览器","question":"把 alice(alice@example.com) 的浏览器换成 MacBook Pro (14-inch, 2024) · Apple M4 · 10 核 · 10 核 GPU · macOS 27.3.0 吗？","detail":"现在是 MacBook Air (13-inch, 2025) · Apple M4 · 10 核 · 8 核 GPU · macOS 15.8.4。网站会当成换了一台电脑，可能要重新验证登录；Cookie、书签这些不动。改的是「书房组」给它定的那一份：拿到这个账号的每台 Mac 下次打开它时都换上","severity":"warn","default":"yes"}'
		ev '{"v":1,"ev":"fail","code":"error","message":"要先同意：在终端里运行 cca browser config set alice（会先问你）"}'
		exit 1 ;;
	"browser kernel auto off alice(alice@example.com)")
		ev '{"v":1,"ev":"result","code":"browser_kernel","tool":"claude","key":"alice(alice@example.com)","message":"alice(alice@example.com) 的浏览器停在 CCA-Chromium 159.0.8154.108-cca.3，不跟着自动更新"}'
		exit 0 ;;
	"codex browser kernel auto on bob@example.com")
		ev '{"v":1,"ev":"fail","code":"browser_config_none","message":"bob@example.com 用的是 Google Chrome，它由 Google 更新"}'
		exit 1 ;;
	"browser sync off alice(alice@example.com)")
		ev '{"v":1,"ev":"result","code":"browser_sync","tool":"claude","key":"alice(alice@example.com)","message":"alice(alice@example.com) 的浏览器在这台 Mac 上不自动同步：要存、要取回时自己来（cca browser push / pull）"}'
		exit 0 ;;
	"browser sync on --all claude:alice(alice@example.com) codex:bob@example.com")
		ev '{"v":1,"ev":"fail","code":"browser_no_cloud","message":"没有存得了云端的账号：启用了独立浏览器、套餐里带云端备份的账号才有自动同步"}'
		exit 1 ;;
	"browser backup --all claude:alice(alice@example.com) codex:bob@example.com")
		ev '{"v":1,"ev":"result","code":"browser_backup_all","tool":"claude","key":null,"message":"备份好了 2 个账号的浏览器，1 个在云端也有了"}'
		exit 0 ;;
	"browser sync now alice(alice@example.com)")
		ev '{"v":1,"ev":"result","code":"browser_sync_now","tool":"claude","key":"alice(alice@example.com)","message":"alice(alice@example.com)：存到云端了（3 条 Cookie，1.2 KB）"}'
		exit 0 ;;
	"codex browser sync now bob@example.com")
		ev '{"v":1,"ev":"fail","code":"browser_sync_part","message":"没同步成。bob@example.com：没问到云端有没有新的一份（连不上）：先用这台 Mac 上的"}'
		exit 1 ;;
	"browser sync now --all claude:alice(alice@example.com) codex:bob@example.com")
		ev '{"v":1,"ev":"result","code":"browser_sync_now","tool":"claude","key":null,"message":"2 个账号的浏览器和云端同步好了"}'
		exit 0 ;;
	"browser config own alice(alice@example.com)")
		ev '{"v":1,"ev":"fail","code":"browser_config_none","message":"这台 Mac 没有 alice(alice@example.com) 自己原来的配置：它一直用的就是现在这一份"}'
		exit 1 ;;
	"remote off")
		ev '{"v":1,"ev":"consent","item":"router_reload","scope":"x","grant":"x","title":"t","question":"q","detail":"d","severity":"warn","default":"yes"}'
		exit 1 ;;
	"remote inline on")
		ev '{"v":1,"ev":"result","code":"remote_updated","tool":null,"key":null,"message":"之后在终端里启动的会话也用普通屏幕"}'
		exit 0 ;;
	"remote lan off")
		ev '{"v":1,"ev":"result","code":"remote_updated","tool":null,"key":null,"message":"已关闭局域网直连"}'
		exit 0 ;;
	"cost line on")
		ev '{"v":1,"ev":"result","code":"cost_line","tool":"claude","key":null,"message":"已打开：之后启动的会话在状态栏里显示本次金额、上下文和额度（你自己配了状态栏的不加；开着的会话不变）"}'
		exit 0 ;;
	"cost review gpt-6-astra")
		ev '{"v":1,"ev":"result","code":"cost_review","tool":"claude","key":null,"message":"已改成按 gpt-6-astra 的价格折算；正在后台从头重新统计一遍，统计完金额照新的算"}'
		exit 0 ;;
	"codex fingerprint threshold 70")
		ev '{"v":1,"ev":"result","code":"fp_threshold","tool":"codex","key":null,"message":"已改好：ChatGPT 的回答像要的模型的比例不到 70% 算疑似降智，已有的结果也照这个说"}'
		exit 0 ;;
	"session-limits claude_max 3")
		# 和 cca session-limits 一样：改了说已改好，同样的再改一次说本来就是
		if [ -f "$HOME/session-limits" ]; then
			ev '{"v":1,"ev":"result","code":"session_limits","tool":"claude","key":null,"message":"本来就是：Claude 单账号同时运行的会话最多 3 个"}'
		else
			: > "$HOME/session-limits"
			ev '{"v":1,"ev":"result","code":"session_limits","tool":"claude","key":null,"message":"已改好：Claude 单账号同时运行的会话最多 3 个"}'
		fi
		exit 0 ;;
	"reviewer codex:"*" --"*)
		# 换模型、思考强度、快速模式：正在评审的会话从下一次起用它
		ev '{"v":1,"ev":"result","code":"reviewer","tool":"claude","key":null,"message":"评审改用 gpt-6.3-astra · high · Fast：正在评审的会话从下一次起用它"}'
		exit 0 ;;
	"reviewer codex:"*)
		ev '{"v":1,"ev":"result","code":"reviewer","tool":"claude","key":null,"message":"Claude Code 的会话由 ChatGPT（bob@example.com）评审，用 gpt-6.3-astra · xhigh · Fast。启动时打开了的会话才评审（终端里是 cca --review）：每一轮的对话会发给 OpenAI，用这个账号的额度"}'
		exit 0 ;;
	"reviewer off")
		ev '{"v":1,"ev":"result","code":"reviewer","tool":"claude","key":null,"message":"Claude Code 的会话不请评审了：正在评审的会话也停下"}'
		exit 0 ;;
	"relay use SG-CF --team "*" --local")
		ev '{"v":1,"ev":"result","code":"relay","tool":null,"key":null,"message":"「测试组」的账号经 SG-CF 连（内置代理）"}'
		exit 0 ;;
	"relay prefer --team "*" --local")
		ev '{"v":1,"ev":"result","code":"relay","tool":null,"key":null,"message":"几个 Team 都有的节点优先用「测试组」的中转（内置代理）"}'
		exit 0 ;;
	"relay ip SG-CF 192.0.2.1 192.0.2.2 --team "*" --router"|"relay prefer --team "*" --router")
		# 路由器上的优选 IP、优先用哪个 Team 的变了要重载一次才生效：cca 先记下，不交互时要同意 router_reload
		ev '{"v":1,"ev":"consent","item":"router_reload","scope":"OpenClash","grant":"router_reload:OpenClash","title":"同步路由器","question":"现在重载吗？","detail":"d","severity":"warn","default":"yes"}'
		ev '{"v":1,"ev":"fail","code":"sync_failed","message":"记下了，没有重载路由器 192.0.2.10"}'
		exit 1 ;;
	"relay speedtest SG-CF --team "*" --local")
		ev '{"v":1,"ev":"fail","code":"relay_speed","message":"Cloudflare 的地址一个都连不上（试了 relay.example.com:443）"}'
		exit 1 ;;
	"relay test --team "*" --local")
		ev '{"v":1,"ev":"result","code":"relay","tool":null,"key":null,"message":"中转的延迟：HK-A 182 毫秒，SG-CF 90 毫秒，网络直连 连不上；节点的延迟（经 SG-CF）：US-A 240 毫秒"}'
		exit 0 ;;
	"cost sync --now --json"|"fingerprint alice(alice@example.com) --json") [ -f "$HOME/slow" ] && sleep 8 ;;
esac
exit 0
"#;

/// a 上起启动器，它替手机运行的 cca 是 [`MANAGE_CCA`]；等命令跑完最多 3 秒（再久先回 pending）
pub fn manager(a: &Device) -> Popen {
    Popen::spawn(quick_joins(&mut manager_cmd(a)))
}

/// a 上起启动器，它替手机运行的是真的 cca（仓库里的脚本；`_` 开头的后台那几样不跑）：命令和同意都是真的那一套（会话共享）
pub fn cca_manager(a: &Device) -> Popen {
    let script = harness::repo().join("cca");
    let run = format!("export CCA_HELPER='{}'; exec /bin/bash '{}' \"$@\"", helper(a).display(), script.display());
    a.fake("real-cca", &format!("case \"${{1:-}}\" in _*) exit 0 ;; esac\n{run}\n"));
    let mut cmd = helper_cmd(a, &["remote-launcher", "serve"]);
    Popen::spawn(quick_joins(cmd.env("CCA_SELF", a.home.join("bin").join("real-cca"))))
}

/// 同 [`manager`]，还没起：同一台手机两次接进来要隔真的 3 秒（测「接得太勤」的用例用）
pub fn manager_cmd(a: &Device) -> Cmd {
    a.fake("manage-cca", MANAGE_CCA);
    let mut cmd = helper_cmd(a, &["remote-launcher", "serve"]);
    cmd.env("CCA_SELF", a.home.join("bin").join("manage-cca")).env("CCA_MANAGE_WAIT", "3");
    cmd
}

/// 启动器（`remote-launcher serve`）的命令：同一台手机两次接进来要隔的 3 秒（launch.rs 的 JOIN_GAP）改成 0.2 秒——一个用例里
/// 同一台手机要接进来几十次，照真的等要好几分钟。两次之间等 [`join_gap`]。「接得太勤」照真的 3 秒测：tests/remote_launch.rs 的
/// joining_too_often
pub fn quick_joins(cmd: &mut Cmd) -> &mut Cmd {
    cmd.env("CCA_JOIN_GAP", "0.2")
}

/// 同一台手机再接进启动器（[`quick_joins`]）之前等这么久
pub fn join_gap() {
    std::thread::sleep(Duration::from_millis(250));
}

/// 在 dev 上跑辅助程序的一条命令（还没起）：经 [`helper`] 那个链接，环境是这一刻的 dev.env，当前目录是 [`work`]。
/// 交给 [`Popen::spawn`]（`remote-pair-show`）或者自己接着点下去
pub fn helper_cmd(dev: &Device, argv: &[&str]) -> Cmd {
    let mut cmd = Cmd::new(helper(dev));
    cmd.args(argv).envs(&dev.env).cwd(work(dev));
    cmd
}

/// 在 dev 上开一个 24 行 80 列的终端运行辅助程序（`Term([HELPER, *argv], dev.env, str(dev.work))`）
pub fn term(dev: &Device, argv: &[&str]) -> Term {
    term_sized(dev, argv, 24, 80)
}

/// 同 [`term`]，终端是 rows 行 cols 列
pub fn term_sized(dev: &Device, argv: &[&str], rows: u16, cols: u16) -> Term {
    Term::start(&mut helper_cmd(dev, argv), rows, cols)
}

/// dev 上起一个在宿主里运行的会话（`remote-host claude 账号的键 名字 -- 假客户端 参数…`），等假客户端报到（`<ready 24 80`）
pub fn session(dev: &Device, key: &str, name: &str, client_args: &[&str]) -> Term {
    session_as(dev, "claude", key, name, client_args)
}

/// 同 [`session`]，宿主当它是 tool 的会话（`codex`：认得 Codex 往终端里写的通知序列）
pub fn session_as(dev: &Device, tool: &str, key: &str, name: &str, client_args: &[&str]) -> Term {
    let client = text(&client(dev));
    let mut argv = vec!["remote-host", tool, key, name, "--", client.as_str()];
    argv.extend(client_args);
    let mut h = term(dev, &argv);
    h.expect("<ready 24 80");
    h
}

/// UTC 的时间（写到秒），用量的接口给的那种
pub fn iso(t: f64) -> String {
    let d = crate::plist::date_from_unix(t.floor() as i64);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", d.year, d.month, d.day, d.hour, d.minute, d.second)
}

/// dev 上 alice 登录着（账号目录里 Claude Code 的 .claude.json），cca 记下的用量（usage.json）：5 小时的用了 five%、resets 重置，
/// 本周的用了 41%、三天以后重置
pub fn signed_in(dev: &Device, five: i64, resets: f64) {
    let acct = dev.cca.join("accounts").join(Device::acct_ident());
    let who = obj! { "emailAddress" => "alice@example.com", "accountUuid" => "uuid-alice", "organizationType" => "claude_max" };
    fsx::write(acct.join("claude/.claude.json"), json::dumps(&obj! { "oauthAccount" => who }, &Style::default()));
    let now = fleet::now();
    let rl = obj! {
        "five_hour" => obj! { "utilization" => five, "resets_at" => iso(resets) },
        "seven_day" => obj! { "utilization" => 41, "resets_at" => iso(now + 3.0 * 86400.0) },
    };
    let j = obj! { "fetchedAtMs" => (now * 1000.0) as i64, "accountUuid" => "uuid-alice", "utilization" => rl };
    fsx::write(acct.join("usage.json"), json::dumps(&j, &Style::default()));
}

/// dev 上放一轮账号的状态（bash 的 _remote-status 那样：CCA_RO=1；手机上的「账号」页、额度的通知）：该成、什么都不说
pub fn publish(dev: &Device) {
    let mut cmd = helper_cmd(dev, &["remote-status"]);
    cmd.env("CCA_RO", "1");
    assert_eq!(Popen::spawn(&mut cmd).communicate(secs(60)), (0, String::new(), String::new()));
}

/// 以前的一个会话（[`past_sessions`] 放的）
pub struct Old<'a> {
    /// claude、codex、agy
    pub tool: &'a str,
    pub id: &'a str,
    /// 用它的账号的邮箱
    pub who: &'a str,
    /// 在哪个文件夹起的；空的是没记下（agy 的有的就这样）
    pub dir: &'a Path,
    /// 内容简介
    pub topic: &'a str,
}

/// dev 上放好以前的几个会话（先列的后用，隔一个小时一个）：各个工具自己的会话记录（续接以前 cca 看它在不在），和 cca 统计以后发布的那一份
/// （cost/session-usage.json：「会话与评审」、`cca resume`、手机上的都照它；照记录统计出它来在 cost_view.rs、回归的 10f2.resume 里测）。
/// agy 的文件夹记在它的会话索引里：给了 dir 的要有 sqlite3
pub fn past_sessions(dev: &Device, olds: &[Old]) {
    let (mut who, mut rows) = (json::Obj::new(), Vec::new());
    for (i, o) in olds.iter().enumerate() {
        let dir = o.dir.to_str().expect("临时目录的路径是 UTF-8");
        let at = fleet::now() as i64 - 3600 * (i as i64 + 1);
        let (record, line) = match o.tool {
            "claude" => {
                let project: String = dir.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
                let line = obj! { "type" => "user", "timestamp" => iso(at as f64), "sessionId" => o.id, "cwd" => dir };
                (dev.home.join(".claude/projects").join(project).join(format!("{}.jsonl", o.id)), line.compact() + "\n")
            }
            "codex" => {
                let meta = obj! { "id" => o.id, "cwd" => dir, "model_provider" => "openai" };
                let line = obj! { "timestamp" => iso(at as f64), "type" => "session_meta", "payload" => meta };
                let day = dev.home.join(".codex/sessions/2026/12/30");
                (day.join(format!("rollout-2026-12-30T10-00-00-{}.jsonl", o.id)), line.compact() + "\n")
            }
            _ => {
                let agy = dev.home.join(".gemini/antigravity-cli");
                if !dir.is_empty() {
                    std::fs::create_dir_all(&agy).unwrap_or_else(|e| panic!("建 {}：{e}", agy.display()));
                    let sql = format!(
                        "create table if not exists conversation_summaries (conversation_id text, workspace_uris text);\n\
                         insert into conversation_summaries values ('{}', '[\"file://{dir}\"]');",
                        o.id
                    );
                    let made = std::process::Command::new("sqlite3").arg(agy.join("conversation_summaries.db")).arg(sql).status();
                    assert!(made.is_ok_and(|s| s.success()), "给 agy 的会话记文件夹要 sqlite3");
                }
                (agy.join("conversations").join(format!("{}.db", o.id)), String::new())
            }
        };
        fsx::write(record, line);
        // 身份：Claude、Codex 是用户的编号，agy 是邮箱
        let name = o.who.split('@').next().expect("邮箱");
        let ident = if o.tool == "agy" { format!("agy:{}", o.who) } else { format!("{}:id-of-{name}", o.tool) };
        who.insert(ident.as_str(), o.who);
        let counts = || list![120_000, 3, 0, 9000, 800, 0, 0];
        let mut row = obj! {
            "t" => o.tool, "id" => o.id, "a" => at - 600, "z" => at, "m" => obj! { "claude-opus-5-5" => counts() },
            "w" => obj! { ident.as_str() => counts() }, "n" => o.topic,
        };
        if o.tool != "agy" {
            row.as_obj_mut().expect("对象").insert("c", dir);
        }
        rows.push(row);
    }
    let doc = obj! { "v" => 1, "build" => "x", "who" => Value::Obj(who), "rows" => rows };
    fsx::write(dev.cca.join("cost/session-usage.json"), json::dumps(&doc, &Style::default()));
}

/// dev 的配对表（~/.cca/remote/peers.json 的 peers：{配对编号: {fp, name, incoming, shown, hub…}}）；还没有是 {}
pub fn peers(dev: &Device) -> Value {
    let p = dev.cca.join("remote").join("peers.json");
    if p.exists() {
        fsx::read_json(&p)["peers"].clone()
    } else {
        obj! {}
    }
}

/// dev 存着的这个配对的密钥（密钥文件 ~/.cca/secrets/cca-remote-<配对编号> 里的 key）；没有是 None
pub fn secret(dev: &Device, pid: &str) -> Option<String> {
    let p = dev.cca.join("secrets").join(format!("cca-remote-{pid}"));
    p.exists().then(|| fsx::read_json(&p)["key"].str().to_string())
}

/// 列会话隔开一点：服务器给一台设备的请求限了流（cli/src/server/limits.rs 的 FP_RATE：一下子 150 个，之后两秒一个），列一次用掉一个。
/// 等东西出来的用例一直在列（[`crate::fsx::wait_for`] 隔 50 毫秒问一次），不隔开的话等几秒就用掉一小半
#[derive(Default)]
pub struct Pace(Mutex<Option<Instant>>);

impl Pace {
    /// 这一次可以列了：离上一次不到四分之一秒就先等一等
    pub fn wait(&self) {
        let mut last = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(left) = last.and_then(|at| Duration::from_millis(250).checked_sub(at.elapsed())) {
            std::thread::sleep(left);
        }
        *last = Some(Instant::now());
    }
}

// ---- 照文档自己说话的另一头 ----

/// 照文档自己说话的一台设备（不经 cca；原来的 PyPeer）：配对、列会话、接入
pub struct SpecPeer<'a> {
    fx: &'a Base,
    dev: &'a Device,
    /// 两台机器之间的密钥（[`SpecPeer::join`] 以后才有）
    pub p: [u8; 32],
    /// 配对编号
    pub pid: String,
    /// 对面那台设备的指纹
    pub peer_fp: String,
    listed: Pace,
}

impl<'a> SpecPeer<'a> {
    pub fn new(fx: &'a Base, dev: &'a Device) -> SpecPeer<'a> {
        SpecPeer { fx, dev, p: [0; 32], pid: String::new(), peer_fp: String::new(), listed: Pace::default() }
    }

    /// 输入配对码（对面是真的 cca，已经显示了配对码）：配好以后 p、pid、peer_fp 就有了
    pub fn join(&mut self, code: &str) {
        let (fx, dev) = (self.fx, self.dev);
        let code = spec::code_bytes(code).unwrap_or_else(|| panic!("不是配对码：{code:?}"));
        let (kc, keys, rid) = spec::pair_keys(&code);
        let rid = rid.as_str();
        let nb = crypto::random(32);
        fx.good(dev, "pair_put", &obj! { "rid" => rid, "m" => spec::pair_msg(&keys, rid, "b", dev.fp(), &nb, &dev.name) });
        let j = fx.good(dev, "pair_get", &obj! { "rid" => rid });
        let theirs = spec::pair_open(&keys, rid, "a", &j["m"]).expect("对面放的那一份认证得过");
        assert_eq!(theirs["fp"], j["fp"]);
        self.peer_fp = theirs["fp"].str().to_string();
        let na = crypto::unhex(theirs["n"].str()).unwrap_or_else(|e| panic!("对面的随机数不是十六进制：{e}"));
        (self.p, self.pid) = spec::pair_secret(&kc, &na, &nb, &self.peer_fp, dev.fp());
        fx.good(dev, "pair_commit", &obj! { "rid" => rid, "pid" => self.pid.as_str() });
    }

    /// 经这个配对看得到的会话：解开的说明，各添上 sid。启动器（远程启动，3.7.6 起）也登记成一个会话，它的说明用另一把密钥封：
    /// 不算会话（拿启动器的密钥解得开的跳过，别的都得是会话的说明）
    pub fn sessions(&self) -> Vec<Value> {
        self.rows()
            .iter()
            .filter(|r| spec::launch_open(&self.p, &self.pid, r["sid"].str(), &r["blob"]).is_none())
            .map(|r| {
                let sid = r["sid"].str();
                let mut doc = spec::dir_open(&self.p, &self.pid, sid, &r["blob"]).expect("会话的说明认证得过");
                doc.as_obj_mut().expect("会话的说明是对象").insert("sid", sid);
                doc
            })
            .collect()
    }

    /// 服务器上这个配对看得到的那几行（relay_list 的 sessions 里这个配对的）
    fn rows(&self) -> Vec<Value> {
        self.listed.wait();
        let j = self.fx.good(self.dev, "relay_list", &obj! { "pids" => vec![self.pid.as_str()] });
        j["sessions"].get(&self.pid).map(|rows| rows.list().to_vec()).unwrap_or_default()
    }

    /// 那台机器的启动器（远程启动）：(它登记成的会话的编号, 解开的说明)；没有（没开远程启动、这台手机不让）是 None
    pub fn launcher(&self) -> Option<(String, Value)> {
        self.rows().iter().find_map(|r| {
            let sid = r["sid"].str();
            spec::launch_open(&self.p, &self.pid, sid, &r["blob"]).map(|doc| (sid.to_string(), doc))
        })
    }

    /// 那台机器放上来的账号的状态（[`publish`] 放一轮）：解开的明文；还没放过是 None
    pub fn status(&self) -> Option<Value> {
        self.listed.wait();
        let ask = obj! { "pids" => vec![self.pid.as_str()], "have" => obj! {} };
        let j = self.fx.good(self.dev, "relay_list", &ask);
        spec::status_open(&self.p, &self.pid, &j["status"].get(&self.pid)?["blob"])
    }

    /// 请启动器 sid 照 ask（LAUNCH 的内容）起一个会话：接上去握手（和接入会话一样），不发 HELLO、直接发 LAUNCH，等 LAUNCHED。
    /// 返回它的内容（JSON）
    pub fn launch(&self, sid: &str, ask: &Value) -> Value {
        let (s, ch) = self.attach(sid);
        let mut r = Reader::new(s, ch.expect("握手：启动器的证明对得上"));
        r.send(&frame(LAUNCH, ask.compact().as_bytes()));
        let got = r.frame_of(LAUNCHED);
        parsed(std::str::from_utf8(&got).expect("LAUNCHED 是 UTF-8"))
    }

    /// 请启动器 sid 做一样事（op：MANAGE 的内容）：同 [`SpecPeer::launch`]，发 MANAGE、等 MANAGED。返回它的内容（JSON）
    pub fn manage(&self, sid: &str, op: &Value) -> Value {
        let (s, ch) = self.attach(sid);
        let mut r = Reader::new(s, ch.expect("握手：启动器的证明对得上"));
        r.send(&frame(MANAGE, op.compact().as_bytes()));
        let got = r.frame_of(MANAGED);
        parsed(std::str::from_utf8(&got).expect("MANAGED 是 UTF-8"))
    }

    /// 接到会话上，握手。返回 (连接, 通道)；宿主的证明不对时通道是 None。启动器刚起来的会话服务器上可能还没有（`no_session`）：先等
    /// [`SpecPeer::sessions`] 里有它
    pub fn attach(&self, sid: &str) -> (TcpStream, Option<Channel>) {
        self.attach_with(sid, &self.p)
    }

    /// 局域网直连（docs/dev/remote.md「局域网直连」）：直接连到会话的说明里的地址 addr（`IP:端口`），不经服务器，握手和经中转的一样
    pub fn attach_direct(&self, addr: &str, sid: &str) -> (TcpStream, Option<Channel>) {
        let mut s = TcpStream::connect(addr).unwrap_or_else(|e| panic!("连不上 {addr}：{e}"));
        s.set_read_timeout(Some(LINE_WAIT)).unwrap_or_else(|e| panic!("设不了读的时限：{e}"));
        let mut ch = Channel::new("viewer", &self.p, &self.pid, sid, &self.peer_fp, self.dev.fp());
        sendall(&mut s, &ch.hello());
        let Some(confirm) = ch.confirm(&read_exact(&mut s, 68)) else { return (s, None) };
        sendall(&mut s, &confirm);
        (s, Some(ch))
    }

    /// 局域网直连只说 hello、不往下说（拿着配对编号、握手说不完的那种）：连上 addr、说 hello，交出连接和对面回的——
    /// 宿主分出子进程接着握手时是它的 68 个字节，不分就什么都不回、关掉（空的）
    pub fn hello_direct(&self, addr: &str, sid: &str) -> (TcpStream, Vec<u8>) {
        let mut s = TcpStream::connect(addr).unwrap_or_else(|e| panic!("连不上 {addr}：{e}"));
        s.set_read_timeout(Some(LINE_WAIT)).unwrap_or_else(|e| panic!("设不了读的时限：{e}"));
        let mut ch = Channel::new("viewer", &self.p, &self.pid, sid, &self.peer_fp, self.dev.fp());
        sendall(&mut s, &ch.hello());
        let (mut back, mut buf) = (Vec::new(), [0u8; 68]);
        while back.len() < 68 {
            match s.read(&mut buf[..68 - back.len()]) {
                Ok(0) => break,
                Ok(n) => back.extend_from_slice(&buf[..n]),
                Err(e) => panic!("{addr} 不回话也不关（{e}），已经回了 {back:?}"),
            }
        }
        (s, back)
    }

    /// 同 [`SpecPeer::attach`]，握手用的密钥是给的 p（原来的 `attach(sid, p=…)`：没有配对密钥的人拿一把随便的）
    pub fn attach_with(&self, sid: &str, p: &[u8]) -> (TcpStream, Option<Channel>) {
        let t = self.fx.good(self.dev, "relay_attach", &obj! { "sid" => sid, "pid" => self.pid.as_str() });
        let port = u16::try_from(t["port"].i64()).unwrap_or_else(|_| panic!("票据里的端口不对：{t}"));
        let tkey = crypto::b64_decode(t["tkey"].str()).unwrap_or_else(|e| panic!("票据的密钥不是 base64：{e}"));
        let (mut s, ok) = dial(port, "view", t["tid"].str(), &tkey);
        assert_eq!(read_line(&mut s), ok);
        let mut ch = Channel::new("viewer", p, &self.pid, sid, &self.peer_fp, self.dev.fp());
        sendall(&mut s, &ch.hello());
        let Some(confirm) = ch.confirm(&read_exact(&mut s, 68)) else { return (s, None) };
        sendall(&mut s, &confirm);
        (s, Some(ch))
    }
}

/// 照文档自己说话的接入方：在握过手的通道上收发帧。out 是收到的输出（会话结束记成 `<EXIT 码>`，会话的大小记成 `<SIZE 列 行>`，回放的一段
/// 记成 `<PAST 列 行>` 加上它的输出），kinds 是收到过的帧的类型，
/// raw 是解出来的全部明文。连接和通道归它管（`r.s`、`r.ch` 照样拿得到）：它离开作用域连接就关了
pub struct Reader {
    /// 连接
    pub s: TcpStream,
    /// 握过手的通道
    pub ch: Channel,
    buf: Vec<u8>,
    plain: Vec<u8>,
    /// 收到的输出
    pub out: Vec<u8>,
    /// 收到过的帧的类型
    pub kinds: BTreeSet<u8>,
    /// 解出来的全部明文
    pub raw: Vec<u8>,
    /// 收到的别的帧（不是输出、退出码、会话的大小的）：(类型, 内容)，[`Reader::frame_of`] 从这里取
    pub frames: Vec<(u8, Vec<u8>)>,
}

impl Reader {
    /// s、ch：[`SpecPeer::attach`] 给的连接和通道
    pub fn new(s: TcpStream, ch: Channel) -> Reader {
        Reader {
            s,
            ch,
            buf: Vec::new(),
            plain: Vec::new(),
            out: Vec::new(),
            kinds: BTreeSet::new(),
            raw: Vec::new(),
            frames: Vec::new(),
        }
    }

    /// 封成通道上的一条记录发出去（`sock.sendall(ch.seal(data))`；data 多半是 [`frame`] 拼的一帧）
    pub fn send(&mut self, data: &[u8]) {
        let record = self.ch.seal(data);
        sendall(&mut self.s, &record);
    }

    /// 读到 want(out) 为真，返回 out；每次读最多等 15 秒。连接断了、等不到、记录认证不过都算失败（panic）
    pub fn until(&mut self, want: impl Fn(&[u8]) -> bool) -> &[u8] {
        self.until_in(want, Duration::from_secs(15))
    }

    /// 同 [`Reader::until`]，每次读最多等 limit（原来的 secs）
    pub fn until_in(&mut self, want: impl Fn(&[u8]) -> bool, limit: Duration) -> &[u8] {
        self.s.set_read_timeout(Some(limit)).unwrap_or_else(|e| panic!("设不了读的时限：{e}"));
        while !want(&self.out) {
            self.pump();
        }
        &self.out
    }

    /// 读到收到一帧 kind 为止，返回它的内容（之前收到的别的帧照 [`Reader::until`] 那样记下）；每次读最多等 15 秒
    pub fn frame_of(&mut self, kind: u8) -> Vec<u8> {
        self.s.set_read_timeout(Some(Duration::from_secs(15))).unwrap_or_else(|e| panic!("设不了读的时限：{e}"));
        loop {
            if let Some(i) = self.frames.iter().position(|(k, _)| *k == kind) {
                return self.frames.remove(i).1;
            }
            self.pump();
        }
    }

    /// 读一次、解开收到的记录、拆成帧
    fn pump(&mut self) {
        {
            let mut data = vec![0u8; 65536];
            let tail = |out: &[u8]| String::from_utf8_lossy(&out[out.len().saturating_sub(300)..]).to_string();
            let got = loop {
                match self.s.read(&mut data) {
                    Ok(got) => break got,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => panic!("连接上读不到（{e}），已收到的输出：{:?}", tail(&self.out)),
                }
            };
            if got == 0 {
                panic!("连接断了，已收到的输出：{:?}", tail(&self.out));
            }
            data.truncate(got);
            self.buf.extend_from_slice(&data);
            loop {
                match self.ch.open(&mut self.buf) {
                    Ok(Some(rec)) => {
                        self.plain.extend_from_slice(&rec);
                        self.raw.extend_from_slice(&rec);
                    }
                    Ok(None) => break,
                    Err(why) => panic!("通道上的一条记录不对：{why}"),
                }
            }
            while self.plain.len() >= 5 {
                let n = u32::from_be_bytes([self.plain[1], self.plain[2], self.plain[3], self.plain[4]]) as usize;
                if self.plain.len() < 5 + n {
                    break;
                }
                let kind = self.plain[0];
                let payload: Vec<u8> = self.plain[5..5 + n].to_vec();
                self.plain.drain(..5 + n);
                self.kinds.insert(kind);
                if kind == OUTPUT {
                    self.out.extend_from_slice(&payload);
                } else if kind == EXIT {
                    // 退出码是内容的头 4 个字节（大端）；不够 4 个就是有的那些
                    let code = payload.iter().take(4).fold(0u32, |acc, b| acc << 8 | *b as u32);
                    self.out.extend_from_slice(format!("<EXIT {code}>").as_bytes());
                } else if (kind == SIZE || kind == PAST) && payload.len() >= 4 {
                    let (c, r) = (u16::from_be_bytes([payload[0], payload[1]]), u16::from_be_bytes([payload[2], payload[3]]));
                    let what = if kind == SIZE { "SIZE" } else { "PAST" };
                    self.out.extend_from_slice(format!("<{what} {c} {r}>").as_bytes());
                    if kind == PAST {
                        self.out.extend_from_slice(&payload[4..]);
                    }
                } else {
                    self.frames.push((kind, payload));
                }
            }
        }
    }
}
