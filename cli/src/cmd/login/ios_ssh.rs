//! 经 SSH 连手机接着的那台 Mac（控机）：用哪把私钥、认哪个主机密钥，docs/dev/ios-login.md「经 SSH 连控机」。
//!
//! - 私钥：这台机器上自己写的那把（`cca ios setup --ssh-key`、设备解析程序给的）→ Team 的配置里带着的（`cca team ios --ssh-key`，内容跟着配置
//!   来，新的设备不用自己备）→ 都没有时照 ssh 自己的。ssh 只认文件：Team 的那一把要用的时候写成 `~/.cca/teams/<编号>/ios_key`，和拿到的配置
//!   （doc.json，里面就有它）放在一起，只给自己读；
//! - 主机密钥：Team 说了是哪一把的只认那一把（写在旁边的 `ios_host` 里），第一次就核对得了；也记进这台机器的 `~/.ssh/known_hosts`（设备解析程序、
//!   人自己也连那台 Mac，照的是它），那里已经记着别的密钥的不动。没说的由 ssh 在第一次连上时自己记下（accept-new）。两种以后变了都不连。

use super::ios::{path_problem, ssh_problem, str_field};
use crate::cmd::presence::ssh_fp;
use crate::cmd::team::TeamPhone;
use crate::core::team::team_path;
use crate::err;
use crate::py::base64::{b64decode, b64encode};
use crate::py::fs::{makedirs_mode, read_text};
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::proc::{Cmd as Proc, Done, In, Out, ProcError};
use crate::py::text::{self, sh_quote};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

/// 配置里写的私钥最长多少字节（RSA 16384 位的是 12 KB）
pub const KEY_LEN: usize = 16384;

const BEGIN: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
const END: &str = "-----END OPENSSH PRIVATE KEY-----";
const MAGIC: &[u8] = b"openssh-key-v1\0";

/// 认得的密钥种类，照挑的先后（一台机器有好几把时）
const KINDS: [&str; 5] = ["ssh-ed25519", "ecdsa-sha2-nistp256", "ecdsa-sha2-nistp384", "ecdsa-sha2-nistp521", "ssh-rsa"];

/// 怎么另外生成一把：说给人听的
const FRESH: &str = "ssh-keygen -t ed25519 -N '' -f ~/.ssh/cca_phones，再把它的公钥（.pub）加到那台 Mac 的 ~/.ssh/authorized_keys";

/// 读一段 SSH 的 string（4 个字节的长度，后面是内容）
fn ssh_str<'a>(buf: &'a [u8], pos: &mut usize) -> Option<&'a [u8]> {
    let body = pos.checked_add(4)?;
    let n = u32::from_be_bytes(buf.get(*pos..body)?.try_into().ok()?);
    let end = body.checked_add(usize::try_from(n).ok()?)?;
    let out = buf.get(body..end)?;
    *pos = end;
    Some(out)
}

/// 一把不带口令的 SSH 私钥（OpenSSH 的写法）。打印出来的只有指纹
#[derive(Clone, PartialEq, Eq)]
pub struct Key {
    text: String,
    /// 公钥的指纹，和 `ssh-keygen -l` 说的一样（SHA256:…）
    pub fp: String,
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Key({})", self.fp)
    }
}

impl Key {
    /// 私钥文件的内容：中间怎么换行都认（JSON 里写成一行、终端里折过的），只贴了中间那一段也认。不能用的说为什么，不照抄写的是什么
    pub fn parse(said: &str) -> Result<Key, String> {
        let s = text::strip(said);
        if s.len() > KEY_LEN {
            return Err("太长了，不像 SSH 私钥".into());
        }
        let kind = s.split_once("-----BEGIN ").and_then(|(_, rest)| rest.split_once("-----")).map(|(kind, _)| kind);
        let body: String = match kind {
            Some("OPENSSH PRIVATE KEY") => {
                let Some((_, rest)) = s.split_once(BEGIN) else { return Err("不像 SSH 私钥".into()) };
                let Some((body, more)) = rest.split_once(END) else {
                    return Err(format!("不完整：最后要有 {END} 这一行"));
                };
                if more.contains(BEGIN) {
                    return Err("只写一把私钥".into());
                }
                body.split_whitespace().collect()
            }
            Some(k) if k.ends_with("PRIVATE KEY") => {
                return Err(format!(
                    "是旧的写法（PEM）：拷一份出来换成 OpenSSH 的（ssh-keygen -p -N '' -f 拷出来的文件），或者另外生成一把，{FRESH}"
                ))
            }
            Some(_) => return Err("不是 SSH 私钥".into()),
            None if ["ssh-", "ecdsa-", "sk-"].iter().any(|k| s.starts_with(k)) => {
                return Err("这是公钥，要的是私钥（文件名没有 .pub 的那个）".into())
            }
            None => s.split_whitespace().collect(),
        };
        let no = || "不像 SSH 私钥（不完整，或者不是 OpenSSH 的写法）".to_string();
        let raw = b64decode(&body, true).map_err(|_| no())?;
        let (public, plain) = Key::public_of(&raw).ok_or_else(no)?;
        if !plain {
            return Err(format!("带着口令，各台设备上没人能输：另外生成一把不带口令的，{FRESH}"));
        }
        let mut at = 0;
        let kind = ssh_str(&public, &mut at).map(|k| String::from_utf8_lossy(k).into_owned()).unwrap_or_default();
        if kind.starts_with("sk-") {
            return Err(format!("要按安全密钥才能用，别的设备用不了：另外生成一把，{FRESH}"));
        }
        if !KINDS.contains(&kind.as_str()) {
            return Err("这种密钥不认（要 ed25519、ecdsa 或者 rsa 的）".into());
        }
        let mut out = format!("{BEGIN}\n");
        let b64 = b64encode(&raw); // 都是 ASCII：照字节切
        for line in b64.as_bytes().chunks(70) {
            out.push_str(&String::from_utf8_lossy(line));
            out.push('\n');
        }
        out.push_str(END);
        out.push('\n');
        Ok(Key { text: out, fp: ssh_fp(&b64encode(&public)).unwrap_or_default() })
    }

