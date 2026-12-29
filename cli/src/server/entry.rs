//! 入口（`cca-core team-entry`）：Team 的服务器前面只转连接的机器。
//!
//! 有的设备连不上 Team 的服务器，却连得上另一台机器，而那台机器连得上 Team 的服务器。在那台机器上装一个入口：设备连它，它把
//! 连接原样转到 Team 的服务器的数据端口上。Team 的状态还是只有服务器那一份（设备、配置、密文、配对），入口手里什么都没有——
//! 发给接口的请求在入口上还是 TLS 的密文（证书、私钥只在服务器上，设备钉的还是服务器的那把公钥），远程会话本来就是两头之间端到端
//! 加密的。入口后面还可以再接入口（最多 `MAX_ENTRY_HOPS` 层）。
//!
//! 入口每转一条连接，先对服务器说一行（可见的 ASCII，以换行结尾），然后才是设备发来的字节：
//!
//! ```text
//! CCA-ENTRY/1 <pipe|ping> <入口的编号> <设备的地址> <时间> <随机数> <签名>
//! ```
//!
//! - 入口的编号：入口的公钥（Ed25519，32 个字节）的 SHA-256 的前 16 个十六进制字符。公钥是管理员用根密钥登记到服务器上的
//!   （`team_entries`）；私钥在入口那台机器上生成、不离开它
//! - 设备的地址：入口看到的、连它的那一头的 IP。服务器照这个地址算同一个 IP 的连接数、限流（不然经一个入口来的设备全算在入口
//!   那一个地址上）。入口是管理员自己装的、登记过的机器：它报的地址服务器照着信
//! - 时间（秒）和服务器的差在 `TS_WINDOW` 以内；随机数是 16 个十六进制字符，同一个入口的同一个随机数只认一次
//! - 签名：Ed25519 对 `"cca-entry-v1 " Team的编号 " " 种类 " " 入口的编号 " " 设备的地址 " " 时间 " " 随机数` 签的，
//!   base64（`-`、`_` 的那一种，不带 `=`）
//!
//! 种类是 pipe 时服务器不回这一行：后面的字节是 TLS 的握手（发给接口的请求：交给处理请求的那一头）或者数据端口的开场白
//! （`CCA-RELAY/1 …`）。种类是 ping 时服务器回 `CCA-ENTRY/1 OK`、断开（入口自己隔一会儿问一次：管理员看得到各个入口最近
//! 一次连上来是什么时候；装的时候拿它试连不连得上）。不对的回 `CCA-ENTRY/1 ERR 原因`、断开：bad（样子不对）、unknown（没登记过的
//! 入口）、denied（签名不对）、clock（时间差太多）、replay（随机数用过了）、hops（入口接了太多层）、busy（这个地址的连接太多，或者经入口来的连接太密：
//! 服务器记着的随机数满了，见 `Spent`）、
//! noapi（这台服务器不自己做 TLS：发给接口的请求转不了）。
//!
//! 这个文件：那一行怎么写、怎么验，入口的密钥，`team-entry` 的参数。转连接的循环在 `pipe.rs`。

pub mod pipe;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod tests;

use super::{cli, disk, sshsig, wire, TS_WINDOW};
use crate::py::fail::os_error_text;
use crate::py::obj::repr_str;
use crate::py::{base64, hash, text, time, Fail, R};
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// 入口说的那一行、服务器回的那一行开头的字
pub const LEAD: &str = "CCA-ENTRY/1 ";
/// 签的那一段开头的标签
const LABEL: &str = "cca-entry-v1";
/// 出错时说的那两行里的名字
const PROG: &str = "cca-core team-entry";

/// 一条连接是来干什么的
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 转一条设备的连接：这一行后面就是设备发来的字节
    Pipe,
    /// 入口自己问一声：服务器回一行、断开
    Ping,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Pipe => "pipe",
            Kind::Ping => "ping",
        }
    }
}

/// 公钥的编号：32 个字节的 SHA-256 的前 16 个十六进制字符
pub fn key_id(public: &[u8]) -> String {
    hash::sha256_hex(public).chars().take(16).collect()
}

/// 公钥的写法（32 个字节的 base64：43 个字符加一个 `=`）→ 那 32 个字节；样子不对是 None
pub fn key_bytes(b64: &str) -> Option<[u8; 32]> {
    if !wire::tag_re().matches(b64) {
        return None;
    }
    base64::b64decode(b64, true).ok()?.try_into().ok()
}

/// 签的那一段
fn signed(team: &str, kind: &str, eid: &str, ip: &str, ts: &str, nonce: &str) -> Vec<u8> {
    format!("{LABEL} {team} {kind} {eid} {ip} {ts} {nonce}").into_bytes()
}

