//! 浏览器服务的授权网关（`cca-core commercial-server`，docs/dev/browser.md「套餐」「授权网关」）：
//! - 一个 Team 现在是哪一档，只看账本（`ledger.rs`）：买过的照时间推出来。各个接口每次都回查，递上来的凭证只用来认是哪个 Team、
//!   是不是这里签的，过期的也认——到期、退款当场按免费版算，续上马上恢复。账本里没有它买过什么（换了服务器、账本丢了）时，认它手里没到期的付费凭证。
//! - 免费版不用注册：`POST /v1/team/activate` 用 Team 的密钥登记，一个 IP 一天只给开这么多个新的（`--free-per-ip`）。付费的用激活码
//!   （`--codes-file`，`/v1/billing/redeem`），或者维护者直签（`--owner-pubkey`，`/v1/billing/owner-*`：60 秒有效、用一次就销毁的随机挑战，两层签名）。
//! - 启用了哪些账号记成匿名的 pid（名册）：个数照套餐；免费版移出的名额过 `--swap-cooldown` 秒才空出来。设备都不限。
//!   云端备份存得上谁的照账本里最新的那一份；设备手里的是换下来的，`--roster-grace` 秒里都认。
//! - 没有邮箱、没有账号名、没有密钥；云端备份是端到端加密的 `CCAB` 密文，网关解不开。
//! - 浏览器的授权（`POST /v1/browser/license`）：给启用着的账号的一份配置签一小份，CCA-Chromium 打开以前自己验，以后不用联网。一个名额 30 天里
//!   最多给 5 份新的配置。安装包的清单里写着 `"license": 1` 的要 cca 写得出这一版授权，写不出的回 426。
//! - 在线付款（`pay.rs`，给了 `--stripe-key-file` 才有）：开 Stripe 的付款页，付没付、退没退都去问它，记进同一本账。
//! - 安装包和云端备份存 Cloudflare R2（纯 Rust 的 `rustls` + AWS SigV4）：`POST /v1/kernel/resolve` 读桶里的 `latest/release-manifest.json`
//!   （兼容 `kernels/release.json`，内存里放 60 秒），给一个 5 分钟有效的下载地址；`/v1/vault/*` 读写 `vault/<tid>/<pid>/*`，
//!   放在另一个桶里（`--vault-bucket`）：放安装包的桶可能是公开的。
//! - 遵守 `cli/src/server/` 的铁律：无 `unwrap` / `expect` / `panic!` / 下标切片，共享状态绝不存带 `Rc` 的 `py::obj::V`。

mod caller;
mod ledger;
mod pay;
mod site;

use self::ledger::{standing, Full, Held, Ledger, Purchase, Refused, Standing};
use super::acme::lines::Lines;
use super::acme::roots;
use super::http::{self, Conn, DeadlineStream, Head, Method, Reader, Request};
use super::push::take;
use super::{tls, x509, TS_WINDOW};
use crate::cmd::browser::license::License;
use crate::cmd::browser::pack::{peek_kdf, PackKdf};
use crate::cmd::hub::hex32;
use crate::cmd::team::commercial::{
    dev_id_ok, hex64_ok, load_ed25519_keypair, owner_grant_payload_without_ns, verify_admins_pure, verify_hybrid_sig, MemberSeat,
    PlanGrant, ProfileRoster, ABS_VAULT_MAX_BYTES, FREE_SWAP_COOLDOWN_SECS, NS_OWNER, NS_REQ,
};
use crate::cmd::team::doc::{root_line, team_id};
use crate::cmd::team::plans::{label_of, mb_text, paid_ids, paid_plan, Quota, FREE};
use crate::py::base64::{b64decode, b64encode};
use crate::py::fail::os_error_text;
use crate::py::hash::{compare_digest, hmac_sha256, sha256, sha256_hex, to_hex};
use crate::py::json;
use crate::py::obj::{str_list, Dict, List, V};
use crate::py::rand::{token_hex, urandom};
use crate::py::time::{self, gmtime, monotonic};
use crate::py::{path, text, R};
use ring::signature::Ed25519KeyPair;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::CertificateDer;
use rustls::{ClientConfig, ServerConfig};
use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, ToSocketAddrs};
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const CONNS: usize = 64;
const CONN_DEADLINE: Duration = Duration::from_secs(45);
const HANDSHAKE: Duration = Duration::from_secs(5);
const PER_OP: Duration = Duration::from_secs(20);
const R2_TIMEOUT: Duration = Duration::from_secs(25);
const R2_MAX_LINE: usize = 65536;
const R2_MAX_HEADERS: usize = 100;
const R2_MANIFEST_CACHE_TTL: i64 = 60;
const JSON_BODY_MAX: usize = 64 * 1024;
const IP_BURST: f64 = 120.0;
const IP_GAP: f64 = 0.2;
const OWNER_CHALLENGE_TTL: i64 = 60;
const OWNER_GRANT_TTL: i64 = 10 * 365 * 86400;
const PRESIGN_TTL: i64 = 300;
/// 免费版的凭证签多久：它只用来认是哪个 Team，到不到期都照账本（4.1.0-beta.4 及以前的 cca 会说它到期）
const GRANT_FREE_TTL: i64 = 365 * 86400;
/// 激活码没写 `ttl` 时是多久
const CODE_TTL: i64 = 365 * 86400;
/// 一个 IP 一天最多开几个新的免费 Team
const FREE_PER_IP: u32 = 50;
/// 换下来的名册，设备手里还有的再认多久（[`ledger::Roster::takes`]）：关了几天的电脑，打开就取得回来、存得上
const ROSTER_GRACE: i64 = 7 * 86400;
const DEFAULT_LISTEN: &str = "0.0.0.0:18470";

const USAGE: &str = "usage: cca-core commercial-server [-h] [--cert CERT] [--key KEY] [--behind-proxy] [--print-pin] \
[--signing-key FILE] [--print-pubkey] [--owner-pubkey PUBKEY_OR_FILE] [--data-dir DIR] [--listen ADDR:PORT] \
[--public-url URL] [--kernel-dir DIR] [--r2-endpoint HOST[:PORT]] [--r2-bucket BUCKET] [--vault-bucket BUCKET] \
[--r2-access-key-file FILE] [--r2-secret-key-file FILE] [--r2-ca-cert FILE] [--codes-file FILE] [--free-per-ip N] \
[--swap-cooldown SECS] [--roster-grace SECS] [--stripe-key-file FILE] [--stripe-test] [--stripe-endpoint URL] \
[--stripe-ca-cert FILE] [--pay-every SECS] [--site-file FILE] [--port-file FILE]";

#[derive(Clone, Debug)]
struct Args {
    cert: String,
    key: String,
    behind_proxy: bool,
    print_pin: bool,
    signing_key: String,
    print_pubkey: bool,
    owner_pubkey: String,
    data_dir: String,
    listen: String,
    public_url: String,
    kernel_dir: Option<String>,
    r2_endpoint: Option<String>,
    r2_bucket: Option<String>,
    /// 云端备份放在哪个桶（不写和安装包同一个）
    vault_bucket: Option<String>,
    r2_access_key_file: Option<String>,
    r2_secret_key_file: Option<String>,
    r2_ca_cert: Option<String>,
    codes_file: Option<String>,
    free_per_ip: u32,
    swap_cooldown: i64,
    /// 换下来的名册再认多少秒；0 是换了就不认
    roster_grace: i64,
    /// Stripe 的密钥在哪个文件里（没给就没有在线付款）
    stripe_key_file: Option<String>,
    stripe_test: bool,
    stripe_endpoint: String,
    stripe_ca_cert: Option<String>,
    /// 后台多少秒和 Stripe 对一遍
    pay_every: u64,
    /// 谁在卖：给了才有套餐、条款那几页（site.rs）
    site_file: Option<String>,
    port_file: Option<String>,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            cert: String::new(),
            key: String::new(),
            behind_proxy: false,
            print_pin: false,
            signing_key: String::new(),
            print_pubkey: false,
            owner_pubkey: String::new(),
            data_dir: String::new(),
            listen: DEFAULT_LISTEN.into(),
            public_url: String::new(),
            kernel_dir: None,
            r2_endpoint: None,
            r2_bucket: None,
            vault_bucket: None,
            r2_access_key_file: None,
            r2_secret_key_file: None,
            r2_ca_cert: None,
            codes_file: None,
            free_per_ip: FREE_PER_IP,
            swap_cooldown: FREE_SWAP_COOLDOWN_SECS,
            roster_grace: ROSTER_GRACE,
            stripe_key_file: None,
            stripe_test: false,
            stripe_endpoint: pay::STRIPE.into(),
            stripe_ca_cert: None,
            pay_every: pay::EVERY,
            site_file: None,
            port_file: None,
        }
    }
}

enum Stop {
    Help,
    Usage(String),
}

fn parse_args(argv: &[String]) -> Result<Args, Stop> {
    let mut a = Args::default();
    let mut it = argv.iter();
    while let Some(arg) = it.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (arg.as_str(), None),
        };
        match name {
            "-h" | "--help" => return Err(Stop::Help),
            "--print-pin" => a.print_pin = true,
            "--print-pubkey" => a.print_pubkey = true,
            "--behind-proxy" => a.behind_proxy = true,
            "--stripe-test" => a.stripe_test = true,
            "--cert"
            | "--key"
            | "--signing-key"
            | "--owner-pubkey"
            | "--data-dir"
            | "--listen"
            | "--public-url"
            | "--kernel-dir"
            | "--r2-endpoint"
            | "--r2-bucket"
            | "--vault-bucket"
            | "--r2-access-key-file"
            | "--r2-secret-key-file"
            | "--r2-ca-cert"
            | "--codes-file"
            | "--otp-log"
            | "--free-per-ip"
            | "--swap-cooldown"
            | "--roster-grace"
            | "--stripe-key-file"
            | "--stripe-endpoint"
            | "--stripe-ca-cert"
            | "--pay-every"
            | "--site-file"
            | "--port-file" => {
                let val = match inline {
                    Some(v) => v,
                    None => it.next().cloned().ok_or_else(|| Stop::Usage(format!("argument {name}: expected one argument")))?,
                };
                match name {
                    "--cert" => a.cert = val,
                    "--key" => a.key = val,
                    "--signing-key" => a.signing_key = val,
                    "--owner-pubkey" => a.owner_pubkey = val,
                    "--data-dir" => a.data_dir = val,
                    "--listen" => a.listen = val,
                    "--public-url" => a.public_url = val.trim_end_matches('/').to_string(),
                    "--kernel-dir" => a.kernel_dir = Some(val).filter(|s| !s.is_empty()),
                    "--r2-endpoint" => a.r2_endpoint = Some(val).filter(|s| !s.is_empty()),
                    "--r2-bucket" => a.r2_bucket = Some(val).filter(|s| !s.is_empty()),
                    "--vault-bucket" => a.vault_bucket = Some(val).filter(|s| !s.is_empty()),
                    "--r2-access-key-file" => a.r2_access_key_file = Some(val).filter(|s| !s.is_empty()),
                    "--r2-secret-key-file" => a.r2_secret_key_file = Some(val).filter(|s| !s.is_empty()),
                    "--r2-ca-cert" => a.r2_ca_cert = Some(val).filter(|s| !s.is_empty()),
                    "--codes-file" => a.codes_file = Some(val).filter(|s| !s.is_empty()),
                    // 4.1.0-beta.4 及以前记邮箱验证码的：不用邮箱了，以前写好的启动命令照样起得来
                    "--otp-log" => {}
                    "--free-per-ip" => {
                        a.free_per_ip =
                            val.parse::<u32>().map_err(|_| Stop::Usage(format!("--free-per-ip 要是不小于 0 的整数：{val}")))?;
                    }
                    "--swap-cooldown" | "--roster-grace" => {
                        let secs = val
                            .parse::<i64>()
                            .ok()
                            .filter(|&n| (0..=365 * 86400).contains(&n))
                            .ok_or_else(|| Stop::Usage(format!("{name} 要是非负秒数：{val}")))?;
                        if name == "--roster-grace" {
                            a.roster_grace = secs;
                        } else {
                            a.swap_cooldown = secs;
                        }
                    }
                    "--stripe-key-file" => a.stripe_key_file = Some(val).filter(|s| !s.is_empty()),
                    "--stripe-endpoint" => a.stripe_endpoint = val,
                    "--site-file" => a.site_file = Some(val).filter(|s| !s.is_empty()),
                    "--stripe-ca-cert" => a.stripe_ca_cert = Some(val).filter(|s| !s.is_empty()),
                    "--pay-every" => {
                        a.pay_every = val
                            .parse::<u64>()
                            .ok()
                            .filter(|n| (1..=86400).contains(n))
                            .ok_or_else(|| Stop::Usage(format!("--pay-every 要是 1 到 86400 的秒数：{val}")))?;
                    }
                    _ => a.port_file = Some(val).filter(|s| !s.is_empty()),
                }
            }
            _ => return Err(Stop::Usage(format!("unrecognized arguments: {arg}"))),
        }
    }
    if a.print_pin {
        if a.cert.is_empty() {
            return Err(Stop::Usage("要给 --cert".into()));
        }
        return Ok(a);
    }
    if a.signing_key.is_empty() {
        return Err(Stop::Usage("要给 --signing-key".into()));
    }
    if a.print_pubkey {
        return Ok(a);
    }
    if a.data_dir.is_empty() {
        return Err(Stop::Usage("要给 --data-dir".into()));
    }
    if !a.behind_proxy && (a.cert.is_empty() || a.key.is_empty()) {
        return Err(Stop::Usage("要给 --cert 和 --key（或在反向代理后用 --behind-proxy）".into()));
    }
    if listen_addr(&a.listen).is_none() {
        return Err(Stop::Usage(format!("--listen 要写成 地址:端口：{}", a.listen)));
    }
    Ok(a)
}

