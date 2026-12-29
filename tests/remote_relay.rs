//! 远程会话经服务器中转（docs/dev/remote.md、server/README.md「远程会话的中转」）：配对、会话的列表、端到端加密的通道。
//!
//! 真的服务器进程（一个 Team 的同步服务器，127.0.0.1、随机端口，开着中转；用哪一份照 kit::server）、真的 ssh-keygen；每台设备一个
//! 临时 HOME，在 Team「测试组」里、有自己在 Team 里的密钥（kit::fleet 的 Device、Team），跑的是 cca 的辅助程序，会话在真的伪终端上
//! （kit::term 的 Term 和假客户端 cca-test fake-client）。设备和数据端口之间隔着一个转发器（kit::relay 的 Sniffer），经过的字节都
//! 记下来：服务器看得到的就是这些。另一头有时由 kit::spec（照文档独立实现的那一份）扮演：两份实现要能互相配对、握手、收发。不联网。
//!
//! 夹具（Base、转发器、服务器、入口、照文档说话的另一头）在 kit::relay 里，别的几份测试也用。
//!
//! 服务器的限额和记账（一台设备同时开着 4 个配对、最多和 16 台配对、手里 16 张没用掉的票据、8 个会话，
//! 一个会话 4 处接入，没用过的配对 180 天删掉）时间得由用例给，从外面测不了，不在这里：在服务器自己的单元测试里
//! （cli/src/server/remote/tests.rs 的 limits、idle_pairings_are_dropped_but_used_ones_stay）。

use kit::fleet::{self, Device, WAIT};
use kit::fsx::{self, wait_for};
use kit::harness::{Ctx, Module};
use kit::json::{self, Style, Value};
use kit::py::splitlines;
use kit::relay::{self, connect, ctl, dial, frame, read_all, read_ctl, read_exact, read_line, recv, sendall};
use kit::relay::{cols, has, matches, named_like, names, only, parsed, rows_of, secs, walk};
use kit::relay::{Base, Entry, Popen, Reader, RelayOpts, RelayServer, SpecPeer};
use kit::relay::{
    DETACH, EXIT, F_ANNOUNCE, F_BYE, F_JOIN, F_PING, F_PONG, HELLO, IMAGE, INPUT, OUTPUT, PAST, PASTED, RENAME, RENAMED, RESIZE,
    REVIEWED, REVIEW_SET, TOPIC,
};
use kit::term::{self, Term};
use kit::{case, crypto, list, obj, spec};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const MODULE: Module = Module {
    name: "remote_relay",
    src: include_str!("remote_relay.rs"),
    default: true,
    tests: &[
        case!(pairing),
        case!(sessions_tickets_and_the_pipe),
        case!(one_bad_connection_does_not_stop_the_relay),
        case!(revoked_device_and_dropped_pairing),
        case!(pairings_survive_a_restart),
        case!(relay_is_off_unless_asked),
        case!(pair_list_attach),
        case!(cca_hooks_reach_the_other_machine),
        case!(codex_notes_reach_the_other_machine),
        case!(agy_topics_reach_the_other_machine),
        case!(nested_runs_are_not_the_outer_session),
        case!(codex_waits_are_told_when_codex_stops),
        case!(what_the_other_side_may_do),
        case!(the_other_implementation_and_what_the_host_enforces),
        case!(renames_and_images_from_the_other_machine),
        case!(ends_from_the_other_machine),
        case!(swarm_turns_reach_the_other_machine),
        case!(a_phone_takes_the_size_when_it_attaches),
        case!(terminal_answers_are_not_typing),
        case!(lan_direct),
        case!(the_link_process_is_killed),
        case!(the_server_restarts_and_the_session_ends_meanwhile),
        case!(local_sessions_never_touch_the_network),
        case!(a_computer_behind_an_entry),
        case!(the_entry_line_by_the_spec),
        case!(pairing_errors),
        case!(terminal),
        case!(in_the_app),
    ],
};

// ---- 几份用例共用的小东西 ----

/// 服务器回的出错：(状态码, {"error": 代码})
fn err(status: u16, code: &str) -> (u16, Value) {
    (status, obj! { "error" => code })
}

/// `json.dumps(v).encode()`
fn dumps(v: &Value) -> Vec<u8> {
    json::dumps(v, &Style::default()).into_bytes()
}

/// `base64.b64decode(v)`（票据的密钥）
fn b64(v: &Value) -> Vec<u8> {
    crypto::b64_decode(v.str()).unwrap_or_else(|e| panic!("不是 base64（{e}）：{v}"))
}

/// dev 经配对 pid 看到的：relay_list 回的整个 JSON
fn listed(fx: &Base, dev: &Device, pid: &str) -> Value {
    fx.good(dev, "relay_list", &obj! { "pids" => list![pid] })
}

/// relay_list 没有什么可给时回的
fn nothing_listed() -> Value {
    obj! { "v" => 1, "ok" => true, "peers" => obj! {}, "sessions" => obj! {} }
}

/// 没有一行（`== []`）
fn no_rows() -> Vec<String> {
    Vec::new()
}

/// 没有一项（`== []`）
fn no_values() -> Vec<Value> {
    Vec::new()
}

/// 目录里（不往下走）各个 .json 文件的内容接在一起（`''.join(p.read_text() for p in d.glob('*.json'))`）
fn json_files(dir: &Path) -> String {
    let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect(),
        Err(_) => Vec::new(),
    };
    files.sort();
    files.iter().map(fsx::read_text).collect()
}

/// 等终端的输出里出现 needle（照字面找），最多等 limit：等到了没有。到时限、终端那头关了还没有是 false
/// （`Term::expect` 没等到是 panic；这里是“试一次，不行过会儿再试”）
fn shows(t: &mut Term, needle: &str, limit: Duration) -> bool {
    let end = Instant::now() + limit;
    loop {
        if has(t.out(), needle) {
            return true;
        }
        if Instant::now() > end || !t.pump(Duration::from_millis(50)) {
            return has(t.out(), needle);
        }
    }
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
    let mut ps = kit::proc::Cmd::new("/bin/ps");
    ps.args(["-o", "ppid=", "-p", &pid.to_string()]).timeout(secs(30));
    ps.output().map(|out| out.out().trim().parse().unwrap_or(0)).unwrap_or(0)
}

/// `os.kill(pid, 9)`
fn kill9(pid: i32) {
    // SAFETY: kill 只是发信号；pid 是这条用例刚问到的那个转接进程
    let rc = unsafe { libc::kill(pid, libc::SIGKILL) };
    assert!(rc == 0, "kill -9 {pid}：{}", std::io::Error::last_os_error());
}

/// 路径照字面放进 pgrep 的正则里：只转义 ERE 里有别的意思的那几个字符（regex::escape 连 - # & ~ 也转义，
/// 那是它自己的写法，别的 pgrep 不一定认）
fn ere(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if r".[]()*+?{}|^$\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// 事件里 ev 是 kind 的那些，各取 key 这一项（`[e[key] for e in es if e['ev'] == kind]`）
fn field_of(es: &[Value], kind: &str, key: &str) -> Vec<String> {
    es.iter().filter(|e| e["ev"].str() == kind).map(|e| e[key].str().to_string()).collect()
}

// ---- 服务器这一头：两边都照文档自己说话（不经 cca） ----

/// 这一组用例的准备：三台设备 box、laptop、other，都登记在服务器上。返回 (夹具, box, laptop, other)
fn server_fx(t: &mut Ctx) -> (Base, Device, Device, Device) {
    let fx = Base::new(t);
    let (a, b, c) = (fx.device("box"), fx.device("laptop"), fx.device("other"));
    fx.machines(&[&a, &b, &c]);
    (fx, a, b, c)
}

/// 配对到两边都放了密文为止。返回 (这次配对的编号, 该报的配对编号)
fn pair_until_commit(fx: &Base, a: &Device, b: &Device) -> (String, String) {
    let (kc, keys, rid) = spec::pair_keys(&crypto::random(10));
    let (na, nb) = (crypto::random(32), crypto::random(32));
    fx.good(a, "pair_open", &obj! { "rid" => rid.as_str() });
    fx.good(a, "pair_put", &obj! { "rid" => rid.as_str(), "m" => spec::pair_msg(&keys, &rid, "a", a.fp(), &na, &a.name) });
    fx.good(b, "pair_put", &obj! { "rid" => rid.as_str(), "m" => spec::pair_msg(&keys, &rid, "b", b.fp(), &nb, &b.name) });
    let pid = spec::pair_secret(&kc, &na, &nb, a.fp(), b.fp()).1;
    (rid, pid)
}

/// dev 的会话 sid 连上控制连接（给 pids 这几个配对看）。返回 (连接, 票据的密钥)
fn host_conn(fx: &Base, dev: &Device, sid: &str, pids: &[&str]) -> (TcpStream, Vec<u8>) {
    let t = fx.good(dev, "relay_host", &obj! { "sid" => sid, "pids" => pids.to_vec() });
    let key = b64(&t["tkey"]);
    let (mut s, ok) = dial(fx.srv.data_port(), "host", t["tid"].str(), &key);
    assert_eq!(read_line(&mut s), ok);
    (s, key)
}

fn pairing(t: &mut Ctx) {
    let (fx, a, b, c) = server_fx(t);
    let (fx, a, b, c) = (&fx, &a, &b, &c);
    let (kc, keys, rid) = spec::pair_keys(&crypto::random(10));
    let rid = rid.as_str();
    let (na, nb) = (crypto::random(32), crypto::random(32));
    let (ma, mb) = (spec::pair_msg(&keys, rid, "a", a.fp(), &na, "box"), spec::pair_msg(&keys, rid, "b", b.fp(), &nb, "laptop"));
    // 没开的编号：不认；编号的样子不对：拒
    assert_eq!(fx.call(b, "pair_put", &obj! { "rid" => rid, "m" => &mb }), err(404, "no_pairing"));
    assert_eq!(fx.call(a, "pair_open", &obj! { "rid" => "xyz" }).0, 400);
    fx.good(a, "pair_open", &obj! { "rid" => rid });
    assert_eq!(fx.call(c, "pair_open", &obj! { "rid" => rid }), err(409, "taken"), "同一个编号不能再开一次");
    assert_eq!(
        fx.good(a, "pair_get", &obj! { "rid" => rid }),
        obj! { "v" => 1, "ok" => true, "m" => Value::Null, "fp" => Value::Null, "name" => Value::Null, "done" => false }
    );
    fx.good(a, "pair_put", &obj! { "rid" => rid, "m" => &ma });
    assert_eq!(fx.call(a, "pair_put", &obj! { "rid" => rid, "m" => &ma }).0, 400, "一边只能放一次");
    assert_eq!(fx.call(a, "pair_put", &obj! { "rid" => rid, "m" => obj! { "n" => "x" } }).0, 400);
    // 还没人输入配对码：不知道配对码的设备拿不到显示方放的那一份（它不是这次配对的哪一边）
    assert_eq!(fx.call(c, "pair_get", &obj! { "rid" => rid }), err(409, "taken"));
    assert_eq!(fx.call(a, "pair_commit", &obj! { "rid" => rid, "pid" => "0".repeat(32) }).0, 400, "对方还没来");
    fx.good(b, "pair_put", &obj! { "rid" => rid, "m" => &mb });
    assert_eq!(fx.call(c, "pair_put", &obj! { "rid" => rid, "m" => &mb }), err(409, "taken"), "第三台进不来");
    assert_eq!(fx.good(b, "pair_get", &obj! { "rid" => rid })["m"], ma);
    // 等对方：b 还没报，a 等 1 秒等不到；b 报了以后 a 等的那一次马上回来
    let (p, pid) = spec::pair_secret(&kc, &na, &nb, a.fp(), b.fp());
    let pid = pid.as_str();
    let commit = obj! { "rid" => rid, "pid" => pid };
    assert_eq!(fx.good(a, "pair_commit", &commit)["done"], Value::Bool(false));
    let t0 = Instant::now();
    assert_eq!(fx.good(a, "pair_get", &obj! { "rid" => rid, "wait" => 1, "until" => "done" })["done"], Value::Bool(false));
    assert!(t0.elapsed() > Duration::from_millis(900), "{:?}", t0.elapsed());
    std::thread::scope(|scope| {
        let waiter = scope.spawn(|| fx.good(a, "pair_get", &obj! { "rid" => rid, "wait" => 10, "until" => "done" }));
        std::thread::sleep(Duration::from_millis(300)); // 让它先等上
        let t0 = Instant::now();
        assert_eq!(fx.good(b, "pair_commit", &commit)["done"], Value::Bool(true));
        let end = Instant::now() + Duration::from_secs(8);
        while !waiter.is_finished() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(waiter.is_finished(), "a 等的那一次过了 8 秒还没回来");
        let got = waiter.join().expect("a 等的那一次没成");
        assert_eq!(got.get("done"), Some(&Value::Bool(true)));
        assert!(t0.elapsed() < Duration::from_secs(5), "不用等满 10 秒");
    });
    let e = fx.edges();
    assert_eq!((names(&e), e[pid]["a"].str(), e[pid]["b"].str()), (vec![pid.to_string()], a.fp(), b.fp()));
    let files = fsx::read_text(fx.d.join("remote.json")) + &fsx::read_text(fx.d.join("state.json"));
    assert!(!files.contains(&crypto::hex(&p)), "密钥不该在服务器的文件里");

    // 两边报的编号不一样：不记，这次配对作废
    let (p2, pid2) = pair_until_commit(fx, a, c);
    fx.good(a, "pair_commit", &obj! { "rid" => p2.as_str(), "pid" => pid2.as_str() });
    assert_eq!(fx.call(c, "pair_commit", &obj! { "rid" => p2.as_str(), "pid" => "f".repeat(32) }), err(409, "mismatch"));
    assert_eq!(fx.call(a, "pair_get", &obj! { "rid" => p2.as_str() }), err(404, "no_pairing"));
    assert_eq!(names(&fx.edges()), [pid]);

    // 显示配对码的那一边中途不做了：这次配对作废，对方马上知道；不是这次配对的设备关不掉它
    let (rid4, _) = pair_until_commit(fx, a, c);
    assert_eq!(fx.call(b, "pair_close", &obj! { "rid" => rid4.as_str() }), err(409, "taken"));
    fx.good(a, "pair_close", &obj! { "rid" => rid4.as_str() });
    assert_eq!(fx.call(c, "pair_get", &obj! { "rid" => rid4.as_str(), "wait" => 5, "until" => "done" }), err(404, "no_pairing"));
    assert_eq!(names(&fx.edges()), [pid], "已经记下的配对不受影响");

    // 同两台设备再配一次：换掉以前的
    let (_, pid3) = fx.spec_pair(b, a);
    assert_eq!(names(&fx.edges()), [pid3.as_str()]);
    // 不是这个配对的设备取消不了；是的那两台谁取消都行
    fx.good(c, "pair_drop", &obj! { "pid" => pid3.as_str() });
    assert_eq!(names(&fx.edges()), [pid3.as_str()]);
    fx.good(a, "pair_drop", &obj! { "pid" => pid3.as_str() });
    assert_eq!(fx.edges(), obj! {});
}

fn sessions_tickets_and_the_pipe(t: &mut Ctx) {
    let (fx, a, b, c) = server_fx(t);
    let (fx, a, b, c) = (&fx, &a, &b, &c);
    let rport = fx.srv.data_port();
    let (p, pid) = fx.spec_pair(a, b);
    let pid = pid.as_str();
    let sid = crypto::token_hex(16);
    let sid = sid.as_str();
    let attach = obj! { "sid" => sid, "pid" => pid };
    // 不是这个配对的设备开不了这个配对的会话；没有会话时接不了
    assert_eq!(fx.call(c, "relay_host", &obj! { "sid" => sid, "pids" => list![pid] }), err(404, "no_pairing"));
    assert_eq!(fx.call(b, "relay_attach", &attach), err(404, "no_session"));
    let t = fx.good(a, "relay_host", &obj! { "sid" => sid, "pids" => list![pid] });
    assert_eq!((t["port"].i64(), t["ttl"].i64()), (i64::from(fx.sniff.port), 30), "告诉客户端的是 --relay-port 给的端口");
    let key = b64(&t["tkey"]);
    // 开场白：认证码不对、乱说的都进不来；票据只能用一次
    let wrong_mac = spec::relay_line("host", t["tid"].str(), &[b'x'; 32]).0;
    for line in [wrong_mac.as_slice(), b"GET / HTTP/1.0\r\n\r\n", b"CCA-RELAY/1 host zz 00 00\n"] {
        let mut s = connect(rport, Duration::from_secs(10));
        sendall(&mut s, line);
        let said = read_line(&mut s);
        assert!(
            [&b"CCA-RELAY/1 ERR ticket\n"[..], b"CCA-RELAY/1 ERR bad\n"].contains(&said.as_slice()),
            "{:?}",
            String::from_utf8_lossy(&said)
        );
        assert_eq!(recv(&mut s, 1), b"");
    }
    let (mut host, ok) = dial(rport, "host", t["tid"].str(), &key);
    assert_eq!(read_line(&mut host), ok, "服务器也证明它认得这张票据");
    let (mut again, _) = dial(rport, "host", t["tid"].str(), &key);
    assert_eq!(read_line(&mut again), b"CCA-RELAY/1 ERR ticket\n");
    drop(again);

    let said = obj! {
        "v" => 1, "machine" => "box", "tool" => "claude", "name" => "工作", "cwd" => "~/项目", "since" => 1, "access" => "control",
    };
    let blob = spec::dir_seal(&p, pid, sid, &said);
    sendall(&mut host, &[ctl(F_ANNOUNCE, &dumps(&obj! { pid => &blob })), ctl(F_PING, b"hi")].concat());
    assert_eq!(read_ctl(&mut host), (Some(F_PONG), b"hi".to_vec()));
    let j = fx.good(b, "relay_list", &obj! { "pids" => list![pid, "ab".repeat(16)] });
    assert_eq!(j["peers"], obj! { pid => obj! { "fp" => a.fp(), "name" => "box" } });
    let row = only(&j["sessions"][pid]);
    assert_eq!((row["sid"].str(), &row["blob"], row["viewers"].i64(), row["online"].bool()), (sid, &blob, 0, true));
    assert_eq!(spec::dir_open(&p, pid, sid, &row["blob"]).expect("说明解得开")["cwd"].str(), "~/项目");
    assert!(!json::dumps(&j, &Style::default().unicode()).contains("项目"), "说明是密文");
    assert_eq!(listed(fx, a, pid)["sessions"], obj! { pid => list![] }, "自己的会话不列给自己");
    assert_eq!(listed(fx, c, pid), nothing_listed());
    assert_eq!(fx.call(c, "relay_attach", &attach), err(404, "no_session"));
    assert_eq!(fx.call(a, "relay_attach", &attach), err(404, "no_session"), "宿主自己不经中转接自己");

    // 接入：服务器在控制连接上说 JOIN，宿主拿令牌另连一条，两条对接
    let tv = fx.good(b, "relay_attach", &attach);
    let (mut view, vok) = dial(rport, "view", tv["tid"].str(), &b64(&tv["tkey"]));
    let (kind, payload) = read_ctl(&mut host);
    assert_eq!(kind, Some(F_JOIN));
    let j = json::parse_bytes(&payload).unwrap_or_else(|e| panic!("JOIN 带的不是 JSON：{e}"));
    assert_eq!(j["pid"].str(), pid);
    let (mut bad, _) = dial(rport, "join", j["token"].str(), &[b'y'; 32]);
    assert_eq!(read_line(&mut bad), b"CCA-RELAY/1 ERR ticket\n", "令牌要配控制连接那张票据的密钥");
    drop(bad);
    let (mut join, jok) = dial(rport, "join", j["token"].str(), &key);
    assert_eq!((read_line(&mut join), read_line(&mut view)), (jok, vok));
    assert_eq!(listed(fx, b, pid)["sessions"][pid][0]["viewers"].i64(), 1);
    sendall(&mut view, b"from the viewer");
    assert_eq!(read_exact(&mut join, 15), b"from the viewer");
    // 大块的、一头读得慢：一个字节不丢；宿主说完就关，最后那几个字节也到
    let big = crypto::random(3 * 1024 * 1024);
    let all = [big.as_slice(), b"<the end>"].concat();
    let got = std::thread::scope(|scope| {
        let all = &all;
        let sender = scope.spawn(move || {
            let mut join = join; // 这条线带走它：说完就关
            sendall(&mut join, all);
        });
        std::thread::sleep(Duration::from_millis(500)); // 读的这一头慢半拍
        let got = read_all(&mut view);
        let _ = sender.join();
        got
    });
    assert_eq!((got.len(), &got[..64], &got[got.len() - 9..]), (big.len() + 9, &big[..64], &b"<the end>"[..]));
    assert!(got[..got.len() - 9] == big[..], "中间的字节不对");
    drop(view);
    wait_for("这一处接入算结束", WAIT, || listed(fx, b, pid)["sessions"][pid][0]["viewers"].i64() == 0);

    // 宿主那头不来接：接入方等到服务器说连不上
    let tv = fx.good(b, "relay_attach", &attach);
    let (mut view, _) = dial(rport, "view", tv["tid"].str(), &b64(&tv["tkey"]));
    assert_eq!(read_ctl(&mut host).0, Some(F_JOIN));
    let t0 = Instant::now();
    assert_eq!(read_line(&mut view), b"CCA-RELAY/1 ERR nohost\n");
    assert!(t0.elapsed() < Duration::from_secs(19), "{:?}", t0.elapsed());
    drop(view);

    // 会话结束（BYE）：不再列出来、接不了
    sendall(&mut host, &ctl(F_BYE, b""));
    assert_eq!(recv(&mut host, 1), b"");
    assert_eq!(listed(fx, b, pid)["sessions"], obj! { pid => list![] });
    assert_eq!(fx.call(b, "relay_attach", &attach), err(404, "no_session"));
}

fn one_bad_connection_does_not_stop_the_relay(t: &mut Ctx) {
    let (mut fx, a, b, _c) = server_fx(t);
    let (a, b) = (&a, &b);
    let rport = fx.srv.data_port();
    let (p, pid) = fx.spec_pair(a, b);
    let pid = pid.as_str();
    let sid = crypto::token_hex(16);
    let sid = sid.as_str();
    let blob = spec::dir_seal(&p, pid, sid, &obj! { "v" => 1 });
    // 嵌套几万层的 JSON（解析时是 RecursionError）、不是 JSON、密文的样子不对：只断开这一条
    for bad in [vec![b'['; 30000], vec![0xff, 0xfe], dumps(&obj! { pid => obj! { "n" => "x" } }), b"[]".to_vec()] {
        let (mut host, _key) = host_conn(&fx, a, sid, &[pid]);
        sendall(&mut host, &ctl(F_ANNOUNCE, &bad));
        assert_eq!(recv(&mut host, 1), b"", "{:?}", String::from_utf8_lossy(&bad[..bad.len().min(20)]));
    }
    // 只发 PING、不收 PONG：服务器不替它攒着，攒到上限就断开。要先把内核的缓冲区填满，服务器那头才攒得起来——回环上
    // macOS 只有几百 KB，Linux 能到十几兆（一次 7.5 MB 的 PONG 它全收得下，服务器那头一点没攒）：一直发到它断开为止
    let (mut host, _key) = host_conn(&fx, a, sid, &[pid]);
    for limit in [host.set_read_timeout(Some(Duration::from_secs(20))), host.set_write_timeout(Some(Duration::from_secs(20)))] {
        limit.unwrap_or_else(|e| panic!("设不了连接的时限：{e}"));
    }
    let pings = ctl(F_PING, b"").repeat(1_500_000);
    for _ in 0..40 {
        if host.write_all(&pings).is_err() {
            break;
        }
    }
    let mut buf = vec![0u8; 65536];
    let closed = loop {
        match host.read(&mut buf) {
            Ok(0) => break true,
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::ConnectionReset => break true,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => break false,
        }
    };
    assert!(closed, "只发不收的控制连接没有被断开");
    // 中转还在：会话照样开得了、列得出、接得上
    let (mut host, _key) = host_conn(&fx, a, sid, &[pid]);
    sendall(&mut host, &[ctl(F_ANNOUNCE, &dumps(&obj! { pid => &blob })), ctl(F_PING, b"ok")].concat());
    assert_eq!(read_ctl(&mut host), (Some(F_PONG), b"ok".to_vec()));
    assert_eq!(listed(&fx, b, pid)["sessions"][pid][0]["online"], Value::Bool(true));
    assert_eq!(fx.srv.proc.poll(), None);

    // 控制连接断了（宿主那头网络断了一下）：会话留着、标成连不上，这时接入马上被告知；重连以后原来的说明还在
    drop(host);
    wait_for("会话标成连不上", WAIT, || listed(&fx, b, pid)["sessions"][pid][0]["online"] == Value::Bool(false));
    let tv = fx.good(b, "relay_attach", &obj! { "sid" => sid, "pid" => pid });
    let (mut view, _) = dial(rport, "view", tv["tid"].str(), &b64(&tv["tkey"]));
    assert_eq!(read_line(&mut view), b"CCA-RELAY/1 ERR nohost\n");
    let (_host, _key) = host_conn(&fx, a, sid, &[pid]);
    let j = listed(&fx, b, pid);
    let row = only(&j["sessions"][pid]);
    assert_eq!((row["online"].bool(), &row["blob"]), (true, &blob));
}

fn revoked_device_and_dropped_pairing(t: &mut Ctx) {
    let (fx, a, b, c) = server_fx(t);
    let (fx, a, b, c) = (&fx, &a, &b, &c);
    let rport = fx.srv.data_port();
    let (p, pid) = fx.spec_pair(a, b);
    let (p2, pid2) = fx.spec_pair(a, c);
    let (pid, pid2) = (pid.as_str(), pid2.as_str());
    let sid = crypto::token_hex(16);
    let sid = sid.as_str();
    let (mut host, key) = host_conn(fx, a, sid, &[pid, pid2]);
    let one = obj! { "v" => 1 };
    let blobs = obj! { pid => spec::dir_seal(&p, pid, sid, &one), pid2 => spec::dir_seal(&p2, pid2, sid, &one) };
    sendall(&mut host, &ctl(F_ANNOUNCE, &dumps(&blobs)));
    wait_for("两个配对都看得到", WAIT, || {
        [(b, pid), (c, pid2)].iter().all(|(d, q)| !listed(fx, d, q)["sessions"][*q].list().is_empty())
    });
    // 两台都接着
    let mut attach = |dev: &Device, q: &str| {
        let tv = fx.good(dev, "relay_attach", &obj! { "sid" => sid, "pid" => q });
        let (mut view, vok) = dial(rport, "view", tv["tid"].str(), &b64(&tv["tkey"]));
        let said = json::parse_bytes(&read_ctl(&mut host).1).unwrap_or_else(|e| panic!("JOIN 带的不是 JSON：{e}"));
        let (mut join, jok) = dial(rport, "join", said["token"].str(), &key);
        assert_eq!((read_line(&mut join), read_line(&mut view)), (jok, vok));
        (view, join)
    };
    let (mut view_b, mut join_b) = attach(b, pid);
    let (mut view_c, mut join_c) = attach(c, pid2);
    // 取消一个配对：那台设备马上看不到、接不了，正接着的那一处两头都被断开；另一台照旧
    fx.good(c, "pair_drop", &obj! { "pid" => pid2 });
    assert_eq!([recv(&mut view_c, 1), recv(&mut join_c, 1)], [b"".to_vec(), b"".to_vec()]);
    sendall(&mut view_b, b"still piped");
    assert_eq!(read_exact(&mut join_b, 11), b"still piped");
    assert_eq!(listed(fx, c, pid2), nothing_listed());
    assert_eq!(fx.call(c, "relay_attach", &obj! { "sid" => sid, "pid" => pid2 }), err(404, "no_session"));
    assert_eq!(listed(fx, b, pid)["sessions"][pid].list().len(), 1);
    // 管理员把一台设备移出了 Team：它的配对、会话都没了（重启服务器以后也一样：配对记在文件里）
    fx.machines(&[b, c]);
    assert_eq!(fx.edges(), obj! {});
    assert_eq!(fx.call(a, "relay_list", &obj! { "pids" => list![pid] }).0, 403);
    assert_eq!(listed(fx, b, pid), nothing_listed());
    assert_eq!([recv(&mut view_b, 1), recv(&mut join_b, 1)], [b"".to_vec(), b"".to_vec()], "被移除的设备正接着的也断开");
    assert_eq!(recv(&mut host, 1), b"", "它的控制连接也断开");
}

fn pairings_survive_a_restart(t: &mut Ctx) {
    let (mut fx, a, b, _c) = server_fx(t);
    let (_p, pid) = fx.spec_pair(&a, &b);
    fx.srv.stop();
    fx.srv = RelayServer::start(&fx.d, &RelayOpts::new().sniff(&fx.sniff));
    assert_eq!(listed(&fx, &b, &pid)["peers"], obj! { pid.as_str() => obj! { "fp" => a.fp(), "name" => "box" } });
    assert_eq!(fsx::mode(fx.d.join("remote.json")) & 0o777, 0o600);
}

// ---- 没开中转的服务器（和旧版一样）：那几个接口不认 ----

fn relay_is_off_unless_asked(t: &mut Ctx) {
    let fx = Base::with(t, false, |_| Vec::new());
    let a = fx.device("box");
    fx.machines(&[&a]);
    for op in ["pair_open", "relay_list", "relay_host"] {
        assert_eq!(fx.call(&a, op, &obj! { "rid" => "0".repeat(32), "pids" => list![] }), err(404, "not_found"));
    }
    assert!(!fx.d.join("remote.json").exists());
    let r = a.run(&["remote-pair-show"]);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "服务器不支持时不给配对码");
    assert!(r.err.contains("「测试组」的服务器还没开远程会话的中转（管理员要重新部署、把中转打开：cca team deploy）"), "{}", r.err);
    // 不在哪个 Team 里的机器：没有中转的服务器，什么都不发、说不行；会话照常能在这台机器上用
    let lone = Device::new(&fx.d.join("lone"), "lone", &obj! { Device::KEY => "US-A" });
    for (argv, stdin) in [(["remote-pair-show"], ""), (["remote-pair-join"], "0000-0000-0000-0000\n")] {
        let r = lone.run_with(&argv, stdin, &[]);
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{argv:?}");
        assert!(!r.err.trim().is_empty(), "{argv:?}");
    }
    assert_eq!(lone.sent(None), no_values());
}