/// 入口说的那一行里的各项（样子对了的；签名还没验）
#[derive(Clone, Debug, PartialEq)]
pub struct Hello {
    pub kind: Kind,
    pub eid: String,
    /// 设备的地址，照入口写的原样（签的是它）
    pub ip: String,
    pub ts: i64,
    /// 时间，照入口写的原样（签的是它）
    ts_text: String,
    pub nonce: String,
    sig: Vec<u8>,
}

/// 读那一行（不带结尾的换行）；样子不对是 None
pub fn parse(line: &str) -> Option<Hello> {
    let m = wire::entry_line().match_(line)?;
    let kind = if m.g(1) == "ping" { Kind::Ping } else { Kind::Pipe };
    let sig = base64::urlsafe_b64decode(&format!("{}==", m.g(6))).ok().filter(|sig| sig.len() == 64)?;
    Some(Hello {
        kind,
        eid: m.g(2).to_string(),
        ip: m.g(3).to_string(),
        ts: m.g(4).parse().ok()?,
        ts_text: m.g(4).to_string(),
        nonce: m.g(5).to_string(),
        sig,
    })
}

impl Hello {
    /// 是不是这把公钥（登记过的那 32 个字节）给这个 Team 签的
    pub fn signed_by(&self, team: &str, public: &[u8; 32]) -> bool {
        let data = signed(team, self.kind.name(), &self.eid, &self.ip, &self.ts_text, &self.nonce);
        key_id(public) == self.eid && UnparsedPublicKey::new(&ED25519, public).verify(&data, &self.sig).is_ok()
    }
}

/// 记一个随机数的结果
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fresh {
    /// 头一次见：记下了
    New,
    /// 用过了
    Used,
    /// 记着的太多了：这一行不认
    Full,
}

/// 入口说的那一行里用过的随机数（服务器的数据端口记着：同一个入口的同一个随机数只认一次）。
///
/// 照那一行里的时间分格子，一格 `TS_WINDOW` 秒。一行只在它的时间前后 `TS_WINDOW` 秒里认，所以比现在早两格以上的再也认不了：
/// 整格扔掉，不用一个个看过没过期（记 5～10 分钟）。经入口来的连接谁都发得起、不限快慢，一条连接一个随机数：记一个不能把
/// 全部扫一遍，一共也只记 `max` 个，满了的不认，等旧的那一格扔掉——占的内存、花的时间都有上限，挤掉的只是经入口来的连接，
/// 直接连服务器的不受影响
pub struct Spent {
    /// (第几格：时间 / TS_WINDOW, 那一格里的 (入口的编号, 随机数)，都照十六进制读成数)
    slots: Vec<(i64, HashSet<(u64, u64)>)>,
    /// 各格一共几个
    count: usize,
    max: usize,
}

impl Spent {
    pub fn new(max: usize) -> Spent {
        Spent { slots: Vec::new(), count: 0, max }
    }

    /// 记下一行的随机数。eid、nonce 是那一行里的原样（16 个十六进制字符），ts 是那一行里的时间——已经看过它和 wall（服务器
    /// 的时间）差在 `TS_WINDOW` 以内
    pub fn add(&mut self, eid: &str, nonce: &str, ts: i64, wall: f64) -> Fresh {
        // 样子不对的 parse 不会给出来：真有的话当用过的，不认
        let (Ok(eid), Ok(nonce)) = (u64::from_str_radix(eid, 16), u64::from_str_radix(nonce, 16)) else { return Fresh::Used };
        let now = (wall as i64).div_euclid(TS_WINDOW);
        // 还认得了的只有现在这一格和前后各一格（时钟往回拨过的话，留在后面的那些也扔掉）
        let live = |at: i64| (now.saturating_sub(1)..=now.saturating_add(1)).contains(&at);
        if self.slots.iter().any(|(at, _)| !live(*at)) {
            self.slots.retain(|(at, _)| live(*at));
            self.count = self.slots.iter().map(|(_, set)| set.len()).sum();
        }
        let (at, key) = (ts.div_euclid(TS_WINDOW), (eid, nonce));
        if self.slots.iter().any(|(slot, set)| *slot == at && set.contains(&key)) {
            return Fresh::Used;
        }
        if self.count >= self.max {
            return Fresh::Full;
        }
        match self.slots.iter_mut().find(|(slot, _)| *slot == at) {
            Some((_, set)) => {
                set.insert(key);
            }
            None => self.slots.push((at, HashSet::from([key]))),
        }
        self.count = self.count.saturating_add(1);
        Fresh::New
    }