fn listen_addr(given: &str) -> Option<(String, u16)> {
    let (host, port) = given.rsplit_once(':')?;
    let host = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    Some((if host.is_empty() { "0.0.0.0" } else { host }.to_string(), port.parse().ok()?))
}

fn pin_of(cert: &str) -> Result<String, String> {
    let pem = std::fs::read(cert).map_err(|e| format!("{cert} 读不了（{}）", os_error_text(&e)))?;
    let first = CertificateDer::pem_slice_iter(&pem).next().and_then(Result::ok).ok_or_else(|| format!("{cert} 里没有证书"))?;
    let spki = x509::cert_spki(first.as_ref()).ok_or_else(|| format!("{cert} 里的证书看不懂"))?;
    Ok(format!("sha256//{}", b64encode(&sha256(&spki))))
}

#[derive(Clone)]
struct R2Config {
    /// HTTP `Host` 头与预签名 URL 主机段（443 端口省去 `:443`，自定义测试端口保留 `host:port`）
    host_header: String,
    /// TCP 连接主机与 TLS SNI 名字（IPv6 去方括号）
    connect_host: String,
    connect_port: u16,
    bucket: String,
    access_key: String,
    secret_key: String,
    tls_config: Arc<ClientConfig>,
    /// 自定义 `--r2-ca-cert`（沙箱测试本地 TLS FakeR2）时附给客户端的预签名 URL 钉住公钥指纹
    url_pins: Vec<String>,
}

#[derive(Clone)]
struct OwnerChallenge {
    challenge: String,
    tid: String,
    root: String,
    exp: i64,
}

#[derive(Clone)]
struct VaultVersionMeta {
    version: String,
    at: i64,
    size: u64,
    dev: String,
    /// 用完浏览器自动存的
    auto: bool,
}

/// 正在改一个账号的云端备份（目录读了再写）：离开作用域时让给下一个
struct VaultTurn<'a> {
    srv: &'a Server,
    slot: String,
}

impl Drop for VaultTurn<'_> {
    fn drop(&mut self) {
        self.srv.vault_busy.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.slot);
        self.srv.vault_free.notify_all();
    }
}

/// 自动存的同一台设备一天里（UTC）只留最后一份，别的份数留给以前的和手动存的：新的这一份换掉那一份吗
fn replaces(old: &VaultVersionMeta, dev: &str, auto: bool, now_s: i64) -> bool {
    auto && old.auto && old.dev == dev && old.at.div_euclid(86400) == now_s.div_euclid(86400)
}

/// 激活码的名单（`--codes-file`）：`{码: {"plan", "ttl"?, "max_profiles"?, "vault_versions"?, "vault_max_bytes"?, "revoked"?}}`。每次用到时现读，
/// 加了码、退了款不用重启
struct Codes(Dict);

impl Codes {
    /// 退了款的：当没买过
    fn revoked(&self, code: &str) -> bool {
        !code.is_empty() && self.0.dict(code).is_some_and(|r| r.truthy("revoked"))
    }

    /// 这个码能换什么（没写数的用那一档的默认值）；没有这个码是 None
    fn purchase(&self, code: &str, now_s: i64) -> Option<Purchase> {
        let row = self.0.dict(code).filter(|_| !code.is_empty())?;
        let plan = paid_plan(row.str("plan")?.trim())?;
        let int = |k: &str, default: i64| row.get(k).and_then(|x| x.as_int()).unwrap_or(default);
        let quota = Quota {
            profiles: int("max_profiles", plan.profiles),
            versions: int("vault_versions", plan.versions),
            vault_bytes: int("vault_max_bytes", plan.vault_bytes),
        };
        Some(Purchase {
            code: code.to_string(),
            plan: plan.id.to_string(),
            quota: quota.clamped(),
            at: now_s,
            secs: int("ttl", CODE_TTL).clamp(60, 100 * 365 * 86400),
            void: false,
        })
    }
}

#[derive(Default)]
struct CommercialState {
    ledger: Ledger,
    /// 内存里的 60 秒一次性维护者非对称签名挑战（首次查询即原子销毁，绝不落盘）
    owner_challenges: HashMap<String, OwnerChallenge>,
    /// 防重放 nonce 缓存 `nonce -> exp`
    nonces: HashMap<String, i64>,
    /// 今天是第几天、各个网络今天开了几个新的免费 Team（只在内存里）
    free_today: (i64, HashMap<String, u32>),
    /// 在线付款（pay.rs）：各个 Team、各个网络还能开几个付款页，各个网络、一共还能去问 Stripe 几次，上一次有人开付款页是什么时候（都只在内存里）
    pages: HashMap<String, (f64, f64)>,
    net_pages: HashMap<String, (f64, f64)>,
    looks: HashMap<String, (f64, f64)>,
    reads: pay::Reads,
    last_page: i64,
}

impl CommercialState {
    fn check_and_record_nonce(&mut self, nonce: &str, now_s: i64) -> bool {
        if nonce.len() < 16 || nonce.len() > 128 || !nonce.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return false;
        }
        self.nonces.retain(|_, exp| *exp >= now_s);
        if self.nonces.len() >= 100_000 || self.nonces.contains_key(nonce) {
            return false;
        }
        self.nonces.insert(nonce.to_string(), now_s.saturating_add(TS_WINDOW * 2));
        true
    }

    /// 这个网络今天还能不能开一个新的免费 Team，能就记上。limit 是 0 时不限
    fn take_free(&mut self, net: String, limit: u32, now_s: i64) -> bool {
        let day = now_s.div_euclid(86400);
        if self.free_today.0 != day {
            self.free_today = (day, HashMap::new());
        }
        let used = self.free_today.1.entry(net).or_insert(0);
        if limit > 0 && *used >= limit {
            return false;
        }
        *used = used.saturating_add(1);
        true
    }
}

/// 请求里写的时间和这里差得太多：说清楚差多少。签过名的只在 [`TS_WINDOW`] 秒里有效，不先说的话，那头看到的是「签名不对」
fn clock_off(d: &Dict, now_s: i64) -> Option<String> {
    let off = d.get("ts")?.as_int()?.saturating_sub(now_s);
    let by = match off.saturating_abs() {
        n if n <= TS_WINDOW => return None,
        n if n < 2 * 3600 => format!("{} 分钟", n / 60),
        n if n < 2 * 86400 => format!("{} 小时", n / 3600),
        n => format!("{} 天", n / 86400),
    };
    Some(format!("这台电脑的时间{}了 {by}：先把日期和时间调准，再来一次", if off > 0 { "快" } else { "慢" }))
}

/// 限量按网络算：IPv6 的一个用户手里是一整个 /64
fn net_of(ip: &str) -> String {
    match ip.parse::<IpAddr>() {
        Ok(IpAddr::V6(v)) if v.to_ipv4_mapped().is_none() => {
            let [a, b, c, d, ..] = v.segments();
            format!("{a:x}:{b:x}:{c:x}:{d:x}::/64")
        }
        _ => ip.to_string(),
    }
}

fn atomic_write_0600(dest: &str, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path::dirname(dest);
    if !dir.is_empty() {
        std::fs::create_dir_all(&dir)?;
    }
    let tmp = format!("{dest}.tmp.{}", token_hex(6));
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, dest)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

fn uri_encode_s3_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn uri_encode_s3_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn parse_r2_endpoint(raw: &str) -> Option<(String, String, u16)> {
    let clean = raw.trim().trim_start_matches("https://").trim_end_matches('/');
    if clean.is_empty() || clean.contains('/') || !clean.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return None;
    }
    let (host_part, port) = match (clean.rfind(':'), clean.rfind(']')) {
        (Some(i), j) if j.is_none_or(|j| i > j) => {
            let h = clean.get(..i)?;
            let p = clean.get(i.saturating_add(1)..)?.parse::<u16>().ok().filter(|&p| p > 0)?;
            (h, p)
        }
        _ => (clean, 443),
    };
    let connect_host = host_part.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host_part);
    if connect_host.is_empty() {
        return None;
    }
    let host_header = if port == 443 { host_part.to_string() } else { format!("{host_part}:{port}") };
    Some((host_header, connect_host.to_string(), port))
}

fn s3_signing_key(secret_key: &str, date_short: &str) -> [u8; 32] {
    let k_secret = format!("AWS4{secret_key}");
    let k_date = hmac_sha256(k_secret.as_bytes(), date_short.as_bytes());
    let k_region = hmac_sha256(&k_date, b"auto");
    let k_service = hmac_sha256(&k_region, b"s3");
    hmac_sha256(&k_service, b"aws4_request")
}

/// 生成 Cloudflare R2 / AWS S3 SigV4 5 分钟有效预签名下载链接（零外部 SDK）
fn s3_presign_get(r2: &R2Config, object_key: &str, now_s: i64, expires_secs: i64) -> String {
    let tm = gmtime(now_s as f64);
    let date_short = format!("{:04}{:02}{:02}", tm.year, tm.mon, tm.mday);
    let amz_date = format!("{date_short}T{:02}{:02}{:02}Z", tm.hour, tm.min, tm.sec);
    let scope = format!("{date_short}/auto/s3/aws4_request");
    let credential = format!("{}/{scope}", r2.access_key);
    let clean_key = object_key.trim_start_matches('/');
    let canonical_uri = format!("/{}/{}", uri_encode_s3_query(&r2.bucket), uri_encode_s3_path(clean_key));
    let canonical_query = format!(
        "X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential={}&X-Amz-Date={}&X-Amz-Expires={}&X-Amz-SignedHeaders=host",
        uri_encode_s3_query(&credential),
        uri_encode_s3_query(&amz_date),
        expires_secs
    );
    let canonical_req = format!("GET\n{canonical_uri}\n{canonical_query}\nhost:{}\n\nhost\nUNSIGNED-PAYLOAD", r2.host_header);
    let string_to_sign = format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}", sha256_hex(canonical_req.as_bytes()));
    let k_signing = s3_signing_key(&r2.secret_key, &date_short);
    let sig = to_hex(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));
    format!("https://{}{canonical_uri}?{canonical_query}&X-Amz-Signature={sig}", r2.host_header)
}

struct R2Ragged<S>(S);

impl<S: Read> Read for R2Ragged<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.0.read(buf) {
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(0),
            other => other,
        }
    }
}

fn r2_chunk_size(line: &[u8]) -> Option<usize> {
    let digits = line.split(|b| *b == b';').next()?.trim_ascii();
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0usize, |n, b| Some(n.saturating_mul(16).saturating_add(char::from(*b).to_digit(16)? as usize)))
}

fn r2_read_chunked<R: Read>(conn: &mut Lines<R>, max_resp: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut first = true;
    loop {
        if !first && conn.take(2).map_err(|e| os_error_text(&e))?.len() < 2 {
            return Err("IncompleteChunk".into());
        }
        first = false;
        let line = conn.line(R2_MAX_LINE.saturating_add(1)).map_err(|e| os_error_text(&e))?;
        if line.len() > R2_MAX_LINE {
            return Err("LineTooLong".into());
        }
        let Some(size) = r2_chunk_size(&line) else {
            return Err("BadChunkSize".into());
        };
        if size == 0 {
            break;
        }
        if out.len().saturating_add(size) > max_resp {
            return Err("BodyTooLarge".into());
        }
        let got = conn.take(size).map_err(|e| os_error_text(&e))?;
        if got.len() < size {
            return Err("IncompleteChunk".into());
        }
        out.extend_from_slice(&got);
    }
    for _ in 0..R2_MAX_HEADERS {
        let line = conn.line(R2_MAX_LINE.saturating_add(1)).map_err(|e| os_error_text(&e))?;
        if matches!(line.as_slice(), b"\r\n" | b"\n" | b"") {
            return Ok(out);
        }
    }
    Err("TooManyTrailers".into())
}