// ---- 两台设备上都是真的 cca（辅助程序）：box 上跑会话，laptop 接入 ----

/// 每台设备上一次问服务器“别的机器上有哪些会话”是什么时候（原来记在用例的 asked 里）
#[derive(Default)]
struct Asked(RefCell<BTreeMap<String, Instant>>);

impl Asked {
    /// dev 看到的别的机器上的会话：一行一个。服务器给每台设备的请求限了流（每 2 秒一个、攒得下 30 个）：
    /// 等某个状态时一圈圈地问，两次之间隔开一秒，别把配额问光（之后那台设备的请求会被拒）
    fn far(&self, dev: &Device) -> Vec<String> {
        let last = self.0.borrow().get(&dev.name).copied();
        if let Some(gap) = last.and_then(|at| Duration::from_secs(1).checked_sub(at.elapsed())) {
            std::thread::sleep(gap);
        }
        self.0.borrow_mut().insert(dev.name.clone(), Instant::now());
        let r = dev.run(&["remote-list", "--far"]);
        assert_eq!(r.code, 0, "{}", r.err);
        splitlines(&r.out).into_iter().map(str::to_string).collect()
    }

    /// 同 `far`，要的是给界面 App 的那一份（`remote-list --far --json`）
    fn far_doc(&self, dev: &Device) -> Value {
        let last = self.0.borrow().get(&dev.name).copied();
        if let Some(gap) = last.and_then(|at| Duration::from_secs(1).checked_sub(at.elapsed())) {
            std::thread::sleep(gap);
        }
        self.0.borrow_mut().insert(dev.name.clone(), Instant::now());
        parsed(&dev.ok(&["remote-list", "--far", "--json"]))
    }

    /// 一圈圈地问，到列出了会话为止（最多 30 秒）：那几行
    fn listed(&self, dev: &Device, what: &str) -> Vec<String> {
        wait_for(what, secs(30), || Some(self.far(dev)).filter(|rows| !rows.is_empty()))
    }
}

/// 这一组用例的准备：box、laptop 两台，都登记在服务器上。返回 (夹具, box, laptop, 问服务器的节奏)
fn client_fx(t: &mut Ctx) -> (Base, Device, Device, Asked) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("laptop"));
    fx.machines(&[&a, &b]);
    (fx, a, b, Asked::default())
}

/// dev 上起一个在宿主里运行的会话（alice 的账号）
fn session(dev: &Device) -> Term {
    relay::session(dev, Device::KEY, "alice", &[])
}

/// shower 显示配对码，joiner 输入。返回 (配对码, 配对编号)
fn pair(shower: &Device, joiner: &Device) -> (String, String) {
    let mut p = Popen::spawn(&mut relay::helper_cmd(shower, &["remote-pair-show"]));
    let line = p.out_line(); // 配对码马上写出来（调用方拿去显示），配好以后才是对方的名字
    assert!(matches(r"^code [0-9A-Z]{4}(-[0-9A-Z]{4}){3}$", &line), "{line:?}");
    let code = line.split_whitespace().nth(1).expect("配对码").to_string();
    let r = joiner.run_with(&["remote-pair-join"], &format!("{}\n", code.to_lowercase().replace('-', " ")), &[]);
    assert_eq!((r.code, r.out, r.err), (0, format!("{}\n", shower.name), String::new()));
    let (rc, out, said) = p.communicate(secs(60));
    assert_eq!((rc, out, said), (0, format!("peer {}\n", joiner.name), String::new()));
    let pids = names(&relay::peers(joiner));
    assert_eq!(pids.len(), 1, "{pids:?}");
    (code, pids[0].clone())
}

fn pair_list_attach(t: &mut Ctx) {
    let (fx, a, b, asked) = client_fx(t);
    assert_eq!(asked.far(&b), no_rows(), "没配对过：不问服务器");
    assert_eq!(b.sent(None), no_values());
    let mut h = session(&a); // 配对之前就开着的会话，配对以后也接得上
    let (code, pid) = pair(&a, &b);
    let pid = pid.as_str();

    // 两边各存了同一把密钥（密钥文件，600），配对表里是对方的指纹和名字；默认只有显示配对码的那台让对方接入
    let (pa, pb) = (relay::peers(&a), relay::peers(&b));
    assert_eq!(names(&pa), [pid]);
    assert_eq!(cols(&pa[pid], &["fp", "name", "incoming", "shown"]), list![b.fp(), "laptop", "control", true]);
    assert_eq!(cols(&pb[pid], &["fp", "name", "incoming", "shown"]), list![a.fp(), "box", "none", false]);
    let key = relay::secret(&a, pid).expect("box 存着这个配对的密钥");
    assert!(matches("^[0-9a-f]{64}$", &key), "{key}");
    assert_eq!(relay::secret(&b, pid), Some(key.clone()));
    for dev in [&a, &b] {
        assert_eq!(fsx::mode(dev.cca.join("secrets").join(format!("cca-remote-{pid}"))) & 0o777, 0o600);
        assert_eq!(fsx::mode(dev.cca.join("remote").join("peers.json")) & 0o777, 0o600);
        assert!(!fsx::read_text(dev.cca.join("remote").join("peers.json")).contains(&key));
    }
    // 配对码、密钥都没有发给服务器（请求里只有从配对码派生的编号和密文）
    let raw = json_files(&a.home.join("sent")) + &json_files(&b.home.join("sent"));
    assert!(raw.contains("pair_commit"));
    let (kc, _, rid) = spec::pair_keys(&spec::code_bytes(&code).expect("配对码"));
    for secret in [code.clone(), code.replace('-', ""), key.clone(), crypto::hex(&kc)] {
        assert!(!raw.contains(&secret), "{secret}");
    }
    assert_eq!(rid, a.sent(Some("pair_open"))[0]["rid"].str());
    assert_eq!(names(&fx.edges()), [pid]);
    let rows = a.run(&["remote-peers", "--check"]).out;
    let want = format!(r"^{}  laptop  对方可以看和操作这台机器的会话  \d{{4}}-\d\d-\d\d 配对  经「测试组」的服务器\n$", &pid[..8]);
    assert!(matches(&want, &rows), "配对记在哪个 Team 的服务器上也写出来：{rows:?}");
    let rows = b.run(&["remote-peers"]).out;
    assert!(matches(&format!("^{}  box  对方不能接入这台机器  ", &pid[..8]), &rows), "{rows:?}");

    // laptop 看得到 box 上的会话（box 看不到 laptop 的：没有，也不让）
    let row = asked.listed(&b, "laptop 列出 box 上的会话").remove(0);
    assert!(matches(r"^[0-9a-f]{8}  claude  alice  ~/work  \d\d-\d\d \d\d:\d\d 开始  在「box」上  「测试组」$", &row), "{row:?}");
    let sid = &row[..8];
    assert_eq!(asked.far(&a), no_rows());
    assert_eq!(b.run(&["remote-list", "--local"]).out, "");
    assert_eq!(b.run(&["remote-list"]).out, format!("{row}\n"));
    // 给界面 App 的那一份（PROTOCOL 9.1）：laptop 上是 box 的会话和“对方接不进来”，box 上是自己的会话和“对方能操作”
    let doc = parsed(&b.ok(&["remote-list", "--json"]));
    let hubs = list![obj! { "team" => fx.team.id.as_str(), "name" => "「测试组」的服务器" }];
    assert_eq!(
        cols(&doc, &["version", "kind", "enabled", "relay", "errors"]),
        list![1, "remote", false, obj! { "available" => true, "message" => Value::Null, "hubs" => hubs }, list![]]
    );
    let s = only(&doc["sessions"]);
    let shown = ["short", "where", "peer", "machine", "tool", "name", "cwd", "state", "access", "local_terminal"];
    assert_eq!(
        (cols(s, &shown), &s["id"].str()[..8], s["id"].str().len()),
        (list![sid, "peer", pid, "box", "claude", "alice", "~/work", "ok", "control", Value::Null], sid, 32)
    );
    assert!((s["since_epoch"].f64() - fleet::now()).abs() < 600.0, "{s}");
    assert_eq!(
        rows_of(&doc["peers"], &["id", "short", "name", "incoming", "shown", "state"]),
        [list![pid, &pid[..8], "box", "none", false, "ok"]]
    );
    let doc = parsed(&a.ok(&["remote-list", "--json"]));
    let s = only(&doc["sessions"]);
    assert_eq!(
        cols(s, &["short", "where", "peer", "machine", "state", "access", "local_terminal", "viewers"]),
        list![sid, "local", Value::Null, Value::Null, "ok", "control", true, 0]
    );
    assert_eq!(rows_of(&doc["peers"], &["name", "incoming", "shown", "state"]), [list!["laptop", "control", true, "ok"]]);
    assert!(!json::dumps(&doc, &Style::default()).contains("example.com"), "给 App 的也不带邮箱");
    let doc = parsed(&a.ok(&["remote-list", "--json", "--local"]));
    assert_eq!(
        (doc["sessions"].list().len(), rows_of(&doc["peers"], &["state"])),
        (1, vec![list!["unknown"]]),
        "--local 不问服务器"
    );
    // 会话的内容简介（PROTOCOL 9.1 的 topic）：Claude Code 写在终端标题里的（前面转圈的记号去掉）。这台机器上马上有；别的机器上
    // 等宿主那边的转接进程再报一次会话的说明（TOPIC_GAP 以内）。服务器看不到它（封在说明里）
    let topic_of = |doc: &Value| only(&doc["sessions"])["topic"].clone();
    assert_eq!(topic_of(&doc), Value::Null, "还没有标题：null");
    h.send("title ✳ 修复登录超时\n");
    h.expect("<title>");
    assert_eq!(topic_of(&parsed(&a.ok(&["remote-list", "--json", "--local"]))), Value::from("修复登录超时"));
    let mine = a.run(&["remote-list", "--local"]).out;
    assert!(mine.trim_end().ends_with("  “修复登录超时”"), "文字的列表写在一行的最后：{mine:?}");
    let far = wait_for("laptop 看到会话的内容简介", secs(30), || {
        asked.far(&b).into_iter().find(|r| r.ends_with("  “修复登录超时”"))
    });
    assert!(far.starts_with(sid), "{far:?}");
    assert_eq!(topic_of(&parsed(&b.ok(&["remote-list", "--json"]))), Value::from("修复登录超时"));
    assert!(!has(&fx.sniff.snapshot(), "修复登录超时"), "服务器看不到内容简介");
    // 换回 Claude Code 自己的名字（新开了一段对话）：没有内容简介了
    h.send("title Claude Code\n");
    h.expect("<title>");
    assert_eq!(topic_of(&parsed(&a.ok(&["remote-list", "--json", "--local"]))), Value::Null);

    // 接入：先收到回放，之后两边同步；按键到会话里；Ctrl-\ d 断开，会话接着运行
    let mut v = relay::term_sized(&b, &["remote-attach", sid], 30, 100);
    v.expect(&format!("正在接入「box」上的会话 {sid}"));
    v.expect("<ready 24 80");
    h.expect("<size 24 80>|<ready"); // 两个终端都画得下的大小还是 24x80
    v.send("say typed-on-the-laptop\n");
    h.expect("<typed-on-the-laptop>");
    v.expect("<typed-on-the-laptop>");
    h.send("say typed-on-the-box\n");
    v.expect("<typed-on-the-box>");
    // 会话里的程序写剪贴板（OSC 52）：刚在 laptop 上按过键，laptop 是主的那一处，laptop 自己也放进它的剪贴板（pbcopy，macOS 上）
    let clip = b.home.join("pbcopied");
    fsx::write_script(
        b.home.join("bin/pbcopy"),
        &format!("#!/bin/sh\ncat > '{}.tmp' && mv '{}.tmp' '{}'\n", clip.display(), clip.display(), clip.display()),
    );
    v.send("clip\n");
    v.expect("<clipped>");
    if cfg!(target_os = "macos") {
        assert_eq!(wait_for("laptop 的剪贴板", WAIT, || fsx::try_read_text(&clip)), "clip");
        fsx::write(&clip, "");
        // 在 box 上按的键：box 成了主的那一处，laptop 收不到这条，剪贴板不动
        h.send("clip\n");
        h.expect("<clipped>");
        v.expect("<clipped>");
        std::thread::sleep(Duration::from_millis(800));
        assert_eq!(fsx::read_text(&clip), "", "不是正在操作的那一处：不写剪贴板");
    }
    v.send("say typed-on-the-laptop-again\n");
    h.expect("<typed-on-the-laptop-again>");
    assert!(a.run(&["remote-list", "--local"]).out.contains("1 处接入"));
    wait_for("列表里看得到有人接着", WAIT, || asked.far(&b).concat().contains("，1 处接入"));
    // 会话里的钩子推一条通知（cca remote notify）：别的机器上接着的那一端写成 OSC 777 弹出来；这台机器上的终端不给
    // （它的钩子自己会弹）；会话外面调的不在哪个宿主里：65
    let notify = format!("run {} remote-notify --title 做完了 --subtitle alice 第一行回复", relay::helper(&a).display());
    let since = h.out().len();
    h.send(format!("{notify}\n"));
    h.expect("<ran 0>");
    v.expect(r"\x1b\]777;notify;做完了 · alice;第一行回复\x1b\\");
    assert!(!has(&h.out()[since..], "777;notify"), "启动它的终端上没有");
    let r = a.run(&["remote-notify", "--title", "外面", "正文"]);
    assert_eq!(r.code, 65, "{}", r.err);
    assert_eq!(a.run(&["remote-notify"]).code, 64, "什么字都没有");
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);
    v.expect(&format!("已断开，会话还在运行（再接入：cca remote attach {sid}）"));
    h.send("say still-here\n");
    h.expect("<still-here>");

    // 再接入；会话结束时两边都拿到客户端的退出码，列表里没有了
    let mut v = relay::term(&b, &["remote-attach"]); // 只有这一个：不用写编号
    v.expect("<still-here>");
    v.send("exit 7\n");
    assert_eq!((h.wait(), v.wait()), (7, 7));
    v.expect("会话已经结束（退出码 7）");
    wait_for("会话从列表里消失", secs(20), || asked.far(&b).is_empty());
    let r = b.run(&["remote-attach", sid]);
    assert_eq!(r.code, 65);
    assert!(r.err.contains(&format!("没有编号以 {sid} 开头的会话")), "{}", r.err);

    // 服务器（和路上的人）看到的：开场白、密文。终端里的字、按键一个都没有明文
    let seen = fx.sniff.snapshot();
    assert!(has(&seen, "CCA-RELAY/1 view "));
    assert!(has(&seen, "CCA-RELAY/1 join "));
    assert!(seen.len() > 2000, "{}", seen.len());
    for word in ["typed-on-the-laptop", "typed-on-the-box", "still-here", "ready 24 80", "alice", "work", key.as_str()] {
        assert!(!has(&seen, word), "{word}");
    }
    let state = json_files(&fx.d);
    for word in ["typed-on", "alice@example.com", "/work", key.as_str()] {
        assert!(!state.contains(word), "{word}");
    }
}

