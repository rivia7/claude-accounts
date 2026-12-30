//! front 的单元测试：真的连接（本机的环回地址），一头是这里的 `Front`，一头是测试自己的套接字。
//!
//! `replays_the_python_server`：tests/vectors/server_http.json 是真的 Python 服务器（Python 3.14，--behind-proxy）对一串原样的
//! 请求回的字节——请求行和请求头的各种写法、Content-Length 和签名那个头的各种写法、验签名之前各步的先后。这里把同样的字节发给
//! Rust 的，回的要一个字节不差（Date 的值除外）。

use super::*;
use crate::py::fs::TempDir;
use crate::py::json;
use crate::server::handler::tests::{signed, Bench, Signer};
use crate::server::limits::{Guards, Limits};
use crate::server::store::tests::said;
use crate::server::store::{Store, StoreCfg};
use crate::server::web::Web;
use crate::server::x509::testkit::{new_key, pem, self_signed};
use crate::server::x509::San;
use crate::server::{tls, LEVEL, MAX_CONN, MAX_CONN_IP};
use std::io::Read;
use std::os::fd::AsRawFd;

fn timing(deadline: u64, handshake: u64, request: u64) -> Timing {
    let ms = Duration::from_millis;
    Timing {
        deadline: ms(deadline),
        handshake: ms(handshake),
        request: ms(request),
        ws: ws::Times { stall: ms(request), idle: ms(request) },
    }
}

fn front(tls: Tls, proxied: bool, ctx: Arc<Ctx>, timing: Timing) -> Arc<Front> {
    Arc::new(Front { tls, proxied, ctx, slots: Mutex::new(Slots::for_listener()), timing })
}

/// 起一个监听（环回地址、随便一个端口），另一个线程里一直接连接交给 front
fn listen(front: &Arc<Front>) -> SocketAddr {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let front = Arc::clone(front);
    thread::spawn(move || {
        while let Ok((sock, peer)) = l.accept() {
            front.accept(sock, peer);
        }
    });
    addr
}

fn connect(addr: SocketAddr) -> TcpStream {
    let c = TcpStream::connect(addr).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    c
}

/// 读到对方关掉为止（对方先关、这边还有没发完的：收到的是“连接被重置”，读到的那些照样算）
fn read_all(c: &mut impl Read) -> Vec<u8> {
    let (mut out, mut buf) = (Vec::new(), [0u8; 16384]);
    loop {
        match c.read(&mut buf) {
            Ok(0) => return out,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) if matches!(e.kind(), io::ErrorKind::ConnectionReset | io::ErrorKind::BrokenPipe) => return out,
            Err(e) => panic!("读回复：{e}（已经读到 {} 个字节）", out.len()),
        }
    }
}

/// 发一段、读到对方关掉。eof：发完把发的那一半关掉
fn talk(addr: SocketAddr, send: &[u8], eof: bool) -> Vec<u8> {
    let mut c = connect(addr);
    let _ = c.write_all(send); // 对方不等读完就回了、关了的（请求行太长……）：写不进去不算错
    if eof {
        let _ = c.shutdown(Shutdown::Write);
    }
    read_all(&mut c)
}

fn text(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw).into_owned()
}

fn health(addr: SocketAddr) -> String {
    text(&talk(addr, b"GET /v1/health HTTP/1.0\r\n\r\n", false))
}

fn used(front: &Front) -> usize {
    lock(&front.slots).used()
}