fn r2_status_line<R: Read>(conn: &mut Lines<R>) -> Result<u16, String> {
    let raw = conn.line(R2_MAX_LINE.saturating_add(1)).map_err(|e| os_error_text(&e))?;
    if raw.is_empty() || raw.len() > R2_MAX_LINE {
        return Err("BadStatusLine".into());
    }
    let line: String = raw.iter().map(|b| char::from(*b)).collect();
    let words = text::split_ws_n(&line, 2);
    let (Some(ver), Some(st)) = (words.first(), words.get(1)) else {
        return Err("BadStatusLine".into());
    };
    if !ver.starts_with("HTTP/1.") && *ver != "HTTP/1.0" {
        return Err("UnknownProtocol".into());
    }
    st.parse::<u16>().ok().filter(|n| (100..=999).contains(n)).ok_or_else(|| "BadStatusCode".into())
}

fn r2_read_headers<R: Read>(conn: &mut Lines<R>) -> Result<Vec<(String, String)>, String> {
    let mut headers = Vec::new();
    for _ in 0..R2_MAX_HEADERS {
        let raw = conn.line(R2_MAX_LINE.saturating_add(1)).map_err(|e| os_error_text(&e))?;
        if raw.len() > R2_MAX_LINE {
            return Err("HeaderTooLong".into());
        }
        if matches!(raw.as_slice(), b"\r\n" | b"\n" | b"") {
            return Ok(headers);
        }
        let line: String = raw.iter().map(|b| char::from(*b)).collect();
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    Err("TooManyHeaders".into())
}

/// 纯 Rust HTTPS + AWS4-HMAC-SHA256 请求 Cloudflare R2 对象存储（支持 `GET` / `PUT` / `DELETE`，`FROM scratch` 容器可用）
fn s3_request(
    r2: &R2Config,
    method: &str,
    object_key: &str,
    body: &[u8],
    content_type: Option<&str>,
    max_resp: usize,
    now_s: i64,
) -> Result<(u16, Vec<u8>), String> {
    let tm = gmtime(now_s as f64);
    let date_short = format!("{:04}{:02}{:02}", tm.year, tm.mon, tm.mday);
    let amz_date = format!("{date_short}T{:02}{:02}{:02}Z", tm.hour, tm.min, tm.sec);
    let scope = format!("{date_short}/auto/s3/aws4_request");
    let payload_hash = sha256_hex(body);
    let clean_key = object_key.trim_start_matches('/');
    let canonical_uri = format!("/{}/{}", uri_encode_s3_query(&r2.bucket), uri_encode_s3_path(clean_key));
    let canonical_headers = format!("host:{}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n", r2.host_header);
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_req = format!("{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}");
    let string_to_sign = format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}", sha256_hex(canonical_req.as_bytes()));
    let sig = to_hex(&hmac_sha256(&s3_signing_key(&r2.secret_key, &date_short), string_to_sign.as_bytes()));
    let auth_hdr =
        format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={sig}", r2.access_key);

    let mut req_head = format!(
        "{method} {canonical_uri} HTTP/1.1\r\nHost: {}\r\nx-amz-content-sha256: {payload_hash}\r\nx-amz-date: {amz_date}\r\nAuthorization: {auth_hdr}\r\n",
        r2.host_header
    );
    if method == "PUT" || !body.is_empty() {
        req_head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    if let Some(ct) = content_type {
        req_head.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    req_head.push_str("Accept-Encoding: identity\r\nConnection: close\r\n\r\n");

    let addrs = (r2.connect_host.as_str(), r2.connect_port).to_socket_addrs().map_err(|e| os_error_text(&e))?;
    let mut sock_opt = None;
    let mut last_err = "UnknownHost".to_string();
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, R2_TIMEOUT) {
            Ok(s) => {
                sock_opt = Some(s);
                break;
            }
            Err(e) => last_err = os_error_text(&e),
        }
    }
    let Some(sock) = sock_opt else {
        return Err(last_err);
    };
    let _ = sock.set_nodelay(true);
    sock.set_read_timeout(Some(R2_TIMEOUT)).map_err(|e| os_error_text(&e))?;
    sock.set_write_timeout(Some(R2_TIMEOUT)).map_err(|e| os_error_text(&e))?;

    let mut tls_stream =
        crate::py::tls::connect_with(sock, &r2.connect_host, Arc::clone(&r2.tls_config)).map_err(|e| format!("{e:?}"))?;
    tls_stream.write_all(req_head.as_bytes()).map_err(|e| os_error_text(&e))?;
    if !body.is_empty() {
        tls_stream.write_all(body).map_err(|e| os_error_text(&e))?;
    }
    tls_stream.flush().map_err(|e| os_error_text(&e))?;

    let mut conn = Lines::new(R2Ragged(tls_stream));
    let mut status = r2_status_line(&mut conn)?;
    let mut skipped = 0usize;
    while status == 100 {
        skipped = skipped.saturating_add(1);
        if skipped > 8 {
            return Err("TooManyContinues".into());
        }
        let _ = r2_read_headers(&mut conn)?;
        status = r2_status_line(&mut conn)?;
    }
    let headers = r2_read_headers(&mut conn)?;
    let hdr = |name: &str| headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str());
    let chunked = hdr("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));

    let resp_body = if method == "HEAD" || matches!(status, 204 | 304 | 100..=199) {
        Vec::new()
    } else if chunked {
        r2_read_chunked(&mut conn, max_resp)?
    } else if let Some(cl) = hdr("content-length") {
        let len = cl.parse::<usize>().map_err(|_| "BadContentLength".to_string())?;
        if len > max_resp {
            return Err("BodyTooLarge".into());
        }
        let got = conn.take(len).map_err(|e| os_error_text(&e))?;
        if got.len() < len {
            return Err("IncompleteBody".into());
        }
        got
    } else {
        let got = conn.take(max_resp.saturating_add(1)).map_err(|e| os_error_text(&e))?;
        if got.len() > max_resp {
            return Err("BodyTooLarge".into());
        }
        got
    };
    Ok((status, resp_body))
}

fn s3_get_object(r2: &R2Config, key: &str, max_bytes: usize, now_s: i64) -> Result<Option<Vec<u8>>, String> {
    let (status, body) = s3_request(r2, "GET", key, &[], None, max_bytes, now_s)?;
    match status {
        200 => Ok(Some(body)),
        404 => Ok(None),
        _ => Err(format!("R2 GET HTTP {status}")),
    }
}

fn s3_put_object(r2: &R2Config, key: &str, body: &[u8], content_type: &str, now_s: i64) -> Result<(), String> {
    let (status, _) = s3_request(r2, "PUT", key, body, Some(content_type), 64 * 1024, now_s)?;
    match status {
        200 | 201 | 204 => Ok(()),
        _ => Err(format!("R2 PUT HTTP {status}")),
    }
}

fn s3_delete_object(r2: &R2Config, key: &str, now_s: i64) -> Result<(), String> {
    let (status, _) = s3_request(r2, "DELETE", key, &[], None, 64 * 1024, now_s)?;
    match status {
        200 | 202 | 204 | 404 => Ok(()),
        _ => Err(format!("R2 DELETE HTTP {status}")),
    }
}

struct Server {
    tls: Option<Arc<ServerConfig>>,
    signing_kp: Ed25519KeyPair,
    pubkey_line: String,
    owner_pubkey: Option<String>,
    ticket_secret: [u8; 32],
    state_file: String,
    data_dir: String,
    public_url: String,
    kernel_dir: Option<String>,
    /// 放安装包的桶
    r2: Option<R2Config>,
    /// 放云端备份的桶
    vault_r2: Option<R2Config>,
    r2_manifest_cache: Mutex<Option<(i64, String)>>,
    /// 正在改的那几个账号的云端备份（`tid/pid`）：两台设备同时存时一个一个来
    vault_busy: Mutex<HashSet<String>>,
    vault_free: Condvar,
    codes_file: Option<String>,
    /// 在线付款（没开通是 None）
    stripe: Option<pay::Stripe>,
    site: Option<site::Site>,
    free_per_ip: u32,
    swap_cooldown: i64,
    roster_grace: i64,
    state: Mutex<CommercialState>,
    ip_buckets: Mutex<HashMap<String, (f64, f64)>>,
    active: AtomicUsize,
}

