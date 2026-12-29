//! Team（cca team）：辅助程序（cca-core）这一头的建 Team、接上服务器、邀请、加入、同步配置、授权、移除、退出，对着真的服务器
//! （127.0.0.1、随机端口；辅助程序的 team-server，见 kit::server）。各台设备各一个临时 HOME（kit::fleet 的 Device）。
//! 另一头有时由 kit::spec（照 server/README.md 独立实现的那一份）扮演：两份实现封的、签的要能互相解开、验过。不联网。
//! 要 ssh-keygen、openssl、curl（和原来一样：没有就是失败，不跳过）。
//!
//! 原来是 tests/team.py。夹具（服务器、设备、假命令、会话和上报进程）在 kit::fleet、kit::pki。原来另起一个 Python 进程扮演的
//! “不是 Team 的同步服务器的 HTTPS 服务”在这里是这个进程里的一条线（NotTeam）。服务器的状态文件（state.json、team-docs.json、
//! keys.json、cost-slots.json）照原来那样直接读、直接改：两份服务器写的是同一个样子。

use kit::check::{assert_has, first_cols};
use kit::fleet::{self, ident, CliSession, Device, Server, ServerOpts, SESSION_PID, T0, WAIT};
use kit::fsx::{self, wait_for};
use kit::harness::{Ctx, Module, Need};
use kit::json::{self, Obj, Style, Value};
use kit::proc::Cmd;
use kit::py::{splitlines, truthy};
use kit::sandbox::Ran;
use kit::{case, crypto, list, mailfake, obj, pki, spec};
use regex::Regex;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::CertificateDer;
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

pub const MODULE: Module = Module {
    name: "team",
    src: include_str!("team.rs"),
    default: true,
    tests: &[
        case!(admin_local),
        case!(lifecycle),
        case!(server_level),
        case!(rename),
        case!(aliases),
        case!(alias_per_tool),
        case!(alias_migrate),
        case!(alias_lock),
        case!(alias_reset),
        case!(alias_shift),
        case!(alias_stale),
        case!(alias_priority),
        case!(dropped_accounts).needs(PS),
        case!(team_order),
        case!(mail_forwarders),
        case!(account_forwarders),
        case!(account_gmail),
        case!(default_gmail),
        case!(login_passwords),
        case!(phones),
        case!(phone_settings),
        case!(phone_program_there),
        case!(nodes),
        case!(nodes_prune),
        case!(nodes_gone),
        case!(nodes_track),
        case!(spec_admin),
        case!(records_lost_and_move),
        case!(accounts_follow),
        case!(pipelines),
        case!(agent).needs(PS),
        case!(ca_mode),
        case!(delete_plan),
        case!(invite_for_a_key),
        case!(import_mine),
        case!(config_file),
        case!(new_with_accounts),
        case!(server_lies),
        case!(co_admins),
    ],
};

/// 命令行会话摆在假的 ps 的进程表里（fleet::session）：辅助程序在 macOS 上问 ps，Linux 上读 /proc，看不到这几个用例摆的会话
const PS: &[Need] = &[Need::MacOs];

/// 一行都没有（空的 stdout 拆出来的）
const NONE: [&str; 0] = [];

// ---- 小东西 ----

/// 路径当参数用（临时目录都是 UTF-8 的）
fn path_str(path: &Path) -> &str {
    path.to_str().unwrap_or_else(|| panic!("路径不是 UTF-8：{}", path.display()))
}

/// json.dumps(v) 默认的样子（原来改 admin.json、账号表、服务器的状态文件都是这样写回去的）
fn dumps(v: &Value) -> String {
    json::dumps(v, &Style::default())
}

/// 把 v 写成一个 JSON 文件（write_text(json.dumps(v))）
fn put(path: impl AsRef<Path>, v: &Value) {
    fsx::write(path, dumps(v));
}

/// dict(base, key=value)：抄一份、换掉（或者添上）一项
fn with(base: &Value, key: &str, value: impl Into<Value>) -> Value {
    let mut o = base.obj().clone();
    o.insert(key, value);
    Value::Obj(o)
}

/// 一层层往下取到一个对象来改（a['x']['y'][…] = … 的左边）：没有这个键、不是对象就 panic
fn sub<'a>(v: &'a mut Value, path: &[&str]) -> &'a mut Obj {
    let mut cur = v;
    for key in path {
        let o = cur.as_obj_mut().unwrap_or_else(|| panic!("{key} 的上一层不是对象"));
        cur = o.get_mut(key).unwrap_or_else(|| panic!("没有 {key} 这一项"));
    }
    cur.as_obj_mut().unwrap_or_else(|| panic!("{path:?} 不是对象"))
}

/// haystack 里有 needle（assertIn）
#[track_caller]
fn assert_in(needle: &str, haystack: &str) {
    assert!(haystack.contains(needle), "没有 {needle:?}：\n{haystack}");
}

/// haystack 里没有 needle（assertNotIn）
#[track_caller]
fn assert_not_in(needle: &str, haystack: &str) {
    assert!(!haystack.contains(needle), "不该有 {needle:?}：\n{haystack}");
}

/// 对象的键，照它里面的先后（list(d)）
fn key_list(v: &Value) -> Vec<&str> {
    v.obj().keys().collect()
}

/// 对象的键、或者数组里的各个字符串，照先后（list(x)：两种都这样数）
fn items(v: &Value) -> Vec<&str> {
    match v.as_obj() {
        Some(o) => o.keys().collect(),
        None => v.list().iter().map(Value::str).collect(),
    }
}

/// 同 items，排好（sorted(x)）
fn sorted_items(v: &Value) -> Vec<&str> {
    let mut out = items(v);
    out.sort_unstable();
    out
}

/// 一行里要的那几项（(r['a'], r['b'], …)：缺一项就 panic）
fn pick(r: &Value, keys: &[&str]) -> Value {
    Value::List(keys.iter().map(|k| r[*k].clone()).collect())
}

/// 数组里的各行按某一项记成对象（{r[key]: r for r in rows}：同名的后面的盖掉前面的，位置照头一次出现的）
fn keyed(rows: &Value, key: &str) -> Value {
    let mut by = Obj::new();
    for r in rows.list() {
        by.insert(r[key].str(), r.clone());
    }
    Value::Obj(by)
}

/// 对象里的每一项换成 f 给的（{k: f(r) for k, r in by.items()}）
fn mapped(by: &Value, f: impl Fn(&Value) -> Value) -> Value {
    let mut out = Obj::new();
    for (k, r) in by.obj().iter() {
        out.insert(k, f(r));
    }
    Value::Obj(out)
}

/// 数组里头一个 r[key] 是 want 的那一行（next(r for r in rows if r[key] == want)）；没有就 panic
#[track_caller]
fn find<'a>(rows: &'a Value, key: &str, want: &str) -> &'a Value {
    let found = rows.list().iter().find(|r| r[key] == Value::from(want));
    found.unwrap_or_else(|| panic!("没有 {key} 是 {want} 的一行：{rows}"))
}

/// 目录里各项的名字，排好（sorted(p.name for p in d.iterdir())）
fn names_in(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("读 {}：{e}", dir.display()));
    let mut names: Vec<String> = entries.map(|e| e.expect("目录里的一项").file_name().to_string_lossy().into_owned()).collect();
    names.sort_unstable();
    names
}

/// 这个目录下（一层层往里）所有文件的内容接在一起，kicks.log 除外；不是 UTF-8 的字节换成替代符
fn all_text(root: &Path) -> String {
    let mut out = String::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in fs::read_dir(&dir).unwrap_or_else(|e| panic!("读 {}：{e}", dir.display())) {
            let entry = entry.expect("目录里的一项");
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                todo.push(path);
            } else if path.is_file() && entry.file_name() != "kicks.log" {
                out.push_str(&String::from_utf8_lossy(&fsx::read(&path)));
            }
        }
    }
    out
}

/// 配置里带着的节点的名字，照先后（[p['name'] for p in doc['nodes']['proxies']]）
fn proxy_names(doc: &Value) -> Vec<String> {
    doc["nodes"]["proxies"].list().iter().map(|p| p["name"].str().to_string()).collect()
}

// ---- 一份现成的 Team 配置 ----

/// 一个节点的定义（socks5，192.0.2.10，端口照名字的最后一个字母：US-A 是 1145）
fn node(name: &str) -> Value {
    let last = name.chars().last().expect("节点的名字不是空的") as u32;
    obj! { "name" => name, "type" => "socks5", "server" => "192.0.2.10", "port" => 1080 + last }
}

/// 一份现成的 Team 配置（管理员那台 admin.json 里的 config，见 load）：Claude 的 alice → US-A（别名 alice）、bob → US-B（经 US-C
/// 连出去），Codex 的 carol → US-A；各台设备经内置代理安装客户端用 US-D；节点的定义 US-A…US-E
fn config() -> Value {
    obj! {
        "accounts" => obj! {
            "claude" => obj! { "alice@example.com" => "US-A", "bob@example.com" => "US-B" },
            "codex" => obj! { "carol@example.com" => "US-A" },
            "agy" => obj! {},
        },
        "tool_aliases" => obj! { "claude" => obj! { "alice@example.com" => "alice" } },
        "aliases" => obj! {},
        "install_node" => "US-D",
        "nodes" => obj! {
            "group" => "OpenAi",
            "proxies" => list![node("US-A"), with(&node("US-B"), "dialer-proxy", "US-C"), node("US-C"), node("US-D"), node("US-E")],
        },
    }
}

// ---- 不是 Team 的同步服务器的一个 HTTPS 服务 ----

/// 不管对方问的是哪个名字，都给这一张证书。不用 kit::tlsd 的接入器：它要 rustls 读得了证书（核对证书和私钥配不配），
/// macOS 自带的 LibreSSL 出的自签证书是 v1 的，rustls 读不了——curl 不在乎这个（照公钥的指纹认），这里也就不核对
#[derive(Debug)]
struct OneCert(Arc<CertifiedKey>);

impl ResolvesServerCert for OneCert {
    fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

/// 不是 Team 的同步服务器的一个 HTTPS 服务：什么请求都回 404（像 3.6.0 以前维护者的服务器、别的网站）。在这个进程里的一条线上
/// 一条条地接；丢掉它就停
struct NotTeam {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl NotTeam {
    /// 拿这张证书和私钥（PEM 文件）在 127.0.0.1 上随便一个端口起来
    fn start(cert: &Path, key: &Path) -> NotTeam {
        let certs: Vec<CertificateDer<'static>> =
            CertificateDer::pem_slice_iter(&fsx::read(cert)).collect::<Result<_, _>>().expect("证书读得出来");
        let key = kit::tlsd::private_key(&fsx::read(key)).expect("私钥读得出来");
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let key = provider.key_provider.load_private_key(key).expect("私钥用得了");
        let cfg = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("TLS 的版本")
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(OneCert(Arc::new(CertifiedKey::new(certs, key)))));
        let cfg = Arc::new(cfg);
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("绑端口");
        let port = listener.local_addr().expect("绑上的端口").port();
        // 不等在 accept 上：隔一会儿看一眼该不该停（停的时候不用靠再连一次把它叫醒）
        listener.set_nonblocking(true).expect("监听的端口改成不等");
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let thread = std::thread::spawn(move || {
            while !stopping.load(Ordering::SeqCst) {
                match listener.accept() {
                    // 握不成、对方中途断开的不管
                    Ok((sock, _)) => drop(not_found(&cfg, sock)),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(10)),
                    Err(_) => break,
                }
            }
        });
        NotTeam { port, stop, thread: Some(thread) }
    }
}

impl Drop for NotTeam {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// 一条连接：握手，读完一个请求（头和 Content-Length 说的那么长的内容），回 404 和一小段 JSON，关上
/// （HTTP/1.0，一条连接一个请求：原来的 http.server 就是这样）
fn not_found(cfg: &Arc<ServerConfig>, mut sock: TcpStream) -> io::Result<()> {
    let limit = Some(Duration::from_secs(10));
    // 接进来的连接在 macOS 上跟着监听的那个也是不等的：改回等着读写（有时限）
    sock.set_nonblocking(false)?;
    sock.set_read_timeout(limit)?;
    sock.set_write_timeout(limit)?;
    let mut conn = ServerConnection::new(cfg.clone()).map_err(io::Error::other)?;
    while conn.is_handshaking() {
        conn.complete_io(&mut sock)?;
    }
    let mut tls = StreamOwned::new(conn, sock);
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        let n = tls.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_ascii_lowercase();
    let length: usize =
        head.lines().find_map(|line| line.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    while buf.len() < head_end + length {
        let n = tls.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = br#"{"error":"not_found"}"#;
    write!(tls, "HTTP/1.0 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len())?;
    tls.write_all(body)?;
    tls.conn.send_close_notify();
    tls.flush()
}

// ---- 每个用例的夹具 ----

/// 一个用例的临时目录：各台设备的 HOME、各台服务器的目录、现生成的密钥都建在里面
struct Fx {
    d: PathBuf,
}

fn fx(t: &mut Ctx) -> Fx {
    Fx { d: t.tmp("cca-team-cli-") }
}

impl Fx {
    /// 一台设备（账号表是空的）
    fn device(&self, name: &str) -> Device {
        Device::new(&self.d.join(name), name, &obj! {})
    }

    /// 手机接着的那台 Mac：这台设备上假的 ssh 就是它，在它自己的 HOME 里跑收到的命令（和 sshd 一样交给 sh），`~/.config/swipt x/` 下面一台手机一个
    /// 配置目录（iPhone-SE3-1、iPhone-SE3-11）。没让它只认记下了的主机密钥时，第一次连上像真的 ssh 一样说一声记下了。返回 ssh 的记录
    fn phone_mac(&self, dev: &Device) -> PathBuf {
        let mac = self.d.join("phone-mac");
        for (i, name) in ["iPhone-SE3-1", "iPhone-SE3-11"].iter().enumerate() {
            let at = mac.join(format!(".config/swipt x/{i}/swipt"));
            fs::create_dir_all(&at).expect("建得了");
            fsx::write(at.join("devices.json"), format!(r#"{{"{name}": "http://PHONE-TOKEN-{i}@192.0.2.9{i}:8080"}}"#));
        }
        let log = self.d.join("ssh.log");
        dev.fake(
            "ssh",
            &format!(
                "printf '%s\\n' \"$*\" >> '{log}'\nfor last; do :; done\n\
                 case \"$*\" in *StrictHostKeyChecking=accept-new*) [ -e '{log}.known' ] || {{ : > '{log}.known'; \
                 echo \"Warning: Permanently added '192.0.2.22' (ED25519) to the list of known hosts.\" >&2; }} ;; esac\n\
                 HOME='{mac}'; export HOME; unset XDG_CONFIG_HOME\nexec /bin/sh -c \"$last\"\n",
                log = log.display(),
                mac = mac.display()
            ),
        );
        log
    }

    /// 起一台 Team 的服务器（自己的目录 name、自己的证书）：(服务器, 地址, 证书公钥的指纹)。离开作用域时停掉
    fn server(&self, root: &str, name: &str) -> (Server, String, String) {
        self.server_on(root, 0, name)
    }

    /// 同 server，监听给的端口（0 是随便挑一个）：服务器停下、改了它的状态文件以后在原来的端口上再起
    fn server_on(&self, root: &str, port: u16, name: &str) -> (Server, String, String) {
        let d = self.d.join(name);
        if !d.exists() {
            fs::create_dir(&d).unwrap_or_else(|e| panic!("建 {}：{e}", d.display()));
            pki::make_cert(&d);
        }
        let srv = Server::start_with(&d, root, &ServerOpts::new().port(port));
        let url = format!("https://127.0.0.1:{}", srv.port);
        (srv, url, pki::openssl_pin(d.join("cert.pem")))
    }

    /// 一台管理员的设备、建好的 Team「测试组」（管理员这台叫 studio）、照它的根公钥起的服务器、接上：
    /// (管理员, 编号, 根公钥, 服务器, 地址, 指纹)
    fn new_team(&self) -> (Device, String, String, Server, String, String) {
        let admin = self.device("admin");
        let (tid, root, _) = three(lines(&admin, &["team-new", "测试组", "--device", "studio"]));
        let (srv, url, pin) = self.server(&root, "srv");
        let host = format!("127.0.0.1:{}", srv.port);
        assert_eq!(lines(&admin, &["team-attach", &tid, &url, &pin]), [host.as_str(), "studio", "1", "1", ""]);
        (admin, tid, root, srv, url, pin)
    }

    /// 起一个不是 Team 的同步服务器的 HTTPS 服务（NotTeam）：(服务, 地址, 证书公钥的指纹)
    fn not_team(&self) -> (NotTeam, String, String) {
        let d = self.d.join("not-team");
        fs::create_dir(&d).unwrap_or_else(|e| panic!("建 {}：{e}", d.display()));
        pki::make_cert(&d);
        let srv = NotTeam::start(&d.join("cert.pem"), &d.join("key.pem"));
        let url = format!("https://127.0.0.1:{}", srv.port);
        (srv, url, pki::openssl_pin(d.join("cert.pem")))
    }
}

/// stdout 拆成一行一项（out.split('\n')[:-1]：最后一个换行后面的不算）
fn split_lines(out: &str) -> Vec<String> {
    let mut parts: Vec<String> = out.split('\n').map(str::to_string).collect();
    parts.pop();
    parts
}

/// team-config check 开头固定的几行（Team 的编号、名字、改了几项、去掉几个账号、文件的 SHA-256、新加和改了的节点定义有几个、
/// 信任的转发中转变宽时的摘要和问同意时说的那句），再往下一行一种改动。辅助程序在开头加了行（bash 的 `team_config_apply` 也照着读），改这一个数
const CHECK_HEAD: usize = 8;

/// team-ios 开头固定的几行（编号、名字、怎么连、那几项一行一项、没写 --ios 时走不走手机、设备解析程序是不是在手机接着的那台 Mac 上），再往下一个账号一行
/// （bash 的 `team_ios` 也照着读）
const IOS_HEAD: usize = 11;

/// 一条该成的命令的 stdout，一行一项
fn lines(dev: &Device, argv: &[&str]) -> Vec<String> {
    lines_in(dev, argv, "")
}

/// 同 lines，stdin 是喂给它的输入（邀请链接、节点的定义）
fn lines_in(dev: &Device, argv: &[&str], stdin: &str) -> Vec<String> {
    split_lines(&dev.ok_with(argv, stdin, &[]))
}

/// 没成的命令的原因码（stdout 是「原因码\t原因」，退出码 1）
#[track_caller]
fn code(dev: &Device, argv: &[&str]) -> String {
    code_in(dev, argv, "")
}

/// 同 code，带输入
#[track_caller]
fn code_in(dev: &Device, argv: &[&str], stdin: &str) -> String {
    let r = dev.run_with(argv, stdin, &[]);
    assert_eq!((r.code, r.err.as_str()), (1, ""), "{}", r.out);
    r.out.split('\t').next().unwrap_or_default().to_string()
}

/// 正好三行（a, b, c = lines(...)）
#[track_caller]
fn three(got: Vec<String>) -> (String, String, String) {
    let [a, b, c]: [String; 3] = got.try_into().unwrap_or_else(|got| panic!("该正好三行：{got:?}"));
    (a, b, c)
}

/// 一条该成的命令给的 JSON（json.loads(dev.ok(...))）
#[track_caller]
fn jl(dev: &Device, argv: &[&str]) -> Value {
    let out = dev.ok(argv);
    json::parse(&out).unwrap_or_else(|e| panic!("{} 给的不是 JSON：{e}：{out}", argv.join(" ")))
}

/// 这台设备上某个 Team 的目录
fn tdir(dev: &Device, tid: &str) -> PathBuf {
    dev.cca.join("teams").join(tid)
}

/// 这台设备手里的配置：(序号, 内容)
fn doc(dev: &Device, tid: &str) -> (i64, Value) {
    let j = fsx::read_json(tdir(dev, tid).join("doc.json"));
    (j["seq"].i64(), j["doc"].clone())
}

/// 给这个 Team 一份现成的配置（config()）：整份写进管理员这台的 admin.json（3.6.0 以前是 cca team import 导入维护者映射仓库里的
/// policy.json、nodes.json），再经 cca team map 编别名（没写的编成「Team 的名字-N」）、发布（还没接上服务器的只改本机的）。返回存上了几台的配置
fn load(admin: &Device, tid: &str) -> Vec<String> {
    let path = tdir(admin, tid).join("admin.json");
    let mut a = fsx::read_json(&path);
    sub(&mut a, &[]).insert("config", config());
    put(&path, &a);
    lines(admin, &["team-map", tid, "claude", "alice@example.com", "US-A"])
}

/// 发一个邀请：(链接, 这台设备在 Team 里的编号)
#[track_caller]
fn invite(admin: &Device, tid: &str, label: &str, more: &[&str]) -> (String, String) {
    let mut argv = vec!["team-invite", tid, label];
    argv.extend_from_slice(more);
    let (link, dev, problem) = three(lines(admin, &argv));
    assert_eq!(problem, "");
    (link, dev)
}

/// 管理员看到的名单（team-devices --json）
fn devices(admin: &Device, tid: &str) -> Value {
    jl(admin, &["team-devices", tid, "--json"])
}

/// 名单里各台设备的状态（{r['label']: r['state'] for r in devices}）
fn states(admin: &Device, tid: &str) -> Value {
    mapped(&keyed(&devices(admin, tid)["devices"], "label"), |r| r["state"].clone())
}

/// team-sync 的头一行拆开的各栏（编号、名字、状态、序号、原因）
fn sync_fields(dev: &Device) -> Vec<String> {
    lines(dev, &["team-sync"])[0].split('\t').map(str::to_string).collect()
}

/// 照 Team 的配置改账号表（team-apply；tool 不是 None 时换一个工具的账号表）：该成、stdout 上没有话，返回它在 stderr 上说的
#[track_caller]
fn team_apply_as(dev: &Device, tool: Option<&str>) -> String {
    let env: Vec<(&str, &str)> = tool.map(|tool| ("CCA_TOOL", tool)).into_iter().collect();
    let r = dev.run_with(&["team-apply"], "", &env);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    r.err
}

/// team-apply，Claude 的账号表
#[track_caller]
fn team_apply(dev: &Device) -> String {
    team_apply_as(dev, None)
}

/// 这台设备的路由器上有 US-A…US-D 这几个节点（config.json 的 nodes；配置了路由器：没有路由器、走内置代理的设备上，
/// 这台机器上没有定义、也没有谁要的节点对账时会去掉，见 nodes_prune）
fn with_nodes(dev: &Device) {
    dev.config_edit(|c| {
        c.insert("router", obj! { "host" => "192.0.2.10" });
        c.insert("nodes", list!["US-A", "US-B", "US-C", "US-D"]);
    });
}

/// 这台设备的 Claude 账号表（accounts.json）
fn table(dev: &Device) -> Value {
    fsx::read_json(dev.cca.join("accounts.json"))
}

/// 问那台 Mac 上登记了哪些手机的那一段（ios_find.rs）用 perl：没有它的机器上不测
fn has_perl() -> bool {
    std::process::Command::new("perl").args(["-MJSON::PP", "-e", "1"]).status().is_ok_and(|s| s.success())
}

// ---- 用例 ----

/// 建 Team：只在本机（还没有服务器）；文件都只给自己读写；接不上的各种原因
fn admin_local(t: &mut Ctx) {
    let fx = fx(t);
    let admin = fx.device("admin");
    assert_eq!(code(&admin, &["team-new", ""]), "name");
    assert_eq!(lines(&admin, &["team-list"]), NONE);
    let (tid, root, n) = three(lines(&admin, &["team-new", "测试组", "--device", "studio"]));
    let (tid, root) = (tid.as_str(), root.as_str());
    assert_eq!(n, "0", "没写 --accounts：一个账号都不放");
    assert_eq!((tid, tid.len()), (spec::team_id(root).as_str(), 32));
    let td = tdir(&admin, tid);
    assert_eq!(
        names_in(&td),
        ["admin.json", "id_ed25519", "id_ed25519.pub", "root_ed25519", "root_ed25519.pub", "secret", "team.json"]
    );
    let private = [td.clone(), td.join("admin.json"), td.join("root_ed25519"), td.join("secret"), td.join("team.json")];
    assert_eq!(private.map(fsx::mode), [0o700, 0o600, 0o600, 0o600, 0o600]);
    let index = admin.cca.join("teams").join("index.json");
    assert_eq!(fsx::read_json(&index), obj! { "v" => 1, "order" => list![tid] });
    let unfinished: Vec<String> = names_in(&admin.cca.join("teams")).into_iter().filter(|n| n.starts_with(".new.")).collect();
    assert_eq!(unfinished, NONE);
    let rows = jl(&admin, &["team-list", "--json"]);
    let teams: Vec<Value> =
        rows["teams"].list().iter().map(|r| pick(r, &["id", "name", "role", "state", "host", "device"])).collect();
    assert_eq!(
        list![&rows["kind"], teams],
        list!["team_list", list![list![tid, "测试组", "admin", "local", Value::Null, "studio"]]]
    );
    assert_eq!(
        first_cols(&admin.ok(&["team-list"]), 9),
        [tid, "测试组", "admin", "-", "local", "-", "-", "-", "-"],
        "没有的栏写 -"
    );
    // 建到一半被打断（目录有了、还没记进 index.json）的也认得出来
    fs::remove_file(&index).expect("删 index.json");
    let ids: Vec<Value> = jl(&admin, &["team-list", "--json"])["teams"].list().iter().map(|r| r["id"].clone()).collect();
    assert_eq!(ids, [Value::from(tid)]);
    // team.json 坏了、管理员的密钥还在：拿这个 Team 的邀请来加入不能当成没有（不然根密钥就删掉了）
    let good = fsx::read_text(td.join("team.json"));
    fsx::write(td.join("team.json"), "{");
    let link = spec::invite_encode("https://127.0.0.1:9", &[], root, &crypto::token_hex(16), "测试组", None, None);
    assert_eq!(code_in(&admin, &["team-join"], &link), "joined");
    assert!(td.join("root_ed25519").exists() && td.join("admin.json").exists());
    fsx::write(td.join("team.json"), &good);
    // 每台设备那串随机数不存：照主密钥算。管理员自己的那台是第 0 台
    let a = fsx::read_json(td.join("admin.json"));
    let k0 = fsx::read_text(td.join("secret")).trim().to_string();
    let dev0 = spec::invite_parts(&k0).expect("secret 是那串随机数的样子").1;
    assert_eq!(
        (key_list(&a["devices"]), a["devices"][dev0.as_str()]["state"].str(), fsx::read_json(td.join("team.json"))["dev"].str()),
        (vec![dev0.as_str()], "local", dev0.as_str())
    );
    assert_not_in(&k0, &fsx::read_text(td.join("admin.json")));
    let master = crypto::unhex(a["master"].str()).expect("主密钥是十六进制");
    assert_eq!(k0, crypto::hex(&crypto::hmac_sha256(&master, b"cca-team-k-v1\x000")[..16]));
    // 还没接上服务器：发不了邀请；改配置只改本机的
    assert_eq!(code(&admin, &["team-invite", tid, "bob"]), "not_attached");
    assert_eq!(load(&admin, tid), ["0"]);
    assert_eq!(lines(&admin, &["team-map", tid, "claude", "Dave@Example.com", "US-E"]), ["0"]);
    assert_eq!(
        fsx::read_json(td.join("admin.json"))["config"]["accounts"]["claude"],
        obj! { "alice@example.com" => "US-A", "bob@example.com" => "US-B", "dave@example.com" => "US-E" }
    );
    // 接不上：地址、指纹写得不对；不是这个 Team 的服务器；不是 Team 的服务器
    let no_pin = format!("sha256//{}=", "A".repeat(43));
    assert_eq!(code(&admin, &["team-attach", tid, "http://127.0.0.1:1"]), "url");
    assert_eq!(code(&admin, &["team-attach", tid, "https://127.0.0.1:1", "sha256//x"]), "pin");
    assert_eq!(code(&admin, &["team-attach", tid, "https://127.0.0.1:9", &no_pin]), "unreachable");
    let other = pki::keygen(fx.d.join("other-root"));
    let (_srv, url, pin) = fx.server(&other, "other");
    assert_eq!(code(&admin, &["team-attach", tid, &url, &pin]), "denied");
    assert_eq!(code(&admin, &["team-attach", tid, &url, &no_pin]), "pin");
    let (_not_team, not_url, not_pin) = fx.not_team();
    assert_eq!(code(&admin, &["team-attach", tid, &not_url, &not_pin]), "old");
    assert_eq!(fsx::read_json(td.join("team.json"))["url"].str(), "", "没接上：本机照旧");
}

fn lifecycle(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, root, srv, url, pin) = fx.new_team();
    let (tid, root, url, pin) = (tid.as_str(), root.as_str(), url.as_str(), pin.as_str());
    let td = tdir(&admin, tid);
    let host = format!("127.0.0.1:{}", srv.port);
    assert_eq!(doc(&admin, tid).0, 1, "接上以后管理员自己这台也取到了配置");
    assert_eq!(load(&admin, tid), ["1"]);
    assert_eq!(first_cols(&admin.ok(&["team-sync"]), 5), [tid, "测试组", "ok", "2", ""]);
    let listing = devices(&admin, tid);
    assert_eq!(
        list![
            &listing["name"],
            sorted_items(&listing["accounts"]["claude"]),
            &listing["aliases"],
            &listing["tool_aliases"],
            sorted_items(&listing["nodes"])
        ],
        list![
            "测试组",
            list!["alice@example.com", "bob@example.com"],
            obj! { "alice@example.com" => "alice", "bob@example.com" => "测试组-2", "carol@example.com" => "测试组-1" },
            obj! {
                "claude" => obj! { "alice@example.com" => "alice", "bob@example.com" => "测试组-2" },
                "codex" => obj! { "carol@example.com" => "测试组-1" },
            },
            list!["US-A", "US-B", "US-C", "US-D", "US-E"]
        ],
        "管理页要的：Team 的名字、配置里的账号 → 节点、别名（按工具的和按邮箱的）、带着定义的节点"
    );
    let (_, d) = doc(&admin, tid);
    assert_eq!(
        list![&d["accounts"], &d["tool_aliases"], &d["aliases"], &d["install_node"], &d["name"], &d["server"]],
        list![
            obj! {
                "claude" => obj! { "alice@example.com" => "US-A", "bob@example.com" => "US-B" },
                "codex" => obj! { "carol@example.com" => "US-A" },
            },
            obj! {
                "claude" => obj! { "alice@example.com" => "alice", "bob@example.com" => "测试组-2" },
                "codex" => obj! { "carol@example.com" => "测试组-1" },
            },
            obj! { "alice@example.com" => "alice", "bob@example.com" => "测试组-2", "carol@example.com" => "测试组-1" },
            "US-D",
            "测试组",
            obj! { "u" => url, "p" => list![pin] }
        ],
        "配置里没写别名的编成「Team 的名字-N」：各工具各编各的，N 是它在这个工具里排第几（Claude 的 bob 排第 2：测试组-2，Codex 的 carol 是 测试组-1）"
    );
    assert_eq!(proxy_names(&d), ["US-A", "US-B", "US-C", "US-D"], "用得着的节点（连同 dialer-proxy 连着的）");
    // 邀请：链接只在 stdout 里出现一次；那串随机数、令牌不落盘、不进命令行
    assert_eq!(code(&admin, &["team-invite", tid, "bob", "--accounts", "nope"]), "usage");
    assert_eq!(code(&admin, &["team-invite", tid, "bob", "--ttl", "5"]), "usage");
    let (link, dev_b) = invite(&admin, tid, "bob-mini", &["--accounts", "claude:Alice@example.com"]);
    let (link, dev_b) = (link.as_str(), dev_b.as_str());
    let inv = spec::invite_decode(link).expect("邀请链接读得出来");
    let k = inv["k"].str();
    let (token, dev, keys) = spec::invite_parts(k).expect("链接里的 k 是那串随机数的样子");
    assert_eq!(
        list![
            &inv["u"],
            &inv["p"],
            format!("ssh-ed25519 {}", inv["r"].str()),
            &inv["n"],
            &inv["d"],
            &dev,
            inv.obj().contains_key("s")
        ],
        list![url, list![pin], root, "测试组", "bob-mini", dev_b, false],
        "邀请里带着管理员给这台设备起的名字"
    );
    assert!((inv["e"].f64() - (fleet::now() + 7.0 * 86400.0)).abs() < 120.0, "默认 7 天过期");
    let everything = all_text(&admin.home);
    assert!(
        !everything.contains(k) && !everything.contains(&token),
        "那串随机数、令牌不在管理员这台的任何文件里（请求、curl 的命令行）"
    );
    let state = fsx::read_text(fx.d.join("srv").join("state.json"));
    assert!(!state.contains(k) && !state.contains(&token) && state.contains(&crypto::sha256_hex(token.as_bytes())));
    // 加入
    let bob = fx.device("bob");
    assert_eq!(code_in(&bob, &["team-join"], "nope"), "link");
    assert_eq!(code_in(&bob, &["team-join"], &link[..link.len() - 3]), "link");
    assert_eq!(code_in(&bob, &["team-join", "--name", &"x".repeat(65)], link), "name");
    let teams = bob.cca.join("teams");
    assert!(!(teams.exists() && !names_in(&teams).is_empty()), "没成：什么都不留");
    assert!(!bob.config().obj().contains_key("device_id"));
    let got = lines_in(&bob, &["team-join"], link);
    assert_eq!(got, ["测试组", host.as_str(), "bob-mini", "2", tid, "ok", "1"], "没写 --name：用邀请里的名字，不用主机名");
    let device_id = Regex::new(r"^[0-9a-f]{16}$").expect("正则");
    assert!(
        device_id.is_match(bob.config().get("device_id").map_or("", Value::str)),
        "加入了才生成这台机器的标识（没有路由器的机器靠它：折合金额的 dv）"
    );
    assert!(device_id.is_match(admin.config().get("device_id").map_or("", Value::str)), "新建 Team 的那台也有");
    let argv = fsx::read_text(bob.home.join("curl.argv"));
    assert!(!argv.contains(k) && !argv.contains(&token) && !argv.contains(link), "邀请不进 curl 的命令行");
    let tb = tdir(&bob, tid);
    assert_eq!(names_in(&tb), ["doc.json", "id_ed25519", "id_ed25519.pub", "lock", "secret", "sync.json", "team.json"]);
    assert_eq!(
        [tb.clone(), tb.join("doc.json"), tb.join("secret"), tb.join("id_ed25519")].map(fsx::mode),
        [0o700, 0o600, 0o600, 0o600]
    );
    let (seq, d) = doc(&bob, tid);
    assert_eq!(
        list![seq, &d["accounts"], &d["aliases"], proxy_names(&d)],
        list![
            1,
            obj! { "claude" => obj! { "alice@example.com" => "US-A" } },
            obj! { "alice@example.com" => "alice" },
            list!["US-A", "US-D"]
        ],
        "只有给了它的账号和这些账号要的节点（安装客户端用的节点也带着）"
    );
    assert_eq!(d["salt"].str().len(), 32);
    assert_eq!(d["salt"], doc(&admin, tid).1["salt"], "盐是整个 Team 一份");
    let rows = jl(&bob, &["team-list", "--json"]);
    let rows: Vec<Value> =
        rows["teams"].list().iter().map(|r| pick(r, &["id", "role", "state", "seq", "accounts", "device", "error"])).collect();
    assert_eq!(rows, [list![tid, "member", "ok", 1, 1, "bob-mini", Value::Null]]);
    assert_eq!(code_in(&bob, &["team-join"], link), "joined");
    let eve = fx.device("eve");
    assert_eq!(code_in(&eve, &["team-join"], link), "used");
    let eve_teams = eve.cca.join("teams");
    let joined: Vec<String> = if eve_teams.exists() {
        names_in(&eve_teams).into_iter().filter(|n| eve_teams.join(n).join("team.json").exists()).collect()
    } else {
        Vec::new()
    };
    assert_eq!(joined, NONE);
    // 管理员的那几条成员用不了
    for cmd in [
        vec!["team-invite", tid, "x"],
        vec!["team-devices", tid],
        vec!["team-map", tid, "claude", "x@example.com", "US-A"],
        vec!["team-publish", tid],
    ] {
        assert_eq!(code(&bob, &cmd), "not_admin", "{cmd:?}");
    }
    // 照文档独立实现的那一份也加入得了、解得开、验得过（辅助程序封的、签的）
    let (link2, dev_c) = invite(&admin, tid, "spec", &["--accounts", "codex:carol@example.com,claude:bob@example.com"]);
    let dev_c = dev_c.as_str();
    let k2 = spec::invite_decode(&link2).expect("邀请链接读得出来")["k"].str().to_string();
    let (token2, _dev2, keys2) = spec::invite_parts(&k2).expect("链接里的 k 是那串随机数的样子");
    let spec_key = fx.d.join("spec-key");
    let public = pki::keygen(&spec_key);
    let (st, j) = spec::post(
        &spec_key,
        srv.port,
        "team_join",
        &obj! { "pub" => &public, "name" => "spec", "token" => token2, "proof" => spec::team_pub_proof(&k2, &public) },
    );
    assert_eq!((st, j["dev"].str()), (200, dev_c));
    let (_, j) = spec::post(&spec_key, srv.port, "team_get", &obj! {});
    let env = &j["doc"];
    assert!(spec::team_doc_verify(root, tid, dev_c, env["seq"].i64(), &env["ct"], env["sig"].str()), "根密钥签的");
    let spec_doc = spec::team_doc_open(&keys2, tid, dev_c, env["seq"].i64(), &env["ct"]).expect("自己那份配置的密钥解得开");
    assert_eq!(
        list![&spec_doc["accounts"], proxy_names(&spec_doc)],
        list![
            obj! { "claude" => obj! { "bob@example.com" => "US-B" }, "codex" => obj! { "carol@example.com" => "US-A" } },
            list!["US-A", "US-B", "US-C", "US-D"]
        ]
    );
    assert!(spec::team_doc_open(&keys, tid, dev_c, env["seq"].i64(), &env["ct"]).is_none(), "别的设备的密钥解不开");
    // 设备的名单
    let rows = keyed(&devices(&admin, tid)["devices"], "label");
    assert_eq!(
        mapped(&rows, |r| pick(r, &["state", "name", "me", "seq"])),
        obj! {
            "studio" => list!["joined", "studio", true, 2],
            "bob-mini" => list!["joined", "bob-mini", false, 1],
            "spec" => list!["joined", "spec", false, 1],
        }
    );
    assert_eq!(first_cols(&admin.ok(&["team-list"]), 9), [tid, "测试组", "admin", host.as_str(), "ok", "2", "3", "-", "-"]);
    assert_eq!(
        list![&rows["bob-mini"]["have"], &rows["bob-mini"]["grants"], &rows["studio"]["grants"]],
        list![Value::Null, obj! { "claude" => list!["alice@example.com"] }, "all"]
    );
    let problems: Vec<Value> = rows.obj().values().map(|r| r["problem"].clone()).collect();
    assert_eq!(problems, [Value::Null, Value::Null, Value::Null]);
    // 公钥要过认证码才记下（设备加入时拿邀请里的 k 算的：服务器不知道 k，换不了）：辅助程序加入的、独立实现带了认证码的都记下了
    let saved = fsx::read_json(td.join("admin.json"))["devices"].clone();
    let bob_pub = spec::pub_line(&fsx::read_text(tb.join("id_ed25519.pub")));
    assert_eq!((saved[dev_b]["pub"].str(), saved[dev_c]["pub"].str()), (bob_pub.as_str(), public.as_str()));
    // 没带认证码的（照旧文档自己实现的）：照样发布配置给它，公钥不记，名单里说一声
    let (link_n, dev_n) = invite(&admin, tid, "no-proof", &["--accounts", "none"]);
    let noproof_key = fx.d.join("noproof-key");
    let pub_n = pki::keygen(&noproof_key);
    let k_n = spec::invite_decode(&link_n).expect("邀请链接读得出来")["k"].str().to_string();
    let token_n = spec::invite_parts(&k_n).expect("链接里的 k 是那串随机数的样子").0;
    let joined =
        spec::post(&noproof_key, srv.port, "team_join", &obj! { "pub" => pub_n, "name" => "no-proof", "token" => token_n });
    assert_eq!(joined.0, 200);
    let listing = devices(&admin, tid);
    let row = find(&listing["devices"], "label", "no-proof");
    assert_eq!(row["state"].str(), "joined");
    assert_in("认证码", row["problem"].str());
    assert!(!fsx::read_json(td.join("admin.json"))["devices"][dev_n.as_str()].obj().contains_key("pub"));
    let out = admin.ok(&["team-devices", tid]);
    let listing: Vec<&str> = out.split('\n').collect();
    assert_eq!(
        (listing[0], &first_cols(listing[4], 8)[2..]),
        ("0", &["joined", "0 个账号", "1", "-", row["problem"].str(), "member"][..]),
        "第一行是别名锁定着没有；第 8 栏是角色（3.6.15 起）"
    );
    assert_eq!(lines(&admin, &["team-revoke", "apply", tid, "no-proof"]), ["no-proof"]);
    // 改授权、改映射：发布以后设备同步到新的一版
    assert_eq!(lines(&admin, &["team-grant", tid, "bob-mini", "+claude:bob@example.com"]), ["2 个账号"]);
    assert_eq!(first_cols(&bob.ok(&["team-sync", &tid[..6]]), 5), [tid, "测试组", "ok", "2", ""]);
    let (_, d) = doc(&bob, tid);
    assert_eq!(
        list![&d["accounts"], proxy_names(&d)],
        list![
            obj! { "claude" => obj! { "alice@example.com" => "US-A", "bob@example.com" => "US-B" } },
            list!["US-A", "US-B", "US-C", "US-D"]
        ]
    );
    assert_eq!(lines(&admin, &["team-grant", tid, "bob-mini", "-claude:alice@example.com"]), ["1 个账号"]);
    assert_eq!(
        lines(&admin, &["team-grant", tid, "bob-mini", "all", "-codex:carol@example.com"]),
        ["2 个账号"],
        "从全部里去掉一个"
    );
    assert_eq!(code(&admin, &["team-grant", tid, "bob-mini", "claude:x@example.com"]), "usage");
    assert_eq!(code(&admin, &["team-grant", tid, "nobody", "all"]), "no_device");
    assert_eq!(
        lines(&admin, &["team-map", tid, "claude", "alice@example.com", "US-E"]),
        ["2"],
        "管理员自己的和 bob 的变了，spec 的没变"
    );
    assert_eq!(lines(&admin, &["team-map", tid, "codex", "carol@example.com", "-"]), ["2"], "从 Team 里去掉一个账号");
    assert_eq!(first_cols(&bob.ok(&["team-sync"]), 5), [tid, "测试组", "ok", "5", ""]);
    assert_eq!(
        doc(&bob, tid).1["accounts"],
        obj! { "claude" => obj! { "alice@example.com" => "US-E", "bob@example.com" => "US-B" } }
    );
    let rows = keyed(&devices(&admin, tid)["devices"], "label");
    assert_eq!(list![&rows["bob-mini"]["seq"], &rows["bob-mini"]["have"]], list![5, 2], "它上次取的时候说手里是第 2 版");
    assert_eq!(lines(&admin, &["team-publish", tid]), ["0", ""], "没变的不重新发布");
    // 移除：设备同步配置时知道被移除了；拿新的邀请再加入
    assert_eq!(code(&admin, &["team-revoke", "plan", tid, "studio"]), "self");
    assert_eq!(lines(&admin, &["team-revoke", "plan", tid, "bob-mini"]), [format!("{tid}\t{dev_b}\tbob-mini\tjoined")]);
    assert_eq!(lines(&admin, &["team-revoke", "apply", tid, "bob-mini"]), ["bob-mini"]);
    assert!(!fsx::read_json(td.join("admin.json"))["devices"].obj().contains_key(dev_b), "移除了的这边也不再记着");
    let line = sync_fields(&bob);
    assert_eq!(line[..4], [tid, "测试组", "removed", "5"]);
    assert_in("移除", &line[4]);
    assert_eq!(jl(&bob, &["team-list", "--json"])["teams"][0]["state"].str(), "removed");
    let (link3, _dev_b3) = invite(&admin, tid, "bob-again", &[]);
    assert_eq!(
        lines_in(&bob, &["team-join", "--name", "bob-mini"], &link3)[5..],
        ["ok", "2"],
        "被移除了的拿新的邀请直接加入（以前记着的不要了）"
    );
    assert_eq!(doc(&bob, tid).0, 1);
    let rows = states(&admin, tid);
    assert_eq!(
        (rows["bob-again"].str(), rows.obj().contains_key("bob-mini"), rows.obj().contains_key("no-proof")),
        ("joined", false, false),
        "管理员和服务器对过一遍：知道它加入了；移除了的不列"
    );
    // 退出：服务器上没有它了；管理员那边不再记它，不登记回去
    assert_eq!(lines(&bob, &["team-leave", "plan"]), [format!("{tid}\t测试组\tmember\t{host}")]);
    assert_eq!(code(&bob, &["team-leave", "apply", &tid[..8]]), "no_team", "真退出要写完整的编号");
    assert_eq!(lines(&bob, &["team-leave", "apply", tid]), ["测试组", host.as_str(), ""]);
    assert!(!tb.exists());
    assert_eq!(fsx::read_json(bob.cca.join("teams").join("index.json"))["order"], list![]);
    assert_eq!(code(&bob, &["team-sync", tid]), "no_team");
    let both = obj! { "studio" => "joined", "spec" => "joined" };
    assert_eq!(states(&admin, tid), both, "自己退出了的、移除了的都不列");
    assert_eq!(fsx::read_json(td.join("admin.json"))["devices"].obj().len(), 2, "admin.json 里也只剩这两台");
    // 3.6.5 及以前留下的记录（移除了的 revoked、自己退出了的 left）：对一遍时删掉
    let mut a = fsx::read_json(td.join("admin.json"));
    let mut old: Vec<String> = Vec::new();
    for (i, state) in ["revoked", "left"].into_iter().enumerate() {
        let dev = format!("{:016x}", 0xdead0000u64 + i as u64);
        let record = obj! { "n" => 90 + i, "label" => format!("gone-{i}"), "state" => state, "grants" => "all", "seq" => 1 };
        sub(&mut a, &["devices"]).insert(dev.as_str(), record);
        old.push(dev);
    }
    put(td.join("admin.json"), &a);
    assert_eq!(states(&admin, tid), both);
    let kept = fsx::read_json(td.join("admin.json"));
    assert!(!old.iter().any(|dev| kept["devices"].obj().contains_key(dev)));
    // 以前记成 left、又出现在服务器上的（3.6.5 及以前：对过以后它又登记回来了）：恢复成 joined
    let mut a = fsx::read_json(td.join("admin.json"));
    let spec_dev = {
        let found = a["devices"].obj().iter().find(|(_, d)| d["label"] == Value::from("spec"));
        found.expect("admin.json 里记着 spec 那一台").0.to_string()
    };
    sub(&mut a, &["devices", &spec_dev]).insert("state", "left");
    put(td.join("admin.json"), &a);
    assert_eq!(states(&admin, tid), both, "服务器上还有它：恢复成 joined");
    assert_eq!(
        lines(&admin, &["team-leave", "plan", "测试组"]),
        [format!("{tid}\t测试组\tadmin\t{host}\troot@127.0.0.1\t22\t/opt/cca-team-{}\t0", &tid[..8])],
        "管理员：后面是删除时去哪卸载它的同步服务器（手动接上的、没记下部署到哪：照部署的默认猜，最后一项是 0）"
    );
    assert!(td.exists());
    assert_eq!(lines(&admin, &["team-leave", "apply", tid])[..2], ["测试组", host.as_str()]);
    assert!(!td.exists());
}

/// 服务器要不要更新（3.7.1 起）：同步成了顺便问服务器的级别（GET /v1/version，不用签名），记进 sync.json，team-list 给出来。
/// 没有这个地址的旧服务器（~/reply/version 扮演）照 GET /v1/health：中转那一项里有 guests 的是 3.7.0，算 1；没有的算 0；比这一版要的
/// （3：3.7.10 起）低的要更新，原因在 team-list 的第 9 栏；问不到时照记着的；同步没成时不问
fn server_level(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, _tid, _root, _srv, _url, _pin) = fx.new_team();
    let reply = admin.home.join("reply");
    let row = || -> Value {
        let r = &jl(&admin, &["team-list", "--json"])["teams"][0];
        list![&r["server_level"], &r["server_update"]]
    };
    let why_col = || lines(&admin, &["team-list"])[0].split('\t').nth(8).unwrap_or_default().to_string();
    let gets = || fsx::read_text(admin.home.join("curl.argv")).lines().filter(|l| l.ends_with("/v1/version")).count();
    let why = "3.7.10 以前的服务器一台设备最多只能开 8 个远程会话（更新以后能开 100 个）";
    let old = obj! { "level" => 0, "need" => 3, "why" => why };
    // 这一版的服务器：不用更新。它的级别是几不写死（服务端的 LEVEL 加了一这条不用跟着改），只看比 3.7.0 的（1）高
    assert_eq!(sync_fields(&admin)[2], "ok");
    let now = row();
    assert!(now[0].i64() > 1 && now[1].is_null(), "{now:?}");
    assert_eq!(why_col(), "-");
    assert_eq!(admin.sent(Some("version")).len(), 0, "不用签名的 GET 不算在签过名的请求里");
    // 服务器说几就记几（让它说 7：比要的高，不用更新）
    fsx::write(reply.join("version"), "200\n{\"v\":1,\"level\":7}");
    assert_eq!(sync_fields(&admin)[2], "ok");
    assert_eq!(row(), list![7, Value::Null]);
    // 3.7.0 以前的：没有 /v1/version，health 里的中转没有 guests
    fsx::write(reply.join("version"), "404\n{\"error\":\"not_found\"}");
    fsx::write(reply.join("health"), "200\n{\"v\":1,\"ok\":true,\"mode\":\"team\",\"relay\":{\"port\":18447}}");
    assert_eq!(sync_fields(&admin)[2], "ok");
    assert_eq!(row(), list![0, old.clone()]);
    assert_eq!(why_col(), old["why"].str());
    // 问不到（服务器回 503）：照记着的
    fsx::write(reply.join("version"), "503\n{}");
    assert_eq!(sync_fields(&admin)[2], "ok");
    assert_eq!(row(), list![0, old.clone()], "没问到：照记着的");
    // 同步没成：不问
    fsx::write(reply.join("team_get"), "500\n{}");
    let n = gets();
    assert_eq!(sync_fields(&admin)[2], "error");
    assert_eq!(gets(), n, "同步没成时不问服务器的级别");
    fs::remove_file(reply.join("team_get")).expect("删掉 reply/team_get");
    // 3.7.0：health 的中转里有 guests，算 1
    fsx::write(reply.join("version"), "404\n{\"error\":\"not_found\"}");
    fsx::write(reply.join("health"), "200\n{\"v\":1,\"ok\":true,\"mode\":\"team\",\"relay\":{\"port\":18447,\"guests\":true}}");
    assert_eq!(sync_fields(&admin)[2], "ok");
    assert_eq!(row(), list![1, obj! { "level" => 1, "need" => 3, "why" => why }], "3.7.0 也要更新");
    // 更新了：问到真的服务器的，提示没了
    fsx::write(reply.join("health"), "200\n{\"v\":1,\"ok\":true,\"mode\":\"team\",\"relay\":{\"port\":18447}}");
    assert_eq!(sync_fields(&admin)[2], "ok");
    assert_eq!(row(), list![0, old]);
    fs::remove_dir_all(&reply).expect("删掉 reply");
    assert_eq!(sync_fields(&admin)[2], "ok");
    assert_eq!(row(), now, "更新以后同步一次，提示就没了");
}

/// 管理员给设备改名字：这边记着的、服务器上的一起改（同一把公钥再登记：加入的时间、认证码、配对认的指纹都不变），设备下次同步配置时
/// 跟着改；服务器上别的设备叫这个名字时服务器加 -2；还没加入的只改这边记着的；自己退出了的（对一遍时就不记了）改不了；
/// 还在的别的设备叫这个名字不行
fn rename(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    let td = tdir(&admin, tid);
    let state_file = fx.d.join("srv").join("state.json");
    // 服务器的名单里某台设备的那几条记录：[(公钥的指纹, 记录)]
    let on_server = |dev: &str| -> Vec<(String, Value)> {
        let machines = fsx::read_json(&state_file)["machines"].clone();
        let of_dev = machines.obj().iter().filter(|(_, m)| m["dev"] == Value::from(dev));
        of_dev.map(|(f, m)| (f.to_string(), m.clone())).collect()
    };
    let fps = |records: &[(String, Value)]| -> Vec<String> { records.iter().map(|(f, _)| f.clone()).collect() };
    let (link, dev_b) = invite(&admin, tid, "bob-mini", &[]);
    let dev_b = dev_b.as_str();
    let bob = fx.device("bob");
    lines_in(&bob, &["team-join", "--name", "bob-host"], &link);
    let before = on_server(dev_b);
    let names: Vec<&str> = before.iter().map(|(_, m)| m["name"].str()).collect();
    assert_eq!(names, ["bob-host"], "加入时写了 --name：先照它报");
    assert!(before[0].1.get("proof").is_some_and(truthy));
    let device = || jl(&bob, &["team-list", "--json"])["teams"][0]["device"].str().to_string();
    // 和服务器对一遍时名字以管理员起的为准：服务器上照它再登记（还是那把公钥，加入的时间、认证码照旧），设备下次同步配置时跟着改
    let rows = keyed(&devices(&admin, tid)["devices"], "dev");
    assert_eq!(
        list![&rows[dev_b]["label"], &rows[dev_b]["name"], &rows[dev_b]["problem"]],
        list!["bob-mini", "bob-mini", Value::Null]
    );
    let aligned = on_server(dev_b);
    assert_eq!(fps(&aligned), fps(&before), "同一把公钥：远程会话的配对按它认，照旧");
    let (f, m0) = &before[0];
    let m1 = &aligned[0].1;
    assert_eq!(list![&m1["name"], &m1["joined"], m1.get("proof")], list!["bob-mini", &m0["joined"], &m0["proof"]], "{f}");
    assert_eq!(device(), "bob-host");
    assert_eq!(first_cols(&bob.ok(&["team-sync"]), 5), [tid, "测试组", "ok", "1", ""]);
    assert_eq!(device(), "bob-mini");
    // 改：这边记着的、服务器上的都是新名字；服务器上还是那把公钥，加入的时间、认证码照旧
    assert_eq!(lines(&admin, &["team-rename", tid, "bob-mini", "小王的 MacBook"]), ["bob-mini", "小王的 MacBook", ""]);
    let d = fsx::read_json(td.join("admin.json"))["devices"][dev_b].clone();
    assert_eq!(list![&d["label"], &d["name"], &d["state"]], list!["小王的 MacBook", "小王的 MacBook", "joined"]);
    let after = on_server(dev_b);
    assert_eq!(fps(&after), fps(&before));
    let m2 = &after[0].1;
    assert_eq!(list![&m2["name"], &m2["joined"], m2.get("proof")], list!["小王的 MacBook", &m0["joined"], &m0["proof"]], "{f}");
    // 设备下次同步配置时跟着改（配置本身没变：序号照旧）
    assert_eq!(device(), "bob-mini");
    assert_eq!(first_cols(&bob.ok(&["team-sync"]), 5), [tid, "测试组", "ok", "1", ""]);
    assert_eq!(device(), "小王的 MacBook");
    let listing = devices(&admin, tid);
    assert!(find(&listing["devices"], "dev", dev_b)["problem"].is_null(), "改过名字以后对一遍照样核对得了它的公钥");
    // 不行的：名字不对、找不到设备、还在的别的设备叫这个名字（管理员起的、服务器上的都算）
    assert_eq!(code(&admin, &["team-rename", tid, dev_b, " "]), "name");
    assert_eq!(code(&admin, &["team-rename", tid, dev_b, &"x".repeat(65)]), "name");
    assert_eq!(code(&admin, &["team-rename", tid, "nobody", "x"]), "no_device");
    assert_eq!(code(&admin, &["team-rename", tid, dev_b, "studio"]), "name");
    assert_eq!(code(&bob, &["team-rename", tid, dev_b, "x"]), "not_admin");
    assert_eq!(code(&admin, &["team-invite", tid, "小王的 MacBook"]), "name", "发邀请也一样：还在的别的设备叫这个名字不行");
    assert_eq!(code(&admin, &["team-invite", tid, "studio"]), "name");
    // 服务器上有一台管理员这边没记着的叫这个名字：服务器在后面加 -2，这边记着的是管理员起的
    let pub_x = pki::keygen(fx.d.join("x-key"));
    let enroll = obj! { "devices" => obj! { "0d".repeat(8) => obj! { "pub" => pub_x, "name" => "mini" } } };
    assert_eq!(spec::post(td.join("root_ed25519"), srv.port, "team_enroll", &enroll).0, 200);
    assert_eq!(lines(&admin, &["team-rename", tid, dev_b, "mini"]), ["小王的 MacBook", "mini-2", ""]);
    let d = fsx::read_json(td.join("admin.json"))["devices"][dev_b].clone();
    assert_eq!(list![&d["label"], &d["name"]], list!["mini-2", "mini-2"], "一台设备只有一个名字：这边也记成服务器的");
    let enrolls = || fsx::read_text(admin.home.join("curl.argv")).matches("team_enroll").count();
    let n = enrolls();
    admin.ok(&["team-devices", tid]);
    assert_eq!(enrolls(), n, "名字一样了：对一遍时不再登记");
    // 管理员自己这台：team.json 里的名字一起改
    assert_eq!(lines(&admin, &["team-rename", tid, "studio", "studio-2026"]), ["studio", "studio-2026", ""]);
    assert_eq!(fsx::read_json(td.join("team.json"))["device"].str(), "studio-2026");
    assert_eq!(first_cols(&admin.ok(&["team-sync"]), 5), [tid, "测试组", "ok", "1", ""]);
    assert_eq!(fsx::read_json(td.join("team.json"))["device"].str(), "studio-2026", "同步配置时服务器说的也是它");
    // 还没加入的：只改这边记着的；它照邀请里的（改名之前的）名字加入，对一遍时服务器上换成改好的
    let (link_c, dev_c) = invite(&admin, tid, "carol", &[]);
    let dev_c = dev_c.as_str();
    let got = lines(&admin, &["team-rename", tid, "carol", "carol-mac"]);
    assert_eq!(got[..2], ["carol", "carol-mac"]);
    assert_in("还没加入", &got[2]);
    assert_eq!(fsx::read_json(td.join("admin.json"))["devices"][dev_c]["label"].str(), "carol-mac");
    let carol = fx.device("carol");
    assert_eq!(lines_in(&carol, &["team-join"], &link_c)[2], "carol");
    let rows = keyed(&devices(&admin, tid)["devices"], "dev");
    assert_eq!(list![&rows[dev_c]["label"], &rows[dev_c]["name"]], list!["carol-mac", "carol-mac"]);
    carol.ok(&["team-sync"]);
    assert_eq!(jl(&carol, &["team-list", "--json"])["teams"][0]["device"].str(), "carol-mac");
    // 自己退出了的：不登记回去，这边也不再记着它
    lines(&bob, &["team-leave", "apply", tid]);
    assert_eq!(code(&admin, &["team-rename", tid, dev_b, "bob-old"]), "no_device");
    assert!(on_server(dev_b).is_empty(), "退出了的没被改名字登记回去");
    assert!(!fsx::read_json(td.join("admin.json"))["devices"].obj().contains_key(dev_b));
    // 已经不在的设备以前的名字可以再用
    assert_eq!(lines(&admin, &["team-rename", tid, "carol-mac", "mini-2"])[..2], ["carol-mac", "mini-2"]);
}

/// Team 里账号的别名：没写的编成「Team 的名字-N」，N 是它在这个工具里排第几（加、去掉账号、发布时照位置重新编，3.9.6 起；--mine 带进这台设备上
/// 起过的）；cca team alias 改。成员设备上只有邮箱的补上、照 Team 给的用着的跟着改、自己改过的不动；管理员这台
/// 设备上也一样（3.9.6 起，以前不动）；两个 Team 给的别名撞了时后来的那个叫「Team 名-别名」
fn aliases(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    let admin_json = tdir(&admin, tid).join("admin.json");
    let alias_map = || fsx::read_json(&admin_json)["config"]["aliases"].clone();
    load(&admin, tid);
    assert_eq!(
        alias_map(),
        obj! { "alice@example.com" => "alice", "bob@example.com" => "测试组-2", "carol@example.com" => "测试组-1" },
        "照位置编：alice 起了别名，占着第 1 位"
    );
    // 多了一个账号：接在后面，排第 3
    lines(&admin, &["team-map", tid, "claude", "Dave@Example.com", "US-A"]);
    assert_eq!(
        alias_map(),
        obj! {
            "alice@example.com" => "alice", "bob@example.com" => "测试组-2", "carol@example.com" => "测试组-1",
            "dave@example.com" => "测试组-3",
        }
    );
    // 去掉 bob：后面的往前挪一位（dave 是 测试组-2）；再加一个 erin：排第 3
    lines(&admin, &["team-map", tid, "claude", "bob@example.com", "-"]);
    assert_eq!(
        alias_map(),
        obj! { "alice@example.com" => "alice", "dave@example.com" => "测试组-2", "carol@example.com" => "测试组-1" }
    );
    lines(&admin, &["team-map", tid, "claude", "erin@example.com", "US-A"]);
    lines(&admin, &["team-map", tid, "claude", "dave@example.com", "-"]);
    lines(&admin, &["team-map", tid, "claude", "bob@example.com", "US-B"]);
    assert_eq!(
        alias_map(),
        obj! {
            "alice@example.com" => "alice", "erin@example.com" => "测试组-2", "carol@example.com" => "测试组-1",
            "bob@example.com" => "测试组-3",
        }
    );
    assert!(!fsx::read_json(&admin_json).obj().contains_key("alias_n"), "不再记编到第几");
    // 另一个 Team：默认编的带着它的名字（给 frank 的是 设计组-1），和「测试组」的 测试组-1 不撞；给 hank 起的 own 和这台设备上的撞了
    let admin2 = fx.device("admin2");
    let (tid2, root2, _) = three(lines(&admin2, &["team-new", "设计 组", "--device", "desk"]));
    let tid2 = tid2.as_str();
    let (_srv2, url2, pin2) = fx.server(&root2, "srv2");
    lines(&admin2, &["team-attach", tid2, &url2, &pin2]);
    lines(&admin2, &["team-map", tid2, "claude", "frank@example.com", "US-C"]);
    lines(&admin2, &["team-map", tid2, "claude", "hank@example.com", "US-C"]);
    lines(&admin2, &["team-alias", tid2, "hank@example.com", "own"]);
    // 成员：只有邮箱的补上，加进来的带着 Team 给的；这台设备上起过的不动；Team 给的别名和这台设备上的（或者先加入的 Team 给的）撞了：叫「设计组-own」
    let bob = Device::new(&fx.d.join("bob"), "bob", &obj! { "alice@example.com" => "US-A", "own(erin@example.com)" => "US-A" });
    with_nodes(&bob);
    lines_in(&bob, &["team-join", "--name", "bob-mini"], &invite(&admin, tid, "bob-mini", &[]).0);
    lines_in(&bob, &["team-join", "--name", "bob-mini"], &invite(&admin2, tid2, "bob-mini", &[]).0);
    let said = team_apply(&bob);
    assert_in("已按「测试组」的配置，为 Claude 账号 alice@example.com 设置别名 alice", &said);
    assert_eq!(
        table(&bob),
        obj! {
            "alice(alice@example.com)" => "US-A", "own(erin@example.com)" => "US-A", "测试组-3(bob@example.com)" => "US-B",
            "设计组-1(frank@example.com)" => "US-C", "设计组-own(hank@example.com)" => "US-C",
        }
    );
    assert_eq!(team_apply(&bob), "", "再对一遍没有要改的");
    // 管理员改别名：照 Team 给的用着的跟着改（撞了以后换成的那个也是），自己起过的不动
    assert_eq!(code(&admin, &["team-alias", tid, "bob@example.com", "a b"]), "alias");
    assert_eq!(code(&admin, &["team-alias", tid, "bob@example.com", "alice"]), "alias", "同一个 Team 里别的账号叫这个");
    assert_eq!(code(&admin, &["team-alias", tid, "nobody@example.com", "x"]), "no_account");
    assert_eq!(code(&bob, &["team-alias", tid, "bob@example.com", "x"]), "not_admin");
    assert_eq!(
        lines(&admin, &["team-alias", tid, "claude:Bob@Example.com", "小王"]),
        ["测试组-3", "2"],
        "管理员自己这台和 bob 的配置变了"
    );
    assert_eq!(lines(&admin, &["team-alias", tid, "erin@example.com", "erin-x"]), ["测试组-2", "2"]);
    assert_eq!(lines(&admin2, &["team-alias", tid2, "frank@example.com", "f1"]), ["设计组-1", "2"]);
    assert_eq!(lines(&admin2, &["team-alias", tid2, "hank@example.com", "h1"]), ["own", "2"]);
    bob.ok(&["team-sync"]);
    let said = team_apply(&bob);
    assert_in("已按「测试组」的配置，将 Claude 账号 测试组-3（bob@example.com）的别名改为 小王", &said);
    assert_in("已按「设计 组」的配置，将 Claude 账号 设计组-1（frank@example.com）的别名改为 f1", &said);
    assert_in("已按「设计 组」的配置，将 Claude 账号 设计组-own（hank@example.com）的别名改为 h1", &said);
    assert_eq!(
        table(&bob),
        obj! {
            "alice(alice@example.com)" => "US-A", "own(erin@example.com)" => "US-A", "小王(bob@example.com)" => "US-B",
            "f1(frank@example.com)" => "US-C", "h1(hank@example.com)" => "US-C",
        }
    );
    // 这台设备上自己改了名字的：管理员再改，不跟着
    let mut mine = table(&bob);
    let node = sub(&mut mine, &[]).remove("小王(bob@example.com)").expect("账号表里有 小王(bob@example.com)");
    sub(&mut mine, &[]).insert("mybob(bob@example.com)", node);
    put(bob.cca.join("accounts.json"), &mine);
    team_apply(&bob);
    lines(&admin, &["team-alias", tid, "bob@example.com", "老王"]);
    bob.ok(&["team-sync"]);
    assert_not_in("别名改为", &team_apply(&bob));
    assert!(table(&bob).obj().contains_key("mybob(bob@example.com)"));
    // 管理员这台设备也照它自己的 Team 给的（3.9.6 起）：只有邮箱的补上，照计数编的「测试组-N」（以前管理员这台不记，没有记录）跟着改成照位置编的；
    // 自己起的不动
    lines(&admin, &["team-map", tid, "claude", "dan@example.com", "US-A"]);
    let own = obj! { "erin@example.com" => "US-A", "测试组-9(dan@example.com)" => "US-A", "mine(alice@example.com)" => "US-A" };
    put(admin.cca.join("accounts.json"), &own);
    with_nodes(&admin);
    admin.ok(&["team-sync"]);
    let said = team_apply(&admin);
    assert_in("已按「测试组」的配置，为 Claude 账号 erin@example.com 设置别名 erin-x", &said);
    assert_in("已按「测试组」的配置，将 Claude 账号 测试组-9（dan@example.com）的别名改为 测试组-4", &said);
    let now = table(&admin);
    let mine: Vec<(String, Value)> = now
        .obj()
        .iter()
        .filter(|(k, _)| ["alice", "dan", "erin"].iter().any(|n| k.contains(n)))
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect();
    assert_eq!(
        Value::Obj(Obj::from_pairs(mine)),
        obj! { "erin-x(erin@example.com)" => "US-A", "测试组-4(dan@example.com)" => "US-A", "mine(alice@example.com)" => "US-A" }
    );
    assert_eq!(team_apply(&admin), "", "再对一遍没有要改的");
    // 发布时补上：以前的 Team 里还没有别名的账号（3.5.3-beta.5 以前加进来的）也编上
    let admin2_json = tdir(&admin2, tid2).join("admin.json");
    let mut a = fsx::read_json(&admin2_json);
    sub(&mut a, &["config", "accounts", "claude"]).insert("gina@example.com", "US-D");
    put(&admin2_json, &a);
    assert_eq!(lines(&admin2, &["team-publish", tid2]), ["2", ""]);
    assert_eq!(
        fsx::read_json(&admin2_json)["config"]["aliases"],
        obj! { "frank@example.com" => "f1", "hank@example.com" => "h1", "gina@example.com" => "设计组-3" }
    );
}

/// 别名按工具记（3.5.3-beta.6 起）：各工具各自照账号在这个工具里排第几编号（「Team 的名字-N」）；同一个邮箱在两个工具里各有各的号，成员设备上各工具
/// 的账号表各用各的；cca team alias 写 工具:邮箱 只改这个工具里的、只写邮箱改它在的每个工具里的；3.5.3-beta.5 的 Team（alias_n 是一个数、没有
/// tool_aliases）发布时照各工具重新编（alias_n 去掉），成员设备上没有记录的旧编号跟着换；几个账号对调别名一次换好；cca team name 改 Team 的名字，
/// 成员设备跟着改，默认编的别名跟着换成新名字的
fn alias_per_tool(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    let admin_json = tdir(&admin, tid).join("admin.json");
    let adm = || fsx::read_json(&admin_json);
    load(&admin, tid);
    assert_eq!(
        adm()["config"]["tool_aliases"],
        obj! {
            "claude" => obj! { "alice@example.com" => "alice", "bob@example.com" => "测试组-2" },
            "codex" => obj! { "carol@example.com" => "测试组-1" },
        }
    );
    assert!(!adm().obj().contains_key("alias_n"), "3.9.6 起不记编到第几");
    // 3.5.3-beta.5 的 Team：alias_n 是一个数，别名只有按邮箱的那一份（各工具一起编：carol 是 team-2）
    let mut a = adm();
    sub(&mut a, &[]).insert("alias_n", 2);
    sub(&mut a, &["config"]).remove("tool_aliases").expect("config 里有 tool_aliases");
    let by_email = obj! { "alice@example.com" => "alice", "bob@example.com" => "team-1", "carol@example.com" => "team-2" };
    sub(&mut a, &["config"]).insert("aliases", by_email);
    put(&admin_json, &a);
    let listing = devices(&admin, tid);
    assert_eq!(
        list![&listing["tool_aliases"]["codex"], &listing["aliases"]["carol@example.com"]],
        list![obj! { "carol@example.com" => "测试组-1" }, "测试组-1"],
        "还没发布：管理页给的已经是按工具编好的样子"
    );
    assert!(!adm()["config"].obj().contains_key("tool_aliases"), "team devices 不改 admin.json 里的别名");
    // 成员设备：Codex 的账号表里有 carol，别名是旧版本照 team-2 补上的（没有记录）
    let m = Device::new(&fx.d.join("m"), "m", &obj! {});
    with_nodes(&m);
    put(m.cca.join("codex.json"), &obj! { "team-2(carol@example.com)" => "US-A" });
    let tables = || list![fsx::read_json(m.cca.join("accounts.json")), fsx::read_json(m.cca.join("codex.json"))];
    // 依次照 Team 的配置改这几个工具的账号表：它们在 stderr 上说的接在一起
    let apply = |tools: &[&str]| -> String { tools.iter().map(|tool| team_apply_as(&m, Some(*tool))).collect() };
    lines_in(&m, &["team-join", "--name", "m-mini"], &invite(&admin, tid, "m-mini", &[]).0);
    assert_eq!(
        adm()["config"]["tool_aliases"]["codex"],
        obj! { "carol@example.com" => "测试组-1" },
        "发布（发邀请）时照各工具重新编"
    );
    assert!(!adm().obj().contains_key("alias_n"), "以前的 alias_n 去掉");
    let said = apply(&["claude", "codex"]);
    assert!(
        said.contains("已按「测试组」的配置，将 ChatGPT 账号 team-2（carol@example.com）的别名改为 测试组-1"),
        "没有记录的旧编号跟着换：{said}"
    );
    let claude_table = obj! { "alice(alice@example.com)" => "US-A", "测试组-2(bob@example.com)" => "US-B" };
    assert_eq!(tables(), list![&claude_table, obj! { "测试组-1(carol@example.com)" => "US-A" }]);
    assert_eq!(apply(&["claude", "codex"]), "", "再对一遍没有要改的");
    // bob 在 Codex 里也有：Codex 里排第 2（测试组-2）；Claude 里也是第 2 个，按邮箱的那一份用它最前面那个工具（Claude）的（下面 Codex 里改了也不变）
    lines(&admin, &["team-map", tid, "codex", "bob@example.com", "US-A"]);
    assert_eq!(
        list![&adm()["config"]["tool_aliases"]["codex"], &adm()["config"]["aliases"]["bob@example.com"]],
        list![obj! { "carol@example.com" => "测试组-1", "bob@example.com" => "测试组-2" }, "测试组-2"]
    );
    m.ok(&["team-sync"]);
    let d = doc(&m, tid).1;
    assert_eq!(
        list![&d["tool_aliases"]["codex"]["bob@example.com"], &d["aliases"]["bob@example.com"]],
        list!["测试组-2", "测试组-2"],
        "配置里两份都带着：旧版本的设备照按邮箱的"
    );
    apply(&["claude", "codex"]);
    assert_eq!(
        tables(),
        list![&claude_table, obj! { "测试组-1(carol@example.com)" => "US-A", "测试组-2(bob@example.com)" => "US-A" }]
    );
    // 改别名：写了工具的只改这个工具里的；同一个工具里重名不行，别的工具里的可以；只写邮箱改它在的每个工具里的
    assert_eq!(code(&admin, &["team-alias", tid, "codex:bob@example.com", "测试组-1"]), "alias", "Codex 里 carol 已经叫 测试组-1");
    assert_eq!(code(&admin, &["team-alias", tid, "agy:bob@example.com", "x"]), "no_account");
    assert_eq!(
        lines(&admin, &["team-alias", tid, "codex:bob@example.com", "alice"]),
        ["测试组-2", "2"],
        "Claude 里的 alice 不碍事"
    );
    assert_eq!(adm()["config"]["aliases"]["bob@example.com"].str(), "测试组-2", "按邮箱的照 Claude 里的");
    m.ok(&["team-sync"]);
    assert_in("已按「测试组」的配置，将 ChatGPT 账号 测试组-2（bob@example.com）的别名改为 alice", &apply(&["claude", "codex"]));
    assert_eq!(
        tables(),
        list![&claude_table, obj! { "测试组-1(carol@example.com)" => "US-A", "alice(bob@example.com)" => "US-A" }]
    );
    assert_eq!(lines(&admin, &["team-alias", tid, "bob@example.com", "小王"]), ["测试组-2、alice", "2"]);
    m.ok(&["team-sync"]);
    apply(&["claude", "codex"]);
    assert_eq!(
        tables(),
        list![
            obj! { "alice(alice@example.com)" => "US-A", "小王(bob@example.com)" => "US-B" },
            obj! { "测试组-1(carol@example.com)" => "US-A", "小王(bob@example.com)" => "US-A" }
        ]
    );
    // 两个账号对调别名：成员设备上一次换好（要换走的账号原来的别名不算占着）
    lines(&admin, &["team-map", tid, "claude", "erin@example.com", "US-C"]);
    m.ok(&["team-sync"]);
    apply(&["claude", "codex"]);
    assert_eq!(tables()[0]["测试组-3(erin@example.com)"].str(), "US-C", "erin 排第 3");
    for (account, new) in
        [("claude:bob@example.com", "tmp"), ("claude:erin@example.com", "小王"), ("claude:bob@example.com", "测试组-2")]
    {
        lines(&admin, &["team-alias", tid, account, new]);
    }
    m.ok(&["team-sync"]);
    let said = apply(&["claude"]);
    assert_eq!(
        tables()[0],
        obj! { "alice(alice@example.com)" => "US-A", "测试组-2(bob@example.com)" => "US-B", "小王(erin@example.com)" => "US-C" },
        "{said}"
    );
    assert_eq!(apply(&["claude", "codex"]), "", "对调完了，再对一遍没有要改的");
    // 改 Team 的名字：管理员这台马上改，成员设备同步到新的一版时跟着改；这台设备上别的 Team 已经叫这个的不行
    assert_eq!(code(&admin, &["team-name", tid, " "]), "name");
    lines(&admin, &["team-new", "别的组", "--device", "studio"]);
    assert_eq!(code(&admin, &["team-name", tid, "别的组"]), "name", "这台设备上已经有叫这个的 Team");
    assert_eq!(code(&m, &["team-name", tid, "新组"]), "not_admin");
    assert_eq!(lines(&admin, &["team-name", tid, " 新组 "]), ["测试组", "新组", "2"], "管理员自己这台和 m 的配置变了");
    assert_eq!(fsx::read_json(tdir(&admin, tid).join("team.json"))["name"].str(), "新组");
    m.ok(&["team-sync"]);
    assert_eq!(list![&fsx::read_json(tdir(&m, tid).join("team.json"))["name"], &doc(&m, tid).1["name"]], list!["新组", "新组"]);
    // 照原来的名字默认编的别名换成新名字的（号不变），管理员起的不动；m 上照 Team 给的用着的跟着换
    assert_eq!(
        adm()["config"]["tool_aliases"],
        obj! {
            "claude" => obj! { "alice@example.com" => "alice", "bob@example.com" => "新组-2", "erin@example.com" => "小王" },
            "codex" => obj! { "carol@example.com" => "新组-1", "bob@example.com" => "小王" },
        }
    );
    let said = apply(&["claude", "codex"]);
    assert_in("已按「新组」的配置，将 Claude 账号 测试组-2（bob@example.com）的别名改为 新组-2", &said);
    assert_in("已按「新组」的配置，将 ChatGPT 账号 测试组-1（carol@example.com）的别名改为 新组-1", &said);
    assert_eq!(
        tables(),
        list![
            obj! { "alice(alice@example.com)" => "US-A", "新组-2(bob@example.com)" => "US-B", "小王(erin@example.com)" => "US-C" },
            obj! { "新组-1(carol@example.com)" => "US-A", "小王(bob@example.com)" => "US-A" }
        ]
    );
    // 和服务器对不上（假 curl：连不上）时名字不改，照原来的命令再来一次就行；发布没成时名字已经改了，原因里说照新名字发布
    let named = || fsx::read_json(tdir(&admin, tid).join("team.json"))["name"].str().to_string();
    let reply = admin.home.join("reply");
    fs::create_dir(&reply).expect("建 reply 目录");
    fsx::write(reply.join("team_members"), "000\n");
    assert_eq!((code(&admin, &["team-name", tid, "新组二"]).as_str(), named().as_str()), ("server", "新组"));
    fs::remove_file(reply.join("team_members")).expect("删 reply/team_members");
    fsx::write(reply.join("team_put"), "000\n");
    let r = admin.run(&["team-name", tid, "新组二"]);
    assert_eq!((r.code, r.out.split('\t').next().unwrap_or_default(), named().as_str()), (1, "publish", "新组二"), "{}", r.out);
    assert_in("名字已经改成「新组二」", &r.out);
    assert_in("cca team publish 新组二", &r.out);
    assert_eq!(
        adm()["config"]["tool_aliases"]["claude"]["bob@example.com"].str(),
        "新组二-2",
        "别名跟着名字一起改了，下次发布带上"
    );
    fs::remove_file(reply.join("team_put")).expect("删 reply/team_put");
    assert_eq!(lines(&admin, &["team-publish", "新组二"]), ["2", ""]);
    m.ok(&["team-sync"]);
    assert_eq!(fsx::read_json(tdir(&m, tid).join("team.json"))["name"].str(), "新组二");
    assert_in("Claude 账号 新组-2（bob@example.com）的别名改为 新组二-2", &apply(&["claude", "codex"]));
}

/// 以前默认编的 team-N（3.7.10 及以前）、照计数编的「Team 的名字-N」（3.9.5 及以前，管理员写成这个样子的也算）：管理页上已经是照位置编好的样子，
/// 下一次发布时存下来（以前的 alias_n 去掉），再算还是一样；成员设备上没有记录的 team-N 也跟着换；cca team alias 写这个样子的只收它照位置编的那个号
fn alias_migrate(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    let admin_json = tdir(&admin, tid).join("admin.json");
    let adm = || fsx::read_json(&admin_json);
    load(&admin, tid);
    lines(&admin, &["team-map", tid, "claude", "erin@example.com", "US-C"]);
    lines(&admin, &["team-map", tid, "claude", "dave@example.com", "US-C"]);
    // 3.7.10 的 Team：bob、erin、Codex 的 carol 是默认编的 team-N；dave 是管理员写的「测试组-2」（默认编的样子：也照位置重编）
    let old = obj! {
        "claude" => obj! {
            "alice@example.com" => "alice", "bob@example.com" => "team-1", "erin@example.com" => "team-2", "dave@example.com" => "测试组-2",
        },
        "codex" => obj! { "carol@example.com" => "team-1" },
    };
    let mut a = adm();
    sub(&mut a, &["config"]).insert("tool_aliases", old.clone());
    sub(&mut a, &[]).insert("alias_n", obj! { "claude" => 2, "codex" => 1 });
    put(&admin_json, &a);
    let want = obj! {
        "claude" => obj! {
            "alice@example.com" => "alice", "bob@example.com" => "测试组-2", "erin@example.com" => "测试组-3", "dave@example.com" => "测试组-4",
        },
        "codex" => obj! { "carol@example.com" => "测试组-1" },
    };
    assert_eq!(devices(&admin, tid)["tool_aliases"], want, "管理页上已经是照位置编好的样子");
    assert_eq!(adm()["config"]["tool_aliases"], old, "只算，不改 admin.json");
    // 成员设备：账号表里的 bob 是旧版本照 team-1 补上的（没有记录）
    let m = Device::new(&fx.d.join("m"), "m", &obj! { "team-1(bob@example.com)" => "US-B" });
    with_nodes(&m);
    lines_in(&m, &["team-join", "--name", "m-mini"], &invite(&admin, tid, "m-mini", &[]).0);
    assert_eq!(adm()["config"]["tool_aliases"], want, "发布（发邀请）时换好、存下来");
    assert!(!adm().obj().contains_key("alias_n"), "以前的 alias_n 去掉");
    let said = team_apply(&m);
    assert_in("已按「测试组」的配置，将 Claude 账号 team-1（bob@example.com）的别名改为 测试组-2", &said);
    let now = table(&m);
    assert_eq!(
        list![&now["测试组-2(bob@example.com)"], &now["测试组-3(erin@example.com)"], &now["测试组-4(dave@example.com)"]],
        list!["US-B", "US-C", "US-C"],
        "{said}"
    );
    assert_eq!(team_apply(&m), "", "再对一遍没有要改的");
    assert_eq!(
        lines(&admin, &["team-publish", tid]),
        ["0", ""],
        "再算还是一样：配置没变（管理员自己这台加 erin、dave 时拿到的就是照位置编的）"
    );
    // 默认编号的样子（以前的 team-N、「测试组-N」）只收它照位置编的那个（alice 排第 1：测试组-1），别的号说该叫什么
    for wrong in ["team-7", "team-1", "测试组-7"] {
        let r = admin.run(&["team-alias", tid, "alice@example.com", wrong]);
        assert_eq!((r.code, r.out.split('\t').next().unwrap_or_default()), (1, "alias"), "{wrong}：{}", r.out);
        assert_in("排第 1 个，默认别名是「测试组-1」", &r.out);
    }
    assert_eq!(lines(&admin, &["team-alias", tid, "alice@example.com", "测试组-1"])[0], "alice");
    assert_eq!(lines(&admin, &["team-publish", tid]), ["0", ""], "改完已经发布了：再发布没有要改的");
}

/// 管理员锁定别名（cca team alias Team --lock）：配置里带 alias_lock，成员设备上照 Team 给的用（自己改过的换回来，cca rename
/// 改不了：退出码 4），没别名的也补上；管理员这台不锁（自己起的不动，还能改）；解开以后又能改，现在用着的不变
fn alias_lock(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let m = Device::new(&fx.d.join("m"), "m", &obj! { "mine(alice@example.com)" => "US-A", "bob@example.com" => "US-B" });
    with_nodes(&m);
    lines_in(&m, &["team-join"], &invite(&admin, tid, "m-mini", &[]).0);
    team_apply(&m);
    assert_eq!(
        table(&m),
        obj! { "mine(alice@example.com)" => "US-A", "测试组-2(bob@example.com)" => "US-B" },
        "没锁定：自己起的不动"
    );
    assert!(!doc(&m, tid).1.obj().contains_key("alias_lock"), "没锁定时配置里没有这一项（和以前一样）");
    assert_eq!(m.run(&["rename", "测试组-2(bob@example.com)", "b2"]).code, 0);
    // 锁定：管理员自己这台和 m 的配置变了；名单里说锁定着
    assert_eq!(code(&m, &["team-alias-lock", tid, "on"]), "not_admin");
    assert_eq!(lines(&admin, &["team-alias-lock", tid, "on"]), ["测试组", "2"]);
    assert_eq!(lines(&admin, &["team-alias-lock", tid, "on"]), ["测试组", "0"], "已经锁定着：配置没变");
    assert_eq!(devices(&admin, tid)["alias_lock"], Value::Bool(true));
    assert_eq!(admin.ok(&["team-devices", tid]).split('\n').next(), Some("1"));
    m.ok(&["team-sync"]);
    assert_eq!(doc(&m, tid).1["alias_lock"], Value::Bool(true));
    let said = team_apply(&m);
    assert_in("已按「测试组」的配置，将 Claude 账号 mine（alice@example.com）的别名改为 alice", &said);
    let given = obj! { "alice(alice@example.com)" => "US-A", "测试组-2(bob@example.com)" => "US-B" };
    assert_eq!(table(&m), given, "自己改过的换回 Team 给的");
    assert_eq!(team_apply(&m), "", "再对一遍没有要改的");
    let r = m.run(&["rename", "alice(alice@example.com)", "x"]);
    assert_eq!(r.code, 4, "{}", r.out);
    assert_in("Team「测试组」", &r.out);
    assert_in("锁定", &r.out);
    assert!(table(&m).obj().contains_key("alice(alice@example.com)"));
    // 手改账号表也换回来；去掉了别名的也补上
    put(m.cca.join("accounts.json"), &obj! { "own(alice@example.com)" => "US-A", "bob@example.com" => "US-B" });
    team_apply(&m);
    assert_eq!(table(&m), given);
    // 不在 Team 里的账号照样能改
    put(m.cca.join("accounts.json"), &with(&table(&m), "zed@example.com", "US-C"));
    assert_eq!(m.run(&["rename", "zed@example.com", "z"]).code, 0);
    // 管理员这台不锁：自己起的不动，还能改
    put(admin.cca.join("accounts.json"), &obj! { "mybob(bob@example.com)" => "US-B" });
    with_nodes(&admin);
    admin.ok(&["team-sync"]);
    team_apply(&admin);
    assert!(table(&admin).obj().contains_key("mybob(bob@example.com)"));
    assert_eq!(admin.run(&["rename", "mybob(bob@example.com)", "b3"]).code, 0);
    // 改别名照样能改，各台设备跟着换
    lines(&admin, &["team-alias", tid, "bob@example.com", "小王"]);
    m.ok(&["team-sync"]);
    team_apply(&m);
    assert!(table(&m).obj().contains_key("小王(bob@example.com)"));
    // 解开：配置里没有这一项了；又能自己改，现在用着的不变
    assert_eq!(lines(&admin, &["team-alias-lock", tid, "off"]), ["测试组", "2"]);
    assert_eq!(devices(&admin, tid)["alias_lock"], Value::Bool(false));
    m.ok(&["team-sync"]);
    assert!(!doc(&m, tid).1.obj().contains_key("alias_lock"));
    team_apply(&m);
    assert!(table(&m).obj().contains_key("小王(bob@example.com)"));
    assert_eq!(m.run(&["rename", "小王(bob@example.com)", "mybob"]).code, 0);
    assert!(table(&m).obj().contains_key("mybob(bob@example.com)"));
}

/// 管理员照文件换掉配置、在前面插进一个账号（3.8.5 起没写别名的照位置编号：后面的挨个挪一位）：成员设备上同一轮里新加的账号直接用
/// Team 给的别名、只说一句添加了（加的那一刻那个别名还被要挪走的账号占着：以前先用撞了以后的「测试组-测试组-1」，之后一直不换回来），
/// 原来的挨个挪一位；Team 给的别名被这台设备自己的账号占着的用「测试组-测试组-4」，那个账号删掉以后换回 Team 给的（锁定了别名也一样）
fn alias_shift(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let f = fx.d.join("shift.json");
    let file = path_str(&f);
    lines(&admin, &["team-config", "export", tid, file]);
    let base = fsx::read_json(&f);
    // 照文件换掉配置：Claude 的账号照给的先后，都不写别名（照位置编成 测试组-1、测试组-2……）
    let apply_file = |claude: Value, lock: bool| {
        let mut e = with(&base, "alias_lock", lock);
        sub(&mut e, &["accounts"]).insert("claude", claude);
        put(&f, &e);
        let chk = lines(&admin, &["team-config", "check", tid, file]);
        lines(&admin, &["team-config", "apply", tid, file, "--sha", &chk[4]]);
    };
    apply_file(obj! { "bob@example.com" => "US-B", "dave@example.com" => "US-A", "erin@example.com" => "US-C" }, false);
    // 这台设备自己有个账号叫 测试组-4（后面 Team 给 erin 的就是它）
    let own = "测试组-4(own@example.com)";
    let m = Device::new(&fx.d.join("m"), "m", &obj! { own => "US-D" });
    with_nodes(&m);
    lines_in(&m, &["team-join"], &invite(&admin, tid, "m-mini", &[]).0);
    team_apply(&m);
    assert_eq!(
        table(&m),
        obj! {
            own => "US-D", "测试组-1(bob@example.com)" => "US-B", "测试组-2(dave@example.com)" => "US-A",
            "测试组-3(erin@example.com)" => "US-C",
        }
    );
    // 在前面插进 frank：frank 是 测试组-1，bob、dave、erin 挪成 2、3、4
    let four = || obj! { "frank@example.com" => "US-A", "bob@example.com" => "US-B", "dave@example.com" => "US-A", "erin@example.com" => "US-C" };
    apply_file(four(), false);
    m.ok(&["team-sync"]);
    let said = team_apply(&m);
    assert_in("按「测试组」的配置添加了 Claude 账号 测试组-1（frank@example.com），出口 US-A", &said);
    assert_in("已按「测试组」的配置，将 Claude 账号 测试组-1（bob@example.com）的别名改为 测试组-2", &said);
    assert_in("已按「测试组」的配置，将 Claude 账号 测试组-2（dave@example.com）的别名改为 测试组-3", &said);
    assert_in(
        "已按「测试组」的配置，将 Claude 账号 测试组-3（erin@example.com）的别名改为 测试组-测试组-4（「测试组-4」已经是 测试组-4（own@example.com） 的别名）",
        &said,
    );
    assert_not_in("（frank@example.com）的别名改为", &said);
    assert_not_in("测试组-测试组-1", &said);
    assert_eq!(
        table(&m),
        obj! {
            own => "US-D", "测试组-2(bob@example.com)" => "US-B", "测试组-3(dave@example.com)" => "US-A",
            "测试组-测试组-4(erin@example.com)" => "US-C", "测试组-1(frank@example.com)" => "US-A",
        }
    );
    assert_eq!(team_apply(&m), "", "再对一遍没有要改的（测试组-4 还被占着）");
    // 锁定别名：没有要改的；删掉这台设备自己的 own（测试组-4 空出来了）：erin 换回 Team 给的
    apply_file(four(), true);
    m.ok(&["team-sync"]);
    assert_eq!(team_apply(&m), "", "锁定了：撞了以后的那个也算 Team 给的");
    let mut now = table(&m);
    sub(&mut now, &[]).remove(own);
    put(m.cca.join("accounts.json"), &now);
    assert_in("已按「测试组」的配置，将 Claude 账号 测试组-测试组-4（erin@example.com）的别名改为 测试组-4", &team_apply(&m));
    assert_eq!(table(&m)["测试组-4(erin@example.com)"].str(), "US-C");
    assert_eq!(team_apply(&m), "", "再对一遍没有要改的");
}

/// Team 起的别名、Team 不再给这个账号了（这台设备本来就有的账号留着）：没人要就留着；Team 把它给了别的账号就让出来、改回只写邮箱，新给的
/// 直接用它（以前新给的叫「测试组-测试组-2」，原来那个一直占着）。这台设备上自己起了别名的账号不跟着 Team，恢复默认别名时才要它：
/// 也一样让出来（plan、all 里单独一行 -）
fn alias_stale(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let f = fx.d.join("stale.json");
    let file = path_str(&f);
    lines(&admin, &["team-config", "export", tid, file]);
    let base = fsx::read_json(&f);
    // 照文件换掉配置：Claude 的账号照给的先后，都不写别名（照位置编成 测试组-1、测试组-2……）
    let apply_file = |claude: Value| {
        let mut e = base.clone();
        sub(&mut e, &["accounts"]).insert("claude", claude);
        put(&f, &e);
        let chk = lines(&admin, &["team-config", "check", tid, file]);
        lines(&admin, &["team-config", "apply", tid, file, "--sha", &chk[4]]);
    };
    apply_file(obj! { "bob@example.com" => "US-B", "dave@example.com" => "US-A", "frank@example.com" => "US-C" });
    // 这台设备本来就有 dave、frank（只写邮箱），还有自己起了别名的 gina、hal
    let m = Device::new(
        &fx.d.join("m"),
        "m",
        &obj! {
            "dave@example.com" => "US-D", "frank@example.com" => "US-D", "x0(gina@example.com)" => "US-D",
            "x1(hal@example.com)" => "US-D",
        },
    );
    with_nodes(&m);
    lines_in(&m, &["team-join"], &invite(&admin, tid, "m-mini", &[]).0);
    team_apply(&m);
    assert_eq!(
        table(&m),
        obj! {
            "测试组-2(dave@example.com)" => "US-A", "测试组-3(frank@example.com)" => "US-C", "x0(gina@example.com)" => "US-D",
            "x1(hal@example.com)" => "US-D", "测试组-1(bob@example.com)" => "US-B",
        }
    );
    // 不再给 dave、frank：别名没人要，留着；它们是这台设备本来就有的：说一声，等用户定删除还是保留（3.9.6 起）
    apply_file(obj! { "bob@example.com" => "US-B" });
    m.ok(&["team-sync"]);
    let said = team_apply(&m);
    assert_not_in("别名", &said);
    assert_in(
        "! 「测试组」不再为这台设备分配 Claude 账号 测试组-2（dave@example.com）。它原本就在这台设备上，暂时留在账号列表中",
        &said,
    );
    assert_in(
        "! 「测试组」不再为这台设备分配 Claude 账号 测试组-3（frank@example.com）。它原本就在这台设备上，暂时留在账号列表中",
        &said,
    );
    assert!(
        table(&m).obj().contains_key("测试组-2(dave@example.com)") && table(&m).obj().contains_key("测试组-3(frank@example.com)")
    );
    // 测试组-2 给了新加的 erin：dave 让出来、只写邮箱，erin 直接用它；frank 的 测试组-3 还是没人要
    apply_file(obj! { "bob@example.com" => "US-B", "erin@example.com" => "US-A" });
    m.ok(&["team-sync"]);
    let said = team_apply(&m);
    assert_in("按「测试组」的配置添加了 Claude 账号 测试组-2（erin@example.com），出口 US-A", &said);
    assert_in(
        "Claude 账号 测试组-2（dave@example.com）的别名原本由 Team 设置，现在没有 Team 再为它设置别名：已按「测试组」的配置让给 测试组-2（erin@example.com），这个账号改为只显示邮箱",
        &said,
    );
    assert_not_in("测试组-测试组", &said);
    assert_eq!(
        table(&m),
        obj! {
            "dave@example.com" => "US-A", "测试组-3(frank@example.com)" => "US-C", "x0(gina@example.com)" => "US-D",
            "x1(hal@example.com)" => "US-D", "测试组-1(bob@example.com)" => "US-B", "测试组-2(erin@example.com)" => "US-A",
        }
    );
    assert_eq!(team_apply(&m), "", "再对一遍没有要改的");
    // 测试组-3 给了 gina：她的别名是这台设备上自己起的，不跟（frank 照样留着）；恢复默认别名时要它，frank 让出来
    apply_file(obj! { "bob@example.com" => "US-B", "erin@example.com" => "US-A", "gina@example.com" => "US-D" });
    m.ok(&["team-sync"]);
    assert_not_in("别名", &team_apply(&m));
    let plan = lines(&m, &["alias-reset", "plan", "-"]);
    let (head, rest) = plan.split_first().expect("有第一行");
    assert!(head.starts_with("1\t") && head.split('\t').nth(2) == Some("0"), "{plan:?}");
    assert_eq!(
        rest,
        [
            ">\tClaude 账号 x0（gina@example.com） → 测试组-3",
            "-\tClaude 账号 测试组-3（frank@example.com）：别名「测试组-3」原本由 Team 设置，现在没有 Team 再为它设置别名，让给 x0（gina@example.com）后只显示邮箱",
        ]
    );
    assert_eq!(lines(&m, &["alias-reset", "all", "-"]), plan);
    let now = table(&m);
    assert!(now.obj().contains_key("frank@example.com") && now.obj().contains_key("测试组-3(gina@example.com)"), "{now:?}");
    assert_eq!(team_apply(&m), "", "再对一遍没有要改的");
    // 一个账号改回 Team 给的（alias-reset apply）也一样：frank 又给了这台设备（排第 4：补上 测试组-4），又不再给，测试组-4 给了 hal
    let four =
        |e: &str| obj! { "bob@example.com" => "US-B", "erin@example.com" => "US-A", "gina@example.com" => "US-D", e => "US-D" };
    apply_file(four("frank@example.com"));
    m.ok(&["team-sync"]);
    assert_in("为 Claude 账号 frank@example.com 设置别名 测试组-4", &team_apply(&m));
    apply_file(four("hal@example.com"));
    m.ok(&["team-sync"]);
    assert_not_in("别名", &team_apply(&m));
    let r = m.run(&["alias-reset", "apply", "x1(hal@example.com)", tid]);
    assert_eq!((r.code, r.out.trim()), (0, "测试组-4(hal@example.com)\t测试组"), "{}", r.err);
    assert_in(
        "Claude 账号 测试组-4（frank@example.com）的别名原本由 Team 设置，现在没有 Team 再为它设置别名：已让给 测试组-4（hal@example.com），这个账号改为只显示邮箱",
        &r.err,
    );
    let now = table(&m);
    assert!(now.obj().contains_key("frank@example.com") && now.obj().contains_key("测试组-4(hal@example.com)"), "{now:?}");
    assert_eq!(team_apply(&m), "", "再对一遍没有要改的");
}

/// 两个 Team 给了同一个别名（各给各的账号）：先加入的那个 Team 给的用它，后加入的叫「Team 名-别名」，和哪个账号先来、现在谁用着无关；
/// 先加入的不再要它了，后加入的换回去
fn alias_priority(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let admin2 = fx.device("admin2");
    let (tid2, root2, _) = three(lines(&admin2, &["team-new", "设计 组", "--device", "desk"]));
    let tid2 = tid2.as_str();
    let (_srv2, url2, pin2) = fx.server(&root2, "srv2");
    lines(&admin2, &["team-attach", tid2, &url2, &pin2]);
    lines(&admin2, &["team-map", tid2, "claude", "hank@example.com", "US-C"]);
    lines(&admin2, &["team-alias", tid2, "hank@example.com", "zed"]);
    let m = Device::new(&fx.d.join("m"), "m", &obj! { "own(own@example.com)" => "US-D" });
    with_nodes(&m);
    lines_in(&m, &["team-join", "--name", "m-mini"], &invite(&admin, tid, "m-mini", &[]).0);
    lines_in(&m, &["team-join", "--name", "m-mini"], &invite(&admin2, tid2, "m-mini", &[]).0);
    team_apply(&m);
    assert!(table(&m).obj().contains_key("zed(hank@example.com)"), "hank 先来，用着 zed");
    // 先加入的「测试组」把 zed 给了 bob：bob 用它，hank 换成「设计组-zed」
    lines(&admin, &["team-alias", tid, "claude:bob@example.com", "zed"]);
    m.ok(&["team-sync"]);
    let said = team_apply(&m);
    assert_in("已按「测试组」的配置，将 Claude 账号 测试组-2（bob@example.com）的别名改为 zed", &said);
    assert_in(
        "已按「设计 组」的配置，将 Claude 账号 zed（hank@example.com）的别名改为 设计组-zed（「zed」已经是 zed（bob@example.com） 的别名）",
        &said,
    );
    assert_eq!(team_apply(&m), "", "再对一遍没有要改的");
    // 「测试组」给 bob 换了别的：hank 换回 zed
    lines(&admin, &["team-alias", tid, "claude:bob@example.com", "b1"]);
    m.ok(&["team-sync"]);
    let said = team_apply(&m);
    assert_in("已按「设计 组」的配置，将 Claude 账号 设计组-zed（hank@example.com）的别名改为 zed", &said);
    assert!(table(&m).obj().contains_key("zed(hank@example.com)") && table(&m).obj().contains_key("b1(bob@example.com)"));
    assert_eq!(team_apply(&m), "", "再对一遍没有要改的");
}

/// 恢复默认别名（py alias-reset，3.8.6 起；bash 的 cca rename 账号 --team、cca team reset-aliases 在回归里）：bob（Claude）、carol（Codex）在
/// 「测试组」「设计 组」里都有别名。列出能改回哪几个 Team 给的（这台设备照的是哪个、和账号表里的一样不一样、锁定了没有）；改回选的那个
/// Team 给的、记下以后跟着它改（不再照加入的先后）；自己改了别名就不跟了；后加入的 Team 锁定了别名只在选了它时算，先加入的锁定了别名时
/// 只能用它的（选过的也换回来）；没有 Team 给它别名、这个 Team 没给它别名、新的别名和别的账号的撞了时不改；一次改回所有账号（三种工具的）：
/// 先说在几个 Team 里的有几个、各 Team 给了其中几个，再算要改哪些（撞了的这次不改），改的和算的一样；管理员这台设备改回以后也跟着 Team 改；
/// App 的账号带着能改回哪几个（team_aliases）
fn alias_reset(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let admin2 = fx.device("admin2");
    let (tid2, root2, _) = three(lines(&admin2, &["team-new", "设计 组", "--device", "desk"]));
    let tid2 = tid2.as_str();
    let (_srv2, url2, pin2) = fx.server(&root2, "srv2");
    lines(&admin2, &["team-attach", tid2, &url2, &pin2]);
    lines(&admin2, &["team-map", tid2, "claude", "bob@example.com", "US-B"]);
    lines(&admin2, &["team-map", tid2, "codex", "carol@example.com", "US-A"]);
    let m = Device::new(&fx.d.join("m"), "m", &obj! { "bob@example.com" => "US-B", "zed@example.com" => "US-D" });
    with_nodes(&m);
    lines_in(&m, &["team-join", "--name", "m-mini"], &invite(&admin, tid, "m-mini", &[]).0);
    lines_in(&m, &["team-join", "--name", "m-mini"], &invite(&admin2, tid2, "m-mini", &[]).0);
    team_apply(&m);
    let codex = || fsx::read_json(m.cca.join("codex.json"));
    assert_eq!(
        table(&m),
        obj! { "alice(alice@example.com)" => "US-A", "测试组-2(bob@example.com)" => "US-B", "zed@example.com" => "US-D" },
        "在几个 Team 里的照加入的先后"
    );
    assert_eq!(codex(), obj! { "测试组-1(carol@example.com)" => "US-A" });
    let ch = |dev: &Device, key: &str| lines(dev, &["alias-reset", "choices", key]);
    let ap = |dev: &Device, key: &str, team: &str| dev.run(&["alias-reset", "apply", key, team]);
    // 这台设备上 Claude 的账号记着选了哪几个 Team 的（排好序）
    let chosen = |dev: &Device| -> Vec<String> {
        let c = fsx::read_json(dev.cca.join("config.json"));
        let recs =
            c.get("team_alias").map(|r| r.obj().values().filter_map(|x| x.get("tid")).map(|v| v.str().to_string()).collect());
        let mut v: Vec<String> = recs.unwrap_or_default();
        v.sort();
        v
    };
    let gui = |dev: &Device| {
        let r = dev.run_with(&["gui-state"], "", &[("CCA_RO", "1")]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        json::parse(&r.out).unwrap_or_else(|e| panic!("gui-state 的输出不是 JSON：{e}"))
    };
    let acct = |state: &Value, tool: &str, key: &str| -> Value {
        let found = state["tools"]
            .list()
            .iter()
            .filter(|t| t["id"] == Value::from(tool))
            .flat_map(|t| t["accounts"].list())
            .find(|a| a["key"] == Value::from(key));
        found.unwrap_or_else(|| panic!("gui-state 里没有 {tool} 的 {key}")).clone()
    };

    // 能改回哪几个：照加入的先后，照的是先加入的那个
    let bob1 = "测试组-2(bob@example.com)";
    assert_eq!(
        ch(&m, bob1),
        [
            "测试组-2（bob@example.com）".to_string(),
            format!("{tid}\t测试组\t测试组-2\tnow,same"),
            format!("{tid2}\t设计 组\t设计组-1\t")
        ]
    );
    assert_eq!(ch(&m, "alice(alice@example.com)")[1..], [format!("{tid}\t测试组\talice\tnow,same")]);
    assert_eq!(ch(&m, "zed@example.com"), ["zed@example.com"], "没有 Team 给它别名：只有第一行");
    let s = gui(&m);
    assert_eq!(
        acct(&s, "claude", bob1)["team_aliases"],
        list![
            obj! { "team" => tid, "name" => "测试组", "alias" => "测试组-2" },
            obj! { "team" => tid2, "name" => "设计 组", "alias" => "设计组-1" }
        ]
    );
    assert_eq!(acct(&s, "claude", "zed@example.com")["team_aliases"], list![]);
    assert_eq!(acct(&s, "codex", "测试组-1(carol@example.com)")["team_aliases"].list().len(), 2);

    // 改回「设计 组」给的：记下选的是它，以后照它
    let r = ap(&m, bob1, tid2);
    assert_eq!((r.code, r.out.as_str()), (0, "设计组-1(bob@example.com)\t设计 组\n"), "{}", r.err);
    let bob2 = "设计组-1(bob@example.com)";
    assert!(table(&m).obj().contains_key(bob2) && !table(&m).obj().contains_key(bob1));
    assert_eq!(chosen(&m), [tid2]);
    assert_eq!(team_apply(&m), "", "照选的那个：不改回先加入的那个给的");
    assert_eq!(ch(&m, bob2)[1..], [format!("{tid}\t测试组\t测试组-2\t"), format!("{tid2}\t设计 组\t设计组-1\tnow,same")]);
    let r = ap(&m, bob2, tid2);
    assert_eq!((r.code, r.out.as_str()), (0, "设计组-1(bob@example.com)\t设计 组\n"), "本来就是：键不变");
    // 两个 Team 的管理员都改了它的别名：只跟选的那个
    lines(&admin, &["team-alias", tid, "bob@example.com", "小王"]);
    lines(&admin2, &["team-alias", tid2, "bob@example.com", "b2"]);
    m.ok(&["team-sync"]);
    assert_in("已按「设计 组」的配置，将 Claude 账号 设计组-1（bob@example.com）的别名改为 b2", &team_apply(&m));
    assert!(table(&m).obj().contains_key("b2(bob@example.com)"));
    // 自己改了别名：不跟了，也不再记着选的 Team；默认的又是先加入的那个
    assert_eq!(m.ok(&["rename", "b2(bob@example.com)", "mybob"]), "mybob(bob@example.com)\n");
    assert!(chosen(&m).is_empty());
    lines(&admin2, &["team-alias", tid2, "bob@example.com", "b3"]);
    m.ok(&["team-sync"]);
    assert_not_in("别名改为", &team_apply(&m));
    assert_eq!(ch(&m, "mybob(bob@example.com)")[1..], [format!("{tid}\t测试组\t小王\tnow"), format!("{tid2}\t设计 组\tb3\t")]);
    // 改回先加入的「测试组」给的：又跟着它
    let r = ap(&m, "mybob(bob@example.com)", tid);
    assert_eq!((r.code, r.out.as_str()), (0, "小王(bob@example.com)\t测试组\n"), "{}", r.err);
    assert_eq!(chosen(&m), [tid]);

    // 后加入的「设计 组」锁定了别名：照的是「测试组」，照样能自己改；选了「设计 组」以后照它的锁定（cca rename 改不了）
    let wang = "小王(bob@example.com)";
    lines(&admin2, &["team-alias-lock", tid2, "on"]);
    m.ok(&["team-sync"]);
    assert_eq!(team_apply(&m), "");
    assert_eq!(ch(&m, wang)[1..], [format!("{tid}\t测试组\t小王\tnow,same"), format!("{tid2}\t设计 组\tb3\tlocked")]);
    assert_eq!(
        acct(&gui(&m), "claude", wang)["team_aliases"],
        list![
            obj! { "team" => tid, "name" => "测试组", "alias" => "小王" },
            obj! { "team" => tid2, "name" => "设计 组", "alias" => "b3", "locked" => true }
        ],
        "锁定了别名的 Team 写 locked"
    );
    assert_eq!(m.run(&["rename", wang, "小王"]).code, 0, "没锁定");
    assert_eq!(acct(&gui(&m), "claude", wang)["alias_locked"], Value::Bool(false));
    let r = ap(&m, wang, tid2);
    assert_eq!((r.code, r.out.as_str()), (0, "b3(bob@example.com)\t设计 组\n"), "{}", r.err);
    let r = m.run(&["rename", "b3(bob@example.com)", "x"]);
    assert_eq!(r.code, 4, "{}", r.out);
    assert_in("Team「设计 组」", &r.out);
    assert_eq!(acct(&gui(&m), "claude", "b3(bob@example.com)")["alias_locked"], Value::Bool(true));
    // 先加入的「测试组」锁定了别名：照它的（选过的也换回来、不再记着），只能选它
    lines(&admin, &["team-alias-lock", tid, "on"]);
    m.ok(&["team-sync"]);
    assert_in("已按「测试组」的配置，将 Claude 账号 b3（bob@example.com）的别名改为 小王", &team_apply(&m));
    assert_eq!(ch(&m, wang)[1..], [format!("{tid}\t测试组\t小王\tnow,same,locked")]);
    assert!(chosen(&m).is_empty());
    assert_eq!(
        acct(&gui(&m), "claude", wang)["team_aliases"],
        list![obj! { "team" => tid, "name" => "测试组", "alias" => "小王", "locked" => true }]
    );
    let r = ap(&m, wang, tid2);
    assert_eq!(r.code, 4, "{}", r.out);
    assert_in("Team「测试组」", &r.out);
    assert!(table(&m).obj().contains_key(wang));
    lines(&admin, &["team-alias-lock", tid, "off"]);
    lines(&admin2, &["team-alias-lock", tid2, "off"]);
    m.ok(&["team-sync"]);
    assert_eq!(team_apply(&m), "", "解开了：现在用着的不变");

    // 改不了的：没有 Team 给它别名、这个 Team 没给它别名（退出码 5），新的别名和别的账号的撞了（退出码 3），什么都不改
    let r = ap(&m, "zed@example.com", tid);
    assert_eq!(r.code, 5, "{}", r.out);
    assert_in("没有 Team 给的别名", &r.out);
    let r = ap(&m, "alice(alice@example.com)", tid2);
    assert_eq!(r.code, 5, "{}", r.out);
    assert_in("给了的是「测试组」", &r.out);
    put(m.cca.join("codex.json"), &with(&codex(), "设计组-1(yan@example.com)", "US-C"));
    let r = m.run_with(&["alias-reset", "apply", "测试组-1(carol@example.com)", tid2], "", &[("CCA_TOOL", "codex")]);
    assert_eq!(r.code, 3, "{}", r.out);
    assert_in("别名「设计组-1」已经用在 设计组-1（yan@example.com） 上了", &r.out);
    assert!(codex().obj().contains_key("测试组-1(carol@example.com)"));
    // Team 写名字、编号、编号的开头都认
    assert_eq!(lines(&m, &["alias-reset", "team", "设计 组"]), [tid2]);
    assert_eq!(lines(&m, &["alias-reset", "team", &tid2[..6]]), [tid2]);
    let r = m.run(&["alias-reset", "team", "没有这个组"]);
    assert_eq!(r.code, 5, "{}", r.out);
    assert_in("没有叫「没有这个组」的 Team", &r.out);

    // 一次改回所有账号的（三种工具的）：在几个 Team 里都有别名的有几个、是谁，这些账号在的 Team 各给了其中几个
    assert_eq!(
        lines(&m, &["alias-reset", "teams"]),
        [
            "2\tClaude 账号 小王（bob@example.com）、ChatGPT 账号 测试组-1（carol@example.com）".to_string(),
            format!("{tid}\t测试组\t2"),
            format!("{tid2}\t设计 组\t2"),
        ]
    );
    // 优先用「设计 组」的：bob 改成它给的；alice 只有「测试组」给的、本来就是；carol 要改成的被 yan 占着：这次不改。只算不改，改的和算的一样。
    // 第一行最后是这张单子的编号（16 个十六进制字符：cca 不交互时的同意 alias_reset 的范围），优先的 Team、服务器、单子一样它就一样
    let sum = |v: &[String]| v[0].rsplit_once('\t').map(|(_, s)| s.to_string()).unwrap_or_default();
    let heads = |v: Vec<String>| -> Vec<String> {
        let s = sum(&v);
        assert!(s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()), "{v:?}");
        let mut v = v;
        v[0] = v[0][..v[0].len() - 17].to_string();
        v
    };
    let plan = lines(&m, &["alias-reset", "plan", tid2]);
    assert_eq!(
        heads(plan.clone()),
        [
            "1\t1\t1",
            ">\tClaude 账号 小王（bob@example.com） → b3",
            "!\tChatGPT 账号 测试组-1（carol@example.com）：「设计组-1」已经是 设计组-1（yan@example.com） 的别名",
        ]
    );
    assert_eq!(lines(&m, &["alias-reset", "plan", tid2]), plan, "再算一次，编号一样");
    assert_ne!(sum(&lines(&m, &["alias-reset", "plan", tid])), sum(&plan), "优先的 Team 不一样");
    // 只算会话经一台服务器中转的（远程管理：那台手机看得到的账号）：这几个账号的会话都走「测试组」的服务器（先加入的、给了它们的），
    // 「设计 组」的一个都不算（照样算占着别名）；编号里算着是哪台服务器
    let via = lines(&m, &["alias-reset", "plan", tid2, tid]);
    assert_eq!(heads(via.clone()), heads(plan.clone()));
    assert_ne!(sum(&via), sum(&plan));
    assert_eq!(heads(lines(&m, &["alias-reset", "plan", tid2, tid2])), ["0\t0\t0"]);
    assert_eq!(lines(&m, &["alias-reset", "teams", tid2]), ["0\t"]);
    assert_eq!(lines(&m, &["alias-reset", "teams", tid]), lines(&m, &["alias-reset", "teams"]));
    assert_ne!(m.run(&["alias-reset", "plan", tid2, "不是编号"]).code, 0);
    assert!(table(&m).obj().contains_key(wang), "plan 只算不改");
    assert!(chosen(&m).is_empty());
    assert_eq!(lines(&m, &["alias-reset", "all", tid2]), plan);
    assert_eq!(
        table(&m),
        obj! { "alice(alice@example.com)" => "US-A", "b3(bob@example.com)" => "US-B", "zed@example.com" => "US-D" }
    );
    let mut both = vec![tid.to_string(), tid2.to_string()];
    both.sort();
    assert_eq!(chosen(&m), both, "bob 记着「设计 组」，alice 记着「测试组」");
    assert!(codex().obj().contains_key("测试组-1(carol@example.com)"), "撞了的没改");
    assert_eq!(team_apply(&m), "");
    // 没写优先哪个：照各个账号选过的（carol 没选过：照先加入的，本来就是）；优先「测试组」：bob 改回它给的
    assert_eq!(heads(lines(&m, &["alias-reset", "plan", "-"])), ["0\t3\t0"]);
    assert_eq!(heads(lines(&m, &["alias-reset", "plan", tid])), ["1\t2\t0", ">\tClaude 账号 b3（bob@example.com） → 小王"]);

    // 管理员这台设备（3.9.6 起和成员设备一样）：自己起的不跟；改回以后跟着改
    put(admin.cca.join("accounts.json"), &obj! { "mybob(bob@example.com)" => "US-B" });
    with_nodes(&admin);
    admin.ok(&["team-sync"]);
    team_apply(&admin);
    assert!(table(&admin).obj().contains_key("mybob(bob@example.com)"));
    assert_eq!(ch(&admin, "mybob(bob@example.com)")[1..], [format!("{tid}\t测试组\t小王\tnow")]);
    let r = ap(&admin, "mybob(bob@example.com)", tid);
    assert_eq!((r.code, r.out.as_str()), (0, "小王(bob@example.com)\t测试组\n"), "{}", r.err);
    lines(&admin, &["team-alias", tid, "bob@example.com", "老王"]);
    admin.ok(&["team-sync"]);
    assert_in("已按「测试组」的配置，将 Claude 账号 小王（bob@example.com）的别名改为 老王", &team_apply(&admin));
    assert!(table(&admin).obj().contains_key("老王(bob@example.com)"), "{:?}", table(&admin));
    // 自己又改了别名：不跟了
    assert_eq!(admin.ok(&["rename", "老王(bob@example.com)", "mybob"]), "mybob(bob@example.com)\n");
    lines(&admin, &["team-alias", tid, "bob@example.com", "大王"]);
    admin.ok(&["team-sync"]);
    assert_not_in("别名改为", &team_apply(&admin));
    assert!(table(&admin).obj().contains_key("mybob(bob@example.com)"));
}

/// Team 不再给这台设备本来就有的账号（3.9.6 起）：不自动移出，说一声、记在 team_dropped，等用户定（py team-dropped：列出来、核对要删的
/// （pick，3.9.18 起：删除由 bash 照 cca rm 做，回归里测）、保留，3.9.17 以前的 App、手机请的移出（park）；_gui state 的账号带着 team_dropped）。
/// 移出照 Team 加进来的那样（登录留着；开着命令行会话的等会话结束；再给回来照原来的键加回来），保留的以后不再问。3.9.5 及以前没有 team_given：成员设备上 team_alias 记着的、管理员这台上它自己的 Team 照位置编的认得出是 Team 起的，
/// 这台设备自己起的（恰好像「测试组-N」也一样）不问
fn dropped_accounts(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    // alice、bob 是这台设备本来就有的（bob 起过别名），zed 是它自己的
    let own = obj! { "alice@example.com" => "US-D", "mine(bob@example.com)" => "US-D", "zed@example.com" => "US-D" };
    let m = Device::new(&fx.d.join("m"), "m", &own);
    with_nodes(&m);
    lines_in(&m, &["team-join", "--name", "m-mini"], &invite(&admin, tid, "m-mini", &[]).0);
    team_apply(&m);
    let dropped = || lines(&m, &["team-dropped"]);
    assert!(dropped().is_empty(), "Team 都给着");
    let (alice, bob) = (ident("alice@example.com"), ident("bob@example.com"));
    let by = obj! { "team" => tid, "name" => "测试组" };
    assert_eq!(m.config()["team_given"], obj! { &alice => by.clone(), &bob => by.clone() }, "Team 给着的本来就有的账号记下来");
    let gui = || {
        let r = m.run_with(&["gui-state"], "", &[("CCA_RO", "1")]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        let s = json::parse(&r.out).unwrap_or_else(|e| panic!("gui-state 的输出不是 JSON：{e}"));
        let accts = s["tools"].list().iter().find(|t| t["id"] == Value::from("claude")).map(|t| t["accounts"].clone());
        let rows = accts.expect("gui-state 里有 Claude");
        let marks: Vec<(String, Value)> = rows
            .list()
            .iter()
            .map(|a| (a["key"].str().to_string(), a.get("team_dropped").cloned().unwrap_or(Value::Null)))
            .collect();
        marks
    };
    assert!(gui().iter().all(|(_, d)| *d == Value::Null), "Team 都给着：没有 team_dropped");
    // 管理员把 alice、bob 从 Team 里去掉：留在账号表里（别名、节点照旧），说一声（只说一次），列出来
    lines(&admin, &["team-map", tid, "claude", "bob@example.com", "-"]);
    lines(&admin, &["team-map", tid, "claude", "alice@example.com", "-"]);
    m.ok(&["team-sync"]);
    let said = team_apply(&m);
    assert_in(
        "! 「测试组」不再为这台设备分配 Claude 账号 mine（bob@example.com）。它原本就在这台设备上，暂时留在账号列表中；运行 cca team dropped 可以选择删除或保留",
        &said,
    );
    assert_in(
        "! 「测试组」不再为这台设备分配 Claude 账号 alice（alice@example.com）。它原本就在这台设备上，暂时留在账号列表中",
        &said,
    );
    assert_eq!(team_apply(&m), "", "说过了：不再说");
    assert_eq!(
        table(&m),
        obj! { "alice(alice@example.com)" => "US-A", "mine(bob@example.com)" => "US-B", "zed@example.com" => "US-D" }
    );
    assert_eq!(
        dropped(),
        [
            format!("claude\talice(alice@example.com)\t{tid}\tClaude\talice（alice@example.com）\t测试组"),
            format!("claude\tmine(bob@example.com)\t{tid}\tClaude\tmine（bob@example.com）\t测试组"),
        ],
        "照账号表的先后"
    );
    assert_eq!(
        gui(),
        [
            ("alice(alice@example.com)".to_string(), obj! { "team" => tid, "name" => "测试组" }),
            ("mine(bob@example.com)".to_string(), obj! { "team" => tid, "name" => "测试组" }),
            ("zed@example.com".to_string(), Value::Null),
        ],
        "App 照 team_dropped 问"
    );
    // 写法不对、不是还没定的那些：什么都不改
    for (argv, want) in [
        (&["team-dropped", "park"][..], "usage"),
        (&["team-dropped", "park", "all", "claude:bob@example.com"][..], "usage"),
        (&["team-dropped", "park", "bob@example.com"][..], "usage"),
        (&["team-dropped", "park", "gemini:bob@example.com"][..], "usage"),
        (&["team-dropped", "drop", "all"][..], "usage"),
        (&["team-dropped", "park", "claude:zed@example.com"][..], "no_account"),
        (&["team-dropped", "keep", "codex:bob@example.com"][..], "no_account"),
        (&["team-dropped", "pick"][..], "usage"),
        (&["team-dropped", "pick", "all", "all"][..], "usage"),
        (&["team-dropped", "pick", "claude:zed@example.com"][..], "no_account"),
    ] {
        assert_eq!(code(&m, argv), want, "{argv:?}");
    }
    // pick（cca team dropped delete 先用它核对）：一行一个「工具、键、账号目录名、工具的叫法、账号的说法」，什么都不改
    assert_eq!(
        lines(&m, &["team-dropped", "pick", "all"]),
        [
            format!("claude\talice(alice@example.com)\t{alice}\tClaude\talice（alice@example.com）"),
            format!("claude\tmine(bob@example.com)\t{bob}\tClaude\tmine（bob@example.com）"),
        ]
    );
    assert_eq!(
        lines(&m, &["team-dropped", "pick", "claude:BOB@example.com", "claude:bob@example.com"]),
        [format!("claude\tmine(bob@example.com)\t{bob}\tClaude\tmine（bob@example.com）")],
        "写了两遍的只算一个"
    );
    assert_eq!(dropped().len(), 2, "什么都没改");
    // 保留 bob：以后不再问，就是这台设备自己的了
    assert_eq!(
        lines(&m, &["team-dropped", "keep", "claude:Bob@Example.com"]),
        ["kept\tclaude\tmine(bob@example.com)\tClaude\tmine（bob@example.com）"]
    );
    assert_eq!(dropped(), [format!("claude\talice(alice@example.com)\t{tid}\tClaude\talice（alice@example.com）\t测试组")]);
    assert_eq!(m.config()["team_dropped"][bob.as_str()], obj! { "team" => tid, "name" => "测试组", "kept" => true });
    assert_eq!(team_apply(&m), "");
    // 移出 alice（3.9.17 以前的 App、手机请的 park）：开着命令行会话的先不移（busy），会话结束以后下一条命令移出；再给回来照原来的键加回来（不用重新登录）
    fleet::session(&m, &CliSession { key: "alice(alice@example.com)", ..Default::default() });
    let r = m.run(&["team-dropped", "park", "all"]);
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, "busy\tclaude\talice(alice@example.com)\tClaude\talice（alice@example.com）\n"),
        "{}",
        r.err
    );
    assert_in("但它还有命令行会话在运行，会话结束后再从账号列表中移除", &r.err);
    assert!(table(&m).obj().contains_key("alice(alice@example.com)"));
    let r = m.run(&["team-dropped"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "定了：不再列出来");
    assert_in("但它还有命令行会话在运行", &r.err);
    let mark = m.acct("alice(alice@example.com)").join(format!("cli-{SESSION_PID}.json"));
    fs::remove_file(&mark).expect("会话结束了：登记删掉");
    assert_in("不再为这台设备分配 Claude 账号 alice（alice@example.com），已从账号列表中移除", &team_apply(&m));
    assert!(dropped().is_empty());
    assert_eq!(table(&m), obj! { "mine(bob@example.com)" => "US-B", "zed@example.com" => "US-D" });
    assert_eq!(m.config()["parked"][alice.as_str()], obj! { "key" => "alice(alice@example.com)", "node" => "US-A", "team" => tid });
    lines(&admin, &["team-map", tid, "claude", "alice@example.com", "US-C"]);
    m.ok(&["team-sync"]);
    assert_in("添加了 Claude 账号", &team_apply(&m));
    let now = table(&m);
    let back: Vec<&str> = now.obj().keys().filter(|k| k.contains("alice@example.com")).collect();
    assert_eq!(back.len(), 1, "{now:?}");
    assert_eq!(now[back[0]].str(), "US-C");
    assert!(!m.config().obj().contains_key("parked"));
    // 3.9.5 及以前没有 team_given：认得出是 Team 起的别名才问。成员设备上 team_alias 记着的（gone：照记着的那个是「测试组」照位置编的认），
    // 这台设备自己起的（own 恰好像「测试组-N」、other）不问
    let old = Device::new(
        &fx.d.join("old"),
        "old",
        &obj! { "测试组-7(gone@example.com)" => "US-D", "测试组-8(own@example.com)" => "US-D", "x(other@example.com)" => "US-D" },
    );
    with_nodes(&old);
    lines_in(&old, &["team-join", "--name", "old-mini"], &invite(&admin, tid, "old-mini", &[]).0);
    let gone = ident("gone@example.com");
    old.config_edit(|c| {
        c.insert("team_alias", obj! { &gone => obj! { "a" => "测试组-7", "t" => "测试组-7" } });
    });
    let said = team_apply(&old);
    assert_in(
        "! 「测试组」不再为这台设备分配 Claude 账号 测试组-7（gone@example.com）。它原本就在这台设备上，暂时留在账号列表中",
        &said,
    );
    assert_not_in("own@example.com", &said);
    assert_not_in("other@example.com", &said);
    assert_eq!(lines(&old, &["team-dropped"]).len(), 1);
    // 管理员这台：以前不记它自己的 Team 给的，它自己的 Team 照位置编的认得出；自己起的不问
    put(admin.cca.join("accounts.json"), &obj! { "测试组-5(left@example.com)" => "US-D", "y(mine@example.com)" => "US-D" });
    with_nodes(&admin);
    admin.ok(&["team-sync"]);
    let said = team_apply(&admin);
    assert_in(
        "! 「测试组」不再为这台设备分配 Claude 账号 测试组-5（left@example.com）。它原本就在这台设备上，暂时留在账号列表中",
        &said,
    );
    assert_not_in("mine@example.com", &said);
}

/// Team 给的账号照 Team 的列表排在一起（3.9.6 起；默认的别名照这个先后编号）：放在原来第一个 Team 给的账号的位置，这台设备自己的账号先后
/// 不动；排过了、Team 的列表没变就不再排（自己调的先后留着）；Team 调了先后再排一次，说一声。排之前记下 order_base（端口池、颜色照最早的先后）
fn team_order(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    // 这台设备本来就有 x（自己的）、bob（Team 给的，只写邮箱）、y（自己的）；Team 还给 alice
    let own = obj! { "x(x@example.com)" => "US-D", "bob@example.com" => "US-D", "y(y@example.com)" => "US-D" };
    let m = Device::new(&fx.d.join("m"), "m", &own);
    with_nodes(&m);
    lines_in(&m, &["team-join", "--name", "m-mini"], &invite(&admin, tid, "m-mini", &[]).0);
    team_apply(&m);
    let keys = || table(&m).obj().keys().map(|k| k.to_string()).collect::<Vec<String>>();
    let (a, b, x, y) = (ident("alice@example.com"), ident("bob@example.com"), ident("x@example.com"), ident("y@example.com"));
    assert_eq!(
        keys(),
        ["x(x@example.com)", "alice(alice@example.com)", "测试组-2(bob@example.com)", "y(y@example.com)"],
        "Team 给的照 Team 的先后排成一块，放在原来第一个 Team 给的账号（bob）的位置；自己的不动"
    );
    let cfg = || m.config();
    assert_eq!(cfg()["team_order"], list![a.as_str(), b.as_str()]);
    assert_eq!(cfg()["order_base"], list![x.as_str(), b.as_str(), y.as_str(), a.as_str()], "端口池、颜色照原来的先后");
    // 各账号（按邮箱）的端口
    let ports = || -> Vec<(String, Value)> {
        let mut v: Vec<(String, Value)> = cfg()["ports"]
            .obj()
            .iter()
            .map(|(k, p)| (k.rsplit_once('(').map_or(k, |(_, e)| e.trim_end_matches(')')).to_string(), p.clone()))
            .collect();
        v.sort_by(|p, q| p.0.cmp(&q.0));
        v
    };
    let before = ports();
    assert_eq!(before.len(), 4);
    assert_eq!(team_apply(&m), "", "排过了");
    // 自己调了先后：Team 的列表没变就不再排
    let mine = ["y(y@example.com)", "测试组-2(bob@example.com)", "x(x@example.com)", "alice(alice@example.com)"];
    m.ok(&[&["reorder"][..], &mine[..]].concat());
    assert_eq!(team_apply(&m), "");
    assert_eq!(keys(), mine);
    // 管理员把 bob 调到前面（照文件换掉配置）：bob 的默认别名跟着换号，再排一次（放在原来第一个 Team 给的 bob 的位置），说一声
    let f = fx.d.join("order.json");
    let file = path_str(&f);
    lines(&admin, &["team-config", "export", tid, file]);
    let mut e = fsx::read_json(&f);
    let claude = e["accounts"]["claude"].clone();
    sub(&mut e, &["accounts"]).insert(
        "claude",
        obj! { "bob@example.com" => claude["bob@example.com"].clone(), "alice@example.com" => claude["alice@example.com"].clone() },
    );
    put(&f, &e);
    let chk = lines(&admin, &["team-config", "check", tid, file]);
    lines(&admin, &["team-config", "apply", tid, file, "--sha", &chk[4]]);
    m.ok(&["team-sync"]);
    let said = team_apply(&m);
    assert_in("已按「测试组」的配置，将 Claude 账号 测试组-2（bob@example.com）的别名改为 测试组-1", &said);
    assert_in("• 已按 Team 的列表重新排列 Claude 账号（Team 分配的账号排在一起）", &said);
    assert_eq!(keys(), ["y(y@example.com)", "测试组-1(bob@example.com)", "alice(alice@example.com)", "x(x@example.com)"]);
    assert_eq!(cfg()["team_order"], list![b.as_str(), a.as_str()]);
    assert_eq!(cfg()["order_base"], list![x.as_str(), b.as_str(), y.as_str(), a.as_str()], "端口池、颜色还是最早的先后");
    assert_eq!(ports(), before, "端口不变");
    assert_eq!(team_apply(&m), "", "排过了");
}

/// Team 信任的转发中转（cca team forwarder）：管理员写的时候查（不是域名、公共邮箱的域名、公共的后缀不收）、规整；比现在宽了要先同意
/// （--ok 带新名单的摘要，在锁里核对）；发给拿到账号的设备（3.8.1 起三种工具的都算：只拿到 Codex 账号的也照它）；设备上照它（这台设备上登记不了：mail-trust-forwarder
/// 退出码 3），第一次拿到、变了说一声，说过的不再说，去掉了说「不再信任」（建 Team 的那台不说）；导出的文件里带着，导入一份更宽的同样要同意
fn mail_forwarders(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    // m 拿到 Claude 的 alice，c 只拿到 Codex 的 carol
    let m = fx.device("m");
    with_nodes(&m);
    lines_in(&m, &["team-join"], &invite(&admin, tid, "m-mini", &["--accounts", "claude:alice@example.com"]).0);
    let c = fx.device("c");
    with_nodes(&c);
    lines_in(&c, &["team-join"], &invite(&admin, tid, "c-mini", &["--accounts", "codex:carol@example.com"]).0);
    team_apply(&m);
    let c_seq = doc(&c, tid).0;
    let mac = cfg!(target_os = "macos"); // 邮箱助手只在 Mac 上有：别处不说转发中转的事
    assert_eq!(lines(&admin, &["team-forwarder", tid]), [tid, "测试组", ""], "没设：一个都不信任");
    assert_eq!(devices(&admin, tid)["mail_forwarders"], list![]);
    for bad in ["gmail.com", "mail.qq.com", "co.uk", "relay.example.com:25", "off,relay.example.com"] {
        assert_eq!(code(&admin, &["team-forwarder", tid, "check", bad]), "domain", "{bad}");
    }
    // 最多 64 个、每一项最长 253 个字符：超了当场不收（不然存进去以后，发布时 doc_problems 不收，这些设备什么改动都收不到）
    let many: Vec<String> = (1..=65).map(|i| format!("r{i}.example.com")).collect();
    let mut argv = vec!["team-forwarder", tid, "check"];
    argv.extend(many.iter().map(String::as_str));
    assert_eq!(code(&admin, &argv), "domain", "65 个");
    let l60 = "a".repeat(60);
    assert_eq!(code(&admin, &["team-forwarder", tid, "check", &format!("{l60}.{l60}.{l60}.{l60}.example.com")]), "domain", "太长");
    assert_eq!(code(&admin, &["team-forwarder", tid, "check"]), "usage");
    assert_eq!(code(&m, &["team-forwarder", tid]), "not_admin");
    let ck = lines(&admin, &["team-forwarder", tid, "check", "Relay.Example.com,b.example.net", "a.relay.example.com"]);
    assert_eq!(ck[..5], [tid, "测试组", "", "b.example.net,relay.example.com", "1"], "规整：小写、去掉被盖住的、排好序；比现在宽");
    let ok = ck[5].clone();
    assert_eq!(ok.len(), 16, "{ck:?}");
    // 宽了：没带同意、同意的是另一份名单的都不改
    assert_eq!(code(&admin, &["team-forwarder", tid, "set", "relay.example.com", "b.example.net"]), "consent");
    assert_eq!(code(&admin, &["team-forwarder", tid, "set", "relay.example.com", "--ok", &ok]), "consent", "同意的是另一份名单");
    assert_eq!(lines(&admin, &["team-forwarder", tid]), [tid, "测试组", ""]);
    // 存上了几台的配置：建 Team 的这台、m，还有只拿到 Codex 账号的 c（3.8.1 起它的账号也有邮箱助手）
    assert_eq!(lines(&admin, &["team-forwarder", tid, "set", "b.example.net,relay.example.com", "--ok", &ok]), ["测试组", "3"]);
    assert_eq!(lines(&admin, &["team-forwarder", tid]), [tid, "测试组", "b.example.net,relay.example.com"]);
    assert_eq!(devices(&admin, tid)["mail_forwarders"], list!["b.example.net", "relay.example.com"]);
    m.ok(&["team-sync"]);
    c.ok(&["team-sync"]);
    assert_eq!(doc(&m, tid).1["mail_forwarders"], list!["b.example.net", "relay.example.com"]);
    // 3.8.1 起 ChatGPT、Antigravity 的账号也有邮箱助手：只拿到 Codex 账号的设备也照它，Mac 上照 Codex 账号说（各说各的）
    assert_ne!(doc(&c, tid).0, c_seq, "拿到 Codex 账号的设备：配置换了一版");
    assert_eq!(doc(&c, tid).1["mail_forwarders"], list!["b.example.net", "relay.example.com"]);
    if cfg!(target_os = "macos") {
        let said = team_apply(&c);
        assert_in(
            "按「测试组」的配置，它给的 ChatGPT 账号信任转发中转 b.example.net、relay.example.com（不安全：经它转来、标注来自 OpenAI 的登录邮件也会认",
            &said,
        );
        assert_not_in("Claude 账号", &said);
    }
    if mac {
        // App 起的命令（CCA_GUI：stderr 交给 App，只在出错时给人看）、只读的都不说，也不记成说过了：留给终端里的下一条
        for env in [("CCA_GUI", "1"), ("CCA_RO", "1")] {
            let r = m.run_with(&["team-apply"], "", &[env]);
            assert_eq!(r.code, 0, "{env:?}: {}", r.err);
            assert_not_in("转发中转", &r.err);
        }
    }
    let said = team_apply(&m);
    if mac {
        assert_in("按「测试组」的配置，它给的 Claude 账号信任转发中转 b.example.net、relay.example.com（不安全", &said);
        assert_eq!(team_apply(&m), "", "说过了不再说");
    }
    // 设备上登记不了；不是 Team 给的账号照旧
    let key = key_list(&table(&m)).into_iter().find(|k| k.contains("alice@example.com")).expect("alice 加进来了").to_string();
    let r = m.run(&["mail-trust-forwarder", &key, "relay.example.com"]);
    assert_eq!((r.code, r.out.as_str()), (3, format!("{tid}\t测试组\tb.example.net,relay.example.com\n").as_str()), "{}", r.err);
    assert_eq!(m.run(&["mail-trust-forwarder", &key, "--check"]).code, 3);
    let r = m.run(&["mail-trust-forwarder", "zed@example.com", "--check"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""));
    // 窄了不用同意；一样的不改
    assert_eq!(lines(&admin, &["team-forwarder", tid, "check", "relay.example.com"])[4], "0", "窄了：不用问同意");
    assert_eq!(
        lines(&admin, &["team-forwarder", tid, "set", "relay.example.com"]),
        ["测试组", "3"],
        "这台、m 和只拿到 Codex 账号的 c"
    );
    assert_eq!(lines(&admin, &["team-forwarder", tid, "set", "relay.example.com"]), ["测试组", "0"], "一样的：配置没变");
    m.ok(&["team-sync"]);
    let said = team_apply(&m);
    if mac {
        assert_in("信任转发中转 relay.example.com（不安全", &said);
    }
    // 建 Team 的那台照它（它也拿到了这些账号），但不说
    admin.ok(&["team-sync"]);
    assert_eq!(doc(&admin, tid).1["mail_forwarders"], list!["relay.example.com"]);
    assert_not_in("转发中转", &team_apply(&admin));
    // 导出的文件里带着；导入一份更宽的：check 给出新名单的摘要，apply 不带它不换
    let f = fx.d.join("team.json");
    let fs_ = path_str(&f);
    lines(&admin, &["team-config", "export", tid, fs_]);
    let mut j = fsx::read_json(&f);
    assert_eq!(j["mail_forwarders"], list!["relay.example.com"]);
    sub(&mut j, &[]).insert("mail_forwarders", list!["relay.example.com", "b.example.net"]);
    put(&f, &j);
    let ck = lines(&admin, &["team-config", "check", tid, fs_]);
    assert_eq!((ck[2].as_str(), ck[6].len(), ck[7].as_str()), ("1", 16, "信任转发中转 b.example.net、relay.example.com"), "{ck:?}");
    assert_in(
        "Team 给的账号信任的转发中转：relay.example.com（不安全） → b.example.net、relay.example.com（不安全）",
        &ck[CHECK_HEAD..].join("\n"),
    );
    assert_eq!(code(&admin, &["team-config", "apply", tid, fs_, "--sha", &ck[4]]), "consent");
    assert_eq!(lines(&admin, &["team-config", "apply", tid, fs_, "--sha", &ck[4], "--fwd", &ck[6]]), ["3"]);
    assert_eq!(devices(&admin, tid)["mail_forwarders"], list!["b.example.net", "relay.example.com"]);
    // 去掉：配置里没有这一项了，设备上说「不再信任」；不信任也是 Team 定的
    assert_eq!(lines(&admin, &["team-forwarder", tid, "set", "off"]), ["测试组", "3"]);
    assert_eq!(devices(&admin, tid)["mail_forwarders"], list![]);
    m.ok(&["team-sync"]);
    assert!(!doc(&m, tid).1.obj().contains_key("mail_forwarders"));
    if mac {
        assert_in("「测试组」不再信任转发中转", &team_apply(&m));
        assert_eq!(team_apply(&m), "");
    }
    let r = m.run(&["mail-trust-forwarder", &key, "--check"]);
    assert_eq!((r.code, r.out.as_str()), (3, format!("{tid}\t测试组\t\n").as_str()));
    // Team 的配置文件坏了（说不准它给不给哪个账号、信不信）：这台设备给 Claude 账号登记的转发中转也先不算、一个都不信，
    // mail status 说是哪个 Team；读得出来了照旧
    if mac {
        assert_eq!(m.run(&["mail-trust-forwarder", "zed@example.com", "relay.example.com"]).code, 0);
        let status = || {
            let r = m.run(&["mail-status"]);
            assert_eq!(r.code, 0, "{}", r.err);
            r.out
        };
        assert_in("relay.example.com（不安全；这台设备登记的）", &status());
        let f = tdir(&m, tid).join("doc.json");
        let keep = std::fs::read(&f).expect("有配置");
        std::fs::write(&f, "{").expect("写得进去");
        assert_in("这台设备登记的 relay.example.com 先不算数（「测试组」的配置读不出来", &status());
        std::fs::write(&f, keep).expect("写得进去");
        assert_in("relay.example.com（不安全；这台设备登记的）", &status());
    }
}

/// 单独给一个账号的转发中转（cca team forwarder Team 账号 …，3.8.0 起是配置里的 account_forwarders）：只认这个 Team 里的
/// 账号（3.8.1 起三种工具的都认，按邮箱记；3.8.0 只认 Claude 的）；单独给的和给每个账号的各比各的，宽了要同意（摘要是改完以后整份的）；只发给拿到这个账号的设备；设备上这个账号信任的是
/// 两份合起来的，同一个 Team 给的别的账号不受影响；第一次拿到、去掉了说一声；导出的文件里写在账号里，导入的一样要同意；Team 里去掉
/// 这个账号时单独给它的跟着去掉
fn account_forwarders(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    // m 拿到 Claude 的 alice，n 只拿到 bob
    let m = fx.device("m");
    with_nodes(&m);
    lines_in(&m, &["team-join"], &invite(&admin, tid, "m-mini", &["--accounts", "claude:alice@example.com"]).0);
    let n = fx.device("n");
    with_nodes(&n);
    lines_in(&n, &["team-join"], &invite(&admin, tid, "n-mini", &["--accounts", "claude:bob@example.com"]).0);
    team_apply(&m);
    team_apply(&n);
    let n_seq = doc(&n, tid).0;
    let mac = cfg!(target_os = "macos");
    let tok = |lines: &str| crypto::sha256_hex(lines.as_bytes())[..16].to_string();
    // 只认这个 Team 里的账号（大写照小写认，可以写 工具:）；域名照样查
    let fwd = |who: &str, more: &[&str]| -> Vec<String> {
        let mut argv = vec!["team-forwarder", tid, "--account", who];
        argv.extend_from_slice(more);
        argv.into_iter().map(str::to_string).collect()
    };
    let run_code = |argv: Vec<String>| code(&admin, &argv.iter().map(String::as_str).collect::<Vec<_>>());
    let run_lines = |argv: Vec<String>| lines(&admin, &argv.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(run_code(fwd("nobody@example.com", &["check", "relay.example.com"])), "no_account");
    assert_eq!(run_code(fwd("claude:carol@example.com", &["check", "relay.example.com"])), "no_account", "carol 只是 Codex 的账号");
    // ChatGPT 的账号也有（3.8.1 起）：不写工具、写 codex: 都认成 carol（check 只看不改）
    let ok_c = tok("carol@example.com relay.example.com");
    for who in ["carol@example.com", "codex:Carol@example.com"] {
        assert_eq!(
            run_lines(fwd(who, &["check", "relay.example.com"])),
            [
                tid,
                "测试组",
                "",
                "relay.example.com",
                "1",
                ok_c.as_str(),
                " carol@example.com 信任转发中转 relay.example.com",
                "carol@example.com"
            ],
            "{who}"
        );
    }
    assert_eq!(run_code(fwd("alice@example.com", &["check", "gmail.com"])), "domain");
    assert_eq!(run_lines(fwd("Alice@Example.com", &[])), [tid, "测试组", "", "alice@example.com\t"]);
    assert_eq!(devices(&admin, tid)["account_forwarders"], obj! {});
    // 单独给 alice：比现在宽，要同意；摘要是改完以后整份的（没有给每个账号的：只有「alice@example.com relay.example.com」一行）
    let ck = run_lines(fwd("claude:Alice@example.com", &["check", "Relay.Example.com", "a.relay.example.com"]));
    let ok = tok("alice@example.com relay.example.com");
    assert_eq!(
        ck,
        [
            tid,
            "测试组",
            "",
            "relay.example.com",
            "1",
            ok.as_str(),
            " alice@example.com 信任转发中转 relay.example.com",
            "alice@example.com"
        ]
    );
    assert_eq!(run_code(fwd("alice@example.com", &["set", "relay.example.com"])), "consent");
    assert_eq!(
        run_code(fwd("alice@example.com", &["set", "relay.example.com", "--ok", &tok("relay.example.com")])),
        "consent",
        "同意的是给每个账号的那一份"
    );
    assert_eq!(
        run_lines(fwd("alice@example.com", &["set", "relay.example.com", "--ok", &ok])),
        ["测试组", "2"],
        "只发给拿到 alice 的两台"
    );
    assert_eq!(lines(&admin, &["team-forwarder", tid]), [tid, "测试组", "", "alice@example.com\trelay.example.com"]);
    assert_eq!(devices(&admin, tid)["account_forwarders"], obj! { "alice@example.com" => list!["relay.example.com"] });
    assert_eq!(devices(&admin, tid)["mail_forwarders"], list![]);
    m.ok(&["team-sync"]);
    n.ok(&["team-sync"]);
    let md = doc(&m, tid).1;
    assert_eq!(md["account_forwarders"], obj! { "alice@example.com" => list!["relay.example.com"] });
    assert!(!md.obj().contains_key("mail_forwarders"), "给每个账号的没设：没有这一项");
    assert_eq!(doc(&n, tid).0, n_seq, "没拿到 alice 的设备：配置不变");
    // 设备上：alice 信任的是两份合起来的（这台设备上登记不了）；同一个 Team 给的 bob 照旧一个都不信
    let key = key_list(&table(&m)).into_iter().find(|k| k.contains("alice@example.com")).expect("alice 加进来了").to_string();
    let bkey = key_list(&table(&n)).into_iter().find(|k| k.contains("bob@example.com")).expect("bob 加进来了").to_string();
    let check = |d: &Device, k: &str| {
        let r = d.run(&["mail-trust-forwarder", k, "--check"]);
        assert_eq!(r.code, 3, "{}", r.err);
        r.out
    };
    assert_eq!(check(&m, &key), format!("{tid}\t测试组\trelay.example.com\n"));
    assert_eq!(check(&n, &bkey), format!("{tid}\t测试组\t\n"));
    let said = team_apply(&m);
    if mac {
        assert_in("按「测试组」的配置，它给的 Claude 账号 alice@example.com 单独信任转发中转 relay.example.com（不安全", &said);
        assert_eq!(team_apply(&m), "", "说过了不再说");
    }
    // 给每个账号的另外设：两份各比各的，摘要是整份的；alice 信任的是两份合起来的，bob 只有给每个账号的
    let ok2 = tok("b.example.net\nalice@example.com relay.example.com");
    let ck = lines(&admin, &["team-forwarder", tid, "check", "b.example.net"]);
    assert_eq!(ck, [tid, "测试组", "", "b.example.net", "1", ok2.as_str(), "信任转发中转 b.example.net", "-"]);
    assert_eq!(lines(&admin, &["team-forwarder", tid, "set", "b.example.net", "--ok", &ok2]), ["测试组", "3"]);
    m.ok(&["team-sync"]);
    n.ok(&["team-sync"]);
    assert_eq!(check(&m, &key), format!("{tid}\t测试组\tb.example.net,relay.example.com\n"));
    assert_eq!(check(&n, &bkey), format!("{tid}\t测试组\tb.example.net\n"));
    // 单独给的哪怕给每个账号的已经有了，多了也算宽（各比各的）；窄了、去掉不用同意，设备上说一声
    assert_eq!(run_lines(fwd("alice@example.com", &["check", "relay.example.com", "b.example.net"]))[4], "1");
    assert_eq!(run_lines(fwd("alice@example.com", &["check", "off"]))[4], "0");
    assert_eq!(run_lines(fwd("alice@example.com", &["set", "off"])), ["测试组", "2"]);
    assert_eq!(devices(&admin, tid)["account_forwarders"], obj! {});
    m.ok(&["team-sync"]);
    assert!(!doc(&m, tid).1.obj().contains_key("account_forwarders"));
    assert_eq!(check(&m, &key), format!("{tid}\t测试组\tb.example.net\n"));
    if mac {
        assert_in(
            "「测试组」给的 Claude 账号 alice@example.com 不再单独信任转发中转（Team 给每个账号的 b.example.net 照旧）",
            &team_apply(&m),
        );
    }
    // 导出：单独给的写在账号里；导入一份单独给 bob 的：宽了，check 给出整份的摘要和问同意时说的，apply 不带它不换
    assert_eq!(run_lines(fwd("alice@example.com", &["set", "relay.example.com", "--ok", &ok2])), ["测试组", "2"]);
    let f = fx.d.join("team.json");
    let fs_ = path_str(&f);
    lines(&admin, &["team-config", "export", tid, fs_]);
    let mut j = fsx::read_json(&f);
    assert_eq!(j["accounts"]["claude"]["alice@example.com"]["mail_forwarders"], list!["relay.example.com"]);
    assert!(!j["accounts"]["claude"]["bob@example.com"].obj().contains_key("mail_forwarders"), "没设的不写");
    sub(&mut j, &["accounts", "claude", "bob@example.com"]).insert("mail_forwarders", list!["c.example.org"]);
    put(&f, &j);
    let ck = lines(&admin, &["team-config", "check", tid, fs_]);
    let ok3 = tok("b.example.net\nalice@example.com relay.example.com\nbob@example.com c.example.org");
    assert_eq!(
        (ck[2].as_str(), ck[6].as_str(), ck[7].as_str()),
        ("1", ok3.as_str(), " bob@example.com 信任转发中转 c.example.org"),
        "{ck:?}"
    );
    assert_in("单独给账号 bob@example.com 信任的转发中转：没有 → c.example.org（不安全）", &ck[CHECK_HEAD..].join("\n"));
    assert_eq!(code(&admin, &["team-config", "apply", tid, fs_, "--sha", &ck[4]]), "consent");
    assert_eq!(lines(&admin, &["team-config", "apply", tid, fs_, "--sha", &ck[4], "--fwd", &ck[6]]), ["2"]);
    assert_eq!(
        devices(&admin, tid)["account_forwarders"],
        obj! { "alice@example.com" => list!["relay.example.com"], "bob@example.com" => list!["c.example.org"] }
    );
    n.ok(&["team-sync"]);
    assert_eq!(check(&n, &bkey), format!("{tid}\t测试组\tb.example.net,c.example.org\n"));
    if mac {
        assert_eq!(
            n.run(&["mail-trust-forwarder", "zed@example.com", "relay.example.com"]).code,
            0,
            "有邮箱助手的配置，mail status 才说"
        );
        let r = n.run(&["mail-status"]);
        assert_eq!(r.code, 0, "{}", r.err);
        assert_in("「测试组」给的 bob@example.com：还有 c.example.org（单独给这个账号的；不安全，这台设备上改不了）", &r.out);
    }
    // Team 里去掉 alice：单独给它的跟着去掉（以后再加回来的同一个账号不会悄悄又信任它们）
    lines(&admin, &["team-map", tid, "claude", "alice@example.com", "-"]);
    assert_eq!(devices(&admin, tid)["account_forwarders"], obj! { "bob@example.com" => list!["c.example.org"] });
    assert_eq!(lines(&admin, &["team-map", tid, "claude", "alice@example.com", "US-A"]).len(), 1);
    assert_eq!(lines(&admin, &["team-forwarder", tid, "--account", "alice@example.com"])[3], "alice@example.com\t");
    // 3.8.0 以前的 cca 当管理员去掉账号时不清单独给它的：留下的不算，这个账号加回来也不带（管理员的命令读配置时先去掉，存盘时一起写回）
    lines(&admin, &["team-map", tid, "claude", "alice@example.com", "-"]);
    let path = tdir(&admin, tid).join("admin.json");
    let mut a = fsx::read_json(&path);
    let stale = obj! { "alice@example.com" => list!["d.example.org"], "bob@example.com" => list!["c.example.org"] };
    sub(&mut a, &["config"]).insert("account_forwarders", stale);
    put(&path, &a);
    let bob_only = obj! { "bob@example.com" => list!["c.example.org"] };
    assert_eq!(devices(&admin, tid)["account_forwarders"], bob_only, "不在 Team 里的账号的不算");
    assert_eq!(lines(&admin, &["team-map", tid, "claude", "alice@example.com", "US-A"]).len(), 1);
    assert_eq!(devices(&admin, tid)["account_forwarders"], bob_only, "加回来的 alice 不带旧版本留下的");
    let saved = fsx::read_json(&path)["config"]["account_forwarders"].clone();
    assert_eq!(saved, bob_only, "存盘时一起去掉了");
}

/// 假的 Gmail（kit::mailfake：真的 TLS，经它的假代理连；辅助程序经 CCA_MAIL_CAFILE 信任测试的 CA），一次只认一个地址和它的应用专用密码。管理员
/// 这台连 Gmail 的方式（config.json 里默认那个的）就是经那个假代理。丢掉它就都停了
struct Inbox {
    dir: PathBuf,
    ca: PathBuf,
    _srv: mailfake::Server,
    _px: mailfake::Proxy,
}

impl Inbox {
    fn start(fx: &Fx, admin: &Device) -> Inbox {
        let dir = fx.d.join("gmail");
        mailfake::make_pki(&dir.join("pki")).unwrap_or_else(|e| panic!("生成测试用的证书：{e}"));
        for (k, _, _) in mailfake::FOLDERS {
            fs::create_dir_all(dir.join("box").join(k)).unwrap_or_else(|e| panic!("建邮件夹 {k}：{e}"));
        }
        let srv = mailfake::Server::start(&dir).unwrap_or_else(|e| panic!("起假 Gmail：{e}"));
        let px = mailfake::Proxy::start(&srv).unwrap_or_else(|e| panic!("起假代理：{e}"));
        let proxy = format!("socks5://127.0.0.1:{}", px.port);
        admin.config_edit(|c| {
            c.insert("mail", obj! { "user" => "inbox@example.com", "proxy" => proxy.as_str() });
        });
        Inbox { ca: dir.join("pki").join("ca.pem"), dir, _srv: srv, _px: px }
    }

    /// 从现在起只认这一个
    fn only(&self, user: &str, password: &str) {
        put(self.dir.join("ctl.json"), &obj! { "user" => user, "password" => password });
    }

    /// 连它的记录
    fn log(&self) -> String {
        fsx::try_read_text(self.dir.join("imap.log")).unwrap_or_default()
    }

    /// cca team mail Team 账号（或者 --default） 地址：应用专用密码经 stdin
    fn set(&self, admin: &Device, tid: &str, who: &str, addr: &str, pw: &str) -> Ran {
        admin.run_with(&["team-mail", tid, who, "set", addr], pw, &[("CCA_MAIL_CAFILE", path_str(&self.ca))])
    }
}

/// 给账号设收登录邮件的 Gmail（cca team mail Team 账号 …，3.8.0 起是配置里的 account_gmail）：只认这个 Team 里的账号（3.8.1 起三种工具的都认）；
/// 存之前经这台设备连 Gmail 的方式登录一次核对（地址、密码不对的不存）；连同应用专用密码只发给拿到这个账号的设备，名单（team devices
/// --json）里只有地址；设备上照它（mail-team 退出码 3：这台设备上改不了）；导出的文件里写在账号里（连同密码），导入的不核对、说一声、
/// 不说密码；Team 里去掉这个账号时跟着去掉，旧版本留下的不算
fn account_gmail(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    // m 拿到 Claude 的 alice，n 只拿到 bob
    let m = fx.device("m");
    with_nodes(&m);
    lines_in(&m, &["team-join"], &invite(&admin, tid, "m-mini", &["--accounts", "claude:alice@example.com"]).0);
    let n = fx.device("n");
    with_nodes(&n);
    lines_in(&n, &["team-join"], &invite(&admin, tid, "n-mini", &["--accounts", "claude:bob@example.com"]).0);
    team_apply(&m);
    team_apply(&n);
    let n_seq = doc(&n, tid).0;
    let gmail = Inbox::start(&fx, &admin);
    gmail.only("team-inbox@example.com", "teamteamteamteam");
    let set = |who: &str, addr: &str, pw: &str| gmail.set(&admin, tid, who, addr, pw);
    // 看：没设；只认这个 Team 里的账号（大写照小写认，可以写 工具:）
    assert_eq!(lines(&admin, &["team-mail", tid]), [tid, "测试组"]);
    assert_eq!(lines(&admin, &["team-mail", tid, "claude:Alice@Example.com"]), [tid, "测试组", "alice@example.com\t"]);
    assert_eq!(code(&admin, &["team-mail", tid, "nobody@example.com"]), "no_account");
    assert_eq!(code(&admin, &["team-mail", tid, "claude:carol@example.com"]), "no_account", "carol 只是 Codex 的账号");
    // ChatGPT 的账号也有（3.8.1 起，按邮箱记）：不写工具、写 codex: 都认
    assert_eq!(lines(&admin, &["team-mail", tid, "carol@example.com"]), [tid, "测试组", "carol@example.com\t"]);
    assert_eq!(lines(&admin, &["team-mail", tid, "codex:Carol@example.com"]), [tid, "测试组", "carol@example.com\t"]);
    assert_eq!(code(&admin, &["team-mail", tid, "alice@example.com", "on"]), "usage");
    assert_eq!(code(&m, &["team-mail", tid]), "not_admin");
    // 地址、密码的样子先查（不联网）；Gmail 不认的不存，日志里没有密码
    assert_eq!(code_in(&admin, &["team-mail", tid, "alice@example.com", "set", "not mail"], "teamteamteamteam"), "mail_address");
    assert_eq!(code_in(&admin, &["team-mail", tid, "alice@example.com", "set", "team-inbox@example.com"], "short"), "mail_auth");
    assert!(gmail.log().is_empty(), "样子不对的不联网");
    let r = set("alice@example.com", "team-inbox@example.com", "wrongwrongwrongw");
    assert!(r.code == 1 && r.out.starts_with("mail_auth\t"), "{} {}", r.out, r.err);
    let log = gmail.log();
    assert_in("PROXY socks5 imap.gmail.com:993", &log);
    assert_in("LOGIN team-inbox@example.com ***", &log);
    assert_not_in("wrongwrong", &log);
    assert_eq!(lines(&admin, &["team-mail", tid]), [tid, "测试组"], "没存");
    // 对了：存上（地址照小写、密码去掉空格）、只发给拿到 alice 的两台（建 Team 的这台和 m）；名单里只有地址
    let r = set("alice@example.com", " Team-Inbox@Example.com ", "team team team team\n");
    assert_eq!((r.code, r.out.as_str()), (0, "测试组\n2\n0\n"), "{}", r.err);
    assert_in("正在连接 imap.gmail.com", &r.err);
    assert_eq!(lines(&admin, &["team-mail", tid]), [tid, "测试组", "alice@example.com\tteam-inbox@example.com"]);
    assert_eq!(devices(&admin, tid)["account_gmail"], obj! { "alice@example.com" => "team-inbox@example.com" });
    assert_not_in("teamteam", &admin.ok(&["team-devices", tid, "--json"]));
    let r = set("alice@example.com", "team-inbox@example.com", "teamteamteamteam");
    assert_eq!((r.code, r.out.as_str()), (0, "测试组\n0\n0\n"), "一样的：配置没变：{}", r.err);
    m.ok(&["team-sync"]);
    n.ok(&["team-sync"]);
    let gm = obj! { "alice@example.com" => obj! { "user" => "team-inbox@example.com", "password" => "teamteamteamteam" } };
    assert_eq!(doc(&m, tid).1["account_gmail"], gm);
    assert_eq!(doc(&n, tid).0, n_seq, "没拿到 alice 的设备：配置不变");
    // 设备上：alice 照 Team 给的（mail-team 退出码 3，这台设备上改不了）；同一个 Team 给的 bob 照旧
    let key = key_list(&table(&m)).into_iter().find(|k| k.contains("alice@example.com")).expect("alice 加进来了").to_string();
    let bkey = key_list(&table(&n)).into_iter().find(|k| k.contains("bob@example.com")).expect("bob 加进来了").to_string();
    let given = |d: &Device, k: &str| {
        let r = d.run(&["mail-team", k]);
        assert!(r.code == 0 || r.code == 3, "{}", r.err);
        (r.code, r.out)
    };
    assert_eq!(given(&m, &key), (3, format!("{tid}\t测试组\tteam-inbox@example.com\n")));
    assert_eq!(given(&n, &bkey), (0, String::new()));
    if cfg!(target_os = "macos") {
        // 这台设备没配邮箱助手也说（Team 给了 Gmail）；不打出密码
        let r = m.run(&["mail-status"]);
        assert_eq!(r.code, 0, "{}", r.err);
        assert_in("team-inbox@example.com（「测试组」给的：应用专用密码在 Team 的配置里，这台设备上改不了）", &r.out);
        assert_not_in("teamteam", &r.out);
    }
    // 不再给：发布；设备上改回自己配的
    assert_eq!(lines(&admin, &["team-mail", tid, "alice@example.com", "off"]), ["测试组", "2", "0"]);
    assert_eq!(lines(&admin, &["team-mail", tid, "alice@example.com", "off"]), ["测试组", "0", "0"]);
    assert_eq!(devices(&admin, tid)["account_gmail"], obj! {});
    m.ok(&["team-sync"]);
    assert!(!doc(&m, tid).1.obj().contains_key("account_gmail"));
    assert_eq!(given(&m, &key), (0, String::new()));
    // 导出（version 8）：应用专用密码在最外层的 inbox_app_passwords 里，一个收件邮箱写一次（文件本来就带着节点的密钥），账号里写用哪个；
    // 导入一份给 bob 的：说一声不核对，不说密码，不用另外同意
    let r = set("alice@example.com", "team-inbox@example.com", "teamteamteamteam");
    assert_eq!(r.code, 0, "{}", r.err);
    let f = fx.d.join("team.json");
    let fs_ = path_str(&f);
    lines(&admin, &["team-config", "export", tid, fs_]);
    let mut j = fsx::read_json(&f);
    assert_eq!(j["version"].i64(), 8, "有收验证邮件的邮箱");
    assert_eq!(j["inbox_app_passwords"], obj! { "team-inbox@example.com" => "teamteamteamteam" });
    let row = j["accounts"]["claude"]["alice@example.com"].obj();
    assert_eq!(row.get("verify_inbox").map(|v| v.str()), Some("team-inbox@example.com"));
    assert!(!row.contains_key("gmail") && !row.contains_key("gmail_password"), "账号里不带密码");
    assert!(!j["accounts"]["claude"]["bob@example.com"].obj().contains_key("verify_inbox"), "没设的不写");
    sub(&mut j, &["inbox_app_passwords"]).insert("bob-inbox@example.com", Value::from("bobb bobb bobb bobb"));
    sub(&mut j, &["accounts", "claude", "bob@example.com"]).insert("verify_inbox", Value::from("bob-inbox@example.com"));
    put(&f, &j);
    let ck = lines(&admin, &["team-config", "check", tid, fs_]);
    let said = ck[CHECK_HEAD..].join("\n");
    assert_in("账号 bob@example.com 收登录邮件的 Gmail：没有 → bob-inbox@example.com", &said);
    assert_in("! 文件里给的应用专用密码这里不登录 Gmail 核对", &said);
    assert_not_in("bobb", &ck.join("\n"));
    assert_not_in("teamteam", &ck.join("\n"));
    assert_eq!((ck[2].as_str(), ck[5].as_str(), ck[6].as_str()), ("1", "0", "-"), "一项改动；转发中转没变宽：不用另外同意：{ck:?}");
    assert_eq!(lines(&admin, &["team-config", "apply", tid, fs_, "--sha", &ck[4]]).len(), 1);
    let both = obj! { "alice@example.com" => "team-inbox@example.com", "bob@example.com" => "bob-inbox@example.com" };
    assert_eq!(devices(&admin, tid)["account_gmail"], both);
    n.ok(&["team-sync"]);
    assert_eq!(given(&n, &bkey), (3, format!("{tid}\t测试组\tbob-inbox@example.com\n")));
    assert_eq!(doc(&n, tid).1["account_gmail"]["bob@example.com"]["password"].str(), "bobbbobbbobbbobb", "密码去掉了空格");
    // Team 里去掉 alice：给它的跟着去掉（以后再加回来的同一个账号不会悄悄又用那个 Gmail）
    lines(&admin, &["team-map", tid, "claude", "alice@example.com", "-"]);
    let bob_only = obj! { "bob@example.com" => "bob-inbox@example.com" };
    assert_eq!(devices(&admin, tid)["account_gmail"], bob_only);
    assert_eq!(lines(&admin, &["team-map", tid, "claude", "alice@example.com", "US-A"]).len(), 1);
    assert_eq!(lines(&admin, &["team-mail", tid, "alice@example.com"])[2], "alice@example.com\t");
    // 3.8.0 以前的 cca 当管理员去掉账号时不清给它的：留下的不算，这个账号加回来也不带（管理员的命令读配置时先去掉，存盘时一起写回）
    lines(&admin, &["team-map", tid, "claude", "alice@example.com", "-"]);
    let path = tdir(&admin, tid).join("admin.json");
    let mut a = fsx::read_json(&path);
    let old = obj! { "user" => "old-inbox@example.com", "password" => "oldoldoldoldoldo" };
    let bob = obj! { "user" => "bob-inbox@example.com", "password" => "bobbbobbbobbbobb" };
    sub(&mut a, &["config"]).insert("account_gmail", obj! { "alice@example.com" => old, "bob@example.com" => bob });
    put(&path, &a);
    assert_eq!(devices(&admin, tid)["account_gmail"], bob_only, "不在 Team 里的账号的不算");
    assert_eq!(lines(&admin, &["team-map", tid, "claude", "alice@example.com", "US-A"]).len(), 1);
    assert_eq!(devices(&admin, tid)["account_gmail"], bob_only, "加回来的 alice 不带旧版本留下的");
    let saved: Vec<String> = fsx::read_json(&path)["config"]["account_gmail"].obj().keys().map(|k| k.to_string()).collect();
    assert_eq!(saved, ["bob@example.com"], "存盘时一起去掉了");
    // 一个收件邮箱只记一个应用专用密码：以前的版本可能给共用一个 Gmail 的几个账号各存了一个（这里直接写进 admin.json）；
    // cca team mail 给其中一个换上核对过的，别的一起换（stdout 的第三行是几个），导出的文件里只写一次
    let mut a = fsx::read_json(&path);
    let stale = obj! { "user" => "team-inbox@example.com", "password" => "oldoldoldoldoldo" };
    sub(&mut a, &["config"]).insert("account_gmail", obj! { "bob@example.com" => stale });
    put(&path, &a);
    let r = set("alice@example.com", "team-inbox@example.com", "teamteamteamteam");
    assert_eq!((r.code, r.out.lines().nth(2)), (0, Some("1")), "{} {}", r.out, r.err);
    let gm = fsx::read_json(&path)["config"]["account_gmail"].clone();
    let pw = |e: &str| gm[e]["password"].str().to_string();
    assert_eq!((pw("alice@example.com"), pw("bob@example.com")), ("teamteamteamteam".into(), "teamteamteamteam".into()));
    // 用自己的邮箱收的（carol 是 Codex 的账号，这里也直接写进 admin.json）：账号里不写 verify_inbox；导出的原样导回去没有改动
    let mut a = fsx::read_json(&path);
    let own = obj! { "user" => "carol@example.com", "password" => "carolcarolcarolc" };
    sub(&mut a, &["config", "account_gmail"]).insert("carol@example.com", own);
    put(&path, &a);
    lines(&admin, &["team-config", "export", tid, fs_, "--force"]);
    let j = fsx::read_json(&f);
    let inboxes = &j["inbox_app_passwords"];
    let inboxes: Vec<(&str, &str)> = inboxes.obj().keys().map(|k| (k, inboxes[k].str())).collect();
    assert_eq!(
        inboxes,
        [("team-inbox@example.com", "teamteamteamteam"), ("carol@example.com", "carolcarolcarolc")],
        "两个账号共用的只写一次"
    );
    for e in ["alice@example.com", "bob@example.com"] {
        assert_eq!(j["accounts"]["claude"][e]["verify_inbox"].str(), "team-inbox@example.com", "{e}");
    }
    assert!(!j["accounts"]["codex"]["carol@example.com"].obj().contains_key("verify_inbox"), "用自己的邮箱收的不写");
    let ck = lines(&admin, &["team-config", "check", tid, fs_]);
    assert_eq!(ck[2], "0", "原样导回去：没有改动：{ck:?}");
}

/// 默认的收登录邮件的 Gmail（cca team mail Team --default …，4.1.17 起是管理员那边的 default_gmail）：没单独设的账号都用它，以后加进来的也是。
/// 设备拿到的配置里没有「默认的」这回事（以前的 cca 照样认）：发布时替每个账号填好 account_gmail，每台只有它拿到的那几个。单独设的、说了不用
/// 的不跟着它；和默认的一个地址的不算单独的；去掉默认的，跟着它的都没有了。导出的文件里是最外层的 default_verify_inbox，原样导回去没有改动；4.1.17 导出的（version 7）也是
fn default_gmail(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    // m 拿到 Claude 的 alice，n 拿到 bob 和 Codex 的 carol
    let m = fx.device("m");
    with_nodes(&m);
    lines_in(&m, &["team-join"], &invite(&admin, tid, "m-mini", &["--accounts", "claude:alice@example.com"]).0);
    let n = fx.device("n");
    with_nodes(&n);
    lines_in(
        &n,
        &["team-join"],
        &invite(&admin, tid, "n-mini", &["--accounts", "claude:bob@example.com,codex:carol@example.com"]).0,
    );
    team_apply(&m);
    let gmail = Inbox::start(&fx, &admin);
    let mail = |argv: &[&str]| lines(&admin, &[&["team-mail", tid], argv].concat());
    let given = |addr: &str, pw: &str| obj! { "user" => addr, "password" => pw };
    // 一台设备同步以后拿到的：{邮箱: {地址, 密码}}，一个都没有时没有这一项；「默认的」不发给设备
    let got = |d: &Device| {
        d.ok(&["team-sync"]);
        let doc = doc(d, tid).1;
        assert!(doc.get("default_gmail").is_none(), "设备拿到的配置里没有这一项");
        doc.get("account_gmail").cloned().unwrap_or(obj! {})
    };

    // 没有默认的：看得出来，账号也没法改用它
    assert_eq!(mail(&["--default"]), [tid, "测试组", "--default\t"]);
    assert_eq!(code(&admin, &["team-mail", tid, "alice@example.com", "--default"]), "mail_default");
    assert_eq!(devices(&admin, tid)["default_gmail"], obj! { "user" => Value::Null, "off" => list![] });
    for argv in [["--default", "--default"], ["--default", "on"], ["alice@example.com", "on"]] {
        assert_eq!(code(&admin, &["team-mail", tid, argv[0], argv[1]]), "usage", "{argv:?}");
    }
    assert_eq!(code(&m, &["team-mail", tid, "--default"]), "not_admin");
    // 和给账号设的一样先登录一次核对：不认的不存
    gmail.only("all@example.com", "allallallallalla");
    let r = gmail.set(&admin, tid, "--default", "all@example.com", "wrongwrongwrongw");
    assert!(r.code == 1 && r.out.starts_with("mail_auth\t"), "{} {}", r.out, r.err);
    assert_eq!(mail(&["--default"])[2], "--default\t");
    // 设上：三个账号都用它（三台设备的配置都换了），各台只拿到自己那几个账号的
    let r = gmail.set(&admin, tid, "--default", " All@Example.com ", "alla llal lall alla\n");
    assert_eq!((r.code, r.out.as_str()), (0, "测试组\n3\n3\n"), "{}", r.err);
    assert_eq!(mail(&[]), [tid, "测试组", "--default\tall@example.com\t3"]);
    assert_eq!(mail(&["--default"]), [tid, "测试组", "--default\tall@example.com"]);
    assert_eq!(mail(&["alice@example.com"]), [tid, "测试组", "alice@example.com\tall@example.com", "default"]);
    let all = given("all@example.com", "allallallallalla");
    assert_eq!(got(&m), obj! { "alice@example.com" => all.clone() });
    assert_eq!(got(&n), obj! { "bob@example.com" => all.clone(), "carol@example.com" => all.clone() });
    let dj = devices(&admin, tid);
    assert_eq!(
        list![&dj["default_gmail"], &dj["account_gmail"]],
        list![obj! { "user" => "all@example.com", "off" => list![] }, obj! {}]
    );
    assert_not_in("allall", &admin.ok(&["team-devices", tid, "--json"]));
    // 设备上照 Team 给的办（mail-team 的退出码 3：这台设备上改不了）
    let key = key_list(&table(&m)).into_iter().find(|k| k.contains("alice@example.com")).expect("alice 加进来了").to_string();
    let r = m.run(&["mail-team", &key]);
    assert_eq!((r.code, r.out.as_str()), (3, format!("{tid}\t测试组\tall@example.com\n").as_str()), "{}", r.err);

    // 一个说了不用、一个单独设：不跟着默认的；名单里都说得清楚
    assert_eq!(mail(&["bob@example.com", "off"]), ["测试组", "2", "0"], "建 Team 的这台和 n");
    assert_eq!(mail(&["bob@example.com"]), [tid, "测试组", "bob@example.com\t", "off"]);
    gmail.only("own@example.com", "ownownownownowno");
    let r = gmail.set(&admin, tid, "codex:carol@example.com", "own@example.com", "ownownownownowno");
    assert_eq!((r.code, r.out.as_str()), (0, "测试组\n2\n0\n"), "{}", r.err);
    assert_eq!(mail(&["carol@example.com"]), [tid, "测试组", "carol@example.com\town@example.com", "own"]);
    assert_eq!(
        mail(&[]),
        [tid, "测试组", "--default\tall@example.com\t1", "bob@example.com\toff", "carol@example.com\town@example.com"]
    );
    assert_eq!(got(&n), obj! { "carol@example.com" => given("own@example.com", "ownownownownowno") });
    let dj = devices(&admin, tid);
    assert_eq!(dj["default_gmail"], obj! { "user" => "all@example.com", "off" => list!["bob@example.com"] });
    assert_eq!(dj["account_gmail"], obj! { "carol@example.com" => "own@example.com" });

    // 导出、原样导回去：没有改动；文件里去掉默认的（以前的文件）：说一声
    let f = fx.d.join("team.json");
    let file = path_str(&f);
    lines(&admin, &["team-config", "export", tid, file]);
    let mut j = fsx::read_json(&f);
    assert_eq!(list![&j["version"], &j["default_verify_inbox"]], list![8, "all@example.com"]);
    assert_eq!(key_list(&j["inbox_app_passwords"]), ["all@example.com", "own@example.com"]);
    let said = |t: &str, e: &str| j["accounts"][t][e].get("verify_inbox").cloned();
    assert_eq!(said("claude", "alice@example.com"), None, "跟着默认的不写");
    assert_eq!(said("claude", "bob@example.com"), Some(Value::Bool(false)));
    assert_eq!(said("codex", "carol@example.com"), Some(Value::from("own@example.com")));
    let check = || lines(&admin, &["team-config", "check", tid, file]);
    assert_eq!(check()[2], "0", "{:?}", check());
    // 4.1.17 导出的同一份：最外层的两项叫以前的名字，照样认
    let mut old = j.clone();
    for (new, was) in [("default_verify_inbox", "verify_inbox"), ("inbox_app_passwords", "verify_inboxes")] {
        let v = sub(&mut old, &[]).remove(new).expect("导出的里有");
        sub(&mut old, &[]).insert(was, v);
    }
    sub(&mut old, &[]).insert("version", Value::from(7));
    put(&f, &old);
    assert_eq!(check()[2], "0", "{:?}", check());
    sub(&mut j, &[]).remove("default_verify_inbox");
    sub(&mut j, &["inbox_app_passwords"]).remove("all@example.com");
    put(&f, &j);
    let ck = check();
    assert_eq!(ck[2], "1", "{ck:?}");
    assert_in("默认的收登录邮件的 Gmail（没单独设的账号都用它）：all@example.com → 没有", &ck[CHECK_HEAD..].join("\n"));
    // 文件里换一个默认的（bob 改成用它）：说清楚几个账号用它，不说密码；导入以后各台设备照它
    sub(&mut j, &[]).insert("default_verify_inbox", Value::from("new@example.com"));
    sub(&mut j, &["inbox_app_passwords"]).insert("new@example.com", Value::from("newn ewne wnew newn"));
    sub(&mut j, &["accounts", "claude", "bob@example.com"]).remove("verify_inbox");
    put(&f, &j);
    let ck = check();
    let text = ck[CHECK_HEAD..].join("\n");
    assert_in("默认的收登录邮件的 Gmail（没单独设的账号都用它）：all@example.com → new@example.com（2 个账号用它）", &text);
    assert_in("账号 bob@example.com 收登录邮件的 Gmail：没有 → new@example.com（默认的）", &text);
    assert_in("! 文件里给的应用专用密码这里不登录 Gmail 核对", &text);
    assert!(!text.contains("alice@example.com"), "跟着默认的变的不一个个说：{text}");
    assert_not_in("newnew", &ck.join("\n"));
    assert_not_in("newn", &ck.join("\n"));
    assert_eq!(ck[2], "2", "{ck:?}");
    lines(&admin, &["team-config", "apply", tid, file, "--sha", &ck[4]]);
    let new = given("new@example.com", "newnewnewnewnewn");
    assert_eq!(got(&m), obj! { "alice@example.com" => new.clone() });
    assert_eq!(
        got(&n),
        obj! { "bob@example.com" => new.clone(), "carol@example.com" => given("own@example.com", "ownownownownowno") }
    );

    // 以后加进这个 Team 的账号也用它；去掉的账号，单独设的、说过不用的跟着去掉（再加回来照默认的）
    assert_eq!(mail(&["carol@example.com", "--default"]), ["测试组", "2", "new@example.com"], "改用默认的");
    assert_eq!(mail(&["bob@example.com", "off"])[0], "测试组");
    lines(&admin, &["team-map", tid, "claude", "dave@example.com", "US-A"]);
    assert_eq!(mail(&["dave@example.com"])[2..], ["dave@example.com\tnew@example.com", "default"]);
    lines(&admin, &["team-map", tid, "claude", "bob@example.com", "-"]);
    let saved = fsx::read_json(tdir(&admin, tid).join("admin.json"))["config"]["default_gmail"].clone();
    assert_eq!(key_list(&saved), ["user", "password"], "说过不用的账号去掉了，这一项也去掉");
    lines(&admin, &["team-map", tid, "claude", "bob@example.com", "US-B"]);
    assert_eq!(mail(&["bob@example.com"])[2..], ["bob@example.com\tnew@example.com", "default"]);
    // 单独设的就是默认的那个地址：算它跟着默认的（默认的换了一起换）
    gmail.only("new@example.com", "newnewnewnewnewn");
    let r = gmail.set(&admin, tid, "carol@example.com", "new@example.com", "newnewnewnewnewn");
    assert_eq!((r.code, r.out.as_str()), (0, "测试组\n0\n0\ndefault\n"), "{}", r.err);
    // 换一个默认的：第三行是几个账号用着它，再往下是不跟着它的
    gmail.only("own@example.com", "ownownownownowno");
    assert_eq!(gmail.set(&admin, tid, "alice@example.com", "own@example.com", "ownownownownowno").code, 0);
    gmail.only("all@example.com", "allallallallalla");
    let r = gmail.set(&admin, tid, "--default", "all@example.com", "allallallallalla");
    assert_eq!((r.code, r.out.as_str()), (0, "测试组\n2\n3\nalice@example.com\town@example.com\n"), "{}", r.err);

    // 不要默认的了：第三行是原来几个账号用着它；单独设的留着，设备上别的都没有了
    assert_eq!(mail(&["--default", "off"]), ["测试组", "2", "3"]);
    assert_eq!(mail(&["--default", "off"]), ["测试组", "0", "0"]);
    assert_eq!(mail(&[]), [tid, "测试组", "alice@example.com\town@example.com"]);
    assert_eq!(got(&m), obj! { "alice@example.com" => given("own@example.com", "ownownownownowno") });
    assert_eq!(got(&n), obj! {});
    lines(&admin, &["team-config", "export", tid, file, "--force"]);
    let j = fsx::read_json(&f);
    assert_eq!(key_list(&j["inbox_app_passwords"]), ["own@example.com"]);
    assert!(j.get("default_verify_inbox").is_none(), "没有默认的不写");
}

/// 给 ChatGPT、Antigravity 账号设登录密码（cca team password Team 账号 …，3.8.9 起是配置里的 login_passwords，按工具记）：Claude 账号不行
/// （登录不用密码），同一个邮箱两种账号都有时要写 工具:邮箱；密码经 stdin，样子不对的不存（不登录核对）；只发给拿到这个账号的设备，
/// 名单（team devices --json）里只有邮箱；设备上登录 Antigravity 账号时在它专属的 Chrome 里（假的辅助功能：CCA_FAKE_AX）填好、提交，
/// 接住登录完跳到的那一页上的授权码（login-fill）；导出的文件里写在账号那一行（version 3），导入的说一声、不说密码；Team 里去掉这个账号时
/// 跟着去掉，旧版本留下的不算
fn login_passwords(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    // carol 有 ChatGPT、Antigravity 两种账号（两家的账号，密码各是各的），dave 只有 Antigravity 的
    assert_eq!(lines(&admin, &["team-map", tid, "agy", "carol@example.com", "US-A"]).len(), 1);
    assert_eq!(lines(&admin, &["team-map", tid, "agy", "dave@example.com", "US-B"]).len(), 1);
    // m 拿到 Antigravity 的 dave 和 ChatGPT 的 carol，n 只拿到 Claude 的 bob
    let m = fx.device("m");
    with_nodes(&m);
    let link = invite(&admin, tid, "m-mini", &["--accounts", "agy:dave@example.com,codex:carol@example.com"]).0;
    lines_in(&m, &["team-join"], &link);
    let n = fx.device("n");
    with_nodes(&n);
    lines_in(&n, &["team-join"], &invite(&admin, tid, "n-mini", &["--accounts", "claude:bob@example.com"]).0);
    team_apply_as(&m, Some("agy"));
    team_apply_as(&m, Some("codex"));
    team_apply(&n);
    let n_seq = doc(&n, tid).0;
    let set = |who: &str, pw: &str| admin.run_with(&["team-password", tid, who, "set"], pw, &[]);
    let none = obj! { "codex" => list![], "agy" => list![] };
    // 看：没设；登录用密码的工具都列上（App 照它知道哪几种账号能设）
    assert_eq!(lines(&admin, &["team-password", tid]), [tid, "测试组"]);
    assert_eq!(devices(&admin, tid)["login_passwords"], none);
    // 只认这个 Team 里 ChatGPT、Antigravity 的账号（大写照小写认）；一个邮箱两种账号都有时要写工具
    assert_eq!(code(&admin, &["team-password", tid, "alice@example.com"]), "unsupported", "Claude 账号的登录不用密码");
    assert_eq!(code(&admin, &["team-password", tid, "claude:bob@example.com"]), "unsupported");
    assert_eq!(code(&admin, &["team-password", tid, "nobody@example.com"]), "no_account");
    assert_eq!(code(&admin, &["team-password", tid, "codex:dave@example.com"]), "no_account", "dave 只是 Antigravity 的账号");
    assert_eq!(code(&admin, &["team-password", tid, "carol@example.com"]), "ambiguous");
    assert_eq!(
        lines(&admin, &["team-password", tid, "agy:Carol@Example.com"]),
        [tid, "测试组", "agy\tcarol@example.com\t0\tGemini\taccounts.google.com"]
    );
    assert_eq!(
        lines(&admin, &["team-password", tid, "Dave@example.com"])[2],
        "agy\tdave@example.com\t0\tGemini\taccounts.google.com"
    );
    assert_eq!(
        lines(&admin, &["team-password", tid, "codex:carol@example.com"])[2],
        "codex\tcarol@example.com\t0\tChatGPT\tauth.openai.com"
    );
    assert_eq!(code(&admin, &["team-password", tid, "dave@example.com", "on"]), "usage");
    assert_eq!(code(&m, &["team-password", tid]), "not_admin");
    // 样子不对的不存（空的、有换行这些控制字符、太长）；结尾的一个换行不算，前后的空格照原样
    let long = "x".repeat(257);
    for bad in ["", "\n", "two\nlines", "tab\there", long.as_str()] {
        let r = set("dave@example.com", bad);
        assert!(r.code == 1 && r.out.starts_with("bad_password\t"), "{bad:?}：{} {}", r.out, r.err);
    }
    assert_eq!(lines(&admin, &["team-password", tid]), [tid, "测试组"], "没存");
    // 存上：只发给拿到 dave 的两台（建 Team 的这台和 m）；名单里只有邮箱
    let r = set("agy:dave@example.com", " Google pw 1 \n");
    assert_eq!((r.code, r.out.as_str()), (0, "测试组\nagy\ndave@example.com\n2\n"), "{}", r.err);
    assert_eq!(lines(&admin, &["team-password", tid]), [tid, "测试组", "agy\tdave@example.com\tGemini"]);
    assert_eq!(devices(&admin, tid)["login_passwords"], obj! { "codex" => list![], "agy" => list!["dave@example.com"] });
    assert_not_in("Google pw", &admin.ok(&["team-devices", tid, "--json"]));
    let r = set("agy:dave@example.com", " Google pw 1 ");
    assert_eq!((r.code, r.out.as_str()), (0, "测试组\nagy\ndave@example.com\n0\n"), "一样的：配置没变：{}", r.err);
    // 同一个邮箱的 ChatGPT 账号是另一个：各设各的
    assert_eq!(set("codex:carol@example.com", "OpenAI pw 1").code, 0);
    let both = obj! { "codex" => list!["carol@example.com"], "agy" => list!["dave@example.com"] };
    assert_eq!(devices(&admin, tid)["login_passwords"], both);
    m.ok(&["team-sync"]);
    n.ok(&["team-sync"]);
    let pws =
        obj! { "codex" => obj! { "carol@example.com" => "OpenAI pw 1" }, "agy" => obj! { "dave@example.com" => " Google pw 1 " } };
    assert_eq!(doc(&m, tid).1["login_passwords"], pws);
    assert_eq!(doc(&n, tid).0, n_seq, "没拿到这两个账号的设备：配置不变");
    // 设备上：登录 dave（Antigravity）时在它专属的 Chrome 里（假的辅助功能：CCA_FAKE_AX 指的页面，做了什么记在旁边的 .log 里）
    // 邮箱页回车（Google 照登录网址里的 login_hint 填好了，真的就是这样）、填好密码（像真的 Chrome：过两眼才看得到字数）、提交，
    // 接住登录完跳到的那一页上的授权码（state 照登录网址里的），放进剪贴板（假的 pbcopy）、打到 stdout
    m.fake("pbcopy", "cat > \"$HOME/clipboard\"");
    let agy_keys = fsx::read_json(m.cca.join("agy.json"));
    let dkey = key_list(&agy_keys).into_iter().find(|k| k.contains("dave@example.com")).expect("dave 加进来了").to_string();
    let ax = fx.d.join("ax.json");
    let ax_log = fx.d.join("ax.json.log");
    fsx::write(
        &ax,
        r#"{"pages": [{"url": "https://accounts.google.com/v3/signin/identifier", "field": {"id": "identifierId", "value": "dave@example.com"}},
            {"url": "https://accounts.google.com/v3/signin/challenge/pwd", "field": {"secure": true, "lag": 2}, "texts": ["Dave@Example.com"]},
            {"url": "https://accounts.google.com/signin/oauth/consent", "auto": 2},
            {"url": "https://antigravity.google/oauth-callback?code=4/good-fill&state={state}"}]}"#,
    );
    let url = "https://accounts.google.com/o/oauth2/auth?access_type=offline&client_id=x.apps.googleusercontent.com&code_challenge=CC\
               &code_challenge_method=S256&redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&response_type=code&scope=openid\
               &state=st-fill1&login_hint=dave%40example.com";
    let env = [("CCA_TOOL", "agy"), ("CCA_FAKE_AX", path_str(&ax))];
    let r = m.run_with(&["login-fill", dkey.as_str(), url, "20"], "", &env);
    assert_eq!((r.code, r.out.as_str()), (0, "4/good-fill\n"), "{}", r.err);
    assert_eq!(fsx::read_text(m.home.join("clipboard")), "4/good-fill");
    assert_eq!(fsx::read_text(&ax_log), "SUBMIT\nTYPE  Google pw 1 \nSUBMIT\nFINISH\n");
    assert_in("登录页上已经填好邮箱 dave@example.com：已提交", &r.err);
    assert_in("的登录密码是「测试组」给的：会在它专属的 Chrome 里自动填好、提交", &r.err);
    assert_in("已填好「测试组」给的密码、提交", &r.err);
    assert_not_in("Google pw", &r.err);
    // 页面上不是 dave 的登录：不填（这一页放完就不再看：没等到授权码）
    fs::remove_file(&ax_log).expect("删得了");
    fsx::write(
        &ax,
        r#"{"pages": [{"url": "https://accounts.google.com/pwd", "field": {"secure": true}, "texts": ["eve@example.com"], "auto": 3}]}"#,
    );
    let r = m.run_with(&["login-fill", dkey.as_str(), url, "20"], "", &env);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    assert_eq!(fsx::read_text(&ax_log), "FINISH\n");
    assert_in("登录页上不是 dave@example.com 的登录：没有自动填密码", &r.err);
    // 自动填不了的（退出码 2：bash 照旧让用户自己抄授权码）：终端没被允许用辅助功能（说去哪里允许）、不是 agy 的登录网址、这个工具里没给密码
    fsx::write(&ax, r#"{"trusted": false}"#);
    let r = m.run_with(&["login-fill", dkey.as_str(), url, "20"], "", &env);
    assert_eq!((r.code, r.out.as_str()), (2, ""), "{}", r.err);
    assert_in("「系统设置 › 隐私与安全性 › 辅助功能」", &r.err);
    let codex_url = "https://auth.openai.com/oauth/authorize?response_type=code&client_id=app_x&redirect_uri=http%3A%2F%2Flocalhost%3A1455%2Fauth%2Fcallback\
                     &code_challenge=CC&code_challenge_method=S256&state=st-x";
    for (u, tool) in [(codex_url, "agy"), (url, "codex")] {
        let r = m.run_with(&["login-fill", dkey.as_str(), u, "20"], "", &[("CCA_TOOL", tool), ("CCA_FAKE_AX", path_str(&ax))]);
        assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (2, "", ""), "{tool} {u}");
    }
    // 不再给：发布；设备上改回自己输（login-fill 退出码 2，不说话）
    assert_eq!(lines(&admin, &["team-password", tid, "agy:dave@example.com", "off"]), ["测试组", "agy", "dave@example.com", "2"]);
    assert_eq!(lines(&admin, &["team-password", tid, "agy:dave@example.com", "off"]), ["测试组", "agy", "dave@example.com", "0"]);
    assert_eq!(devices(&admin, tid)["login_passwords"], obj! { "codex" => list!["carol@example.com"], "agy" => list![] });
    m.ok(&["team-sync"]);
    assert_eq!(doc(&m, tid).1["login_passwords"], obj! { "codex" => obj! { "carol@example.com" => "OpenAI pw 1" } });
    fsx::write(&ax, r#"{"pages": []}"#);
    let r = m.run_with(&["login-fill", dkey.as_str(), url, "20"], "", &env);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (2, "", ""));
    // 导出（version 3）：登录密码写在账号那一行（按工具：carol 的 ChatGPT 账号那一行有，Antigravity 的那一行没有）；导入一份给 dave 的：
    // 说一声不核对，不说密码，不用另外同意
    let f = fx.d.join("team.json");
    let fs_ = path_str(&f);
    lines(&admin, &["team-config", "export", tid, fs_]);
    let mut j = fsx::read_json(&f);
    assert_eq!(j["version"].i64(), 3, "有登录密码");
    assert_eq!(j["accounts"]["codex"]["carol@example.com"]["password"].str(), "OpenAI pw 1");
    assert!(!j["accounts"]["agy"]["carol@example.com"].obj().contains_key("password"), "按工具记");
    sub(&mut j, &["accounts", "agy", "dave@example.com"]).insert("password", Value::from("Google pw 2"));
    put(&f, &j);
    let ck = lines(&admin, &["team-config", "check", tid, fs_]);
    let said = ck[CHECK_HEAD..].join("\n");
    assert_in("Gemini dave@example.com 的登录密码：设上（登录时在专属的 Chrome 里自动填）", &said);
    assert_in("! 登录密码这里不核对", &said);
    assert_not_in("pw 2", &ck.join("\n"));
    assert_not_in("pw 1", &ck.join("\n"));
    assert_eq!((ck[2].as_str(), ck[6].as_str()), ("1", "-"), "一项改动；不用另外同意：{ck:?}");
    assert_eq!(lines(&admin, &["team-config", "apply", tid, fs_, "--sha", &ck[4]]).len(), 1);
    m.ok(&["team-sync"]);
    assert_eq!(doc(&m, tid).1["login_passwords"]["agy"]["dave@example.com"].str(), "Google pw 2");
    // Team 里去掉 dave：给它的跟着去掉（以后再加回来的同一个账号不会悄悄又带着这个密码）
    lines(&admin, &["team-map", tid, "agy", "dave@example.com", "-"]);
    let carol_only = obj! { "codex" => list!["carol@example.com"], "agy" => list![] };
    assert_eq!(devices(&admin, tid)["login_passwords"], carol_only);
    assert_eq!(lines(&admin, &["team-map", tid, "agy", "dave@example.com", "US-B"]).len(), 1);
    assert_eq!(
        lines(&admin, &["team-password", tid, "agy:dave@example.com"])[2],
        "agy\tdave@example.com\t0\tGemini\taccounts.google.com"
    );
    // 以前的 cca 当管理员去掉账号时不清给它的（不认得这一项）：留下的不算，这个账号加回来也不带（管理员的命令读配置时先去掉，存盘时一起写回）
    lines(&admin, &["team-map", tid, "agy", "dave@example.com", "-"]);
    let path = tdir(&admin, tid).join("admin.json");
    let mut a = fsx::read_json(&path);
    let stale = obj! { "codex" => obj! { "carol@example.com" => "OpenAI pw 1" }, "agy" => obj! { "dave@example.com" => "old pw" } };
    sub(&mut a, &["config"]).insert("login_passwords", stale);
    put(&path, &a);
    assert_eq!(devices(&admin, tid)["login_passwords"], carol_only, "不在 Team 里的账号的不算");
    assert_eq!(lines(&admin, &["team-map", tid, "agy", "dave@example.com", "US-B"]).len(), 1);
    assert_eq!(devices(&admin, tid)["login_passwords"], carol_only, "加回来的 dave 不带旧版本留下的");
    let saved = fsx::read_json(&path)["config"]["login_passwords"].clone();
    assert_eq!(saved, obj! { "codex" => obj! { "carol@example.com" => "OpenAI pw 1" } }, "存盘时一起去掉了");
}

/// 给账号指定登录用的 iPhone（cca team ios，4.1.11 起是配置里的 ios_login）：按邮箱记（同一个邮箱的几种账号共用一台），怎么连那些手机另写；
/// 样子不对的不存；设备名只发给拿到那个账号的设备，怎么连发给拿到这个 Team 的账号的每一台；导出的文件里设备名写在账号那一行（version 5）；Team 里
/// 去掉这个账号时跟着去掉。设备上：照它找手机（经 SSH 问那台 Mac 上登记了哪些，只写后面一截也认得），设备上自己绑定了的照自己的，连不上时说清楚、
/// 不登录不了
fn phones(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    // carol 有 ChatGPT、Antigravity 两种账号；m 拿到这两个，n 只拿到 bob
    assert_eq!(lines(&admin, &["team-map", tid, "agy", "carol@example.com", "US-A"]).len(), 1);
    let m = fx.device("m");
    with_nodes(&m);
    lines_in(
        &m,
        &["team-join"],
        &invite(&admin, tid, "m-mini", &["--accounts", "agy:carol@example.com,codex:carol@example.com"]).0,
    );
    let n = fx.device("n");
    with_nodes(&n);
    lines_in(&n, &["team-join"], &invite(&admin, tid, "n-mini", &["--accounts", "claude:bob@example.com"]).0);
    team_apply_as(&m, Some("agy"));
    team_apply_as(&m, Some("codex"));
    team_apply(&n);
    let n_seq = doc(&n, tid).0;
    // 看：都没指定；写了账号的多一行（它是哪几种账号）；只有管理员能看、能改
    assert_eq!(lines(&admin, &["team-ios", tid]), [tid, "测试组", "各台设备自己配", "", "", "", "", "", "", "on", "off"]);
    let null = || Value::Null;
    let view = |devices: Value, ssh: Value, dir: Value| {
        obj! { "devices" => devices, "ssh" => ssh, "ssh_key" => null(), "config_home" => dir, "resolver" => null(), "hub_port" => null(),
        "hub_token_file" => null(), "key_fingerprint" => null(), "host_fingerprint" => null(), "resolver_over_ssh" => false, "auto" => true }
    };
    let nothing = view(obj! {}, Value::Null, Value::Null);
    assert_eq!(devices(&admin, tid)["ios_login"], nothing);
    assert_eq!(lines(&admin, &["team-ios", tid, "codex:Carol@Example.com"])[IOS_HEAD], "carol@example.com\tChatGPT、Gemini\t");
    assert_eq!(code(&admin, &["team-ios", tid, "nobody@example.com"]), "no_account");
    assert_eq!(code(&admin, &["team-ios", tid, "claude:carol@example.com"]), "no_account", "carol 没有 Claude 的");
    assert_eq!(code(&m, &["team-ios", tid]), "not_admin");
    // 样子不对的不存：带令牌的网址（设备名里不能有）、空的、不像 SSH 地址的、不是完整路径的
    for bad in ["", "http://token@192.0.2.22:8080", "-o", "a\nb"] {
        assert_eq!(code(&admin, &["team-ios", tid, "carol@example.com", "set", bad]), "ios_device", "{bad:?}");
    }
    for bad in ["ssh=http://192.0.2.22", "ssh=-oProxyCommand=x", "config_home=.config/swipt", "ssh=ops@192.0.2.22:0"] {
        assert_eq!(code(&admin, &["team-ios", tid, "host", bad]), "ios_host", "{bad}");
    }
    for bad in ["token=x", "auto=maybe"] {
        assert_eq!(code(&admin, &["team-ios", tid, "host", bad]), "usage", "{bad}：令牌、密钥不能写在这里");
    }
    assert_eq!(devices(&admin, tid)["ios_login"], nothing, "没存");
    // 指定：发给拿到 carol 的两台（建 Team 的这台和 m）；没拿到的那台配置不变
    assert_eq!(lines(&admin, &["team-ios", tid, "agy:carol@example.com", "set", " SE3-1 "]), ["测试组", "carol@example.com", "2"]);
    let (ssh, dir) = ("ops@192.0.2.22:2222", "~/.config/swipt x/*");
    n.ok(&["team-sync"]);
    assert_eq!(doc(&n, tid).0, n_seq, "没拿到这个账号的设备：配置不变");
    // 说手机怎么连：拿到这个 Team 的账号的设备都有（没指定手机的账号由设备解析程序找）；不带别的账号的设备名
    let said = format!("{ssh}（Swipt 配置目录 {dir}）");
    let (kv_ssh, kv_dir) = (format!("ssh={ssh}"), format!("config_home={dir}"));
    // （管理员这台机器没连过它、不知道它的主机密钥：第四行说一声）
    assert_eq!(lines(&admin, &["team-ios", tid, "host", &kv_ssh, &kv_dir]), ["测试组", &said, "3", "unpinned"]);
    assert_eq!(
        lines(&admin, &["team-ios", tid]),
        [tid, "测试组", &said, ssh, "", dir, "", "", "", "on", "off", "carol@example.com\tChatGPT、Gemini\tSE3-1"]
    );
    assert_eq!(
        devices(&admin, tid)["ios_login"],
        view(obj! { "carol@example.com" => "SE3-1" }, Value::from(ssh), Value::from(dir))
    );
    m.ok(&["team-sync"]);
    n.ok(&["team-sync"]);
    let given = obj! { "devices" => obj! { "carol@example.com" => "SE3-1" }, "ssh" => ssh, "config_home" => dir };
    assert_eq!(doc(&m, tid).1["ios_login"], given);
    let how = obj! { "ssh" => ssh, "config_home" => dir };
    assert_eq!(doc(&n, tid).1["ios_login"], how, "没拿到 carol 的设备不知道她的手机是哪台");
    // 设备上：两种工具的 carol 都照它。先看一眼手机在不在（ios-ready：0 用它，3 本来该用、现在用不了，说原因）
    let log = fx.phone_mac(&m);
    let key_in = |file: &str| {
        let j = fsx::read_json(m.cca.join(file));
        key_list(&j).into_iter().find(|k| k.contains("carol@example.com")).expect("carol 加进来了").to_string()
    };
    if has_perl() {
        // 第一次连上时记下它的主机密钥、说一声，以后不再说
        let first = "• 第一次连手机接着的 ops@192.0.2.22:2222：它的主机密钥记进了这台机器的 known_hosts，以后变了就不连\n";
        for (tool, file, says) in [("agy", "agy.json", first), ("codex", "codex.json", "")] {
            let r = m.run_with(&["ios-ready", &key_in(file)], "", &[("CCA_TOOL", tool)]);
            assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", says), "{tool}");
        }
        let asked = fsx::read_text(&log);
        assert_in("-p 2222", &asked);
        assert_in("ops@192.0.2.22", &asked);
        assert_not_in("PHONE-TOKEN", &asked);
        // 管理员写错了名字：说那台 Mac 上有哪些
        lines(&admin, &["team-ios", tid, "carol@example.com", "set", "SE3-9"]);
        m.ok(&["team-sync"]);
        let r = m.run_with(&["ios-ready", &key_in("agy.json")], "", &[("CCA_TOOL", "agy")]);
        assert_eq!(r.code, 3, "{}", r.err);
        assert_in("「测试组」指定在 SE3-9 上登录：", &r.out);
        assert_in("iPhone-SE3-11", &r.out);
        assert_not_in("PHONE-TOKEN", &r.out);
        lines(&admin, &["team-ios", tid, "carol@example.com", "set", "SE3-1"]);
        m.ok(&["team-sync"]);
    }
    // 连不上那台 Mac：同样是 3，说原因（bash 照它改用平常的方式登录）
    m.fake("ssh", "echo 'ssh: connect to host 192.0.2.22 port 2222: Operation timed out' >&2\nexit 255\n");
    let r = m.run_with(&["ios-ready", &key_in("agy.json")], "", &[("CCA_TOOL", "agy")]);
    assert_eq!(r.code, 3, "{}", r.err);
    assert_in("「测试组」指定在 SE3-1 上登录：", &r.out);
    assert_in("192.0.2.22", &r.out);
    // 设备上关掉（cca ios auto off）还是算数：1，不去连
    m.ok_with(&["ios-auto", "off", &key_in("agy.json")], "", &[("CCA_TOOL", "agy")]);
    assert_eq!(m.run_with(&["ios-ready", &key_in("codex.json")], "", &[("CCA_TOOL", "codex")]).code, 1, "同一个邮箱共用");
    // 导出（version 5）：设备名写在账号那一行（按邮箱记的，写在最前面那种账号上），手机接在哪在最外层；照文件换一台、去掉
    let f = fx.d.join("team.json");
    let fs_ = path_str(&f);
    lines(&admin, &["team-config", "export", tid, fs_]);
    let mut j = fsx::read_json(&f);
    assert_eq!(j["version"].i64(), 5);
    assert_eq!(j["ios_login"], obj! { "ssh" => ssh, "config_home" => dir });
    assert_eq!(j["accounts"]["codex"]["carol@example.com"]["ios_device"].str(), "SE3-1");
    sub(&mut j, &["accounts", "codex", "carol@example.com"]).insert("ios_device", Value::from("iPhone-SE3-11"));
    put(&f, &j);
    let ck = lines(&admin, &["team-config", "check", tid, fs_]);
    assert_in("账号 carol@example.com 在哪台 iPhone 上登录：SE3-1 → iPhone-SE3-11", &ck[CHECK_HEAD..].join("\n"));
    assert_eq!((ck[2].as_str(), ck[6].as_str()), ("1", "-"), "一项改动；不用另外同意：{ck:?}");
    assert_eq!(lines(&admin, &["team-config", "apply", tid, fs_, "--sha", &ck[4]]).len(), 1);
    m.ok(&["team-sync"]);
    assert_eq!(doc(&m, tid).1["ios_login"]["devices"]["carol@example.com"].str(), "iPhone-SE3-11");
    // 不再指定：怎么连还留着，设备名没有了；怎么连也去掉，整项都没有了
    assert_eq!(lines(&admin, &["team-ios", tid, "carol@example.com", "off"]), ["测试组", "carol@example.com", "2"]);
    assert_eq!(devices(&admin, tid)["ios_login"], view(obj! {}, Value::from(ssh), Value::from(dir)));
    m.ok(&["team-sync"]);
    assert_eq!(doc(&m, tid).1["ios_login"], how);
    assert_eq!(lines(&admin, &["team-ios", tid, "host", "ssh=", "config_home="]), ["测试组", "各台设备自己配", "3", ""]);
    m.ok(&["team-sync"]);
    assert!(!doc(&m, tid).1.obj().contains_key("ios_login"));
    // Team 里去掉 carol（两种账号都去掉）：给它指定的跟着去掉，加回来不会悄悄又带着；只去掉一种时还在
    lines(&admin, &["team-ios", tid, "carol@example.com", "set", "SE3-1"]);
    lines(&admin, &["team-map", tid, "agy", "carol@example.com", "-"]);
    assert_eq!(devices(&admin, tid)["ios_login"]["devices"], obj! { "carol@example.com" => "SE3-1" });
    lines(&admin, &["team-map", tid, "codex", "carol@example.com", "-"]);
    assert_eq!(devices(&admin, tid)["ios_login"]["devices"], obj! {});
    lines(&admin, &["team-map", tid, "codex", "carol@example.com", "US-A"]);
    assert_eq!(devices(&admin, tid)["ios_login"]["devices"], obj! {});
}

/// 当场生成一把没有口令的 SSH 密钥（仓库里不放私钥）：(私钥文件, 它的内容, 公钥那一行「种类 base64」, 指纹)
fn ssh_key(dir: &Path, name: &str) -> (String, String, String, String) {
    fs::create_dir_all(dir).expect("建得了");
    let file = dir.join(name);
    let run = |args: &[&str]| {
        let out = Cmd::new("ssh-keygen").args(args).arg(&file).pass_env(&["PATH"]).output();
        out.expect("ssh-keygen 运行得了").check().out()
    };
    run(&["-q", "-t", "ed25519", "-N", "", "-C", "phones", "-f"]);
    let fp = run(&["-l", "-E", "sha256", "-f"]).split_whitespace().nth(1).expect("第二段是指纹").to_string();
    let public = fsx::read_text(dir.join(format!("{name}.pub")));
    let line = public.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
    (file.display().to_string(), fsx::read_text(&file), line, fp)
}

/// 整份 iOS 登录的设置放进 Team（4.1.13 起：设备解析程序、Device Hub、没写 --ios 时走不走手机；4.1.19 起：SSH 私钥本身、那台 Mac 的主机密钥），成员的
/// 设备上直接照它，什么都不用自己备。换上一把新的私钥要管理员同意（它发给每台设备）；设备解析程序是在成员的机器上运行的程序，要那台机器上的人同意：
/// 没同意过、换了路径的，不走手机（不绕过它直接连）；自己配的盖过 Team 的，导入时一起换掉
fn phone_settings(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let m = fx.device("m");
    with_nodes(&m);
    lines_in(&m, &["team-join"], &invite(&admin, tid, "m-mini", &["--accounts", "codex:carol@example.com"]).0);
    team_apply_as(&m, Some("codex"));
    let key = {
        let j = fsx::read_json(m.cca.join("codex.json"));
        key_list(&j).into_iter().find(|k| k.contains("carol@example.com")).expect("carol 加进来了").to_string()
    };
    // 照这台机器上配的那一份来：还没配过的说清楚；主目录下的写成 ~/…（各台机器的用户名不一样）
    assert_eq!(code(&admin, &["team-ios", tid, "here"]), "ios_host");
    let home = admin.home.display().to_string();
    admin.ok(&[
        "ios-setup",
        "ssh=ops@192.0.2.22",
        &format!("ssh_key={home}/.ssh/phones"),
        &format!("resolver={home}/bin/find phone"),
        "auto=off",
    ]);
    // 私钥放进去的是内容：这台机器上没有的、带口令的放不了；换上一把新的要先同意（说是哪一把、登录得了哪台 Mac），没同意什么都不存
    let nothing = devices(&admin, tid)["ios_login"].clone();
    let refused = |argv: &[&str], why: &str| {
        let r = admin.run(argv);
        assert_eq!((r.code, r.out.split('\t').next()), (1, Some("ios_host")), "{argv:?}：{}", r.out);
        assert_in(why, &r.out);
    };
    refused(&["team-ios", tid, "here"], "这台机器上没有 SSH 私钥");
    let (file, text, _, fp) = ssh_key(&admin.home.join(".ssh"), "phones");
    let locked = format!("{home}/.ssh/locked");
    let made = Cmd::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "hunter22", "-f", &locked]).pass_env(&["PATH"]).output();
    made.expect("ssh-keygen 运行得了").check();
    refused(&["team-ios", tid, "host", &format!("ssh_key={locked}")], "带着口令");
    refused(&["team-ios", tid, "host", &format!("ssh_key={file}.pub")], "这是公钥");
    let asked = |argv: &[&str]| {
        let r = admin.run(argv);
        assert_eq!((r.code, split_lines(&r.out)), (3, vec![fp.clone(), "ops@192.0.2.22".into()]), "{argv:?}：{}", r.err);
    };
    asked(&["team-ios", tid, "here"]);
    asked(&["team-ios", tid, "here", "ok=SHA256:another"]);
    assert_eq!(devices(&admin, tid)["ios_login"], nothing, "没同意的不存");
    let ok = format!("ok={fp}");
    let said = format!("ops@192.0.2.22（SSH 私钥 {fp}、设备解析程序 ~/bin/find phone）；没写 --ios 时不走手机");
    assert_eq!(lines(&admin, &["team-ios", tid, "here", &ok]), ["测试组", &said, "2", "unpinned"]);
    // 那台 Mac 的主机密钥：这台机器连过它（known_hosts 里有）以后，写一遍地址就带上；私钥没换，不用再同意
    let (_, _, host, host_fp) = ssh_key(&fx.d.join("phone-mac-key"), "host");
    fsx::write(admin.home.join(".ssh/known_hosts"), format!("example.com ssh-rsa AAAA\n192.0.2.22 {host}\n"));
    let said = format!("ops@192.0.2.22（SSH 私钥 {fp}、主机密钥 {host_fp}、设备解析程序 ~/bin/find phone）；没写 --ios 时不走手机");
    assert_eq!(lines(&admin, &["team-ios", tid, "host", "ssh=ops@192.0.2.22"]), ["测试组", &said, "2", ""]);
    let head = lines(&admin, &["team-ios", tid]);
    assert_eq!(head[2..IOS_HEAD], [&said, "ops@192.0.2.22", &fp, "", "~/bin/find phone", "", "", "off", "off"]);
    // 写参数只改写了的那几项；shell、系统自带的程序不能当设备解析程序，令牌的内容不能当路径写
    for bad in [
        "resolver=/bin/sh",
        "resolver=find-phone",
        "resolver=~/bin/../x",
        "hub_token_file=tok-secret-1",
        "hub_port=70000",
        "ssh_key=id_ed25519",
    ] {
        let r = admin.run(&["team-ios", tid, "host", bad]);
        assert_eq!((r.code, r.out.split('\t').next()), (1, Some("ios_host")), "{bad}：{}", r.out);
        assert_not_in("tok-secret-1", &r.out);
    }
    let dir = "~/.config/swipt x/*";
    lines(&admin, &["team-ios", tid, "host", "hub_port=9000", &format!("config_home={dir}"), "auto=on"]);
    m.ok(&["team-sync"]);
    let rest = obj! { "ssh" => "ops@192.0.2.22", "config_home" => dir, "resolver" => "~/bin/find phone", "hub_port" => 9000 };
    let given = with(&with(&rest, "private_key", text.as_str()), "known_hosts", host.as_str());
    assert_eq!(doc(&m, tid).1["ios_login"], given);
    // 移除拿着它的设备时，要说得出它登录得了哪台 Mac；给界面的只有指纹
    assert_eq!(
        first_cols(&lines(&admin, &["team-revoke", "plan", tid, "m-mini"])[0], 5)[2..],
        ["m-mini", "joined", "ops@192.0.2.22"]
    );
    let shown = devices(&admin, tid)["ios_login"].clone();
    assert_has(
        &shown,
        obj! { "ssh_key" => Value::Null, "key_fingerprint" => fp.as_str(), "host_fingerprint" => host_fp.as_str() },
        "",
    );

    // 成员的机器上：没有这个程序——要先用它的不走手机，说缺什么；state 里看得到 Team 写的是什么、用得怎么样
    let cx = [("CCA_TOOL", "codex")];
    let state = |dev: &Device| {
        json::parse(&dev.ok_with(&["gui-state"], "", &[("CCA_RO", "1")])).expect("是 JSON")["config"]["ios_login"].clone()
    };
    let one = |dev: &Device| state(dev)["teams"].list().first().cloned().expect("说了怎么连的 Team 在里面");
    let prints = with(&with(&rest, "key_fingerprint", fp.as_str()), "host_fingerprint", host_fp.as_str());
    assert_has(&one(&m), with(&with(&with(&prints, "ssh_key", Value::Null), "state", "missing"), "auto", true), "给 App 的");
    let whole = m.ok_with(&["gui-state"], "", &[("CCA_RO", "1")]);
    assert!(!whole.contains("PRIVATE KEY") && !whole.contains(&host), "只有指纹");
    assert_eq!(state(&m)["configured"], Value::from(false), "这台机器上自己什么都没配");
    let ready = |dev: &Device| dev.run_with(&["ios-ready", &key], "", &cx);
    let r = ready(&m);
    assert_eq!(r.code, 3, "{}", r.err);
    assert_in("「测试组」要先用设备解析程序给手机准备代理和定位，这台机器上没有它（或者运行不了）：~/bin/find phone", &r.out);
    assert_eq!(m.ok_with(&["ios-import", "held", &key], "", &cx), "\n", "没有的程序不用问同不同意");

    // 有了：还没同意，也不走手机，一次都没运行过；同意的是这个 Team 的这个路径，管理员换了路径、换了别的设置都要照新的范围再问
    let prog = m.home.join("bin/find phone");
    let (ran, answer) = (fx.d.join("resolver.log"), fx.d.join("answer.json"));
    fs::create_dir_all(prog.parent().expect("有上一层")).expect("建得了");
    // 它自己也要连那台 Mac：运行它的时候主机密钥已经记下了
    let known = m.home.join(".ssh/known_hosts");
    let see = format!("cat '{}' >> '{}' 2>&1", known.display(), ran.display());
    fsx::write(&prog, format!("#!/bin/sh\ncat >> '{}'\n{see}\nexec cat '{}'\n", ran.display(), answer.display()));
    fsx::write(&answer, r#"{"ok": true, "device": "iPhone-SE3-1", "ssh": "ops@192.0.2.22", "config_home": "/ops/1"}"#);
    fs::set_permissions(&prog, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("改得了权限");
    assert_eq!(one(&m)["state"].str(), "ask");
    let r = ready(&m);
    assert_eq!(r.code, 3, "{}", r.err);
    assert_in("这台机器上还没同意运行它（~/bin/find phone）：先运行 cca codex ios import", &r.out);
    assert_eq!(m.ok_with(&["ios-import", "held", &key], "", &cx), format!("{tid}\n"));
    let session = m.home.join("ios.json").display().to_string();
    let resolve = |dev: &Device| dev.run_with(&["ios-resolve", &key, &session], "", &cx);
    assert_ne!(resolve(&m).code, 0, "写明了 --ios 的也要先同意");
    assert!(!ran.exists(), "没同意的一次都不运行");
    let ask = lines(&m, &["ios-import"]);
    let say = format!(
        "ops@192.0.2.22（Swipt 配置目录 {dir}、SSH 私钥 {fp}、主机密钥 {host_fp}、设备解析程序 ~/bin/find phone、Device Hub 端口 9000）"
    );
    assert_eq!(ask[..7], [tid, "测试组", "ask", "ask", "~/bin/find phone", &say, ""]);
    assert_eq!(m.run(&["ios-import", "apply", tid, "0123456789abcdef"]).code, 1, "范围对不上的不算同意");
    assert_eq!(lines(&m, &["ios-import", "apply", tid, &ask[7]]), [&*say]);
    assert_eq!(
        m.config()["ios"],
        obj! { "teams" => obj! { tid => obj! { "resolver" => "~/bin/find phone" } } },
        "只记下同意的，别的都照 Team 现在的"
    );
    assert_eq!((one(&m)["state"].str(), ready(&m).code), ("used", 0));
    let [given_key, pin] = ["ios_key", "ios_host"].map(|n| tdir(&m, tid).join(n));
    assert!(!given_key.exists() && !pin.exists() && !known.exists(), "要连了才写");
    let r = resolve(&m);
    assert_eq!(r.code, 0, "{}", r.err);
    let key_path = given_key.display().to_string();
    assert_has(
        &fsx::read_json(&session),
        obj! { "device" => "iPhone-SE3-1", "ssh" => "ops@192.0.2.22", "ssh_key" => key_path.as_str(), "lent" => true,
        "pinned" => path_str(&pin), "config_home" => "/ops/1", "hub_port" => 9000, "resolver" => "~/bin/find phone" },
        "手机和配置目录是设备解析程序给的，别的照 Team 的",
    );
    // Team 给的私钥写成只给自己读写的文件，那台 Mac 的主机密钥记进这台机器的 known_hosts（说一声，只记一次），都告诉设备解析程序
    let host_line = format!("192.0.2.22 {host}\n");
    assert_eq!((fsx::read_text(&given_key), fsx::mode(&given_key)), (text.clone(), 0o600));
    assert_eq!((fsx::read_text(&pin), fsx::read_text(&known)), (host_line.clone(), host_line.clone()));
    assert_in(
        &format!("• 「测试组」写了手机接着的 ops@192.0.2.22 的主机密钥（{host_fp}）：记进了这台机器的 ~/.ssh/known_hosts"),
        &r.err,
    );
    let told = fsx::read_text(&ran);
    assert_in("carol@example.com", &told);
    assert_in(&format!(r#""ssh": "ops@192.0.2.22", "ssh_key": "{key_path}""#), &told);
    assert_in(&format!("192.0.2.22 {host}"), &told);
    // 它只说了是哪台手机：在 Team 说的那台 Mac 上找到它和它的配置目录；那里没有这一台的，让它还原，停下
    if has_perl() {
        let log = fx.phone_mac(&m);
        fsx::write(&answer, r#"{"ok": true, "device": "SE3-11"}"#);
        let r = resolve(&m);
        assert_eq!(r.code, 0, "{}", r.err);
        let got = fsx::read_json(&session);
        assert_has(&got, obj! { "device" => "iPhone-SE3-11", "ssh" => "ops@192.0.2.22", "hub_port" => 9000 }, "");
        assert!(got["config_home"].str().ends_with("/swipt x/1"), "{}", got["config_home"].str());
        assert_eq!(r.err.matches("主机密钥").count(), 0, "记过了，不再说：{}", r.err);
        // 只用 Team 给的那一把，只认它说的主机密钥，不问人、不转发 agent
        let argv = fsx::read_text(&log);
        for want in [
            "BatchMode=yes",
            "ForwardAgent=no",
            "IdentitiesOnly=yes",
            "StrictHostKeyChecking=yes",
            "HostKeyAlias=192.0.2.22",
            &format!("UserKnownHostsFile=\"{}\"", pin.display()),
            &format!("-i {key_path} -- ops@192.0.2.22 "),
        ] {
            assert_in(want, &argv);
        }
        assert_not_in("PRIVATE KEY", &argv);
        assert_eq!(fsx::read_text(&known), host_line, "只记一次");
        assert_not_in("cleanup", &fsx::read_text(&ran));
        fsx::write(&answer, r#"{"ok": true, "device": "SE3-9", "cleanup": true, "cleanup_state": {"was": "US"}}"#);
        let r = resolve(&m);
        assert_ne!(r.code, 0);
        assert_in("设备解析程序给的是 SE3-9：", &r.err);
        assert_in(r#""was": "US""#, &fsx::read_text(&ran));
    }
    // 这台机器连过它、记着的是另一把：信任谁是这台机器的人的事，那里不动，说一次怎么办；写不进 known_hosts 的也说一次。两种 cca 都照 Team 说的连
    fsx::write(&answer, r#"{"ok": true, "device": "iPhone-SE3-1", "ssh": "ops@192.0.2.22", "config_home": "/ops/1"}"#);
    let again = |why: &str| {
        let _ = fs::remove_file(&pin);
        for (n, want) in [("第一次", 1), ("第二次", 0)] {
            let r = resolve(&m);
            assert_eq!(r.code, 0, "{}", r.err);
            assert_eq!(r.err.matches(why).count(), want, "{n}：{}", r.err);
            assert_eq!(fsx::read_json(&session)["pinned"].str(), path_str(&pin));
            assert_eq!(fsx::read_text(&pin), host_line);
        }
    };
    let old = format!("192.0.2.22 {}\n", ssh_key(&fx.d.join("phone-mac-key"), "old").2);
    fsx::write(&known, &old);
    again(
        "known_hosts 里记着的不一样：那里没动，cca 连它时照「测试组」的。是那台 Mac 换了的话，去掉旧的：ssh-keygen -R 192.0.2.22",
    );
    assert_eq!(fsx::read_text(&known), old);
    fs::remove_file(&known).expect("删得掉");
    fs::create_dir(&known).expect("建得了");
    again("没记进这台机器的 known_hosts（写不进 ");
    fs::remove_dir(&known).expect("删得掉");

    // 自己配的盖过 Team 的；导入就是去掉自己的（私钥也是：Team 给了一把），单独绑定的手机留着
    m.ok_with(&["ios-bind", &key, "iPhone-SE3-5"], "", &cx);
    m.ok(&["ios-setup", "ssh=me@192.0.2.99", "ssh_key=~/.ssh/mine", "hub_port=9100"]);
    assert_eq!(one(&m)["state"].str(), "own");
    let ask = lines(&m, &["ios-import", "测试组"]);
    assert_eq!(ask[2..4], ["own", "ok"]);
    assert_eq!(ask[6], "me@192.0.2.99（SSH 私钥 ~/.ssh/mine、Device Hub 端口 9100）");
    lines(&m, &["ios-import", "apply", tid, &ask[7]]);
    let left = m.config()["ios"].clone();
    assert_has(&left, obj! { "teams" => obj! { tid => obj! { "resolver" => "~/bin/find phone" } } }, "");
    assert!(["ssh", "ssh_key", "hub_port"].iter().all(|k| !left.obj().contains_key(k)), "{left:?}");
    assert!(left["accounts"].obj().keys().count() == 1, "绑定的还在");
    m.ok_with(&["ios-forget", "account", &key], "", &cx);
    // 只是私钥不一样的：自己写的那把在，就还用它（说得出来、能换成 Team 的）；不在了（换了机器），用 Team 的
    let mine = ssh_key(&m.home.join(".ssh"), "mine").0;
    m.ok(&["ios-setup", "ssh_key=~/.ssh/mine"]);
    let used = |m: &Device| {
        fsx::write(&answer, r#"{"ok": true, "device": "iPhone-SE3-1", "ssh": "ops@192.0.2.22", "config_home": "/ops/1"}"#);
        assert_eq!(resolve(m).code, 0);
        fsx::read_json(&session)["ssh_key"].str().to_string()
    };
    assert_eq!((one(&m)["state"].str(), &*used(&m)), ("own", "~/.ssh/mine"));
    fs::rename(&mine, m.home.join("moved")).expect("挪得走");
    assert_eq!((one(&m)["state"].str(), used(&m)), ("used", key_path.clone()));
    fs::rename(m.home.join("moved"), &mine).expect("挪得回");
    let ask = lines(&m, &["ios-import"]);
    assert_in("~/.ssh/mine", &ask[6]);
    lines(&m, &["ios-import", "apply", tid, &ask[7]]);
    assert_eq!((one(&m)["state"].str(), used(&m)), ("used", key_path));

    // 管理员换了路径：要再同意一次；这台机器上不要了的，去掉以后同样要再同意。没写设备解析程序的 Team 什么都不用同意
    lines(&admin, &["team-ios", tid, "host", "resolver=~/bin/other"]);
    m.ok(&["team-sync"]);
    fs::copy(&prog, m.home.join("bin/other")).expect("拷得了");
    assert_eq!((one(&m)["state"].str(), ready(&m).code), ("ask", 3));
    lines(&admin, &["team-ios", tid, "host", "resolver=~/bin/find phone"]);
    m.ok(&["team-sync"]);
    assert_eq!(ready(&m).code, 0);
    assert_eq!(m.ok(&["ios-forget", "team", "测试组"]), "测试组\n");
    assert_eq!((one(&m)["state"].str(), ready(&m).code), ("ask", 3));
    assert_eq!(m.run(&["ios-forget", "team", "测试组"]).code, 1, "本来就没有");
    lines(&admin, &["team-ios", tid, "host", "resolver=", "auto=off"]);
    m.ok(&["team-sync"]);
    assert_eq!((one(&m)["state"].str(), ready(&m).code), ("used", 1), "没有手机可用的不走手机");

    // 导出：私钥本身、主机密钥写成 version 9，照文件改回来；旧的 version 里不收
    let f = fx.d.join("team.json");
    let fs_ = path_str(&f);
    lines(&admin, &["team-config", "export", tid, fs_]);
    let mut j = fsx::read_json(&f);
    let host_of = |key: &str| {
        obj! { "ssh" => "ops@192.0.2.22", "ssh_key" => key, "config_home" => dir, "hub_port" => 9000, "auto" => false }
    };
    assert_eq!((j["version"].i64(), &j["ios_login"]), (9, &with(&host_of(&text), "known_hosts", host.as_str())));
    let import = |j: &Value| {
        put(&f, j);
        let ck = lines(&admin, &["team-config", "check", tid, fs_]);
        assert_eq!(lines(&admin, &["team-config", "apply", tid, fs_, "--sha", &ck[4]]).len(), 1);
        ck[CHECK_HEAD..].join("\n")
    };
    sub(&mut j, &["ios_login"]).insert("hub_port", Value::from(9001));
    assert_in("登录用的 iPhone 怎么连：", &import(&j));
    assert_eq!(devices(&admin, tid)["ios_login"]["hub_port"].i64(), 9001);
    sub(&mut j, &[]).insert("version", Value::from(5));
    put(&f, &j);
    let r = admin.run(&["team-config", "check", tid, fs_]);
    assert_ne!(r.code, 0);
    assert_in("version 写 6", &r.out);
    assert_in("version 写 9", &r.out);
    assert_not_in("PRIVATE KEY-----\n", &r.out);

    // 换一把：设备上写成了文件的跟着换；换成以前的写法（私钥在各台设备上的路径，version 6）：设备上的那一份删掉，照路径来
    let (_, text2, _, fp2) = ssh_key(&fx.d.join("another"), "phones");
    let six = with(&with(&j, "version", 9), "ios_login", with(&host_of(&text2), "known_hosts", host.as_str()));
    let said = import(&six);
    assert_in(&format!("! SSH 私钥 {fp2} 会发给拿到这个 Team 的账号的每台设备，它们都能用它登录 ops@192.0.2.22"), &said);
    assert_eq!(fsx::read_text(&given_key), text, "还没同步");
    m.ok(&["team-sync"]);
    assert_eq!((fsx::read_text(&given_key), fsx::mode(&given_key)), (text2, 0o600));
    assert!(pin.exists());
    import(&with(&with(&j, "version", 6), "ios_login", host_of("~/.ssh/phones")));
    m.ok(&["team-sync"]);
    assert_eq!(doc(&m, tid).1["ios_login"], with(&host_of("~/.ssh/phones"), "hub_port", 9000));
    assert!(!given_key.exists() && !pin.exists(), "配置里没有了，写成的文件也没有了");
    lines(&admin, &["team-config", "export", tid, fs_, "--force"]);
    assert_eq!(fsx::read_json(&f)["version"].i64(), 6, "只写了路径的，旧版本的 cca 照样能导入");

    // 退出了这个 Team：同意过的也不算了
    lines(&admin, &["team-ios", tid, "host", "resolver=~/bin/find phone"]);
    m.ok(&["team-sync"]);
    let ask = lines(&m, &["ios-import"]);
    lines(&m, &["ios-import", "apply", tid, &ask[7]]);
    assert_has(&m.config()["ios"]["teams"], obj! { tid => obj! { "resolver" => "~/bin/find phone" } }, "");
    lines(&m, &["team-leave", "apply", tid]);
    assert!(!m.config().obj().contains_key("ios"), "{:?}", m.config()["ios"]);
}

/// 设备解析程序就在手机接着的那台 Mac 上（resolver_over_ssh）：成员的设备经 SSH 去那里用它，自己什么都不用装、不用同意；这台机器上自己配了的照自己的。
/// 告诉它的只有是哪个账号，它说的 SSH 地址不算；登录完、手机用不了时也在那里收尾。说不清在哪的不收，那里没有它的先说出来；改回各台设备上的又要那里的人同意
fn phone_program_there(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let m = fx.device("m");
    with_nodes(&m);
    lines_in(&m, &["team-join"], &invite(&admin, tid, "m-mini", &["--accounts", "codex:carol@example.com"]).0);
    team_apply_as(&m, Some("codex"));
    let key = {
        let j = fsx::read_json(m.cca.join("codex.json"));
        key_list(&j).into_iter().find(|k| k.contains("carol@example.com")).expect("carol 加进来了").to_string()
    };
    let (ssh, dir, program) = ("ssh=ops@192.0.2.22", "~/.config/swipt x/*", "resolver=~/bin/find phone");
    let kv_dir = format!("config_home={dir}");
    let host = |kv: &[&str]| [&["team-ios", tid, "host"], kv].concat().into_iter().map(str::to_string).collect::<Vec<_>>();
    let set = |kv: &[&str]| {
        let argv = host(kv);
        let got = lines(&admin, &argv.iter().map(String::as_str).collect::<Vec<_>>());
        m.ok(&["team-sync"]);
        got
    };
    for kv in [&["resolver_over_ssh=on"][..], &["resolver_over_ssh=on", ssh], &["resolver_over_ssh=on", program]] {
        let r = admin.run(&host(kv).iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!((r.code, r.out.split('\t').next()), (1, Some("ios_host")), "{kv:?}：{}", r.out);
        assert_in("要写上那台 Mac 的 SSH 地址（--ssh）和它在那里的路径（--resolver）", &r.out);
    }
    assert_eq!(code(&admin, &["team-ios", tid, "host", "resolver_over_ssh=maybe"]), "usage");
    let said = format!("ops@192.0.2.22（Swipt 配置目录 {dir}、那台 Mac 上的设备解析程序 ~/bin/find phone）");
    assert_eq!(set(&[ssh, &kv_dir, program, "resolver_over_ssh=on"]), ["测试组", &said, "2", "unpinned"]);
    let head = || lines(&admin, &["team-ios", tid])[2..IOS_HEAD].to_vec();
    assert_eq!(head(), [&said, "ops@192.0.2.22", "", dir, "~/bin/find phone", "", "", "on", "on"]);
    let given =
        obj! { "ssh" => "ops@192.0.2.22", "config_home" => dir, "resolver" => "~/bin/find phone", "resolver_over_ssh" => true };
    assert_eq!(doc(&m, tid).1["ios_login"], given);

    // 成员的设备上：马上就是在用，没有要问的，也不看这台机器上有没有它
    let cx = [("CCA_TOOL", "codex")];
    let one = || {
        let j = json::parse(&m.ok_with(&["gui-state"], "", &[("CCA_RO", "1")])).expect("是 JSON");
        j["config"]["ios_login"]["teams"].list().first().cloned().expect("说了怎么连的 Team 在里面")
    };
    assert_has(&one(), obj! { "state" => "used", "resolver" => "~/bin/find phone", "resolver_over_ssh" => true }, "");
    assert_eq!(lines(&m, &["ios-import"])[..7], [tid, "测试组", "used", "ok", "~/bin/find phone", &said, ""]);
    assert_eq!(m.ok_with(&["ios-import", "held", &key], "", &cx), "\n");
    if has_perl() {
        let log = fx.phone_mac(&m);
        let mac = fx.d.join("phone-mac");
        let (ran, answer) = (fx.d.join("resolver.log"), fx.d.join("answer.json"));
        let put_program = |at: &Path| {
            fs::create_dir_all(at.parent().expect("有上一层")).expect("建得了");
            let body = "{ echo \"HOME=$HOME\"; cat; echo; }";
            fsx::write(at, format!("#!/bin/sh\n{body} >> '{}'\ncat '{}'\n", ran.display(), answer.display()));
            fs::set_permissions(at, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("改得了权限");
        };
        let session = m.home.join("ios.json").display().to_string();
        let ready = || m.run_with(&["ios-ready", &key], "", &cx);
        let resolve = || m.run_with(&["ios-resolve", &key, &session], "", &cx);
        // 那里没有它：没写 --ios 的登录先看一眼，改用平常的方式；写明了的停下。都说是那台 Mac 上的，谁去放好
        let r = ready();
        assert_eq!(r.code, 3, "{}", r.err);
        let none = "手机接着的 ops@192.0.2.22 上没有设备解析程序 ~/bin/find phone，或者运行不了：请管理员在那台 Mac 上放好它";
        assert_in(none, &r.out);
        let r = resolve();
        assert_ne!(r.code, 0);
        assert_in(none, &r.err);
        // 放好了：先看一眼不运行它。登录时在那台 Mac 上运行，说了在哪；告诉它的没有这台机器上的别名、怎么连
        put_program(&mac.join("bin/find phone"));
        assert_eq!(ready().code, 0);
        assert!(!ran.exists(), "先看一眼不运行它");
        let state = r#""cleanup": true, "cleanup_state": {"was": "US"}"#;
        fsx::write(&answer, format!(r#"{{"ok": true, "device": "SE3-1", "ssh": "me@192.0.2.77", "ssh_key": "/nope", {state}}}"#));
        let r = resolve();
        assert_eq!(r.code, 0, "{}", r.err);
        assert_in("由手机接着的 ops@192.0.2.22 上的设备解析程序准备代理和定位，可能要几分钟", &r.err);
        let told = || {
            let text = fsx::read_text(&ran);
            let _ = fs::remove_file(&ran);
            let (home, req) = text.split_once('\n').expect("先是主目录，再是请求");
            (home.to_string(), json::parse(req.trim_end()).unwrap_or_else(|e| panic!("一次一个请求：{e:?}\n{text}")))
        };
        let there = format!("HOME={}", mac.display());
        let (home, req) = told();
        assert_eq!((home, key_list(&req)), (there.clone(), vec!["version", "op", "tool", "email", "node"]));
        assert_has(&req, obj! { "op" => "resolve", "tool" => "codex", "email" => "carol@example.com" }, "");
        // 它只说了是哪台手机：配置目录在那台 Mac 上找。怎么连照这边的，它写的不算
        let got = fsx::read_json(&session);
        assert_has(
            &got,
            obj! { "device" => "iPhone-SE3-1", "ssh" => "ops@192.0.2.22", "ssh_key" => "", "resolver" => "~/bin/find phone", "resolver_over_ssh" => true },
            "",
        );
        assert!(got["config_home"].str().ends_with("/phone-mac/.config/swipt x/0"), "{}", got["config_home"].str());
        m.ok_with(&["ios-cleanup", &session], "", &cx);
        let (home, req) = told();
        assert_eq!(home, there, "收尾也在那里");
        assert_has(&req, obj! { "op" => "cleanup", "device" => "iPhone-SE3-1", "cleanup_state" => obj! { "was" => "US" } }, "");
        // 说了配置目录的照它的，不再找；Team 指定了手机的告诉它。那里没有这台手机的，让它还原，停下；它没成的照它说的
        lines(&admin, &["team-ios", tid, "carol@example.com", "set", "SE3-1"]);
        m.ok(&["team-sync"]);
        fsx::write(&answer, r#"{"ok": true, "device": "iPhone-SE3-1", "config_home": "/ops/1"}"#);
        let r = resolve();
        assert_eq!((r.code, fsx::read_json(&session)["config_home"].str()), (0, "/ops/1"), "{}", r.err);
        assert_in("iOS 设备 SE3-1：由手机接着的 ops@192.0.2.22 上的设备解析程序对好代理和定位", &r.err);
        assert_eq!(told().1["device"].str(), "SE3-1");
        lines(&admin, &["team-ios", tid, "carol@example.com", "off"]);
        m.ok(&["team-sync"]);
        fsx::write(&answer, format!(r#"{{"ok": true, "device": "SE3-9", {state}}}"#));
        let r = resolve();
        assert_ne!(r.code, 0);
        assert_in("设备解析程序给的是 SE3-9：", &r.err);
        let text = fsx::read_text(&ran);
        assert_eq!(text.matches(&*there).count(), 2, "{text}");
        assert_in(r#""op": "cleanup""#, &text);
        fs::remove_file(&ran).expect("删得掉");
        fsx::write(&answer, r#"{"ok": false, "error": "这个账号没有手机"}"#);
        let r = resolve();
        assert_ne!(r.code, 0);
        assert_in("这个账号没有手机", &r.err);
        let _ = told();

        // 这台机器上自己配了地址的：去自己写的那台上运行
        fsx::write(&answer, r#"{"ok": true, "device": "iPhone-SE3-1", "config_home": "/ops/1"}"#);
        m.ok(&["ios-setup", "ssh=me@192.0.2.99"]);
        fsx::write(&log, "");
        assert_eq!((ready().code, resolve().code, told().0), (0, 0, there.clone()));
        assert_eq!(fsx::read_json(&session)["ssh"].str(), "me@192.0.2.99");
        assert_not_in("ops@192.0.2.22", &fsx::read_text(&log));
        // 自己配了设备解析程序的：在这台机器上运行自己的（路径一样也是），照旧告诉它怎么连；导入就是去掉自己配的，不用记下同意
        put_program(&m.home.join("bin/find phone"));
        m.ok(&["ios-setup", "ssh=", program]);
        assert_eq!((one()["state"].str(), ready().code, resolve().code), ("own", 0, 0));
        let (home, req) = told();
        assert_eq!((home, req["ssh"].str()), (format!("HOME={}", m.home.display()), "ops@192.0.2.22"));
        assert_has(&fsx::read_json(&session), obj! { "resolver_over_ssh" => false }, "");
        let ask = lines(&m, &["ios-import"]);
        assert_eq!(ask[2..7], ["own", "ok", "~/bin/find phone", &said, "手机接在这台机器上（设备解析程序 ~/bin/find phone）"]);
        assert_eq!(lines(&m, &["ios-import", "apply", tid, &ask[7]]), [&*said]);
        assert!(!m.config().obj().contains_key("ios"), "{:?}", m.config()["ios"]);
        assert_eq!((one()["state"].str(), resolve().code, told().0), ("used", 0, there));
        fs::remove_file(m.home.join("bin/find phone")).expect("删得掉");
    }

    // 改回各台设备上的：又是每台设备自己装、那里的人同意；去掉程序的，这一项跟着没有了
    assert_eq!(set(&["resolver_over_ssh=off"])[1], said.replace("那台 Mac 上的", ""));
    assert_eq!((one()["state"].str(), doc(&m, tid).1["ios_login"].obj().contains_key("resolver_over_ssh")), ("missing", false));
    set(&["resolver_over_ssh=on"]);
    assert_eq!(one()["state"].str(), "used");
    // 导出是 version 10，照文件改回来
    let f = fx.d.join("team.json");
    let fs_ = path_str(&f);
    lines(&admin, &["team-config", "export", tid, fs_]);
    let j = fsx::read_json(&f);
    assert_eq!((j["version"].i64(), &j["ios_login"]), (10, &given));
    set(&["resolver="]);
    assert_eq!(head()[4..], ["", "", "", "on", "off"]);
    let ck = lines(&admin, &["team-config", "check", tid, fs_]);
    assert_in("! 设备解析程序 ~/bin/find phone 要在 ops@192.0.2.22 上放好", &ck[CHECK_HEAD..].join("\n"));
    lines(&admin, &["team-config", "apply", tid, fs_, "--sha", &ck[4]]);
    m.ok(&["team-sync"]);
    assert_eq!(doc(&m, tid).1["ios_login"], given);
}

/// Team 的节点（cca team node）：列出来不带密钥；加、复制（整份复制，密钥不出这台设备）、去掉；还有账号、别的节点、安装客户端
/// 用着的去不掉；没人用的节点不改各台设备的配置，有账号走它了才发出去；实测用的临时内核配置；照实测的结果判断
fn nodes(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let bob = fx.device("bob");
    lines_in(&bob, &["team-join"], &invite(&admin, tid, "bob", &["--accounts", "claude:alice@example.com"]).0);
    let seq = doc(&bob, tid).0;
    let j = jl(&admin, &["team-node-ls", tid, "--json"]);
    assert_eq!(
        list![&j["kind"], &j["team"], &j["name"], &j["group"], &j["install_node"]],
        list!["team_nodes", tid, "测试组", "OpenAi", "US-D"]
    );
    assert_eq!(
        j["accounts"],
        obj! {
            "claude" => obj! { "alice@example.com" => "US-A", "bob@example.com" => "US-B" },
            "codex" => obj! { "carol@example.com" => "US-A" },
            "agy" => obj! {},
        }
    );
    let by = keyed(&j["nodes"], "name");
    assert_eq!(key_list(&by), ["US-A", "US-B", "US-C", "US-D", "US-E"]);
    assert_eq!(
        list![&by["US-A"]["accounts"], &by["US-B"]["dialer"], &by["US-D"]["install"], &by["US-E"]["accounts"]],
        list![list!["claude:alice@example.com", "codex:carol@example.com"], "US-C", true, list![]]
    );
    let listed = lines(&admin, &["team-node-ls", tid]);
    assert!(listed.iter().any(|line| line == "US-E\tsocks5\t192.0.2.10\t1149\t-\t-\t0"), "没有的栏写 -：{listed:?}");
    assert_eq!(code(&bob, &["team-node-ls", tid]), "not_admin");
    // 加：带密码的节点；列出来没有密码
    let hk = obj! {
        "name" => "HK-A", "type" => "socks5", "server" => "192.0.2.20", "port" => 1090, "username" => "u",
        "password" => "s3cret-pass",
    };
    assert_eq!(lines_in(&admin, &["team-node-add", tid], &dumps(&hk)), ["HK-A", "0"], "还没有账号走它：哪台设备的配置都不变");
    assert_eq!(code_in(&admin, &["team-node-add", tid], &dumps(&hk)), "name");
    assert_eq!(code_in(&admin, &["team-node-add", tid], "[1]"), "node");
    assert_eq!(code_in(&admin, &["team-node-add", tid], &dumps(&with(&hk, "name", "CCA-1"))), "node", "照成员设备查配置的那一套查");
    for argv in [vec!["team-node-ls", tid], vec!["team-node-ls", tid, "--json"]] {
        assert_not_in("s3cret-pass", &admin.ok(&argv));
    }
    // 复制：定义一样（连密码），名字、端口换掉；模板不跟着变
    assert_eq!(lines(&admin, &["team-node-copy", tid, "HK-A", "HK-B", "--port", "1091"]), ["HK-B", "0"]);
    assert_eq!(code(&admin, &["team-node-copy", tid, "HK-X", "HK-C"]), "no_node");
    assert_eq!(code(&admin, &["team-node-copy", tid, "HK-A", "US-A"]), "name");
    assert_eq!(code(&admin, &["team-node-copy", tid, "HK-A", "HK-C", "--port", "0"]), "usage");
    let admin_json = tdir(&admin, tid).join("admin.json");
    let px = keyed(&fsx::read_json(&admin_json)["config"]["nodes"]["proxies"], "name");
    assert_eq!(list![&px["HK-B"], &px["HK-A"]["port"]], list![with(&with(&hk, "name", "HK-B"), "port", 1091), 1090]);
    bob.ok(&["team-sync"]);
    assert_eq!(doc(&bob, tid).0, seq, "加了没人用的节点：bob 的配置没变");
    // 有账号走它了才发出去（bob 有 alice）；这时去不掉
    assert_eq!(lines(&admin, &["team-map", tid, "claude", "alice@example.com", "HK-B"]), ["2"]);
    bob.ok(&["team-sync"]);
    assert_eq!(proxy_names(&doc(&bob, tid).1), ["US-D", "HK-B"], "还有安装客户端用的");
    assert_eq!(code(&admin, &["team-node-rm", tid, "HK-B"]), "node_used");
    let r = admin.run(&["team-node-rm", tid, "HK-B"]);
    assert_in("claude:alice@example.com", &r.out);
    assert_eq!(
        ["US-C", "US-D", "NOPE"].map(|n| code(&admin, &["team-node-rm", tid, n])),
        ["node_used", "node_used", "no_node"],
        "别的节点经它连出去、安装客户端用它、没有这个节点"
    );
    lines(&admin, &["team-map", tid, "claude", "alice@example.com", "US-A"]);
    assert_eq!(lines(&admin, &["team-node-rm", tid, "HK-B"]), ["0"]);
    assert_eq!(lines(&admin, &["team-node-rm", tid, "HK-A"]), ["0"]);
    let left = jl(&admin, &["team-node-ls", tid, "--json"]);
    assert!(!left["nodes"].list().iter().any(|n| n["name"] == Value::from("HK-A")));
    // 安装客户端用的节点：只能是这个 Team 的；换了每台设备的配置都带着新的（连同它的定义），原来的没人用了就不再带；- 是不再指定；
    // stdout 是原来的、存上了几台
    assert_eq!(["NOPE", " "].map(|n| code(&admin, &["team-node-install", tid, n])), ["no_node", "usage"]);
    assert_eq!(code(&bob, &["team-node-install", tid, "US-E"]), "not_admin");
    assert_eq!(lines(&admin, &["team-node-install", tid, "US-E"]), ["US-D", "2"], "管理员自己这台和 bob 的配置里都有它");
    bob.ok(&["team-sync"]);
    let d = doc(&bob, tid).1;
    assert_eq!(list![&d["install_node"], proxy_names(&d)], list!["US-E", list!["US-A", "US-E"]]);
    assert_eq!(jl(&admin, &["team-node-ls", tid, "--json"])["install_node"].str(), "US-E");
    assert_eq!(code(&admin, &["team-node-rm", tid, "US-E"]), "node_used");
    assert_eq!(lines(&admin, &["team-node-install", tid, "US-E"]), ["US-E", "0"], "没变：不重新发布");
    assert_eq!(lines(&admin, &["team-node-install", tid, "-"]), ["US-E", "2"]);
    bob.ok(&["team-sync"]);
    let d = doc(&bob, tid).1;
    assert_eq!(list![&d["install_node"], proxy_names(&d)], list!["", list!["US-A"]]);
    assert_eq!(lines(&admin, &["team-node-install", tid, "-"]), ["", "0"]);
    assert_eq!(lines(&admin, &["team-node-install", tid, "US-D"]), ["", "2"]);
    // 实测用的临时内核的配置：每个节点一个入站、带上 dialer-proxy 连着的；要测的网站看走这些节点的账号是哪些工具的
    let f = fx.d.join("test.json");
    let plan = lines(&admin, &["team-node-testconfig", tid, path_str(&f), "US-A", "US-B"]);
    assert_eq!(plan[0], "claude.ai chatgpt.com www.cloudflare.com");
    let rows: Vec<Vec<&str>> = plan[1..].iter().map(|x| x.split('\t').collect()).collect();
    let picked: Vec<(&str, &str, &str)> = rows.iter().map(|r| (r[0], r[2], r[3])).collect();
    assert_eq!(picked, [("US-A", "192.0.2.10", "1145"), ("US-B", "192.0.2.10", "1146")]);
    assert_eq!(fsx::mode(&f), 0o600);
    let cfg = fsx::read_json(&f);
    // str(x['port'])：端口是数就写成十进制，本来是字符串就原样
    let text = |v: &Value| v.as_i64().map_or_else(|| v.str().to_string(), |n| n.to_string());
    let listeners: Vec<Value> =
        cfg["listeners"].list().iter().map(|x| list![&x["name"], &x["listen"], text(&x["port"]), &x["proxy"]]).collect();
    assert_eq!(
        listeners,
        [list!["cca-test-1", "127.0.0.1", rows[0][1], "US-A"], list!["cca-test-2", "127.0.0.1", rows[1][1], "US-B"]]
    );
    let proxies: Vec<&str> = cfg["proxies"].list().iter().map(|p| p["name"].str()).collect();
    assert_eq!(list![proxies, &cfg["rules"]], list![list!["US-A", "US-B", "US-C"], list!["MATCH,REJECT"]]);
    let open: Vec<&str> = ["external-controller", "external-controller-unix", "mixed-port", "tun", "dns"]
        .into_iter()
        .filter(|key| cfg.obj().contains_key(key))
        .collect();
    assert_eq!(open, NONE);
    assert_ne!(admin.run(&["team-node-testconfig", tid, path_str(&f), "US-A"]).code, 0, "文件已经有了：不覆盖");
    fs::remove_file(&f).expect("删 test.json");
    assert_eq!(lines(&admin, &["team-node-testconfig", tid, path_str(&f), "US-E", "--tool", "agy"])[0], "www.cloudflare.com");
    fs::remove_file(&f).expect("删 test.json");
    assert_eq!(
        lines(&admin, &["team-node-testconfig", tid, path_str(&f), "US-E"])[0],
        "claude.ai www.cloudflare.com",
        "没有账号走它：按 Claude"
    );
    fs::remove_file(&f).expect("删 test.json");
    assert_eq!(lines(&admin, &["team-node-testconfig", tid, path_str(&f)]).len(), 6, "没写节点：全部");
    assert_eq!(code(&admin, &["team-node-testconfig", tid, path_str(&fx.d.join("x.json")), "NOPE"]), "no_node");
    // 照实测的结果判断：B 和 A 撞了 IP（3）；C 不通、端口连不上（1）；都不通（2）
    let txt = "claude.ai www.cloudflare.com\nA\tclaude.ai\t203.0.113.1\tUS\tSJC\nA\twww.cloudflare.com\t198.51.100.1\tUS\tSJC\n\
               B\tclaude.ai\t203.0.113.1\tUS\tSJC\nB\twww.cloudflare.com\t198.51.100.1\tUS\tSJC\n";
    let r = admin.run_with(&["team-node-verdict"], txt, &[]);
    assert_eq!(r.code, 3);
    let marks: Vec<Vec<&str>> = splitlines(&r.out).into_iter().map(|x| first_cols(x, 2)).collect();
    assert_eq!(marks, [["flag", "A"], ["!", "A"], ["flag", "B"], ["!", "B"]]);
    let with_c = format!("{txt}C\tclaude.ai\t-\tcurl: (7) refused\nC\ttcp\tclosed\n");
    let r = admin.run_with(&["team-node-verdict"], &with_c, &[]);
    assert_eq!(r.code, 1);
    let out = admin.run_with(&["team-node-verdict", "--json"], &with_c, &[]).out;
    let j = json::parse(&out).unwrap_or_else(|e| panic!("team-node-verdict --json 给的不是 JSON：{e}：{out}"));
    let verdicts: Vec<Value> = j["nodes"].list().iter().map(|n| pick(n, &["name", "state", "tcp"])).collect();
    assert_eq!(
        list![&j["kind"], &j["hosts"], verdicts],
        list![
            "team_node_test",
            list!["claude.ai", "www.cloudflare.com"],
            list![list!["A", "flag", Value::Null], list!["B", "flag", Value::Null], list!["C", "down", "closed"]]
        ]
    );
    assert_eq!(
        list![&j["nodes"][0]["exits"]["claude.ai"], &j["nodes"][2]["exits"]["claude.ai"]],
        list![obj! { "ip" => "203.0.113.1", "loc" => "US", "colo" => "SJC" }, obj! { "error" => "curl: (7) refused" }]
    );
    assert_eq!(admin.run_with(&["team-node-verdict"], "claude.ai www.cloudflare.com\nA\tclaude.ai\t-\t超时\n", &[]).code, 2);
    // 还没接上服务器的 Team：只改本机；没有节点了是 null
    let lone = fx.device("lone");
    let lid = lines(&lone, &["team-new", "一个人", "--device", "mini"])[0].clone();
    let lid = lid.as_str();
    let j = jl(&lone, &["team-node-ls", lid, "--json"]);
    assert_eq!(list![&j["group"], &j["nodes"], &j["accounts"]], list![Value::Null, list![], obj! {}]);
    assert_eq!(lines_in(&lone, &["team-node-add", lid], &dumps(&hk)), ["HK-A", "0"]);
    assert_eq!(jl(&lone, &["team-node-ls", lid, "--json"])["group"].str(), "OpenAi");
    let (set, unset) = (lines(&lone, &["team-node-install", lid, "HK-A"]), lines(&lone, &["team-node-install", lid, "-"]));
    assert_eq!((set, unset), (vec!["".to_string(), "0".to_string()], vec!["HK-A".to_string(), "0".to_string()]));
    assert_eq!(lines(&lone, &["team-node-rm", lid, "HK-A"]), ["0"]);
    assert!(fsx::read_json(tdir(&lone, lid).join("admin.json"))["config"]["nodes"].is_null());
}

/// 没有路由器、走内置代理的设备上，可选节点里这台机器哪儿都没有定义、也没有谁要的，对账时自动去掉（nodes_prune，每个说一声，
/// 记下的摘要一起删）：多半是 Team 换了节点、原来的没人用了。有账号用的、收起来的、本机 UDP 走的、有定义的（Team 的配置带的、
/// 从路由器拷来的、自定义的）都留着；配置了路由器、本机客户端不是内置代理、拿不准（读不出来）时不动；只读的快照里只说、不写
fn nodes_prune(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let m = fx.device("m");
    let nodes = |dev: &Device| dev.config()["nodes"].clone();
    let set_nodes = |dev: &Device, v: Value| {
        dev.config_edit(|c| {
            c.insert("nodes", v);
        });
    };
    let gone = |n: &str| format!("• 节点 {n} 在这台机器上没有定义，也没有账号在用：已从可选节点里去掉\n");
    // 还没加入 Team：alice 走的 US-A 这台机器上也没有定义，有账号用，留着；US-B、US-C 没人用
    put(m.cca.join("accounts.json"), &obj! { "alice@example.com" => "US-A" });
    m.config_edit(|c| {
        c.insert("nodes", list!["US-A", "US-B", "US-C"]);
        c.insert("node_ids", obj! { "US-A" => "fp-a", "US-B" => "fp-b", "US-C" => "fp-c" });
    });
    assert_eq!(team_apply(&m), format!("{}{}", gone("US-B"), gone("US-C")));
    let c = m.config();
    assert_eq!(list![&c["nodes"], &c["node_ids"]], list![list!["US-A"], obj! { "US-A" => "fp-a" }], "记下的摘要一起删");
    assert_eq!(team_apply(&m), "", "去掉了就不再说");
    // 只读的快照（_gui state）：notices 里说本来会去掉，config.json 不改
    set_nodes(&m, list!["US-A", "HK-Z"]);
    let before = fsx::read_text(m.cca.join("config.json"));
    let r = m.run_with(&["gui-state"], "", &[("CCA_RO", "1")]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let state = json::parse(&r.out).unwrap_or_else(|e| panic!("gui-state 的输出不是 JSON：{e}"));
    let said: Vec<Value> = state["notices"].list().iter().map(|n| pick(n, &["code", "node"])).collect();
    assert_eq!(said, [list!["nodes_pruned", "HK-Z"]]);
    assert_eq!(fsx::read_text(m.cca.join("config.json")), before, "只读：不写");
    // 不归它管、拿不准的时候不动：配置了路由器（内置代理里没有定义只是还没拷）、本机客户端不是内置代理、关掉了内置代理；
    // 别的工具的账号表、从路由器拷来的节点、自定义节点的文件在却读不出来
    let kept = |dev: &Device, why: &str| {
        assert_eq!((team_apply(dev), nodes(dev)), (String::new(), list!["US-A", "HK-Z"]), "{why}：不动");
    };
    m.config_edit(|c| {
        c.insert("router", obj! { "host" => "192.0.2.10" });
    });
    kept(&m, "配置了路由器");
    let others = [(obj! { "client" => "manual" }, "本机客户端不是内置代理"), (obj! { "core_off" => true }, "关掉了内置代理")];
    for (local, why) in others {
        m.config_edit(|c| {
            c.remove("router");
            c.insert("local", local);
        });
        kept(&m, why);
    }
    m.config_edit(|c| {
        c.remove("local");
    });
    fs::create_dir_all(m.cca.join("core")).expect("建 core/");
    for f in ["codex.json", "core/nodes.json", "core/custom-nodes.json"] {
        let p = m.cca.join(f);
        fsx::write(&p, "{");
        kept(&m, &format!("{f} 读不出来"));
        fs::remove_file(&p).unwrap_or_else(|e| panic!("删 {f}：{e}"));
    }
    // 有定义的、本机 UDP 走的不动：从路由器拷来的（以前配置过路由器）、自定义节点
    put(m.cca.join("core/nodes.json"), &obj! { "proxies" => list![node("HK-Y")], "saved_at" => 1, "nodes" => list!["HK-Y"] });
    put(m.cca.join("core/custom-nodes.json"), &obj! { "proxies" => list![node("MY-1")] });
    set_nodes(&m, list!["US-A", "HK-Y", "MY-1", "HK-W", "HK-Z"]);
    m.config_edit(|c| {
        c.insert("local", obj! { "udp" => "HK-W" });
    });
    assert_eq!(team_apply(&m), gone("HK-Z"));
    assert_eq!(nodes(&m), list!["US-A", "HK-Y", "MY-1", "HK-W"]);
    // 加入 Team：给了 alice（US-A）和 bob（US-B，经 US-C 连出去）；bob 要的 US-B 照常补进可选节点
    m.config_edit(|c| {
        c.insert("nodes", list!["US-A"]);
        c.remove("local");
    });
    let (link, _) = invite(&admin, tid, "m", &["--accounts", "claude:alice@example.com,claude:bob@example.com"]);
    lines_in(&m, &["team-join"], &link);
    let said = team_apply(&m);
    assert_not_in("已从可选节点里去掉", &said);
    assert_eq!(nodes(&m), list!["US-A", "US-B"]);
    // 管理员把 bob 换到 US-E：这台设备的配置不再带 US-B 的定义，也没有账号走它了，去掉（记下的摘要一起删）；US-E 补上
    lines(&admin, &["team-map", tid, "claude", "bob@example.com", "US-E"]);
    assert_eq!(sync_fields(&m)[2], "ok");
    let said = team_apply(&m);
    assert_in(&gone("US-B"), &said);
    assert_eq!(nodes(&m), list!["US-A", "US-E"]);
    assert!(!m.config()["node_ids"].obj().contains_key("US-B"), "{}", dumps(&m.config()));
    // Team 不再给 bob：移出了账号列表（记着走 US-E）。这台设备的配置不再带 US-E，可再给回来时要用：留着
    lines(&admin, &["team-grant", tid, "m", "-claude:bob@example.com"]);
    assert_eq!(sync_fields(&m)[2], "ok");
    let said = team_apply(&m);
    assert_in("已从账号列表中移除", &said);
    assert_not_in("已从可选节点里去掉", &said);
    assert_eq!(nodes(&m), list!["US-A", "US-E"]);
    // Team 的配置一时读不出来：说不准它给这台设备什么，不动；读得出来了照常去掉
    set_nodes(&m, list!["US-A", "US-E", "HK-Z"]);
    let doc_path = tdir(&m, tid).join("doc.json");
    let good = fsx::read_text(&doc_path);
    fsx::write(&doc_path, "{");
    let r = m.run_with(&["team-apply"], "", &[]);
    assert_not_in("已从可选节点里去掉", &r.err);
    assert_eq!(nodes(&m), list!["US-A", "US-E", "HK-Z"]);
    fsx::write(&doc_path, &good);
    assert_eq!(team_apply(&m), gone("HK-Z"));
    assert_eq!(nodes(&m), list!["US-A", "US-E"]);
}

/// 配置了路由器的设备上，可选节点里路由器上已经没有、也没有谁要的，同步路由器时（nodes-follow）自动去掉，合成一句说，记下的摘要一起删：
/// 留着在哪儿都选不了，每次同步路由器还要逐个说一遍「路由器上没有节点」。收起来的账号记着的也去掉：再给回来时 Team 的配置带着那个节点的
/// 定义，照样加得回来。有账号用的、Team 的配置要的、本机 UDP 走的、自定义节点、路由器上有这个名字的策略组都留着；拿不准、去掉就一个
/// 不剩时不动
fn nodes_gone(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let m = fx.device("m");
    // 路由器上有 names 这几个节点（地址照 node：最后一个字母不同的不是同一个）、一个策略组 OpenAi 时的节点列表（bash 的 router_node_list：cca-router.sh nodes 的输出过一遍 nodes-fill）
    let router = |names: &[&str]| {
        let row = |n: &&str| format!("P\t{n}\tsocks5\t192.0.2.10\t{}\t\n", node(n)["port"]);
        m.ok_with(&["nodes-fill"], &format!("{}G\tOpenAi\tselect\n", names.iter().map(row).collect::<String>()), &[])
    };
    // 同步路由器时先跑的那一步：(stdout, stderr)
    let follow = |names: &[&str]| {
        let r = m.run_with(&["nodes-follow"], &router(names), &[]);
        assert_eq!(r.code, 0, "{}", r.err);
        (r.out, r.err)
    };
    let quiet = (String::new(), String::new());
    // 去掉了这几个：一个一行 D（bash 照它让内置代理的端口池跟上），合成一句说
    let gone = |names: &[&str]| {
        (
            names.iter().map(|n| format!("D\t{n}\n")).collect::<String>(),
            format!(
                "• 路由器上已经没有节点 {}，也没有账号在用：已从可选节点里去掉（要再用，在路由器上加回来后运行 cca router setup 选上）\n",
                names.join("、")
            ),
        )
    };
    let nodes = || m.config()["nodes"].clone();
    let set_nodes = |v: Value| {
        m.config_edit(|c| {
            c.insert("nodes", v);
        })
    };
    let alice = |node: &str| put(m.cca.join("accounts.json"), &obj! { "alice@example.com" => node });
    // 还没加入 Team：US-B 只有收起来的 bob 记着，US-C 没人用过；OpenAi 是路由器上的策略组，路由器认得，不说它没有
    alice("US-A");
    m.config_edit(|c| {
        c.insert("router", obj! { "host" => "192.0.2.10" });
        c.insert("nodes", list!["US-A", "US-B", "OpenAi", "US-C"]);
        c.insert("node_ids", obj! { "US-A" => "fp-a", "US-B" => "fp-b", "US-C" => "fp-c" });
        c.insert("parked", obj! { "bob-1" => obj! { "key" => "bob@example.com", "node" => "US-B", "team" => tid } });
    });
    assert_eq!(follow(&["US-A", "HK-Z"]), gone(&["US-B", "US-C"]));
    assert_eq!(
        list![nodes(), key_list(&m.config()["node_ids"])],
        list![list!["US-A", "OpenAi"], list!["US-A"]],
        "记下的摘要一起删"
    );
    assert_eq!(follow(&["US-A", "HK-Z"]), quiet, "去掉了就不再说");
    // 有账号在用的节点也找不到：多半是路由器临时换了一份配置，一个都不去掉（换回来就都在），只问 alice 用的那个（L）
    set_nodes(list!["US-A", "US-B", "US-C"]);
    let (out, err) = follow(&["HK-Z"]);
    assert!(out.starts_with("L\tUS-A\t") && out.lines().count() == 1 && err.is_empty(), "{out}{err}");
    assert_eq!(nodes(), list!["US-A", "US-B", "US-C"]);
    assert_eq!(follow(&["US-A", "US-B", "US-C"]), quiet);
    assert_eq!(nodes(), list!["US-A", "US-B", "US-C"]);
    // 给它选了代替的节点：用着的都找得到了，没人用的这时去掉（这次同步就不再说它们）
    let r = m.run_with(&["nodes-rename", "US-A", "HK-Z"], &router(&["HK-Z"]), &[]);
    assert_eq!((r.code, r.out, r.err), (0, String::new(), gone(&["US-B", "US-C"]).1));
    assert_eq!(list![nodes(), &table(&m)["alice@example.com"]], list![list!["HK-Z"], "HK-Z"]);
    // 去掉就一个不剩：不动（一个可选节点都没有时，Team 的账号加不进来）
    put(m.cca.join("accounts.json"), &obj! {});
    set_nodes(list!["US-B", "US-C"]);
    assert_eq!((follow(&["HK-Z"]), nodes()), (quiet.clone(), list!["US-B", "US-C"]));
    // 本机 UDP 走的、自定义节点不动；别的工具的账号表、这台的账号表读不出来时（说不准谁在用）一个都不动
    alice("US-A");
    fs::create_dir_all(m.cca.join("core")).expect("建 core/");
    put(m.cca.join("core/custom-nodes.json"), &obj! { "proxies" => list![node("MY-1")] });
    m.config_edit(|c| {
        c.insert("nodes", list!["US-A", "US-B", "MY-1", "US-C"]);
        c.insert("local", obj! { "udp" => "US-B" });
    });
    for f in ["codex.json", "accounts.json"] {
        let p = m.cca.join(f);
        let before = p.exists().then(|| fsx::read_text(&p));
        fsx::write(&p, "{");
        assert_eq!((follow(&["US-A"]), nodes()), (quiet.clone(), list!["US-A", "US-B", "MY-1", "US-C"]), "{f} 读不出来");
        match before {
            Some(text) => fsx::write(&p, &text),
            None => fs::remove_file(&p).unwrap_or_else(|e| panic!("删 {f}：{e}")),
        }
    }
    assert_eq!((follow(&["US-A"]), nodes()), (gone(&["US-C"]), list!["US-A", "US-B", "MY-1"]));
    // 加入 Team：给了 alice（US-A）和 bob（US-B，经 US-C 连出去）。Team 的配置带着定义的，路由器上还没有也不算没有（同步时写进去）
    m.config_edit(|c| {
        c.insert("nodes", list!["US-A"]);
        c.remove("local");
        c.remove("parked");
    });
    let (link, _) = invite(&admin, tid, "m", &["--accounts", "claude:alice@example.com,claude:bob@example.com"]);
    lines_in(&m, &["team-join"], &link);
    team_apply(&m);
    assert_eq!((follow(&["US-A"]), nodes()), (quiet.clone(), list!["US-A", "US-B"]));
    let bob = |m: &Device| table(m).obj().keys().find(|k| k.contains("bob@example.com")).map(|k| k.to_string());
    let key = bob(&m).expect("Team 给的 bob 加进来了");
    // Team 不再给 bob：移出了账号列表（记着走 US-B），这台设备的配置也不再带 US-B。路由器上没有它，去掉
    lines(&admin, &["team-grant", tid, "m", "-claude:bob@example.com"]);
    assert_eq!(sync_fields(&m)[2], "ok");
    assert_in("已从账号列表中移除", &team_apply(&m));
    assert_eq!(nodes(), list!["US-A", "US-B"], "（前提）对账时不去掉：要看路由器上有没有");
    // Team 的配置一时读不出来：说不准它要什么，不动
    let doc_path = tdir(&m, tid).join("doc.json");
    let good = fsx::read_text(&doc_path);
    fsx::write(&doc_path, "{");
    assert_eq!((follow(&["US-A"]), nodes()), (quiet.clone(), list!["US-A", "US-B"]));
    fsx::write(&doc_path, &good);
    assert_eq!((follow(&["US-A"]), nodes()), (gone(&["US-B"]), list!["US-A"]));
    // 再给回来：节点和账号都加回来，还是原来的键（同一个账号目录，不用重新登录）
    lines(&admin, &["team-grant", tid, "m", "+claude:bob@example.com"]);
    assert_eq!(sync_fields(&m)[2], "ok");
    team_apply(&m);
    assert_eq!((nodes(), bob(&m)), (list!["US-A", "US-B"], Some(key.clone())));
    assert_eq!(table(&m)[key.as_str()], Value::from("US-B"));
    assert_eq!((follow(&["US-A"]), nodes()), (quiet, list!["US-A", "US-B"]));
}

/// 没有路由器、走内置代理的设备上，可选节点记下的摘要跟着这台机器现在的节点定义（nodes_track，和同步路由器时的 nodes_record
/// 同一套）：管理员改了节点的定义（换了端口），服务器上登录交给 Mac 的摘要（node-fp）马上是新的，对账以后 config.json 里记的
/// 也是新的（只读的快照里不写）；之后 Team 把原来的地址给了另一个节点，内置代理照旧按名字认（出口不变）。配置了路由器的设备上
/// 记的是路由器上的，对账不动。Mac 上 login-page 两边同名、地址不同时，照 Team 的配置说是哪一边不一样
fn nodes_track(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    // 节点的摘要：类型|服务器|端口|TLS 域名，sha256 的前 16 位（夹具里的节点都是 socks5 192.0.2.10，US-A 的端口是 1145）
    let fp = |port: i64| crypto::sha256_hex(format!("socks5|192.0.2.10|{port}|").as_bytes())[..16].to_string();
    let (old, new) = (fp(1145), fp(2145));
    let ids = |dev: &Device| dev.config()["node_ids"].clone();
    let node_fp = |dev: &Device, n: &str| dev.ok(&["node-fp", n]).trim_end().to_string();
    // m 是没有路由器的服务器：加入时照 team_settle 导入配置带的节点（安装节点 US-D、alice 走的 US-A），记下摘要
    let m = fx.device("m");
    lines_in(&m, &["team-join"], &invite(&admin, tid, "m", &["--accounts", "claude:alice@example.com"]).0);
    assert_eq!(lines(&m, &["nodes-import"]), ["US-D", "US-A"]);
    team_apply(&m);
    assert_eq!(list![node_fp(&m, "US-A"), &ids(&m)["US-A"]], list![&old, &old]);
    // 管理员把 US-A 换到 2145 端口（cca team edit：导出、改、照文件换掉），m 同步到新的一版
    let f = fx.d.join("track.json");
    let file = path_str(&f);
    lines(&admin, &["team-config", "export", tid, file]);
    let mut e = fsx::read_json(&f);
    let px: Vec<Value> = e["nodes"]["proxies"]
        .list()
        .iter()
        .map(|p| if p["name"].as_str() == Some("US-A") { with(p, "port", 2145) } else { p.clone() })
        .collect();
    sub(&mut e, &["nodes"]).insert("proxies", Value::List(px));
    put(&f, &e);
    let chk = lines(&admin, &["team-config", "check", tid, file]);
    lines(&admin, &["team-config", "apply", tid, file, "--sha", &chk[4]]);
    assert_eq!(sync_fields(&m)[2], "ok");
    // 还没对账：交给 Mac 的已经是新的（照内置代理现在的节点定义算，不照记下的）；只读的快照不写 config.json
    assert_eq!(node_fp(&m, "US-A"), new, "3.9.4 及以前给的是加节点那时候记下的");
    let before = fsx::read_text(m.cca.join("config.json"));
    let r = m.run_with(&["gui-state"], "", &[("CCA_RO", "1")]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert_eq!(fsx::read_text(m.cca.join("config.json")), before, "只读：不写");
    // 对账以后记下的也是新的
    team_apply(&m);
    assert_eq!(ids(&m), obj! { "US-D" => fp(1148), "US-A" => &new });
    // Team 把 US-A 原来的地址给了新节点 US-F（复制 US-A、端口换回 1145），bob 走它、也给 m：US-F 补进可选节点；
    // 内置代理里 US-A 还是 US-A（记下的要是还是旧的，会按地址把 US-A 认成 US-F：alice 悄悄换了出口）
    assert_eq!(lines(&admin, &["team-node-copy", tid, "US-A", "US-F", "--port", "1145"]), ["US-F", "0"]);
    lines(&admin, &["team-map", tid, "claude", "bob@example.com", "US-F"]);
    lines(&admin, &["team-grant", tid, "m", "+claude:bob@example.com"]);
    assert_eq!(sync_fields(&m)[2], "ok");
    team_apply(&m);
    assert_eq!(ids(&m), obj! { "US-D" => fp(1148), "US-A" => &new, "US-F" => &old });
    assert_eq!(list![m.ok(&["local-node", "US-A"]), m.ok(&["local-node", "US-F"])], list!["US-A\n", "US-F\n"]);
    assert_eq!(list![node_fp(&m, "US-A"), node_fp(&m, "US-F")], list![&new, &old]);
    // 配置了路由器的设备：记的是路由器上的（这里假装路由器上的 US-A 在 9145 端口），对账不改、node-fp 照它
    let r = fx.device("r");
    with_nodes(&r);
    r.config_edit(|c| {
        c.insert("node_ids", obj! { "US-A" => fp(9145) });
    });
    lines_in(&r, &["team-join"], &invite(&admin, tid, "r", &["--accounts", "claude:alice@example.com"]).0);
    team_apply(&r);
    assert_eq!(list![node_fp(&r, "US-A"), &ids(&r)], list![fp(9145), obj! { "US-A" => fp(9145) }]);
    // login-page（Mac 上）：服务器给的摘要和这边的一样才往下走；同名而地址不同的，照 Team 的配置说是哪一边不一样
    let page = |dev: &Device, fid: &str| dev.run(&["login-page-acct", "alice@example.com", "US-A", fid, ""]);
    let differs = "在服务器上和这台 Mac 上都走 US-A，可两边这个节点的地址（服务器、端口或 TLS 域名）不一样，已停止";
    let ran = page(&r, &fp(9145));
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_in("LP_KEY=", &ran.out);
    let ran = page(&r, &new);
    assert_eq!(ran.code, 1);
    assert_in(differs, &ran.err);
    assert_in("服务器上的是 Team 的配置里的那一个，这台 Mac 上的不是：先运行 cca router sync", &ran.err);
    let ran = page(&r, &fp(7145));
    assert_in("两边都不是 Team 的配置里的那一个：先在两边各运行一次 cca team sync", &ran.err);
    let ran = page(&m, &old);
    assert_eq!(ran.code, 1);
    assert_in(differs, &ran.err);
    assert_in("这台 Mac 上的是 Team 的配置里的那一个，服务器上的不是：在服务器上运行 cca update、cca team sync", &ran.err);
    assert_eq!(page(&m, &new).code, 0);
    // 没有路由器的 Mac 上同名的是自己的节点（自定义节点 US-A 盖过了 Team 的）：只说改成同一个节点，不提路由器
    fs::create_dir_all(m.cca.join("core")).expect("建 core/");
    put(m.cca.join("core/custom-nodes.json"), &obj! { "version" => 1, "proxies" => list![with(&node("US-A"), "port", 9145)] });
    let ran = page(&m, &new);
    assert_in(differs, &ran.err);
    assert_in("服务器上的是 Team 的配置里的那一个，这台 Mac 上的不是：先把两边改成同一个节点", &ran.err);
}

/// 管理员由照文档独立实现的那一份扮演：它封的、签的辅助程序解得开、验得过；伪造的、调包的、旧的不要
fn spec_admin(t: &mut Ctx) {
    let fx = fx(t);
    let rk = fx.d.join("root");
    let root = pki::keygen(&rk);
    let tid = spec::team_id(&root);
    let tid = tid.as_str();
    let (srv, url, pin) = fx.server(&root, "srv");
    let host = format!("127.0.0.1:{}", srv.port);
    let secret = crypto::token_hex(16);
    let (token, dev, keys) = spec::invite_parts(&secret).expect("现造的那串随机数");
    let dev = dev.as_str();
    let invited = obj! { "token" => crypto::sha256_hex(token.as_bytes()), "dev" => dev, "ttl" => 600 };
    let (st, j) = spec::post(&rk, srv.port, "team_invite", &invited);
    assert_eq!(st, 200, "{j}");
    let base = obj! {
        "v" => 1, "at" => 1790000000, "name" => "独立实现的组", "salt" => "cd".repeat(16),
        "server" => obj! { "u" => &url, "p" => list![&pin] },
        "accounts" => obj! { "claude" => obj! { "alice@example.com" => "US-A" } }, "aliases" => obj! {}, "install_node" => "",
        "nodes" => Value::Null,
    };
    // 往服务器上存一份给 dev 的配置：第 seq 版，signer 签名，封给 sealed_for（拿它的密钥 k）
    let store = |seq: i64, content: &Value, signer: &Path, sealed_for: &str, k: &spec::Keys| {
        let ct = spec::team_doc_seal(k, tid, sealed_for, seq, content);
        let env = obj! { "seq" => seq, "ct" => &ct, "sig" => spec::team_doc_sign(signer, tid, sealed_for, seq, &ct) };
        let (st, j) = spec::post(&rk, srv.port, "team_put", &obj! { "docs" => obj! { dev => env } });
        assert_eq!(list![st, j.get("stored")], list![200, list![dev]], "{j}");
    };
    store(3, &base, &rk, dev, &keys);
    let bob = fx.device("bob");
    let link = spec::invite_encode(&url, &[&pin], &root, &secret, "链接里的名字", None, None);
    assert_eq!(
        lines_in(&bob, &["team-join", "--name", "bob"], &link),
        ["独立实现的组", host.as_str(), "bob", "1", tid, "ok", "1"],
        "名字照配置里的（管理员改过名）"
    );
    assert_eq!(doc(&bob, tid), (3, base.clone()));
    // team-sync 说的：(状态, 序号, 原因)
    let sync = || -> (String, i64, String) {
        let fields = sync_fields(&bob);
        let [state, seq, why] = &fields[2..] else { panic!("team-sync 该有五栏：{fields:?}") };
        (state.clone(), seq.parse().expect("序号是数"), why.clone())
    };
    let fine = |seq: i64| ("ok".to_string(), seq, String::new());
    assert_eq!(sync(), fine(3));
    // 不是根密钥签的
    let evil = fx.d.join("evil");
    pki::keygen(&evil);
    store(4, &with(&base, "name", "伪造的"), &evil, dev, &keys);
    let (state, seq, why) = sync();
    assert_eq!((state.as_str(), seq), ("error", 3));
    assert_in("签名", &why);
    // 根密钥签了、却是别的设备的那一份（服务器调包）
    let other = spec::invite_parts(&crypto::token_hex(16)).expect("现造的那串随机数");
    store(5, &with(&base, "name", "别人的"), &rk, &other.1, &other.2);
    let (state, seq, _) = sync();
    assert_eq!((state.as_str(), seq), ("error", 3));
    // 内容样子不对（盐不是十六进制）
    store(6, &with(&base, "salt", "xyz"), &rk, dev, &keys);
    let (state, seq, why) = sync();
    assert_eq!((state.as_str(), seq), ("error", 3));
    assert_in("salt", &why);
    assert_eq!(doc(&bob, tid), (3, base.clone()), "不对的都没换上");
    assert_eq!(jl(&bob, &["team-list", "--json"])["teams"][0]["state"].str(), "error");
    // 对的一版：换上；配置里说服务器搬了，跟着换
    let (srv2, url2, pin2) = fx.server(&root, "srv2");
    let moved = with(&with(&base, "at", 1790000100), "server", obj! { "u" => &url2, "p" => list![&pin2] });
    store(7, &moved, &rk, dev, &keys);
    assert_eq!(sync(), fine(7));
    let tj = fsx::read_json(tdir(&bob, tid).join("team.json"));
    assert_eq!(list![&tj["url"], &tj["pins"]], list![&url2, list![&pin2]]);
    // 新的那台上没有这台设备（记录的编号不一样）：等管理员登记回去
    let (state, seq, _) = sync();
    assert_eq!((state.as_str(), seq), ("lost", 7));
    let public = spec::pub_line(&fsx::read_text(tdir(&bob, tid).join("id_ed25519.pub")));
    let enroll = obj! { "devices" => obj! { dev => obj! { "pub" => public, "name" => "bob" } } };
    let (st, j) = spec::post(&rk, srv2.port, "team_enroll", &enroll);
    assert_eq!(st, 200, "{j}");
    assert_eq!(sync(), fine(7));
    // 服务器给的比手里的旧（新的那台上存了一份旧的）
    let ct = spec::team_doc_seal(&keys, tid, dev, 2, &base);
    let env = obj! { "seq" => 2, "ct" => &ct, "sig" => spec::team_doc_sign(&rk, tid, dev, 2, &ct) };
    assert_eq!(spec::post(&rk, srv2.port, "team_put", &obj! { "docs" => obj! { dev => env } }).1["stored"], list![dev]);
    let (state, seq, why) = sync();
    assert_eq!((state.as_str(), seq), ("error", 7));
    assert_in("旧", &why);
    assert_eq!(doc(&bob, tid), (7, moved));
}

/// 服务器的记录没了：管理员照留着的公钥登记回去、重新发布；换一台服务器：设备从原来那台上知道新的地址，自己换过去
fn records_lost_and_move(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, root, mut srv, url, _pin) = fx.new_team();
    let (tid, root, url) = (tid.as_str(), root.as_str(), url.as_str());
    load(&admin, tid);
    let (link, _dev_b) = invite(&admin, tid, "bob-mini", &[]);
    let bob = fx.device("bob");
    assert_eq!(lines_in(&bob, &["team-join", "--name", "bob-mini"], &link)[5..], ["ok", "3"]);
    let (link_p, _dev_p) = invite(&admin, tid, "pending", &[]);
    assert_eq!(states(&admin, tid), obj! { "studio" => "joined", "bob-mini" => "joined", "pending" => "invited" });
    let port = srv.port;
    srv.stop();
    for f in ["state.json", "team-docs.json"] {
        fs::remove_file(fx.d.join("srv").join(f)).unwrap_or_else(|e| panic!("删服务器的 {f}：{e}"));
    }
    let (mut srv, _, _) = fx.server_on(root, port, "srv");
    assert_eq!(sync_fields(&bob)[2], "lost");
    assert_eq!(code_in(&fx.device("late"), &["team-join"], &link_p), "denied", "没用掉的邀请跟着没了");
    assert_eq!(states(&admin, tid), obj! { "studio" => "joined", "bob-mini" => "joined", "pending" => "expired" });
    assert_eq!(lines(&admin, &["team-publish", tid]), ["2", ""], "各台的配置重新发布");
    assert_eq!(sync_fields(&bob)[2..4], ["ok", "2"]);
    assert_eq!(sync_fields(&admin)[2], "ok");
    // 换一台服务器（另一张证书）。还没用掉的邀请写的是原来那台的地址：到原来那台上撤回，这边记成过期了（要重新发）
    let (link_q, _dev_q) = invite(&admin, tid, "pending-2", &[]);
    let (mut srv2, url2, pin2) = fx.server(root, "srv2");
    let host2 = format!("127.0.0.1:{}", srv2.port);
    assert_eq!(lines(&admin, &["team-attach", tid, &url2, &pin2]), [host2.as_str(), "studio", "2", "2", ""]);
    assert_eq!(code_in(&fx.device("late-2"), &["team-join"], &link_q), "denied", "原来那台上撤回了");
    let rows = states(&admin, tid);
    assert_eq!((rows["pending-2"].str(), rows["bob-mini"].str()), ("expired", "joined"));
    assert!(!fsx::read_json(tdir(&admin, tid).join("admin.json")).obj().contains_key("moved_from"));
    assert_eq!(fsx::read_json(tdir(&bob, tid).join("team.json"))["url"].str(), url, "还没同步过：还连着原来那台");
    assert_eq!(sync_fields(&bob)[2..4], ["ok", "3"], "从原来那台上取到指着新地址的配置");
    let tj = fsx::read_json(tdir(&bob, tid).join("team.json"));
    assert_eq!(list![&tj["url"], &tj["pins"]], list![&url2, list![&pin2]]);
    srv.stop();
    assert_eq!(sync_fields(&bob)[2..4], ["ok", "3"], "以后找新的那台：手里的就是它存的那一版");
    assert_eq!(lines(&admin, &["team-map", tid, "claude", "erin@example.com", "US-A"]), ["2"]);
    assert_eq!(sync_fields(&bob)[2..4], ["ok", "4"]);
    // 原来那台连不上时换：说一声（还连着它的设备要重新邀请）
    srv2.stop();
    let (srv3, url3, pin3) = fx.server(root, "srv3");
    let host3 = format!("127.0.0.1:{}", srv3.port);
    let got = lines(&admin, &["team-attach", tid, &url3, &pin3]);
    assert_eq!(got[..4], [host3.as_str(), "studio", "2", "2"]);
    assert_in("连不上", &got[4]);
}

/// 账号表照 Team 的配置改：给了的账号加进来、节点由它定，这台机器本来就有的只改节点；不再给了的收起来（登录留着）、再给回来照原样；
/// 这台机器本来就有的不再给了（被移除了也一样）先留着（节点不再被固定），说一声、等用户定删除还是保留（3.9.6 起）
fn accounts_follow(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let (link, _dev_b) = invite(&admin, tid, "bob-mini", &["--accounts", "claude:alice@example.com,claude:bob@example.com"]);
    // 两个账号都是这台机器本来就有的：bob 起过别名，alice 只有邮箱、走 US-C
    let own = obj! { "mine(bob@example.com)" => "US-D", "alice@example.com" => "US-C" };
    let bob = Device::new(&fx.d.join("bob"), "bob", &own);
    with_nodes(&bob);
    let now_table = || table(&bob);
    let apply = || team_apply(&bob);
    assert_eq!(apply(), "", "还没加入 Team：没有要改的");
    assert_eq!(now_table(), own);
    // 加入：Team 给了 alice（US-A，别名 alice）和 bob（US-B）
    assert_eq!(lines_in(&bob, &["team-join", "--name", "bob-mini"], &link)[5..], ["ok", "2"]);
    let said = apply();
    assert_in("alice（alice@example.com） 的出口按「测试组」的配置固定为 US-A（账号表里写的是 US-C，已改回）", &said);
    assert_in("mine（bob@example.com） 的出口按「测试组」的配置固定为 US-B（账号表里写的是 US-D，已改回）", &said);
    assert_in("已按「测试组」的配置，为 Claude 账号 alice@example.com 设置别名 alice", &said);
    let fixed = obj! { "mine(bob@example.com)" => "US-B", "alice(alice@example.com)" => "US-A" };
    assert_eq!(now_table(), fixed);
    assert_eq!(apply(), "", "再对一遍没有要改的");
    let cfg = || bob.config();
    assert!(!dumps(&cfg()).contains("team_added"), "这两个账号都是这台机器本来就有的：Team 只管节点，不记成它加的");
    // 管理员多给一个 erin：这台机器上没有，加进来（记成 Team 加的）
    assert_eq!(lines(&admin, &["team-map", tid, "claude", "erin@example.com", "US-D"]), ["1"]);
    assert_eq!(lines(&admin, &["team-grant", tid, "bob-mini", "+claude:erin@example.com"]), ["3 个账号"]);
    assert_eq!(sync_fields(&bob)[2], "ok");
    let said = apply();
    assert!(
        said.contains("按「测试组」的配置添加了 Claude 账号 测试组-3（erin@example.com），出口 US-D"),
        "新加的账号编成 测试组-3（Claude 里排第三：Codex 的 carol 另编）：{said}"
    );
    assert_eq!(now_table()["测试组-3(erin@example.com)"].str(), "US-D");
    let erin = ident("erin@example.com");
    assert_eq!(cfg()["team_added"], obj! { &erin => tid });
    // 手里那一份配置一时读不出来（文件坏了）：说不准还给不给，不把 Team 加的账号收起来
    let doc_json = tdir(&bob, tid).join("doc.json");
    let good = fsx::read_text(&doc_json);
    fsx::write(&doc_json, "{");
    assert_not_in("已从账号列表中移除", &apply());
    assert!(now_table().obj().contains_key("测试组-3(erin@example.com)"));
    fsx::write(&doc_json, &good);
    apply();
    assert_eq!(list![&now_table()["测试组-3(erin@example.com)"], &now_table()["alice(alice@example.com)"]], list!["US-D", "US-A"]);
    // 不再给 erin：收起来（登录留着），再给回来照原来的键
    assert_eq!(lines(&admin, &["team-grant", tid, "bob-mini", "-claude:erin@example.com"]), ["2 个账号"]);
    bob.ok(&["team-sync"]);
    assert_in("不再为这台设备分配 Claude 账号 测试组-3（erin@example.com），已从账号列表中移除", &apply());
    assert!(!now_table().obj().contains_key("测试组-3(erin@example.com)"));
    assert_eq!(
        list![&cfg()["parked"], cfg().obj().contains_key("team_added")],
        list![obj! { &erin => obj! { "key" => "测试组-3(erin@example.com)", "node" => "US-D", "team" => tid } }, false]
    );
    assert_eq!(lines(&admin, &["team-grant", tid, "bob-mini", "+claude:erin@example.com"]), ["3 个账号"]);
    bob.ok(&["team-sync"]);
    assert_in("添加了 Claude 账号 测试组-3（erin@example.com）", &apply());
    assert_eq!((now_table().obj().contains_key("测试组-3(erin@example.com)"), cfg().obj().contains_key("parked")), (true, false));
    // 不再给 bob@example.com：它是这台机器自己的账号，先留着（节点不再被固定），说一声、等用户定（记在 team_dropped）
    assert_eq!(lines(&admin, &["team-grant", tid, "bob-mini", "-claude:bob@example.com"]), ["2 个账号"]);
    bob.ok(&["team-sync"]);
    assert_eq!(
        apply(),
        "! 「测试组」不再为这台设备分配 Claude 账号 mine（bob@example.com）。它原本就在这台设备上，暂时留在账号列表中；运行 cca team dropped 可以选择删除或保留\n\
         • 已按 Team 的列表重新排列 Claude 账号（Team 分配的账号排在一起）\n",
        "Team 给的排在一起：erin 挪到 bob 前面"
    );
    assert_eq!(key_list(&now_table()), ["alice(alice@example.com)", "测试组-3(erin@example.com)", "mine(bob@example.com)"]);
    assert_eq!(apply(), "", "说过了：不再说");
    assert_eq!(now_table()["mine(bob@example.com)"].str(), "US-B");
    let mine = ident("bob@example.com");
    assert_eq!(cfg()["team_dropped"], obj! { &mine => obj! { "team" => tid, "name" => "测试组" } });
    let alice_id = ident("alice@example.com");
    assert_eq!(cfg()["team_given"], obj! { &alice_id => obj! { "team" => tid, "name" => "测试组" } });
    // 被管理员移除了：手里那一份不再算数。Team 加的 erin 移出账号列表；这台机器本来就有的 alice 先留着（节点不再被固定），一样说一声
    assert_eq!(lines(&admin, &["team-revoke", "apply", tid, "bob-mini"]), ["bob-mini"]);
    assert_eq!(sync_fields(&bob)[2], "removed");
    let said = apply();
    assert_in("不再为这台设备分配 Claude 账号 测试组-3（erin@example.com），已从账号列表中移除", &said);
    assert_in(
        "! 「测试组」不再为这台设备分配 Claude 账号 alice（alice@example.com）。它原本就在这台设备上，暂时留在账号列表中",
        &said,
    );
    assert_eq!(now_table(), fixed);
    assert_eq!(apply(), "", "再对一遍没有要改的");
    assert!(!cfg().obj().contains_key("team_given"), "都不再给了");
}

/// Team 给的账号：记下的 API key、折合金额、设备统计都经这个 Team 的同步服务器（盐是配置里的那一份、签名用这台设备在 Team 里的密钥），
/// 不去别的服务器；被移除以后不再经它
fn pipelines(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let (link, _dev_b) = invite(&admin, tid, "bob-mini", &["--accounts", "claude:alice@example.com"]);
    let bob = fx.device("bob");
    with_nodes(&bob);
    assert_eq!(lines_in(&bob, &["team-join", "--name", "bob-mini"], &link)[5..], ["ok", "1"]);
    assert_eq!(bob.run(&["team-apply"]).code, 0);
    let key = "alice(alice@example.com)";
    assert_eq!(table(&bob), obj! { key => "US-A" });
    bob.login_as(Some("u-alice-0001"), key);
    let salt = doc(&bob, tid).1["salt"].str().to_string();
    let aid = spec::aid_of(&salt, "claude", "alice@example.com");
    let fp = spec::fp_of(tdir(&bob, tid).join("id_ed25519.pub"));
    // 这台设备向服务器发过的这种请求：{(签名的设备指纹, 涉及的账号摘要…)}
    let asked = |op: &str| -> BTreeSet<(String, Vec<String>)> {
        let involved = |r: &Value| -> Vec<String> {
            let named = ["get", "put", "accounts"].into_iter().filter_map(|k| r.get(k).filter(|v| truthy(v)));
            let all: BTreeSet<String> = named.flat_map(|v| items(v)).map(str::to_string).collect();
            all.into_iter().collect()
        };
        bob.sent(Some(op)).iter().map(|r| (r["key"].str().to_string(), involved(r))).collect()
    };
    // 记下的 API key
    let k1 = format!("sk-ant-api03-{}", "a".repeat(40));
    assert_eq!(bob.keyset_as(&k1, key).trim(), "shared");
    bob.ok(&["key-sync", "force"]);
    let state = fsx::read_json(bob.cca.join("presence").join(format!("team.{tid}.keys.json")));
    assert_eq!(list![state.get("error"), state.get("synced").map_or(0.0, Value::f64) > 0.0], list![Value::Null, true], "{state}");
    assert_eq!(asked("keys"), BTreeSet::from([(fp.clone(), vec![aid.clone()])]));
    let blob = fsx::read_json(fx.d.join("srv").join("keys.json"))["acc"][aid.as_str()]["blob"].clone();
    let share_keys = spec::derive(spec::KEYSHARE, &salt, "claude", "alice@example.com", "u-alice-0001");
    let got = spec::keyshare_open(&share_keys, &aid, &blob).expect("服务器上存的照文档解得开");
    assert_eq!(got["key"].str(), k1, "服务器上存的照文档解得开：盐是 Team 的配置里的那一份");
    assert!(!bob.cca.join("presence").join("keys.json").exists(), "不带前缀的那一份（3.6.0 以前维护者的服务器的）没有");
    // 折合金额
    let hour = (fleet::now() / 3600.0).floor() as i64 * 3600 - 3600;
    fs::create_dir_all(bob.cca.join("cost")).expect("建 cost 目录");
    let local = obj! {
        "v" => 1, "build" => "x", "who" => obj! { "claude:u-alice-0001" => "alice@example.com" },
        "acc" => obj! { "claude:u-alice-0001" => obj! { hour => list![1000000, 1, 1, 1, 0, 0, 0] } },
        "um" => obj! {}, "orphan" => obj! {},
    };
    put(bob.cca.join("cost").join("local.json"), &local);
    let r = bob.cost_sync(true);
    let hubs: Vec<Value> = r["hubs"].list().iter().map(|h| list![&h["kind"], h.get("team"), &h["state"]]).collect();
    assert_eq!(list![&r["state"], hubs], list!["ok", list![list!["team", tid, "ok"]]], "{r}");
    let oaid = spec::orphan_aid(&salt);
    let mut both = vec![aid.clone(), oaid.clone()];
    both.sort_unstable();
    // 问的那一次另有第三方 API 账号的清单（4.0.25 起：没有第三方 API 账号的设备也问，才知道别的设备有哪几个）；传的只有这两份
    let mut with_index = vec![aid.clone(), oaid.clone(), spec::index_aid(&salt)];
    with_index.sort_unstable();
    assert_eq!(
        asked("ledger"),
        BTreeSet::from([(fp.clone(), both), (fp.clone(), with_index)]),
        "这个账号的，和认不出是哪个账号的那一份；问的另有第三方 API 账号的清单"
    );
    let slots = fsx::read_json(fx.d.join("srv").join("cost-slots.json"))["acc"].clone();
    let cost_keys = spec::team_keys(&salt, spec::COST);
    let slot =
        |aid: &str| spec::cost_open(&cost_keys, aid, &fp, &slots[aid][fp.as_str()]["blob"], spec::COST).expect("照文档解得开");
    let hours: Vec<Value> = slot(&aid)["h"].obj().values().cloned().collect();
    assert_eq!(hours, [list![1000000, 1, 1, 1, 0, 0, 0]]);
    assert_eq!(slot(&oaid)["h"], obj! {}, "认不出的那一份：这台设备没有，传空的");
    assert!(bob.cca.join("cost").join(format!("team.{tid}.sync.json")).exists());
    // 设备统计
    let v = jl(&bob, &["presence-view", "--json"]);
    let accounts: Vec<Value> = v["accounts"].list().iter().map(|x| pick(x, &["key", "hub", "team"])).collect();
    let hubs: Vec<Value> = v["hubs"].list().iter().map(|h| pick(h, &["kind", "team"])).collect();
    assert_eq!(
        list![accounts, hubs],
        list![list![list![key, "team", tid]], list![list!["team", tid]]],
        "是哪个 Team 的写在旁边（可能同时在几个 Team 里）"
    );
    assert_eq!(asked("view"), BTreeSet::from([(fp.clone(), vec![aid.clone()])]));
    // 被管理员移除了：不再经它；经它同步时留下的状态文件删掉（里面有解开了的别的设备的折合金额）
    let left = || -> Vec<String> {
        let dirs = ["presence", "cost"].map(|d| bob.cca.join(d));
        let found = dirs.iter().filter(|d| d.exists()).flat_map(|d| names_in(d)).filter(|n| n.starts_with("team."));
        let mut names: Vec<String> = found.collect();
        names.sort_unstable();
        names
    };
    let json_left: Vec<String> = left().into_iter().filter(|n| n.ends_with(".json")).collect();
    assert_eq!(json_left, [format!("team.{tid}.keys.json"), format!("team.{tid}.sync.json")]);
    assert_eq!(lines(&admin, &["team-revoke", "apply", tid, "bob-mini"]), ["bob-mini"]);
    assert_eq!(sync_fields(&bob)[2], "removed");
    assert_eq!(left(), NONE);
    let n = bob.sent(None).len();
    bob.ok(&["key-sync", "force"]);
    assert_eq!(bob.sent(None).len(), n, "没有用得了的服务器：不发请求");
}

/// 上报进程里 Team 的那一路：没有会话开着时一次都不报；开着时拿这台设备在 Team 里的密钥报给它的服务器；进程开着时加入的另一个
/// Team 接着就有一路（各报各的账号）；被管理员移除以后那一路停了，另一路照旧
fn agent(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let (link, _) = invite(&admin, tid, "bob-mini", &["--accounts", "claude:alice@example.com"]);
    let bob = fx.device("bob");
    with_nodes(&bob);
    assert_eq!(lines_in(&bob, &["team-join", "--name", "bob-mini"], &link)[5..], ["ok", "1"]);
    assert_eq!(bob.run(&["team-apply"]).code, 0);
    let alice = "alice(alice@example.com)";
    bob.login_as(Some("u-alice-0001"), alice);
    // 这台设备在某个 Team 里报某个账号时用的：(签名的设备指纹, 账号摘要)
    let who = |team: &str, email: &str| -> (String, String) {
        let salt = doc(&bob, team).1["salt"].str().to_string();
        (spec::fp_of(tdir(&bob, team).join("id_ed25519.pub")), spec::aid_of(&salt, "claude", email))
    };
    let (fp, aid) = who(tid, "alice@example.com");
    let reports = |f: &str| -> Vec<Value> { bob.sent(Some("report")).into_iter().filter(|r| r["key"] == Value::from(f)).collect() };
    // 等到这一路报了：报过的那几次（等到的时候不是空的）
    let reported = |what: &str, f: &str| wait_for(what, WAIT, || Some(reports(f)).filter(|got| !got.is_empty()));
    // 没有会话开着：一次都不报（不必告诉那台服务器这台设备开着），进程自己退出
    // 假 ps 的进程表里只有一个不相干的进程（一行都没有时上报进程当成没问到进程表，一直等）
    fsx::write(bob.home.join("ps.out"), format!("{:5} {:5} {:<8} {:>9} {} {}\n", 1, 0, "??", "0:00.50", T0, "/sbin/launchd"));
    assert_eq!(fleet::agent(t, &bob).wait(Duration::from_secs(30)), 0);
    let nothing: [Value; 0] = [];
    assert_eq!(bob.sent(Some("report")), nothing);
    // 开着一个会话
    fleet::session(&bob, &CliSession { key: alice, ..Default::default() });
    fleet::agent(t, &bob);
    let got = reported("报给 Team 的服务器", &fp);
    let [r] = &got[..] else { panic!("该正好报了一次：{got:?}") };
    assert_eq!(list![&r["code"], items(&r["units"])], list![200, list![&aid]]);
    // 进程开着时加入第二个 Team（另一台服务器），它给的是 bob@example.com
    let admin2 = fx.device("admin2");
    let (tid2, root2, _) = three(lines(&admin2, &["team-new", "第二组", "--device", "imac"]));
    let tid2 = tid2.as_str();
    let (_srv2, url2, pin2) = fx.server(&root2, "srv2");
    lines(&admin2, &["team-attach", tid2, &url2, &pin2]);
    load(&admin2, tid2);
    let (link2, _) = invite(&admin2, tid2, "bob-mini", &["--accounts", "claude:bob@example.com"]);
    assert_eq!(lines_in(&bob, &["team-join", "--name", "bob-mini"], &link2)[5..], ["ok", "1"]);
    assert_eq!(bob.run(&["team-apply"]).code, 0);
    bob.login_as(Some("u-bob-0001"), "bob@example.com");
    fleet::session(&bob, &CliSession { key: "bob@example.com", pid: SESSION_PID - 1, ..Default::default() });
    let (fp2, aid2) = who(tid2, "bob@example.com");
    let got2 = reported("新加入的那个 Team 也有了一路", &fp2);
    let [r2] = &got2[..] else { panic!("该正好报了一次：{got2:?}") };
    assert_eq!(list![&r2["code"], items(&r2["units"])], list![200, list![&aid2]]);
    assert!(reports(&fp).iter().all(|x| items(&x["units"]) == [aid.as_str()]), "各报各的账号");
    // 被第一个 Team 的管理员移除：同步配置时知道了，那一路停了（alice 又开一个会话也不报）；第二个 Team 那一路照旧
    assert_eq!(lines(&admin, &["team-revoke", "apply", tid, "bob-mini"]), ["bob-mini"]);
    assert_eq!(sync_fields(&bob)[2], "removed");
    fleet::more_rounds(&[&bob], 2);
    let n = reports(&fp).len();
    fleet::session(&bob, &CliSession { key: alice, pid: SESSION_PID - 2, ..Default::default() });
    fleet::session(&bob, &CliSession { key: "bob@example.com", pid: SESSION_PID - 3, ..Default::default() });
    wait_for("第二个 Team 那一路报了新开的会话", WAIT, || reports(&fp2).len() >= 2);
    fleet::more_rounds(&[&bob], 2);
    assert_eq!(reports(&fp).len(), n, "被移除的那一路不再报");
    let codes: Vec<Value> = reports(&fp2).iter().map(|x| x["code"].clone()).collect();
    assert_eq!(codes, vec![Value::from(200); codes.len()]);
}

/// 没有指纹的服务器（托管平台上的、反向代理后面的）：照系统的证书机构验证书（不带 -k、--pinnedpubkey）；验不过时接不上、
/// 加入不了，什么都不留
fn ca_mode(t: &mut Ctx) {
    let fx = fx(t);
    let mut admin = fx.device("admin");
    let (tid, root, _) = three(lines(&admin, &["team-new", "托管组", "--device", "studio"]));
    let tid = tid.as_str();
    let d = fx.d.join("ca");
    fs::create_dir(&d).expect("建 ca 目录");
    pki::make_ca_cert(&d);
    let srv = Server::start(&d, &root);
    let url = format!("https://127.0.0.1:{}", srv.port);
    let host = format!("127.0.0.1:{}", srv.port);
    let ca = path_str(&d.join("ca.pem")).to_string();
    assert_eq!(code(&admin, &["team-attach", tid, &url]), "cert", "系统的证书机构不认这个证书");
    let argv = fsx::read_text(admin.home.join("curl.argv"));
    assert!(!argv.contains("--pinnedpubkey") && !argv.contains(" -k "), "{argv}");
    assert_eq!(fsx::read_json(tdir(&admin, tid).join("team.json"))["url"].str(), "", "没接上：本机照旧");
    admin.env.insert("CURL_CA_BUNDLE".to_string(), ca.clone());
    assert_eq!(lines(&admin, &["team-attach", tid, &url])[0], host);
    assert_eq!(fsx::read_json(tdir(&admin, tid).join("team.json"))["pins"], list![]);
    assert_eq!(
        lines(&admin, &["team-leave", "plan", tid]),
        [format!("{tid}\t托管组\tadmin\t{host}")],
        "照证书机构验的（托管平台、自己配的反向代理）不是安装脚本装的：删除 Team 时不猜去哪卸载"
    );
    let (link, _) = invite(&admin, tid, "bob-mini", &[]);
    let mut bob = fx.device("bob");
    assert_eq!(code_in(&bob, &["team-join", "--name", "bob-mini"], &link), "cert");
    let teams = bob.cca.join("teams");
    let dirs: Vec<String> =
        if teams.exists() { names_in(&teams).into_iter().filter(|n| teams.join(n).is_dir()).collect() } else { Vec::new() };
    assert_eq!(dirs, NONE, "什么都不留");
    bob.env.insert("CURL_CA_BUNDLE".to_string(), ca);
    assert_eq!(lines_in(&bob, &["team-join", "--name", "bob-mini"], &link)[5], "ok");
    let argv = fsx::read_text(bob.home.join("curl.argv"));
    assert!(!argv.contains("--pinnedpubkey") && !argv.contains(" -k "), "{argv}");
}

/// 删除 Team（管理员的 team-leave）时去哪卸载它的同步服务器：cca team deploy 记下的照它（装好了没接上、再手动接上的也是），从接着的
/// 一台换到别的地址就不算了，照部署的默认猜；中间空着的项照样占一栏（bash 按 \037 分）。apply --server-gone（刚卸掉了）不再告诉
/// 服务器。team-undeploy 只收 SSH 的几项和 --dir
fn delete_plan(t: &mut Ctx) {
    let fx = fx(t);
    let admin = fx.device("admin");
    let (tid, root, _) = three(lines(&admin, &["team-new", "机房组", "--device", "studio"]));
    let (tid, root) = (tid.as_str(), root.as_str());
    let plan = || lines(&admin, &["team-leave", "plan", tid]);
    assert_eq!(plan(), [format!("{tid}\t机房组\tadmin\t")], "没接上、没部署过：没有要卸的");
    let admin_json = tdir(&admin, tid).join("admin.json");
    let mut a = fsx::read_json(&admin_json);
    // cca team deploy 装好了、没接上
    sub(&mut a, &[]).insert("deploy", obj! { "target" => "ops@vps", "ssh_port" => "", "dir" => "/srv/team" });
    put(&admin_json, &a);
    assert_eq!(plan(), [format!("{tid}\t机房组\tadmin\t\tops@vps\t\t/srv/team\t1")]);
    let key = fx.d.join("vps_key");
    fsx::write(&key, "私钥\n");
    // 部署时写了 -i（记下的是绝对路径）
    sub(&mut a, &["deploy"]).insert("identity", path_str(&key));
    put(&admin_json, &a);
    assert_eq!(
        plan(),
        [format!("{tid}\t机房组\tadmin\t\tops@vps\t\t/srv/team\t1\t{}", path_str(&key))],
        "部署时写了私钥：最后一栏是它（App 里删除时照它登录）"
    );
    fs::remove_file(&key).expect("删 vps_key");
    assert_eq!(plan(), [format!("{tid}\t机房组\tadmin\t\tops@vps\t\t/srv/team\t1")], "私钥文件不在了：不给（照 ssh 的配置登录）");
    let (srv, url, pin) = fx.server(root, "srv");
    lines(&admin, &["team-attach", tid, &url, &pin]);
    assert_eq!(
        plan(),
        [format!("{tid}\t机房组\tadmin\t127.0.0.1:{}\tops@vps\t\t/srv/team\t1", srv.port)],
        "再手动接上：照旧是记下的那台"
    );
    let (mut srv2, url2, pin2) = fx.server(root, "srv2");
    lines(&admin, &["team-attach", tid, &url2, &pin2]);
    assert_eq!(
        plan(),
        [format!("{tid}\t机房组\tadmin\t127.0.0.1:{}\troot@127.0.0.1\t22\t/opt/cca-team-{}\t0", srv2.port, &tid[..8])],
        "换到别的地址：记下的那台不算了，照部署的默认猜"
    );
    assert!(!fsx::read_json(&admin_json).obj().contains_key("deploy"));
    assert_eq!(code(&admin, &["team-undeploy", tid]), "usage", "要写服务器");
    for bad in [&["--port", "18445"][..], &["--no-web"], &["--dir", "/etc/cca"], &["--ssh-port", "0"]] {
        let mut argv = vec!["team-undeploy", tid, "root@192.0.2.10"];
        argv.extend_from_slice(bad);
        assert_eq!(code(&admin, &argv), "usage", "{bad:?}");
    }
    assert_eq!(code(&fx.device("bob"), &["team-undeploy", tid, "root@192.0.2.10"]), "no_team");
    srv2.stop();
    let host2 = format!("127.0.0.1:{}", srv2.port);
    assert_eq!(
        lines(&admin, &["team-leave", "apply", tid, "--server-gone"]),
        ["机房组", host2.as_str(), ""],
        "服务器刚卸掉了：不再去告诉它（连不上也不说）"
    );
    assert!(!tdir(&admin, tid).exists());
}

/// 给一把指定的公钥的邀请（cca team invite --key：设备拿已经有的密钥加入，这里由照文档独立实现的那一份扮演）：拿这把密钥加入的
/// 照常；邀请被别的密钥用了，管理员对账时认出来、名单里说，发布时不再给它账号（加入时取走的那一份收不回来），授权照旧
fn invite_for_a_key(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let keyfile = |n: usize| fx.d.join(format!("key-{n}"));
    let pubs: Vec<String> = (1..=3).map(|n| pki::keygen(keyfile(n))).collect();
    assert_eq!(code(&admin, &["team-invite", tid, "m1", "--key", "不是公钥"]), "usage");
    let (link1, d1) = invite(&admin, tid, "m1", &["--key", &pubs[0]]);
    let (link2, d2) = invite(&admin, tid, "m2", &["--key", &pubs[1]]);
    // 照文档拿 key-n 那把密钥加入：(设备编号, 它那份配置的两把密钥)
    let join = |link: &str, n: usize, name: &str| -> (String, spec::Keys) {
        let k = spec::invite_decode(link).expect("邀请链接读得出来")["k"].str().to_string();
        let (token, dev, keys) = spec::invite_parts(&k).expect("链接里的 k 是那串随机数的样子");
        let public = &pubs[n - 1];
        let asking = obj! { "pub" => public, "name" => name, "token" => token, "proof" => spec::team_pub_proof(&k, public) };
        let (st, j) = spec::post(keyfile(n), srv.port, "team_join", &asking);
        assert_eq!(st, 200, "{j}");
        (dev, keys)
    };
    // key-n 那台设备现在取得到的配置里给了几个账号
    let accounts = |n: usize, (dev, keys): &(String, spec::Keys)| -> usize {
        let (st, j) = spec::post(keyfile(n), srv.port, "team_get", &obj! {});
        assert_eq!(st, 200, "{j}");
        let env = &j["doc"];
        let opened = spec::team_doc_open(keys, tid, dev, env["seq"].i64(), &env["ct"]).expect("自己那份配置的密钥解得开");
        opened["accounts"].obj().values().map(|of_tool| items(of_tool).len()).sum()
    };
    // m2 的邀请被别的机器（key-3）用了
    let (m1, m2) = (join(&link1, 1, "m1"), join(&link2, 3, "m2"));
    assert_eq!((&m1.0, &m2.0), (&d1, &d2));
    assert_eq!((accounts(1, &m1), accounts(3, &m2)), (3, 3), "加入时取得到给这个邀请的那一份（全部账号）");
    let rows = keyed(&devices(&admin, tid)["devices"], "label");
    let seen: Vec<Value> = ["m1", "m2"].into_iter().map(|x| pick(&rows[x], &["state", "grants"])).collect();
    assert_eq!(seen, [list!["joined", "all"], list!["joined", "all"]], "授权没动（服务器一时说错、后来对上了就照旧）");
    assert!(rows["m1"]["problem"].is_null(), "拿指定的那把密钥加入的：没问题");
    assert!(truthy(&rows["m2"]["problem"]), "名单里说：拿这个邀请加入的不是指定的那把密钥");
    lines(&admin, &["team-publish", tid]);
    assert_eq!((accounts(1, &m1), accounts(3, &m2)), (3, 0), "发布以后不再给它账号；拿对了密钥的照旧");
}

/// 把这台设备上自己的官方账号加进 Team：别的 Team 给的（这台设备只是成员）、第三方 API 账号不算；节点、别名照这台设备上的
fn import_mine(t: &mut Ctx) {
    let fx = fx(t);
    let own = obj! {
        "me(me@example.com)" => "US-C", "alice(alice@example.com)" => "US-A", "plain@example.com" => "US-D",
        "api(k@example.com)" => obj! { "node" => "US-B", "base_url" => "https://api.example.com" },
    };
    let admin = Device::new(&fx.d.join("admin"), "admin", &own);
    // 别人当管理员的 Team：给这台设备 alice
    let other = fx.device("other");
    let (tid2, root2, _) = three(lines(&other, &["team-new", "别人的组", "--device", "desk"]));
    let tid2 = tid2.as_str();
    let (_srv2, url2, pin2) = fx.server(&root2, "srv2");
    lines(&other, &["team-attach", tid2, &url2, &pin2]);
    lines(&other, &["team-map", tid2, "claude", "alice@example.com", "US-A"]);
    assert_eq!(lines_in(&admin, &["team-join", "--name", "studio"], &invite(&other, tid2, "studio", &[]).0)[5], "ok");
    let (tid, root, _) = three(lines(&admin, &["team-new", "我的设备", "--device", "studio"]));
    let tid = tid.as_str();
    assert_eq!(lines(&admin, &["team-import", tid, "--mine"]), ["2", "0", "0"]);
    let a = fsx::read_json(tdir(&admin, tid).join("admin.json"));
    assert_eq!(
        list![&a["config"]["accounts"]["claude"], &a["config"]["aliases"]],
        list![
            obj! { "me@example.com" => "US-C", "plain@example.com" => "US-D" },
            obj! { "me@example.com" => "me", "plain@example.com" => "我的设备-2" }
        ],
        "这台设备上起过的别名带进去，没起过的照位置编（plain 排第 2：我的设备-2）"
    );
    // 接上服务器以后发布：管理员自己这台拿到的就是这两个账号
    let (_srv, url, pin) = fx.server(&root, "srv");
    lines(&admin, &["team-attach", tid, &url, &pin]);
    assert_eq!(sorted_items(&doc(&admin, tid).1["accounts"]["claude"]), ["me@example.com", "plain@example.com"]);
    assert_eq!(code(&admin, &["team-import", tid, "--mine", "x"]), "usage");
}

/// 导出、导入、修改 Team 的配置（team-config：cca team export / import / edit 用）：导出的文件只给自己读写、各工具都列出来、每个账号带着
/// 别名（照位置编的「测试组-N」不写）；check 说会改什么（不改），apply 照文件整份换掉、发布（拿着这些账号的设备同步到新的一版）；check 之后文件又改过了不换；写错了的
/// 不导；--edit 那一份在 Team 的目录里，--base 提醒这中间在别处改过；testconfig 拼的内核配置带着全部的节点定义
fn config_file(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    load(&admin, tid);
    let member = fx.device("member");
    let (link, _) = invite(&admin, tid, "member", &["--accounts", "claude:alice@example.com,claude:bob@example.com"]);
    assert_eq!(lines_in(&member, &["team-join", "--name", "member"], &link)[5], "ok");
    let seq0 = doc(&member, tid).0;
    // 导出
    let out = fx.d.join("conf.json");
    let file = path_str(&out);
    assert_eq!(lines(&admin, &["team-config", "export", tid, file])[..5], [file, tid, "测试组", "3", "5"]);
    assert_eq!(fsx::mode(&out), 0o600, "有节点的密钥：只给自己读写");
    let e = fsx::read_json(&out);
    assert_eq!(
        list![&e["kind"], &e["version"], &e["team"], &e["alias_lock"], &e["install_node"]],
        list!["cca-team-config", 1, "测试组", false, "US-D"]
    );
    assert_eq!(key_list(&e["accounts"]), ["claude", "codex", "agy"], "各工具都列出来（没有账号的是空的）");
    assert_eq!(
        e["accounts"]["claude"],
        obj! {
            "alice@example.com" => obj! { "node" => "US-A", "alias" => "alice" },
            "bob@example.com" => obj! { "node" => "US-B" },
        },
        "照位置编的别名不写（bob 排第 2：测试组-2）"
    );
    assert_eq!(e["nodes"], config()["nodes"]);
    assert_eq!(code(&admin, &["team-config", "export", tid, file]), "file", "文件已经有了：不覆盖");
    lines(&admin, &["team-config", "export", tid, file, "--force"]);
    assert_eq!(code(&member, &["team-config", "export", tid, path_str(&fx.d.join("m.json"))]), "not_admin");
    assert_eq!(code(&admin, &["team-config", "nope"]), "usage");
    // 原样导入：没有要改的
    let same = lines(&admin, &["team-config", "check", tid, file]);
    assert_eq!((same[2].as_str(), same[3].as_str(), same[5].as_str(), same.len()), ("0", "0", "0", CHECK_HEAD));
    assert_eq!(same[6..8], ["-", "-"], "信任的转发中转没变宽（没设）：不用另外问");
    // 改：去掉 alice（bob 挪成第 1 个：测试组-1）、bob 换到 US-E、Codex 的 carol 改名、加 dave（只写节点：编成 测试组-2）、锁定别名
    let mut e2 = e.clone();
    sub(&mut e2, &["accounts", "claude"]).remove("alice@example.com");
    sub(&mut e2, &["accounts", "claude", "bob@example.com"]).insert("node", "US-E");
    sub(&mut e2, &["accounts", "codex", "carol@example.com"]).insert("alias", "小李");
    sub(&mut e2, &["accounts", "claude"]).insert("dave@example.com", "US-A");
    sub(&mut e2, &[]).insert("alias_lock", true);
    let f2 = fx.d.join("conf2.json");
    put(&f2, &e2);
    let chk = lines(&admin, &["team-config", "check", tid, path_str(&f2)]);
    assert_eq!(chk[..4], [tid, "测试组", "6", "1"]);
    assert_eq!((chk[4].len(), chk[5].as_str()), (64, "0"), "文件的 SHA-256、没有新的节点定义");
    assert_eq!(chk[6..8], ["-", "-"], "信任的转发中转没变宽：不用另外问");
    assert_eq!(
        chk[CHECK_HEAD..],
        [
            "加 1 个账号：Claude dave@example.com（US-A）",
            "去掉 1 个账号：Claude alice@example.com（各台设备上移出账号列表，登录信息保留）",
            "换节点：Claude bob@example.com：US-B → US-E",
            "改别名：Claude bob@example.com：测试组-2 → 测试组-1、ChatGPT carol@example.com：测试组-1 → 小李",
            "锁定别名（各台设备上照 Team 给的别名用，自己改不了）",
        ]
    );
    assert_eq!(fsx::read_json(tdir(&admin, tid).join("admin.json"))["config"]["accounts"], config()["accounts"], "check 不改");
    assert_eq!(code(&admin, &["team-config", "apply", tid, path_str(&f2), "--sha", "0"]), "file", "问过同意的不是这一份：不换");
    assert_eq!(
        lines(&admin, &["team-config", "apply", tid, path_str(&f2), "--sha", &chk[4]]),
        ["2"],
        "两台的配置都变了（别名锁定了）"
    );
    let a = fsx::read_json(tdir(&admin, tid).join("admin.json"));
    assert_eq!(
        list![&a["config"]["accounts"], &a["config"]["tool_aliases"], &a["config"]["alias_lock"], &a["config"]["install_node"]],
        list![
            obj! { "claude" => obj! { "bob@example.com" => "US-E", "dave@example.com" => "US-A" }, "codex" => obj! { "carol@example.com" => "US-A" } },
            obj! { "claude" => obj! { "bob@example.com" => "测试组-1", "dave@example.com" => "测试组-2" }, "codex" => obj! { "carol@example.com" => "小李" } },
            true,
            "US-D"
        ]
    );
    // 再导出：照位置编的别名不写（bob、dave 是 Claude 的第 1、2 个：测试组-1、测试组-2），起过的写
    let f3 = fx.d.join("conf3.json");
    lines(&admin, &["team-config", "export", tid, path_str(&f3)]);
    let e3 = fsx::read_json(&f3);
    assert_eq!(
        list![&e3["accounts"]["claude"], &e3["accounts"]["codex"]],
        list![
            obj! { "bob@example.com" => obj! { "node" => "US-E" }, "dave@example.com" => obj! { "node" => "US-A" } },
            obj! { "carol@example.com" => obj! { "node" => "US-A", "alias" => "小李" } }
        ]
    );
    member.ok(&["team-sync"]);
    let (seq1, d1) = doc(&member, tid);
    assert!(seq1 > seq0, "拿着这些账号的设备同步到新的一版：{seq0} → {seq1}");
    assert_eq!(list![&d1["accounts"], &d1["alias_lock"]], list![obj! { "claude" => obj! { "bob@example.com" => "US-E" } }, true]);
    // 写错了的不导：说是哪一处
    let bad = fx.d.join("bad.json");
    for (v, why) in [
        (with(&e, "accounts", obj! { "claude" => obj! { "nope" => "US-A" } }), "Claude 的 nope：不是邮箱"),
        // 版本号比哪一版 cca 认的都新（不写成「现在的加一」：配置的版本加了一这条不用跟着改；刚好加一的在 config.rs 的单元测试里）
        (with(&e, "version", 99), "这份配置是新版本的 cca 导出的（version 99）：先更新 cca（cca update）"),
        (
            with(&e, "verify_inboxes", obj! { "inbox@example.com" => "abcdefghijklmnop" }),
            "version 1 里不写 verify_inboxes：version 写 8",
        ),
        (with(&e, "install_node", "US-Z"), "install_node「US-Z」不是 nodes 里定义的节点"),
        (with(&e, "extra", 1), "不认得「extra」"),
        (obj! { "version" => 1, "claude" => obj! { "alice@example.com" => "US-A" } }, "不是 cca team export 导出的 Team 配置"),
    ] {
        put(&bad, &v);
        let r = admin.run_with(&["team-config", "check", tid, path_str(&bad)], "", &[]);
        assert_eq!((r.code, r.out.split('\t').next()), (1, Some("file")), "{}", r.out);
        assert_in(why, &r.out);
    }
    // --edit：Team 的目录里那一份（只给自己读写）；这中间在别处改过的提醒一句
    let ed = lines(&admin, &["team-config", "export", tid, "--edit"]);
    assert!(ed[0].ends_with(&format!("/teams/{tid}/edit.json")), "{ed:?}");
    assert_eq!(fsx::mode(&ed[0]), 0o600);
    assert_eq!(lines(&admin, &["team-config", "check", tid, &ed[0], "--base", &ed[5]])[2], "0", "没有在别处改过：不提醒");
    lines(&admin, &["team-map", tid, "claude", "erin@example.com", "US-A"]);
    let chk = lines(&admin, &["team-config", "check", tid, &ed[0], "--base", &ed[5]]);
    assert_eq!(
        chk[CHECK_HEAD..],
        [
            "去掉 1 个账号：Claude erin@example.com（各台设备上移出账号列表，登录信息保留）",
            "! 打开以后「测试组」的配置在别处改过（App 里、别的命令）：照这份换掉的话，那些改动就没了",
        ]
    );
    // testconfig：全部的节点定义（经 dialer-proxy 连着的一起：一起校验）
    let tc = jl(&admin, &["team-config", "testconfig", path_str(&f2)]);
    assert_eq!(
        list![&tc["proxies"], &tc["proxy-groups"][0]["proxies"]],
        list![&config()["nodes"]["proxies"], list!["US-A", "US-B", "US-C", "US-D", "US-E"]]
    );
}

/// 新建 Team 时放进这台设备上的账号（team-candidates 列出来、team-new --accounts 选）：自己加的，和这台设备当管理员的 Team 里的
/// （那个 Team 带着节点的定义的，连同经 dialer-proxy 连着的一起带过来）；这台设备只是成员的 Team 给的、第三方 API 账号不能放。
/// 节点、别名照这台设备上的（默认样子的另编：以前的 team-N、Team 编的「名字-N」）；写错了什么都不建
fn new_with_accounts(t: &mut Ctx) {
    let fx = fx(t);
    // 「测试组」：这台设备是它的管理员
    let (admin, tid, _root, _srv, _url, _pin) = fx.new_team();
    let tid = tid.as_str();
    // alice → US-A、bob → US-B（经 US-C 连出去）、Codex 的 carol → US-A，节点的定义都在里面
    load(&admin, tid);
    // 别人当管理员的 Team：这台设备只是成员，它给的 frank 不能转手
    let other = fx.device("other");
    let (tid2, root2, _) = three(lines(&other, &["team-new", "别人的组", "--device", "desk"]));
    let tid2 = tid2.as_str();
    let (_srv2, url2, pin2) = fx.server(&root2, "srv2");
    lines(&other, &["team-attach", tid2, &url2, &pin2]);
    lines(&other, &["team-map", tid2, "claude", "frank@example.com", "US-E"]);
    assert_eq!(lines_in(&admin, &["team-join", "--name", "studio-2"], &invite(&other, tid2, "studio-2", &[]).0)[5], "ok");
    // 配置写好以后这台设备自己的那一份也同步下来：alice、bob、carol 是「测试组」给的
    admin.ok(&["team-sync"]);
    let claude_table = obj! {
        "me(me@example.com)" => "US-C", "team-7(old@example.com)" => "US-D", "alice(alice@example.com)" => "US-A",
        "测试组-1(bob@example.com)" => "US-B", "frank@example.com" => "US-E",
        "api(k@example.com)" => obj! { "node" => "US-B", "base_url" => "https://api.example.com" },
    };
    put(admin.cca.join("accounts.json"), &claude_table);
    put(admin.cca.join("codex.json"), &obj! { "carol@example.com" => "US-A", "cx(cx@example.com)" => "US-B" });
    assert_eq!(
        lines(&admin, &["team-candidates"]),
        [
            "claude\tClaude\tme@example.com\tme\t-\tUS-C",
            "claude\tClaude\told@example.com\tteam-7\t-\tUS-D",
            "claude\tClaude\talice@example.com\talice\t测试组\tUS-A",
            "claude\tClaude\tbob@example.com\t测试组-1\t测试组\tUS-B",
            "codex\tChatGPT\tcarol@example.com\t-\t测试组\tUS-A",
            "codex\tChatGPT\tcx@example.com\tcx\t-\tUS-B",
        ]
    );
    for (chosen, want) in [
        ("claude:frank@example.com", "accounts"),
        ("claude:k@example.com", "accounts"),
        ("claude:me@example.com,claude:nobody@example.com", "accounts"),
        ("me@example.com", "usage"),
    ] {
        assert_eq!(code(&admin, &["team-new", "新组", "--device", "studio", "--accounts", chosen]), want, "{chosen}");
    }
    assert_eq!(lines(&admin, &["team-list"]).len(), 2, "写错了什么都不建");
    // 照账号表里的先后放（不照 --accounts 写的先后）；别名带进去，默认样子的照位置另编（old 排第 2、bob 排第 3）
    let chosen = "codex:carol@example.com,claude:bob@example.com,claude:me@example.com,claude:old@example.com";
    let (tid3, root3, n) = three(lines(&admin, &["team-new", "新组", "--device", "studio", "--accounts", chosen]));
    let tid3 = tid3.as_str();
    let cfg = fsx::read_json(tdir(&admin, tid3).join("admin.json"))["config"].clone();
    assert_eq!(
        list![n, &cfg["accounts"], &cfg["tool_aliases"]],
        list![
            "4",
            obj! {
                "claude" => obj! { "me@example.com" => "US-C", "old@example.com" => "US-D", "bob@example.com" => "US-B" },
                "codex" => obj! { "carol@example.com" => "US-A" },
            },
            obj! {
                "claude" => obj! { "me@example.com" => "me", "old@example.com" => "新组-2", "bob@example.com" => "新组-3" },
                "codex" => obj! { "carol@example.com" => "新组-1" },
            }
        ]
    );
    assert_eq!(
        list![&cfg["nodes"]["group"], proxy_names(&cfg)],
        list!["OpenAi", list!["US-B", "US-C", "US-A"]],
        "「测试组」带着的定义带过来（US-B 经 US-C 连出去）；自己加的账号的节点各台设备自己有，不带"
    );
    // 接上服务器、发布：这台设备拿到的配置里就是这几个账号和要用的节点
    let (_srv3, url3, pin3) = fx.server(&root3, "srv3");
    lines(&admin, &["team-attach", tid3, &url3, &pin3]);
    let d = doc(&admin, tid3).1;
    let mut carried = proxy_names(&d);
    carried.sort_unstable();
    assert_eq!(
        list![sorted_items(&d["accounts"]["claude"]), carried],
        list![list!["bob@example.com", "me@example.com", "old@example.com"], list!["US-A", "US-B", "US-C"]]
    );
    // all 是列出来的全部
    assert_eq!(lines(&admin, &["team-new", "全都放", "--device", "studio", "--accounts", "all"])[2], "6");
}

/// 服务器说的没有签名，管理员只拿它当线索：换了的公钥不照它的；它那边的配置丢了、旧了就重新发布；它乱说序号不信
fn server_lies(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, root, mut srv, _url, _pin) = fx.new_team();
    let (tid, root) = (tid.as_str(), root.as_str());
    load(&admin, tid);
    let (link, dev_b) = invite(&admin, tid, "bob-mini", &[]);
    let dev_b = dev_b.as_str();
    let bob = fx.device("bob");
    assert_eq!(lines_in(&bob, &["team-join", "--name", "bob-mini"], &link)[5], "ok");
    assert_eq!(lines(&admin, &["team-publish", tid]), ["0", ""]);
    let admin_json = tdir(&admin, tid).join("admin.json");
    let aj = || fsx::read_json(&admin_json);
    let real = aj()["devices"][dev_b]["pub"].clone();
    // 服务器把 bob 的公钥换成别人的（停下来改它的状态文件），把给它的配置删了
    let port = srv.port;
    srv.stop();
    let evil = pki::keygen(fx.d.join("evil"));
    let state_file = fx.d.join("srv").join("state.json");
    let mut state = fsx::read_json(&state_file);
    let fp = {
        let found = state["machines"].obj().iter().find(|(_, m)| m["dev"] == Value::from(dev_b));
        found.expect("服务器的名单里有 bob 那一台").0.to_string()
    };
    let record = sub(&mut state, &["machines"]).remove(&fp).expect("刚找到的那一条");
    sub(&mut state, &["machines"]).insert(spec::fp_of(fx.d.join("evil.pub")), with(&record, "key", evil));
    put(&state_file, &state);
    let docs_file = fx.d.join("srv").join("team-docs.json");
    let mut docs = fsx::read_json(&docs_file);
    sub(&mut docs, &["docs"]).remove(dev_b).expect("服务器上存着给 bob 的配置");
    put(&docs_file, &docs);
    let (mut srv, _, _) = fx.server_on(root, port, "srv");
    let listing = devices(&admin, tid);
    assert_in("公钥", find(&listing["devices"], "label", "bob-mini")["problem"].str());
    assert_eq!(aj()["devices"][dev_b]["pub"], real, "记下的公钥不照服务器的改");
    assert_eq!(lines(&admin, &["team-publish", tid]), ["1", ""], "服务器上 bob 的那一份没了：重新发布");
    let seq = aj()["devices"][dev_b]["seq"].i64();
    // 服务器乱说它存着的序号（假 curl 照 reply/team_put 回话）：比记着的小、大得离谱的都不信，记着的序号不动
    let team_put = admin.home.join("reply").join("team_put");
    fs::create_dir(admin.home.join("reply")).expect("建 reply 目录");
    // 让假 curl 这样回 team_put：哪台都没存上，stale、unknown 是给的这两项
    let answer = |stale: Value, unknown: Value| {
        let body = obj! { "v" => 1, "ok" => true, "stored" => list![], "stale" => stale, "unknown" => unknown };
        fsx::write(&team_put, format!("200\n{}", dumps(&body)));
    };
    // （每次换一种授权：内容和上次发布成的那一版不一样才会去存）
    let grants =
        ["none", "+claude:alice@example.com", "+claude:bob@example.com", "-claude:alice@example.com", "+codex:carol@example.com"];
    let lies = [Value::from(0), Value::from(seq - 1), Value::from((1i64 << 53) - 1), Value::from(i64::MAX), Value::from("x")];
    for (lie, grant) in lies.iter().zip(grants) {
        answer(obj! { dev_b => lie }, list![]);
        let r = admin.run(&["team-grant", tid, "bob-mini", grant]);
        assert_eq!((r.code, r.out.split('\t').next().unwrap_or_default()), (1, "publish"), "{lie}：{}", r.out);
        assert_in("对不上", &r.out);
        let recorded = aj()["devices"][dev_b].clone();
        assert_eq!(list![&recorded["seq"], &recorded["state"]], list![seq, "joined"], "{lie}");
    }
    // 回话里哪一种都没说这台设备的：不当成它不在了
    answer(obj! {}, list![]);
    let r = admin.run(&["team-publish", tid]);
    assert_eq!((r.code, aj()["devices"][dev_b]["state"].str()), (1, "joined"), "{}", r.out);
    assert_in("没说", &r.out);
    // 说得过去的（比记着的大一些：管理员的状态是从备份恢复的）：接着它的往上加，再存一次
    answer(obj! { dev_b => seq + 5 }, list![]);
    let r = admin.run(&["team-publish", tid]);
    assert_eq!(r.code, 1, "{}", r.out);
    assert_eq!(aj()["devices"][dev_b]["seq"], Value::from(seq + 5), "第二次它还说不够大：不再追，停在它说的那个数");
    fs::remove_file(&team_put).expect("删 reply/team_put");
    assert_eq!(lines(&admin, &["team-publish", tid]), ["1", ""]);
    assert_eq!(aj()["devices"][dev_b]["seq"], Value::from(seq + 6));
    // 发布时服务器说不认得（对过名单以后它才走的）：加入过的不再记，邀请了还没加入的记成 expired
    let (_link_c, dev_c) = invite(&admin, tid, "carol", &[]);
    let dev_c = dev_c.as_str();
    let mut a = aj();
    for dev in [dev_b, dev_c] {
        // 都重新发布一次
        sub(&mut a, &["devices", dev]).remove("sha");
    }
    put(&admin_json, &a);
    answer(obj! {}, list![dev_b, dev_c]);
    let r = admin.run(&["team-publish", tid]);
    let after = aj();
    assert_eq!(
        (r.code, after["devices"].obj().contains_key(dev_b), after["devices"][dev_c]["state"].str()),
        (1, false, "expired"),
        "{}",
        r.out
    );
    assert_in("服务器不认得", &r.out);
    fs::remove_file(&team_put).expect("删 reply/team_put");
    // 服务器的名单里没有管理员自己这台（gen 没变；正常不会这样）：不当它退出了，这边照旧记着
    let me = fsx::read_json(tdir(&admin, tid).join("team.json"))["dev"].str().to_string();
    let port = srv.port;
    srv.stop();
    let mut state = fsx::read_json(&state_file);
    let others = state["machines"].obj().iter().filter(|(_, m)| m["dev"] != Value::from(me.as_str()));
    let others: Vec<(String, Value)> = others.map(|(f, m)| (f.to_string(), m.clone())).collect();
    sub(&mut state, &[]).insert("machines", Obj::from_pairs(others));
    put(&state_file, &state);
    let (_srv, _, _) = fx.server_on(root, port, "srv");
    let rows = keyed(&devices(&admin, tid)["devices"], "dev");
    assert!(aj()["devices"].obj().contains_key(&me) && truthy(&rows[me.as_str()]["me"]), "{rows}");
}

/// 几位管理员（3.6.15 起）：建 Team 的设备授予、收回管理员身份；别的管理员邀请、授权、发布（拿它自己的密钥签，配置里带着 by），
/// 管理员的设置经服务器共用（密文，服务器看不到主密钥）；成员照根密钥签的管理员名单验它签的配置；收回以后服务器不认它、管理员的密钥换了，
/// 服务器拿旧的名单配被收回的管理员签的配置，见过新名单的设备不认
fn co_admins(t: &mut Ctx) {
    let fx = fx(t);
    let (admin, tid, root, srv, _url, _pin) = fx.new_team();
    let (tid, root) = (tid.as_str(), root.as_str());
    let rk = tdir(&admin, tid).join("root_ed25519");
    assert_eq!(load(&admin, tid), ["1"]);
    let (link_b, dev_b) = invite(&admin, tid, "bob-mini", &[]);
    let bob = fx.device("bob");
    lines_in(&bob, &["team-join"], &link_b);
    let (link_c, dev_c) = invite(&admin, tid, "carol-pc", &["--accounts", "claude:alice@example.com"]);
    let carol = fx.device("carol");
    lines_in(&carol, &["team-join"], &link_c);
    devices(&admin, tid); // 对一遍：记下两台的公钥（认证码核对过的）
    let (tb, tc) = (tdir(&bob, tid), tdir(&carol, tid));
    let bob_key = tb.join("id_ed25519");
    let bob_pub = pub_of(&bob_key);

    // 成员不是管理员；建 Team 的设备自己、不是管理员的不能收回
    assert_eq!(code(&bob, &["team-devices", tid]), "not_admin");
    assert_eq!(code(&bob, &["team-admin", "ls", tid]), "not_admin");
    assert_eq!(code(&admin, &["team-admin", "add", tid, "studio"]), "self");
    assert_eq!(code(&admin, &["team-admin", "remove", tid, "bob-mini"]), "not_admin_dev");
    assert_eq!(lines(&admin, &["team-admin", "plan", "add", tid, "bob-mini"]), [format!("{tid}\t{dev_b}\tbob-mini")]);
    let (st, _) = spec::post(&bob_key, srv.port, "team_members", &obj! {});
    assert_eq!(st, 403, "授予以前服务器不认 bob 的管理员请求");

    // 授予：名单（根密钥签的）和共用的设置（密文）放到服务器上，各台的配置带上名单的纪元重新发布
    assert_eq!(lines(&admin, &["team-admin", "add", tid, "bob-mini"]), ["3"]);
    assert_eq!(code(&admin, &["team-admin", "add", tid, "bob-mini"]), "already");
    let a = fsx::read_json(tdir(&admin, tid).join("admin.json"));
    let (master, akey) = (a["master"].str().to_string(), a["akey"].str().to_string());
    let state = fsx::read_json(fx.d.join("srv").join("state.json"));
    let listed = &state["team"]["admins"];
    assert!(spec::team_admins_verify(root, listed["list"].str(), listed["sig"].str()), "名单是根密钥签的");
    assert_eq!(listed["list"].str(), spec::team_admins_text(tid, 1, &[(&bob_pub, "bob-mini")]), "照文档的样子");
    let astate = &state["team"]["astate"];
    let shared = spec::astate_open(&spec::astate_keys(&akey), tid, astate["rev"].i64(), &astate["ct"]).expect("照文档解得开");
    assert_eq!(
        list![&shared["master"], shared.get("akey").is_some(), shared.get("deploy").is_some()],
        list![&master, false, false]
    );
    let on_server = all_text(&fx.d.join("srv"));
    assert!(!on_server.contains(&master) && !on_server.contains(&akey), "服务器上没有主密钥、管理员的密钥的明文");
    assert_eq!(doc(&carol, tid).1.get("admin"), None, "只有给管理员的那一份带着管理员的密钥");

    // bob 同步配置：拿到管理员的密钥，是别的管理员了
    assert_eq!(sync_fields(&bob)[2], "ok");
    assert_eq!(doc(&bob, tid).1["admin"]["key"].str(), akey);
    assert_eq!(fsx::mode(tb.join("admin_key")), 0o600);
    let row = &jl(&bob, &["team-list", "--json"])["teams"][0];
    assert_eq!(pick(row, &["role", "coadmin"]), list!["member", true]);
    assert_eq!(split_lines(&bob.ok(&["team-list"]))[0].split('\t').nth(2), Some("coadmin"));
    let (st, _) = spec::post(&bob_key, srv.port, "team_members", &obj! {});
    assert_eq!(st, 200, "服务器照名单认 bob 的管理员请求");
    let (st, j) =
        spec::post(&bob_key, srv.port, "team_admins", &obj! { "list" => listed["list"].str(), "sig" => listed["sig"].str() });
    assert_eq!((st, j["error"].str()), (403, "denied"), "换名单只认根密钥");
    let same = obj! { "list" => listed["list"].str(), "sig" => listed["sig"].str() };
    let (st, j) = spec::post(&rk, srv.port, "team_admins", &same);
    assert_eq!((st, j["error"].str(), j["epoch"].i64()), (409, "stale", 1), "纪元不比存着的大：不换");
    let next = spec::team_admins_text(tid, 2, &[(&bob_pub, "bob-mini")]);
    let by_bob = obj! { "list" => next.as_str(), "sig" => spec::team_admins_sign(&bob_key, &next) };
    let (st, _) = spec::post(&rk, srv.port, "team_admins", &by_bob);
    assert_eq!(st, 400, "名单不是根密钥签的：不收");
    let rev = astate["rev"].i64();
    let (st, j) = spec::post(&rk, srv.port, "team_astate_put", &obj! { "base" => rev - 1, "ct" => &astate["ct"] });
    assert_eq!((st, j["error"].str(), j["rev"].i64()), (409, "stale", rev), "照着改的不是存着的那一版：不存");

    // bob 当管理员：看名单、授权、发布（它签的）；只有建 Team 的设备能做的不行
    let ls = lines(&bob, &["team-admin", "ls", tid]);
    assert_eq!(ls.len(), 2);
    assert!(ls[0].ends_with("\tstudio\towner") && ls[1] == format!("{dev_b}\tbob-mini\tadmin"), "{ls:?}");
    let roles = mapped(&keyed(&devices(&bob, tid)["devices"], "label"), |r| r["role"].clone());
    assert_eq!(roles, obj! { "studio" => "owner", "bob-mini" => "admin", "carol-pc" => "member" });
    assert_eq!(code(&bob, &["team-admin", "add", tid, "carol-pc"]), "owner");
    assert_eq!(code(&bob, &["team-revoke", "apply", tid, "studio"]), "owner");
    assert_eq!(code(&admin, &["team-revoke", "apply", tid, "bob-mini"]), "admin_dev", "管理员的设备先收回身份才能移除");
    assert_eq!(code(&bob, &["team-undeploy", tid, "root@192.0.2.10"]), "owner");
    lines(&bob, &["team-grant", tid, "carol-pc", "all"]);
    let docs = fsx::read_json(fx.d.join("srv").join("team-docs.json"));
    assert_eq!(docs["docs"][dev_c.as_str()]["by"].str(), spec::pub_line(&bob_pub), "bob 签的配置带着它的公钥");
    assert!(docs["docs"][dev_c.as_str()].get("by").is_some());
    assert_eq!(sync_fields(&carol)[2], "ok", "carol 照名单验过 bob 签的配置");
    assert_eq!(sorted_items(&doc(&carol, tid).1["accounts"]["claude"]), ["alice@example.com", "bob@example.com"]);
    assert_eq!(fsx::read_json(tc.join("admins.json"))["epoch"].i64(), 1, "记下了验过的名单");
    // 建 Team 的设备看得到 bob 改的（共用的设置）
    let grants = mapped(&keyed(&devices(&admin, tid)["devices"], "label"), |r| r["grants"].clone());
    assert_eq!(grants["carol-pc"].str(), "all");

    // 不在名单里的密钥签的、带着 by 的配置：不认
    let port = srv.port;
    let evil = fx.d.join("evil");
    let evil_pub = pki::keygen(&evil);
    let (_, _, keys_c) = spec::invite_parts(fsx::read_text(tc.join("secret")).trim()).expect("carol 的那串随机数");
    let forged = |signer: &Path, by: &str, seq: i64, name: &str| {
        let content = with(&doc(&carol, tid).1, "name", name);
        let ct = spec::team_doc_seal(&keys_c, tid, &dev_c, seq, &content);
        let env = obj! { "seq" => seq, "ct" => &ct, "sig" => spec::team_doc_sign(signer, tid, &dev_c, seq, &ct), "by" => by };
        let (st, j) = spec::post(&rk, port, "team_put", &obj! { "docs" => obj! { dev_c.as_str() => env } });
        assert_eq!(st, 200, "{j}");
    };
    let seq_c = doc(&carol, tid).0;
    forged(&evil, &evil_pub, seq_c + 1, "伪造的");
    let f = sync_fields(&carol);
    assert_eq!(f[2], "error");
    assert_in("管理员", &f[4]);

    // 收回：名单换成第 2 版，管理员的密钥换一把，各台重新发布；bob 同步以后不是管理员了，服务器也不认它
    let old_list = listed.clone();
    assert_eq!(lines(&admin, &["team-admin", "remove", tid, "bob-mini"]).len(), 1);
    let a2 = fsx::read_json(tdir(&admin, tid).join("admin.json"));
    assert_ne!(a2["akey"].str(), akey, "换了一把管理员的密钥");
    assert_eq!(a2["admins_epoch"].i64(), 2);
    assert_eq!(code(&bob, &["team-devices", tid]), "not_admin");
    assert!(!tb.join("admin_key").exists() && !tb.join("admin.json").exists(), "管理员的密钥、取回来的设置删掉了");
    assert_eq!(jl(&bob, &["team-list", "--json"])["teams"][0]["coadmin"], Value::Bool(false));
    let (st, _) = spec::post(&bob_key, srv.port, "team_members", &obj! {});
    assert_eq!(st, 403, "收回以后服务器不认 bob 的管理员请求");
    let state = fsx::read_json(fx.d.join("srv").join("state.json"));
    let shared = &state["team"]["astate"];
    assert!(
        spec::astate_open(&spec::astate_keys(&akey), tid, shared["rev"].i64(), &shared["ct"]).is_none(),
        "旧的密钥解不开新存的设置"
    );
    assert_eq!(sync_fields(&carol)[2], "ok");
    assert_eq!(fsx::read_json(tc.join("admins.json"))["floor"].i64(), 2, "根密钥签的配置说名单到第 2 版了");

    // 服务器作恶：换回旧的名单，配一份 bob 签的配置。carol 见过第 2 版：不认
    drop(srv);
    let mut s = fsx::read_json(fx.d.join("srv").join("state.json"));
    sub(&mut s, &["team"]).insert("admins", old_list);
    put(fx.d.join("srv").join("state.json"), &s);
    let (srv, _, _) = fx.server_on(root, port, "srv");
    let seq_c = doc(&carol, tid).0;
    forged(&bob_key, &bob_pub, seq_c + 1, "被收回的管理员签的");
    let f = sync_fields(&carol);
    assert_eq!((f[2].as_str(), f[3].parse::<i64>().unwrap_or(0)), ("error", seq_c), "{f:?}");
    assert_ne!(doc(&carol, tid).1["name"].str(), "被收回的管理员签的");
    drop(srv);
}

/// 公钥文件（私钥旁边的 .pub）的前两段
fn pub_of(key: &Path) -> String {
    let mut p = key.as_os_str().to_os_string();
    p.push(".pub");
    spec::pub_line(&fsx::read_text(PathBuf::from(p)))
}