    /// 私钥文件里的公钥（线上格式）、是不是没有口令；不是一整把的是 None。格式见 OpenSSH 的 PROTOCOL.key
    fn public_of(raw: &[u8]) -> Option<(Vec<u8>, bool)> {
        let mut at = raw.starts_with(MAGIC).then_some(MAGIC.len())?;
        let (cipher, kdf) = (ssh_str(raw, &mut at)?, ssh_str(raw, &mut at)?);
        ssh_str(raw, &mut at)?;
        let count = at.checked_add(4)?;
        if raw.get(at..count)? != [0, 0, 0, 1] {
            return None;
        }
        at = count;
        let (public, private) = (ssh_str(raw, &mut at)?, ssh_str(raw, &mut at)?);
        if at != raw.len() {
            return None;
        }
        if cipher != b"none" || kdf != b"none" {
            return Some((public.to_vec(), false));
        }
        // 开头是两个一样的校验数，再是和公钥一样的种类
        let (mut p, mut k) = (8, 0);
        let same = private.get(..4)? == private.get(4..8)? && ssh_str(private, &mut p)? == ssh_str(public, &mut k)?;
        same.then(|| (public.to_vec(), true))
    }

    /// 从这台机器上的私钥文件读
    pub fn read(file: &str) -> Result<Key, String> {
        let full = path::expanduser(text::strip(file));
        if !path::isfile(&full) {
            return Err(format!("这台机器上没有 SSH 私钥 {file}"));
        }
        let big = std::fs::metadata(&full).is_ok_and(|m| m.len() > KEY_LEN as u64);
        let body =
            if big { Err("太长了，不像 SSH 私钥".to_string()) } else { read_text(&full).map_err(|_| "读不了".into()) };
        body.and_then(|s| Key::parse(&s)).map_err(|why| format!("SSH 私钥 {file} 用不了：{why}"))
    }

    /// 私钥本身：只写进 Team 的配置和给 ssh 用的文件
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// 写成 ssh 用的文件，只给自己读写。返回是不是写了：已经是这样的不动。登录、看画面可能同时要它：先写旁边的（各用各的名字）再换上
fn put(file: &str, text: &str) -> Result<bool, String> {
    let ours = std::fs::metadata(file).is_ok_and(|m| m.permissions().mode() & 0o077 == 0);
    if ours && std::fs::read(file).is_ok_and(|old| old == text.as_bytes()) {
        return Ok(false);
    }
    let tmp = format!("{file}.{}.tmp", std::process::id());
    let wrote = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .and_then(|()| std::fs::rename(&tmp, file));
    wrote.map(|()| true).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Team 给的 SSH 设置写不进 {file}：{e}")
    })
}

/// 拿到了 Team 的新一版配置（ios 是它的 `ios_login`）：以前写成了文件的私钥跟着换，配置里没有了的（主机密钥也是）删掉
pub fn key_follow(tid: &str, ios: &Dict) {
    let (now, key) = (Creds::of(ios), team_path(tid, KEY_FILE));
    match &now.key {
        Some(k) if path::isfile(&key) => drop(put(&key, k.text())), // 没换成的不要紧：用以前还会再写一次
        Some(_) => {}                                               // 还没用过：用到时再写
        None => drop(std::fs::remove_file(&key)),
    }
    if now.known.is_none() {
        let _ = std::fs::remove_file(team_path(tid, HOST_FILE));
    }
}