/// cca 自己带的 Claude Code 钩子（remote-hook，cli/src/cmd/remote/hook.rs）：会话里的 Claude Code 照钩子的输入（stdin 上的 JSON）
/// 调它，别的机器上接着的那一端弹出来——做完了（最后一条回复的第一行）、问了一阵没人答（PermissionRequest 时记下的那一句，
/// Notification 的 permission_prompt 来了才推）、别的在等你的（Claude Code 的原话）。副标题是账号的别名（CCA_ACCOUNT）和项目的
/// 文件夹。后台任务还在跑的“做完了”不推；用户自己的钩子（cca remote notify）为同一件事推的一模一样的那条不再推。交互的会话
/// （CLAUDE_CODE_ENTRYPOINT 是 cli）这台 Mac 上也弹（假的 osascript 记下；会话外面调的不推、照弹）。服务器看不到通知里的字
fn cca_hooks_reach_the_other_machine(t: &mut Ctx) {
    let (fx, mut a, b, asked) = client_fx(t);
    let work = relay::work(&a).to_str().expect("临时目录的路径是 UTF-8").to_string();
    a.env.insert("CCA_ACCOUNT".into(), "工作(alice@example.com)".into());
    a.env.insert("CLAUDE_PROJECT_DIR".into(), work);
    a.env.insert("CLAUDE_CODE_ENTRYPOINT".into(), "cli".into());
    let mut h = session(&a);
    pair(&a, &b);
    let row = asked.listed(&b, "laptop 列出 box 上的会话").remove(0);
    let mut v = relay::term(&b, &["remote-attach", &row[..8]]);
    v.expect("<ready 24 80");
    let helper = relay::helper(&a);
    let ask = |sid: &str| a.cca.join("remote").join("ask").join(sid);
    let mut n = 0;
    let mut hook = |h: &mut Term, input: &str| {
        n += 1;
        let f = a.home.join(format!("hook-{n}.json"));
        fsx::write(&f, input);
        let m = h.mark();
        h.send(format!("runin {} {} remote-hook\n", f.display(), helper.display()));
        h.expect_since("<ran 0>", m);
    };
    let osc = |title: &str, body: &str| format!(r"\x1b\]777;notify;{title} · 工作 · work;{body}\x1b\\");
    let m = v.mark();
    hook(
        &mut h,
        r#"{"hook_event_name": "Stop", "session_id": "s-1", "last_assistant_message": "**改好了** 两处\n细节", "background_tasks": [], "session_crons": []}"#,
    );
    v.expect_since(&osc("Claude Code 做完了", "改好了 两处"), m);
    // 用户自己的钩子照同样的写法也推了一条：一模一样，不再推
    let mine = a.home.join("my-hook");
    let said = "--title 'Claude Code 做完了' --subtitle '工作 · work' '改好了 两处'";
    fsx::write_script(&mine, &format!("#!/bin/sh\nexec '{}' remote-notify {said}\n", helper.display()));
    let at = h.mark();
    h.send(format!("run {}\n", mine.display()));
    h.expect_since("<ran 0>", at);
    hook(
        &mut h,
        r#"{"hook_event_name": "Stop", "session_id": "s-1", "last_assistant_message": "不该推这一条", "background_tasks": [{"type": "shell"}], "session_crons": []}"#,
    );
    hook(
        &mut h,
        r#"{"hook_event_name": "PermissionRequest", "session_id": "s-1", "tool_name": "Bash", "tool_input": {"command": "rm -rf build", "description": "清掉编译的"}}"#,
    );
    assert!(ask("s-1").exists(), "问的时候只记下要说的话");
    hook(
        &mut h,
        r#"{"hook_event_name": "Notification", "session_id": "s-1", "notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash"}"#,
    );
    v.expect_since(&osc("Claude Code 要你确认", "运行：清掉编译的"), m);
    assert!(!ask("s-1").exists(), "推了就删掉");
    hook(
        &mut h,
        r#"{"hook_event_name": "Notification", "session_id": "s-2", "notification_type": "elicitation_dialog", "message": "**github** 要你填一个值"}"#,
    );
    v.expect_since(&osc("Claude Code 在等你", "github 要你填一个值"), m);
    hook(
        &mut h,
        r#"{"hook_event_name": "PermissionRequest", "session_id": "s-3", "tool_name": "AskUserQuestion", "tool_input": {"questions": [{"question": "用哪个？"}]}}"#,
    );
    hook(
        &mut h,
        r#"{"hook_event_name": "Notification", "session_id": "s-3", "notification_type": "agent_needs_input", "message": "后台的会话要你回答"}"#,
    );
    v.expect_since(&osc("Claude Code 在等你", "后台的会话要你回答"), m);
    assert!(!ask("s-3").exists(), "不是在等确认的那一种：记下的那一句不拿来用，也删掉");
    let shown = String::from_utf8_lossy(&v.out()[m..]).to_string();
    assert_eq!(shown.matches("改好了 两处").count(), 1, "{shown:?}");
    assert!(!shown.contains("不该推"), "后台任务还在跑：做完了会叫醒会话，那时再说");
    assert!(!has(h.out(), "777;notify"), "启动它的终端上没有（这台机器上的钩子自己会弹）");
    // 不在宿主里（界面 App 里启动的会话也带着这几个钩子）：不推，这台 Mac 上照弹；没有输入的什么都不做。总是成功、什么都不打印
    let outside = r#"{"hook_event_name": "Stop", "session_id": "s-4", "last_assistant_message": "外面的"}"#;
    let r = a.run_with(&["remote-hook"], outside, &[]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    let r = a.run(&["remote-hook"]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    // 弹通知只有 macOS 上有（popup::on）：别的系统上（linux.sh 的宿主机）一个都不弹
    let popped = fsx::try_read_text(a.home.join("osascript.log")).unwrap_or_default();
    let pops: Vec<&str> = popped.lines().filter(|l| l.starts_with("OSA ")).collect();
    let want: &[&str] = if cfg!(target_os = "macos") {
        &[
            "OSA [-] [Claude Code 做完了] [工作 · work] [改好了 两处] [Glass]",
            "OSA [-] [Claude Code 要你确认] [工作 · work] [运行：清掉编译的] [Ping]",
            "OSA [-] [Claude Code 在等你] [工作 · work] [github 要你填一个值] [Ping]",
            "OSA [-] [Claude Code 在等你] [工作 · work] [后台的会话要你回答] [Ping]",
            "OSA [-] [Claude Code 做完了] [工作 · work] [外面的] [Glass]",
        ]
    } else {
        &[]
    };
    assert_eq!(pops, want, "这台 Mac 上弹的：后台任务还在跑的、刚问还没到时候的不弹");
    assert!(!has(&v.out()[m..], "外面的"), "会话外面调的不推");
    h.send("exit 0\n");
    assert_eq!((h.wait(), v.wait()), (0, 0));
    let seen = fx.sniff.snapshot();
    for word in ["改好了", "清掉编译的", "github", "后台的会话", "Claude Code"] {
        assert!(!has(&seen, word), "服务器看得到通知里的字：{word}");
    }
}

/// Codex 的会话（宿主当它是 codex：cca 放进宿主时给它的 tui.notifications 让它把在等你的那几种写成 OSC 9）：宿主认出来推出去
/// （假客户端没报过自己的状态：像不报 OSC 7501 的旧版本，当场推），接着它的另一台机器上弹出来；原来的序列不给接入方（不然弹两次），这台 Mac 上弹了（假的 osascript 记下）就不给启动它的终端。
/// 一轮做完了的是 Codex 起的 notify（`remote-hook --codex JSON`）：一样推给接着的各处、这台 Mac 上弹。config.json 的 popup 是
/// false 时这台 Mac 上不弹，序列照给启动它的终端
fn codex_notes_reach_the_other_machine(t: &mut Ctx) {
    let (fx, mut a, b, asked) = client_fx(t);
    a.env.insert("CCA_ACCOUNT".into(), "工作(alice@example.com)".into());
    let mut h = relay::session_as(&a, "codex", Device::KEY, "alice", &[]);
    pair(&a, &b);
    let row = asked.listed(&b, "laptop 列出 box 上的会话").remove(0);
    let mut v = relay::term(&b, &["remote-attach", &row[..8]]);
    v.expect("<ready 24 80");
    let osc = |title: &str, body: &str| format!(r"\x1b\]777;notify;{title} · 工作 · work;{body}\x1b\\");
    let popped = || fsx::try_read_text(a.home.join("osascript.log")).unwrap_or_default();
    let said = |h: &mut Term, line: &str, back: &str| {
        let at = h.mark();
        h.send(format!("{line}\n"));
        h.expect_since(back, at);
        at
    };
    // 弹通知只有 macOS 上有（popup::on）：别的系统上（linux.sh 的宿主机）和 popup 关着一样，不弹，原来的序列照给启动它的终端
    let mac = cfg!(target_os = "macos");
    let m = v.mark();
    let at = said(&mut h, "osc Approval requested: cargo test", "<osc>");
    v.expect_since(&osc("Codex 要你确认", "运行：cargo test"), m);
    if mac {
        let pop = "OSA [-] [Codex 要你确认] [工作 · work] [运行：cargo test] [Ping]";
        wait_for("这台 Mac 上弹了「Codex 要你确认」", WAIT, || popped().lines().any(|l| l == pop));
        assert!(!has(&h.out()[at..], "\x1b]9;"), "弹了：启动它的终端不再给");
    } else {
        assert!(has(&h.out()[at..], "\x1b]9;Approval requested: cargo test\x07"), "不弹：启动它的终端照给");
    }
    // 一轮做完了：Codex 起 cca 给它的 notify，JSON 加在最后（会话里的钩子那样：客户端的子进程）
    let helper = relay::helper(&a);
    let hook = |h: &mut Term, json: &str| said(h, &format!("run {} remote-hook --codex {json}", helper.display()), "<ran 0>");
    // Codex 另起的会话做完了不推：生成标题的那一个（不进会话库，回复只有 title）、会话库里记着是派出去的子代理的（要 sqlite3，
    // 没有时不测这一种）。推了的话会在下面那一条之前到
    let dm = v.mark();
    // 会话的内容简介（PROTOCOL 9.1 的 topic）也是 notify 告诉宿主的，宿主马上就有：生成标题那一次的回复里的 title；会话库里
    // 有名字（0.167 起的 name 列）时是它，派出去的子代理的名字不算
    let topic = || only(&parsed(&a.ok(&["remote-list", "--json", "--local"]))["sessions"])["topic"].clone();
    hook(&mut h, r#"{"type":"agent-turn-complete","cwd":"/x/work","last-assistant-message":"{\"title\":\"Fix\"}"}"#);
    assert_eq!(topic(), Value::from("Fix"), "生成标题那一次的回复");
    let has_db = std::process::Command::new("sqlite3").arg("-version").output().is_ok_and(|o| o.status.success());
    if has_db {
        let db = a.home.join(".codex/state_5.sqlite");
        std::fs::create_dir_all(db.parent().unwrap()).unwrap();
        let sql = |rows: &str| {
            let made = std::process::Command::new("sqlite3").arg(&db).arg(rows).status();
            assert!(made.is_ok_and(|s| s.success()), "建会话库：{rows}");
        };
        let sub = r#"{"type":"agent-turn-complete","thread-id":"t-sub","cwd":"/x/work","last-assistant-message":"子代理做完了"}"#;
        // 旧版的库（没有 name 这一列）：source 照样查得到
        sql(r#"CREATE TABLE threads (id TEXT PRIMARY KEY, source TEXT NOT NULL);
            INSERT INTO threads VALUES ('t-sub', '{"subagent":{"thread_spawn":{"parent_thread_id":"t-main","depth":1}}}');"#);
        hook(&mut h, sub);
        // 有名字的库：子代理的名字不算
        sql(r#"ALTER TABLE threads ADD COLUMN name TEXT; UPDATE threads SET name = '子代理的标题';
            INSERT INTO threads VALUES ('t-main', 'cli', '修好登录');"#);
        hook(&mut h, sub);
        assert_eq!(topic(), Value::from("Fix"), "派出去的子代理的名字不算");
    }
    hook(
        &mut h,
        r#"{"type":"agent-turn-complete","thread-id":"t-main","cwd":"/x/work","last-assistant-message":"**改好了**两处"}"#,
    );
    v.expect_since(&osc("Codex 做完了", "改好了两处"), m);
    // 没有 sqlite3 时查不了会话库：还是生成标题那一次的
    let named = if has_db { "修好登录" } else { "Fix" };
    assert_eq!(topic(), Value::from(named), "会话库里主会话的名字");
    let shown = String::from_utf8_lossy(&v.out()[dm..]).to_string();
    assert_eq!(shown.matches("notify;Codex 做完了").count(), 1, "Codex 另起的会话做完了也推了：{shown:?}");
    if mac {
        let pop = "OSA [-] [Codex 做完了] [工作 · work] [改好了两处] [Glass]";
        wait_for("这台 Mac 上弹了「Codex 做完了」", WAIT, || popped().lines().any(|l| l == pop));
    }
    // 用户自己又打开了一轮做完了的那一句：不推（notify 推过了），也不给接入方；这台 Mac 上弹着时启动它的终端也不给，不弹时照给
    let at = said(&mut h, "osc Agent turn complete", "<osc>");
    if mac {
        assert!(!has(&h.out()[at..], "\x1b]9;"), "弹着的时候不推的那一句也不给启动它的终端");
    } else {
        assert!(has(&h.out()[at..], "\x1b]9;Agent turn complete\x07"), "不弹：不推的那一句启动它的终端照给");
    }
    // 这台 Mac 上不弹的时候：照样推，序列照给启动它的终端（它认得的话自己会弹）
    fsx::write(a.cca.join("config.json"), r#"{"popup": false}"#);
    let at = said(&mut h, "osc Question: 用哪个库？", "<osc>");
    v.expect_since(&osc("Codex 在问你", "用哪个库？"), m);
    said(&mut h, "osc Agent turn complete", "<osc>");
    assert!(has(&h.out()[at..], "\x1b]9;Question: 用哪个库？\x07"), "没弹：启动它的终端照给");
    assert!(has(&h.out()[at..], "\x1b]9;Agent turn complete\x07"), "不推的那一句启动它的终端照给");
    let shown = String::from_utf8_lossy(&v.out()[m..]).to_string();
    assert!(!shown.contains("\x1b]9;"), "接入方只收推出去的那一条：{shown:?}");
    assert!(!shown.contains("notify;Codex 在等你"), "一轮做完了的那一句没换成在等你：{shown:?}");
    assert_eq!(popped().lines().filter(|l| l.starts_with("OSA ")).count(), if mac { 2 } else { 0 }, "{}", popped());
    // 别的机器上看到的内容简介：宿主那边的转接进程再报一次会话的说明以后（TOPIC_GAP 以内）
    let quoted = format!("  “{named}”");
    wait_for("laptop 看到 Codex 会话的内容简介", secs(30), || asked.far(&b).into_iter().find(|r| r.ends_with(&quoted)));
    // Codex 的会话不看终端的标题（Codex 不在标题里写主题）
    said(&mut h, "title ✳ 别的标题", "<title>");
    assert_eq!(topic(), Value::from(named));
    h.send("exit 0\n");
    assert_eq!((h.wait(), v.wait()), (0, 0));
    let seen = fx.sniff.snapshot();
    for word in ["cargo test", "改好了", "用哪个库", "Codex", "修好登录"] {
        assert!(!has(&seen, word), "服务器看得到通知里的字：{word}");
    }
}

/// Antigravity 会话的内容简介：cca 的状态栏命令（agy.rs 的 `agy_turn`：状态栏 JSON 的 `conversation_title`，没有时按
/// `conversation_id` 读 `annotations/<id>.pbtxt` 和 `conversation_summaries.db`）经宿主的 socket 告诉宿主（`TOPIC_REQ`）。
/// 这台机器上马上列得出来，别的机器上等转接进程再报一次会话的说明；这一次没给标题的不算变了；Antigravity 的会话不看终端标题；
/// 换到新会话时清掉旧标题；服务器看不到
fn agy_topics_reach_the_other_machine(t: &mut Ctx) {
    let (fx, a, b, asked) = client_fx(t);
    let other = fx.device("other");
    fx.machines(&[&a, &b, &other]);
    let mut h = relay::session_as(&a, "agy", Device::KEY, "alice", &[]);
    pair(&a, &b);
    asked.listed(&b, "laptop 列出 box 上的会话");
    // 照文档另写的接入方接着这个会话（手机那样）：内容简介接上时说一次、变了马上再说（TOPIC，手机终端上面那一行照它写）
    let mut peer = SpecPeer::new(&fx, &other);
    let mut p = Popen::spawn(&mut relay::helper_cmd(&a, &["remote-pair-show"]));
    peer.join(p.out_line().split_whitespace().nth(1).expect("配对码"));
    assert_eq!(p.communicate(secs(60)).0, 0);
    let sid = wait_for("会话的说明", secs(30), || peer.sessions().first().map(|s| s["sid"].str().to_string()));
    let (sock, ch) = peer.attach(&sid);
    let mut r = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 80, 0, 24]));
    assert_eq!(r.frame_of(TOPIC), b"", "接上时：还没有内容简介");
    // 状态栏的命令只往 cca 自己的账号目录里写：有这个账号的目录才记
    let acct = Device::acct_ident();
    let acct_dir = a.cca.join("agy").join("accounts").join(&acct);
    let ann_dir = acct_dir.join("gemini").join("antigravity-cli").join("annotations");
    std::fs::create_dir_all(&ann_dir).unwrap();
    let (helper, input) = (relay::helper(&a), a.home.join("agy-statusline.json"));
    // agy 每画一次状态栏起一次 cca 的状态栏命令，JSON 从 stdin 给（会话里的程序：客户端的子进程）
    let status = |h: &mut Term, json: &str| {
        fsx::write(&input, json);
        let at = h.mark();
        h.send(format!("runin {} {} agy-statusline {acct} 0123456789abcdef\n", input.display(), helper.display()));
        h.expect_since("<ran 0>", at);
    };
    let topic = || only(&parsed(&a.ok(&["remote-list", "--json", "--local"]))["sessions"])["topic"].clone();
    let c1 = "11111111-2222-3333-4444-555555555555";
    let c2 = "22222222-3333-4444-5555-666666666666";
    status(&mut h, &format!(r#"{{"agent_state": "working", "conversation_id": "{c1}"}}"#));
    assert_eq!(topic(), Value::Null, "还没有标题");
    // agy 1.5.24 新开会话时状态栏 JSON 不带 conversation_title，后台生成的标题写在 annotations/<id>.pbtxt 里
    fsx::write(ann_dir.join(format!("{c1}.pbtxt")), "title: \"修 登录\\n超时\"\n");
    status(&mut h, &format!(r#"{{"agent_state": "working", "conversation_id": "{c1}"}}"#));
    assert_eq!(topic(), Value::from("修 登录 超时"));
    assert_eq!(r.frame_of(TOPIC), "修 登录 超时".as_bytes(), "接着的马上知道");
    status(&mut h, &format!(r#"{{"agent_state": "working", "conversation_id": "{c1}"}}"#));
    assert_eq!(topic(), Value::from("修 登录 超时"), "这一次没给标题：不算变了");
    let at = h.mark();
    h.send("title ✳ 别的标题\n");
    h.expect_since("<title>", at);
    assert_eq!(topic(), Value::from("修 登录 超时"), "Antigravity 的会话不看终端标题");
    wait_for("laptop 看到 Antigravity 会话的内容简介", secs(30), || {
        asked.far(&b).into_iter().find(|r| r.ends_with("  \u{201c}修 登录 超时\u{201d}"))
    });
    // 状态栏直接给了 conversation_title（/rename、续接）以及 /new 换到还没有标题的新会话。接着的照样马上知道；上面没变的、
    // 终端标题不说（不然下一个先到的是它们）
    status(&mut h, &format!(r#"{{"agent_state": "working", "conversation_id": "{c1}", "conversation_title": "改名以后"}}"#));
    assert_eq!(topic(), Value::from("改名以后"));
    assert_eq!(r.frame_of(TOPIC), "改名以后".as_bytes());
    status(&mut h, &format!(r#"{{"agent_state": "idle", "conversation_id": "{c2}"}}"#));
    assert_eq!(topic(), Value::Null, "/new 换到新会话后清掉旧标题");
    assert_eq!(r.frame_of(TOPIC), b"", "接着的也清掉");
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
    assert!(has(r.until(|out| has(out, "<EXIT")), "<EXIT 0>"));
    assert!(!r.frames.iter().any(|(k, _)| *k == TOPIC), "没变的不再说：{:?}", r.frames);
    let seen = fx.sniff.snapshot();
    assert!(!has(&seen, "登录") && !has(&seen, "改名"), "服务器看得到内容简介");
}

/// 放进宿主的 Antigravity 会话里，脚本另起了一次 cca（没放进宿主：不在终端里、`CCA_REMOTE=0`）：那一次不算外面这个会话的
/// （manage.rs 的 `host_of_me`：宿主和这个进程之间隔着登记了命令行会话的 cca）。它的「做完了」不推给接着外面这个会话的机器，
/// 外面这个会话的内容简介不跟着它变；它做完就退出了的（到点时登记已经删了）这台 Mac 上也不弹，还开着的只在这台 Mac 上弹
/// （agy.rs 的 `to_deliver`）。外面这个会话自己的照推、照弹，宿主直接起的那个进程自己登记了的（远程启动的会话：无头的宿主起的是
/// cca）也一样。这里拿一个 sh 脚本当另起的那次 cca：照 cca 那样登记自己（`session-open`）、起状态栏的命令（干活、停下）、
/// 等一会儿、删掉登记
fn nested_runs_are_not_the_outer_session(t: &mut Ctx) {
    let (fx, mut a, b, asked) = client_fx(t);
    a.env.insert("CCA_ACCOUNT".into(), "工作(alice@example.com)".into());
    a.env.insert("CCA_AGY_NOTE_WAIT".into(), "1".into());
    let mut h = relay::session_as(&a, "agy", Device::KEY, "alice", &[]);
    pair(&a, &b);
    let row = asked.listed(&b, "laptop 列出 box 上的会话").remove(0);
    let mut v = relay::term(&b, &["remote-attach", &row[..8]]);
    v.expect("<ready 24 80");
    let acct = Device::acct_ident();
    let acct_dir = a.cca.join("agy").join("accounts").join(&acct);
    std::fs::create_dir_all(&acct_dir).unwrap();
    let helper = relay::helper(&a);
    let state = |name: &str, state: &str, title: &str| {
        let f = a.home.join(name);
        fsx::write(&f, format!(r#"{{"agent_state": "{state}", "cwd": "/x/work", "conversation_title": "{title}"}}"#));
        f
    };
    let osc = |body: &str| format!(r"\x1b\]777;notify;Antigravity 做完了 · 工作 · work;{body}\x1b\\");
    let pop = |body: &str| format!("OSA [-] [Antigravity 做完了] [工作 · work] [{body}] [Glass]");
    let pops = || -> Vec<String> {
        let log = fsx::try_read_text(a.home.join("osascript.log")).unwrap_or_default();
        log.lines().filter(|l| l.starts_with("OSA ")).map(String::from).collect()
    };
    // 这台 Mac 上弹的是推完以后的事（agy 的宿主不回话，等满 1 秒）：等到了再往下，先后才定得下来。不是 macOS 时不弹
    let mac = cfg!(target_os = "macos");
    let popped = |n: usize, what: &str| {
        if mac {
            wait_for(what, WAIT, || pops().len() >= n);
        }
    };
    let topic = || only(&parsed(&a.ok(&["remote-list", "--json", "--local"]))["sessions"])["topic"].clone();
    let marks = || -> Vec<String> {
        let names = std::fs::read_dir(&acct_dir).unwrap().filter_map(|e| e.ok()?.file_name().into_string().ok());
        names.filter(|n| n.starts_with("cli-") && n.ends_with(".json")).collect()
    };
    // 外面这个会话自己的状态栏命令（客户端的子进程）：干活、停下，到点（1 秒）推给接着它的机器，这台 Mac 上弹
    let outer = |h: &mut Term, title: &str| {
        for st in ["working", "idle"] {
            let at = h.mark();
            let f = state("outer.json", st, title);
            h.send(format!("runin {} {} agy-statusline {acct} 0123456789abcdef\n", f.display(), helper.display()));
            h.expect_since("<ran 0>", at);
        }
    };
    // 另起的那一次：$1 是它的会话标记，$2 是停下时的状态栏 JSON，$3 是停下以后还开着几秒。里面的程序自己说一条通知
    // （cca remote notify，三种工具的钩子都经它找宿主）：不在哪个宿主里，65，记进 nested.codes
    let (nested, own, codes) = (a.home.join("nested.sh"), a.home.join("own.sh"), a.home.join("nested.codes"));
    let open = format!("CCA_TOOL=agy '{}' session-open '{}'", helper.display(), Device::KEY);
    let line = format!("'{}' agy-statusline {acct}", helper.display());
    let say = format!("'{}' remote-notify --title 里面说的 正文; echo \"$1 $?\" >> '{}'", helper.display(), codes.display());
    let working = state("inner-working.json", "working", "");
    fsx::write(
        &nested,
        format!(
            "{open} $$\n{line} \"$1\" < '{}'\n{line} \"$1\" < \"$2\"\n{say}\nsleep \"$3\"\nrm -f '{}/cli-'$$.json\n",
            working.display(),
            acct_dir.display()
        ),
    );
    // 宿主直接起的那个进程（这里是假客户端）自己登记了：远程启动的会话是这样的
    fsx::write(&own, format!("{open} $PPID\n"));
    let inner = |h: &mut Term, run: &str, title: &str, hold: &str| -> usize {
        let at = h.mark();
        let f = state(&format!("inner-{run}.json"), "idle", title);
        h.send(format!("run /bin/sh {} {run} {} {hold}\n", nested.display(), f.display()));
        at
    };
    let turn = |run: &str| fsx::read_json(acct_dir.join("agy-turns").join(run))["due"].clone();
    let m = v.mark();
    outer(&mut h, "外面的任务");
    v.expect_since(&osc("外面的任务"), m);
    popped(1, "外面这个会话的这台 Mac 上也弹");
    assert_eq!(topic(), Value::from("外面的任务"));
    // 另起的一次，做完就退出
    let at = inner(&mut h, "1111111111111111", "里面做完就退出的", "0");
    h.expect_since("<ran 0>", at);
    assert_eq!((marks(), turn("1111111111111111")), (Vec::new(), Value::from("done")), "排是排上了；退出时登记删了");
    assert_eq!(topic(), Value::from("外面的任务"), "另起的那一次的标题不是外面这个会话的");
    // 另起的一次，停下以后还开着 3 秒：到点（1 秒）时还开着
    let at = inner(&mut h, "2222222222222222", "里面还开着的", "3");
    wait_for("另起的那一次登记了自己", WAIT, || marks().len() == 1);
    h.expect_since("<ran 0>", at);
    popped(2, "另起的那一次还开着：这台 Mac 上弹");
    assert_eq!((marks(), turn("2222222222222222")), (Vec::new(), Value::from("done")));
    assert_eq!(topic(), Value::from("外面的任务"));
    assert_eq!(fsx::read_text(&codes), "1111111111111111 65\n2222222222222222 65\n", "另起的那两次里说的通知不在哪个宿主里");
    // 外面这个会话接着干、又停下：照推。这时另起的那两次早就到点了；宿主直接起的进程自己登记了也还是这个宿主的
    let at = h.mark();
    h.send(format!("run /bin/sh {}\n", own.display()));
    h.expect_since("<ran 0>", at);
    assert_eq!(marks().len(), 1, "宿主直接起的那个进程登记了");
    outer(&mut h, "外面的任务第二步");
    v.expect_since(&osc("外面的任务第二步"), m);
    popped(3, "外面这个会话的第二次也弹");
    let shown = String::from_utf8_lossy(&v.out()[m..]).to_string();
    assert_eq!(shown.matches("777;notify;").count(), 2, "另起的那一次的也推给了接着外面这个会话的机器：{shown:?}");
    let want =
        if mac { vec![pop("外面的任务"), pop("里面还开着的"), pop("外面的任务第二步")] } else { Vec::new() };
    assert_eq!(pops(), want, "做完就退出了的那一次不弹");
    assert_eq!(topic(), Value::from("外面的任务第二步"));
    h.send("exit 0\n");
    assert_eq!((h.wait(), v.wait()), (0, 0));
    let seen = fx.sniff.snapshot();
    assert!(!has(&seen, "外面的任务") && !has(&seen, "里面"), "服务器看得到通知里的字");
}

/// Codex 报自己的状态（OSC 7501，0.172.0 起）时，在等你的那几种宿主先压着，Codex 停下来等你满一会儿（这里是 2 秒：
/// CCA_CODEX_NOTE_WAIT）才推、才弹：马上答了的（停下来等你又接着干活）不推；问你的、批准计划的等它不干活满一会儿，这之前有人
/// 打过字（这里每一句命令都是在启动它的终端里打的字）不推。不弹时到点了把原来的序列插给启动它的终端。Codex 报的状态照样给启动它的终端
fn codex_waits_are_told_when_codex_stops(t: &mut Ctx) {
    let (fx, mut a, b, asked) = client_fx(t);
    a.env.insert("CCA_ACCOUNT".into(), "工作(alice@example.com)".into());
    a.env.insert("CCA_CODEX_NOTE_WAIT".into(), "2".into());
    let mut h = relay::session_as(&a, "codex", Device::KEY, "alice", &[]);
    pair(&a, &b);
    let row = asked.listed(&b, "laptop 列出 box 上的会话").remove(0);
    let mut v = relay::term(&b, &["remote-attach", &row[..8]]);
    v.expect("<ready 24 80");
    let osc = |title: &str, body: &str| format!(r"\x1b\]777;notify;{title} · 工作 · work;{body}\x1b\\");
    let popped = || fsx::try_read_text(a.home.join("osascript.log")).unwrap_or_default();
    let said = |h: &mut Term, line: &str, back: &str| {
        let at = h.mark();
        h.send(format!("{line}\n"));
        h.expect_since(back, at);
        at
    };
    let mac = cfg!(target_os = "macos");
    let (m, hm) = (v.mark(), h.mark());
    said(&mut h, "state working", "<state>");
    // 马上答了：停下来等你、又接着干活（同一次写的）
    said(&mut h, "osc Approval requested: cargo test", "<osc>");
    said(&mut h, "state blocked working", "<state>");
    // 一边问一边干（异步的提问），问了以后有人打了字（下一句命令）：看到了、答了，这一轮做完了也不推
    said(&mut h, "osc Question: 用哪个库？", "<osc>");
    said(&mut h, "state done", "<state>");
    // 没人理：停下来等你满 2 秒才推。答了的那两条要推的话早到点了：这一条来的时候没有它们就是没推
    said(&mut h, "state working", "<state>");
    said(&mut h, "osc Approval requested: rm -rf build", "<osc>");
    said(&mut h, "state blocked", "<state>");
    let from = Instant::now();
    v.expect_since(&osc("Codex 要你确认", "运行：rm -rf build"), m);
    assert!(from.elapsed() >= Duration::from_millis(1500), "没等：{:?}", from.elapsed());
    let shown = String::from_utf8_lossy(&v.out()[m..]).to_string();
    assert_eq!(shown.matches("\x1b]777;notify;").count(), 1, "答了的也推了：{shown:?}");
    assert!(has(&h.out()[hm..], "\x1b]7501;state=blocked:app=codex\x1b\\"), "Codex 报的状态照给启动它的终端");
    if mac {
        let pop = "OSA [-] [Codex 要你确认] [工作 · work] [运行：rm -rf build] [Ping]";
        wait_for("这台 Mac 上弹了「Codex 要你确认」", WAIT, || popped().lines().any(|l| l == pop));
        assert_eq!(popped().lines().filter(|l| l.starts_with("OSA ")).count(), 1, "答了的也弹了：{}", popped());
        assert!(!has(&h.out()[hm..], "\x1b]9;"), "弹了：启动它的终端不给");
    } else {
        h.expect_since(r"\x1b\]9;Approval requested: rm -rf build\x07", hm);
        assert!(!has(&h.out()[hm..], "\x1b]9;Approval requested: cargo test"), "答了的不给启动它的终端");
    }
    // 批准计划：这一轮做完了才问，和 done 同一帧（不算停下来等你），不干活满 2 秒推
    said(&mut h, "state working", "<state>");
    said(&mut h, "note done Plan mode prompt: Implement this plan?", "<note>");
    v.expect_since(&osc("Codex 等你批准计划", r"Implement this plan\?"), m);
    // 异步的提问，这一轮做完了还没人答：报的也是 done（不是停下来等你），不干活满 2 秒推
    said(&mut h, "state working", "<state>");
    let from = Instant::now();
    said(&mut h, "note done Question: 写测试吗？", "<note>");
    v.expect_since(&osc("Codex 在问你", "写测试吗？"), m);
    assert!(from.elapsed() >= Duration::from_millis(1500), "没等：{:?}", from.elapsed());
    // 这一轮做完了还停在等你决定上：notify 推来的「做完了」宿主咽下（回 NOTIFIED，钩子也不弹），到点只推压着的那一条——一件事
    // 一条。notify 和这一轮的最后一帧谁先到说不准，两种先后都试（一行里的几句，中间没人打字）：批准计划和 done 同一帧，这一帧
    // 先到；异步的提问（一边问一边干），notify 比报 done 的那一帧先到（真的 Codex 上常这样，早几毫秒）。两条的字不一样：一模一样的
    // 刚推过不再推（NOTE_SAME）
    let helper = relay::helper(&a).display().to_string();
    let done = r#"{"type":"agent-turn-complete","cwd":"/x/work","last-assistant-message":null}"#;
    let hook = format!("{helper} remote-hook --codex {done}");
    for (order, line, back, title, body) in [
        (
            "这一帧先到",
            format!("note done Plan mode prompt: Implement this plan? ;; run {hook}"),
            "<ran 0>",
            "Codex 等你批准计划",
            r"Implement this plan\?",
        ),
        (
            "notify 先到",
            format!("osc Question: 换个库吗？ ;; spawn {hook} ;; sleep 0.2 ;; state done"),
            "<state>",
            "Codex 在问你",
            "换个库吗？",
        ),
    ] {
        said(&mut h, "state working", "<state>");
        let dm = v.mark();
        said(&mut h, &line, back);
        v.expect_since(&osc(title, body), dm);
        let shown = String::from_utf8_lossy(&v.out()[dm..]).to_string();
        assert!(!shown.contains("notify;Codex 做完了"), "{order}：停在等你决定上还推了「做完了」：{shown:?}");
        assert!(!popped().contains("[Codex 做完了]"), "{order}：停在等你决定上钩子还弹了「做完了」：{}", popped());
    }
    // 没压着什么的一轮做完了：等一会儿（DONE_SETTLE）照推「做完了」，这台 Mac 上钩子自己弹
    said(&mut h, "state working", "<state>");
    let dm = v.mark();
    said(&mut h, &format!("state done ;; run {helper} remote-hook --codex {done}"), "<ran 0>");
    v.expect_since(&osc("Codex 做完了", "这一轮做完了"), dm);
    if mac {
        wait_for("这台 Mac 上弹了「Codex 做完了」", WAIT, || popped().contains("[Codex 做完了]"));
    }
    // 这台 Mac 上不弹的时候：到点了照样推，原来的序列这时才插给启动它的终端（它认得的话自己会提醒）
    fsx::write(a.cca.join("config.json"), r#"{"popup": false}"#);
    said(&mut h, "state working", "<state>");
    let at = said(&mut h, "osc Approval requested: ls", "<osc>");
    said(&mut h, "state blocked", "<state>");
    assert!(!has(&h.out()[at..], "\x1b]9;"), "压着的时候不给启动它的终端");
    v.expect_since(&osc("Codex 要你确认", "运行：ls"), m);
    h.expect_since(r"\x1b\]9;Approval requested: ls\x07", at);
    h.send("exit 0\n");
    assert_eq!((h.wait(), v.wait()), (0, 0));
    let seen = fx.sniff.snapshot();
    for word in ["rm -rf build", "Implement this plan", "写测试吗", "换个库吗", "Codex"] {
        assert!(!has(&seen, word), "服务器看得到通知里的字：{word}");
    }
}

fn what_the_other_side_may_do(t: &mut Ctx) {
    let (fx, a, mut b, asked) = client_fx(t);
    let (_code, pid) = pair(&a, &b);
    let pid = pid.as_str();
    let mut h = session(&a);
    let sid = asked.listed(&b, "列出会话")[0][..8].to_string();
    let sid = sid.as_str();
    let mut v = relay::term(&b, &["remote-attach", sid]);
    v.expect("<ready 24 80");
    v.send("say before\n");
    h.expect("<before>");

    // 改成只让看：正操作着的那一处被断开。它自己重新接上，这回是只看（说一句），按键到不了会话
    assert_eq!(a.ok(&["remote-allow", "laptop", "view"]), "laptop\n");
    let mark = v.mark();
    v.expect_in("连接断了，正在重新接上", secs(20), mark);
    v.expect_in("「box」现在只让这台机器看这个会话，不能操作", secs(40), mark);
    v.expect_since("<before>", mark); // 接上以后的回放
    let rows = wait_for("列表里说只能看", secs(30), || {
        let rows: Vec<String> = asked.far(&b).into_iter().filter(|r| r.contains("只能看")).collect();
        Some(rows).filter(|rows| !rows.is_empty())
    });
    assert!(rows[0].contains("在「box」上，只能看"), "{rows:?}");
    let mark = h.mark();
    v.send("say sneaky\n");
    h.send("say from-the-box\n");
    v.expect("<from-the-box>");
    assert!(!has(&h.out()[mark..], "sneaky"));
    assert!(a.run(&["remote-peers"]).out.contains("对方只能看这台机器的会话"));
    // 按键送不过去了：Ctrl+C 是退出（退出码 70，会话接着运行）
    v.send(b"\x03");
    assert_eq!(v.wait(), 70);
    v.expect("已断开，会话还在运行");
    // 新接入的一开始就说
    let mut v = relay::term(&b, &["remote-attach", sid]);
    v.expect(r"「box」只让这台机器看这个会话，不能操作（按 Ctrl\+C 退出）");
    v.expect("<from-the-box>");
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);

    // 不让接入了：断开，对方的列表里没有这个会话了，也接不上。正接着的那一处试一阵（这里调成 3 秒）以后说没接上
    b.env.insert("CCA_REMOTE_RETRY".to_string(), "3".to_string());
    let mut v = relay::term(&b, &["remote-attach", "-r", sid]);
    v.expect("<from-the-box>");
    b.env.remove("CCA_REMOTE_RETRY");
    assert_eq!(a.ok(&["remote-allow", &pid[..6], "none"]), "laptop\n");
    assert_eq!(v.wait_in(secs(30)), 68);
    v.expect("连接断了，正在重新接上");
    v.expect("没重新接上：那台机器上(现在|已经)没有这个会话");
    wait_for("会话从 laptop 的列表里消失", secs(30), || asked.far(&b).is_empty());
    assert_eq!(b.run(&["remote-attach", sid]).code, 65);
    // 再让：又看得到、能操作
    a.ok(&["remote-allow", "laptop", "control"]);
    asked.listed(&b, "又列出来了");
    let mut v = relay::term(&b, &["remote-attach", sid]);
    v.expect("<from-the-box>");
    v.send("say back-again\n");
    h.expect("<back-again>");
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);

    // 取消配对（laptop 这边）：密钥删掉、告诉服务器；box 那边看得出对方取消了，会话不再给它
    assert_eq!(b.run(&["remote-unpair", "box"]).out, "box\n");
    assert_eq!((relay::peers(&b), relay::secret(&b, pid), fx.edges()), (obj! {}, None, obj! {}));
    assert!(a.run(&["remote-peers", "--check"]).out.contains("（对方已经取消了配对：cca remote unpair 把它删掉）"));
    assert_eq!(asked.far(&b), no_rows());
    let r = b.run(&["remote-unpair", "box"]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("没有叫「box」的配对"), "{}", r.err);
    // cca restore 用的：全部取消，密钥都删掉
    assert_eq!(a.ok(&["remote-forget"]), "");
    assert_eq!((relay::peers(&a), relay::secret(&a, pid)), (obj! {}, None));
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
}

/// 另一头是照文档独立实现的那一份：能和 cca 配对、握手、收发；宿主那头的规矩不靠接入方自觉（只让看的改不了窗口大小、结束不了会话、定不了评审的意见）
fn the_other_implementation_and_what_the_host_enforces(t: &mut Ctx) {
    let (fx, a, b, _asked) = client_fx(t);
    let other = fx.device("other");
    fx.machines(&[&a, &b, &other]);
    let mut peer = SpecPeer::new(&fx, &other);
    let mut p = Popen::spawn(&mut relay::helper_cmd(&a, &["remote-pair-show"]));
    let line = p.out_line();
    peer.join(line.split_whitespace().nth(1).expect("配对码"));
    let (rc, out, said) = p.communicate(secs(60));
    assert_eq!((rc, out.as_str()), (0, "peer other\n"), "{said}");
    assert_eq!(relay::secret(&a, &peer.pid), Some(crypto::hex(&peer.p)));

    let mut h = session(&a);
    let found = wait_for("会话的说明", secs(30), || Some(peer.sessions()).filter(|found| !found.is_empty()));
    assert_eq!(found.len(), 1, "{found:?}");
    let s = &found[0];
    assert_eq!(
        (s["machine"].str() != "", cols(s, &["tool", "name", "cwd", "access"])),
        (true, list!["claude", "alice", "~/work", "control"])
    );
    assert!(!json::dumps(s, &Style::default()).contains("example.com"), "账号只给短名字");
    assert_eq!(s["end"], Value::from(true), "终端里起的会话：能操作的那一头也结束得了（ends_from_the_other_machine）");
    let sid = s["sid"].str();
    let hello = frame(HELLO, &[1, 0, 0, 80, 0, 24]);

    // 握手过了才有输出；按键到会话里；能操作的也能改窗口大小（取都画得下的）。还没说 HELLO 就要结束会话（0x07）的不转（能操作的
    // 说过 HELLO 以后才转：ends_from_the_other_machine），会话照常
    let (sock, ch) = peer.attach(sid);
    let mut r = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(0x07, b""));
    r.send(&hello);
    r.until(|out| has(out, "<ready 24 80"));
    r.send(&frame(INPUT, b"say from-the-other-implementation\n"));
    h.expect("<from-the-other-implementation>");
    r.until(|out| has(out, "<from-the-other-implementation>"));
    r.send(&frame(RESIZE, &[0, 70, 0, 20]));
    h.expect("<size 20 70>");
    r.send(&frame(RESIZE, &[0, 80, 0, 24]));
    h.expect("<size 24 80>");
    // 宿主的状态（里面有账号的邮箱、完整的路径、进程号）：问了不替它转，宿主自己发的欢迎帧也不转——到接入方的只有输出和接上时说的
    // 内容简介（还没有：空的）
    r.send(&frame(0x06, b""));
    // 再说一遍 HELLO 也不转
    r.send(&frame(HELLO, &[1, 0, 0, 80, 0, 24]));
    // 会话的内容简介（0x0b：会话里的程序告诉宿主的，Codex 的 notify、Antigravity 的状态栏命令）：别的机器上发了也不转
    r.send(&frame(0x0b, "接入方改的内容简介".as_bytes()));
    r.send(&frame(INPUT, b"say after-status\n"));
    r.until(|out| has(out, "<after-status>"));
    assert_eq!(r.kinds, BTreeSet::from([OUTPUT, TOPIC]));
    assert_eq!(r.frame_of(TOPIC), b"", "接上时说一次现在的内容简介：还没有");
    assert!(r.frames.is_empty(), "只说了一次（再说的 HELLO 不转）：{:?}", r.frames);
    let mine = parsed(&a.ok(&["remote-list", "--json", "--local"]));
    assert_eq!(only(&mine["sessions"])["topic"], Value::Null, "接入方改不了会话的内容简介");
    // 内容简介变了（Claude Code 写在终端标题里的）：接着的马上知道（会话的说明里的要等转接那头再报一次）
    let at = h.mark();
    h.send("title ✳ 修 登录\n");
    h.expect_since("<title>", at);
    assert_eq!(r.frame_of(TOPIC), "修 登录".as_bytes());
    // 远程会话里并行评审的按钮（REVIEW_SET）：能操作的转给宿主，宿主回 REVIEWED（这个会话没开评审：2）
    r.send(&frame(REVIEW_SET, br#"{"send":true,"ids":[1]}"#));
    r.send(&frame(INPUT, b"say after-review\n"));
    r.until(|out| has(out, "<after-review>"));
    assert_eq!(r.frame_of(REVIEWED), [2], "没开评审");
    let work = relay::work(&a);
    for word in ["example.com", work.to_str().expect("临时目录的路径是 UTF-8"), "\"pid\""] {
        assert!(!has(&r.raw, word), "{word}");
    }
    // 改过的记录、重放的记录：宿主那头马上断开，不往会话里送
    let mut rec = r.ch.seal(&frame(INPUT, b"say tampered\n"));
    rec[12] ^= 1;
    let mark = h.mark();
    sendall(&mut r.s, &rec);
    read_all(&mut r.s); // 到宿主那头把连接关上为止
    drop(r);
    h.send("say host-still-fine\n");
    h.expect("<host-still-fine>");
    assert!(!has(&h.out()[mark..], "tampered"));

    // 没有配对密钥的（服务器自己、偷了设备在 Team 里的密钥的人）：接入方那头看得出宿主的证明不对；
    // 硬着头皮发一个证明过去，宿主不认、什么都不给
    let (mut sock, ch) = peer.attach_with(sid, &crypto::random(32));
    assert!(ch.is_none());
    sendall(&mut sock, &[&b"CR\x03"[..], &crypto::random(32)].concat());
    assert_eq!(read_all(&mut sock), b"");
    drop(sock);

    // 只让看：接入方不守规矩（HELLO 里不说只看、报一个很小的窗口、照发按键、改窗口大小、要结束会话）也没用：按键到不了会话，
    // 会话的窗口大小不跟着它变（接入时让客户端重画的那一下是 23 行再回到 24 行），会话照常（最后是它自己退出的 3，不是被 SIGHUP 结束的 129）
    a.ok(&["remote-allow", "other", "view"]);
    wait_for("说明里改成只看", secs(30), || peer.sessions().iter().any(|s| s["access"].str() == "view"));
    let mark = h.mark();
    let (sock, ch) = peer.attach(sid);
    let mut r = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 20, 0, 5]));
    r.until(|out| has(out, "<host-still-fine>"));
    r.send(&frame(INPUT, b"say forced-input\n"));
    r.send(&frame(RESIZE, &[0, 2, 0, 2]));
    r.send(&frame(0x07, b""));
    r.send(&frame(REVIEW_SET, br#"{"send":false}"#));
    h.send("say host-typed\n");
    r.until(|out| has(out, "<host-typed>"));
    h.expect_since("<host-typed>", mark);
    assert!(!has(&h.out()[mark..], "forced-input"));
    let sizes = regex::bytes::Regex::new(r"(?-u)<size (\d+ \d+)>").expect("正则");
    for size in sizes.captures_iter(&h.out()[mark..]) {
        assert!([&b"23 80"[..], b"24 80"].contains(&&size[1]), "{:?}", String::from_utf8_lossy(&size[1]));
    }
    assert!(a.run(&["remote-list", "--local"]).out.contains("另有 1 处接入"));
    // 会话结束：接入方收到退出码，连接由宿主那头关上
    h.send("exit 3\n");
    assert_eq!(h.wait(), 3, "只让看的要结束会话不算：会话照常，最后是它自己退出的");
    assert!(has(r.until(|out| has(out, "<EXIT")), "<EXIT 3>"));
    assert_eq!(r.kinds, BTreeSet::from([OUTPUT, TOPIC, EXIT]), "只看的定评审的意见（REVIEW_SET）不转：没有 REVIEWED");
    assert_eq!(r.frame_of(TOPIC), "修 登录".as_bytes(), "只看的也知道内容简介（会话的说明里本来就给了它）");
}

/// dir 里的文件名（没有这个目录：空的）
fn pastes(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|it| it.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    names.sort();
    names
}

/// 改名、贴图片（server/README.md「两头之间的通道」的 RENAME、IMAGE；docs/dev/remote.md「会话的别名」「贴图片」）：laptop 上 `cca remote rename`
/// 改 box 上的会话的别名，box 的列表马上照它，laptop 的等转接进程再报一次说明，服务器看不到它；照文档另写的接入方改名、贴图片：宿主存进
/// ~/.cca/remote/paste/（只有自己能读）、把路径当成粘贴敲给会话里的程序（开着括号粘贴时带上标记），回 PASTED；不是图片、太大的不贴、说原因。
/// 只让看的配对：说明里没有 rename、image，硬发了也不转，改不了名、贴不了。会话结束时贴来的图片删掉
/// 别的机器上结束一个会话（`cca remote end 编号`，docs/dev/remote.md「结束一个会话」）：终端里起的会话，能操作的配对也结束得了——列表里说结束得了
/// （`can_end`），--show 只找出是哪一个（那一行写着在哪台机器上）；结束了才回来，里面的程序是被 SIGHUP 结束的（128 + 1），接着的别处收到会话结束了。
/// 只让看的：说明里没有 end，结束不了（67）；没有这个编号的、已经结束的：65
fn ends_from_the_other_machine(t: &mut Ctx) {
    let (_fx, a, b, asked) = client_fx(t);
    pair(&a, &b);
    let mut h = session(&a);
    let row = asked.listed(&b, "laptop 列出 box 上的会话").remove(0);
    let sid = row[..8].to_string();
    let local = parsed(&a.ok(&["remote-list", "--json", "--local"]));
    assert_eq!(only(&local["sessions"])["can_end"], Value::from(true), "这台机器上的总结束得了");
    let doc = parsed(&b.ok(&["remote-list", "--json"]));
    assert_eq!(
        cols(only(&doc["sessions"]), &["where", "access", "can_end"]),
        list!["peer", "control", true],
        "终端里起的会话：能操作的配对也结束得了"
    );
    // --show：只找出是哪一个（完整的编号、列表里那一行），不动它
    let r = b.run(&["remote-end", "--show", &sid.to_uppercase()]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let (full, shown) = r.out.trim_end().split_once('\t').expect("编号<TAB>那一行");
    let full = full.to_string();
    assert!(full.len() == 32 && full.starts_with(&sid), "{full}");
    assert!(shown.starts_with(&format!("{sid}  claude  alice  ~/work  ")) && shown.contains("在「box」上"), "{shown:?}");
    // 只让看：说明里没有 end，结束不了（退出码 67），会话照常
    a.ok(&["remote-allow", "laptop", "view"]);
    wait_for("laptop 那边改成只看", secs(30), || asked.far(&b).into_iter().find(|r| r.contains("只能看")));
    let r = b.run(&["remote-end", &sid]);
    assert_eq!(r.code, 67, "{}", r.err);
    assert!(r.err.contains("「box」只让这台机器看这个会话，结束不了"), "{}", r.err);
    assert_eq!(only(&parsed(&b.ok(&["remote-list", "--json"]))["sessions"])["can_end"], Value::from(false));
    h.send("say still-here\n");
    h.expect("<still-here>");
    a.ok(&["remote-allow", "laptop", "control"]);
    wait_for("laptop 那边又能操作", secs(30), || asked.far(&b).into_iter().find(|r| !r.contains("只能看")));
    let r = b.run(&["remote-end", "ffff0000"]);
    assert_eq!(r.code, 65, "{}", r.err);
    assert!(r.err.contains("没有编号以 ffff0000 开头的会话"), "{}", r.err);
    // 能操作：box 上接着的那一处收到会话结束了；laptop 的命令等它真的结束了才回来
    let mut v = relay::term(&a, &["remote-attach", &sid]);
    v.expect("<still-here>");
    let r = b.run(&["remote-end", &full]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    assert_eq!((h.wait(), v.wait()), (129, 129));
    wait_for("会话从 laptop 的列表里消失", secs(30), || asked.far(&b).is_empty().then_some(()));
    assert_eq!(b.run(&["remote-end", &full]).code, 65, "已经结束的：没有这个会话");
}

fn renames_and_images_from_the_other_machine(t: &mut Ctx) {
    let (fx, a, b, asked) = client_fx(t);
    let other = fx.device("other");
    fx.machines(&[&a, &b, &other]);
    pair(&a, &b);
    let mut h = session(&a);
    let row = asked.listed(&b, "laptop 列出 box 上的会话").remove(0);
    let sid = row[..8].to_string();
    let local_of = |key: &str| only(&parsed(&a.ok(&["remote-list", "--json", "--local"]))["sessions"])[key].clone();
    assert_eq!(
        (local_of("alias"), local_of("can_rename"), local_of("can_image")),
        (Value::Null, Value::from(true), Value::from(true)),
        "Claude Code 的会话：认改名、收图片"
    );

    // laptop 改名：经服务器接上宿主说一句（不用先 HELLO），stdout 是改好的别名（清理过：空白并成一个、去掉控制字符）
    let r = b.run(&["remote-rename", &sid, "部署\t脚本\x1b"]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "部署 脚本\n", ""));
    assert_eq!(local_of("alias"), Value::from("部署 脚本"), "box 上马上有");
    assert!(a.run(&["remote-list", "--local"]).out.starts_with(&format!("{sid}  「部署 脚本」  claude  alice  ")));
    let far =
        wait_for("laptop 看到会话的别名", secs(30), || asked.far(&b).into_iter().find(|r| r.contains("「部署 脚本」")));
    assert!(far.starts_with(&format!("{sid}  「部署 脚本」  claude  alice  ~/work  ")), "{far:?}");
    let doc = parsed(&b.ok(&["remote-list", "--json"]));
    assert_eq!(cols(only(&doc["sessions"]), &["alias", "can_rename", "can_image"]), list!["部署 脚本", true, true]);
    assert!(!has(&fx.sniff.snapshot(), "部署 脚本"), "服务器看不到别名（封在说明里）");
    // box 上去掉别名；没有这个会话的：退出码 65
    let r = a.run(&["remote-rename", &sid, ""]);
    assert_eq!((r.code, r.out.as_str()), (0, "\n"));
    assert_eq!(local_of("alias"), Value::Null);
    assert_eq!(b.run(&["remote-rename", "ffff0000", "x"]).code, 65);

    // 照文档另写的接入方（能操作）：说明里有 rename、image
    let mut peer = SpecPeer::new(&fx, &other);
    let mut p = Popen::spawn(&mut relay::helper_cmd(&a, &["remote-pair-show"]));
    let line = p.out_line();
    peer.join(line.split_whitespace().nth(1).expect("配对码"));
    assert_eq!(p.communicate(secs(60)).0, 0);
    let found = wait_for("会话的说明", secs(30), || Some(peer.sessions()).filter(|found| !found.is_empty()));
    assert_eq!(found.len(), 1, "{found:?}");
    let s = &found[0];
    assert_eq!(cols(s, &["access", "rename", "image"]), list!["control", true, true]);
    let full = s["sid"].str().to_string();
    let (sock, ch) = peer.attach(&full);
    let mut r = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(RENAME, "从另一份实现改的".as_bytes()));
    assert_eq!(r.frame_of(RENAMED), "从另一份实现改的".as_bytes(), "HELLO 以前也认");
    assert_eq!(local_of("alias"), Value::from("从另一份实现改的"));
    r.send(&frame(HELLO, &[1, 0, 0, 80, 0, 24]));
    r.until(|out| has(out, "<ready 24 80"));
    // 贴图片：拆成几帧发；宿主存好、把路径敲给程序（这里先敲了 say，回车以后程序把那一行说回来）
    let png = [&b"\x89PNG\r\n\x1a\n"[..], &[7u8; 3000][..]].concat();
    r.send(&frame(INPUT, b"say "));
    for f in relay::image_frames(&png, 1024) {
        r.send(&f);
    }
    assert_eq!(r.frame_of(PASTED), [0], "贴上了");
    r.send(&frame(INPUT, b"\n"));
    let paste_dir = a.cca.join("remote/paste");
    let said = regex::bytes::Regex::new(r"<(/[^>\x1b]+)>").expect("正则");
    let out = r.until(|out| has(out, ".png>")).to_vec();
    let path = said
        .captures_iter(&out)
        .map(|c| String::from_utf8_lossy(&c[1]).to_string())
        .find(|p| p.contains("/remote/paste/"))
        .expect("程序说回来的图片路径");
    assert!(
        path.starts_with(paste_dir.to_str().expect("UTF-8 的路径")) && path.ends_with("-1.png") && path.contains(&full[..12]),
        "{path}"
    );
    assert_eq!(fsx::read(&path), png);
    assert_eq!(fsx::mode(&path) & 0o777, 0o600);
    assert_eq!(fsx::mode(&paste_dir) & 0o777, 0o700);
    // 程序开着括号粘贴：路径前后带上标记（Claude Code、Codex 照它认出是粘贴进来的路径）
    r.send(&frame(INPUT, b"alt\n"));
    r.until(|out| has(out, "<alt>"));
    r.send(&frame(INPUT, b"say "));
    for f in relay::image_frames(&png, 64 * 1024) {
        r.send(&f);
    }
    assert_eq!(r.frame_of(PASTED), [0]);
    r.send(&frame(INPUT, b"\n"));
    r.until(|out| has(out, "-2.png\x1b[201~>"));
    assert!(has(&r.out, "<\x1b[200~/"), "{:?}", String::from_utf8_lossy(&r.out[r.out.len().saturating_sub(300)..]));
    // 不是认得的图片、太大的、半截又从别处开始的：不贴，说原因（不敲东西给程序）
    h.expect(r"-2\.png");
    let mark = h.mark();
    r.send(&relay::image_frames(b"just some text", 1024)[0]);
    assert_eq!(r.frame_of(PASTED), [2]);
    r.send(&frame(IMAGE, &[&((10u32 << 20) + 1).to_be_bytes()[..], &[0, 0, 0, 0], &png[..100]].concat()));
    assert_eq!(r.frame_of(PASTED), [1]);
    r.send(&frame(IMAGE, &[&10000u32.to_be_bytes()[..], &[0, 0, 0, 0], &png[..100]].concat()));
    r.send(&frame(IMAGE, &[&10000u32.to_be_bytes()[..], &[0, 0, 0, 7], &png[..100]].concat()));
    assert_eq!(r.frame_of(PASTED), [4]);
    r.send(&frame(INPUT, b"say after-bad-images\n"));
    h.expect("<after-bad-images>");
    assert!(!has(&h.out()[mark..], "/remote/paste/"));
    assert_eq!(pastes(&paste_dir).len(), 2, "存下的只有贴上的那两张");
    drop(r);

    // 只让看：说明里没有 rename、image；硬发了也不转（宿主没回话，别名不变，不敲东西）
    a.ok(&["remote-allow", "other", "view"]);
    let s = wait_for("说明里改成只看", secs(30), || peer.sessions().into_iter().find(|s| s["access"].str() == "view"));
    assert!(s.get("rename").is_none() && s.get("image").is_none(), "{s}");
    let (sock, ch) = peer.attach(&full);
    let mut r = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(RENAME, b"view-only"));
    r.send(&frame(HELLO, &[1, 0, 0, 80, 0, 24]));
    for f in relay::image_frames(&png, 1024) {
        r.send(&f);
    }
    let mark = h.mark();
    h.send("say host-typed\n");
    r.until(|out| has(out, "<host-typed>"));
    h.expect_since("<host-typed>", mark);
    assert_eq!(r.kinds, BTreeSet::from([OUTPUT, TOPIC]), "没有 RENAMED、PASTED");
    assert_eq!(local_of("alias"), Value::from("从另一份实现改的"));
    assert_eq!(pastes(&paste_dir).len(), 2);
    drop(r);
    let r = b.run(&["remote-rename", &sid, "x"]);
    assert_eq!(r.code, 0, "laptop 照旧能操作：{}", r.err);

    // 会话结束：贴来的图片删掉
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
    assert_eq!(pastes(&paste_dir), Vec::<String>::new());
}

/// 多账号协作的队员（无头的宿主带着 `--swarm 编号:worker:名字`，swarm/mcp.rs 的 `swarm_start` 起的那种）：会话的说明里有 `swarm`
/// （编号、领队还是队员、名字）和 `turn`（这一轮怎么样了：只有状态、时间、额度用完了没有、退出码，通知里的话不出这台机器）。宿主说
/// `TURN` 以后转接那头马上重封说明（`ALIAS_GAP`），另一台机器上 `remote list --json` 的这个会话跟着变。`SAY`（领队往会话里打一句话）、
/// `PEEK`（领队看屏幕）只在这台机器上说得了：别的机器上能操作的接入方发了，转接那头也不转
fn swarm_turns_reach_the_other_machine(t: &mut Ctx) {
    let (fx, mut a, b, asked) = client_fx(t);
    // 没有这次协作的记录（领队是谁）：别让宿主去看领队还在不在（看了就当领队不在了、结束自己）；程序退出了不用留着
    a.env.insert("CCA_SWARM_CHECK".into(), "600".into());
    a.env.insert("CCA_SWARM_LINGER".into(), "1".into());
    let other = fx.device("other");
    fx.machines(&[&a, &b, &other]);
    pair(&a, &b);
    let mut peer = SpecPeer::new(&fx, &other);
    let mut p = Popen::spawn(&mut relay::helper_cmd(&a, &["remote-pair-show"]));
    peer.join(p.out_line().split_whitespace().nth(1).expect("配对码"));
    assert_eq!(p.communicate(secs(60)).0, 0);
    let (sid, id) = ("0123456789abcdef0123456789abcdef", "fedcba9876543210");
    let client = relay::client(&a);
    let tag = format!("{id}:worker:zq-login");
    let argv =
        ["remote-host", "--headless", "--sid", sid, "--size", "80x24", "--swarm", &tag, "claude", Device::KEY, "alice", "--"];
    let mut host = Popen::spawn(relay::helper_cmd(&a, &argv).arg(&client));
    // 这台机器上接进去（会话里是假的客户端：照打进去的命令做）。有人接入时宿主让客户端重画（pty 少一行、马上改回来）：客户端起得比
    // 接入晚的话（机器忙的时候），报到时看到的是那一瞬间的 23 行，接着收到 24 行。这里不管它报到时是几行
    let mut v = relay::term(&a, &["remote-attach", &sid[..8]]);
    v.expect("<ready ");
    let far = || {
        let doc = asked.far_doc(&b);
        doc["sessions"].list().first().cloned()
    };
    let s = wait_for("laptop 看到队员", secs(30), far);
    assert_eq!(cols(&s["swarm"], &["id", "role", "name"]), list![id, "worker", "zq-login"]);
    assert_eq!(s["turn"]["state"].str(), "working", "起来时就带着领队派的活");
    let mine = only(&parsed(&a.ok(&["remote-list", "--json", "--local"]))["sessions"]).clone();
    assert_eq!((mine["swarm"].clone(), mine["turn"]["state"].str()), (s["swarm"].clone(), "working"));
    // Claude Code 的 Stop 钩子：这一轮做完了。laptop 上马上看得到（不用等内容简介那样的 10 秒）；通知里的话没写进说明
    let helper = relay::helper(&a);
    let stop = a.home.join("stop.json");
    fsx::write(&stop, r#"{"hook_event_name": "Stop", "session_id": "s-1", "last_assistant_message": "改好了 登录"}"#);
    let m = v.mark();
    v.send(format!("runin {} {} remote-hook\r", stop.display(), helper.display()));
    v.expect_since("<ran 0>", m);
    let s = wait_for("laptop 看到队员做完了", secs(30), || far().filter(|s| s["turn"]["state"].str() == "done"));
    assert!(s["turn"]["at_epoch"].as_f64().is_some() && s["turn"]["limit"] == Value::from(false), "{}", s.compact());
    // 另一台机器上能操作的接入方硬发 SAY、PEEK：转接那头不转（做完了的队员收了 SAY 会打进去，这里没有）
    let found = wait_for("other 看到队员", secs(30), || peer.sessions().first().cloned());
    assert_eq!(found["access"].str(), "control");
    let (sock, ch) = peer.attach(sid);
    let mut r = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 80, 0, 24]));
    r.until(|out| has(out, "<ran 0>"));
    let m = v.mark();
    r.send(&frame(0x0e, b"say from-afar"));
    r.send(&frame(0x0f, b""));
    r.send(&frame(INPUT, b"say after-say\r"));
    v.expect_since("<after-say>", m);
    assert!(!has(&v.out()[m..], "from-afar"), "别的机器上说的 SAY 不打进去");
    assert_eq!(only(&parsed(&a.ok(&["remote-list", "--json", "--local"]))["sessions"])["turn"]["state"].str(), "done");
    assert!(!r.kinds.contains(&0x20), "没有 SAID：{:?}", r.kinds);
    drop(r);
    // 程序退出：ended，带退出码
    v.send("exit 3\r");
    assert_eq!(v.wait(), 3);
    assert_eq!(host.wait(secs(30)), 3);
    let seen = fx.sniff.snapshot();
    assert!(!has(&seen, "改好了") && !has(&seen, "zq-login"), "服务器看得到队员的名字、通知里的话");
}

/// 能缩放的接入方（HELLO 的标志 4：iOS 上的 App，会话比它的屏幕大时缩小了画）：一接上就照它排（和它打了字一样），会话多大宿主告诉它
/// （SIZE，在回放前面）。这边的终端打了字又照这边排；它改窗口大小、滚着看、切进来不算打字，它又打了字再照它排；只看的接上不改
/// 会话的大小；全屏显示时（RESIZE 的第 5 个字节 `FILL`）照它的整个窗口排，比这边的终端大也照它，只看的说了不算；它走了，回到这边的终端的大小。
/// 说了回放要分段的（HELLO 的标志 8）收一段一段的 PAST，各照写的时候会话多大，最后一段是现在的大小；没说的照旧收一整段 OUTPUT
fn a_phone_takes_the_size_when_it_attaches(t: &mut Ctx) {
    let (fx, a, b, _asked) = client_fx(t);
    let other = fx.device("other");
    fx.machines(&[&a, &b, &other]);
    let mut peer = SpecPeer::new(&fx, &other);
    let mut p = Popen::spawn(&mut relay::helper_cmd(&a, &["remote-pair-show"]));
    let line = p.out_line();
    peer.join(line.split_whitespace().nth(1).expect("配对码"));
    let (rc, out, said) = p.communicate(secs(60));
    assert_eq!((rc, out.as_str()), (0, "peer other\n"), "{said}");
    let mut h = session(&a);
    let found = wait_for("会话的说明", secs(30), || Some(peer.sessions()).filter(|found| !found.is_empty()));
    let sid = found[0]["sid"].str();
    let re = regex::bytes::Regex::new(r"(?-u)<size (\d+ \d+)>").expect("正则");
    let sizes = |h: &Term, mark: usize| -> Vec<String> {
        re.captures_iter(&h.out()[mark..]).map(|c| String::from_utf8_lossy(&c[1]).into_owned()).collect()
    };

    // 接上：会话马上照它的窗口排（40 列 20 行），它先知道会话多大、再收回放
    let mark = h.mark();
    let (sock, ch) = peer.attach(sid);
    let mut r = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 4, 0, 40, 0, 20])); // 能缩放，窗口 40 列 20 行
    let first = r.until(|out| has(out, "<ready 24 80")).to_vec();
    assert!(first.starts_with(b"<SIZE 40 20>"), "{:?}", String::from_utf8_lossy(&first[..first.len().min(60)]));
    assert!(!has(&first, "<PAST"), "没说要分段：回放是一整段 OUTPUT");
    h.expect_since("<size 20 40>", mark);

    // 这边打了字：照这边的终端排，也告诉它
    let (mark, seen) = (h.mark(), r.out.len());
    h.send("say from-the-host\n");
    h.expect_since("<size 24 80>", mark);
    r.until(|out| has(&out[seen..], "<SIZE 80 24>"));

    // 它改了窗口大小、滚着看、切进来（滚轮、焦点进出）：都不算打字，会话不动。这边的终端回显了收到的滚轮：宿主已经看过这几帧了
    let mark = h.mark();
    r.send(&frame(RESIZE, &[0, 50, 0, 30]));
    r.send(&frame(INPUT, b"\x1b[<64;5;5M\x1b[I"));
    h.expect_since(r"(\^\[|\x1b)\[<64;5;5M", mark);
    h.send("\x15say after-the-wheel\n"); // 先清掉这一行里回显的那一截（行模式：不清的话这一行不是 say 开头）
    h.expect_since("<after-the-wheel>", mark);
    assert_eq!(sizes(&h, mark), no_rows());

    // 它又打了字（照它现在的窗口：比这边的终端高，行数取这边的）
    let (mark, seen) = (h.mark(), r.out.len());
    r.send(&frame(INPUT, b"say from-the-phone\n"));
    h.expect_since("<size 24 50>", mark);
    r.until(|out| has(&out[seen..], "<SIZE 50 24>"));

    // 只看的也接上（能缩放，窗口更小）：不改会话的大小（只有让客户端重画的那一下），宿主告诉它会话多大
    let mark = h.mark();
    let (sock, ch) = peer.attach(sid);
    let mut v = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    v.send(&frame(HELLO, &[1, 5 | 8, 0, 30, 0, 10])); // 只看、能缩放、回放要分段，窗口 30 列 10 行
    let first = v.until(|out| has(out, "<from-the-phone>")).to_vec();
    assert!(first.starts_with(b"<SIZE 50 24><PAST 80 24>"), "{:?}", String::from_utf8_lossy(&first[..first.len().min(60)]));
    // 回放照写的时候的大小分段：起来时这边的终端、手机接上、这边打字、手机打字（现在的大小）
    let past = regex::bytes::Regex::new(r"(?-u)<PAST (\d+ \d+)>").expect("正则");
    let parts: Vec<String> = past.captures_iter(&first).map(|c| String::from_utf8_lossy(&c[1]).into_owned()).collect();
    assert_eq!(parts, ["80 24", "40 20", "80 24", "50 24"], "{:?}", String::from_utf8_lossy(&first));
    // 回放都在 PAST 里（只看的接上时让客户端重画的那一下是 OUTPUT，跟在回放后面，可能和它一起读到）
    let replay: Vec<u8> = frames_in(&v.raw, PAST).iter().flat_map(|p| p.get(4..).unwrap_or_default().to_vec()).collect();
    assert!(
        has(&replay, "<ready 24 80") && has(&replay, "<from-the-phone>"),
        "回放都在 PAST 里：{:?}",
        String::from_utf8_lossy(&first)
    );
    r.send(&frame(INPUT, b"say view-synced\n"));
    h.expect_since("<view-synced>", mark);
    assert!(sizes(&h, mark).iter().all(|s| s == "23 50" || s == "24 50"), "{:?}", sizes(&h, mark));
    // 只看的说要照它排（全屏）：不算
    let mark = h.mark();
    v.send(&frame(RESIZE, &[0, 30, 0, 10, 1]));
    std::thread::sleep(Duration::from_millis(500)); // 等宿主看过这一帧（不算的话什么都不会发生，没有别的可等）
    r.send(&frame(INPUT, b"say view-fill\n"));
    h.expect_since("<view-fill>", mark);
    assert!(sizes(&h, mark).iter().all(|s| s == "23 50" || s == "24 50"), "{:?}", sizes(&h, mark));
    v.send(&frame(DETACH, b""));
    drop(v);

    // 全屏显示：照它的整个窗口排（30 行，比这边的终端高），也告诉它；这边打了字照这边的终端排，它再打字又照它；不全屏了照旧
    let (mark, seen) = (h.mark(), r.out.len());
    r.send(&frame(RESIZE, &[0, 50, 0, 30, 1]));
    h.expect_since("<size 30 50>", mark);
    r.until(|out| has(&out[seen..], "<SIZE 50 30>"));
    let mark = h.mark();
    h.send("say host-again\n");
    h.expect_since("<size 24 80>", mark);
    let mark = h.mark();
    r.send(&frame(INPUT, b"say phone-again\n"));
    h.expect_since("<size 30 50>", mark);
    let mark = h.mark();
    r.send(&frame(RESIZE, &[0, 50, 0, 30]));
    h.expect_since("<size 24 50>", mark);

    // 它走了：回到这边的终端的大小
    let mark = h.mark();
    r.send(&frame(DETACH, b""));
    h.expect_since("<size 24 80>", mark);
    drop(r);
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
}

/// 程序在会话改了大小以后问终端（Codex 每次都问光标在哪 `CSI 6n`，Antigravity 问键盘协议 `CSI ? u`；假客户端的 `asks`）：问的是主的那个终端，
/// 它的回答是终端自己说的、不是谁在那儿打字——手机一接上会话照它排，那个终端回答了也照旧照手机排。算打字的话会话马上排回电脑的大小、手机上
/// 缩得很小（4.0.6 及以前，Codex、Antigravity 的会话就是这样）。回答的是这边的终端、是别的机器上不能缩放的接入方都一样；真打了字才照它排
fn terminal_answers_are_not_typing(t: &mut Ctx) {
    let (fx, a, b, _asked) = client_fx(t);
    let other = fx.device("other");
    fx.machines(&[&a, &b, &other]);
    let mut peer = SpecPeer::new(&fx, &other);
    let mut p = Popen::spawn(&mut relay::helper_cmd(&a, &["remote-pair-show"]));
    let line = p.out_line();
    peer.join(line.split_whitespace().nth(1).expect("配对码"));
    let (rc, out, said) = p.communicate(secs(60));
    assert_eq!((rc, out.as_str()), (0, "peer other\n"), "{said}");
    let mut h = session(&a);
    let found = wait_for("会话的说明", secs(30), || Some(peer.sessions()).filter(|found| !found.is_empty()));
    let sid = found[0]["sid"].str();
    let re = regex::bytes::Regex::new(r"(?-u)<size (\d+ \d+)>").expect("正则");
    let sizes = |h: &Term, mark: usize| -> Vec<String> {
        re.captures_iter(&h.out()[mark..]).map(|c| String::from_utf8_lossy(&c[1]).into_owned()).collect()
    };
    h.send("asks\n");
    h.expect("<asks>");

    // 手机接上：会话照它排，程序问的那两句到了这边的终端（主的那个），手机没收到
    let mark = h.mark();
    let (sock, ch) = peer.attach(sid);
    let mut r = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 4, 0, 40, 0, 20])); // 能缩放，窗口 40 列 20 行
    r.until(|out| has(out, "<size 20 40>"));
    let sized = h.expect_since("<size 20 40>", mark);
    assert!(has(&h.out()[mark..], "\x1b[6n\x1b[?u"), "问的是这边的终端");
    assert!(!has(&r.out, "\x1b[6n") && !has(&r.out, "\x1b[?u"), "手机不是主的那个：没收到查询");

    // 这边的终端回答了（光标在哪、键盘协议的标志，一次写出来）：不算打字。回答到了程序那儿（行模式的终端把它回显出来：宿主已经看过这一块
    // 了），手机再打一行字——这中间宿主没说过会话改了大小，程序那儿也没再改过
    let seen = r.out.len();
    h.send(b"\x1b[20;1R\x1b[?1u");
    h.expect_since(r"(\^\[|\x1b)\[20;1R", mark);
    r.send(&frame(INPUT, b"\x15say phone-typed\n")); // 先清掉这一行里回显的那一截（行模式：不清的话这一行不是 say 开头）
    r.until(|out| has(&out[seen..], "<phone-typed>"));
    assert!(!has(&r.out[seen..], "<SIZE"), "会话的大小没变过：{:?}", String::from_utf8_lossy(&r.out[seen..]));
    h.expect_since("<phone-typed>", sized);
    assert_eq!(sizes(&h, sized), no_rows());

    // 这边真的打了字：照这边的终端排，也告诉手机
    let (mark, seen) = (h.mark(), r.out.len());
    h.send("say typed-here\n");
    h.expect_since("<size 24 80>", mark);
    r.until(|out| has(&out[seen..], "<SIZE 80 24>"));
    r.send(&frame(DETACH, b""));
    drop(r);

    // 别的机器上不能缩放的接入方（电脑上的终端，窗口比这边的大：会话的大小不变）打了字，它成了主的那个。手机再接上：会话又照手机排，
    // 程序问的到了那个接入方，它回答了也不算打字
    let (sock, ch) = peer.attach(sid);
    let mut m = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    m.send(&frame(HELLO, &[1, 0, 0, 100, 0, 30]));
    m.until(|out| has(out, "<typed-here>")); // 回放
    m.send(&frame(INPUT, b"say from-the-desk\n"));
    m.until(|out| has(out, "<from-the-desk>"));
    let (mark, seen) = (h.mark(), m.out.len());
    let (sock, ch) = peer.attach(sid);
    let mut r = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 4, 0, 40, 0, 20]));
    r.until(|out| has(out, "<size 20 40>"));
    let sized = h.expect_since("<size 20 40>", mark);
    m.until(|out| has(&out[seen..], "\x1b[6n\x1b[?u"));
    assert!(!has(&h.out()[mark..sized], "\x1b[6n\x1b[?u<size 20 40>") && !has(&r.out, "\x1b[6n"), "只问主的那个");
    m.send(&frame(INPUT, b"\x1b[20;1R\x1b[?1u"));
    m.until(|out| has(&out[seen..], "[20;1R")); // 回显
    r.send(&frame(INPUT, b"\x15say phone-again\n"));
    r.until(|out| has(out, "<phone-again>"));
    assert!(!has(&r.out, "<SIZE 80 24>"), "会话没排回电脑的大小：{:?}", String::from_utf8_lossy(&r.out));
    h.expect_since("<phone-again>", sized);
    assert_eq!(sizes(&h, sized), no_rows());

    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
}

/// 解出来的明文（[`Reader`] 的 raw）里 kind 这一种帧的内容，按到的先后
fn frames_in(raw: &[u8], kind: u8) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 5 <= raw.len() {
        let n = u32::from_be_bytes([raw[at + 1], raw[at + 2], raw[at + 3], raw[at + 4]]) as usize;
        let end = (at + 5 + n).min(raw.len());
        if raw[at] == kind {
            out.push(&raw[at + 5..end]);
        }
        at = end;
    }
    out
}

/// 连上 addr、说 hello（或者别的），读到对面关掉为止：对面回的（什么都不回就关是空的）
fn said_back(addr: &str, hello: &[u8]) -> Vec<u8> {
    let mut s = TcpStream::connect(addr).unwrap_or_else(|e| panic!("连不上 {addr}：{e}"));
    s.set_read_timeout(Some(secs(10))).expect("设读的时限");
    sendall(&mut s, hello);
    let mut back = Vec::new();
    match s.read_to_end(&mut back) {
        Ok(_) => back,
        Err(e) => panic!("{addr} 10 秒没关掉连接（{e}），已经回了 {back:?}"),
    }
}

/// 局域网直连（docs/dev/remote.md「局域网直连」）：box 的转接进程在 127.0.0.1 上开端口（CCA_REMOTE_LAN 换掉照网卡找的地址；照网卡找、
/// 防火墙的说法在辅助程序 lan.rs 的单元测试里）、写进会话的说明。照文档说话的那一头（kit::spec）和 laptop 上的 cca remote attach 都直接
/// 连过去：不问服务器要票据，后面和经服务器的一样。连上来说的不是 hello、不是允许的配对的：什么都不回就关掉（不分子进程，所以也没有
/// 「不认这个配对」那 4 个字节）；拿着配对编号一直连、握手说不完的挤不掉经服务器的接入。开关关了：十几秒内端口关掉、说明里不再写，
/// 照旧经服务器。这台 Mac 开着防火墙时不开
fn lan_direct(t: &mut Ctx) {
    let (fx, mut a, b, _asked) = client_fx(t);
    let other = fx.device("other");
    fx.machines(&[&a, &b, &other]);
    a.env.insert("CCA_REMOTE_LAN".to_string(), "127.0.0.1".to_string());
    let fw_log = a.home.join("fw.log");
    let firewall = |state: u8| {
        format!(
            "echo \"$*\" >> {}\necho 'Firewall is {}. (State = {state})'\n",
            fw_log.display(),
            if state == 0 { "disabled" } else { "enabled" }
        )
    };
    a.fake("socketfilterfw", &firewall(0));
    pair(&a, &b);
    let mut peer = SpecPeer::new(&fx, &other);
    let mut p = Popen::spawn(&mut relay::helper_cmd(&a, &["remote-pair-show"]));
    let line = p.out_line();
    peer.join(line.split_whitespace().nth(1).expect("配对码"));
    let (rc, out, said) = p.communicate(secs(60));
    assert_eq!((rc, out.as_str()), (0, "peer other\n"), "{said}");
    let mut h = session(&a);
    let doc = wait_for("说明里有局域网的地址", secs(30), || peer.sessions().into_iter().find(|d| d.get("lan").is_some()));
    let sid = doc["sid"].str().to_string();
    let lan: Vec<&str> = doc["lan"].list().iter().map(Value::str).collect();
    assert_eq!(lan.len(), 1, "{doc}");
    let addr = lan[0].to_string();
    assert!(matches(r"^127\.0\.0\.1:[0-9]+$", &addr), "{addr}");
    if cfg!(target_os = "macos") {
        assert_eq!(fsx::read_text(&fw_log), "--getglobalstate\n", "开端口以前问过防火墙");
    }

    // 照文档说话的那一头直接连过去：握手、帧和经服务器的一样
    let (sock, ch) = peer.attach_direct(&addr, &sid);
    let mut r = Reader::new(sock, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 80, 0, 24]));
    r.until(|out| has(out, "<ready 24 80"));
    h.send("say lan-spec\n");
    r.until(|out| has(out, "<lan-spec>"));
    r.send(&frame(DETACH, b""));
    drop(r);

    // laptop 上的 cca remote attach：先直接连，连上了说一句；不问服务器要票据
    let mut v = relay::term(&b, &["remote-attach", &sid[..8]]);
    v.expect("在同一个局域网里：直接连上了");
    v.expect("<ready 24 80");
    h.send("say lan-cli\n");
    v.expect("<lan-cli>");
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);
    assert_eq!(b.sent(Some("relay_attach")), no_values(), "没经服务器");

    // 不是 hello 的、不认识的配对说的 hello：什么都不回就关掉（不分子进程：分了的话子进程会回「不认这个配对」的 4 个字节）
    assert_eq!(said_back(&addr, b"GET / HTTP/1.1\r\nHost: x\r\n\r\n"), b"");
    let stranger = spec::Channel::new("viewer", &[3u8; 32], &"cd".repeat(16), &sid, a.fp(), other.fp()).hello();
    assert_eq!(said_back(&addr, &stranger), b"");
    let mut half = TcpStream::connect(&addr).expect("连上");
    sendall(&mut half, &stranger[..20]);

    // 拿着允许接入的配对编号连上来、握手说不完的（同一个局域网里有人偷看到了配对编号）：10 秒里最多为直接连上来的分出 4 个子进程，
    // 多的什么都不回就关掉；分出的最多等 5 秒（一个字节一个字节慢慢说也一样），这期间不占经服务器接入的名额：经服务器照样接得上
    let (forked, refused): (Vec<_>, Vec<_>) =
        (0..6).map(|_| peer.hello_direct(&addr, &sid)).partition(|(_, back)| back.len() == 68);
    let lens: Vec<usize> = refused.iter().map(|(_, back)| back.len()).collect();
    assert!((1..=4).contains(&forked.len()) && lens.iter().all(|n| *n == 0), "分出了 {} 个，别的回了 {lens:?}", forked.len());
    let drips: Vec<_> = forked
        .into_iter()
        .map(|(mut s, _)| {
            std::thread::spawn(move || {
                let t0 = Instant::now();
                s.set_read_timeout(Some(secs(1))).expect("设读的时限");
                let mut buf = [0u8; 16];
                while t0.elapsed() < secs(15) {
                    let _ = s.write(b"x");
                    match s.read(&mut buf) {
                        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                        _ => return Some(t0.elapsed()),
                    }
                }
                None
            })
        })
        .collect();
    let mut v = relay::term(&b, &["remote-attach", &sid[..8]]);
    v.expect("<ready 24 80");
    h.send("say past-the-crowd\n");
    v.expect("<past-the-crowd>");
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);
    assert!(!has(v.out(), "直接连上了"), "局域网里的名额用完了，经服务器");
    assert_eq!(b.sent(Some("relay_attach")).len(), 1, "经服务器");
    for d in drips {
        let closed = d.join().expect("慢慢说的那一头");
        assert!(closed.is_some_and(|t| t < secs(9)), "一个字节一个字节慢慢说的，宿主 5 秒左右就不等了：{closed:?}");
    }

    // 开关关了：端口关掉、说明里不再写；照旧经服务器
    a.ok(&["remote-set", "lan", "off"]);
    wait_for("说明里没有局域网的地址了", secs(30), || {
        peer.sessions().iter().all(|d| d.get("lan").is_none()).then_some(())
    });
    assert!(TcpStream::connect(&addr).is_err(), "端口关了");
    let mut v = relay::term(&b, &["remote-attach", &sid[..8]]);
    v.expect("<ready 24 80");
    h.send("say via-relay\n");
    v.expect("<via-relay>");
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);
    assert!(!has(v.out(), "直接连上了"));
    assert_eq!(b.sent(Some("relay_attach")).len(), 2, "经服务器");

    // 这台 Mac 开着防火墙：开关开着也不开端口（问过防火墙）
    if cfg!(target_os = "macos") {
        a.fake("socketfilterfw", &firewall(1));
        a.ok(&["remote-set", "lan", "on"]);
        wait_for("又问了防火墙", secs(30), || (fsx::read_text(&fw_log).lines().count() >= 2).then_some(()));
        std::thread::sleep(Duration::from_secs(2)); // 问完以后要是开了端口，说明一两秒内会再说一遍
        assert!(peer.sessions().iter().all(|d| d.get("lan").is_none()), "{:?}", peer.sessions());
    }
    drop(half);
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
}