/// 等到 ok 为真（最多 5 秒）
fn wait(what: &str, ok: impl Fn() -> bool) {
    let begin = Instant::now();
    while !ok() {
        assert!(begin.elapsed() < Duration::from_secs(5), "等不到：{what}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// 真的 Python 服务器回的每个字节（Date 的值除外）
#[test]
fn replays_the_python_server() {
    let doc = json::loads(include_str!("../../../tests/vectors/server_http.json")).unwrap().as_dict().unwrap();
    let dir = TempDir::new().unwrap();
    let path = format!("{}/state.json", dir.path);
    std::fs::write(&path, &*doc.str("state").unwrap()).unwrap();
    let cfg = StoreCfg {
        path: path.into(),
        ttl: 150.0,
        idle: 600.0,
        retain: 30.0 * 86400.0,
        keys_path: None,
        cost_path: None,
        cost_keep: 100.0 * 86400.0,
    };
    let store = Store::open(&cfg, &doc.str("root").unwrap(), Limits::DEFAULT, 0.0).unwrap();
    let ctx =
        Ctx { store: Mutex::new(store), remote: None, relay: None, web: None, guards: Mutex::new(Guards::new()), sig_ok: true };
    let addr = listen(&front(Tls::Plain, true, Arc::new(ctx), Timing::python()));
    // 文件里每个字符是一个字节
    let bytes = |s: &str| -> Vec<u8> { s.chars().map(|c| u8::try_from(u32::from(c)).unwrap()).collect() };
    let cases = doc.list("cases").unwrap().items();
    assert!(cases.len() >= 140);
    let begin = Instant::now();
    for case in cases {
        let case = case.as_dict().unwrap();
        let name = case.str("name").unwrap();
        let mut send = Vec::new();
        for part in case.list("send").unwrap().items() {
            match part.as_list() {
                Some(repeated) => {
                    let unit = bytes(repeated.get(0).unwrap().as_str().unwrap());
                    for _ in 0..repeated.get(1).unwrap().as_int().unwrap() {
                        send.extend_from_slice(&unit);
                    }
                }
                None => send.extend_from_slice(&bytes(part.as_str().unwrap())),
            }
        }
        let got = talk(addr, &send, case.get("eof").unwrap().as_bool().unwrap());
        let mut got: String = got.iter().map(|b| char::from(*b)).collect();
        if let Some(at) = got.find("\r\nDate: ").filter(|_| got.starts_with("HTTP/1.0 ")) {
            let end = at + 8 + got[at + 8..].find("\r\n").unwrap();
            got.replace_range(at + 8..end, "@");
        }
        assert_eq!(got, &*case.str("recv").unwrap(), "{name}");
    }
    assert!(begin.elapsed() < Duration::from_secs(10), "哪一条在等到期限：{:?}", begin.elapsed());
    assert!(doc.str("log").unwrap().is_empty() && said().is_empty(), "Python 的服务器这一路什么都没说");
}

/// 签了名的请求从连接上走一遍：登记、上报、看；正文分几次到、头和正文一起到都行
#[test]
fn signed_requests_over_a_connection() {
    let b = Bench::new();
    let f = front(Tls::Plain, false, Arc::clone(&b.ctx), Timing::python());
    let addr = listen(&f);
    let a = Signer::new(1);
    let now = time::time();
    let wire = |op: &str, who: &Signer, more: &str| -> Vec<u8> {
        let body = format!(r#"{{"v":1,"op":"{op}","key":"{}","ts":{now},"nonce":"{}"{more}}}"#, who.fp, b.nonce());
        let req = signed(op, who, &body);
        let mut out = format!("POST {} HTTP/1.1\r\nHost: team.example.com\r\n", req.target).into_bytes();
        for (name, value) in &req.headers {
            out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
        }
        out.extend_from_slice(b"\r\n");
        out.extend_from_slice(&req.body);
        out
    };
    let more = format!(r#","devices":{{"0101010101010101":{{"pub":"{}","name":"书房"}}}}"#, a.line);
    let got = text(&talk(addr, &wire("team_enroll", &b.root, &more), false));
    assert!(got.starts_with("HTTP/1.0 200 OK\r\nServer: cca-presence/1 \r\nDate: "), "{got}");
    assert!(
        got.contains("\r\nContent-Type: application/json\r\n") && got.contains(r#""names":{"0101010101010101":"书房"}"#),
        "{got}"
    );
    // 头和正文分开到、正文一个字节一个字节到
    let req = wire("report", &a, r#","units":{}"#);
    let split = req.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let mut c = connect(addr);
    c.set_nodelay(true).unwrap();
    c.write_all(&req[..split]).unwrap();
    thread::sleep(Duration::from_millis(30));
    for byte in &req[split..split + 20] {
        c.write_all(&[*byte]).unwrap();
        thread::sleep(Duration::from_millis(2));
    }
    c.write_all(&req[split + 20..]).unwrap();
    let got = text(&read_all(&mut c));
    assert!(got.starts_with("HTTP/1.0 200 OK\r\n") && got.ends_with(r#"{"v":1,"ok":true,"ttl":150.0,"idle":600.0}"#), "{got}");
    // 正文没发完就把发的那一半关了：400；同一个请求再发一次：nonce 没记下，照常
    let req = wire("report", &a, r#","units":{}"#);
    let got = text(&talk(addr, &req[..req.len() - 1], true));
    assert!(got.starts_with("HTTP/1.0 400 Bad Request\r\n") && got.ends_with(r#"{"error":"bad"}"#), "{got}");
    assert!(text(&talk(addr, &req, false)).starts_with("HTTP/1.0 200 OK\r\n"));
    assert!(text(&talk(addr, &req, false)).starts_with("HTTP/1.0 409 Conflict\r\n"), "这一次是重放");
    // 回完就关：名额都还了
    wait("名额还回来", || used(&f) == 0);
    said();
}

/// TLS：握手在处理这个连接的线程里做；握不成、不是 TLS 的不回、不说话
#[test]
fn tls_connections() {
    let dir = TempDir::new().unwrap();
    let key = new_key();
    let cert = self_signed(&key, Some(&[San::Ip("127.0.0.1".into())]));
    let put = |name: &str, text: String| {
        let path = std::path::Path::new(&dir.path).join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    let config = tls::load_pair(&put("cert.pem", pem("CERTIFICATE", &cert)), &put("key.pem", pem("PRIVATE KEY", &key))).unwrap();
    let b = Bench::new();
    let f = front(Tls::Fixed(config), false, Arc::clone(&b.ctx), timing(3000, 300, 3000));
    let addr = listen(&f);
    let client = |cert: &[u8]| {
        let mut roots = rustls::RootCertStore::empty();
        roots.add(rustls::pki_types::CertificateDer::from(cert.to_vec())).unwrap();
        let config = tls::client_config(roots).unwrap();
        let name = rustls::pki_types::ServerName::try_from("127.0.0.1").unwrap();
        rustls::StreamOwned::new(rustls::ClientConnection::new(config, name).unwrap(), connect(addr))
    };
    let mut c = client(&cert);
    c.write_all(b"GET /v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
    let mut got = Vec::new();
    c.read_to_end(&mut got).unwrap(); // 服务器关之前说了 close_notify：读到头不算出错
    let got = text(&got);
    assert!(got.starts_with("HTTP/1.0 200 OK\r\n") && got.contains(r#""mode":"team""#), "{got}");
    // 一个比一条 TLS 记录大的回复（记录最大 16 KiB）：一份 60 KiB 的密文存进去再取回来
    let (a, other) = (Signer::new(1), Signer::new(3));
    b.enroll(&a, &"01".repeat(8), "a");
    b.enroll(&other, &"03".repeat(8), "c");
    let now = time::time();
    let acct = "ab".repeat(16);
    let blob = format!(r#"{{"n":"{}","c":"{}","t":"{}"}}"#, "A".repeat(22) + "==", "A".repeat(60000), "A".repeat(43) + "=");
    let post = |who: &Signer, more: &str| -> String {
        let body = format!(r#"{{"v":1,"op":"ledger","key":"{}","ts":{now},"nonce":"{}"{more}}}"#, who.fp, b.nonce());
        let req = signed("ledger", who, &body);
        let mut c = client(&cert);
        let head = format!(
            "POST /v1/ledger HTTP/1.1\r\nContent-Length: {}\r\nX-Cca-Sig: {}\r\n\r\n",
            body.len(),
            req.header("X-Cca-Sig").unwrap()
        );
        c.write_all(head.as_bytes()).unwrap();
        c.write_all(body.as_bytes()).unwrap();
        let mut got = Vec::new();
        c.read_to_end(&mut got).unwrap();
        text(&got)
    };
    let stored = post(&a, &format!(r#","put":{{"{acct}":{blob}}},"get":[]"#));
    assert!(stored.starts_with("HTTP/1.0 200 OK\r\n"), "{stored}");
    let fetched = post(&other, &format!(r#","put":{{}},"get":["{acct}"]"#)); // 别的设备来取：带着密文
    assert!(fetched.starts_with("HTTP/1.0 200 OK\r\n") && fetched.contains(&"A".repeat(60000)), "{} 个字节", fetched.len());
    // 不认这张证书的客户端：握手不成
    let other = self_signed(&new_key(), Some(&[San::Ip("127.0.0.1".into())]));
    let mut c = client(&other);
    assert!(c.write_all(b"GET /v1/health HTTP/1.0\r\n\r\n").is_err() || c.read_to_end(&mut Vec::new()).is_err());
    // 不是 TLS 的：不回 HTTP 的回复，关掉（rustls 关之前给一条 TLS 的 alert：7 个字节；Python 的 ssl 遇到明文的 HTTP 什么都不给）
    let got = talk(addr, b"GET /v1/health HTTP/1.0\r\n\r\n", false);
    assert!(got.is_empty() || (got.len() == 7 && got[0] == 21), "{got:?}");
    // 连上来什么都不发：握手那一步最多等 300 毫秒
    let begin = Instant::now();
    assert_eq!(read_all(&mut connect(addr)), b"");
    let waited = begin.elapsed();
    assert!(waited >= Duration::from_millis(250) && waited < Duration::from_millis(2500), "{waited:?}");
    // 握完手就走、握完手不说话：都不出声
    drop(client(&cert));
    let mut idle = client(&cert);
    idle.conn.complete_io(&mut idle.sock).unwrap();
    drop(idle);
    wait("名额还回来", || used(&f) == 0);
    assert!(said().is_empty());
}

/// 网页端的证书还没有：这个端口上的连接不握手，直接断开
#[test]
fn no_certificate_yet() {
    let dir = TempDir::new().unwrap();
    let missing = |name: &str| std::path::Path::new(&dir.path).join(name);
    let certs = Arc::new(CertCtx::new(&missing("fullchain.pem"), &missing("privkey.pem"), time::monotonic()));
    let b = Bench::new();
    let f = front(Tls::Reload(certs), false, Arc::clone(&b.ctx), Timing::python());
    let addr = listen(&f);
    let begin = Instant::now();
    assert_eq!(talk(addr, b"", false), b"");
    assert_eq!(talk(addr, b"GET /v1/health HTTP/1.0\r\n\r\n", false), b"");
    assert!(begin.elapsed() < Duration::from_secs(2));
    wait("名额还回来", || used(&f) == 0);
}

/// 同时处理的连接：同一个 IP 8 个、一共 64 个，多了的直接断开；--behind-proxy 时只看总数
#[test]
fn connection_caps() {
    let b = Bench::new();
    let f = front(Tls::Plain, false, Arc::clone(&b.ctx), timing(4000, 4000, 4000));
    let addr = listen(&f);
    let mut idle: Vec<TcpStream> = (0..MAX_CONN_IP).map(|_| connect(addr)).collect();
    wait("8 个都占上名额", || used(&f) == MAX_CONN_IP);
    let begin = Instant::now();
    assert_eq!(talk(addr, b"GET /v1/health HTTP/1.0\r\n\r\n", false), b"", "同一个 IP 第 9 个：直接断开");
    assert!(begin.elapsed() < Duration::from_secs(1), "不排队");
    assert_eq!(used(&f), MAX_CONN_IP);
    // 关掉一个，名额就回来一个
    idle.pop();
    wait("还回一个名额", || used(&f) == MAX_CONN_IP - 1);
    assert!(health(addr).starts_with("HTTP/1.0 200 OK\r\n"));
    // 占着不说话的到了期限被断开，名额都回来
    for c in &mut idle {
        assert_eq!(read_all(c), b"");
    }
    wait("名额都还回来", || used(&f) == 0);

    // 代理后面：连过来的都是代理，同一个 IP 可以过 8 个，到总数为止
    let p = front(Tls::Plain, true, Arc::clone(&b.ctx), timing(4000, 4000, 4000));
    let addr = listen(&p);
    let idle: Vec<TcpStream> = (0..MAX_CONN).map(|_| connect(addr)).collect();
    wait("64 个都占上名额", || used(&p) == MAX_CONN);
    assert_eq!(talk(addr, b"GET /v1/health HTTP/1.0\r\n\r\n", false), b"", "第 65 个");
    drop(idle);
    wait("名额都还回来", || used(&p) == 0);
    assert!(health(addr).starts_with("HTTP/1.0 200 OK\r\n"));
    assert!(said().is_empty());
}

/// 期限：整条连接从接进来起算，一个字节一个字节慢慢发也占不住；一次读最多等那么久。到点不回、不说话
#[test]
fn deadlines() {
    let b = Bench::new();
    // 整条连接 400 毫秒，一次读写 5 秒
    let f = front(Tls::Plain, false, Arc::clone(&b.ctx), timing(400, 5000, 5000));
    let addr = listen(&f);
    let begin = Instant::now();
    let mut slow = connect(addr);
    let writer = slow.try_clone().unwrap();
    let drip = thread::spawn(move || {
        for byte in b"GET /v1/health HTTP/1.0\r\nX-Slow: 0123456789012345678901234567890123456789\r\n\r\n" {
            if (&writer).write_all(&[*byte]).is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    });
    assert_eq!(read_all(&mut slow), b"", "到点就断，不回");
    let waited = begin.elapsed();
    assert!(waited >= Duration::from_millis(350) && waited < Duration::from_millis(3000), "{waited:?}");
    drip.join().unwrap();
    // 正文读到一半到点了：也是不回
    let begin = Instant::now();
    assert_eq!(talk(addr, b"POST /v1/report HTTP/1.0\r\nContent-Length: 10\r\nX-Cca-Sig: QUJD\r\n\r\n{", false), b"");
    assert!(begin.elapsed() >= Duration::from_millis(350));
    // 期限以内说完的照常
    assert!(health(addr).starts_with("HTTP/1.0 200 OK\r\n"));

    // 一次读最多等 150 毫秒（整条连接 5 秒）
    let f = front(Tls::Plain, false, Arc::clone(&b.ctx), timing(5000, 5000, 150));
    let addr = listen(&f);
    let begin = Instant::now();
    assert_eq!(talk(addr, b"GET /v1/health HTTP/1.0\r\n", false), b"");
    let waited = begin.elapsed();
    assert!(waited >= Duration::from_millis(120) && waited < Duration::from_millis(2500), "{waited:?}");
    wait("名额还回来", || used(&f) == 0);
    assert!(said().is_empty());
}

/// 读写出错（不是等过了头）：日志里说一句；等过了头、对方正常关掉的不说
#[test]
fn io_errors_are_logged_once() {
    let b = Bench::new();
    let f = front(Tls::Plain, false, Arc::clone(&b.ctx), timing(2000, 2000, 2000));
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    // 在这个线程里处理（say 说的话是记在线程里的）
    let serve_one = |client: thread::JoinHandle<()>| {
        let (sock, peer) = l.accept().unwrap();
        client.join().unwrap(); // 对方做完它的事（发、重置、关）再处理：读到的就是那个结果
        assert!(lock(&f.slots).take("127.0.0.1", false));
        f.connection(sock, peer.ip(), Slot { slots: &f.slots, ip: "127.0.0.1" }, Instant::now(), Vec::new());
        assert_eq!(used(&f), 0);
        said()
    };
    // 发了半个请求就把连接重置了（SO_LINGER 0：关的时候发 RST）
    let reset = thread::spawn(move || {
        let c = TcpStream::connect(addr).unwrap();
        (&c).write_all(b"POST /v1/report HTTP/1.0\r\nContent-Le").unwrap();
        let linger = libc::linger { l_onoff: 1, l_linger: 0 };
        let size = std::mem::size_of::<libc::linger>() as libc::socklen_t;
        // SAFETY: c 是开着的套接字，linger 是这个选项要的那个结构
        assert_eq!(
            unsafe { libc::setsockopt(c.as_raw_fd(), libc::SOL_SOCKET, libc::SO_LINGER, (&raw const linger).cast(), size) },
            0
        );
    });
    let want = os_error_text(&io::Error::from_raw_os_error(libc::ECONNRESET));
    assert_eq!(serve_one(reset), [format!("cca-presence: 处理请求出错：{want}")]);
    // 正常关掉的（发了半个请求、什么都没发）：照读到头处理，不说话
    for sent in [&b"GET /v1/hea"[..], b""] {
        let closed = thread::spawn(move || {
            let c = TcpStream::connect(addr).unwrap();
            (&c).write_all(sent).unwrap();
        });
        assert!(serve_one(closed).is_empty());
    }
}

/// 浏览器发的一帧（加了掩码的）
fn ws_frame(op: u8, data: &[u8]) -> Vec<u8> {
    const KEY: [u8; 4] = [0x37, 0xfa, 0x21, 0x3d];
    let mut out = vec![0x80 | op];
    match data.len() {
        n if n < 126 => out.push(0x80 | n as u8),
        n if n < 65536 => {
            out.push(0x80 | 126);
            out.extend((n as u16).to_be_bytes());
        }
        n => {
            out.push(0x80 | 127);
            out.extend((n as u64).to_be_bytes());
        }
    }
    out.extend(KEY);
    out.extend(data.iter().zip(KEY.iter().cycle()).map(|(d, k)| d ^ k));
    out
}

/// 读服务器发的一帧（不加掩码的）：操作码和内容
fn ws_read(c: &mut impl Read) -> (u8, Vec<u8>) {
    use crate::server::relay::tests::read_n;
    let head = read_n(c, 2);
    assert_eq!(head[1] & 0x80, 0, "服务器发的帧不加掩码");
    let n = match head[1] & 0x7f {
        126 => u16::from_be_bytes(read_n(c, 2).try_into().unwrap()) as usize,
        127 => u64::from_be_bytes(read_n(c, 8).try_into().unwrap()) as usize,
        n => n as usize,
    };
    (head[0] & 0x0f, read_n(c, n))
}

/// 一帧一帧读二进制帧，凑够 n 个字节
fn ws_bytes(c: &mut impl Read, n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while out.len() < n {
        let (op, data) = ws_read(c);
        assert_eq!(op, 2, "{:?}", String::from_utf8_lossy(&data));
        out.extend(data);
    }
    out
}

/// 整个服务器接在一起（接连接的、处理请求的、网页端、WebSocket、中转的线程、中转记着的那一份）：浏览器在这个端口上取页面、
/// 升级成 WebSocket、说开场白，和宿主为它另连的那一条对接，两个方向收发；哪一头走了另一头都跟着关，占着的名额（处理请求的、
/// WebSocket 的、中转管着的连接）都还回来
#[test]
fn a_browser_attaches_through_the_websocket() {
    use crate::server::relay::tests::{closed, hex, pattern, read_n, relay_line, Net, CN};
    const ORIGIN: &str = "https://relay.example.com:18446";
    let net = Net::with_web(&format!("{ORIGIN}/"));
    let dir = TempDir::new().unwrap();
    let root = std::path::Path::new(&dir.path);
    std::fs::write(root.join("index.html"), "<title>cca</title>\n").unwrap();
    let web = Web::open(&format!("{ORIGIN}/"), Some(root), None).unwrap();
    let cfg = StoreCfg {
        path: root.join("state.json"),
        ttl: 150.0,
        idle: 600.0,
        retain: 30.0 * 86400.0,
        keys_path: None,
        cost_path: None,
        cost_keep: 100.0 * 86400.0,
    };
    let store = Store::open(&cfg, &Signer::new(200).line, Limits::DEFAULT, 0.0).unwrap();
    let ctx = Arc::new(Ctx {
        store: Mutex::new(store),
        remote: Some(Arc::clone(&net.sh)),
        relay: Some(Arc::clone(&net.handle)),
        web: Some(web),
        guards: Mutex::new(Guards::new()),
        sig_ok: true,
    });
    let f = front(Tls::Plain, false, Arc::clone(&ctx), Timing::python());
    let addr = listen(&f);
    let web = ctx.web.as_ref().unwrap();
    // 页面和 /v1/health 都在这个端口上
    let page = text(&talk(addr, b"GET / HTTP/1.1\r\nHost: relay.example.com:18446\r\n\r\n", false));
    assert!(page.starts_with("HTTP/1.0 200 OK\r\n") && page.ends_with("<title>cca</title>\n"), "{page}");
    let up = health(addr);
    assert!(up.contains(&format!(r#""web":"{ORIGIN}/""#)) && up.contains(r#""relay":{"port":18444,"guests":true}"#), "{up}");

    let pid = net.pair(1, 2, 1);
    let sid = hex(50);
    let (mut host, key) = net.host(1, &sid, &[&pid]);
    let upgrade = |tid: &str| {
        let mut c = connect(addr);
        let head = format!(
            "GET /v1/relay/ws?t={tid} HTTP/1.1\r\nHost: relay.example.com:18446\r\nUpgrade: websocket\r\n\
             Connection: keep-alive, Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
             Origin: {ORIGIN}\r\n\r\n"
        );
        c.write_all(head.as_bytes()).unwrap();
        c
    };
    let switched = ws::switching("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    // 没有这张票据：403，不占名额
    let refused = text(&read_all(&mut upgrade(&hex(7))));
    assert!(refused.starts_with("HTTP/1.0 403 ") && refused.ends_with(r#"{"error":"ticket"}"#), "{refused}");
    assert_eq!(web.conns(), 0);
    let (vt, vkey) = net.view_ticket(2, &sid, &pid);
    let mut c = upgrade(&vt);
    assert_eq!(read_n(&mut c, switched.len()), switched);
    wait("处理请求的名额还了，WebSocket 的占着", || used(&f) == 0 && web.conns() == 1);
    // 同一张票据开不了第二条
    let again = text(&read_all(&mut upgrade(&vt)));
    assert!(again.starts_with("HTTP/1.0 403 ") && again.ends_with(r#"{"error":"ticket"}"#), "{again}");
    // 开场白走 WebSocket 的帧（拆成两帧）；宿主的控制连接上收到 JOIN，另连一条，两头都收到 OK
    let (line, ok) = relay_line("view", &vt, &vkey, CN);
    let (first, rest) = line.as_bytes().split_at(20);
    c.write_all(&ws_frame(2, first)).unwrap();
    c.write_all(&ws_frame(2, rest)).unwrap();
    let mut join = net.join(&mut host, &key, &pid);
    assert_eq!(ws_bytes(&mut c, ok.len()), ok.as_bytes());
    // 两个方向各 300 KB：一个字节不差
    let (up, down) = (pattern(300_000, 1), pattern(300_000, 2));
    let frames: Vec<u8> = up.chunks(70_000).flat_map(|part| ws_frame(2, part)).collect();
    let mut w = c.try_clone().unwrap();
    let writer = thread::spawn(move || w.write_all(&frames).unwrap());
    assert!(read_n(&mut join, up.len()) == up);
    writer.join().unwrap();
    join.write_all(&down).unwrap();
    assert!(ws_bytes(&mut c, down.len()) == down);
    c.write_all(&ws_frame(9, b"hi")).unwrap();
    assert_eq!(ws_read(&mut c), (10, b"hi".to_vec()), "ping 回 pong");
    // 宿主那一条关了：浏览器收到关闭帧，连接关掉；名额都还了（中转只剩宿主的控制连接）
    drop(join);
    assert_eq!(ws_read(&mut c), (8, vec![]));
    assert_eq!(read_all(&mut c), b"");
    wait("名额都还了", || web.conns() == 0 && used(&f) == 0 && net.conns() == 1);

    // 再接一次，这回浏览器不打招呼就走了：宿主为它连的那一条也关掉
    let (vt, vkey) = net.view_ticket(2, &sid, &pid);
    let mut c = upgrade(&vt);
    assert_eq!(read_n(&mut c, switched.len()), switched);
    let (line, ok) = relay_line("view", &vt, &vkey, CN);
    c.write_all(&ws_frame(2, line.as_bytes())).unwrap();
    let mut join = net.join(&mut host, &key, &pid);
    assert_eq!(ws_bytes(&mut c, ok.len()), ok.as_bytes());
    drop(c);
    assert!(closed(&mut join));
    wait("名额都还了", || web.conns() == 0 && used(&f) == 0 && net.conns() == 1);

    // 开场白不对：中转回的那一行原样到浏览器，然后是关闭帧
    let (vt, _) = net.view_ticket(2, &sid, &pid);
    let mut c = upgrade(&vt);
    assert_eq!(read_n(&mut c, switched.len()), switched);
    c.write_all(&ws_frame(2, b"hello\n")).unwrap();
    assert_eq!(ws_bytes(&mut c, 20), b"CCA-RELAY/1 ERR bad\n");
    assert_eq!(ws_read(&mut c), (8, vec![]));
    assert_eq!(read_all(&mut c), b"");
    wait("名额都还了", || web.conns() == 0 && used(&f) == 0 && net.conns() == 1);
    drop(host);
}

/// 入口转来的连接（entry.rs）：数据端口认过入口说的那一行，后面是 TLS 的握手就交到这里，和这个端口上接进来的一样处理——
/// 证书还是这台服务器的那一张；同时几个连接照入口报的设备的地址算
#[test]
fn requests_arrive_through_an_entry() {
    use crate::server::entry;
    use crate::server::relay::tests::Net;
    let net = Net::new();
    let dir = TempDir::new().unwrap();
    let root = std::path::Path::new(&dir.path);
    let key = new_key();
    let cert = self_signed(&key, Some(&[San::Ip("127.0.0.1".into())]));
    let put = |name: &str, text: String| {
        let path = root.join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    let config = tls::load_pair(&put("cert.pem", pem("CERTIFICATE", &cert)), &put("key.pem", pem("PRIVATE KEY", &key))).unwrap();
    let cfg = StoreCfg {
        path: root.join("state.json"),
        ttl: 150.0,
        idle: 600.0,
        retain: 30.0 * 86400.0,
        keys_path: None,
        cost_path: None,
        cost_keep: 100.0 * 86400.0,
    };
    let admin = Signer::new(200);
    let store = Store::open(&cfg, &admin.line, Limits::DEFAULT, 0.0).unwrap();
    let team = store.team_id().to_string();
    let ctx = Arc::new(Ctx {
        store: Mutex::new(store),
        remote: Some(Arc::clone(&net.sh)),
        relay: Some(Arc::clone(&net.handle)),
        web: None,
        guards: Mutex::new(Guards::new()),
        sig_ok: true,
    });
    let f = front(Tls::Fixed(config), false, Arc::clone(&ctx), timing(4000, 4000, 4000));
    let weak = Arc::downgrade(&f);
    net.handle.set_api(Arc::new(move |sock, ip, early| {
        if let Some(f) = weak.upgrade() {
            f.accept_via(sock, ip, early);
        }
    }));
    // 根密钥登记一个入口（这一个请求不经连接，直接交给处理请求的那一步）
    let ekey = entry::Key::from_seed(7);
    let set = format!(
        r#"{{"v":1,"op":"team_entries","key":"{}","ts":{},"nonce":"{}","entries":[{{"key":"{}","name":"入口"}}]}}"#,
        admin.fp,
        time::time(),
        "cd".repeat(16),
        ekey.public()
    );
    let req = signed("team_entries", &admin, &set);
    let peer: IpAddr = "192.0.2.7".parse().unwrap();
    let Ok(n) = handler::admit(&ctx, peer, false, &req) else { panic!("登记入口的请求没过") };
    assert!(matches!(handler::answer(&ctx, peer, false, &req, n), Outcome::Json(200, _)));
    // 设备那一头：连的是数据端口（入口替它连的），先是入口的那一行，然后照常握手——钉的还是服务器的证书
    let via = |ip: &str| {
        let mut sock = net.dial();
        sock.write_all(&ekey.hello(&team, entry::Kind::Pipe, ip, time::time()).unwrap()).unwrap();
        let mut roots = rustls::RootCertStore::empty();
        roots.add(rustls::pki_types::CertificateDer::from(cert.to_vec())).unwrap();
        let config = tls::client_config(roots).unwrap();
        let name = rustls::pki_types::ServerName::try_from("127.0.0.1").unwrap();
        rustls::StreamOwned::new(rustls::ClientConnection::new(config, name).unwrap(), sock)
    };
    let mut c = via("203.0.113.5");
    c.write_all(b"GET /v1/version HTTP/1.1\r\nHost: entry.example.com\r\n\r\n").unwrap();
    let mut got = Vec::new();
    c.read_to_end(&mut got).unwrap();
    let got = text(&got);
    assert!(got.starts_with("HTTP/1.0 200 OK\r\n") && got.ends_with(&format!(r#"{{"v":1,"level":{LEVEL}}}"#)), "{got}");
    // 签了名的请求也一样：根密钥看入口的名单，这个入口刚来过
    let body = format!(r#"{{"v":1,"op":"team_entries","key":"{}","ts":{},"nonce":"{}"}}"#, admin.fp, time::time(), "ab".repeat(16));
    let req = signed("team_entries", &admin, &body);
    let head = format!(
        "POST /v1/team_entries HTTP/1.1\r\nContent-Length: {}\r\nX-Cca-Sig: {}\r\n\r\n",
        body.len(),
        req.header("X-Cca-Sig").unwrap()
    );
    let mut c = via("203.0.113.5");
    c.write_all(head.as_bytes()).unwrap();
    c.write_all(body.as_bytes()).unwrap();
    let mut got = Vec::new();
    c.read_to_end(&mut got).unwrap();
    let got = text(&got);
    assert!(got.starts_with("HTTP/1.0 200 OK\r\n") && got.contains(&format!(r#""id":"{}""#, ekey.id)), "{got}");
    assert!(!got.contains(r#""seen":0}"#), "{got}");
    wait("名额还回来", || used(&f) == 0 && net.conns() == 0);
    // 同一个设备的地址占满了它的名额（握完手不说话）：再来一条握不成；别的地址照常——入口自己的地址不算
    let mut held = Vec::new();
    for _ in 0..MAX_CONN_IP {
        let mut c = via("203.0.113.6");
        c.conn.complete_io(&mut c.sock).unwrap();
        held.push(c);
    }
    wait("都占上了", || used(&f) == MAX_CONN_IP);
    let mut over = via("203.0.113.6");
    assert!(over.write_all(b"GET /v1/version HTTP/1.0\r\n\r\n").is_err() || over.read_to_end(&mut Vec::new()).is_err());
    let mut other = via("203.0.113.7");
    other.write_all(b"GET /v1/version HTTP/1.0\r\n\r\n").unwrap();
    let mut got = Vec::new();
    other.read_to_end(&mut got).unwrap();
    assert!(text(&got).starts_with("HTTP/1.0 200 OK\r\n"));
    drop(held);
    wait("名额都还了", || used(&f) == 0);
    said();
}