/// 表单里写的私钥文件（`py check ios_key`）：读得了、能用是空的；写着的是指纹（现在那一把，没动过）也是
pub fn key_problem(v: &str) -> String {
    if v.is_empty() || v.starts_with("SHA256:") {
        return String::new();
    }
    let p = path_problem(v, "SSH 私钥路径");
    if p.is_empty() {
        Key::read(v).err().unwrap_or_default()
    } else {
        p
    }
}

/// 一台机器的主机密钥（公开的那一半）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostKey {
    kind: String,
    b64: String,
}

impl HostKey {
    /// 写成「种类 base64」；known_hosts 里的一整行（前面带着主机名）、`.pub` 那样后面带着注释的也认
    pub fn parse(said: &str) -> Result<HostKey, String> {
        let mut lines = said.lines().map(text::strip).filter(|l| !l.is_empty() && !l.starts_with('#'));
        let (Some(line), None) = (lines.next(), lines.next()) else {
            return Err("只写一行：ssh-ed25519 AAAA…".into());
        };
        let words = text::split_ws(line);
        let no =
            || Err("写成 ssh-ed25519 AAAA…（那台 Mac 的 /etc/ssh/ssh_host_ed25519_key.pub，或者 known_hosts 里它的那一行）".into());
        if line.starts_with('@') {
            return no();
        }
        let Some(i) = words.iter().take(2).position(|w| KINDS.contains(w)) else { return no() };
        let (kind, Some(b64)) = (words[i], words.get(i + 1)) else { return no() };
        let raw = b64decode(b64, true).unwrap_or_default();
        let mut at = 0;
        if ssh_str(&raw, &mut at) != Some(kind.as_bytes()) || at >= raw.len() {
            return no();
        }
        Ok(HostKey { kind: kind.into(), b64: b64.to_string() })
    }

    pub fn line(&self) -> String {
        format!("{} {}", self.kind, self.b64)
    }

    pub fn fp(&self) -> String {
        ssh_fp(&self.b64).unwrap_or_default()
    }
}

/// Team 的配置里才有的两项：私钥本身、那台 Mac 的主机密钥。`Host` 的 ssh_key 是路径（以前的写法：各台设备自己备着的那把），和私钥本身只有一样
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Creds {
    pub key: Option<Key>,
    pub known: Option<HostKey>,
}

impl Creds {
    /// 从 `ios_login` 里读，不能用的当没写。私钥另用一个键、不写在 ssh_key 里：4.1.18 和以前的 cca 见到太长的 ssh_key 整份配置都不收，不认得的键就跳过
    pub fn of(d: &Dict) -> Creds {
        Creds {
            key: d.str("private_key").and_then(|s| Key::parse(&s).ok()),
            known: d.str("known_hosts").and_then(|s| HostKey::parse(&s).ok()),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.key.is_none() && self.known.is_none()
    }

    /// 写进 `ios_login`：没有的不写
    pub fn put(&self, d: &Dict) {
        if let Some(k) = &self.key {
            d.set("private_key", k.text());
        }
        if let Some(k) = &self.known {
            d.set("known_hosts", k.line());
        }
    }

    /// 写进给 App 的 d：只有指纹，没有的是 null
    pub fn show(&self, d: &Dict) {
        d.set("key_fingerprint", self.key.as_ref().map_or(V::None, |k| V::from(k.fp.as_str())));
        d.set("host_fingerprint", self.known.as_ref().map_or(V::None, |k| V::from(k.fp())));
    }
}

/// 这台机器的 known_hosts（ssh 第一次连上一台机器时记在这里）
fn known_hosts() -> String {
    path::expanduser("~/.ssh/known_hosts")
}

/// known_hosts 里怎么叫它：主机名小写，端口不是 22 的写成 `[主机]:端口`（和 ssh 自己记的一样）
fn known_as(ssh: &str) -> Result<String, String> {
    let (user_host, port) = ssh_problem(ssh)?;
    let host = user_host.rsplit('@').next().unwrap_or_default().to_ascii_lowercase();
    Ok(match port {
        None | Some(22) => host,
        Some(p) => format!("[{host}]:{p}"),
    })
}

/// 这台机器连过它、记下了的主机密钥（管理员把它放进 Team 的配置）；没连过是 None
pub fn known_key(ssh: &str) -> Option<HostKey> {
    known_keys_in(&known_as(ssh).ok()?, &known_hosts()).into_iter().next()
}

/// 这份 known_hosts 里它的主机密钥，照 KINDS 的先后。经 ssh-keygen 找：主机名存成摘要的、写成通配符的也找得到
fn known_keys_in(name: &str, file: &str) -> Vec<HostKey> {
    let found =
        Proc::new(["ssh-keygen", "-F", name, "-f", file]).stdin(In::Null).stdout(Out::Capture).stderr(Out::Null).timeout(15.0);
    let said = found.run().ok().filter(|d| d.rc == 0).map_or(String::new(), |d| d.out());
    let mut keys: Vec<HostKey> = said.lines().filter_map(|l| HostKey::parse(l).ok()).collect();
    keys.sort_by_key(|k| KINDS.iter().position(|x| *x == k.kind));
    keys
}

/// 把主机密钥记进这台机器的 known_hosts，结果是哪一种
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Noted {
    /// 刚记下
    New,
    /// 本来就记着它（或者记着它别的种类的密钥，ssh 照那个核对）
    Known,
    /// 记着的是另一把
    Other,
}

/// 没记过这台机器的才记，和 ssh 自己的 accept-new 一样：信任谁是这台机器的人的事，Team 不能给他连过的机器再加一把
fn record(name: &str, key: &HostKey, file: &str) -> Result<Noted, String> {
    let line = format!("{name} {}", key.line());
    let old = std::fs::read(file).unwrap_or_default();
    if String::from_utf8_lossy(&old).lines().any(|l| text::strip(l) == line) {
        return Ok(Noted::Known); // 多半是这样：不用起 ssh-keygen
    }
    let known = known_keys_in(name, file);
    if !known.is_empty() {
        let other = !known.contains(key) && known.iter().any(|k| k.kind == key.kind);
        return Ok(if other { Noted::Other } else { Noted::Known });
    }
    let gap = if old.is_empty() || old.ends_with(b"\n") { "" } else { "\n" };
    // 一次写完：两个进程同时记时各是完整的一行
    makedirs_mode(&path::dirname(file), 0o700)
        .and_then(|()| std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(file))
        .and_then(|mut f| f.write_all(format!("{gap}{line}\n").as_bytes()))
        .map_err(|e| format!("写不进 {file}：{e}"))?;
    Ok(Noted::New)
}

/// 怎么连控机
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Link {
    /// [用户@]主机[:端口]
    pub ssh: String,
    /// 私钥文件，空的是照 ssh 自己的
    pub key: String,
    /// 私钥是 Team 给的：只用这一把，不放进这台机器的 ssh-agent
    pub lent: bool,
    /// Team 说了主机密钥是哪一把：写着它的文件，只认它。空的是没说，照这台机器的 known_hosts
    pub pinned: String,
}

impl Link {
    /// 登录的会话文件（ios.json）里的几项
    pub fn put_in(&self, d: &Dict) {
        d.set("ssh", self.ssh.as_str());
        d.set("ssh_key", self.key.as_str());
        d.set("lent", self.lent);
        d.set("pinned", self.pinned.as_str());
    }