    /// 记着几个（测试看旧的那一格扔没扔掉）
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.count
    }
}

/// 入口的密钥（在入口那台机器上）
pub struct Key {
    pair: Ed25519KeyPair,
    /// 公钥的编号
    pub id: String,
}

impl Key {
    /// 读密钥文件（PKCS#8）；没有就生成一把、存下来（600）。文件在却读不了、不是密钥：Err（不替换它：登记过的公钥就对不上了）
    pub fn load_or_create(path: &Path) -> io::Result<Key> {
        let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
        let doc = match std::fs::read(path) {
            Ok(doc) => doc,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let doc = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
                    .map_err(|_| io::Error::other("取不到系统的随机数"))?;
                if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
                    std::fs::create_dir_all(dir)?;
                }
                let mut tmp = path.as_os_str().to_os_string();
                tmp.push(format!(".{}.tmp", std::process::id()));
                disk::replace(Path::new(&tmp), path, doc.as_ref()).map_err(|(_, e)| e)?;
                doc.as_ref().to_vec()
            }
            Err(e) => return Err(e),
        };
        Key::from_pkcs8(&doc).ok_or_else(|| bad("不是入口的密钥"))
    }

    pub fn from_pkcs8(doc: &[u8]) -> Option<Key> {
        let pair = Ed25519KeyPair::from_pkcs8(doc).ok()?;
        let id = key_id(pair.public_key().as_ref());
        Some(Key { pair, id })
    }

    /// 测试用的一把密钥（种子是 32 个 seed）
    #[cfg(test)]
    pub fn from_seed(seed: u8) -> Key {
        #[allow(clippy::unwrap_used)]
        let pair = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
        let id = key_id(pair.public_key().as_ref());
        Key { pair, id }
    }

    /// 公钥：32 个字节的 base64（登记到服务器上的就是它）
    pub fn public(&self) -> String {
        base64::b64encode(self.pair.public_key().as_ref())
    }

    /// 对服务器说的那一行（带结尾的换行）。ip 是设备的地址；now 是现在的时间。Err：取不到随机数
    pub fn hello(&self, team: &str, kind: Kind, ip: &str, now: f64) -> R<Vec<u8>> {
        let mut nonce = [0u8; 8];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut nonce)
            .map_err(|_| Fail::Os(io::Error::other("取不到系统的随机数")))?;
        Ok(self.hello_with(team, kind, ip, now, &hash::to_hex(&nonce)))
    }

    /// nonce 是给定的（测试里要一模一样的两行）
    pub fn hello_with(&self, team: &str, kind: Kind, ip: &str, now: f64, nonce: &str) -> Vec<u8> {
        let ts = format!("{}", now as i64);
        let sig = self.pair.sign(&signed(team, kind.name(), &self.id, ip, &ts, nonce));
        let sig = base64::urlsafe_b64encode(sig.as_ref());
        format!("{LEAD}{} {} {ip} {ts} {nonce} {}\n", kind.name(), self.id, sig.trim_end_matches('=')).into_bytes()
    }
}

// ---------------------------------------------------------------- 问一声（ping）

/// 问一声的结果
#[derive(Clone, Debug, PartialEq)]
pub enum Pinged {
    /// 服务器认这个入口
    Ok,
    /// 服务器回了为什么不行（unknown、denied、clock……）
    Refused(String),
    /// 对面是 Team 的服务器的数据端口，但它不认入口的那一行（级别不到 5 的服务器：server/mod.rs 的 LEVEL）
    Old,
    /// 连不上、没回话（后面是原因）
    Unreachable(String),
}

impl Pinged {
    /// `--check` 写到 stdout 的那一行
    pub fn word(&self) -> String {
        match self {
            Pinged::Ok => "ok".to_string(),
            Pinged::Refused(why) => why.clone(),
            Pinged::Old => "old".to_string(),
            Pinged::Unreachable(why) => format!("unreachable {why}"),
        }
    }

    /// 写进日志的那一句
    fn said(&self, to: &str, key: &Key) -> String {
        match self {
            Pinged::Ok => format!("cca-entry: 连上了 Team 的服务器 {to}，它认这个入口"),
            Pinged::Refused(why) if why == "unknown" => format!(
                "cca-entry: Team 的服务器 {to} 还不认这个入口（公钥 {}）：在管理员的电脑上登记它（cca team entry <Team> attach …）",
                key.public()
            ),
            Pinged::Refused(why) if why == "clock" => {
                format!("cca-entry: Team 的服务器 {to} 说时间差太多：看看这台机器的时间对不对")
            }
            Pinged::Refused(why) => format!("cca-entry: Team 的服务器 {to} 不让这个入口转连接（{why}）"),
            Pinged::Old => format!("cca-entry: {to} 是 Team 的服务器，但它太旧、不认入口：先更新它（cca team deploy）"),
            Pinged::Unreachable(why) => format!("cca-entry: 连不上 Team 的服务器 {to}（{why}）"),
        }
    }
}