impl Server {
    fn connection(&self, sock: TcpStream) {
        let _ = sock.set_nonblocking(false);
        let peer = sock.peer_addr().map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |a| a.ip());
        let stream = DeadlineStream::new(sock, Some(Instant::now() + CONN_DEADLINE), HANDSHAKE);
        let mut conn = match &self.tls {
            Some(cfg) => match Conn::tls(stream, Arc::clone(cfg)) {
                Ok(c) => c,
                Err(_) => return,
            },
            None => Conn::Plain(stream),
        };
        conn.stream_mut().set_per_op(PER_OP);
        let mut r = Reader::new(conn);
        let reply = match http::read_head(&mut r, time::time()) {
            Ok(Head::Req { req, v09 }) => self.route(&mut r, &req, v09, peer),
            Ok(Head::Reply(reply)) => reply,
            Ok(Head::Close) | Err(_) => Vec::new(),
        };
        let mut conn = r.into_parts().0;
        if !reply.is_empty() {
            let _ = conn.write_all(&reply).and_then(|()| conn.flush());
        }
        conn.finish();
    }

    fn client_ip_key(&self, req: &Request, peer: IpAddr) -> String {
        let ip = if self.tls.is_none() { caller::caller(req, peer) } else { peer.to_canonical() };
        ip.to_string()
    }

    fn route(&self, r: &mut Reader<Conn>, req: &Request, v09: bool, peer: IpAddr) -> Vec<u8> {
        let now_f = time::time();
        let now_s = now_f.trunc() as i64;
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });

        let target_path = req.target.split('?').next().unwrap_or("");
        if req.method == Method::Get && target_path == "/v1/health" {
            return json_out(200, crate::dict! { "v" => 1, "ok" => true, "pubkey" => self.pubkey_line.as_str() });
        }

        let mono = monotonic();
        let ip_key = self.client_ip_key(req, peer);
        if !take(&mut self.ip_buckets.lock().unwrap_or_else(PoisonError::into_inner), &net_of(&ip_key), mono, IP_BURST, IP_GAP) {
            return err_out(429, "busy", "请求过于频繁，请稍后再试");
        }

        if req.method == Method::Get {
            if let Some(ticket) = target_path.strip_prefix("/v1/kernel/blob/") {
                return self.handle_kernel_blob_get(ticket, v09, now_f, now_s);
            }
            if target_path == "/v1/billing/offers" {
                return self.handle_offers(v09, now_f);
            }
            if let Some(html) = self.site.as_ref().and_then(|s| s.page(target_path)) {
                return site::reply(&html, true, v09, now_f);
            }
            if let Some(html) = site::back(target_path).filter(|_| self.stripe.is_some()) {
                return site::reply(&html, false, v09, now_f);
            }
            return err_out(404, "not_found", "未知接口");
        }

        if let Some(rest) = target_path.strip_prefix("/v1/vault/") {
            let segs: Vec<&str> = rest.split('/').collect();
            match segs.as_slice() {
                [tid, pid, "put"] => return self.handle_vault_put(r, req, tid, pid, v09, now_f, now_s),
                [tid, pid, "get"] => return self.handle_vault_get(r, req, tid, pid, v09, now_f, now_s),
                [tid, pid, "versions"] => return self.handle_vault_versions(r, req, tid, pid, v09, now_f, now_s),
                _ => return err_out(404, "not_found", "未知 Vault 路径"),
            }
        }

        let body_len = match req.header("Content-Length").map(|v| v.trim().parse::<usize>()) {
            Some(Ok(n)) if n <= JSON_BODY_MAX => n,
            Some(Ok(_)) => return err_out(413, "too_big", "请求体过大"),
            _ => return err_out(411, "length", "缺少 Content-Length"),
        };
        let Ok(body_bytes) = r.read(body_len) else {
            return err_out(400, "bad_body", "读取请求体失败");
        };
        if body_bytes.len() != body_len {
            return err_out(400, "bad_body", "请求体不完整");
        }
        let Some(body_dict) = std::str::from_utf8(&body_bytes).ok().and_then(|s| json::loads(s).ok()).and_then(|v| v.as_dict())
        else {
            return err_out(400, "bad_json", "请求体不是合法的 JSON 对象");
        };
        if let Some(why) = clock_off(&body_dict, now_s) {
            return err_out(403, "clock", &why);
        }

        match target_path {
            "/v1/team/activate" => self.handle_team_activate(req, &body_bytes, &body_dict, &ip_key, v09, now_f, now_s),
            // 4.1.0-beta.4 及以前的 cca 激活免费版要先验证邮箱
            "/v1/auth/start" | "/v1/auth/verify" => {
                err_out(410, "gone", "免费版不用再验证邮箱了：先更新 cca（cca update），再激活一次")
            }
            "/v1/billing/redeem" => self.handle_billing_redeem(req, &body_bytes, &body_dict, v09, now_f, now_s),
            "/v1/billing/checkout" => self.handle_checkout(req, &body_bytes, &body_dict, &ip_key, v09, now_f, now_s),
            "/v1/billing/order" => self.handle_order(req, &body_bytes, &body_dict, &ip_key, v09, now_f, now_s),
            "/v1/billing/owner-challenge" => self.handle_owner_challenge(req, &body_bytes, &body_dict, v09, now_f, now_s),
            "/v1/billing/owner-grant" => self.handle_owner_grant(req, &body_bytes, &body_dict, v09, now_f, now_s),
            "/v1/team/roster" => self.handle_team_roster(req, &body_bytes, &body_dict, v09, now_f, now_s),
            "/v1/kernel/resolve" => self.handle_kernel_resolve(req, &body_bytes, &body_dict, v09, now_f, now_s),
            "/v1/browser/license" => self.handle_browser_license(req, &body_bytes, &body_dict, v09, now_f, now_s),
            _ => err_out(404, "not_found", "未知接口"),
        }
    }

    fn verify_post_sig(
        &self,
        req: &Request,
        target_path: &str,
        body_bytes: &[u8],
        body_dict: &Dict,
        pub_line: &str,
        now_s: i64,
    ) -> bool {
        let Some(sig) = req.header("X-Cca-Sig").filter(|s| !s.is_empty() && s.len() <= 4096) else {
            return false;
        };
        let Some(ts) = body_dict.get("ts").and_then(|x| x.as_int()) else {
            return false;
        };
        if (now_s.saturating_sub(ts)).abs() > TS_WINDOW {
            return false;
        }
        let Some(nonce) = body_dict.str("nonce") else {
            return false;
        };
        let msg = format!("POST\0{target_path}\0{}", sha256_hex(body_bytes));
        if !verify_hybrid_sig(pub_line, NS_REQ, msg.as_bytes(), sig) {
            return false;
        }
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.check_and_record_nonce(&nonce, now_s)
    }

    fn verify_raw_meta_sig(&self, req: &Request, body_bytes: &[u8]) -> Option<(Dict, String, String)> {
        let meta_b64 = req.header("X-Cca-Meta").filter(|s| !s.is_empty() && s.len() <= 65536)?;
        let sig = req.header("X-Cca-Sig").filter(|s| !s.is_empty() && s.len() <= 4096)?;
        let meta_raw = b64decode(meta_b64, true).ok()?;
        let meta_dict = std::str::from_utf8(&meta_raw).ok().and_then(|s| json::loads(s).ok())?.as_dict()?;
        meta_dict.get("ts")?.as_int()?;
        let nonce = meta_dict.str("nonce")?.to_string();
        Some((meta_dict, meta_b64.to_string(), format!("{sig}\n{nonce}\n{}", sha256_hex(body_bytes))))
    }

    /// 激活码的名单。没给、还没建的是空的；有却读不懂时说一声、先当空的（退了款的会暂时又有效，改对了就好）
    fn codes(&self) -> Codes {
        let Some(file) = &self.codes_file else { return Codes(Dict::new()) };
        let why = match std::fs::read_to_string(file) {
            Ok(raw) => match json::loads(&raw).ok().and_then(|v| v.as_dict()) {
                Some(d) => return Codes(d),
                None => "不是 JSON 对象".to_string(),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Codes(Dict::new()),
            Err(e) => os_error_text(&e),
        };
        crate::err!("cca-commercial: 激活码的名单 {file} 读不了（{why}），先当空的");
        Codes(Dict::new())
    }

    /// 请求说的是哪个 Team（编号、根公钥对得上），签名的是它的根密钥或者管理员。不对时给要回的（状态码，原因码，说明）
    fn signed_team(
        &self,
        req: &Request,
        target_path: &str,
        body_bytes: &[u8],
        body: &Dict,
        now_s: i64,
    ) -> Result<(String, String), (u16, &'static str, &'static str)> {
        let Some(tid) = body.str("tid").filter(|s| hex32(s)).map(|s| s.to_string()) else {
            return Err((400, "bad_tid", "Team 的编号不对"));
        };
        let Some(root) = body.str("root").and_then(|r| root_line(&r)).filter(|r| team_id(r).as_deref() == Some(tid.as_str()))
        else {
            return Err((400, "bad_root", "Team 的根公钥和编号对不上"));
        };
        if !self.verify_admin_or_root_post(req, target_path, body_bytes, body, &root, &tid, now_s) {
            return Err((403, "denied", "签名不是这个 Team 的管理员的"));
        }
        Ok((tid, root))
    }

    /// 请求里带着的套餐凭证：是这里签的、是这个 Team 的就认，过不过期照账本
    fn grant_in(&self, body: &Dict, tid: &str) -> Option<PlanGrant> {
        body.dict("grant").and_then(|g| PlanGrant::from_dict(&g)).filter(|g| g.verify_with(&self.pubkey_line, tid, None))
    }

    /// 这个 Team 现在按哪一档算。它买过的说了算；账本里一次都没买过、手里却有这里签的没到期的付费凭证（换过服务器、账本丢了、离线签的）：照凭证
    fn standing_of(&self, st: &CommercialState, codes: &Codes, tid: &str, grant: Option<&PlanGrant>, now_s: i64) -> Standing {
        if let Some(list) = st.ledger.bought(tid) {
            return standing(list.iter().filter(|p| !codes.revoked(&p.code)), now_s);
        }
        let held = grant.filter(|g| g.is_paid() && !g.is_expired_at(now_s)).map(|g| Held {
            plan: g.plan.clone(),
            quota: Quota { profiles: g.max_profiles, versions: g.vault_versions, vault_bytes: g.vault_max_bytes },
            exp: g.exp,
        });
        Standing { held, later: Vec::new() }
    }

    /// 账本里一次都没买过、手里却有没到期的付费凭证：先照它补记一笔，这一次买的接着往后算。补记了是 true
    fn remember_held(&self, st: &mut CommercialState, codes: &Codes, body: &Dict, tid: &str, now_s: i64) -> bool {
        if st.ledger.bought(tid).is_some() {
            return false;
        }
        let grant = self.grant_in(body, tid);
        let held = self.standing_of(st, codes, tid, grant.as_ref(), now_s).held;
        held.map(|h| st.ledger.adopt(tid, h, now_s)).is_some()
    }

    /// 照现在这一档签一份凭证和名册，连同后面排着的档位。名额比启用过的少时（到期、换小了）只签前面的，后面的还记着：续上就又有了
    fn issue(&self, st: &mut CommercialState, tid: &str, root: &str, at: &Standing, now_s: i64) -> Option<Dict> {
        let (plan, quota, exp) = match &at.held {
            Some(h) => (h.plan.as_str(), h.quota, h.exp),
            None => (FREE.id, FREE.quota(), now_s.saturating_add(GRANT_FREE_TTL)),
        };
        let grant = PlanGrant::sign(&self.signing_kp, tid, root, plan, quota, now_s, exp)?;
        let rec = st.ledger.roster_mut(tid);
        rec.rev = rec.rev.max(1);
        let pids: Vec<String> = rec.pids.iter().take(grant.effective_max_profiles()).cloned().collect();
        let roster = ProfileRoster::sign(&self.signing_kp, tid, rec.rev, &pids, now_s)?;
        let later = at.later.iter().map(|(p, secs)| V::Dict(crate::dict! { "plan" => p.as_str(), "secs" => *secs }));
        Some(crate::dict! {
            "v" => 1, "grant" => grant.to_dict(), "roster" => roster.to_dict(), "later" => V::List(List::from_vec(later.collect())),
        })
    }

    /// `POST /v1/team/activate`：这个 Team 现在是哪一档，照它签一份凭证和名册；没见过的登记成免费版。续上、换档、退款以后 cca 用它换新的凭证。
    /// 可以带着手里的 `grant`、`roster`
    fn handle_team_activate(
        &self,
        req: &Request,
        body_bytes: &[u8],
        body: &Dict,
        ip: &str,
        v09: bool,
        now_f: f64,
        now_s: i64,
    ) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let (tid, root) = match self.signed_team(req, "/v1/team/activate", body_bytes, body, now_s) {
            Ok(x) => x,
            Err((c, e, m)) => return err_out(c, e, m),
        };
        let grant = self.grant_in(body, &tid);
        let roster = body
            .dict("roster")
            .and_then(|r| ProfileRoster::from_dict(&r))
            .filter(|r| grant.as_ref().is_some_and(|g| r.verify_with(&self.pubkey_line, &tid, g.effective_max_profiles())));
        let codes = self.codes();
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let known = st.ledger.knows(&tid);
        if !known && grant.is_none() && !st.take_free(net_of(ip), self.free_per_ip, now_s) {
            return err_out(429, "free_limit", "这个网络今天开的免费版太多了：明天再来，或者用激活码");
        }
        // 手里的名册比账本记着的新（账本是从备份恢复的）：照手里的接着记
        let newer = roster.filter(|r| st.ledger.roster(&tid).is_none_or(|rec| rec.rev < r.rev));
        let changed = !known || newer.is_some();
        if let Some(r) = newer {
            let rec = st.ledger.roster_mut(&tid);
            (rec.rev, rec.pids) = (r.rev, r.pids);
        }
        let at = self.standing_of(&st, &codes, &tid, grant.as_ref(), now_s);
        let Some(reply) = self.issue(&mut st, &tid, &root, &at, now_s) else {
            return err_out(500, "sign", "签发凭证失败");
        };
        if changed && st.ledger.save(&self.state_file).is_err() {
            return err_out(500, "disk", "账本没存上");
        }
        json_out(200, reply)
    }

    /// `POST /v1/billing/redeem`：兑换一个激活码。回的 `kind` 是怎么算的（`ledger::Redeemed`）
    fn handle_billing_redeem(&self, req: &Request, body_bytes: &[u8], body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let (tid, root) = match self.signed_team(req, "/v1/billing/redeem", body_bytes, body, now_s) {
            Ok(x) => x,
            Err((c, e, m)) => return err_out(c, e, m),
        };
        let codes = self.codes();
        let code = body.str("code").map(|s| s.trim().to_string()).unwrap_or_default();
        let Some(new) = codes.purchase(&code, now_s) else {
            return err_out(401, "invalid_code", "没有这个激活码");
        };
        if codes.revoked(&code) {
            return err_out(403, "code_revoked", "这个激活码已经退款作废了");
        }
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        self.remember_held(&mut st, &codes, body, &tid, now_s);
        let kind = match st.ledger.redeem(&tid, new, &|c| codes.revoked(c)) {
            Ok(k) => k,
            Err(Refused::Taken) => return err_out(403, "code_used", "这个激活码已经用在别的 Team 上了"),
            Err(Refused::Spent) => return err_out(403, "code_expired", "这个激活码的天数已经用完了：要换一个新的激活码"),
        };
        let at = self.standing_of(&st, &codes, &tid, None, now_s);
        let Some(reply) = self.issue(&mut st, &tid, &root, &at, now_s) else {
            return err_out(500, "sign", "签发凭证失败");
        };
        // 用过的码再输也存一次：上一次可能就是没存上才重试的
        if st.ledger.save(&self.state_file).is_err() {
            return err_out(500, "disk", "账本没存上");
        }
        reply.set("kind", kind.id());
        json_out(200, reply)
    }

    fn handle_owner_challenge(&self, req: &Request, body_bytes: &[u8], body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        if self.owner_pubkey.is_none() {
            return err_out(403, "disabled", "这个授权网关没有开维护者直签");
        }
        let (tid, root) = match self.signed_team(req, "/v1/billing/owner-challenge", body_bytes, body, now_s) {
            Ok(x) => x,
            Err((c, e, m)) => return err_out(c, e, m),
        };
        let cid = token_hex(16);
        let challenge = token_hex(32);
        {
            let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            st.owner_challenges.retain(|_, c| c.exp >= now_s);
            if st.owner_challenges.len() >= 1024 {
                return err_out(503, "busy", "待处理挑战过多，请稍后再试");
            }
            st.owner_challenges.insert(
                cid.clone(),
                OwnerChallenge { challenge: challenge.clone(), tid, root, exp: now_s.saturating_add(OWNER_CHALLENGE_TTL) },
            );
        }
        json_out(
            200,
            crate::dict! {
                "v" => 1,
                "challenge_id" => cid,
                "challenge" => challenge,
                "expires_in" => OWNER_CHALLENGE_TTL,
            },
        )
    }

    fn handle_owner_grant(&self, req: &Request, body_bytes: &[u8], body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let Some(owner_pub) = &self.owner_pubkey else {
            return err_out(403, "disabled", "这个授权网关没有开维护者直签");
        };
        let asked = body.str("plan").map(|s| s.trim().to_string()).unwrap_or_else(|| "pro".into());
        let Some(plan) = paid_plan(&asked) else {
            return err_out(400, "bad_plan", &format!("维护者直签的套餐只有 {}", paid_ids()));
        };
        let cid = body.str("challenge_id").map(|s| s.trim().to_string()).unwrap_or_default();
        let owner_sig = body.str("owner_sig").map(|s| s.trim().to_string()).unwrap_or_default();
        if cid.is_empty() || owner_sig.is_empty() || owner_sig.len() > 4096 {
            return err_out(400, "bad_sig", "缺少 challenge_id 或 owner_sig");
        }
        let (tid, root) = match self.signed_team(req, "/v1/billing/owner-grant", body_bytes, body, now_s) {
            Ok(x) => x,
            Err((c, e, m)) => return err_out(c, e, m),
        };

        let codes = self.codes();
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.owner_challenges.retain(|_, c| c.exp >= now_s);
        // 首次查找即原子销毁该挑战：杜绝任何抓包重放或同一挑战二次猜测
        let Some(ch) = st.owner_challenges.remove(&cid) else {
            return err_out(401, "expired_challenge", "维护者授权挑战已过期、不存在或已被消费");
        };
        if ch.tid != tid || ch.root != root || ch.exp < now_s {
            return err_out(401, "expired_challenge", "维护者授权挑战绑定的 Team 不匹配或已过期");
        }
        let expected_payload = owner_grant_payload_without_ns(&cid, &ch.challenge, &tid, &root, plan.id);
        if !verify_hybrid_sig(owner_pub, NS_OWNER, &expected_payload, &owner_sig) {
            return err_out(403, "denied", "维护者 Ed25519 私钥签名校验未通过");
        }

        let new = Purchase {
            code: String::new(),
            plan: plan.id.to_string(),
            quota: plan.owner_quota(),
            at: now_s,
            secs: OWNER_GRANT_TTL,
            void: false,
        };
        self.remember_held(&mut st, &codes, body, &tid, now_s);
        st.ledger.owner_sign(&tid, new);
        let at = self.standing_of(&st, &codes, &tid, None, now_s);
        let Some(reply) = self.issue(&mut st, &tid, &root, &at, now_s) else {
            return err_out(500, "sign", "签发凭证失败");
        };
        if st.ledger.save(&self.state_file).is_err() {
            return err_out(500, "disk", "账本没存上");
        }
        json_out(200, reply)
    }

    fn verify_admin_or_root_post(
        &self,
        req: &Request,
        target_path: &str,
        body_bytes: &[u8],
        body: &Dict,
        root: &str,
        tid: &str,
        now_s: i64,
    ) -> bool {
        if self.verify_post_sig(req, target_path, body_bytes, body, root, now_s) {
            return true;
        }
        let Some(admins_dict) = body.dict("admins") else {
            return false;
        };
        let Some(admin_list) = verify_admins_pure(root, tid, &admins_dict) else {
            return false;
        };
        for (admin_pub, _) in &admin_list.admins {
            if self.verify_post_sig(req, target_path, body_bytes, body, admin_pub, now_s) {
                return true;
            }
        }
        false
    }

    /// `POST /v1/team/roster`：启用了哪些账号（匿名的 pid，按启用的先后）。个数照现在这一档；只往外移的不看个数——到期、换小以后
    /// 比名额多出来的还在名册里，一个个移得出去
    fn handle_team_roster(&self, req: &Request, body_bytes: &[u8], body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let Some(tid) = body.str("tid").filter(|s| hex32(s)).map(|s| s.to_string()) else {
            return err_out(400, "bad_tid", "Team 的编号不对");
        };
        let Some(grant) = self.grant_in(body, &tid) else {
            return err_out(403, "bad_grant", "套餐凭证不是这里签的");
        };
        if !self.verify_admin_or_root_post(req, "/v1/team/roster", body_bytes, body, &grant.root, &tid, now_s) {
            return err_out(403, "denied", "签名不是这个 Team 的管理员的");
        }
        let Some(raw_list) = body.list("pids") else {
            return err_out(400, "bad_pids", "缺少 pids 列表");
        };
        let mut wanted: Vec<String> = Vec::new();
        for item in raw_list.items() {
            let Some(p) = item.as_str().filter(|s| hex32(s)) else {
                return err_out(400, "bad_pids", "pid 必须是 32 位小写十六进制字符");
            };
            if !wanted.iter().any(|x| x == p) {
                wanted.push(p.to_string());
            }
        }

        let codes = self.codes();
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let at = self.standing_of(&st, &codes, &tid, Some(&grant), now_s);
        let limit = at.profiles();
        let rec = st.ledger.roster_mut(&tid);
        let fewer = wanted.iter().all(|w| rec.pids.contains(w));
        if wanted.len() > limit && !fewer {
            let why = match &at.held {
                None if grant.is_paid() => {
                    format!("{} 到期了，现在按免费版算：最多 {limit} 个独立浏览器。续上以后再启用", label_of(&grant.plan))
                }
                _ => format!("{} 最多启用 {limit} 个独立浏览器：先移出几个，或者升级套餐", at.label()),
            };
            return err_out(402, "profile_limit", &why);
        }
        rec.cooling.retain(|_, until| *until > now_s);
        if at.held.is_some() {
            rec.cooling.clear();
        } else if self.swap_cooldown > 0 {
            // 免费版移出的名额过几天才空出来（不然几个账号能轮着用）。排在名额后面的那些本来就没占着，移出去不算
            let mut cooling = rec.cooling.clone();
            for old in rec.pids.iter().take(limit) {
                cooling.entry(old.clone()).or_insert(now_s.saturating_add(self.swap_cooldown));
            }
            cooling.retain(|p, _| !wanted.contains(p));
            if !fewer && wanted.len().saturating_add(cooling.len()) > limit {
                return err_out(402, "swap_cooldown", "免费版刚移出的名额还没有空出来：过几天再来，或者升级套餐（付费的随时能换）");
            }
            rec.cooling = cooling;
        }

        rec.replace(wanted.clone(), now_s, self.roster_grace);
        let next_rev = rec.rev;
        // 签的不比手里那份凭证给的多（到期、换小以前启用的）：不然客户端验不过
        let listed = wanted.get(..grant.effective_max_profiles()).unwrap_or(&wanted);
        let Some(roster) = ProfileRoster::sign(&self.signing_kp, &tid, next_rev, listed, now_s) else {
            return err_out(500, "sign", "签发名册失败");
        };
        if st.ledger.save(&self.state_file).is_err() {
            return err_out(500, "disk", "账本没存上");
        }
        json_out(200, crate::dict! { "v" => 1, "roster" => roster.to_dict() })
    }

    fn make_blob_ticket(&self, name: &str, exp: i64) -> String {
        let payload = format!("{exp}:{name}");
        let mac = to_hex(&hmac_sha256(&self.ticket_secret, payload.as_bytes()));
        let raw = format!("{payload}:{mac}");
        crate::py::base64::urlsafe_b64encode(raw.as_bytes()).trim_end_matches('=').to_string()
    }

    fn open_blob_ticket(&self, ticket: &str, now_s: i64) -> Option<String> {
        if ticket.is_empty() || ticket.len() > 512 {
            return None;
        }
        let pad = "=".repeat((4 - (ticket.len() % 4)) % 4);
        let decoded = crate::py::base64::urlsafe_b64decode(&format!("{ticket}{pad}")).ok()?;
        let txt = std::str::from_utf8(&decoded).ok()?;
        let (head, given_mac) = txt.rsplit_once(':')?;
        let expected_mac = to_hex(&hmac_sha256(&self.ticket_secret, head.as_bytes()));
        if !compare_digest(given_mac.as_bytes(), expected_mac.as_bytes()) {
            return None;
        }
        let (exp_s, name) = head.split_once(':')?;
        let exp = exp_s.parse::<i64>().ok()?;
        if now_s > exp || name.is_empty() || name.contains('/') || name.contains("..") || name.starts_with('.') {
            return None;
        }
        Some(name.to_string())
    }

    fn handle_kernel_blob_get(&self, ticket: &str, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let err_out = |code: u16, err: &str, msg: &str| {
            http::json_reply(code, &V::Dict(crate::dict! { "v" => 1, "error" => err, "message" => msg }), v09, now_f)
        };
        let Some(kdir) = &self.kernel_dir else {
            return err_out(404, "not_found", "未启用本地内核产物目录");
        };
        let Some(file_name) = self.open_blob_ticket(ticket, now_s) else {
            return err_out(403, "expired_ticket", "内核预签名下载链接已过期或无效");
        };
        let full = path::join(kdir, &file_name);
        let Ok(meta) = std::fs::symlink_metadata(&full) else {
            return err_out(404, "not_found", "内核文件不存在");
        };
        if !meta.file_type().is_file() {
            return err_out(403, "denied", "非普通文件");
        }
        let Ok(bytes) = std::fs::read(&full) else {
            return err_out(500, "disk", "读取内核文件失败");
        };
        let headers = [
            ("Content-Type".to_string(), "application/octet-stream".to_string()),
            ("Content-Length".to_string(), bytes.len().to_string()),
            ("Cache-Control".to_string(), "no-store".to_string()),
        ];
        http::raw_reply(200, &headers, &bytes, v09, now_f)
    }

    fn load_release_manifest(&self, now_s: i64) -> Result<Option<Dict>, String> {
        if let Some(r2) = &self.r2 {
            {
                let cached = self.r2_manifest_cache.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some((fetched_at, raw)) = cached.as_ref() {
                    if now_s.saturating_sub(*fetched_at) < R2_MANIFEST_CACHE_TTL {
                        if let Some(d) = json::loads(raw).ok().and_then(|v| v.as_dict()) {
                            return Ok(Some(d));
                        }
                    }
                }
            }
            for manifest_key in ["latest/release-manifest.json", "kernels/release.json"] {
                match s3_get_object(r2, manifest_key, 256 * 1024, now_s) {
                    Ok(Some(bytes)) => {
                        let raw = String::from_utf8_lossy(&bytes).into_owned();
                        let Some(d) = json::loads(&raw).ok().and_then(|v| v.as_dict()) else {
                            return Err(format!("R2 {manifest_key} 不是合法 JSON 对象"));
                        };
                        let mut cached = self.r2_manifest_cache.lock().unwrap_or_else(PoisonError::into_inner);
                        *cached = Some((now_s, raw));
                        return Ok(Some(d));
                    }
                    Ok(None) => {}
                    Err(why) => return Err(why),
                }
            }
        }
        if let Some(kdir) = &self.kernel_dir {
            let rel_file = path::join(kdir, "release.json");
            if let Ok(raw) = std::fs::read_to_string(&rel_file) {
                if let Some(d) = json::loads(&raw).ok().and_then(|v| v.as_dict()) {
                    return Ok(Some(d));
                }
            }
        }
        Ok(None)
    }

    /// 请求是这里激活过的 Team 的一台设备签的：给 Team 的编号和它带着的套餐凭证。不对时给要回的（状态码，原因码，说明）
    fn signed_device(
        &self,
        req: &Request,
        target_path: &str,
        body_bytes: &[u8],
        body: &Dict,
        now_s: i64,
    ) -> Result<(String, PlanGrant), (u16, &'static str, &'static str)> {
        let Some(tid) = body.str("tid").filter(|s| hex32(s)).map(|s| s.to_string()) else {
            return Err((400, "bad_tid", "Team 的编号不对"));
        };
        let Some(grant) = self.grant_in(body, &tid) else {
            return Err((403, "bad_grant", "套餐凭证不是这里签的"));
        };
        let admins = body.dict("admins").and_then(|a| verify_admins_pure(&grant.root, &tid, &a));
        let Some(seat) = body
            .dict("seat")
            .and_then(|s| MemberSeat::from_dict(&s))
            .filter(|s| s.tid == tid && s.verify(&grant.root, admins.as_ref()))
        else {
            return Err((403, "bad_seat", "这台设备的凭证不对：先运行 cca team sync 同步一次"));
        };
        if !self.verify_post_sig(req, target_path, body_bytes, body, &seat.pub_key, now_s) {
            return Err((403, "denied", "这台设备的签名不对"));
        }
        Ok((tid, grant))
    }

    /// `POST /v1/browser/license`：给一个启用着的账号（pid）的一份浏览器配置（cfg，配置原文的摘要）签授权，CCA-Chromium 打开以前自己验
    /// （cmd/browser/license.rs）。名册不用带：账本里有，大套餐的名册一个请求放不下
    fn handle_browser_license(&self, req: &Request, body_bytes: &[u8], body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let (tid, grant) = match self.signed_device(req, "/v1/browser/license", body_bytes, body, now_s) {
            Ok(x) => x,
            Err((c, e, m)) => return err_out(c, e, m),
        };
        let (Some(pid), Some(cfg)) = (body.str("pid").filter(|s| hex32(s)), body.str("cfg").filter(|s| hex64_ok(s))) else {
            return err_out(400, "bad_id", "账号的编号、配置的摘要不对");
        };
        let codes = self.codes();
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let slots = self.standing_of(&st, &codes, &tid, Some(&grant), now_s).profiles();
        if !st.ledger.roster(&tid).is_some_and(|r| r.pids.iter().any(|p| *p == *pid)) {
            return err_out(
                402,
                "profile_limit",
                "授权网关记着的名单里没有这个账号：请 Team 的管理员运行 cca team browser-profile sync 对一遍",
            );
        }
        match st.ledger.roster_mut(&tid).take_config(&pid, &cfg, slots, now_s) {
            Err(Full::Account) => {
                let why = "这个账号最近 30 天里换过太多份浏览器配置了：以前开过的那几份照常打得开，新的过几天再来";
                return err_out(402, "config_limit", why);
            }
            Err(Full::Team) => {
                let why = "这个 Team 最近 30 天里换的浏览器配置太多了：过几天再来，或者升级套餐";
                return err_out(402, "config_limit", why);
            }
            Ok(true) if st.ledger.save(&self.state_file).is_err() => {
                st.ledger.roster_mut(&tid).untake_config();
                return err_out(500, "disk", "账本没存上");
            }
            Ok(_) => {}
        }
        let Some(license) = License::sign(&self.signing_kp, &tid, &pid, &cfg, now_s) else {
            return err_out(500, "sign", "签发授权失败");
        };
        json_out(200, crate::dict! { "v" => 1, "license" => license.to_dict() })
    }

    fn handle_kernel_resolve(&self, req: &Request, body_bytes: &[u8], body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        // 哪一档都能下载（免费版也是）：只认是这里激活过的 Team、它的设备
        if let Err((c, e, m)) = self.signed_device(req, "/v1/kernel/resolve", body_bytes, body, now_s) {
            return err_out(c, e, m);
        }

        let arch = body.str("arch").map(|s| s.to_string()).unwrap_or_else(|| "arm64".into());
        let manifest = match self.load_release_manifest(now_s) {
            Ok(Some(m)) => m,
            Ok(None) => return err_out(404, "no_release", "还没有可以下载的 CCA-Chromium"),
            Err(_) => return err_out(502, "r2_error", "授权网关暂时读不到 CCA-Chromium 的清单：过会儿再试"),
        };
        let entry = match manifest.dict(&arch) {
            Some(sub) => sub,
            None => {
                if manifest.str("arch").is_some_and(|a| !a.trim().is_empty() && a.trim() != arch) {
                    return err_out(404, "no_release", "这种芯片的 Mac 还没有对应的 CCA-Chromium");
                }
                manifest.copy()
            }
        };
        // 这个内核要自己验授权，来要的 cca 写不出那一版的：给了它也打不开
        let int = |d: &Dict, k: &str| d.get(k).and_then(|x| x.as_int()).unwrap_or(0);
        if int(&entry, "license") > int(body, "license") {
            return err_out(426, "old_client", "最新的 CCA-Chromium 要新一点的 cca：先更新 cca（cca update），再来一次");
        }
        let tag = entry.str("tag").map(|s| s.trim().to_string()).unwrap_or_default();
        let mut version = entry.str("version").map(|s| s.trim().to_string()).unwrap_or_default();
        if version.is_empty() && !tag.is_empty() {
            version = tag.trim_start_matches(['v', 'V']).to_string();
        }
        let cr_ver = entry
            .str("chromium_version")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| version.clone());
        let dmg_name = match entry.str("dmg").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            Some(d) => d,
            None => match entry.str("dmg_name").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                Some(dn) if dn.contains('/') || tag.is_empty() => dn,
                Some(dn) => format!("releases/{tag}/{dn}"),
                None => String::new(),
            },
        };
        let sha256_str = entry.str("sha256").map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
        if version.is_empty() || dmg_name.is_empty() || sha256_str.len() != 64 {
            return err_out(500, "bad_manifest", "授权网关上 CCA-Chromium 的清单不完整：过会儿再试");
        }
        let size =
            entry.get("size").and_then(|x| x.as_int()).or_else(|| entry.get("size_bytes").and_then(|x| x.as_int())).or_else(|| {
                self.kernel_dir
                    .as_ref()
                    .and_then(|kdir| std::fs::metadata(path::join(kdir, &dmg_name)).ok())
                    .and_then(|m| i64::try_from(m.len()).ok())
            });
        let catalog_name = match entry.str("catalog").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            Some(c) => c,
            None => match entry.str("catalog_name").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                Some(cn) if cn.contains('/') => cn,
                Some(cn) if !tag.is_empty() => format!("releases/{tag}/{cn}"),
                Some(cn) => format!("latest/{cn}"),
                None => String::new(),
            },
        };

        let (dmg_url, catalog_url, url_pins) = if let Some(r2) = &self.r2 {
            let d_url = s3_presign_get(r2, &dmg_name, now_s, PRESIGN_TTL);
            let c_url = if catalog_name.is_empty() { String::new() } else { s3_presign_get(r2, &catalog_name, now_s, PRESIGN_TTL) };
            (d_url, c_url, r2.url_pins.clone())
        } else if self.kernel_dir.is_some() {
            let exp = now_s.saturating_add(PRESIGN_TTL);
            let d_tok = self.make_blob_ticket(&dmg_name, exp);
            let d_url = format!("{}/v1/kernel/blob/{d_tok}", self.public_url);
            let c_url = if catalog_name.is_empty() {
                String::new()
            } else {
                let c_tok = self.make_blob_ticket(&catalog_name, exp);
                format!("{}/v1/kernel/blob/{c_tok}", self.public_url)
            };
            (d_url, c_url, Vec::new())
        } else {
            return err_out(404, "no_release", "授权网关上没有放 CCA-Chromium");
        };

        let out_doc = crate::dict! {
            "v" => 1,
            "version" => version,
            "chromium_version" => cr_ver,
            "url" => dmg_url,
            "sha256" => sha256_str,
            "catalog_url" => catalog_url,
            "expires_in" => PRESIGN_TTL,
        };
        if let Some(sz) = size {
            out_doc.set("size", sz);
        }
        if !url_pins.is_empty() {
            out_doc.set("url_pins", str_list(&url_pins));
        }
        json_out(200, out_doc)
    }

    /// 云端备份的上传（write）、取回：认 Team、认设备、认这一次的签名。套餐（付费的才有云端）、名额只管上传——换成免费版、到期、移出去以后，
    /// 以前存的还取得回来。存得上谁的照账本里最新的名册，不照设备手里的那一份：别的管理员刚启用、移出一个账号，它要等下次和 Team 同步才换。
    /// 它手里的旧得太久了还是不认（`--roster-grace`）。给现在这一档的配额
    fn vault_auth(
        &self,
        req: &Request,
        target_path: &str,
        tid: &str,
        pid: &str,
        body_bytes: &[u8],
        write: bool,
        now_s: i64,
    ) -> Result<(Quota, MemberSeat, Dict), (u16, &'static str, String)> {
        if !hex32(tid) || !hex32(pid) {
            return Err((400, "bad_id", "tid 或 pid 格式不正确".into()));
        }
        let Some((meta, meta_b64, sig_nonce_sha)) = self.verify_raw_meta_sig(req, body_bytes) else {
            return Err((403, "bad_meta", "请求没有签名".into()));
        };
        if let Some(why) = clock_off(&meta, now_s) {
            return Err((403, "clock", why));
        }
        let mut parts = sig_nonce_sha.split('\n');
        let sig = parts.next().unwrap_or("");
        let nonce = parts.next().unwrap_or("");
        let body_sha = parts.next().unwrap_or("");

        if meta.str("tid").as_deref() != Some(tid) || meta.str("pid").as_deref() != Some(pid) {
            return Err((403, "mismatch", "请求头与路径中的 tid/pid 不一致".into()));
        }
        let Some(grant) = self.grant_in(&meta, tid) else {
            return Err((403, "bad_grant", "套餐凭证不是这里签的".into()));
        };
        let Some(roster) = meta
            .dict("roster")
            .and_then(|r| ProfileRoster::from_dict(&r))
            .filter(|r| r.verify_with(&self.pubkey_line, tid, grant.effective_max_profiles()))
        else {
            return Err((403, "bad_roster", "启用的名单不是这里签的".into()));
        };
        let admins = meta.dict("admins").and_then(|a| verify_admins_pure(&grant.root, tid, &a));
        let Some(seat) = meta
            .dict("seat")
            .and_then(|s| MemberSeat::from_dict(&s))
            .filter(|s| s.tid == tid && s.verify(&grant.root, admins.as_ref()))
        else {
            return Err((403, "bad_seat", "这台设备的凭证不对：先运行 cca team sync 同步一次".into()));
        };
        let req_msg = format!("POST\0{target_path}\0{meta_b64}\0{body_sha}");
        if !verify_hybrid_sig(&seat.pub_key, NS_REQ, req_msg.as_bytes(), sig) {
            return Err((403, "denied", "这台设备的签名不对".into()));
        }
        let codes = self.codes();
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !st.check_and_record_nonce(nonce, now_s) {
            return Err((403, "replay", "重复的请求".into()));
        }
        let at = self.standing_of(&st, &codes, tid, Some(&grant), now_s);
        if write && !at.cloud() {
            let why = if grant.is_paid() || st.ledger.bought(tid).is_some() {
                "套餐到期了，云端存不上新的（以前存的还取得回来）：续上以后再存"
            } else {
                "免费版没有云端备份：换成付费的套餐就能存"
            };
            return Err((402, "no_cloud", why.into()));
        }
        // 账本比手里的旧（从备份恢复的）、没有记着的：照手里签过名的那一份
        let pids = match st.ledger.roster(tid) {
            Some(rec) if !rec.takes(roster.rev, now_s, self.roster_grace) => {
                return Err((402, "stale_roster", "这台设备手里的名单是旧的：先运行 cca team sync 同步一次".into()));
            }
            Some(rec) if rec.rev >= roster.rev => &rec.pids,
            _ => &roster.pids,
        };
        match pids.iter().position(|x| x == pid) {
            None if write => Err((402, "profile_limit", "还没有给这个账号启用独立浏览器：启用了才能存到云端".into())),
            Some(i) if write && i >= at.profiles() => {
                let (plan, n) = (at.label(), at.profiles());
                Err((
                    402,
                    "profile_limit",
                    format!("{plan} 只给最先启用的 {n} 个账号存到云端（以前存的还取得回来）：续上、升级以后再存"),
                ))
            }
            _ => Ok((at.quota(), seat, meta)),
        }
    }

    fn vault_slot_dir(&self, tid: &str, pid: &str) -> String {
        path::join_all(&[&self.data_dir, "vault", tid, pid])
    }

    fn parse_vault_index_json(raw: &str) -> Vec<VaultVersionMeta> {
        let Some(list) = json::loads(raw).ok().and_then(|v| v.as_dict()).and_then(|d| d.list("versions")) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for item in list.items() {
            let Some(d) = item.as_dict() else { continue };
            let Some(ver) = d
                .str("version")
                .filter(|v| !v.is_empty() && v.len() <= 40 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
                .map(|s| s.to_string())
            else {
                continue;
            };
            let at = d.get("at").and_then(|x| x.as_int()).unwrap_or(0);
            let size = u64::try_from(d.get("size").and_then(|x| x.as_int()).unwrap_or(0).max(0)).unwrap_or(0);
            let dev = d.str("dev").filter(|s| dev_id_ok(s)).map_or_else(|| "-".into(), |s| s.to_string());
            let auto = d.get("auto").and_then(|v| v.as_bool()) == Some(true);
            out.push(VaultVersionMeta { version: ver, at, size, dev, auto });
        }
        out
    }

    fn encode_vault_index_json(list: &[VaultVersionMeta]) -> String {
        let mut arr = Vec::with_capacity(list.len());
        for v in list {
            arr.push(V::Dict(crate::dict! {
                "version" => v.version.as_str(),
                "at" => v.at,
                "size" => i64::try_from(v.size).unwrap_or(0),
                "dev" => v.dev.as_str(),
                "auto" => v.auto,
            }));
        }
        let doc = crate::dict! { "v" => 1, "versions" => V::List(List::from_vec(arr)) };
        json::dumps(&V::Dict(doc), json::Fmt::new().utf8().compact())
    }

    /// 轮到这个账号的云端备份：别的请求正在改它时等着
    fn vault_turn(&self, tid: &str, pid: &str) -> VaultTurn<'_> {
        let slot = format!("{tid}/{pid}");
        let mut busy = self.vault_busy.lock().unwrap_or_else(PoisonError::into_inner);
        while busy.contains(&slot) {
            busy = self.vault_free.wait(busy).unwrap_or_else(PoisonError::into_inner);
        }
        busy.insert(slot.clone());
        VaultTurn { srv: self, slot }
    }

    fn vault_load_index(&self, tid: &str, pid: &str, now_s: i64) -> Result<Vec<VaultVersionMeta>, String> {
        if let Some(r2) = &self.vault_r2 {
            let key = format!("vault/{tid}/{pid}/index.json");
            return match s3_get_object(r2, &key, 256 * 1024, now_s)? {
                Some(bytes) => Ok(Self::parse_vault_index_json(&String::from_utf8_lossy(&bytes))),
                None => Ok(Vec::new()),
            };
        }
        let fp = path::join(&self.vault_slot_dir(tid, pid), "index.json");
        let Ok(raw) = std::fs::read_to_string(&fp) else {
            return Ok(Vec::new());
        };
        Ok(Self::parse_vault_index_json(&raw))
    }

    fn vault_save_index(&self, tid: &str, pid: &str, list: &[VaultVersionMeta], now_s: i64) -> Result<(), String> {
        let raw = Self::encode_vault_index_json(list);
        if let Some(r2) = &self.vault_r2 {
            let key = format!("vault/{tid}/{pid}/index.json");
            return s3_put_object(r2, &key, raw.as_bytes(), "application/json", now_s);
        }
        let fp = path::join(&self.vault_slot_dir(tid, pid), "index.json");
        atomic_write_0600(&fp, raw.as_bytes()).map_err(|e| os_error_text(&e))
    }

    fn vault_put_blob(&self, tid: &str, pid: &str, ver_id: &str, bytes: &[u8], now_s: i64) -> Result<(), String> {
        if let Some(r2) = &self.vault_r2 {
            let key = format!("vault/{tid}/{pid}/{ver_id}.ccab");
            return s3_put_object(r2, &key, bytes, "application/octet-stream", now_s);
        }
        let blob_path = path::join(&self.vault_slot_dir(tid, pid), &format!("{ver_id}.ccab"));
        atomic_write_0600(&blob_path, bytes).map_err(|e| os_error_text(&e))
    }

    fn vault_get_blob(&self, tid: &str, pid: &str, ver_id: &str, max_bytes: usize, now_s: i64) -> Result<Option<Vec<u8>>, String> {
        if let Some(r2) = &self.vault_r2 {
            let key = format!("vault/{tid}/{pid}/{ver_id}.ccab");
            return s3_get_object(r2, &key, max_bytes, now_s);
        }
        let blob_path = path::join(&self.vault_slot_dir(tid, pid), &format!("{ver_id}.ccab"));
        match std::fs::read(&blob_path) {
            Ok(b) if b.len() <= max_bytes => Ok(Some(b)),
            Ok(_) => Err("BodyTooLarge".into()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(os_error_text(&e)),
        }
    }

    fn vault_delete_blob(&self, tid: &str, pid: &str, ver_id: &str, now_s: i64) {
        if let Some(r2) = &self.vault_r2 {
            let key = format!("vault/{tid}/{pid}/{ver_id}.ccab");
            let _ = s3_delete_object(r2, &key, now_s);
            return;
        }
        let blob_path = path::join(&self.vault_slot_dir(tid, pid), &format!("{ver_id}.ccab"));
        let _ = std::fs::remove_file(blob_path);
    }

    fn handle_vault_put(
        &self,
        r: &mut Reader<Conn>,
        req: &Request,
        tid: &str,
        pid: &str,
        v09: bool,
        now_f: f64,
        now_s: i64,
    ) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let max_abs = usize::try_from(ABS_VAULT_MAX_BYTES).unwrap_or(64 * 1024 * 1024);
        let body_len = match req.header("Content-Length").map(|v| v.trim().parse::<usize>()) {
            Some(Ok(n)) if (16..=max_abs).contains(&n) => n,
            Some(Ok(0..=15)) => return err_out(400, "empty", "加密备份内容为空"),
            Some(Ok(_)) => return err_out(413, "too_big", "加密备份超出服务端绝对大小上限"),
            _ => return err_out(411, "length", "缺少 Content-Length"),
        };
        let Ok(body_bytes) = r.read(body_len) else {
            return err_out(400, "bad_body", "读取密文失败");
        };
        if body_bytes.len() != body_len {
            return err_out(400, "bad_body", "密文长度不完整");
        }
        let target_path = format!("/v1/vault/{tid}/{pid}/put");
        let (quota, seat, meta) = match self.vault_auth(req, &target_path, tid, pid, &body_bytes, true, now_s) {
            Ok(x) => x,
            Err((c, e, m)) => return err_out(c, e, &m),
        };
        if i64::try_from(body_bytes.len()).unwrap_or(i64::MAX) > quota.vault_bytes {
            let why =
                format!("这份备份比现在这一档云端一份的上限（{}）大：删掉一些站点数据，或者升级套餐", mb_text(quota.vault_bytes));
            return err_out(413, "too_big", &why);
        }
        match peek_kdf(&body_bytes) {
            Ok(PackKdf::Team { tid: pkt_tid, pid: pkt_pid, .. }) if pkt_tid == tid && pkt_pid == pid => {}
            _ => return err_out(400, "bad_pack", "上传的不是这个账号的加密备份"),
        }

        let _turn = self.vault_turn(tid, pid);
        let index = match self.vault_load_index(tid, pid, now_s) {
            Ok(idx) => idx,
            Err(_) => return err_out(502, "storage", "云端的目录读不出来：过会儿再试"),
        };
        // 它看到的最新一份已经不是最新的了（别的设备刚存了一份）：不存，让它重新定谁的为准
        if meta.str("expect").is_some_and(|e| *e != *index.first().map_or("", |v| v.version.as_str())) {
            return err_out(409, "moved", "别的设备刚存了一份：再试一次");
        }
        let ver_id = format!("{now_s}-{}", token_hex(4));
        if self.vault_put_blob(tid, pid, &ver_id, &body_bytes, now_s).is_err() {
            return err_out(502, "storage", "云端没存上：过会儿再试");
        }
        // 到期、换小以后以前存的比这一档留的多：存一份只挤掉最旧的一份，不一下子都删了（续上就又都留得住）
        let keep = usize::try_from(quota.versions).unwrap_or(1).max(index.len()).max(1);
        let auto = meta.get("auto").and_then(|v| v.as_bool()) == Some(true);
        let (mut gone, mut index): (Vec<_>, Vec<_>) = index.into_iter().partition(|v| replaces(v, &seat.dev, auto, now_s));
        let size = body_bytes.len() as u64;
        index.insert(0, VaultVersionMeta { version: ver_id.clone(), at: now_s, size, dev: seat.dev, auto });
        while index.len() > keep {
            gone.extend(index.pop());
        }
        if self.vault_save_index(tid, pid, &index, now_s).is_err() {
            self.vault_delete_blob(tid, pid, &ver_id, now_s);
            return err_out(502, "storage", "云端的目录没更新成：过会儿再试");
        }
        for old in gone {
            self.vault_delete_blob(tid, pid, &old.version, now_s);
        }
        json_out(200, crate::dict! { "v" => 1, "version" => ver_id, "size" => body_bytes.len() as i64 })
    }

    fn handle_vault_get(
        &self,
        r: &mut Reader<Conn>,
        req: &Request,
        tid: &str,
        pid: &str,
        v09: bool,
        now_f: f64,
        now_s: i64,
    ) -> Vec<u8> {
        let err_out = |code: u16, err: &str, msg: &str| {
            http::json_reply(code, &V::Dict(crate::dict! { "v" => 1, "error" => err, "message" => msg }), v09, now_f)
        };
        let max_abs = usize::try_from(ABS_VAULT_MAX_BYTES).unwrap_or(64 * 1024 * 1024);
        let body_len = match req.header("Content-Length").map(|v| v.trim().parse::<usize>()) {
            Some(Ok(n)) if n <= 4096 => n,
            None => 0,
            _ => return err_out(400, "bad_length", "Content-Length 不合法"),
        };
        let Ok(body_bytes) = r.read(body_len) else {
            return err_out(400, "bad_body", "读取请求失败");
        };
        let target_path = format!("/v1/vault/{tid}/{pid}/get");
        let (_, _, meta) = match self.vault_auth(req, &target_path, tid, pid, &body_bytes, false, now_s) {
            Ok(x) => x,
            Err((c, e, m)) => return err_out(c, e, &m),
        };
        let index = match self.vault_load_index(tid, pid, now_s) {
            Ok(idx) => idx,
            Err(_) => return err_out(502, "storage", "云端的目录读不出来：过会儿再试"),
        };
        let wanted = meta.str("version").map(|s| s.to_string()).unwrap_or_else(|| "latest".into());
        let picked =
            if wanted.is_empty() || wanted == "latest" { index.first() } else { index.iter().find(|v| v.version == wanted) };
        let Some(entry) = picked else {
            return err_out(404, "not_found", "云端还没有存过这个账号的浏览器备份");
        };
        let bytes = match self.vault_get_blob(tid, pid, &entry.version, max_abs, now_s) {
            Ok(Some(b)) => b,
            Ok(None) => return err_out(404, "not_found", "云端的这一份不在了"),
            Err(_) => return err_out(502, "storage", "云端的这一份读不出来：过会儿再试"),
        };
        let headers = [
            ("Content-Type".to_string(), "application/octet-stream".to_string()),
            ("Content-Length".to_string(), bytes.len().to_string()),
            ("X-Cca-Vault-Version".to_string(), entry.version.clone()),
            ("Cache-Control".to_string(), "no-store".to_string()),
        ];
        http::raw_reply(200, &headers, &bytes, v09, now_f)
    }

    fn handle_vault_versions(
        &self,
        r: &mut Reader<Conn>,
        req: &Request,
        tid: &str,
        pid: &str,
        v09: bool,
        now_f: f64,
        now_s: i64,
    ) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let body_len = match req.header("Content-Length").map(|v| v.trim().parse::<usize>()) {
            Some(Ok(n)) if n <= JSON_BODY_MAX => n,
            _ => return err_out(411, "length", "缺少合法 Content-Length"),
        };
        let Ok(body_bytes) = r.read(body_len) else {
            return err_out(400, "bad_body", "读取请求体失败");
        };
        let Some(body_dict) = std::str::from_utf8(&body_bytes).ok().and_then(|s| json::loads(s).ok()).and_then(|v| v.as_dict())
        else {
            return err_out(400, "bad_json", "请求体不是合法 JSON");
        };
        if !hex32(tid) || !hex32(pid) {
            return err_out(400, "bad_id", "tid 或 pid 格式不正确");
        }
        let Some(grant) = self.grant_in(&body_dict, tid) else {
            return err_out(403, "bad_grant", "套餐凭证不是这里签的");
        };
        let admins = body_dict.dict("admins").and_then(|a| verify_admins_pure(&grant.root, tid, &a));
        let Some(seat) = body_dict
            .dict("seat")
            .and_then(|s| MemberSeat::from_dict(&s))
            .filter(|s| s.tid == tid && s.verify(&grant.root, admins.as_ref()))
        else {
            return err_out(403, "bad_seat", "这台设备的凭证不对：先运行 cca team sync 同步一次");
        };
        let target_path = format!("/v1/vault/{tid}/{pid}/versions");
        if !self.verify_post_sig(req, &target_path, &body_bytes, &body_dict, &seat.pub_key, now_s) {
            return err_out(403, "denied", "这台设备的签名不对");
        }
        let index = match self.vault_load_index(tid, pid, now_s) {
            Ok(idx) => idx,
            Err(_) => return err_out(502, "storage", "云端的目录读不出来：过会儿再试"),
        };
        let mut arr = Vec::with_capacity(index.len());
        for v in index {
            arr.push(V::Dict(crate::dict! {
                "version" => v.version,
                "at" => v.at,
                "size" => i64::try_from(v.size).unwrap_or(0),
                "dev" => v.dev,
                "auto" => v.auto,
            }));
        }
        json_out(200, crate::dict! { "v" => 1, "versions" => V::List(List::from_vec(arr)) })
    }
}