    pub fn of(d: &Dict) -> Link {
        Link { ssh: str_field(d, "ssh"), key: str_field(d, "ssh_key"), lent: d.truthy("lent"), pinned: str_field(d, "pinned") }
    }

    /// 连 ssh 那一台用什么。own 是这台机器上说的私钥（空的是没说）；Team 的私钥、主机密钥，它说的就是这一台时才用，在这里写成文件、记进
    /// known_hosts（说一声；第一次用这把主机密钥时，没记成的也说）
    pub fn to(ssh: &str, own: &str, team: Option<&TeamPhone>) -> Result<Link, String> {
        let mut link = Link { ssh: ssh.into(), key: own.into(), ..Link::default() };
        let Some(x) = team.filter(|x| !ssh.is_empty() && x.is_at(ssh)) else { return Ok(link) };
        match &x.creds.key {
            // 自己写了的照自己的。那把这台机器上没有（换了机器、删掉了）的不算；设备解析程序把 cca 给它的原样说回来的，就是 Team 的这一把
            Some(k) => {
                let lent = team_path(&x.id, KEY_FILE);
                if own.is_empty() || own == lent || !path::isfile(&path::expanduser(own)) {
                    put(&lent, k.text())?;
                    (link.key, link.lent) = (lent, true);
                }
            }
            None if own.is_empty() => link.key = x.host.ssh_key.clone(),
            None => {}
        }
        if let Some(k) = &x.creds.known {
            let (name, file) = (known_as(ssh)?, team_path(&x.id, HOST_FILE));
            let first = put(&file, &format!("{name} {}\n", k.line()))?;
            let head = format!("「{}」写了手机接着的 {ssh} 的主机密钥（{}）", x.team, k.fp());
            match record(&name, k, &known_hosts()) {
                Ok(Noted::New) => err!("• {head}：记进了这台机器的 ~/.ssh/known_hosts"),
                Ok(Noted::Other) if first => err!(
                    "! {head}，和这台机器的 ~/.ssh/known_hosts 里记着的不一样：那里没动，cca 连它时照「{}」的。是那台 Mac 换了的话，去掉旧的：ssh-keygen -R {}",
                    x.team,
                    sh_quote(&name)
                ),
                Err(why) if first => err!("! {head}，没记进这台机器的 known_hosts（{why}）：cca 连它时照「{}」的", x.team),
                _ => {}
            }
            link.pinned = file;
        }
        Ok(link)
    }