fn the_link_process_is_killed(t: &mut Ctx) {
    let (_fx, a, b, asked) = client_fx(t);
    pair(&a, &b);
    let mut h = session(&a);
    let sid = asked.listed(&b, "列出会话")[0][..8].to_string();
    let sid = sid.as_str();
    let mut v = relay::term(&b, &["remote-attach", sid]);
    v.expect("<ready 24 80");
    let pattern = format!("remote-link {sid}");
    let links = relay::pgrep(&pattern);
    assert_eq!(links.len(), 2, "转接进程，和它为这个接入方分出来的那一个");
    // 父进程不在这两个里的那个
    let link = *links.iter().min_by_key(|pid| links.contains(&parent_of(**pid))).expect("两个里的一个");
    kill9(link);
    // 没人管着的那个子进程自己走（不然配对表变了它也照转）：接入方那头断开，说一句、自己接着试；会话不受影响
    let mark = v.mark();
    v.expect_in("连接断了，正在重新接上", secs(20), mark);
    wait_for("子进程都走了", secs(20), || relay::pgrep(&pattern).len() <= 1);
    h.send("say link-was-killed\n");
    h.expect("<link-was-killed>");
    v.send("say typed-while-cut-off\n"); // 断着的时候敲的不攒着：接上以后不会迟到
                                         // 宿主过一会儿再起一个转接进程：接入方自己接上了，断着的时候那边的输出在回放里，又能操作
    v.expect_in("还没接上：那台机器暂时没连着服务器。接着试…", secs(30), mark);
    v.expect_in("<link-was-killed>", secs(90), mark);
    v.send("say back-again\n");
    h.expect("<back-again>");
    assert!(!has(h.out(), "typed-while-cut-off"));
    v.send("exit 0\n");
    assert_eq!((h.wait(), v.wait()), (0, 0));
}

