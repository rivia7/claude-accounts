//! 入口的单元测试：那一行怎么写、怎么验，密钥文件，参数；转连接的循环（一头是测试自己的套接字，另一头是测试里假的服务器）。
//! 服务器那一头怎么认这一行在 relay、front 的测试里。

use super::pipe::{run_until, Cfg, Knobs, Stop};
use super::*;
use crate::py::fs::TempDir;
use crate::server::relay::tests::{closed, pattern, read_line, read_n, wait_for};
use std::net::{Shutdown, SocketAddr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

const TEAM: &str = "0123456789abcdef0123456789abcdef";

fn text(line: &[u8]) -> String {
    String::from_utf8(line.to_vec()).unwrap().trim_end_matches('\n').to_string()
}

/// 那一行：样子合 `wire::entry_line`，读得回来，只有登记的那把公钥、同一个 Team、一个字没改的才验得过
#[test]
fn the_line_is_signed_for_one_team() {
    let key = Key::from_seed(7);
    assert_eq!(key.id.len(), 16);
    let public = key_bytes(&key.public()).unwrap();
    assert_eq!(key_id(&public), key.id);
    let line = key.hello_with(TEAM, Kind::Pipe, "203.0.113.9", 1_800_000_000.7, "00112233445566ff");
    assert_eq!(line.last(), Some(&b'\n'));
    let line = text(&line);
    assert!(line.starts_with(&format!("CCA-ENTRY/1 pipe {} 203.0.113.9 1800000000 00112233445566ff ", key.id)), "{line}");
    let hello = parse(&line).unwrap();
    assert_eq!(
        (hello.kind, hello.ts, hello.ip.as_str(), hello.nonce.as_str()),
        (Kind::Pipe, 1_800_000_000, "203.0.113.9", "00112233445566ff")
    );
    assert!(hello.signed_by(TEAM, &public));
    // Ed25519 的签名是定的：同样的内容两次一模一样
    assert_eq!(text(&key.hello_with(TEAM, Kind::Pipe, "203.0.113.9", 1_800_000_000.7, "00112233445566ff")), line);
    // 别的 Team、别的公钥
    assert!(!hello.signed_by(&"f".repeat(32), &public));
    assert!(!hello.signed_by(TEAM, &key_bytes(&Key::from_seed(8).public()).unwrap()));
    // 改了地址、时间、随机数、种类的：样子还对，验不过
    for (from, to) in [
        ("203.0.113.9", "203.0.113.8"),
        ("1800000000", "1800000001"),
        ("00112233445566ff", "00112233445566fe"),
        (" pipe ", " ping "),
    ] {
        let forged = parse(&line.replace(from, to)).unwrap();
        assert!(!forged.signed_by(TEAM, &public), "{from} → {to}");
    }
    // 最长的地址（IPv6）也在数据端口一行的上限（256 个字节）以内
    let long = key.hello(TEAM, Kind::Ping, "2001:0db8:85a3:0000:0000:8a2e:0370:7334", 1_800_000_000.0).unwrap();
    assert!(long.len() <= 256 && parse(&text(&long)).unwrap().signed_by(TEAM, &public), "{}", long.len());
    // 每次的随机数不一样
    assert_ne!(key.hello(TEAM, Kind::Ping, "0.0.0.0", 1.0).unwrap(), key.hello(TEAM, Kind::Ping, "0.0.0.0", 1.0).unwrap());
    // 样子不对的
    for bad in [
        "",
        "CCA-ENTRY/1 pipe",
        &line.replace("CCA-ENTRY/1", "CCA-ENTRY/2"),
        &line.replace(" pipe ", " host "),
        &line.replace("203.0.113.9", "example.com"),
        &line.replace("1800000000", "-1"),
        &format!("{line} x"),
        &line[..line.len() - 1],
    ] {
        assert!(parse(bad).is_none(), "{bad}");
    }
    // 公钥的写法：32 个字节的 base64
    for bad in ["", "AAAA", &"A".repeat(44), &format!("{}==", "A".repeat(42)), &format!("{}=", "*".repeat(43))] {
        assert!(key_bytes(bad).is_none(), "{bad}");
    }
}

/// 密钥文件：没有就生成（600），再读是同一把；不是密钥的文件不替换
/// 用过的随机数：同一个入口的同一个只认一次；照时间分格子，认不了的那些整格扔掉；一共只记这么多个
#[test]
fn spent_nonces_are_bounded() {
    let (a, b) = ("00000000000000aa", "00000000000000bb");
    let w = TS_WINDOW;
    let at = |ts: i64| ts as f64 + 0.5;
    let mut spent = Spent::new(3);
    assert_eq!(spent.add(a, "0000000000000001", 10 * w, at(10 * w)), Fresh::New);
    assert_eq!(spent.add(a, "0000000000000001", 10 * w, at(10 * w + 200)), Fresh::Used);
    // 别的入口的同一个随机数是另一个
    assert_eq!(spent.add(b, "0000000000000001", 10 * w, at(10 * w)), Fresh::New);
    assert_eq!(spent.add(a, "ffffffffffffffff", 10 * w + 1, at(10 * w)), Fresh::New);
    assert_eq!(spent.len(), 3);
    // 满了：新的不认，用过的照样说用过了
    assert_eq!(spent.add(a, "0000000000000002", 10 * w, at(10 * w)), Fresh::Full);
    assert_eq!(spent.add(b, "0000000000000001", 10 * w, at(10 * w)), Fresh::Used);
    // 那一行的时间还认得了的时候（它那一格的下一格里）都记着：时间在前一格、后一格的各在各的格里
    assert_eq!(spent.add(a, "0000000000000001", 10 * w, at(11 * w + w - 1)), Fresh::Used);
    assert_eq!(spent.len(), 3);
    // 过了两格：那一行的时间已经认不了，整格扔掉，腾出地方
    assert_eq!(spent.add(a, "0000000000000003", 12 * w, at(12 * w)), Fresh::New);
    assert_eq!(spent.len(), 1);
    // 前一格、后一格的时间（和服务器差在 TS_WINDOW 以内）各记各的
    assert_eq!(spent.add(a, "0000000000000004", 12 * w - 1, at(12 * w)), Fresh::New);
    assert_eq!(spent.add(a, "0000000000000005", 13 * w, at(12 * w + 1)), Fresh::New);
    assert_eq!(spent.add(a, "0000000000000004", 12 * w - 1, at(12 * w + 5)), Fresh::Used);
    assert_eq!(spent.len(), 3);
    // 到了下一格：前一格的那一个已经认不了、扔掉了，别的还记着
    assert_eq!(spent.add(a, "0000000000000005", 13 * w, at(13 * w + 5)), Fresh::Used);
    assert_eq!(spent.len(), 2);
    // 时钟往回拨了很多：留在后面的那些也扔掉（不然占着地方等不到头）
    assert_eq!(spent.add(a, "0000000000000006", 2 * w, at(2 * w)), Fresh::New);
    assert_eq!(spent.len(), 1);
    // 一个都不许记的：什么都不认
    assert_eq!(Spent::new(0).add(a, "0000000000000001", 10 * w, at(10 * w)), Fresh::Full);
    // 样子不对的（parse 不会给出来）不认
    assert_eq!(Spent::new(3).add("xyz", "0000000000000001", 10 * w, at(10 * w)), Fresh::Used);
}

#[test]
fn the_key_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new().unwrap();
    let path = std::path::Path::new(&dir.path).join("data/entry.key");
    let first = Key::load_or_create(&path).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    let again = Key::load_or_create(&path).unwrap();
    assert_eq!((again.public(), &again.id), (first.public(), &first.id));
    assert_eq!(first.public().len(), 44);
    let other = std::path::Path::new(&dir.path).join("junk");
    std::fs::write(&other, b"not a key").unwrap();
    assert!(Key::load_or_create(&other).is_err());
    assert_eq!(std::fs::read(&other).unwrap(), b"not a key");
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn arguments() {
    let g = parse_args(&args(&["--listen", "0.0.0.0:18445", "--to=team.example.com:18444", "--key", "/x/entry.key", "--check"]))
        .unwrap();
    assert_eq!(
        (g.listen.as_deref(), g.to.as_deref(), g.key.as_deref(), g.check, g.pubkey, g.help),
        (Some("0.0.0.0:18445"), Some("team.example.com:18444"), Some("/x/entry.key"), true, false, false)
    );
    assert!(parse_args(&args(&["-h"])).unwrap().help && parse_args(&args(&["--pubkey"])).unwrap().pubkey);
    assert_eq!(parse_args(&args(&["--nope"])).unwrap_err(), "不认识的参数：'--nope'");
    assert_eq!(parse_args(&args(&["--to"])).unwrap_err(), "--to 后面要带一个值");
    assert_eq!(parse_args(&args(&["--check=1"])).unwrap_err(), "--check 不带值");
    for (name, _, _) in OPTS {
        assert!(help().contains(name), "{name}");
    }
    // 根公钥：整行、只有后面那一段都行，算出来的是 Team 的编号
    let root = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjI";
    let tid = team_of(root).unwrap();
    assert_eq!(tid.len(), 32);
    assert_eq!(team_of(root.split(' ').nth(1).unwrap()).as_deref(), Some(tid.as_str()));
    assert_eq!(team_of(&format!("{root} 备注")).as_deref(), Some(tid.as_str()));
    assert!(team_of("").is_none() && team_of("ssh-rsa AAAA").is_none());
}

/// 假的服务器（一个监听）和跑着的入口：入口监听的地址、叫它停下的把手
struct Rig {
    up: TcpListener,
    addr: SocketAddr,
    key: Arc<Key>,
    stop: Stop,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl Rig {
    fn new(tune: impl FnOnce(&mut Knobs)) -> Rig {
        let up = TcpListener::bind("127.0.0.1:0").unwrap();
        let to = ("127.0.0.1".to_string(), up.local_addr().unwrap().port());
        Rig::to(up, to, tune)
    }

    /// to：入口往哪里转（可以不是 up）
    fn to(up: TcpListener, to: (String, u16), tune: impl FnOnce(&mut Knobs)) -> Rig {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let key = Arc::new(Key::from_seed(7));
        // 平常不问服务器（问的那一条会混在转来的连接里）；要测它的用例自己调
        let mut knobs = Knobs { poll_ms: 5, ping_every: f64::NAN, dial_wait: Duration::from_secs(5), ..Knobs::DEFAULT };
        tune(&mut knobs);
        let stop: Stop = Arc::new(AtomicBool::new(false));
        let cfg = Cfg { to, key: Arc::clone(&key), team: TEAM.to_string(), knobs };
        let flag = Arc::clone(&stop);
        thread::spawn(move || run_until(l, cfg, flag).unwrap());
        Rig { up, addr, key, stop }
    }

    fn dial(&self) -> TcpStream {
        let s = TcpStream::connect(self.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.set_write_timeout(Some(Duration::from_secs(10))).unwrap();
        s
    }

    /// 假的服务器接一条：先读入口说的那一行、验它（设备的地址是 127.0.0.1），给出这条连接
    fn accept(&self) -> TcpStream {
        let (mut s, _) = self.up.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.set_write_timeout(Some(Duration::from_secs(10))).unwrap();
        let hello = parse(&text(&read_line(&mut s))).unwrap();
        assert_eq!((hello.kind, hello.ip.as_str()), (Kind::Pipe, "127.0.0.1"));
        assert!(hello.signed_by(TEAM, &key_bytes(&self.key.public()).unwrap()));
        assert!((hello.ts as f64 - time::time()).abs() < 60.0);
        s
    }
}

/// 设备连入口、入口连服务器：先是入口的那一行，然后两个方向原样转；一头说完了另一头还能接着说
#[test]
fn pipes_both_ways_behind_its_line() {
    let rig = Rig::new(|_| {});
    let mut c = rig.dial();
    c.write_all(b"hello from the device").unwrap();
    let mut s = rig.accept();
    assert_eq!(read_n(&mut s, 21), b"hello from the device");
    s.write_all(b"hello from the server").unwrap();
    assert_eq!(read_n(&mut c, 21), b"hello from the server");
    // 两个方向各 2 MB，对面读得慢：一个字节不差（攒着的超过上限就先不读发的那一头）
    let (up, down) = (pattern(2_000_000, 1), pattern(2_000_000, 2));
    let (mut cw, mut sw) = (c.try_clone().unwrap(), s.try_clone().unwrap());
    let (up2, down2) = (up.clone(), down.clone());
    let writers = [thread::spawn(move || cw.write_all(&up2).unwrap()), thread::spawn(move || sw.write_all(&down2).unwrap())];
    thread::sleep(Duration::from_millis(100));
    assert!(read_n(&mut s, up.len()) == up);
    assert!(read_n(&mut c, down.len()) == down);
    for w in writers {
        w.join().unwrap();
    }
    // 设备说完了（关掉写的那一半）：服务器读到头，还能接着给设备发；服务器也关了，设备读到头
    c.shutdown(Shutdown::Write).unwrap();
    assert!(closed(&mut s));
    s.write_all(b"the answer").unwrap();
    assert_eq!(read_n(&mut c, 10), b"the answer");
    drop(s);
    assert!(closed(&mut c));
}

/// 服务器先关（HTTP/1.0 的回复就是这样）：还没转给设备的先写完，设备再读到头
#[test]
fn the_server_closing_first_still_delivers() {
    let rig = Rig::new(|_| {});
    let mut c = rig.dial();
    c.write_all(b"GET").unwrap();
    let mut s = rig.accept();
    assert_eq!(read_n(&mut s, 3), b"GET");
    let reply = pattern(700_000, 9);
    s.write_all(&reply).unwrap();
    drop(s);
    assert!(read_n(&mut c, reply.len()) == reply);
    assert!(closed(&mut c));
}

/// 连不上服务器：告诉设备一声、关掉；同一个 IP 的连接太多、总数太多的直接关掉
#[test]
fn unreachable_upstream_and_caps() {
    // 一个没人听的端口
    let gone = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = ("127.0.0.1".to_string(), gone.local_addr().unwrap().port());
    drop(gone);
    let rig = Rig::to(TcpListener::bind("127.0.0.1:0").unwrap(), to, |_| {});
    let mut c = rig.dial();
    assert_eq!(read_line(&mut c), b"CCA-ENTRY/1 ERR upstream\n");
    assert!(closed(&mut c));

    let rig = Rig::new(|k| k.conn_ip = 2);
    let (a, mut b) = (rig.dial(), rig.dial());
    let (sa, _sb) = (rig.accept(), rig.accept());
    let mut over = rig.dial();
    assert!(closed(&mut over), "同一个 IP 的第三条");
    // 一条的两头都关了以后又进得来（设备关了、服务器读到头也关：真的服务器就是这样）
    drop(a);
    drop(sa);
    wait_for("腾出一条", || {
        let mut again = rig.dial();
        again.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        !closed(&mut again)
    });
    b.write_all(b"x").unwrap();
}

/// 两头都没有字节太久的断开；一头说完了以后等得更短
#[test]
fn idle_pairs_are_dropped() {
    let rig = Rig::new(|k| k.idle = 0.3);
    let mut c = rig.dial();
    let mut s = rig.accept();
    let begin = std::time::Instant::now();
    assert!(closed(&mut c) && closed(&mut s));
    assert!(begin.elapsed() >= Duration::from_millis(250), "{:?}", begin.elapsed());

    let rig = Rig::new(|k| k.linger = 0.3);
    let mut c = rig.dial();
    let mut s = rig.accept();
    c.shutdown(Shutdown::Write).unwrap();
    assert!(closed(&mut s));
    assert!(closed(&mut c), "服务器那头一直不关：过了时限这一对不要了");
}

/// 问一声：服务器回什么是什么结果；入口自己隔一会儿问一次
#[test]
fn ping_results() {
    let up = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = ("127.0.0.1".to_string(), up.local_addr().unwrap().port());
    let key = Key::from_seed(7);
    let public = key_bytes(&key.public()).unwrap();
    let answer = |reply: &'static [u8]| {
        let (to, key) = (to.clone(), Key::from_seed(7));
        let asking = thread::spawn(move || ping(&to, &key, TEAM, Duration::from_secs(5)));
        let (mut s, _) = up.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let hello = parse(&text(&read_line(&mut s))).unwrap();
        assert_eq!((hello.kind, hello.ip.as_str()), (Kind::Ping, "0.0.0.0"));
        assert!(hello.signed_by(TEAM, &public));
        s.write_all(reply).unwrap();
        drop(s);
        asking.join().unwrap()
    };
    assert_eq!(answer(b"CCA-ENTRY/1 OK\n"), Pinged::Ok);
    assert_eq!(answer(b"CCA-ENTRY/1 ERR unknown\n"), Pinged::Refused("unknown".into()));
    assert_eq!(answer(b"CCA-ENTRY/1 ERR clock\n"), Pinged::Refused("clock".into()));
    assert_eq!(answer(b"CCA-RELAY/1 ERR bad\n"), Pinged::Old, "认不得这一行的旧服务器");
    assert!(matches!(answer(b""), Pinged::Unreachable(_)), "不回话的（连到了别的端口上）");
    assert!(matches!(answer(b"HTTP/1.0 400 Bad Request\r\n"), Pinged::Unreachable(_)));
    assert!(matches!(answer(b"CCA-ENTRY/1 ERR Bad Words\n"), Pinged::Unreachable(_)));
    assert_eq!(
        [Pinged::Ok.word(), Pinged::Old.word(), Pinged::Refused("unknown".into()).word(), Pinged::Unreachable("x y".into()).word()],
        ["ok", "old", "unknown", "unreachable x y"]
    );
    // 没人听的端口
    let gone = TcpListener::bind("127.0.0.1:0").unwrap();
    let nowhere = ("127.0.0.1".to_string(), gone.local_addr().unwrap().port());
    drop(gone);
    assert!(matches!(ping(&nowhere, &key, TEAM, Duration::from_secs(5)), Pinged::Unreachable(_)));
    // 跑着的入口一起来就问一次
    let rig = Rig::new(|k| k.ping_every = 0.0);
    let (mut s, _) = rig.up.accept().unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    assert_eq!(parse(&text(&read_line(&mut s))).unwrap().kind, Kind::Ping);
    s.write_all(b"CCA-ENTRY/1 OK\n").unwrap();
}
