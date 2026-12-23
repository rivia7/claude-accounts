//! 登录时的手机画面（`py ios-remote <会话文件> <输出环境文件> <app|open|link|ask-app|ask-link> [账号键]`）：
//! - 在 iOS 设备上登录的整个过程里开着（4.1.11 起；以前只在停下来等人验证时开）：cca 操作手机时只能看，停下来要人验证时（会话文件旁边有
//!   `.hands`，`HANDS`）才能点按、输入。拦在这里（`Viewer::take`），不靠 App、网页自己守着：脚本点到一半时插进来的一下会点错地方，按着不放
//!   更会让 Swipt 等到手松开；
//! - 画面在哪、现在能不能操作，也都由这里说（App 是 `screen` 事件，网页问 `/state/<凭证>`）：画面什么时候开好都接得上，人已经在验证了才开好
//!   的也是；
//! - 只在本机回环地址 `127.0.0.1:0` 开着，地址里带 128 位随机的一次性凭证：
//!   - `ws://127.0.0.1:<端口>/ws/<凭证>`：给 Mac App 里的画面直接连；
//!   - `http://127.0.0.1:<端口>/#<凭证>`：本机的网页（`ios_viewer.html`），给在终端里登录的人；它照 `/state/<凭证>` 知道现在能不能操作；
//! - 上游是控机的 `swipt-server hub`（默认 `127.0.0.1:8923` + `~/.config/swipt/hub-token`，或者 `devices.json` 里已经指向 Hub 的那一条；
//!   控机在别处时经 SSH）。令牌只在控机那一头读、放进上游的握手头，不进 `~/.cca`、命令行、环境变量、事件文件和浏览器；
//! - 有人看才连上游，一个人一条：Hub 自己让几个人共用手机的一路画面，不看的时候手机上没有录屏；
//! - 看不了（控机上没有在跑 Hub、它不认识这台手机……）就说一句为什么、退出，登录照样。设备解析程序还在准备手机时先照已经知道的地址看
//!   （`peek`），那时看不了不算完：等它准备好了再看一次。它给了别的地址、那边也看得了，就换过去，看着的人自己重新连。

use super::ios::{hub_slug, peek, screen_on, Target, DEFAULT_HUB_PORT};
use super::ios_find::ssh_argv;
use crate::cmd::{arg, arity, event};
use crate::core::model::cfg_load;
use crate::py::fs::{self, load_quiet};
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::proc;
use crate::py::proc::{Cmd as Proc, ProcError};
use crate::py::signal;
use crate::py::text::{self, sh_quote};
use crate::py::url::{quote, urlsplit};
use crate::py::{exit, R};
use crate::server::ws;
use crate::{dict, err};
use ring::rand::{SecureRandom, SystemRandom};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const VIEWER_HTML: &str = include_str!("ios_viewer.html");

/// 最多开这么久（设备解析程序最多 10 分钟，再加登录和等人验证）；平时靠每 250ms 看一次父进程还在不在（`getppid`），取消、异常退出都不留下连接
const MAX_LIFETIME: Duration = Duration::from_secs(2 * 3600);
const POLL_STEP_MS: libc::c_int = 250;
/// 会话文件旁边有这个后缀的文件：现在由人来操作（bash 在问「验证完了吗」的前后放上、拿掉）。里面有字的：问的时候画面还没开好，那一问
/// 没说出它在哪
pub const HANDS: &str = ".hands";
/// 本机的 Swipt 里没有这台手机的 Hub，或者没人应
const NO_HUB: &str = "这台 Mac 上没有在跑 Device Hub（swipt-server hub）";
/// 最多几个人同时看（App 里的画面、它打开的网页，再留两个）；连同一般的请求最多几条连接
const MAX_VIEWERS: usize = 4;
const MAX_CONNS: usize = 32;
/// 看的那一头这么久收不下就断开（它自己会重新连），别让它拖着别的事
const VIEWER_STALL: Duration = Duration::from_secs(3);
const HEADER_LIMIT: usize = 16 * 1024;

/// 控机（macOS）经 SSH 运行的零依赖 Perl 标准库桥接脚本：
/// 用 `sysread` 逐字节读第一行 JSON（不触发 `<STDIN>` 预读缓冲），在控机本地读取 `devices.json` 或 `~/.config/swipt/hub-token`，
/// 向控机 `127.0.0.1:<hub_port>` 发起 `swipt-remote.1` WebSocket 升级后双向透传字节流。
const REMOTE_PERL_BRIDGE: &str = r#"
use strict;
use warnings;
use Fcntl;
use IO::Socket::INET;
use JSON::PP qw(decode_json);

for my $fh (\*STDIN, \*STDOUT) {
    my $fl = fcntl($fh, F_GETFL, 0);
    fcntl($fh, F_SETFL, $fl & ~O_NONBLOCK) if defined $fl;
}
binmode(STDIN);
binmode(STDOUT);

my $hdr = "";
while (length($hdr) < 4096) {
    my $ch = "";
    my $r = sysread(STDIN, $ch, 1);
    last if !$r;
    if ($ch eq "\n") { last; }
    $hdr .= $ch;
}

sub fail_http {
    my ($code, $msg) = @_;
    my $body = $msg;
    my $len = length($body);
    syswrite(STDOUT, "HTTP/1.1 $code Bad Gateway\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: $len\r\nConnection: close\r\n\r\n$body");
    exit 0;
}

my $req = eval { decode_json($hdr) };
fail_http(502, "invalid bridge request") if !$req || ref($req) ne "HASH";

# 从 JSON 里来的是一个个字；和 $home 拼成路径、写进套接字以前都换成 UTF-8 的字节（有中文时不换的话，路径会拼坏，syswrite 直接报错退出）
my $home = $ENV{HOME} // "";
my $cfg_home = $req->{config_home} // "";
utf8::encode($cfg_home);
$cfg_home =~ s{^~(?=/|$)}{$home} if $home ne "";
my $base_cfg = $cfg_home ne "" ? $cfg_home : "$home/.config";