fn the_server_restarts_and_the_session_ends_meanwhile(t: &mut Ctx) {
    let (mut fx, a, mut b, asked) = client_fx(t);
    pair(&a, &b);
    let mut h = session(&a);
    let sid = asked.listed(&b, "列出会话")[0][..8].to_string();
    let sid = sid.as_str();
    let mut v = relay::term(&b, &["remote-attach", sid]);
    v.expect("<ready 24 80");
    v.send("alt\n"); // 会话打开了备用屏幕、藏了光标、开了括号粘贴
    v.expect("<alt>");
    // 服务器重启（两头的连接都断了）：等的时候先把会话在这个终端上打开的模式关掉再说话；两头各自连回来，自己接上，
    // 模式由那边照新接入的补上
    let port = fx.srv.port;
    let restart = |fx: &mut Base| fx.srv = RelayServer::start(&fx.d, &RelayOpts::new().sniff(&fx.sniff).port(port));
    let mark = v.mark();
    fx.srv.stop();
    v.expect_in("连接断了，正在重新接上", secs(20), mark);
    let cut = v.out()[mark..].to_vec();
    let (modes_off, said) =
        (term::find(&cut, b"\x1b[?1049l").expect("退出备用屏幕"), term::find(&cut, "连接断了").expect("说了连接断了"));
    assert!(modes_off < said);
    assert!(has(&cut, b"\x1b[?2004l"));
    restart(&mut fx);
    let again = v.expect_in(r"\x1b\[\?1049h", secs(90), mark + cut.len());
    v.send("say after-the-restart\n");
    h.expect("<after-the-restart>");
    v.expect_since("<after-the-restart>", again);

    // 等的时候按 Ctrl+C 是不等了：断开，退出码 70（会话接着运行；断开的键走的是同一处，Keys 的单元测试里有）
    fx.srv.stop();
    v.expect_in(r"连接断了，正在重新接上…（不等了：按 Ctrl\+C）", secs(20), again);
    v.send(b"\x03");
    assert_eq!(v.wait(), 70);
    v.expect("已断开，会话还在运行");
    // 断着的时候会话结束了：服务器回来以后说没有这个会话了，试一阵（这里调成 10 秒：第 1、3、7、15 秒各试一次，
    // 机器慢的时候服务器晚几秒回来也赶得上最后那一次）说没接上，退出码 68
    restart(&mut fx);
    b.env.insert("CCA_REMOTE_RETRY".to_string(), "10".to_string());
    let mut attached = None;
    for _ in 0..60 {
        // 宿主那头的转接要过一阵才连回来
        let mut t = relay::term(&b, &["remote-attach", sid]);
        if shows(&mut t, "<after-the-restart>", secs(3)) {
            attached = Some(t);
            break;
        }
        drop(t);
        std::thread::sleep(secs(1)); // 再问之前隔一秒：服务器给每台设备的请求限了流
    }
    let mut v = attached.expect("服务器重启以后会话没有再登记上");
    fx.srv.stop();
    v.expect_in("连接断了，正在重新接上", secs(20), 0);
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
    restart(&mut fx); // 马上回来：最后那一次问得到它，原因是“没有这个会话”
    assert_eq!(v.wait_in(secs(60)), 68);
    v.expect("没重新接上：那台机器上(现在|已经)没有这个会话");
    assert!(String::from_utf8_lossy(v.out()).contains(&format!("cca remote attach {sid}")));
}