    /// 在控机上跑一条命令的参数。不问密码、不问指纹（BatchMode）：没人在旁边答；wait 是最多等几秒连上。控机的地址可能是 Team 给的：不把这台机器的
    /// SSH agent、X11 转过去（`~/.ssh/config` 里对所有主机都开着的也不算）
    pub fn argv(&self, wait: u32, remote_cmd: String) -> Result<Vec<String>, String> {
        let (user_host, port) = ssh_problem(&self.ssh)?;
        let mut opts: Vec<String> = ["BatchMode=yes", "ForwardAgent=no", "ForwardX11=no"].map(String::from).into();
        opts.push(format!("ConnectTimeout={wait}"));
        if self.lent {
            opts.extend(["IdentitiesOnly=yes", "AddKeysToAgent=no"].map(String::from));
        }
        if !self.pinned.is_empty() {
            // 名字也写明：地址是这台机器 ~/.ssh/config 里的别名的，照样找得到那一行
            opts.push("StrictHostKeyChecking=yes".into());
            opts.push(format!("HostKeyAlias={}", known_as(&self.ssh)?));
            opts.push(format!("UserKnownHostsFile=\"{}\"", self.pinned));
        } else {
            opts.push("StrictHostKeyChecking=accept-new".into());
        }
        let mut argv = vec!["ssh".to_string()];
        for o in opts {
            argv.extend(["-o".to_string(), o]);
        }
        if let Some(p) = port {
            argv.extend(["-p".to_string(), p.to_string()]);
        }
        if !self.key.is_empty() {
            argv.extend(["-i".to_string(), self.key.clone()]);
        }
        argv.extend(["--".to_string(), user_host, remote_cmd]);
        Ok(argv)
    }

    /// 照 argv 的参数在控机上跑，input 从 stdin 给它，最多等 secs 秒。没连上、没等到的说为什么；连上了的是那条命令自己的结果
    pub fn run(&self, argv: &[String], input: &str, secs: f64) -> Result<Done, String> {
        let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
        let run = Proc::new(argv).input(input.as_bytes()).stdout(Out::Capture).stderr(Out::Capture).timeout(secs).run();
        let done = match run {
            Ok(d) => d,
            Err(ProcError::Timeout { .. }) => return Err(format!("等了 {secs} 秒，手机接着的 {} 没有回音", self.ssh)),
            Err(ProcError::Interrupted) => return Err("已中断".into()),
            Err(ProcError::Os(e)) => return Err(format!("运行 ssh 失败：{e}")),
        };
        if done.rc == 255 {
            return Err(self.why(&done.err())); // 255 是 ssh 自己的：没连上、中途断了
        }
        self.greet(&done.err());
        Ok(done)
    }

    /// 没连上：照 ssh 说的（它的 stderr），告诉人怎么办
    pub fn why(&self, said: &str) -> String {
        let ssh = &self.ssh;
        let last = text::strip(said).lines().last().map(|l| text::strip(l).to_string()).unwrap_or_default();
        let odd = said.contains("REMOTE HOST IDENTIFICATION HAS CHANGED") || said.contains("Host key verification failed");
        if odd && !self.pinned.is_empty() {
            format!("手机接着的 {ssh} 的主机密钥和 Team 的配置里写的不一样：先弄清楚为什么（重装过系统，还是连到了别的机器），是它换了的话请管理员更新（cca team ios Team --ssh 地址）")
        } else if odd {
            format!("手机接着的 {ssh} 的指纹和这台机器记着的不一样：先弄清楚为什么（重装过系统，还是连到了别的机器），再连")
        } else if !said.contains("Permission denied") {
            if last.is_empty() {
                format!("连不上手机接着的 {ssh}")
            } else {
                format!("连不上手机接着的 {ssh}（{last}）")
            }
        } else if self.lent {
            format!("手机接着的 {ssh} 不认 Team 给的 SSH 私钥：请管理员看看它的公钥在不在那台 Mac 的 ~/.ssh/authorized_keys 里")
        } else if !self.key.is_empty() && !path::isfile(&path::expanduser(&self.key)) {
            format!("手机接着的 {ssh} 没让登录：要用的 SSH 私钥 {} 这台机器上没有。{ASK_ADMIN}", self.key)
        } else {
            format!("手机接着的 {ssh} 不认这台机器的 SSH 密钥：把公钥加到那台 Mac 上，或者用 cca ios setup --ssh-key 说用哪把私钥。{ASK_ADMIN}")
        }
    }

    /// ssh 刚把它的主机密钥记下的，说一声
    pub fn greet(&self, said: &str) {
        if !self.ssh.is_empty() && self.pinned.is_empty() && said.contains("Permanently added") {
            err!("• 第一次连手机接着的 {}：它的主机密钥记进了这台机器的 known_hosts，以后变了就不连", self.ssh);
        }
    }
}

const ASK_ADMIN: &str =
    "手机是 Team 的话，管理员能把私钥放进 Team 的配置（cca team ios Team --ssh-key 私钥文件），各台设备就不用自己备";

/// Team 给的私钥、那台 Mac 的主机密钥（known_hosts 的写法，就一行）写在它的目录里的哪个文件（`~/.cca/teams/<编号>/`）
pub const KEY_FILE: &str = "ios_key";
const HOST_FILE: &str = "ios_host";

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::cmd::login::ios_host::Host;
    use crate::py::fs::TempDir;