/// 连上 to（主机, 端口）：名字查出来的地址一个个试，各等 wait
pub fn dial(to: &(String, u16), wait: Duration) -> io::Result<TcpStream> {
    let mut last = io::Error::new(io::ErrorKind::AddrNotAvailable, "名字查不出地址");
    for addr in (to.0.as_str(), to.1).to_socket_addrs()? {
        match TcpStream::connect_timeout(&addr, wait) {
            Ok(sock) => {
                let _ = sock.set_nodelay(true);
                return Ok(sock);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// 连上去问一声（一次读写最多等 wait）
pub fn ping(to: &(String, u16), key: &Key, team: &str, wait: Duration) -> Pinged {
    let unreachable = |e: io::Error| Pinged::Unreachable(os_error_text(&e));
    let mut sock = match dial(to, wait) {
        Ok(sock) => sock,
        Err(e) => return unreachable(e),
    };
    let _ = sock.set_read_timeout(Some(wait));
    let _ = sock.set_write_timeout(Some(wait));
    let line = match key.hello(team, Kind::Ping, "0.0.0.0", time::time()) {
        Ok(line) => line,
        Err(e) => return Pinged::Unreachable(e.to_string()),
    };
    if let Err(e) = sock.write_all(&line) {
        return unreachable(e);
    }
    // 回的是一行，最多读 128 个字节
    let mut got = Vec::new();
    let mut byte = [0u8; 1];
    while got.len() < 128 {
        match sock.read(&mut byte) {
            Ok(1) if byte == *b"\n" => break,
            Ok(1) => got.extend_from_slice(&byte),
            Ok(_) => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return unreachable(e),
        }
    }
    let reply = String::from_utf8_lossy(&got);
    match reply.strip_prefix(LEAD) {
        Some("OK") => Pinged::Ok,
        Some(rest) => {
            match rest.strip_prefix("ERR ").filter(|why| !why.is_empty() && why.bytes().all(|b| b.is_ascii_lowercase())) {
                Some(why) => Pinged::Refused(why.to_string()),
                None => Pinged::Unreachable("回的话看不懂".to_string()),
            }
        }
        None if reply.starts_with("CCA-RELAY/1 ") => Pinged::Old,
        None if reply.is_empty() => Pinged::Unreachable("对面没回话：要连的是 Team 的服务器的数据端口".to_string()),
        None => Pinged::Unreachable("对面不是 Team 的服务器的数据端口".to_string()),
    }
}

// ---------------------------------------------------------------- 参数

/// 认得的参数：名字、带不带值、说明
const OPTS: [(&str, bool, &str); 8] = [
    ("--help", false, "说明这些参数，然后退出"),
    ("--listen", true, "监听的地址:端口（设备连的就是它；端口 0：随便挑一个，写进 --port-file）"),
    ("--to", true, "转到哪里：Team 的服务器的 主机:数据端口（或者另一个入口的 主机:端口）"),
    ("--key", true, "入口的密钥文件（没有就生成一把；公钥要登记到 Team 的服务器上）"),
    (
        "--team-root",
        true,
        "Team 的根公钥（ssh-ed25519 AAAA…，是公开的；只写后面那一段 AAAA… 也行；也可以用环境变量 CCA_TEAM_ROOT）",
    ),
    ("--port-file", true, "实际监听的端口写到这里（测试用）"),
    ("--pubkey", false, "只把入口的公钥写出来（没有密钥就先生成），然后退出"),
    ("--check", false, "连上 --to 问一声认不认这个入口，结果写一行（ok、unknown、old、unreachable 原因……），然后退出"),
];

fn help() -> String {
    let mut out = format!("usage: {PROG} [options]\n\nTeam 的入口：把连进来的连接原样转到 Team 的服务器的数据端口上\n\noptions:\n");
    for (name, takes, about) in OPTS {
        let shown = if takes { format!("{name} 值") } else { name.to_string() };
        out.push_str(&format!("  {shown:<18} {about}\n"));
    }
    out
}

/// 命令行里给了的
#[derive(Clone, Debug, Default, PartialEq)]
struct Given {
    listen: Option<String>,
    to: Option<String>,
    key: Option<String>,
    team_root: Option<String>,
    port_file: Option<String>,
    pubkey: bool,
    check: bool,
    help: bool,
}

/// 读命令行：`--名字 值` 和 `--名字=值` 都行；不认识的、少了值的是 Err（那一句接在 `error: ` 后面）
fn parse_args(args: &[String]) -> Result<Given, String> {
    let mut g = Given::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (arg.as_str(), None),
        };
        let name = if name == "-h" { "--help" } else { name };
        let Some((_, takes, _)) = OPTS.iter().find(|(opt, _, _)| *opt == name) else {
            return Err(format!("不认识的参数：{}", repr_str(arg)));
        };
        let value = match (*takes, inline) {
            (true, Some(value)) => Some(value),
            (true, None) => match rest.next() {
                Some(value) => Some(value.clone()),
                None => return Err(format!("{name} 后面要带一个值")),
            },
            (false, Some(_)) => return Err(format!("{name} 不带值")),
            (false, None) => None,
        };
        match name {
            "--listen" => g.listen = value,
            "--to" => g.to = value,
            "--key" => g.key = value,
            "--team-root" => g.team_root = value,
            "--port-file" => g.port_file = value,
            "--pubkey" => g.pubkey = true,
            "--check" => g.check = true,
            _ => g.help = true,
        }
    }
    Ok(g)
}

/// 根公钥（整行，或者只有后面那一段）→ Team 的编号；样子不对是 None
fn team_of(given: &str) -> Option<String> {
    let mut fields = text::split_ws(given);
    fields.truncate(2);
    if fields.len() == 1 && fields.first() != Some(&"ssh-ed25519") {
        fields.insert(0, "ssh-ed25519");
    }
    let line = fields.join(" ");
    wire::key_re().match_(&line)?;
    Some(sshsig::team_id(&sshsig::key_blob(&line)?))
}

/// 参数不对：说两行，退出码 2
fn usage<T>(why: &str) -> R<T> {
    crate::err!("usage: {PROG} [options]");
    crate::err!("{PROG}: error: {why}");
    crate::py::exit(2)
}

fn fatal(why: impl std::fmt::Display) -> Fail {
    Fail::Die(format!("cca-entry: 起不来：{why}"))
}

/// `cca-core team-entry …`
pub fn cmd_team_entry(args: &[String]) -> R<()> {
    let g = match parse_args(args) {
        Ok(g) => g,
        Err(why) => return usage(&why),
    };
    if g.help {
        crate::out_raw!("{}", help());
        return Ok(());
    }
    let Some(key_path) = g.key.as_deref().filter(|p| !p.is_empty()) else {
        return usage("要给 --key（入口的密钥文件）");
    };
    let load = || {
        Key::load_or_create(Path::new(key_path)).map_err(|e| fatal(format!("密钥文件 {key_path} 用不了（{}）", os_error_text(&e))))
    };
    if g.pubkey {
        crate::out!("{}", load()?.public());
        return Ok(());
    }
    let root = g.team_root.clone().or_else(|| std::env::var("CCA_TEAM_ROOT").ok()).unwrap_or_default();
    let Some(team) = team_of(&root) else {
        return usage("要给 Team 的根公钥（--team-root 或者环境变量 CCA_TEAM_ROOT：ssh-ed25519 AAAA…）");
    };
    let Some(to) = g.to.as_deref().and_then(cli::addr).filter(|(host, port)| host != "0.0.0.0" && *port != 0) else {
        return usage("要给 --to（Team 的服务器的 主机:数据端口）");
    };
    let key = load()?;
    if g.check {
        let got = ping(&to, &key, &team, Duration::from_secs(6));
        crate::out!("{}", got.word());
        return if got == Pinged::Ok { Ok(()) } else { crate::py::exit(1) };
    }
    let Some(listen) = g.listen.as_deref().and_then(cli::addr) else {
        return usage("要给 --listen（监听的 地址:端口）");
    };
    cli::on_ctrl_c();
    cli::raise_nofile();
    let l = cli::bind(&listen).map_err(|e| fatal(format!("端口 {}:{} 听不了（{}）", listen.0, listen.1, os_error_text(&e))))?;
    let bound = l.local_addr().map_err(|e| fatal(os_error_text(&e)))?;
    if let Some(file) = &g.port_file {
        cli::port_file(file, bound.port())?;
    }
    crate::err!(
        "cca-entry: Team 的入口，监听 {}:{}，转到 {}:{}，公钥 {}（编号 {}）",
        bound.ip(),
        bound.port(),
        to.0,
        to.1,
        key.public(),
        key.id
    );
    pipe::run(l, pipe::Cfg { to, key: Arc::new(key), team, knobs: pipe::Knobs::DEFAULT })
}