fn local_sessions_never_touch_the_network(t: &mut Ctx) {
    let (mut fx, a, b, _asked) = client_fx(t);
    pair(&a, &b);
    // 原来是会话起来以后才数的。转接进程是会话一起来就起的：机器忙的时候，等到这里数，它已经问过服务器了（数出来的和后面
    // 那一次一样多，用例白白失败）。在起会话之前数：查的还是“起了会话，这台设备发过请求”
    let before = a.sent(None).len();
    let mut h = session(&a);
    wait_for("转接进程连上了服务器", secs(30), || !a.sent(Some("relay_host")).is_empty());
    let n = a.sent(None).len();
    assert!(n > before);
    // 这台机器上的会话：列出来、接进去都不问服务器
    assert_eq!(splitlines(&a.run(&["remote-list", "--local"]).out).len(), 1);
    let mut v = relay::term(&a, &["remote-attach"]);
    v.expect("<ready 24 80");
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);
    assert_eq!(a.sent(None)[n..].iter().map(|r| r["op"].str().to_string()).collect::<Vec<_>>(), no_rows());
    // 服务器停了：会话照常，这台机器上照样接得进去；laptop 那边说清楚没查到
    fx.srv.stop();
    h.send("say server-is-down\n");
    h.expect("<server-is-down>");
    let mut v = relay::term(&a, &["remote-attach"]);
    v.expect("<server-is-down>");
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);
    let r = b.run(&["remote-list"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""));
    let why = format!("别的机器上的会话没查到：「测试组」的同步服务器：连不上 Team 的同步服务器（127.0.0.1:{}）", fx.srv.port);
    assert!(r.err.contains(&why), "{}", r.err);
    let doc = parsed(&a.ok(&["remote-list", "--json"])); // 给 App 的：没问到不算失败，这台机器上的照给，原因在 errors 里
    assert_eq!(
        (doc["sessions"].list().len(), rows_of(&doc["errors"], &["code"]), rows_of(&doc["peers"], &["state"])),
        (1, vec![list!["relay_unreachable"]], vec![list!["unknown"]])
    );
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
}