    /// 当场生成一把：仓库里不放私钥
    pub fn keygen(dir: &str, name: &str, more: &[&str]) -> String {
        let file = path::join(dir, name);
        let mut argv = vec!["ssh-keygen", "-q", "-C", "cca test", "-f", &file];
        argv.extend(more);
        assert_eq!(Proc::new(argv).stdin(In::Null).capture().run().expect("有 ssh-keygen").rc, 0, "{name}");
        file
    }

    fn public_line(file: &str) -> String {
        read_text(&format!("{file}.pub")).expect("有公钥")
    }

    #[test]
    fn a_key_is_the_same_however_it_was_pasted() {
        let d = TempDir::new().unwrap();
        for (name, more) in [
            ("ed", &["-t", "ed25519", "-N", ""] as &[&str]),
            ("ec", &["-t", "ecdsa", "-b", "384", "-N", ""]),
            ("rsa", &["-t", "rsa", "-b", "2048", "-N", ""]),
        ] {
            let file = keygen(&d.path, name, more);
            let raw = read_text(&file).unwrap();
            let key = Key::parse(&raw).unwrap();
            assert_eq!(key.text(), raw, "{name}：和 ssh-keygen 写的一字不差");
            let shown = Proc::new(["ssh-keygen", "-l", "-f", file.as_str()]).capture().run().unwrap().out();
            assert_eq!(shown.split(' ').nth(1), Some(key.fp.as_str()), "{name}");
            let body: String = raw.lines().filter(|l| !l.starts_with("---")).collect();
            for (how, said) in [
                ("一行", raw.replace('\n', " ")),
                ("Windows 的换行", raw.replace('\n', "\r\n")),
                ("中间那一段", body.clone()),
                ("首尾有空白", format!("\n\n  {raw}\n ")),
            ] {
                assert_eq!(Key::parse(&said).as_ref(), Ok(&key), "{name}：{how}");
            }
            assert_eq!(Key::read(&file), Ok(key.clone()));
            assert_eq!(format!("{key:?}"), format!("Key({})", key.fp), "打印出来只有指纹");
        }
    }

    #[test]
    fn a_key_nobody_could_use_is_refused_without_repeating_it() {
        let d = TempDir::new().unwrap();
        let good = read_text(&keygen(&d.path, "ed", &["-t", "ed25519", "-N", ""])).unwrap();
        let locked = read_text(&keygen(&d.path, "locked", &["-t", "ed25519", "-N", "hunter22"])).unwrap();
        let pem = read_text(&keygen(&d.path, "pem", &["-t", "rsa", "-b", "2048", "-m", "PEM", "-N", ""])).unwrap();
        let body: String = good.lines().filter(|l| !l.starts_with("---")).collect();
        for (said, want) in [
            (locked, "带着口令"),
            (pem, "ssh-keygen -p"),
            (public_line(&path::join(&d.path, "ed")), "这是公钥"),
            (good.replace(END, ""), "不完整"),
            (format!("{good}{good}"), "只写一把"),
            (body[..body.len() - 8].to_string(), "不像 SSH 私钥"),
            (good.replacen(&body[..4], "AAAA", 1), "不像 SSH 私钥"),
            ("~/.ssh/id_ed25519".into(), "不像 SSH 私钥"),
            ("a".repeat(KEY_LEN + 1), "太长了"),
            (String::new(), "不像 SSH 私钥"),
            ("-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----".into(), "不是 SSH 私钥"),
        ] {
            let why = Key::parse(&said).unwrap_err();
            assert!(why.contains(want), "{want}：{why}");
            assert!(said.get(60..80).is_none_or(|part| !why.contains(part)), "不照抄：{why}");
        }
        let why = Key::read(&path::join(&d.path, "nope")).unwrap_err();
        assert!(why.starts_with("这台机器上没有 SSH 私钥 "), "{why}");
        let why = Key::read(&path::join(&d.path, "locked")).unwrap_err();
        assert!(why.contains("locked 用不了：带着口令"), "{why}");
        // 表单里：现在那把的指纹、留空是不动
        for (v, ok) in [("", true), ("SHA256:abc", true), (&*path::join(&d.path, "ed"), true), ("/nope/k", false), ("a|b", false)] {
            assert_eq!(key_problem(v).is_empty(), ok, "{v}");
        }
    }