fn fatal(why: String) -> R<()> {
    crate::err!("cca-commercial: {why}");
    crate::py::exit(2)
}

fn parse_owner_pubkey_arg(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || matches!(trimmed, "-" | "none" | "off") {
        return Ok(None);
    }
    if let Some(line) = root_line(trimmed) {
        return Ok(Some(line));
    }
    if path::isfile(trimmed) {
        let content =
            std::fs::read_to_string(trimmed).map_err(|e| format!("维护者公钥文件 {trimmed} 读不了（{}）", os_error_text(&e)))?;
        if let Some(line) = root_line(content.trim()) {
            return Ok(Some(line));
        }
    }
    Err(format!("--owner-pubkey 不是合法的 ssh-ed25519 公钥或公钥文件：{trimmed}"))
}

pub fn cmd_commercial_server(argv: &[String]) -> R<()> {
    let a = match parse_args(argv) {
        Ok(a) => a,
        Err(Stop::Help) => {
            crate::out!("{USAGE}");
            return Ok(());
        }
        Err(Stop::Usage(why)) => {
            crate::err!("{USAGE}");
            crate::err!("cca-core commercial-server: error: {why}");
            return crate::py::exit(2);
        }
    };
    if a.print_pin {
        match pin_of(&a.cert) {
            Ok(p) => {
                crate::out!("{p}");
                return Ok(());
            }
            Err(why) => return fatal(why),
        }
    }
    let raw_key = match std::fs::read_to_string(&a.signing_key) {
        Ok(s) => s,
        Err(e) => return fatal(format!("商业签名私钥 {} 读不了（{}）", a.signing_key, os_error_text(&e))),
    };
    let Some((signing_kp, pubkey_line)) = load_ed25519_keypair(&raw_key) else {
        return fatal(format!("商业签名私钥 {} 格式不对（需 64 位 hex 种子或未加密 OpenSSH ed25519 私钥）", a.signing_key));
    };
    if a.print_pubkey {
        crate::out!("{pubkey_line}");
        return Ok(());
    }
    let owner_pubkey = match parse_owner_pubkey_arg(&a.owner_pubkey) {
        Ok(pk) => pk,
        Err(why) => return fatal(why),
    };
    if owner_pubkey.is_none() {
        crate::err!("cca-commercial: 没给 --owner-pubkey，维护者直签（cca team activate --owner）关着");
    }
    let server_tls = if a.behind_proxy {
        None
    } else {
        match tls::load_pair(a.cert.as_ref(), a.key.as_ref()) {
            Ok(cfg) => Some(cfg),
            Err(why) => return fatal(why),
        }
    };
    if let Err(e) = std::fs::create_dir_all(&a.data_dir) {
        return fatal(format!("数据目录 {} 建不了（{}）", a.data_dir, os_error_text(&e)));
    }
    let state_file = path::join(&a.data_dir, "commercial-state.json");
    let ledger = match Ledger::load(&state_file, time::time().trunc() as i64) {
        Ok(l) => l,
        Err(why) => return fatal(why),
    };
    let r2 = match (&a.r2_endpoint, &a.r2_bucket, &a.r2_access_key_file, &a.r2_secret_key_file) {
        (Some(host), Some(bucket), Some(ak_file), Some(sk_file)) => {
            let Some((host_header, connect_host, connect_port)) = parse_r2_endpoint(host) else {
                return fatal(format!("--r2-endpoint 格式不对：{host}"));
            };
            let ak = match std::fs::read_to_string(ak_file) {
                Ok(s) => s.trim().to_string(),
                Err(e) => return fatal(format!("R2 Access Key {} 读不了（{}）", ak_file, os_error_text(&e))),
            };
            let sk = match std::fs::read_to_string(sk_file) {
                Ok(s) => s.trim().to_string(),
                Err(e) => return fatal(format!("R2 Secret Key {} 读不了（{}）", sk_file, os_error_text(&e))),
            };
            let root_store = match roots::trust(a.r2_ca_cert.as_deref()) {
                Ok(rs) => rs,
                Err(why) => return fatal(format!("加载 R2 TLS 根证书失败：{why:?}")),
            };
            let tls_config = match crate::py::tls::client_config(root_store) {
                Ok(cfg) => cfg,
                Err(why) => return fatal(format!("初始化 R2 TLS 客户端失败：{why:?}")),
            };
            let mut url_pins = Vec::new();
            if let Some(ca) = &a.r2_ca_cert {
                if let Ok(pin) = pin_of(ca) {
                    url_pins.push(pin);
                }
            }
            Some(R2Config {
                host_header,
                connect_host,
                connect_port,
                bucket: bucket.clone(),
                access_key: ak,
                secret_key: sk,
                tls_config,
                url_pins,
            })
        }
        _ => None,
    };
    let vault_r2 = r2.clone().map(|c| R2Config { bucket: a.vault_bucket.clone().unwrap_or_else(|| c.bucket.clone()), ..c });
    if let (Some(c), Some(v)) = (&r2, &vault_r2) {
        if c.bucket == v.bucket {
            crate::err!(
                "cca-commercial: 云端备份和安装包在同一个桶（{}）里：这个桶要是公开的，用 --vault-bucket 换一个私有的",
                c.bucket
            );
        }
    }

    let stripe = match &a.stripe_key_file {
        None => None,
        Some(file) => {
            let key = match std::fs::read_to_string(file) {
                Ok(s) => s,
                Err(e) => return fatal(format!("Stripe 的密钥 {file} 读不了（{}）", os_error_text(&e))),
            };
            match pay::Stripe::open(&a.stripe_endpoint, &key, a.stripe_ca_cert.as_deref(), a.stripe_test) {
                Ok(s) => Some(s),
                Err(why) => return fatal(format!("{file}：{why}")),
            }
        }
    };
    let site = match a.site_file.as_deref().map(site::Site::open) {
        None => None,
        Some(Ok(s)) => Some(s),
        Some(Err(why)) => return fatal(why),
    };

    let Some((host, port)) = listen_addr(&a.listen) else {
        return fatal(format!("--listen 不对：{}", a.listen));
    };
    let listener = match TcpListener::bind((host.as_str(), port)) {
        Ok(l) => l,
        Err(e) => return fatal(format!("{} 听不了（{}）", a.listen, os_error_text(&e))),
    };
    let bound = match listener.local_addr() {
        Ok(addr) => addr,
        Err(e) => return fatal(os_error_text(&e)),
    };
    let public_url = if a.public_url.is_empty() {
        format!("{}://127.0.0.1:{}", if a.behind_proxy { "http" } else { "https" }, bound.port())
    } else {
        a.public_url.clone()
    };
    if let Some(file) = &a.port_file {
        let tmp = format!("{file}.tmp");
        if let Err(e) = std::fs::write(&tmp, format!("{}\n", bound.port())).and_then(|()| std::fs::rename(&tmp, file)) {
            return fatal(format!("端口文件 {file} 写不了（{}）", os_error_text(&e)));
        }
    }
    let ticket_rand = urandom(32);
    let mut ticket_secret = [0u8; 32];
    for (dst, src) in ticket_secret.iter_mut().zip(ticket_rand.iter()) {
        *dst = *src;
    }

    let srv = Arc::new(Server {
        tls: server_tls,
        signing_kp,
        pubkey_line,
        owner_pubkey,
        ticket_secret,
        state_file,
        data_dir: a.data_dir,
        public_url,
        kernel_dir: a.kernel_dir,
        r2,
        vault_r2,
        r2_manifest_cache: Mutex::new(None),
        vault_busy: Mutex::new(HashSet::new()),
        vault_free: Condvar::new(),
        codes_file: a.codes_file,
        stripe,
        site,
        free_per_ip: a.free_per_ip,
        swap_cooldown: a.swap_cooldown,
        roster_grace: a.roster_grace,
        state: Mutex::new(CommercialState { ledger, ..CommercialState::default() }),
        ip_buckets: Mutex::new(HashMap::new()),
        active: AtomicUsize::new(0),
    });

    if srv.stripe.is_some() {
        let (s, every) = (Arc::clone(&srv), a.pay_every);
        let rounds = move || s.stripe.as_ref().map(|pay| s.pay_rounds(pay, every));
        if let Err(e) = thread::Builder::new().name("comm-pay".into()).spawn(rounds) {
            return fatal(format!("和 Stripe 对账的线程起不来（{}）", os_error_text(&e)));
        }
    }

    for sock in listener.incoming() {
        let Ok(sock) = sock else {
            thread::sleep(Duration::from_millis(50));
            continue;
        };
        if srv.active.fetch_add(1, Ordering::SeqCst) >= CONNS {
            srv.active.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let s = Arc::clone(&srv);
        let spawned = thread::Builder::new().name("comm-conn".into()).spawn(move || {
            s.connection(sock);
            s.active.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            srv.active.fetch_sub(1, Ordering::SeqCst);
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_that_is_off_is_said_plainly() {
        let at = |ts: i64| clock_off(&crate::dict! { "ts" => ts }, 1_800_000_000);
        for near in [0, 299, -300] {
            assert_eq!(at(1_800_000_000 + near), None);
        }
        for (off, says) in [(-600, "慢了 10 分钟"), (7200, "快了 2 小时"), (-7200, "慢了 2 小时"), (400 * 86400, "快了 400 天")]
        {
            let why = at(1_800_000_000 + off).expect("差得太多");
            assert!(why.contains(says) && why.contains("调准"), "{why}");
        }
        assert!(at(i64::MIN).is_some() && clock_off(&crate::dict! {}, 5).is_none(), "没写时间的由验签名的那一步说");
    }

    #[test]
    fn r2_sigv4_presigned_url_and_endpoint_parsing() {
        let root_store = roots::trust(None).unwrap();
        let tls_config = crate::py::tls::client_config(root_store).unwrap();
        let r2 = R2Config {
            host_header: "acct123.r2.cloudflarestorage.com".into(),
            connect_host: "acct123.r2.cloudflarestorage.com".into(),
            connect_port: 443,
            bucket: "cca-kernels".into(),
            access_key: "AKIAEXAMPLE".into(),
            secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(),
            tls_config,
            url_pins: Vec::new(),
        };
        let url = s3_presign_get(&r2, "v159.0.8154.108-cca.1/CCA-Chromium-arm64.dmg", 1_766_000_000, 300);
        assert!(
            url.starts_with("https://acct123.r2.cloudflarestorage.com/cca-kernels/v159.0.8154.108-cca.1/CCA-Chromium-arm64.dmg?")
        );
        assert!(url.contains("X-Amz-Algorithm=AWS4-HMAC-SHA256"));
        assert!(url.contains("X-Amz-Expires=300"));
        assert!(url.contains("&X-Amz-Signature="));

        assert_eq!(
            parse_r2_endpoint("https://acct123.r2.cloudflarestorage.com/"),
            Some(("acct123.r2.cloudflarestorage.com".into(), "acct123.r2.cloudflarestorage.com".into(), 443))
        );
        assert_eq!(parse_r2_endpoint("127.0.0.1:19443"), Some(("127.0.0.1:19443".into(), "127.0.0.1".into(), 19443)));
    }
}