/// 连不上服务器、连得上入口的电脑（docs/dev/team.md「入口」；入口是真的 `cca-core team-entry`）：laptop 记着的服务器地址连不上，
/// 别的地址里有入口（team.json 的 alt）——配对、列会话、接入都经入口走，接口、数据端口两条路各自记下现在走入口（route.json），
/// 服务器自己的地址歇着；box 直接连着服务器，两台照样配得上、接得进。入口也停了：laptop 说连不上服务器，box 上的会话照常
fn a_computer_behind_an_entry(t: &mut Ctx) {
    let (fx, a, b, asked) = client_fx(t);
    let entry = Entry::start(&fx, "one", &[]);
    let (far, alt) = (fx.far_url(), entry.url());
    b.team_json(&fx.team, |t| {
        t.insert("url", far.as_str());
        t.insert("alt", list![alt.as_str()]);
    });
    let mut h = session(&a);
    let (_, pid) = pair(&a, &b);
    // 配对的请求是经入口发的：服务器自己的地址连不上、记下了，通的是入口；远程会话的连接还没试过
    let route_file = b.cca.join("teams").join(&fx.team.id).join("route.json");
    let lane = |r: &Value, k: &str| (r[k]["url"].str().to_string(), names(&r[k]["down"]));
    let through = (alt.clone(), vec![far.clone()]);
    let r = fsx::read_json(&route_file);
    assert_eq!(lane(&r, "api"), through, "{r}");
    assert!(r.get("relay").is_none(), "{r}");
    assert_eq!(fsx::mode(&route_file) & 0o777, 0o600);
    assert_eq!(names(&fx.edges()), [pid.as_str()]);
    // 列会话、接入、敲键：数据端口也经入口（服务器自己的地址上、票据里说的那个端口连不上）
    let row = asked.listed(&b, "laptop 经入口列出 box 上的会话").remove(0);
    let sid = &row[..8];
    let mut v = relay::term_sized(&b, &["remote-attach", sid], 30, 100);
    v.expect(&format!("正在接入「box」上的会话 {sid}"));
    v.expect("<ready 24 80");
    v.send("say through-the-entry\n");
    h.expect("<through-the-entry>");
    v.expect("<through-the-entry>");
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);
    let r = fsx::read_json(&route_file);
    assert_eq!((lane(&r, "api"), lane(&r, "relay")), (through.clone(), through), "{r}");
    // box 直接连着服务器、没有别的地址：什么都不记
    assert!(!a.cca.join("teams").join(&fx.team.id).join("route.json").exists());
    // 入口也停了：laptop 一个地址都连不上，说连不上服务器（说的是服务器自己的地址）；box 上的会话照常
    drop(entry);
    let r = b.run(&["remote-list"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""));
    let why = format!("别的机器上的会话没查到：「测试组」的同步服务器：连不上 Team 的同步服务器（[::1]:{}）", fx.srv.port);
    assert!(r.err.contains(&why), "{}", r.err);
    h.send("say still-here\n");
    h.expect("<still-here>");
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
}