    #[test]
    fn a_host_key_line_is_taken_from_wherever_it_is_copied() {
        let d = TempDir::new().unwrap();
        let line = public_line(&keygen(&d.path, "host", &["-t", "ed25519", "-N", ""]));
        let short = line.split(' ').take(2).collect::<Vec<_>>().join(" ");
        let key = HostKey::parse(&line).unwrap();
        assert_eq!(key.line(), short);
        for said in
            [short.clone(), format!("[192.0.2.10]:2222 {short}"), format!("# 注释\n192.0.2.10 {short}\n"), format!(" {short} \n")]
        {
            assert_eq!(HostKey::parse(&said).as_ref(), Ok(&key), "{said}");
        }
        for bad in [
            String::new(),
            "ssh-ed25519".into(),
            "ssh-ed25519 AAAA".into(),
            short.replacen("ssh-ed25519", "ssh-rsa", 1),
            format!("@revoked * {short}"),
            format!("{short}\n{short}"),
            short.replace(' ', ""),
            "SHA256:0123".into(),
        ] {
            assert!(HostKey::parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_host_key_is_written_down_once_and_found_again() {
        let d = TempDir::new().unwrap();
        let key = |n: &str, kind: &str| HostKey::parse(&public_line(&keygen(&d.path, n, &["-t", kind, "-N", ""]))).unwrap();
        let (ed, ec, other) = (key("ed", "ed25519"), key("ec", "ecdsa"), key("other", "ed25519"));
        assert_eq!(known_as("Ops@Phones.Example.com"), Ok("phones.example.com".into()));
        assert_eq!(known_as("ops@192.0.2.10:22"), Ok("192.0.2.10".into()));
        let name = known_as("ops@192.0.2.10:2222").unwrap();
        assert_eq!(name, "[192.0.2.10]:2222");
        let file = path::join(&d.path, "home/.ssh/known_hosts");
        assert!(known_keys_in(&name, &file).is_empty(), "还没有这个文件");
        assert_eq!((record(&name, &ed, &file), record(&name, &ed, &file)), (Ok(Noted::New), Ok(Noted::Known)));
        // 连过的机器不加一把：记着另一把的说出来，记着别的种类的照那个核对
        assert_eq!((record(&name, &other, &file), record(&name, &ec, &file)), (Ok(Noted::Other), Ok(Noted::Known)));
        assert_eq!(read_text(&file).unwrap(), format!("{name} {}\n", ed.line()));
        assert!(known_keys_in("192.0.2.10", &file).is_empty(), "端口不一样就不是它");
        std::fs::write(&file, format!("{name} {}\n{name} {}\n", ec.line(), ed.line())).unwrap();
        assert_eq!(known_keys_in(&name, &file), [ed.clone(), ec], "先要 ed25519 的");
        // 最后一行没有换行的：另起一行。原来就有的不动
        std::fs::write(&file, "192.0.2.99 ssh-ed25519 AAAA").unwrap();
        assert_eq!(record("192.0.2.10", &other, &file), Ok(Noted::New));
        assert_eq!(read_text(&file).unwrap(), format!("192.0.2.99 ssh-ed25519 AAAA\n192.0.2.10 {}\n", other.line()));
        // 主机名存成摘要的（Debian 默认这样）也找得到
        assert_eq!(Proc::new(["ssh-keygen", "-H", "-f", file.as_str()]).capture().run().unwrap().rc, 0);
        assert!(!read_text(&file).unwrap().contains("192.0.2.10"));
        assert_eq!((record("192.0.2.10", &other, &file), record("192.0.2.10", &ed, &file)), (Ok(Noted::Known), Ok(Noted::Other)));
        assert_eq!(known_keys_in("192.0.2.10", &file), [other]);
        // 写不进的说清楚
        std::fs::write(path::join(&d.path, "plain"), "").unwrap();
        let why = record(&name, &ed, &path::join(&d.path, "plain/known_hosts")).unwrap_err();
        assert!(why.starts_with("写不进 ") && why.contains("plain/known_hosts"), "{why}");
    }

    #[test]
    fn options_say_which_key_and_which_host() {
        let argv = |l: &Link| l.argv(3, "cmd".into()).unwrap().join("|");
        let own = Link { ssh: "ops@192.0.2.10:2222".into(), key: "/k y".into(), ..Link::default() };
        assert_eq!(
            argv(&own),
            "ssh|-o|BatchMode=yes|-o|ForwardAgent=no|-o|ForwardX11=no|-o|ConnectTimeout=3|-o|StrictHostKeyChecking=accept-new|-p|2222|-i|/k y|--|ops@192.0.2.10|cmd"
        );
        let lent = Link { lent: true, pinned: "/t/ios host".into(), ..own.clone() };
        assert_eq!(
            argv(&lent),
            "ssh|-o|BatchMode=yes|-o|ForwardAgent=no|-o|ForwardX11=no|-o|ConnectTimeout=3|-o|IdentitiesOnly=yes|-o|AddKeysToAgent=no|-o|StrictHostKeyChecking=yes|-o|HostKeyAlias=[192.0.2.10]:2222|-o|UserKnownHostsFile=\"/t/ios host\"|-p|2222|-i|/k y|--|ops@192.0.2.10|cmd"
        );
        assert!(!argv(&Link { ssh: "phones".into(), ..Link::default() }).contains("-i|"), "没说私钥的照 ssh 自己的");
    }

    #[test]
    fn says_what_to_do_when_ssh_fails() {
        let link = Link { ssh: "ops@192.0.2.10".into(), ..Link::default() };
        let why = |e: &str| link.why(e);
        let changed = "@@@\n@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @\nHost key verification failed.\n";
        assert!(why(changed).contains("和这台机器记着的不一样"));
        assert_eq!(
            why("ssh: connect to host 192.0.2.10 port 22: Operation timed out\r\n"),
            "连不上手机接着的 ops@192.0.2.10（ssh: connect to host 192.0.2.10 port 22: Operation timed out）"
        );
        assert_eq!(why(""), "连不上手机接着的 ops@192.0.2.10");
        let denied = "ops@192.0.2.10: Permission denied (publickey).\n";
        assert!(why(denied).contains("cca ios setup --ssh-key") && why(denied).contains("cca team ios Team --ssh-key"));
        // Team 说了主机密钥、给了私钥的：该找管理员
        let lent = Link { lent: true, pinned: "/t/ios_host".into(), key: "/etc/hosts".into(), ..link.clone() };
        assert!(lent.why(changed).contains("和 Team 的配置里写的不一样"));
        assert!(lent.why("No ED25519 host key is known for 192.0.2.10 and you have requested strict checking.\r\nHost key verification failed.\n").contains("请管理员更新"));
        assert!(lent.why(denied).contains("不认 Team 给的 SSH 私钥"));
        // Team 只写了路径（各台设备自己备），这台机器上没有它
        let gone = Link { key: "/nope/phones".into(), ..link.clone() };
        assert!(gone.why(denied).contains("要用的 SSH 私钥 /nope/phones 这台机器上没有"), "{}", gone.why(denied));
    }

    /// Team 的私钥、主机密钥只用在它说的那一台上；这台机器自己写的私钥优先，那把不在了才用 Team 的
    #[test]
    fn a_team_key_is_only_for_the_mac_it_names() {
        let host = Host { ssh: "ops@192.0.2.10".into(), ssh_key: "~/.ssh/phones".into(), ..Host::default() };
        let team = TeamPhone { team: "测试组".into(), host, ..TeamPhone::default() };
        let to = |ssh: &str, own: &str| Link::to(ssh, own, Some(&team)).unwrap();
        assert_eq!(to("ops@192.0.2.10", "").key, "~/.ssh/phones", "只写了路径的：照那个路径");
        assert_eq!(to("ops@192.0.2.10", "~/.ssh/mine").key, "~/.ssh/mine");
        assert_eq!(to("ops@192.0.2.99", ""), Link { ssh: "ops@192.0.2.99".into(), ..Link::default() }, "另一台：和 Team 没关系");
        assert_eq!(Link::to("ops@192.0.2.10", "", None).unwrap().key, "");
        // 自己写的那把不在了、Team 又给了一把：换成 Team 的（真的写成文件的在 tests/team.rs）
        assert_eq!(to("ops@192.0.2.10", "/nope/mine").key, "/nope/mine", "Team 没给私钥本身：照自己写的");
    }

    #[test]
    fn a_team_keeps_the_key_under_its_own_name() {
        let d = TempDir::new().unwrap();
        let key = Key::read(&keygen(&d.path, "ed", &["-t", "ed25519", "-N", ""])).unwrap();
        let known = HostKey::parse(&public_line(&keygen(&d.path, "host", &["-t", "ed25519", "-N", ""]))).unwrap();
        let creds = Creds { key: Some(key.clone()), known: Some(known.clone()) };
        let out = Dict::new();
        creds.put(&out);
        assert_eq!(
            (out.str("private_key").as_deref(), out.str("known_hosts").as_deref()),
            (Some(key.text()), Some(&*known.line()))
        );
        assert_eq!(Creds::of(&out), creds, "写出去、读回来是一样的");
        // 给 App 的只有指纹；不能用的当没写
        let shown = Dict::new();
        creds.show(&shown);
        assert_eq!(shown.str("key_fingerprint").as_deref(), Some(&*key.fp));
        assert_eq!(shown.str("host_fingerprint").as_deref(), Some(&*known.fp()));
        assert!(!shown.has("private_key"));
        let bad = Creds::of(&crate::dict! { "private_key" => "~/.ssh/x", "known_hosts" => 1 });
        assert!(bad.is_empty());
        bad.show(&shown);
        assert!(shown.at("key_fingerprint").is_none() && shown.at("host_fingerprint").is_none());
    }
}