sub slug_of {
    my ($s) = @_;
    (my $t = $s) =~ s/['\x{2019}]//g;
    my @parts = grep { $_ ne "" } split(/[^A-Za-z0-9]+/, $t);
    return @parts ? join("-", @parts) : $s;
}

# 网址的一段里能照写的只有这几种字，别的（中文、空格）写成 %XX
sub pct_encode {
    my ($s) = @_;
    utf8::encode($s);
    $s =~ s/([^A-Za-z0-9_.~-])/sprintf("%%%02X", ord($1))/eg;
    return $s;
}

sub pct_decode {
    my ($s) = @_;
    $s =~ s/%([0-9A-Fa-f]{2})/chr(hex($1))/eg;
    return $s;
}

my ($host, $port, $rpath, $token) = ("", 0, "", "");
my $dev_file = "$base_cfg/swipt/devices.json";
if (-f $dev_file && open(my $df, "<", $dev_file)) {
    local $/;
    my $raw = <$df>;
    close($df);
    my $devs = eval { decode_json($raw) };
    if ($devs && ref($devs) eq "HASH") {
        my $want1 = lc($req->{device} // "");
        my $want2 = lc(slug_of($req->{device} // ""));
        for my $k (keys %$devs) {
            next if lc($k) ne $want1 && lc($k) ne $want2;
            my $u = $devs->{$k};
            $u = $u->{url} if ref($u) eq "HASH" && defined $u->{url};
            next if !defined($u) || ref($u) ne "";
            utf8::encode($u);
            if ($u =~ m{^https?://(?:([^/\@]*)\@)?(\[[^\]]+\]|[^:/]+)(?::(\d+))?(/.*)?$}i) {
                my ($usr, $h, $p, $pth) = ($1 // "", $2, $3 ? int($3) : 80, $4 // "");
                $pth =~ s{/+$}{};
                $pth =~ s/([^\x21-\x7e])/sprintf("%%%02X", ord($1))/eg;
                my $clean_h = $h;
                $clean_h =~ s/^\[|\]$//g;
                if ($pth =~ m{^/devices/[^/]+$}i || $clean_h =~ /^(?:127\.0\.0\.1|localhost|::1)$/i) {
                    ($host, $port, $rpath, $token) = ($clean_h, $p, "$pth/remote", pct_decode($usr));
                    last;
                }
            }
        }
    }
}

if ($host eq "") {
    $host = "127.0.0.1";
    $port = int($req->{hub_port} || 8923);
    my $tf = $req->{hub_token_file} // "";
    utf8::encode($tf);
    $tf =~ s{^~(?=/|$)}{$home} if $home ne "";
    if ($tf eq "") {
        my $cand = "$base_cfg/swipt/hub-token";
        $tf = ($cfg_home ne "" && -f $cand) ? $cand : "$home/.config/swipt/hub-token";
    }
    if (!open(my $fh, "<", $tf)) {
        fail_http(404, "swipt-server hub token not found at $tf");
    } else {
        local $/;
        $token = <$fh> // "";
        close($fh);
        $token =~ s/^\s+|\s+$//g;
    }
    fail_http(401, "swipt-server hub token is empty") if $token eq "";
    my $slug = ($req->{hub_device} // "") ne "" ? $req->{hub_device} : slug_of($req->{device} // "");
    $rpath = "/devices/" . pct_encode($slug) . "/remote";
}

my $sock = IO::Socket::INET->new(PeerHost => $host, PeerPort => $port, Proto => "tcp", Timeout => 5);
# macOS 的 perl：带 Timeout 时没人听的端口也给一个套接字，要再看一眼真的连上了没有
fail_http(502, "swipt-server hub is not reachable at $host:$port") if !$sock || !$sock->connected;
binmode($sock);

my $ws_key = $req->{ws_key} // "";
my $host_hdr = $host =~ /:/ ? "[$host]:$port" : "$host:$port";
my $up = "GET $rpath HTTP/1.1\r\n"
       . "Host: $host_hdr\r\n"
       . ($req->{probe} ? "Connection: close\r\n"
          : "Upgrade: websocket\r\n"
          . "Connection: Upgrade\r\n"
          . "Sec-WebSocket-Version: 13\r\n"
          . "Sec-WebSocket-Key: $ws_key\r\n"
          . "Sec-WebSocket-Protocol: swipt-remote.1\r\n")
       . ($token ne "" ? "Authorization: Bearer $token\r\n" : "")
       . "\r\n";

my $off = 0;
while ($off < length($up)) {
    my $w = syswrite($sock, $up, length($up) - $off, $off);
    exit 0 if !defined($w) || $w <= 0;
    $off += $w;
}

if ($req->{probe}) {
    my $got = "";
    eval {
        local $SIG{ALRM} = sub { die "timeout\n" };
        alarm 8;
        while ($got !~ /\r\n/ && length($got) < 4096) {
            my $buf = "";
            my $r = sysread($sock, $buf, 4096);
            last if !$r;
            $got .= $buf;
        }
        alarm 0;
    };
    fail_http(504, "swipt-server hub did not answer") if $got !~ /\r\n/;
    syswrite(STDOUT, $got);
    exit 0;
}

my $fn_in = fileno(STDIN);
my $fn_sk = fileno($sock);
while (1) {
    my $rin = "";
    vec($rin, $fn_in, 1) = 1;
    vec($rin, $fn_sk, 1) = 1;
    my $n = select(my $rout = $rin, undef, undef, 1.0);
    next if $n <= 0;
    if (vec($rout, $fn_in, 1)) {
        my $buf = "";
        my $r = sysread(STDIN, $buf, 65536);
        last if !$r;
        my $o = 0;
        while ($o < $r) {
            my $w = syswrite($sock, $buf, $r - $o, $o);
            last if !defined($w) || $w <= 0;
            $o += $w;
        }
        last if $o < $r;
    }
    if (vec($rout, $fn_sk, 1)) {
        my $buf = "";
        my $r = sysread($sock, $buf, 65536);
        last if !$r;
        my $o = 0;
        while ($o < $r) {
            my $w = syswrite(STDOUT, $buf, $r - $o, $o);
            last if !defined($w) || $w <= 0;
            $o += $w;
        }
        last if $o < $r;
    }
}
close($sock);
"#;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectEndpoint {
    pub host: String,
    pub port: u16,
    pub path: String,
    pub token: String,
}

/// 控机在别处：那一头的 perl 要的几项（令牌、端口在控机上自己读）
#[derive(Clone, Debug, PartialEq, Eq)]
struct SshEndpoint {
    ssh: String,
    ssh_key: String,
    device: String,
    hub_device: String,
    config_home: String,
    hub_port: u16,
    hub_token_file: String,
}

impl SshEndpoint {
    /// 给那一头的第一行（JSON）：probe 是只问一句行不行，不开画面
    fn hello(&self, ws_key: &str, probe: bool) -> String {
        let req = dict! {
            "device" => self.device.as_str(),
            "hub_device" => self.hub_device.as_str(),
            "config_home" => self.config_home.as_str(),
            "hub_port" => i64::from(if self.hub_port > 0 { self.hub_port } else { DEFAULT_HUB_PORT }),
            "hub_token_file" => self.hub_token_file.as_str(),
            "ws_key" => ws_key,
            "probe" => i64::from(probe),
        };
        json::dumps(&V::Dict(req), json::LINE) + "\n"
    }

    fn argv(&self) -> Result<Vec<String>, String> {
        ssh_argv(&self.ssh, &self.ssh_key, 10, format!("exec /usr/bin/perl -e {}", sh_quote(REMOTE_PERL_BRIDGE)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Upstream {
    Local(DirectEndpoint),
    Ssh(SshEndpoint),
}

impl Upstream {
    /// 这次登录的手机的画面从哪来；本机的 Swipt 里没有它的 Hub 时是 None
    fn of(target: &Target) -> Option<Upstream> {
        if target.ssh.is_empty() {
            return resolve_local_endpoint(target, &proc::getenv("HOME").unwrap_or_default()).map(Upstream::Local);
        }
        Some(Upstream::Ssh(SshEndpoint {
            ssh: target.ssh.clone(),
            ssh_key: target.ssh_key.clone(),
            device: target.device.clone(),
            hub_device: target.hub_device.clone(),
            config_home: target.config_home.clone(),
            hub_port: target.hub_port,
            hub_token_file: target.hub_token_file.clone(),
        }))
    }
}

fn expand_home(p: &str, home: &str) -> String {
    if p == "~" && !home.is_empty() {
        home.to_string()
    } else if let Some(rest) = p.strip_prefix("~/") {
        if !home.is_empty() {
            path::join(home, rest)
        } else {
            p.to_string()
        }
    } else {
        p.to_string()
    }
}

fn pct_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = ((bytes[i + 1] as char).to_digit(16), (bytes[i + 2] as char).to_digit(16)) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_device_url_for_hub(raw_url: &str) -> Option<DirectEndpoint> {
    let parts = urlsplit(raw_url).ok()?;
    if !matches!(parts.scheme.as_str(), "http" | "https") {
        return None;
    }
    let host = parts.hostname()?;
    let port = parts.port().ok()?.unwrap_or(if parts.scheme == "https" { 443 } else { 80 });
    let clean_path = parts.path.trim_end_matches('/');
    let is_hub_path = clean_path.starts_with("/devices/") && !clean_path["/devices/".len()..].contains('/');
    let is_loopback = host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1";
    if !is_hub_path && !is_loopback {
        return None;
    }
    let token = parts.username().map(pct_decode).unwrap_or_default();
    // 没转义的（中文、空格）转义，已经写成 %XX 的不动
    Some(DirectEndpoint { host, port, path: format!("{}/remote", quote(clean_path, "/%:@!$&'()*+,;=")), token })
}

/// 在本机按 `devices.json` → `hub-token` 解析 `swipt-server hub` 的 `/remote` 地址
pub fn resolve_local_endpoint(target: &Target, home: &str) -> Option<DirectEndpoint> {
    let cfg_base = if !target.config_home.is_empty() {
        expand_home(&target.config_home, home)
    } else if !home.is_empty() {
        path::join(home, ".config")
    } else {
        String::new()
    };

    if !cfg_base.is_empty() {
        let dev_file = path::join(&cfg_base, "swipt/devices.json");
        if let Some(V::Dict(devs)) = load_quiet(&dev_file) {
            let want1 = target.device.to_ascii_lowercase();
            let want2 = hub_slug(&target.device).to_ascii_lowercase();
            for (k, v) in devs.items() {
                let kl = k.to_ascii_lowercase();
                if kl != want1 && kl != want2 {
                    continue;
                }
                let url_str =
                    v.as_str().map(|s| s.to_string()).or_else(|| v.as_dict().and_then(|d| d.str("url").map(|s| s.to_string())));
                if let Some(u) = url_str.and_then(|u| parse_device_url_for_hub(&u)) {
                    return Some(u);
                }
            }
        }
    }

    let port = if target.hub_port > 0 { target.hub_port } else { DEFAULT_HUB_PORT };
    let token_path = if !target.hub_token_file.is_empty() {
        expand_home(&target.hub_token_file, home)
    } else if !target.config_home.is_empty() && !cfg_base.is_empty() && path::isfile(&path::join(&cfg_base, "swipt/hub-token")) {
        path::join(&cfg_base, "swipt/hub-token")
    } else if !home.is_empty() {
        path::join(home, ".config/swipt/hub-token")
    } else {
        return None;
    };

    let token = fs::read_text(&token_path).ok().map(|s| text::strip(&s).to_string()).filter(|s| !s.is_empty())?;
    let slug = if !target.hub_device.is_empty() { target.hub_device.clone() } else { hub_slug(&target.device) };
    Some(DirectEndpoint { host: "127.0.0.1".into(), port, path: format!("/devices/{}/remote", quote(&slug, "")), token })
}

fn random_nonce_hex() -> R<String> {
    let mut raw = [0u8; 16];
    SystemRandom::new().fill(&mut raw).map_err(|_| crate::py::Fail::Die("生成本地一次性会话随机数失败".into()))?;
    let mut s = String::with_capacity(32);
    for b in raw {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    Ok(s)
}

fn ct_eq(a: &str, b: &str) -> bool {
    let (ab, bb) = (a.as_bytes(), b.as_bytes());
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

enum ParsedHttp {
    Viewer,
    Favicon,
    State(String),
    WebSocket { nonce: String, ws_key: String, origin: Option<String> },
    Other,
}

fn read_http_request(stream: &mut TcpStream) -> Option<ParsedHttp> {
    match stream.set_read_timeout(Some(Duration::from_secs(3))) {
        Err(e) if e.raw_os_error() != Some(libc::EINVAL) => return None,
        _ => {}
    }
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() >= HEADER_LIMIT {
            return None;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head.split("\r\n");
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?;
    let raw_target = parts.next()?;
    if method != "GET" {
        return Some(ParsedHttp::Other);
    }
    let req_path = raw_target.split('?').next().unwrap_or(raw_target);
    if req_path == "/" || req_path == "/index.html" {
        return Some(ParsedHttp::Viewer);
    }
    if req_path == "/favicon.ico" {
        return Some(ParsedHttp::Favicon);
    }
    if let Some(nonce) = req_path.strip_prefix("/state/") {
        return Some(ParsedHttp::State(nonce.to_string()));
    }
    if let Some(nonce) = req_path.strip_prefix("/ws/") {
        let mut upgrade_ws = false;
        let mut ws_key = String::new();
        let mut origin = None;
        for l in lines {
            let Some((k, v)) = l.split_once(':') else { continue };
            let v = v.trim();
            if k.eq_ignore_ascii_case("Upgrade") && v.eq_ignore_ascii_case("websocket") {
                upgrade_ws = true;
            } else if k.eq_ignore_ascii_case("Sec-WebSocket-Key") {
                ws_key = v.to_string();
            } else if k.eq_ignore_ascii_case("Origin") {
                origin = Some(v.to_string());
            }
        }
        if upgrade_ws && !ws_key.is_empty() {
            return Some(ParsedHttp::WebSocket { nonce: nonce.to_string(), ws_key, origin });
        }
    }
    Some(ParsedHttp::Other)
}

fn write_http_response(stream: &mut TcpStream, status: &str, headers: &[(&str, &str)], body: &[u8]) {
    let mut resp = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for (k, v) in headers {
        resp.push_str(k);
        resp.push_str(": ");
        resp.push_str(v);
        resp.push_str("\r\n");
    }
    resp.push_str("\r\n");
    let _ = stream.write_all(resp.as_bytes());
    if !body.is_empty() {
        let _ = stream.write_all(body);
    }
}

fn serve_viewer_html(stream: &mut TcpStream, port: u16, label: &str) {
    let html = VIEWER_HTML.replace("{{DEVICE_LABEL}}", &html_escape(label));
    let csp = format!(
        "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src ws://127.0.0.1:{port} http://127.0.0.1:{port}"
    );
    write_http_response(
        stream,
        "200 OK",
        &[
            ("Content-Type", "text/html; charset=utf-8"),
            ("Cache-Control", "no-store"),
            ("Referrer-Policy", "no-referrer"),
            ("X-Frame-Options", "DENY"),
            ("Content-Security-Policy", &csp),
        ],
        html.as_bytes(),
    );
}

enum BridgeBackend {
    Tcp(TcpStream),
    Ssh { child: Child, stdin: std::process::ChildStdin, stdout: std::process::ChildStdout },
}

impl BridgeBackend {
    fn read_fd(&self) -> RawFd {
        match self {
            BridgeBackend::Tcp(s) => s.as_raw_fd(),
            BridgeBackend::Ssh { stdout, .. } => stdout.as_raw_fd(),
        }
    }

    fn read_chunk(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            BridgeBackend::Tcp(s) => s.read(buf),
            BridgeBackend::Ssh { stdout, .. } => stdout.read(buf),
        }
    }

    fn write_all_chunk(&mut self, data: &[u8]) -> std::io::Result<()> {
        match self {
            BridgeBackend::Tcp(s) => s.write_all(data),
            BridgeBackend::Ssh { stdin, .. } => stdin.write_all(data),
        }
    }
}

impl Drop for BridgeBackend {
    fn drop(&mut self) {
        if let BridgeBackend::Ssh { child, .. } = self {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn local_connect(ep: &DirectEndpoint) -> Result<TcpStream, String> {
    let host = if ep.host.eq_ignore_ascii_case("localhost") { "127.0.0.1" } else { &ep.host };
    let addr = if host.contains(':') { format!("[{host}]:{}", ep.port) } else { format!("{host}:{}", ep.port) };
    let addr: SocketAddr = addr.parse().map_err(|_| format!("无效的 Hub 地址：{addr}"))?;
    let sock = TcpStream::connect_timeout(&addr, Duration::from_secs(4)).map_err(|e| format!("连接 Hub {addr} 失败：{e}"))?;
    let _ = sock.set_nodelay(true);
    Ok(sock)
}

/// 发给本机 Hub 的请求头；more 是升级 WebSocket 的那几行，或者只问一句的 `Connection: close`
fn local_request(ep: &DirectEndpoint, more: &str) -> String {
    let host = if ep.host.contains(':') { format!("[{}]:{}", ep.host, ep.port) } else { format!("{}:{}", ep.host, ep.port) };
    let auth = if ep.token.is_empty() { String::new() } else { format!("Authorization: Bearer {}\r\n", ep.token) };
    format!("GET {} HTTP/1.1\r\nHost: {host}\r\n{more}{auth}\r\n", ep.path)
}

fn open_upstream(upstream: &Upstream, ws_key: &str) -> Result<BridgeBackend, String> {
    match upstream {
        Upstream::Local(ep) => {
            let mut sock = local_connect(ep)?;
            let more = format!(
                "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {ws_key}\r\nSec-WebSocket-Protocol: swipt-remote.1\r\n"
            );
            sock.write_all(local_request(ep, &more).as_bytes()).map_err(|e| format!("发送 WebSocket 握手失败：{e}"))?;
            Ok(BridgeBackend::Tcp(sock))
        }
        Upstream::Ssh(ep) => {
            proc::cloexec_inherited();
            let argv = ep.argv()?;
            let mut cmd = Command::new(&argv[0]);
            cmd.args(&argv[1..]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
            let mut child = cmd.spawn().map_err(|e| format!("启动 SSH 远程画面隧道失败：{e}"))?;
            let mut stdin = child.stdin.take().ok_or_else(|| "SSH stdin 打开失败".to_string())?;
            let stdout = child.stdout.take().ok_or_else(|| "SSH stdout 打开失败".to_string())?;
            if let Err(e) = stdin.write_all(ep.hello(ws_key, false).as_bytes()).and_then(|_| stdin.flush()) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("写入 SSH 隧道握手配置失败：{e}"));
            }
            Ok(BridgeBackend::Ssh { child, stdin, stdout })
        }
    }
}

/// 先问一句看不看得了：照样走一遍这条路（令牌、设备名都用上），只是不升级成 WebSocket，手机上不开始录屏。看不了时说为什么（给人看的半句）
fn probe(upstream: &Upstream) -> Result<(), String> {
    let (whose, got) = match upstream {
        Upstream::Local(ep) => {
            let ask = || -> std::io::Result<Vec<u8>> {
                let mut sock = local_connect(ep).map_err(std::io::Error::other)?;
                sock.set_read_timeout(Some(Duration::from_secs(8)))?;
                sock.write_all(local_request(ep, "Connection: close\r\n").as_bytes())?;
                let (mut got, mut buf) = (Vec::new(), [0u8; 1024]);
                while !got.windows(2).any(|w| w == b"\r\n") && got.len() < 4096 {
                    match sock.read(&mut buf)? {
                        0 => break,
                        n => got.extend_from_slice(&buf[..n]),
                    }
                }
                Ok(got)
            };
            ("这台 Mac ".to_string(), String::from_utf8_lossy(&ask().unwrap_or_default()).into_owned())
        }
        Upstream::Ssh(ep) => {
            let argv = ep.argv()?;
            let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
            match Proc::new(refs).input(ep.hello("", true).into_bytes()).capture().timeout(25.0).run() {
                Ok(d) if d.rc == 255 => return Err(format!("连不上手机接着的 {}", ep.ssh)),
                Ok(d) => (format!("手机接着的 {} ", ep.ssh), d.out()),
                Err(ProcError::Interrupted) => return Err("已中断".into()),
                Err(_) => (format!("手机接着的 {} ", ep.ssh), String::new()),
            }
        }
    };
    // 101 / 426 / 400 都是「有这条路，只是没要求升级」；登录 shell 自己可能先说了几句：只认 HTTP 的那一行
    let status = got.lines().find_map(|l| l.strip_prefix("HTTP/1.1 ").or_else(|| l.strip_prefix("HTTP/1.0 ")));
    match status.and_then(|l| l.get(..3)).and_then(|c| c.parse::<u16>().ok()) {
        Some(401 | 403) => Err(format!("{whose}上的 Device Hub 不认令牌")),
        Some(404) => Err(format!("{whose}上的 Device Hub 里没有这台手机，或者没有它的令牌")),
        Some(c) if c < 500 => Ok(()),
        _ => Err(format!("{whose}上没有在跑 Device Hub（swipt-server hub）")),
    }
}

/// 客户端发的一帧（加了掩码：服务端只收这样的）
fn client_frame(op: u8, data: &[u8]) -> Vec<u8> {
    let mut mask = [0u8; 4];
    let _ = SystemRandom::new().fill(&mut mask);
    let mut out = ws::frame(op, data);
    let at = out.len() - data.len();
    out[1] |= 0x80;
    for (i, b) in out[at..].iter_mut().enumerate() {
        *b ^= mask[i % 4];
    }
    out.splice(at..at, mask);
    out
}

/// 几条连接共用的
struct Bridge {
    port: u16,
    nonce: String,
    label: String,
    /// 有这个文件：现在由人来操作
    hands: String,
    /// 第几个上游、现在的上游（会话文件换了就换）：照旧的连着的断开，自己重新连
    upstream: Mutex<(usize, Upstream)>,
    over: AtomicBool,
    viewers: AtomicUsize,
    conns: AtomicUsize,
}

impl Bridge {
    fn hands(&self) -> bool {
        path::exists(&self.hands)
    }

    fn upstream(&self) -> (usize, Upstream) {
        self.upstream.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// 换上新的上游
    fn turn_to(&self, new: Upstream) {
        let mut cur = self.upstream.lock().unwrap_or_else(|e| e.into_inner());
        if cur.1 != new {
            *cur = (cur.0 + 1, new);
        }
    }

    /// 会话文件里写的上游：和现在的不一样、又看得了的才换（同一台手机，正看得了的不为一个看不了的地址断开）
    fn follow(&self, new: Upstream) {
        if self.upstream().1 != new && probe(&new).is_ok() {
            self.turn_to(new);
        }
    }
}

/// 一个看的人发来的：拆成一帧帧，能过的原样交给上游
#[derive(Default)]
struct Viewer {
    got: Vec<u8>,
    /// 上一条没说完的消息拦下了：接着的几帧也不要
    dropping: bool,
    /// 按着没放的：手指、硬件按键
    fingers: bool,
    buttons: Vec<String>,
}

impl Viewer {
    /// 收到 data 以后可以交给上游的那几帧（原样，掩码也不动）；帧不对（没加掩码、太长）是 None，断开。
    /// hands：现在由人来操作。不是的时候只放过要一帧完整画面的（keyframe）和松手的，别的扔掉
    fn take(&mut self, data: &[u8], hands: bool) -> Option<Vec<u8>> {
        let mut got = std::mem::take(&mut self.got);
        got.extend_from_slice(data);
        let (mut out, mut at) = (Vec::new(), 0);
        while let Some((op, body, n)) = ws::next_frame(&got[at..]).ok()? {
            let pass = match op {
                0 => !self.dropping,
                1 | 2 => {
                    let ok = self.judge(&body, hands);
                    self.dropping = !ok;
                    ok
                }
                _ => true, // ping、pong、关闭
            };
            if pass {
                out.extend_from_slice(&got[at..at + n]);
            }
            at += n;
        }
        self.got = got.split_off(at);
        Some(out)
    }

    fn judge(&mut self, body: &[u8], hands: bool) -> bool {
        let msg = std::str::from_utf8(body).ok().and_then(|s| json::loads(s).ok());
        let Some(V::Dict(d)) = msg else { return hands }; // 分成几帧的长文字：开头一帧还不是完整的 JSON
        let kind = d.str("type").map(|s| s.to_string()).unwrap_or_default();
        match kind.as_str() {
            "touch" => {
                let down = d.list("points").is_some_and(|l| !l.items().is_empty());
                if hands {
                    self.fingers = down;
                }
                hands || !down
            }
            "button" => {
                let (name, down) = (d.str("name").map(|s| s.to_string()).unwrap_or_default(), d.truthy("down"));
                if hands {
                    self.buttons.retain(|b| *b != name);
                    if down {
                        self.buttons.push(name);
                    }
                }
                hands || !down
            }
            "keyframe" => true,
            _ => hands,
        }
    }

    /// 交还给 cca 时还按着的：替他松开（脚本接着要点，Swipt 会一直等到手松开）
    fn let_go(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut say = |d| out.extend(client_frame(1, json::dumps(&V::Dict(d), json::LINE).as_bytes()));
        if std::mem::take(&mut self.fingers) {
            say(dict! { "type" => "touch", "points" => V::List(Default::default()) });
        }
        for name in std::mem::take(&mut self.buttons) {
            say(dict! { "type" => "button", "name" => name, "down" => false });
        }
        out
    }
}

/// 一条连接：网页、它问的状态，或者看画面的（一直到有一头断开、换了上游、登录完了）
fn handle(mut stream: TcpStream, b: &Bridge) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(VIEWER_STALL));
    let plain = [("Content-Type", "text/plain; charset=utf-8")];
    match read_http_request(&mut stream) {
        Some(ParsedHttp::Viewer) => serve_viewer_html(&mut stream, b.port, &b.label),
        Some(ParsedHttp::Favicon) => write_http_response(&mut stream, "204 No Content", &[], b""),
        Some(ParsedHttp::State(got)) if ct_eq(&got, &b.nonce) => {
            let body = json::dumps(&V::Dict(dict! { "hands" => b.hands() }), json::LINE);
            let head = [("Content-Type", "application/json"), ("Cache-Control", "no-store")];
            write_http_response(&mut stream, "200 OK", &head, body.as_bytes());
        }
        Some(ParsedHttp::State(_)) => write_http_response(&mut stream, "403 Forbidden", &plain, b"invalid token"),
        Some(ParsedHttp::WebSocket { nonce, ws_key, origin }) => {
            if !ct_eq(&nonce, &b.nonce) {
                return write_http_response(&mut stream, "403 Forbidden", &plain, b"invalid token");
            }
            if origin.is_some_and(|o| !o.eq_ignore_ascii_case(&format!("http://127.0.0.1:{}", b.port))) {
                return write_http_response(&mut stream, "403 Forbidden", &plain, b"cross-origin rejected");
            }
            if b.viewers.fetch_add(1, Ordering::SeqCst) < MAX_VIEWERS {
                let (round, upstream) = b.upstream();
                match open_upstream(&upstream, &ws_key) {
                    Ok(up) => pump(stream, up, b, round),
                    Err(msg) => write_http_response(&mut stream, "502 Bad Gateway", &plain, msg.as_bytes()),
                }
            } else {
                write_http_response(&mut stream, "503 Service Unavailable", &plain, b"too many viewers");
            }
            b.viewers.fetch_sub(1, Ordering::SeqCst);
        }
        Some(ParsedHttp::Other) | None => write_http_response(&mut stream, "404 Not Found", &plain, b"not found"),
    }
}

fn pump(client: TcpStream, mut up: BridgeBackend, b: &Bridge, round: usize) {
    let mut viewer = Viewer::default();
    relay(client, &mut up, b, round, &mut viewer);
    // 断开以前还按着的替他松开：别让手机停在按着主屏幕、电源键的样子
    let last = viewer.let_go();
    if !last.is_empty() {
        let _ = up.write_all_chunk(&last);
    }
}

/// 两头来回倒：一直到有一头断开、换了上游、登录完了
fn relay(mut client: TcpStream, up: &mut BridgeBackend, b: &Bridge, round: usize, viewer: &mut Viewer) {
    const READY: libc::c_short = libc::POLLIN | libc::POLLHUP | libc::POLLERR;
    let mut buf = vec![0u8; 64 * 1024];
    while !b.over.load(Ordering::SeqCst) && b.upstream().0 == round {
        if !b.hands() {
            let up_now = viewer.let_go();
            if !up_now.is_empty() && up.write_all_chunk(&up_now).is_err() {
                return;
            }
        }
        let mut pfds = [client.as_raw_fd(), up.read_fd()].map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
        // SAFETY: pfds 是栈上有效的 pollfd 数组，个数照它的长度
        if unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, POLL_STEP_MS) } <= 0 {
            continue;
        }
        if pfds[0].revents & READY != 0 {
            let n = client.read(&mut buf).unwrap_or(0);
            // 能不能操作照收到的这一刻：等数据的时候可能刚交给人，也可能刚收回来
            let Some(pass) = (n > 0).then(|| viewer.take(&buf[..n], b.hands())).flatten() else { return };
            if !pass.is_empty() && up.write_all_chunk(&pass).is_err() {
                return;
            }
        }
        if pfds[1].revents & READY != 0 {
            let n = up.read_chunk(&mut buf).unwrap_or(0);
            if n == 0 || client.write_all(&buf[..n]).is_err() {
                return;
            }
        }
    }
}

/// 接连接，一条一个线程；一直到该停了。tick 每 250ms 左右叫一次：返回 false 就停
fn serve(listener: TcpListener, b: &Arc<Bridge>, mut tick: impl FnMut() -> bool) {
    let _ = listener.set_nonblocking(true);
    let started = Instant::now();
    while started.elapsed() < MAX_LIFETIME && signal::check().is_ok() && tick() {
        let mut pfd = libc::pollfd { fd: listener.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: pfd 是栈上有效的一个 pollfd
        if unsafe { libc::poll(&mut pfd, 1, POLL_STEP_MS) } <= 0 {
            continue;
        }
        while let Ok((stream, _)) = listener.accept() {
            if b.conns.fetch_add(1, Ordering::SeqCst) >= MAX_CONNS {
                b.conns.fetch_sub(1, Ordering::SeqCst);
                continue; // 太多了：不理（关掉）
            }
            let b = Arc::clone(b);
            std::thread::spawn(move || {
                handle(stream, &b);
                b.conns.fetch_sub(1, Ordering::SeqCst);
            });
        }
    }
    // 画面都断开了再走：接着就要锁屏（录屏的那条通知在锁屏的时候出，不会挡着下一次登录）
    b.over.store(true, Ordering::SeqCst);
    let till = Instant::now() + VIEWER_STALL;
    while b.viewers.load(Ordering::SeqCst) > 0 && Instant::now() < till {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// 现在轮到谁操作手机（会话文件旁边的 `HANDS`）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Cca,
    /// 人：停下来等人验证的那一问里说了画面在哪
    Person,
    /// 人：问的时候画面还没开好，那一问没说在哪
    PersonUntold,
}

impl Turn {
    fn now(hands: &str) -> Turn {
        match std::fs::metadata(hands) {
            Ok(m) if m.len() > 0 => Turn::PersonUntold,
            Ok(_) => Turn::Person,
            Err(_) => Turn::Cca,
        }
    }
}

/// 画面开好以后告诉人：在哪、现在能不能操作。每 250ms 看一次，变了才说；开好的时候人已经在验证了也接得上
struct Teller {
    /// 告诉 App；不是的话在终端里说
    app: bool,
    /// 停下来等人验证时才开的（`ask-…`）
    asked: bool,
    /// 设置里开着。关了的，画面只在轮到人的时候给：那时它是用来操作的
    on: bool,
    label: String,
    ws: String,
    web: String,
    /// App 知道的：None 是没有画面，里面是能不能操作
    view: Option<bool>,
    /// 终端里说过了：一行字收不回来，一次登录只说一次
    said: bool,
}

impl Teller {
    /// App 该知道的变了：新的样子
    fn view(&mut self, turn: Turn) -> Option<Option<bool>> {
        let hands = turn != Turn::Cca;
        let want = (self.on || hands).then_some(hands);
        (std::mem::replace(&mut self.view, want) != want).then_some(want)
    }

    /// 终端里该说的一行。等人验证时才开的，那一问已经说了在哪就不再说
    fn line(&mut self, turn: Turn) -> Option<String> {
        let (label, web) = (&self.label, &self.web);
        let line = match turn {
            _ if self.said => None,
            // 光标停在那一问的后面：另起一行
            Turn::PersonUntold => {
                Some(format!("\n• {label} 的实时画面开好了：在里面点按、输入就能完成验证，完成后回到这里按回车。{web}"))
            }
            _ if self.asked => None,
            _ => Some(format!("• {label} 的实时画面（cca 操作的时候只能看）：{web}")),
        }?;
        self.said = true;
        Some(line)
    }

    /// 说一句现在的样子（没变就不说）；在终端里头一次说的时候是 true
    fn tell(&mut self, turn: Turn) -> bool {
        if self.app {
            if let Some(view) = self.view(turn) {
                self.tell_app(view);
            }
            return false;
        }
        self.line(turn).inspect(|l| err!("{l}")).is_some()
    }

    fn tell_app(&self, view: Option<bool>) {
        match view {
            Some(true) => tell_screen(&self.label, dict! { "ws" => self.ws.as_str(), "web" => self.web.as_str(), "hands" => true }),
            Some(false) => tell_screen(&self.label, dict! { "ws" => self.ws.as_str(), "web" => self.web.as_str() }),
            None => tell_screen(&self.label, dict! {}),
        }
    }
}

/// 看不了的时候终端里该说的一行（None 是不用说；App 里总是说，它只留最后一条）。等人验证时才开的不说：前面说过了，或者是人自己关掉的，那一问
/// 说的就是在手机上完成。那一问前面说了「画面还在连」的要有下文，不然人会一直等着它
fn no_picture(asked: bool, turn: Turn, why: &str) -> Option<String> {
    match turn {
        Turn::PersonUntold => Some(format!("\n• 这次没有手机画面：{why}")), // 光标停在那一问的后面：另起一行
        _ if asked => None,
        _ => Some(format!("• 这次没有手机画面：{why}")),
    }
}

/// 告诉 App（`screen` 事件，PROTOCOL 4.1）：开着的带 ws、web（轮到人操作时还有 hands），看不了的带 why，都没有是现在没有画面（结束了，或者
/// 前面没看成、正再去看一次）
fn tell_screen(label: &str, more: Dict) {
    let ev = dict! { "v" => 1, "ev" => "screen", "label" => label };
    for (k, v) in more.items() {
        ev.set(k, v);
    }
    event(&ev);
}

type FileKey = (i64, i64, u64, u64);

/// 会话文件变没变（设备解析程序那一步会重新写它）
fn file_key(p: &str) -> Option<FileKey> {
    std::fs::metadata(p).ok().map(|m| (m.mtime(), m.mtime_nsec(), m.ino(), m.size()))
}

fn session_target(session_file: &str) -> Option<Target> {
    match load_quiet(session_file) {
        Some(V::Dict(d)) => Some(Target::from_dict(&d)).filter(|t| !t.device.is_empty()),
        _ => None,
    }
}

/// 在用户的浏览器里打开画面那一页：地址里有一次性凭证，经 stdin 交给 osascript，不进命令行
fn open_page(url: &str) {
    let _ = Proc::new(["osascript", "-"]).input(format!("open location \"{url}\"\n").into_bytes()).capture().timeout(10.0).run();
}

/// 起它的 cca 还在（不在了就停：取消、异常退出都不留下连接）
fn parent() -> i32 {
    // SAFETY: getppid 是无副作用的 POSIX 系统调用
    unsafe { libc::getppid() }
}

/// 手机给人看的名字
fn name_of(t: &Target) -> String {
    if t.label.is_empty() { &t.device } else { &t.label }.clone()
}

/// 这次的画面：哪台手机、它的上游（看不了的是为什么，给人看的半句）
struct Found {
    label: String,
    /// 照会话文件的哪一份找的。先照已经知道的地址找的是 None：会话文件写好了还要照它看一次
    key: Option<FileKey>,
    upstream: Result<Upstream, String>,
}

impl Found {
    fn at(t: &Target, key: Option<FileKey>) -> Found {
        let upstream = Upstream::of(t).ok_or_else(|| NO_HUB.to_string()).and_then(|u| probe(&u).map(|()| u));
        Found { label: name_of(t), key, upstream }
    }
}

/// 画面在哪：会话文件写好了照它。还没有的（`ios-resolve` 还在找），已经知道是哪台的先照那个（early：`peek`），人就能看着手机被准备好；
/// 那时看不了不算完、也不说：设备解析程序可能给出别的地址，也可能正要把 Hub 跑起来，等会话文件写好了再看一次，还看不了才是真的看不了。
/// None 是不用开了（alive：起它的 cca 还在；或者登录停了）
fn find_picture(session_file: &str, early: impl FnOnce() -> Option<Target>, alive: impl Fn() -> bool) -> Option<Found> {
    let (started, mut early) = (Instant::now(), Some(early));
    while alive() && started.elapsed() < MAX_LIFETIME {
        let key = file_key(session_file); // 先记下是哪一份再读：读的时候正好换了，开着以后还会照新的那一份再看
        if let Some(t) = session_target(session_file) {
            return Some(Found::at(&t, key));
        }
        if let Some(found) = early.take().and_then(|f| f()).map(|t| Found::at(&t, None)).filter(|f| f.upstream.is_ok()) {
            return Some(found);
        }
        signal::sleep(0.1).ok()?;
    }
    None
}

/// `ios-remote <会话文件> <输出环境文件> <app|open|link|ask-app|ask-link> [账号键]`：开着手机画面，一直到登录完了（起它的 cca 没了、会话文件
/// 删了、收到信号）。会话文件还没写好时等着它。开好了把网页的地址写进环境文件（bash 停下来等人验证时用），再告诉人（`Teller`）：app 是给 App
/// 发 `screen` 事件；open、link 是在终端里打出本机网页的链接，open 另外在浏览器里打开它。看不了时说为什么，退出码 1。
/// ask-…：停下来等人验证时才开的（设置里关了，或者前面没开成）。设置里关了的（`cca ios setup --screen off`）平时不开，这时照样开：画面是用来
/// 操作的
pub fn cmd_ios_remote(args: &[String]) -> R<()> {
    arity("ios-remote", args, 3, 4)?;
    let (session_file, env_out_file) = (args[0].as_str(), args[1].as_str());
    let (asked, how) = args[2].strip_prefix("ask-").map_or((false, args[2].as_str()), |how| (true, how));
    let on = screen_on(&cfg_load()?);
    if !asked && !on {
        return exit(1);
    }
    let ppid = parent();
    signal::raise_on(libc::SIGTERM, "Stop");
    signal::raise_on(libc::SIGHUP, "Stop");
    // App 里可能还写着前面那一次为什么看不了：又去看了，先收掉
    if let Some(t) = session_target(session_file).filter(|_| asked && how == "app") {
        tell_screen(&name_of(&t), dict! {});
    }
    let early = || Some(arg(args, 3, "")).filter(|k| !k.is_empty()).and_then(peek);
    let Some(Found { label, mut key, upstream }) = find_picture(session_file, early, || parent() == ppid) else {
        return exit(1);
    };
    let hands = format!("{session_file}{HANDS}");
    let upstream = match upstream {
        Ok(u) => u,
        Err(why) => {
            if signal::check().is_err() {
                return exit(1); // 登录已经完了，不用说
            }
            if how == "app" {
                tell_screen(&label, dict! { "why" => why.as_str() });
            } else if let Some(line) = no_picture(asked, Turn::now(&hands), &why) {
                err!("{line}");
            }
            return exit(1);
        }
    };

    let nonce = random_nonce_hex()?;
    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else {
        return exit(1);
    };
    let Ok(local_addr) = listener.local_addr() else {
        return exit(1);
    };
    let port = local_addr.port();
    let rws = format!("ws://127.0.0.1:{port}/ws/{nonce}");
    let rweb = format!("http://127.0.0.1:{port}/#{nonce}");
    let env_body = format!("rweb={}\n", sh_quote(&rweb));
    let tmp_file = format!("{env_out_file}.tmp");
    if fs::put(&tmp_file, env_body.as_bytes(), 0o600).is_err() || std::fs::rename(&tmp_file, env_out_file).is_err() {
        let _ = std::fs::remove_file(&tmp_file);
        return exit(1);
    }
    let mut teller =
        Teller { app: how == "app", asked, on, label: label.clone(), ws: rws, web: rweb.clone(), view: None, said: false };
    let bridge = Arc::new(Bridge {
        port,
        nonce,
        label,
        hands,
        upstream: Mutex::new((0, upstream)),
        over: AtomicBool::new(false),
        viewers: AtomicUsize::new(0),
        conns: AtomicUsize::new(0),
    });
    serve(listener, &bridge, || {
        let now = file_key(session_file);
        if parent() != ppid || now.is_none() && key.is_some() {
            return false;
        }
        if now != key {
            key = now;
            if let Some(u) = session_target(session_file).and_then(|t| Upstream::of(&t)) {
                // 先问一句看不看得了，经 SSH 要一两秒：在旁边问，别让看着的人等
                let b = Arc::clone(&bridge);
                std::thread::spawn(move || b.follow(u));
            }
        }
        if teller.tell(Turn::now(&bridge.hands)) && how == "open" {
            let page = rweb.clone();
            std::thread::spawn(move || open_page(&page));
        }
        true
    });
    if teller.view.is_some() {
        teller.tell_app(None);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::py::fs::TempDir;
    use std::sync::mpsc::{channel, Receiver, Sender};
    use std::thread;

    #[test]
    fn local_endpoint_discovery_prefers_hosted_devices_json_then_hub_token() {
        let tmp = std::env::temp_dir().join(format!("cca-ios-remote-ep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join(".config/swipt")).unwrap();
        std::fs::create_dir_all(tmp.join("custom-cfg/swipt")).unwrap();
        let home = tmp.to_str().unwrap();

        // 1) 非托管设备（devices.json 指向手机局域网 62078）→ 自动走本机 127.0.0.1:8923 + ~/.config/swipt/hub-token
        std::fs::write(tmp.join(".config/swipt/devices.json"), r#"{"iPhone-SE3-2": "http://phone-tok@192.0.2.22:62078"}"#).unwrap();
        std::fs::write(tmp.join(".config/swipt/hub-token"), "hub-secret-token\n").unwrap();

        let t1 = Target::from_dict(&dict! { "device" => "iPhone SE3-2" });
        let ep1 = resolve_local_endpoint(&t1, home).unwrap();
        assert_eq!(
            ep1,
            DirectEndpoint {
                host: "127.0.0.1".into(),
                port: 8923,
                path: "/devices/iPhone-SE3-2/remote".into(),
                token: "hub-secret-token".into(),
            }
        );

        // 2) Hub 无线托管设备（devices.json 已指向 /devices/<别名>）→ 直接复用该条目地址与令牌
        std::fs::write(
            tmp.join("custom-cfg/swipt/devices.json"),
            r#"{"iPhone-SE3-5": "http://hosted-tok@127.0.0.1:18923/devices/iPhone-SE3-5"}"#,
        )
        .unwrap();
        let t2 = Target::from_dict(&dict! {
            "device" => "iPhone-SE3-5",
            "config_home" => tmp.join("custom-cfg").to_str().unwrap(),
        });
        let ep2 = resolve_local_endpoint(&t2, home).unwrap();
        assert_eq!(
            ep2,
            DirectEndpoint {
                host: "127.0.0.1".into(),
                port: 18923,
                path: "/devices/iPhone-SE3-5/remote".into(),
                token: "hosted-tok".into(),
            }
        );

        // 3) 名字里有中文、空格：写进网址以前转义；登记的网址里已经转义过的不再转一遍
        let path = |c: &str| resolve_local_endpoint(&Target::from_dict(&dict! { "device" => c }), home).unwrap().path;
        assert_eq!(path(MING), format!("/devices/{MING_PATH}/remote"));
        assert_eq!(path("小明的 iPhone SE3-1"), "/devices/iPhone-SE3-1/remote");
        for wrote in [MING, MING_PATH] {
            let u = format!("http://t@127.0.0.1:18923/devices/{wrote}/");
            assert_eq!(parse_device_url_for_hub(&u).unwrap().path, format!("/devices/{MING_PATH}/remote"), "{u}");
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 名字里一个英文字母、数字都没有的手机，和它在网址里的样子
    const MING: &str = "小明的 手机";
    const MING_PATH: &str = "%E5%B0%8F%E6%98%8E%E7%9A%84%20%E6%89%8B%E6%9C%BA";

    /// 假的 Device Hub：只认 `iPhone-SE3-1`、「小明的 手机」（网址里转义好的）和这个令牌（和真的一样：令牌不对 401，不认识的手机 404，没要求
    /// 升级的 426）。升级了的先发 hello，收到的每条消息交给 log。一直开到测试进程完
    fn hub(token: &'static str, name: &'static str, log: Sender<String>) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        thread::spawn(move || {
            for s in l.incoming() {
                let (mut s, log) = (s.unwrap(), log.clone());
                thread::spawn(move || {
                    let (mut got, mut buf) = (Vec::new(), [0u8; 2048]);
                    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                        match s.read(&mut buf) {
                            Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
                            _ => return,
                        }
                    }
                    let req = String::from_utf8_lossy(&got).into_owned();
                    let mut plain =
                        |st: &str| s.write_all(format!("HTTP/1.1 {st}\r\nContent-Length: 0\r\n\r\n").as_bytes()).unwrap();
                    if !req.contains(&format!("Authorization: Bearer {token}\r\n")) {
                        return plain("401 Unauthorized");
                    }
                    if !["iPhone-SE3-1", MING_PATH]
                        .iter()
                        .any(|d| req.starts_with(&format!("GET /devices/{d}/remote HTTP/1.1\r\n")))
                    {
                        return plain("404 Not Found");
                    }
                    let Some(key) = req.lines().find_map(|l| l.strip_prefix("Sec-WebSocket-Key: ")) else {
                        return plain("426 Upgrade Required");
                    };
                    assert!(req.contains("Sec-WebSocket-Protocol: swipt-remote.1\r\n"), "{req}");
                    let head = format!(
                        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\nSec-WebSocket-Protocol: swipt-remote.1\r\n\r\n",
                        ws::accept(key.trim())
                    );
                    s.write_all(head.as_bytes()).unwrap();
                    s.write_all(&ws::frame(1, format!(r#"{{"type":"hello","name":"{name}"}}"#).as_bytes())).unwrap();
                    let mut got = Vec::new();
                    loop {
                        match s.read(&mut buf) {
                            Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
                            _ => return,
                        }
                        while let Some((_, body, n)) = ws::next_frame(&got).unwrap() {
                            let _ = log.send(String::from_utf8(body).unwrap());
                            got.drain(..n);
                        }
                    }
                });
            }
        });
        port
    }

    fn endpoint(port: u16, device: &str, token: &str) -> Upstream {
        let path = format!("/devices/{device}/remote");
        Upstream::Local(DirectEndpoint { host: "127.0.0.1".into(), port, path, token: token.into() })
    }

    /// 开着的桥：（它的端口、它、停它的开关、那条线程）
    fn bridge(dir: &str, up: Upstream) -> (u16, Arc<Bridge>, Arc<AtomicBool>, thread::JoinHandle<()>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let b = Arc::new(Bridge {
            port,
            nonce: "nonce1234567890abcdef".into(),
            label: "SE3-1 <Safari>".into(),
            hands: path::join(dir, "ios.json.hands"),
            upstream: Mutex::new((0, up)),
            over: AtomicBool::new(false),
            viewers: AtomicUsize::new(0),
            conns: AtomicUsize::new(0),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let (b2, stop2) = (Arc::clone(&b), Arc::clone(&stop));
        (port, b, stop, thread::spawn(move || serve(l, &b2, || !stop2.load(Ordering::SeqCst))))
    }

    fn get(port: u16, head: &str) -> String {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.write_all(format!("GET {head}\r\n\r\n").as_bytes()).unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).unwrap();
        out
    }

    /// 接上画面，等到 hello
    fn watch(port: u16) -> (TcpStream, String) {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let ask = format!(
            "GET /ws/nonce1234567890abcdef HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Protocol: swipt-remote.1\r\n\r\n"
        );
        c.write_all(ask.as_bytes()).unwrap();
        let (mut got, mut buf) = (String::new(), [0u8; 2048]);
        while !got.contains("\"hello\"") {
            let n = c.read(&mut buf).unwrap();
            assert!(n > 0, "断开了：{got}");
            got.push_str(&String::from_utf8_lossy(&buf[..n]));
        }
        assert!(got.starts_with("HTTP/1.1 101 Switching Protocols\r\n"), "{got}");
        (c, got)
    }

    fn next(log: &Receiver<String>) -> String {
        log.recv_timeout(Duration::from_secs(10)).expect("该到上游的没到")
    }

    #[test]
    fn the_page_and_the_picture_need_the_nonce_and_never_show_the_hub_token() {
        let d = TempDir::new().unwrap();
        let (tx, _rx) = channel();
        let (port, _b, stop, t) = bridge(&d.path, endpoint(hub("hub-999", "iPhone SE3-1", tx), "iPhone-SE3-1", "hub-999"));
        let page = get(port, "/ HTTP/1.1\r\nHost: 127.0.0.1");
        assert!(page.starts_with("HTTP/1.1 200 OK\r\n") && page.contains("SE3-1 &lt;Safari&gt;"), "{page}");
        assert!(!page.contains("hub-999") && !page.contains("nonce1234567890abcdef"));
        let up = "Host: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==";
        assert!(get(port, &format!("/ws/wrongnonce HTTP/1.1\r\n{up}")).starts_with("HTTP/1.1 403 Forbidden\r\n"));
        let evil = get(port, &format!("/ws/nonce1234567890abcdef HTTP/1.1\r\nOrigin: https://evil.example\r\n{up}"));
        assert!(evil.starts_with("HTTP/1.1 403 Forbidden\r\n"), "{evil}");
        assert!(get(port, "/state/wrong HTTP/1.1").starts_with("HTTP/1.1 403 "));
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
    }

    /// cca 操作的时候只能看：点按、按键、打字、解锁都到不了手机（要一帧完整画面的到得了）；轮到人时都过；交还给 cca 时还按着的替他松开
    #[test]
    fn only_a_person_whose_turn_it_is_can_touch_the_phone() {
        let d = TempDir::new().unwrap();
        let (tx, log) = channel();
        let (port, b, stop, t) = bridge(&d.path, endpoint(hub("hub-999", "iPhone SE3-1", tx), "iPhone-SE3-1", "hub-999"));
        let state = || get(port, "/state/nonce1234567890abcdef HTTP/1.1").ends_with(r#"{"hands": true}"#);
        let (mut c, _) = watch(port);
        let (mut two, _) = watch(port);
        let mut say = |s: &str| c.write_all(&client_frame(1, s.as_bytes())).unwrap();
        assert!(!state());
        say(r#"{"type":"touch","points":[{"x":0.5,"y":0.5}]}"#);
        say(r#"{"type":"text","text":"x"}"#);
        say(r#"{"type":"unlock"}"#);
        say(r#"{"type":"button","name":"home","down":true}"#);
        say(r#"{"type":"key","combo":"return"}"#);
        say("not json");
        say(r#"{"type":"keyframe"}"#);
        assert_eq!(next(&log), r#"{"type":"keyframe"}"#, "前面的都拦下了");
        std::fs::write(&b.hands, "").unwrap();
        assert!(state());
        say(r#"{"type":"touch","points":[{"x":0.5,"y":0.5}]}"#);
        say(r#"{"type":"button","name":"home","down":true}"#);
        assert_eq!(next(&log), r#"{"type":"touch","points":[{"x":0.5,"y":0.5}]}"#);
        assert_eq!(next(&log), r#"{"type":"button","name":"home","down":true}"#);
        std::fs::remove_file(&b.hands).unwrap();
        assert_eq!(next(&log), r#"{"type": "touch", "points": []}"#, "手指替他松开");
        assert_eq!(next(&log), r#"{"type": "button", "name": "home", "down": false}"#);
        say(r#"{"type":"touch","points":[{"x":0.1,"y":0.1}]}"#);
        say(r#"{"type":"touch","points":[]}"#);
        assert_eq!(next(&log), r#"{"type":"touch","points":[]}"#, "松手的总让过");
        // 两个人同时看，各看各的
        two.write_all(&client_frame(1, br#"{"type":"keyframe"}"#)).unwrap();
        assert_eq!(next(&log), r#"{"type":"keyframe"}"#);
        assert_eq!(b.viewers.load(Ordering::SeqCst), 2);
        // 没加掩码的帧：断开这一个
        c.write_all(&ws::frame(1, b"{}")).unwrap();
        assert_eq!(c.read(&mut [0u8; 16]).unwrap_or(0), 0);
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        assert_eq!(b.viewers.load(Ordering::SeqCst), 0, "停下来以前都断开了");
    }

    /// 按着的时候断开了（看的人走了；刚交还给 cca、登录就完了，还没轮到看一眼）：先替他松开再断开上游
    #[test]
    fn lets_go_before_it_leaves() {
        let d = TempDir::new().unwrap();
        let (tx, log) = channel();
        let (port, b, stop, t) = bridge(&d.path, endpoint(hub("hub-999", "iPhone SE3-1", tx), "iPhone-SE3-1", "hub-999"));
        std::fs::write(&b.hands, "").unwrap();
        let (mut one, _) = watch(port);
        let (mut two, _) = watch(port);
        one.write_all(&client_frame(1, br#"{"type":"button","name":"power","down":true}"#)).unwrap();
        assert_eq!(next(&log), r#"{"type":"button","name":"power","down":true}"#);
        drop(one);
        assert_eq!(next(&log), r#"{"type": "button", "name": "power", "down": false}"#, "看的人走了");
        two.write_all(&client_frame(1, br#"{"type":"button","name":"home","down":true}"#)).unwrap();
        assert_eq!(next(&log), r#"{"type":"button","name":"home","down":true}"#);
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        assert_eq!(next(&log), r#"{"type": "button", "name": "home", "down": false}"#, "登录完了");
    }

    /// 设备解析程序给了别的地址：看着的断开，再连就是新的
    #[test]
    fn moves_to_the_new_upstream() {
        let d = TempDir::new().unwrap();
        let (tx, _rx) = channel();
        let (one, two) = (hub("t1", "one", tx.clone()), hub("t2", "two", tx));
        let (port, b, stop, t) = bridge(&d.path, endpoint(one, "iPhone-SE3-1", "t1"));
        let (mut c, hello) = watch(port);
        assert!(hello.contains(r#""name":"one""#), "{hello}");
        b.follow(endpoint(one, "iPhone-SE3-1", "t1")); // 一样的
        b.follow(endpoint(two, "iPhone-SE3-1", "old")); // 那边看不了（令牌不对）：接着看得了的用
        assert_eq!(b.upstream().0, 0);
        c.write_all(&client_frame(9, b"still here")).unwrap();
        b.follow(endpoint(two, "iPhone-SE3-1", "t2"));
        assert_eq!(c.read(&mut [0u8; 64]).unwrap_or(0), 0, "换了上游：断开");
        assert!(watch(port).1.contains(r#""name":"two""#));
        assert_eq!(b.upstream().0, 1);
        stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
    }

    #[test]
    fn asks_first_whether_there_is_a_picture() {
        let (tx, _rx) = channel();
        let port = hub("hub-999", "iPhone SE3-1", tx);
        assert_eq!(probe(&endpoint(port, "iPhone-SE3-1", "hub-999")), Ok(()));
        assert!(probe(&endpoint(port, "iPhone-SE3-1", "old")).unwrap_err().contains("不认令牌"));
        assert!(probe(&endpoint(port, "iPhone-SE3-2", "hub-999")).unwrap_err().contains("里没有这台手机"));
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let why = probe(&endpoint(closed, "iPhone-SE3-1", "hub-999")).unwrap_err();
        assert_eq!(why, NO_HUB);
        assert_eq!(probe(&endpoint(port, MING_PATH, "hub-999")), Ok(()));
    }

    /// 先照已经知道的地址看、看不了的不算完：等会话文件（设备解析程序准备好了）再看一次；看得了的马上就用，不等
    #[test]
    fn a_failed_early_look_is_not_the_last_word() {
        let d = TempDir::new().unwrap();
        let (tx, _rx) = channel();
        let good = hub("hub-999", "iPhone SE3-1", tx);
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let (session, token) = (path::join(&d.path, "ios.json"), path::join(&d.path, "hub-token"));
        std::fs::write(&token, "hub-999").unwrap();
        let doc = |port: u16| {
            // 配置目录写临时的那个：不看这台机器真的 ~/.config
            let d = dict! { "device" => "iPhone SE3-1", "label" => "一号", "config_home" => d.path.as_str(),
            "hub_port" => i64::from(port), "hub_token_file" => token.as_str() };
            json::dumps(&V::Dict(d), json::LINE)
        };
        let early = |port: u16| {
            let text = doc(port);
            move || Some(Target::from_dict(&json::loads(&text).unwrap().as_dict().unwrap()))
        };
        let later = |port: u16| {
            let (session, text) = (session.clone(), doc(port));
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(300));
                std::fs::write(format!("{session}.tmp"), text).unwrap();
                std::fs::rename(format!("{session}.tmp"), session).unwrap();
            })
        };
        let port_of = |f: &Found| match &f.upstream {
            Ok(Upstream::Local(ep)) => ep.port,
            other => panic!("{other:?}"),
        };

        // 先知道的看得了：不等会话文件；开着以后还要照它看一次（key 是 None）
        let f = find_picture(&session, early(good), || true).unwrap();
        assert_eq!((port_of(&f), f.key, f.label.as_str()), (good, None, "一号"));
        // 看不了：等到会话文件里的那个
        let t = later(good);
        let f = find_picture(&session, early(closed), || true).unwrap();
        t.join().unwrap();
        assert_eq!((port_of(&f), f.key), (good, file_key(&session)));
        // 会话文件已经在了：只照它，先知道的不看
        assert_eq!(port_of(&find_picture(&session, || panic!("不用看"), || true).unwrap()), good);
        // 两个都看不了：这才说为什么
        std::fs::remove_file(&session).unwrap();
        let t = later(closed);
        assert_eq!(find_picture(&session, early(closed), || true).unwrap().upstream, Err(NO_HUB.to_string()));
        t.join().unwrap();
        // 不知道是哪台、登录也没了
        std::fs::remove_file(&session).unwrap();
        assert!(find_picture(&session, || None, || false).is_none());
    }

    fn teller(app: bool, asked: bool, on: bool) -> Teller {
        let (label, ws, web) = ("一号".into(), "ws://x".into(), "http://x".into());
        Teller { app, asked, on, label, ws, web, view: None, said: false }
    }

    /// App：开着的一直给看，轮到人时能操作；设置里关了的只在轮到人的时候给。没变就不说。画面什么时候开好都一样：头一次看的时候人已经在
    /// 验证了，开出来就能操作
    #[test]
    fn the_app_always_knows_whose_turn_it_is() {
        use Turn::{Cca, Person, PersonUntold};
        for (on, turns, want) in [
            (true, vec![Cca, Cca, Person, Person, Cca], vec![Some(Some(false)), None, Some(Some(true)), None, Some(Some(false))]),
            (true, vec![PersonUntold, Cca], vec![Some(Some(true)), Some(Some(false))]),
            (false, vec![Cca, Person, Cca, Person], vec![None, Some(Some(true)), Some(None), Some(Some(true))]),
            (false, vec![PersonUntold, PersonUntold, Cca], vec![Some(Some(true)), None, Some(None)]),
        ] {
            let mut t = teller(true, !on, on);
            assert_eq!(turns.iter().map(|x| t.view(*x)).collect::<Vec<_>>(), want, "{on} {turns:?}");
        }
    }

    /// 终端里：一次登录只说一次。等人验证时才开的，那一问说了在哪就不说；问的时候还没开好的，开好了补上
    #[test]
    fn the_terminal_is_told_once_where_the_picture_is() {
        use Turn::{Cca, Person, PersonUntold};
        for (asked, turns, want) in [
            (false, vec![Cca, Person, PersonUntold], vec!["• 一号 的实时画面（cca 操作的时候只能看）：http://x", "", ""]),
            (true, vec![Cca, Person, Cca, Person], vec!["", "", "", ""]),
            (
                true,
                vec![Cca, PersonUntold, PersonUntold],
                vec!["", "\n• 一号 的实时画面开好了：在里面点按、输入就能完成验证，完成后回到这里按回车。http://x", ""],
            ),
        ] {
            let mut t = teller(false, asked, !asked);
            let got: Vec<String> = turns.iter().map(|x| t.line(*x).unwrap_or_default()).collect();
            assert_eq!(got, want, "{asked} {turns:?}");
        }
        // 看不了的：说为什么。等人验证时才开的，只有那一问说了「画面还在连」才说
        assert_eq!(no_picture(false, Cca, "没有 Hub").as_deref(), Some("• 这次没有手机画面：没有 Hub"));
        assert_eq!((no_picture(true, Cca, "没有 Hub"), no_picture(true, Person, "没有 Hub")), (None, None));
        for asked in [false, true] {
            assert_eq!(no_picture(asked, PersonUntold, "没有 Hub").as_deref(), Some("\n• 这次没有手机画面：没有 Hub"));
        }
        let d = TempDir::new().unwrap();
        let f = path::join(&d.path, "ios.json.hands");
        assert_eq!(Turn::now(&f), Cca);
        std::fs::write(&f, "").unwrap();
        assert_eq!(Turn::now(&f), Person);
        std::fs::write(&f, "late").unwrap();
        assert_eq!(Turn::now(&f), PersonUntold);
    }

    /// 控机那一头的 perl：照控机上的令牌文件问 Hub，一句话的结果带回来；令牌不带回来
    #[test]
    fn the_control_mac_answers_the_probe() {
        let perl = "/usr/bin/perl";
        if !Proc::new([perl, "-MJSON::PP", "-MIO::Socket::INET", "-e", "1"]).capture().run().is_ok_and(|d| d.rc == 0) {
            return;
        }
        let d = TempDir::new().unwrap();
        let (tx, _rx) = channel();
        let port = hub("hub-999", "iPhone SE3-1", tx);
        let home = path::join(&d.path, "主 目录");
        let at = |device: &str, port: u16, config_home: &str, hub_token_file: &str| {
            let ep = SshEndpoint {
                ssh: "ops@192.0.2.10".into(),
                ssh_key: String::new(),
                device: device.into(),
                hub_device: String::new(),
                config_home: config_home.into(),
                hub_port: port,
                hub_token_file: hub_token_file.into(),
            };
            let env = vec![("HOME".to_string(), home.clone()), ("PATH".to_string(), "/usr/bin:/bin".to_string())];
            let cmd = format!("exec {perl} -e {}", sh_quote(REMOTE_PERL_BRIDGE));
            Proc::new(["/bin/sh", "-c", cmd.as_str()])
                .env(env)
                .input(ep.hello("", true).into_bytes())
                .capture()
                .run()
                .unwrap()
                .out()
        };
        let ask = |device: &str, port: u16| at(device, port, "", "~/hub-token");
        std::fs::create_dir(&home).unwrap();
        assert!(ask("iPhone SE3-1", port).starts_with("HTTP/1.1 404 "), "还没有令牌文件");
        std::fs::write(path::join(&home, "hub-token"), "hub-999\n").unwrap();
        let ok = ask("iPhone SE3-1", port);
        assert!(ok.starts_with("HTTP/1.1 426 ") && !ok.contains("hub-999"), "{ok}");
        assert!(ask("iPhone-SE3-2", port).starts_with("HTTP/1.1 404 "));
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let off = ask("iPhone-SE3-1", closed);
        assert!(off.starts_with("HTTP/1.1 502 "), "{off:?}");

        // 中文的：手机的名字，令牌文件、配置目录（写全的、`~/` 的），登记的网址（原样的、转义过的）
        let cfg = path::join(&home, "配置 é/swipt");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(path::join(&cfg, "hub-token"), "hub-999\n").unwrap();
        std::fs::write(path::join(&home, "令牌 é"), "hub-999\n").unwrap();
        let full = path::join(&home, "配置 é");
        for (dir, tok) in [("", "~/hub-token"), ("", "~/令牌 é"), ("~/配置 é", ""), (&full, "")] {
            assert!(at(MING, port, dir, tok).starts_with("HTTP/1.1 426 "), "{dir:?} {tok:?}");
        }
        assert!(at(MING, port, "", "~/没有的").contains("/主 目录/没有的"));
        for wrote in [MING, MING_PATH] {
            let doc = format!(r#"{{"{MING}": "http://hub-999@127.0.0.1:{port}/devices/{wrote}"}}"#);
            std::fs::write(path::join(&cfg, "devices.json"), doc).unwrap();
            assert!(at(MING, closed, "~/配置 é", "~/没有的").starts_with("HTTP/1.1 426 "), "{wrote}");
        }
    }

    /// 分成几帧、一帧分几次到的：能过的一个字节不变
    #[test]
    fn frames_are_judged_whole() {
        let mut v = Viewer::default();
        let long = format!(r#"{{"type":"text","text":"{}"}}"#, "x".repeat(300));
        let whole = client_frame(1, long.as_bytes());
        assert_eq!(v.take(&whole[..5], true), Some(Vec::new()));
        assert_eq!(v.take(&whole[5..], true), Some(whole.clone()));
        assert_eq!(v.take(&whole, false), Some(Vec::new()));
        // 没说完的一条（FIN = 0）和接着的一帧：一起过、一起拦；中间的 ping 总过
        let (mut a, z, ping) =
            (client_frame(1, &long.as_bytes()[..100]), client_frame(0, &long.as_bytes()[100..]), client_frame(9, b"p"));
        a[0] &= 0x7f;
        let all = [a, ping.clone(), z].concat();
        assert_eq!(v.take(&all, true), Some(all.clone()));
        assert_eq!(v.take(&all, false), Some(ping));
        assert_eq!(v.take(&ws::frame(1, b"{}"), true), None, "没加掩码");
        assert!(v.let_go().is_empty(), "没有按着的");
    }
}