/// 入口对数据端口说的那一行（server/README.md「入口」；另一头是 kit::spec 照文档独立写的）。照文档扮演入口，真的服务器认它：
/// 问一声回 OK，转连接的那一行后面接着就是设备自己的话（这里是数据端口的开场白）；没登记的、签名不对的、时间差太多的、随机数
/// 用过的、样子不对的各说各的原因。反过来，真的入口（`cca-core team-entry`）说的两种话照文档验得过：起来时问一声；设备连进来时
/// 报的是设备的地址，后面原样是设备发的字节、服务器回的原样给设备；连不上服务器时告诉设备一声
fn the_entry_line_by_the_spec(t: &mut Ctx) {
    let fx = Base::new(t);
    let (tid, data) = (fx.team.id.clone(), fx.srv.data_port());
    let key = spec::EntryKey::new();
    let rows = list![obj! { "key" => key.public(), "name" => "spec" }];
    let (st, j) = fx.team.admin(fx.srv.port, "team_entries", &obj! { "entries" => rows });
    assert_eq!(st, 200, "{j}");
    assert_eq!(rows_of(&j["entries"], &["id", "key", "name", "seen"]), [list![key.id(), key.public(), "spec", 0]]);
    // 对数据端口说一行（后面可以接着别的），读它回的那一行
    let said = |line: &[u8], more: &[u8]| {
        let mut s = connect(data, secs(10));
        sendall(&mut s, line);
        sendall(&mut s, more);
        String::from_utf8(read_line(&mut s)).expect("回的是 ASCII")
    };
    let now = fleet::now() as i64;
    let nonce = || crypto::token_hex(8);
    assert_eq!(said(&key.line(&tid, "ping", "0.0.0.0", now, &nonce()), b""), "CCA-ENTRY/1 OK\n");
    // 转连接的那一行服务器不回：后面是设备自己的话——数据端口的开场白，票据是编的
    let (hello, _) = spec::relay_line("view", &crypto::token_hex(16), &[7u8; 32]);
    assert_eq!(said(&key.line(&tid, "pipe", "192.0.2.7", now, &nonce()), &hello), "CCA-RELAY/1 ERR ticket\n");
    let again = key.line(&tid, "ping", "0.0.0.0", now, &nonce());
    assert_eq!((said(&again, b""), said(&again, b"")), ("CCA-ENTRY/1 OK\n".to_string(), "CCA-ENTRY/1 ERR replay\n".to_string()));
    let stranger = spec::EntryKey::new();
    for (line, why) in [
        (stranger.line(&tid, "ping", "0.0.0.0", now, &nonce()), "unknown"),
        (key.line(&"0".repeat(32), "ping", "0.0.0.0", now, &nonce()), "denied"),
        (key.line(&tid, "ping", "0.0.0.0", now - 3600, &nonce()), "clock"),
        (b"CCA-ENTRY/1 ping who\n".to_vec(), "bad"),
    ] {
        assert_eq!(said(&line, b""), format!("CCA-ENTRY/1 ERR {why}\n"));
    }
    // 服务器记着这个入口最近一次连上来是什么时候（只看名单：不带 entries）
    let (st, j) = fx.team.admin(fx.srv.port, "team_entries", &Value::Null);
    assert_eq!((st, j["entries"].list().len()), (200, 1), "{j}");
    assert!((j["entries"][0]["seen"].i64() - now).abs() < 60, "{j}");

    // 真的入口：转到一个假的数据端口（这里的一个监听的套接字），它说的话照文档验
    let up = TcpListener::bind("127.0.0.1:0").expect("听一个端口");
    up.set_nonblocking(true).expect("监听的套接字设成不等的");
    let accept = |what: &str| {
        let s = wait_for(what, WAIT, || up.accept().ok()).0;
        s.set_nonblocking(false).expect("接到的连接设成等着读的");
        s.set_read_timeout(Some(secs(10))).expect("读的时限");
        s
    };
    let real = Entry::spawn(&fx, "real", &format!("127.0.0.1:{}", up.local_addr().expect("端口").port()));
    let heard = |s: &mut TcpStream| {
        let line = String::from_utf8(read_line(s)).expect("入口说的是 ASCII");
        let open = spec::entry_open(line.trim_end_matches('\n'), &tid, &real.key);
        let (kind, ip, ts, nonce) = open.unwrap_or_else(|| panic!("入口说的那一行照文档验不过：{line:?}"));
        assert!(line.ends_with('\n') && spec::entry_open(line.trim_end(), &"0".repeat(32), &real.key).is_none(), "{line:?}");
        assert!((ts - fleet::now() as i64).abs() < 60 && matches("^[0-9a-f]{16}$", &nonce), "{line:?}");
        (kind, ip)
    };
    // 起来时问一声
    let mut s = accept("入口起来时问服务器一声");
    assert_eq!(heard(&mut s), ("ping".to_string(), "0.0.0.0".to_string()));
    sendall(&mut s, b"CCA-ENTRY/1 OK\n");
    drop(s);
    // 设备连进来：那一行报的是设备的地址，后面原样是设备发的字节；服务器回的原样给设备
    let mut dev = connect(real.port, secs(10));
    sendall(&mut dev, b"from-the-device");
    let mut s = accept("入口替设备连服务器");
    assert_eq!(heard(&mut s), ("pipe".to_string(), "127.0.0.1".to_string()));
    assert_eq!(read_exact(&mut s, 15), b"from-the-device");
    sendall(&mut s, b"from-the-server");
    assert_eq!(read_exact(&mut dev, 15), b"from-the-server");
    drop((s, dev));
    // 连不上服务器：入口自己回设备一行（设备照它换别的地址）
    drop(up);
    let mut dev = connect(real.port, secs(10));
    assert_eq!(read_line(&mut dev), b"CCA-ENTRY/1 ERR upstream\n");
}

fn pairing_errors(t: &mut Ctx) {
    let (fx, a, b, _asked) = client_fx(t);
    for bad in ["", "hello", "0000-0000-0000-000", "0000-0000-0000-0000-0"] {
        let r = b.run_with(&["remote-pair-join"], &format!("{bad}\n"), &[]);
        assert_eq!(r.code, 1, "{bad}");
        assert!(r.err.contains("配对码不对"), "{}", r.err);
    }
    assert_eq!(b.sent(None), no_values(), "样子不对的配对码不发请求");
    let r = b.run_with(&["remote-pair-join"], "0000-0000-0000-0000\n", &[]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("没有这个配对码"), "{}", r.err);
    // 自己显示的配对码自己输入：不行；配对码不能用第二次
    let mut p = Popen::spawn(&mut relay::helper_cmd(&a, &["remote-pair-show"]));
    let line = p.out_line();
    let code = format!("{}\n", line.split_whitespace().nth(1).expect("配对码"));
    let r = a.run_with(&["remote-pair-join"], &code, &[]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("这个配对码用不了"), "{}", r.err);
    assert_eq!(b.run_with(&["remote-pair-join"], &code, &[]).code, 0);
    assert_eq!(p.wait(secs(60)), 0);
    drop(p);
    let r = b.run_with(&["remote-pair-join"], &code, &[]);
    assert_eq!(r.code, 1);
    assert_eq!(relay::peers(&a).obj().len(), 1);
    // 反过来再配一次（laptop 显示）：换成新的一把密钥，以前让的照旧让，现在两边都能接入对方
    let old = names(&relay::peers(&a));
    assert_eq!(old.len(), 1, "{old:?}");
    let old = old[0].as_str();
    let (_code, pid) = pair(&b, &a);
    assert_ne!(pid, old);
    assert_eq!((relay::secret(&a, old), relay::secret(&b, old), names(&fx.edges())), (None, None, vec![pid]));
    let incoming = |dev: &Device| relay::peers(dev).obj().values().map(|p| p["incoming"].str().to_string()).collect::<Vec<_>>();
    assert_eq!((incoming(&a), incoming(&b)), (vec!["control".to_string()], vec!["control".to_string()]));
}

// ---- bash 这一层：真的 cca 脚本（仓库里的那一份），两台设备。终端里的提问用答案文件（CCA_TTY），
// 界面 App 的提问会话由 cca-test gui-session 扮演（事件文件、答案管道） ----

/// 这一组用例的准备：box、laptop 两台，都登记在服务器上
fn shell_fx(t: &mut Ctx) -> (Base, Device, Device) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("laptop"));
    fx.machines(&[&a, &b]);
    (fx, a, b)
}

fn terminal(t: &mut Ctx) {
    let (fx, a, b) = shell_fx(t);
    // 不同意就不出配对码
    let r = fx.cca_with(&a, &["remote", "pair"], Some(&["n"]), None);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("那台机器可以看和操作这台机器上开着远程会话的会话"), "{}", r.err);
    assert!(r.err.contains("已取消"), "{}", r.err);
    assert!(!r.err.contains("配对码："), "{}", r.err);
    assert_eq!(a.sent(None), no_values(), "没同意：什么都没发给服务器");
    // 同意：打印配对码、等对方；另一台输入（小写、空格也行）
    let mut p = Popen::spawn(&mut fx.cca_cmd(&a, &["remote", "pair"], &[("CCA_TTY", &fx.answers(&["y"]))]));
    let code = loop {
        let line = p.err_line();
        assert!(!line.is_empty(), "没等到配对码");
        if line.contains("配对码：") {
            break line.trim().split('：').nth(1).expect("配对码：后面是配对码").to_string();
        }
    };
    assert!(matches("^[0-9A-Z]{4}(-[0-9A-Z]{4}){3}$", &code), "{code:?}");
    let r = fx.cca_with(&b, &["remote", "join"], Some(&[&code.to_lowercase().replace('-', " ")]), None);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    assert!(r.err.contains("已经和「box」配对：这台机器可以接入它上面的会话"), "{}", r.err);
    let (rc, out, said) = p.communicate(secs(60));
    assert_eq!((rc, out.as_str()), (0, ""), "{said}");
    assert!(said.contains("已经和「laptop」配对：它可以接入这台机器上开着远程会话的会话"), "{said}");
    assert!(said.contains("cca remote allow laptop view"), "{said}");
    let left: Vec<PathBuf> = walk(&fx.d).into_iter().filter(|f| named_like(f, "cca-pair.")).collect();
    assert_eq!(left, Vec::<PathBuf>::new());
    // 看、改、取消：stdout 只有数据（peers 的行），说明都在 stderr
    let r = fx.cca(&a, &["remote", "peers"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(matches("^[0-9a-f]{8}  laptop  对方可以看和操作这台机器的会话  ", &r.out), "{:?}", r.out);
    let r = fx.cca(&a, &["remote", "allow", "laptop", "view"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    assert!(r.err.contains("「laptop」只能看这台机器上的会话"), "{}", r.err);
    let r = fx.cca(&a, &["remote", "allow", "nobody", "view"]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("没有叫「nobody」的配对"), "{}", r.err);
    let r = fx.cca(&a, &["remote"]);
    assert!(r.err.contains("配对过 1 台机器"), "{}", r.err);
    let r = fx.cca(&b, &["remote", "list", "--json"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(rows_of(&parsed(&r.out)["peers"], &["name"]), [list!["box"]]);
    let r = fx.cca(&b, &["remote", "unpair", "box"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    assert!(r.err.contains("已经取消和「box」的配对"), "{}", r.err);
    assert_eq!(fx.edges(), obj! {});
    let r = fx.cca_with(&b, &["remote", "join"], Some(&["0000-0000-0000-0000"]), None);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("没有这个配对码"), "{}", r.err);
    assert_eq!(fx.cca_with(&b, &["remote", "join"], Some(&[""]), None).code, 1);
}

fn in_the_app(t: &mut Ctx) {
    let (fx, a, b) = shell_fx(t);
    let hello = parsed(&fx.cca(&a, &["_gui", "hello"]).out);
    assert_eq!(hello.get("remote"), Some(&Value::from(1)));
    // 同意在会话里当场问；答否：按取消收场，不出配对码
    let (mut p, ev) = fx.app_session(&a, &obj! { "consent.remote_pair" => list![obj! { "v" => "n" }] }, &["remote", "pair"], &[]);
    assert_ne!(p.wait(secs(60)), 0);
    let es = relay::events(&ev);
    assert_eq!(field_of(&es, "ask", "q"), ["consent.remote_pair"]);
    assert_eq!(field_of(&es, "fail", "code"), ["cancelled"]);
    // 显示配对码的那一页上取消（App 关掉答案管道）：辅助程序跟着停下——不然它会在后台把配对做完
    let yes = obj! { "consent.remote_pair" => list![obj! { "v" => "y" }] };
    let (mut p, ev) = fx.app_session(&a, &yes, &["remote", "pair"], &["--eof-at", "remote.pair"]);
    assert_ne!(p.wait(secs(60)), 0);
    let es = relay::events(&ev);
    assert_eq!(field_of(&es, "ask", "q"), ["consent.remote_pair", "remote.pair"]);
    assert_eq!(field_of(&es, "fail", "code").last().map(String::as_str), Some("cancelled"));
    let pages: Vec<&Value> = es.iter().filter(|e| e.get("q") == Some(&Value::from("remote.pair"))).collect();
    assert_eq!(pages.len(), 1, "{pages:?}");
    let field = only(&pages[0]["fields"]);
    assert_eq!((field["kind"].str(), field["id"].str()), ("code", "code"));
    let cancelled = field["value"].str();
    // 并行跑的别的测试也起 remote-pair-show：只找这个用例的临时目录里的那个（辅助程序经设备 ~/bin 里的链接起）
    let shows_code = format!("{}/.*remote-pair-show", ere(&fx.d.to_string_lossy()));
    wait_for("辅助程序停下", secs(10), || relay::pgrep(&shows_code).is_empty());
    let t0 = Instant::now();
    let r = fx.cca_with(&b, &["remote", "join"], Some(&[cancelled]), None); // 那个配对码作废了：输进去马上知道，不用干等
    assert_ne!(r.code, 0);
    assert!(r.err.contains("没有这个配对码"), "{}", r.err);
    assert!(t0.elapsed() < secs(20), "{:?}", t0.elapsed());
    assert_eq!((relay::peers(&a), relay::peers(&b), fx.edges()), (obj! {}, obj! {}, obj! {}));
    // 配好：一页显示配对码（不用回答），另一台在它自己的会话里输入；两边各有一条结果
    let table = obj! { "consent.remote_pair" => list![obj! { "v" => "y" }], "remote.pair" => list![Value::Null] };
    let (mut p, ev) = fx.app_session(&a, &table, &["remote", "pair"], &[]);
    let code = wait_for("显示配对码的那一页", secs(30), || {
        let es = relay::events(&ev);
        let page = es.iter().find(|e| e.get("q") == Some(&Value::from("remote.pair")));
        page.map(|e| e["fields"][0]["value"].str().to_string())
    });
    assert!(matches("^[0-9A-Z]{4}(-[0-9A-Z]{4}){3}$", &code), "{code:?}");
    // 原来没有的一条：上面那个“辅助程序停下”是照这个样子找的，这里它正等着对方，得找得到——不然上面那条什么都没查
    assert!(!relay::pgrep(&shows_code).is_empty(), "照 {shows_code:?} 找不到正在等对方的辅助程序");
    let (mut p2, ev2) =
        fx.app_session(&b, &obj! { "remote.code" => list![obj! { "v" => code.as_str() }] }, &["remote", "join"], &[]);
    let codes = (p2.wait(secs(60)), p.wait(secs(60)));
    assert_eq!(codes, (0, 0), "{:?}", (p2.err_rest(), p.err_rest()));
    for (events_file, other) in [(&ev, "「laptop」"), (&ev2, "「box」")] {
        let es = relay::events(events_file);
        let results: Vec<&Value> = es.iter().filter(|e| e["ev"].str() == "result").collect();
        assert_eq!(results.len(), 1, "{results:?}");
        assert_eq!((results[0]["code"].str(), results[0]["message"].str().contains(other)), ("remote_paired", true));
    }
    let es = relay::events(&ev2);
    let asks: Vec<&Value> = es.iter().filter(|e| e["ev"].str() == "ask").collect();
    assert_eq!(asks.len(), 1, "{asks:?}");
    assert_eq!((asks[0]["q"].str(), rows_of(&asks[0]["fields"], &["kind"])), ("remote.code", vec![list!["text"]]));
    assert_eq!(fx.edges().obj().len(), 1);
    // 不用问的命令：做完有结果事件，没做成有原因
    let ev3 = fx.d.join("ev.cmd.jsonl");
    let updated = [list!["result", "remote_updated"]];
    let r = fx.cca_with(&a, &["remote", "allow", "laptop", "none"], None, Some(&ev3));
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(rows_of(&Value::from(relay::events(&ev3)), &["ev", "code"]), updated);
    let r = fx.cca_with(&a, &["remote", "allow", "nobody", "view"], None, Some(&ev3));
    assert_eq!(r.code, 1);
    let es = relay::events(&ev3);
    assert_eq!(es.len(), 1, "{es:?}");
    let fail = &es[0];
    assert_eq!(
        (fail["ev"].str(), fail["code"].str(), fail["message"].str().contains("没有叫「nobody」的配对")),
        ("fail", "error", true)
    );
    for argv in [&["remote", "on"][..], &["remote", "off"], &["remote", "unpair", "laptop"]] {
        let r = fx.cca_with(&a, argv, None, Some(&ev3));
        assert_eq!(r.code, 0, "{}", r.err);
        assert_eq!(rows_of(&Value::from(relay::events(&ev3)), &["ev", "code"]), updated, "{argv:?}");
    }
    // 配对码不对：会话里说清楚原因
    let wrong = obj! { "remote.code" => list![obj! { "v" => "0000-0000-0000-0000" }] };
    let (mut p, ev) = fx.app_session(&b, &wrong, &["remote", "join"], &[]);
    assert_ne!(p.wait(secs(60)), 0);
    let es = relay::events(&ev);
    let fails: Vec<&Value> = es.iter().filter(|e| e["ev"].str() == "fail").collect();
    assert!(fails.last().expect("有一条 fail")["message"].str().contains("没有这个配对码"), "{fails:?}");
}
