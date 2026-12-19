//! 官方零知识商业配额与 Cloudflare R2 云备份/内核网关（`cca-core commercial-server`）：
//! - 免费版与商业订阅版功能 100% 对齐；按认证身份 `owner_id` 限签 **至多 2 个免费 Team**，按匿名名册 `Roster` 限签每个免费 Team
//!   **至多 3 个独立浏览器 Profile**（带可配置 72 小时解绑/换槽冷却），付费的几档（`pro` / `max` / `ultra`，旧的 `business` 照旧认）按套餐放宽配额且零冷却：
//!   各档的默认配额在 `cmd/team/plans.rs`，和 cca 显示的是同一张表；激活码文件里写了数的照它写的。
//! - 100% 零知识：只存 `owner_id`（邮箱 SHA-256 摘要）、`tid`、32 位匿名 `pid` 与 `CCAB` 端到端加密密文包（直存 Cloudflare R2 对象存储），
//!   不存真实邮箱、不存账号备份密钥、不接触半条明文 Cookie。
//! - 统一采用 Cloudflare R2（纯 Rust `rustls` + AWS SigV4）：`POST /v1/kernel/resolve` 直接从 R2 读取 `latest/release-manifest.json`
//!   （兼容 `kernels/release.json`，带 60s 内存缓存）并签发 5 分钟有效 R2 预签名下载直链；`/v1/vault/*` 直接读写与裁剪 R2 桶中的 `vault/<tid>/<pid>/*` 密文对象。
//! - 维护者防破解直签授权（`/v1/billing/owner-challenge` + `/v1/billing/owner-grant`）：网关只存维护者 Ed25519 公钥（`--owner-pubkey`），
//!   签发 60 秒有效、首次查询即原子销毁的 256-bit 随机挑战，核验双层签名（外层 Team 根/管理员签名 + 内层维护者离线私钥 `NS_OWNER` 签名）后签发请求里的那一档（签名原文里有它）。
//! - 遵守 `cli/src/server/` 铁律：无 `unwrap` / `expect` / `panic!` / 下标切片，共享状态绝不存带 `Rc` 的 `py::obj::V`。

use super::acme::lines::Lines;
use super::acme::roots;
use super::http::{self, Conn, DeadlineStream, Head, Method, Reader, Request};
use super::push::take;
use super::{tls, x509, TS_WINDOW};
use crate::cmd::browser::pack::{peek_kdf, PackKdf};
use crate::cmd::hub::hex32;
use crate::cmd::team::commercial::{
    dev_id_ok, load_ed25519_keypair, owner_grant_payload_without_ns, verify_admins_pure, verify_hybrid_sig, MemberSeat, PlanGrant,
    ProfileRoster, ABS_VAULT_MAX_BYTES, DEFAULT_OWNER_PUBKEY, DEFAULT_VAULT_MAX_BYTES, FREE_MAX_TEAMS, FREE_SWAP_COOLDOWN_SECS,
    NS_OWNER, NS_REQ,
};
use crate::cmd::team::doc::{root_line, team_id};
use crate::cmd::team::plans::{paid_ids, paid_plan, FREE};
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
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, ToSocketAddrs};
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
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
const CHALLENGE_TTL: i64 = 600;
/// 一个验证码最多输错几次：再错就作废，要重新发一个（六位数经不起一直试）
const CHALLENGE_TRIES: u8 = 5;
const OWNER_CHALLENGE_TTL: i64 = 60;
const OWNER_GRANT_TTL: i64 = 10 * 365 * 86400;
const PRESIGN_TTL: i64 = 300;
const SEAT_WINDOW: i64 = 86400;
const GRANT_FREE_TTL: i64 = 30 * 86400;
const DEFAULT_LISTEN: &str = "0.0.0.0:18470";

const USAGE: &str = "usage: cca-core commercial-server [-h] [--cert CERT] [--key KEY] [--behind-proxy] [--print-pin] \
[--signing-key FILE] [--print-pubkey] [--owner-pubkey PUBKEY_OR_FILE_OR_NONE] [--data-dir DIR] [--listen ADDR:PORT] \
[--public-url URL] [--kernel-dir DIR] [--r2-endpoint HOST[:PORT]] [--r2-bucket BUCKET] [--r2-access-key-file FILE] \
[--r2-secret-key-file FILE] [--r2-ca-cert FILE] [--codes-file FILE] [--otp-log FILE] [--swap-cooldown SECS] [--port-file FILE]";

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
    r2_access_key_file: Option<String>,
    r2_secret_key_file: Option<String>,
    r2_ca_cert: Option<String>,
    codes_file: Option<String>,
    otp_log: Option<String>,
    swap_cooldown: i64,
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
            owner_pubkey: DEFAULT_OWNER_PUBKEY.into(),
            data_dir: String::new(),
            listen: DEFAULT_LISTEN.into(),
            public_url: String::new(),
            kernel_dir: None,
            r2_endpoint: None,
            r2_bucket: None,
            r2_access_key_file: None,
            r2_secret_key_file: None,
            r2_ca_cert: None,
            codes_file: None,
            otp_log: None,
            swap_cooldown: FREE_SWAP_COOLDOWN_SECS,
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
            | "--r2-access-key-file"
            | "--r2-secret-key-file"
            | "--r2-ca-cert"
            | "--codes-file"
            | "--otp-log"
            | "--swap-cooldown"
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
                    "--r2-access-key-file" => a.r2_access_key_file = Some(val).filter(|s| !s.is_empty()),
                    "--r2-secret-key-file" => a.r2_secret_key_file = Some(val).filter(|s| !s.is_empty()),
                    "--r2-ca-cert" => a.r2_ca_cert = Some(val).filter(|s| !s.is_empty()),
                    "--codes-file" => a.codes_file = Some(val).filter(|s| !s.is_empty()),
                    "--otp-log" => a.otp_log = Some(val).filter(|s| !s.is_empty()),
                    "--swap-cooldown" => {
                        a.swap_cooldown = val
                            .parse::<i64>()
                            .ok()
                            .filter(|&n| (0..=365 * 86400).contains(&n))
                            .ok_or_else(|| Stop::Usage(format!("--swap-cooldown 要是非负秒数：{val}")))?;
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
struct PaidEntitlement {
    plan: String,
    max_profiles: i64,
    max_seats: i64,
    vault_versions: i64,
    vault_max_bytes: i64,
    exp: i64,
}

#[derive(Clone)]
struct RedeemCodeDef {
    plan: String,
    max_profiles: i64,
    max_seats: i64,
    vault_versions: i64,
    vault_max_bytes: i64,
    ttl: i64,
}

#[derive(Clone)]
struct TeamRosterRecord {
    rev: i64,
    pids: Vec<String>,
    /// 最近解绑的 `pid -> 解绑时间戳`（用于免费版 72h 换槽冷却防轮换复用）
    cooldown_until: HashMap<String, i64>,
}

#[derive(Clone)]
struct AuthChallenge {
    owner_id: String,
    code: String,
    tid: String,
    exp: i64,
    /// 输错了几次
    wrong: u8,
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
}

#[derive(Default)]
struct CommercialState {
    /// `owner_id -> 已激活的免费 Team 编号列表（<= 2）`
    owner_free_teams: HashMap<String, Vec<String>>,
    /// `tid -> 已兑换的商业订阅`
    paid_teams: HashMap<String, PaidEntitlement>,
    /// `激活码 -> 绑定的 tid`
    redeemed_codes: HashMap<String, String>,
    /// `tid -> 名册与冷却记录`
    rosters: HashMap<String, TeamRosterRecord>,
    /// `tid -> (dev_id -> 最近活跃时间)`
    active_seats: HashMap<String, HashMap<String, i64>>,
    /// 内存里的短期验证码会话
    challenges: HashMap<String, AuthChallenge>,
    /// 内存里的 60 秒一次性维护者非对称签名挑战（首次查询即原子销毁，绝不落盘）
    owner_challenges: HashMap<String, OwnerChallenge>,
    /// 防重放 nonce 缓存 `nonce -> exp`
    nonces: HashMap<String, i64>,
}

impl CommercialState {
    /// 这个 Team 还没到期的付费套餐；到期了的不算（再激活一次就是免费版）
    fn paid_now(&self, tid: &str, now_s: i64) -> Option<&PaidEntitlement> {
        self.paid_teams.get(tid).filter(|p| p.exp > now_s)
    }

    fn load(file_path: &str) -> Self {
        let mut st = Self::default();
        let Ok(raw) = std::fs::read_to_string(file_path) else {
            return st;
        };
        let Some(d) = json::loads(&raw).ok().and_then(|v| v.as_dict()) else {
            return st;
        };
        if let Some(owners) = d.dict("owner_free_teams") {
            for (owner, list) in owners.items() {
                if let Some(l) = list.as_list() {
                    let tids: Vec<String> =
                        l.items().into_iter().filter_map(|x| x.as_str().filter(|s| hex32(s)).map(String::from)).collect();
                    if !tids.is_empty() {
                        st.owner_free_teams.insert(owner.to_string(), tids);
                    }
                }
            }
        }
        if let Some(paid) = d.dict("paid_teams") {
            for (tid, row) in paid.items() {
                let Some(r) = row.as_dict() else { continue };
                if !hex32(&tid) {
                    continue;
                }
                let Some(plan) = r.str("plan").map(|s| s.to_string()) else { continue };
                let max_profiles = r.get("max_profiles").and_then(|x| x.as_int()).unwrap_or(50);
                let max_seats = r.get("max_seats").and_then(|x| x.as_int()).unwrap_or(10);
                let vault_versions = r.get("vault_versions").and_then(|x| x.as_int()).unwrap_or(5);
                let vault_max_bytes = r.get("vault_max_bytes").and_then(|x| x.as_int()).unwrap_or(DEFAULT_VAULT_MAX_BYTES);
                let exp = r.get("exp").and_then(|x| x.as_int()).unwrap_or(0);
                st.paid_teams.insert(
                    tid.to_string(),
                    PaidEntitlement { plan, max_profiles, max_seats, vault_versions, vault_max_bytes, exp },
                );
            }
        }
        if let Some(rc) = d.dict("redeemed_codes") {
            for (c, tid) in rc.items() {
                if let Some(t) = tid.as_str().filter(|s| hex32(s)) {
                    st.redeemed_codes.insert(c.to_string(), t.to_string());
                }
            }
        }
        if let Some(rs) = d.dict("rosters") {
            for (tid, row) in rs.items() {
                let Some(r) = row.as_dict() else { continue };
                if !hex32(&tid) {
                    continue;
                }
                let rev = r.get("rev").and_then(|x| x.as_int()).unwrap_or(1);
                let pids: Vec<String> = r
                    .list("pids")
                    .map(|l| l.items().into_iter().filter_map(|x| x.as_str().filter(|s| hex32(s)).map(String::from)).collect())
                    .unwrap_or_default();
                let mut cooldown_until = HashMap::new();
                if let Some(cd) = r.dict("cooldown_until") {
                    for (p, ts) in cd.items() {
                        if hex32(&p) {
                            if let Some(t) = ts.as_int() {
                                cooldown_until.insert(p.to_string(), t);
                            }
                        }
                    }
                }
                st.rosters.insert(tid.to_string(), TeamRosterRecord { rev, pids, cooldown_until });
            }
        }
        st
    }

    fn save(&self, file_path: &str) -> std::io::Result<()> {
        let owners = Dict::new();
        for (o, tids) in &self.owner_free_teams {
            owners.set(o.as_str(), str_list(tids));
        }
        let paid = Dict::new();
        for (tid, p) in &self.paid_teams {
            paid.set(
                tid.as_str(),
                crate::dict! {
                    "plan" => p.plan.as_str(),
                    "max_profiles" => p.max_profiles,
                    "max_seats" => p.max_seats,
                    "vault_versions" => p.vault_versions,
                    "vault_max_bytes" => p.vault_max_bytes,
                    "exp" => p.exp,
                },
            );
        }
        let codes = Dict::new();
        for (c, tid) in &self.redeemed_codes {
            codes.set(c.as_str(), tid.as_str());
        }
        let rosters = Dict::new();
        for (tid, r) in &self.rosters {
            let cd = Dict::new();
            for (p, ts) in &r.cooldown_until {
                cd.set(p.as_str(), *ts);
            }
            rosters.set(
                tid.as_str(),
                crate::dict! {
                    "rev" => r.rev,
                    "pids" => str_list(&r.pids),
                    "cooldown_until" => cd,
                },
            );
        }
        let doc = crate::dict! {
            "v" => 1,
            "owner_free_teams" => owners,
            "paid_teams" => paid,
            "redeemed_codes" => codes,
            "rosters" => rosters,
        };
        let raw = json::dumps(&V::Dict(doc), json::Fmt::new().utf8().indent(2));
        atomic_write_0600(file_path, raw.as_bytes())
    }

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

    fn check_and_touch_seat(&mut self, tid: &str, dev_id: &str, max_seats: i64, now_s: i64) -> bool {
        let limit = usize::try_from(max_seats.max(1)).unwrap_or(1);
        let map = self.active_seats.entry(tid.to_string()).or_default();
        map.retain(|_, seen| now_s.saturating_sub(*seen) <= SEAT_WINDOW);
        if !map.contains_key(dev_id) && map.len() >= limit {
            return false;
        }
        map.insert(dev_id.to_string(), now_s);
        true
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
    r2: Option<R2Config>,
    r2_manifest_cache: Mutex<Option<(i64, String)>>,
    codes_file: Option<String>,
    otp_log: Option<String>,
    swap_cooldown: i64,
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
        if self.tls.is_none() {
            if let Some(ip) = req.header("CF-Connecting-IP").and_then(|v| v.trim().parse::<IpAddr>().ok()) {
                return ip.to_string();
            }
            if let Some(xff) = req.header("X-Forwarded-For") {
                if let Some(ip) = xff.split(',').next().and_then(|v| v.trim().parse::<IpAddr>().ok()) {
                    return ip.to_string();
                }
            }
            if let Some(ip) = req.header("X-Real-IP").and_then(|v| v.trim().parse::<IpAddr>().ok()) {
                return ip.to_string();
            }
        }
        peer.to_string()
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
        if !take(&mut self.ip_buckets.lock().unwrap_or_else(PoisonError::into_inner), &ip_key, mono, IP_BURST, IP_GAP) {
            return err_out(429, "busy", "请求过于频繁，请稍后再试");
        }

        if req.method == Method::Get {
            if let Some(ticket) = target_path.strip_prefix("/v1/kernel/blob/") {
                return self.handle_kernel_blob_get(ticket, v09, now_f, now_s);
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

        match target_path {
            "/v1/auth/start" => self.handle_auth_start(&body_dict, v09, now_f, now_s),
            "/v1/auth/verify" => self.handle_auth_verify(req, &body_bytes, &body_dict, v09, now_f, now_s),
            "/v1/billing/redeem" => self.handle_billing_redeem(req, &body_bytes, &body_dict, v09, now_f, now_s),
            "/v1/billing/owner-challenge" => self.handle_owner_challenge(req, &body_bytes, &body_dict, v09, now_f, now_s),
            "/v1/billing/owner-grant" => self.handle_owner_grant(req, &body_bytes, &body_dict, v09, now_f, now_s),
            "/v1/team/roster" => self.handle_team_roster(req, &body_bytes, &body_dict, v09, now_f, now_s),
            "/v1/kernel/resolve" => self.handle_kernel_resolve(req, &body_bytes, &body_dict, v09, now_f, now_s),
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

    fn verify_raw_meta_sig(&self, req: &Request, body_bytes: &[u8], now_s: i64) -> Option<(Dict, String, String)> {
        let meta_b64 = req.header("X-Cca-Meta").filter(|s| !s.is_empty() && s.len() <= 65536)?;
        let sig = req.header("X-Cca-Sig").filter(|s| !s.is_empty() && s.len() <= 4096)?;
        let meta_raw = b64decode(meta_b64, true).ok()?;
        let meta_dict = std::str::from_utf8(&meta_raw).ok().and_then(|s| json::loads(s).ok())?.as_dict()?;
        let ts = meta_dict.get("ts")?.as_int()?;
        if (now_s.saturating_sub(ts)).abs() > TS_WINDOW {
            return None;
        }
        let nonce = meta_dict.str("nonce")?.to_string();
        Some((meta_dict, meta_b64.to_string(), format!("{sig}\n{nonce}\n{}", sha256_hex(body_bytes))))
    }

    fn handle_auth_start(&self, body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let Some(tid) = body.str("tid").filter(|s| hex32(s)).map(|s| s.to_string()) else {
            return err_out(400, "bad_tid", "tid 格式不正确");
        };
        let Some(root) = body.str("root").and_then(|r| root_line(&r)) else {
            return err_out(400, "bad_root", "root 公钥格式不正确");
        };
        if team_id(&root).as_deref() != Some(tid.as_str()) {
            return err_out(400, "bad_root", "tid 与 root 公钥不匹配");
        }
        let kind = body.str("kind").map(|s| s.to_string()).unwrap_or_default();
        let rand_bytes = urandom(4);
        let num_raw = u32::from_le_bytes([
            rand_bytes.first().copied().unwrap_or(1),
            rand_bytes.get(1).copied().unwrap_or(2),
            rand_bytes.get(2).copied().unwrap_or(3),
            rand_bytes.get(3).copied().unwrap_or(4),
        ]);
        let otp_code = format!("{:06}", 100_000 + (num_raw % 900_000));
        let cid = token_hex(16);

        let owner_id = match kind.as_str() {
            "email_otp" => {
                let Some(email) = body
                    .str("email")
                    .map(|s| s.trim().to_lowercase())
                    .filter(|e| e.contains('@') && e.len() <= 254 && !e.chars().any(char::is_control))
                else {
                    return err_out(400, "bad_email", "邮箱地址格式不正确");
                };
                // 服务端只拿 SHA-256(email) 作 owner_id，落盘零明文邮箱
                format!("email:{}", sha256_hex(email.as_bytes()))
            }
            _ => return err_out(400, "bad_kind", "不支持的认证方式（支持 email_otp）"),
        };

        {
            let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            st.challenges.retain(|_, c| c.exp >= now_s);
            if st.challenges.len() >= 10_000 {
                return err_out(503, "busy", "待验证请求过多，请稍后再试");
            }
            st.challenges.insert(
                cid.clone(),
                AuthChallenge {
                    owner_id,
                    code: otp_code.clone(),
                    tid: tid.clone(),
                    exp: now_s.saturating_add(CHALLENGE_TTL),
                    wrong: 0,
                },
            );
        }

        if let Some(log_file) = &self.otp_log {
            let entry = crate::dict! {
                "challenge_id" => cid.as_str(),
                "kind" => kind.as_str(),
                "tid" => tid.as_str(),
                "code" => otp_code.as_str(),
                "at" => now_s,
            };
            let line = format!("{}\n", json::dumps(&V::Dict(entry), json::Fmt::new().utf8().compact()));
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(log_file) {
                let _ = f.write_all(line.as_bytes());
            }
        }

        json_out(
            200,
            crate::dict! {
                "v" => 1,
                "challenge_id" => cid,
                "kind" => kind,
                "user_code" => "-",
                "verification_uri" => "-",
                "expires_in" => CHALLENGE_TTL,
            },
        )
    }

    fn issue_for_team(&self, st: &mut CommercialState, tid: &str, root: &str, now_s: i64) -> Option<(PlanGrant, ProfileRoster)> {
        let grant = if let Some(p) = st.paid_now(tid, now_s) {
            PlanGrant::sign(
                &self.signing_kp,
                tid,
                root,
                &p.plan,
                p.max_profiles,
                p.max_seats,
                p.vault_versions,
                p.vault_max_bytes,
                now_s,
                p.exp.max(now_s.saturating_add(60)),
            )?
        } else {
            PlanGrant::sign(
                &self.signing_kp,
                tid,
                root,
                FREE.id,
                FREE.profiles,
                FREE.seats,
                FREE.versions,
                FREE.vault_bytes,
                now_s,
                now_s.saturating_add(GRANT_FREE_TTL),
            )?
        };
        let max_p = grant.effective_max_profiles();
        let rec = st.rosters.entry(tid.to_string()).or_insert_with(|| TeamRosterRecord {
            rev: 1,
            pids: Vec::new(),
            cooldown_until: HashMap::new(),
        });
        if rec.pids.len() > max_p {
            rec.pids.truncate(max_p);
            rec.rev = rec.rev.saturating_add(1);
        }
        let roster = ProfileRoster::sign(&self.signing_kp, tid, rec.rev.max(1), &rec.pids, now_s)?;
        Some((grant, roster))
    }

    fn handle_auth_verify(&self, req: &Request, body_bytes: &[u8], body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let Some(tid) = body.str("tid").filter(|s| hex32(s)).map(|s| s.to_string()) else {
            return err_out(400, "bad_tid", "tid 格式不正确");
        };
        let Some(root) = body.str("root").and_then(|r| root_line(&r)) else {
            return err_out(400, "bad_root", "root 公钥格式不正确");
        };
        if team_id(&root).as_deref() != Some(tid.as_str()) {
            return err_out(400, "bad_root", "tid 与 root 公钥不匹配");
        }
        if !self.verify_admin_or_root_post(req, "/v1/auth/verify", body_bytes, body, &root, &tid, now_s) {
            return err_out(403, "denied", "Team 根或管理员密钥签名校验未通过");
        }
        let cid = body.str("challenge_id").map(|s| s.to_string()).unwrap_or_default();
        let given_code = body.str("code").map(|s| s.trim().to_string()).unwrap_or_default();

        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.challenges.retain(|_, c| c.exp >= now_s);
        let Some(ch) = st.challenges.get(&cid).cloned() else {
            return err_out(401, "expired_challenge", "验证码已过期或不存在，请重新发起激活");
        };
        if ch.tid != tid || given_code.is_empty() || !compare_digest(ch.code.as_bytes(), given_code.as_bytes()) {
            let wrong = ch.wrong.saturating_add(1);
            if wrong >= CHALLENGE_TRIES {
                st.challenges.remove(&cid);
                return err_out(401, "expired_challenge", "验证码输错太多次，已经作废：请重新发一个");
            }
            if let Some(c) = st.challenges.get_mut(&cid) {
                c.wrong = wrong;
            }
            return err_out(401, "bad_code", "验证码不正确");
        }
        st.challenges.remove(&cid);

        // 若该 tid 尚非付费订阅，检查同一认证账号名下绑定的免费 Team 数量是否已满 2 个
        if st.paid_now(&tid, now_s).is_none() {
            let bound = st.owner_free_teams.entry(ch.owner_id).or_default();
            if !bound.iter().any(|x| x == &tid) {
                if bound.len() >= FREE_MAX_TEAMS {
                    return err_out(
                        402,
                        "free_team_limit",
                        &format!("免费版每个账号最多激活 {FREE_MAX_TEAMS} 个免费 Team（已满 {FREE_MAX_TEAMS}/{FREE_MAX_TEAMS}）：请使用商业激活码升级套餐"),
                    );
                }
                bound.push(tid.clone());
            }
        }

        let Some((grant, roster)) = self.issue_for_team(&mut st, &tid, &root, now_s) else {
            return err_out(500, "sign", "签发配额凭证失败");
        };
        if st.save(&self.state_file).is_err() {
            return err_out(500, "disk", "保存商业授权账本失败");
        }
        json_out(200, crate::dict! { "v" => 1, "grant" => grant.to_dict(), "roster" => roster.to_dict() })
    }

    fn load_redeem_code_def(&self, code: &str) -> Option<RedeemCodeDef> {
        let fp = self.codes_file.as_ref()?;
        let raw = std::fs::read_to_string(fp).ok()?;
        let map = json::loads(&raw).ok()?.as_dict()?;
        let row = map.dict(code)?;
        // 哪一档照 plans.rs 的表；没写数的用这一档的默认值
        let plan = paid_plan(row.str("plan")?.trim())?;
        let int = |k: &str, default: i64| row.get(k).and_then(|x| x.as_int()).unwrap_or(default);
        Some(RedeemCodeDef {
            plan: plan.id.to_string(),
            max_profiles: int("max_profiles", plan.profiles).clamp(1, 10_000),
            max_seats: int("max_seats", plan.seats).clamp(1, 10_000),
            vault_versions: int("vault_versions", plan.versions).clamp(1, 100),
            vault_max_bytes: int("vault_max_bytes", plan.vault_bytes).clamp(1024, ABS_VAULT_MAX_BYTES),
            ttl: int("ttl", 365 * 86400).max(60),
        })
    }

    fn handle_billing_redeem(&self, req: &Request, body_bytes: &[u8], body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let Some(tid) = body.str("tid").filter(|s| hex32(s)).map(|s| s.to_string()) else {
            return err_out(400, "bad_tid", "tid 格式不正确");
        };
        let Some(root) = body.str("root").and_then(|r| root_line(&r)) else {
            return err_out(400, "bad_root", "root 公钥格式不正确");
        };
        if team_id(&root).as_deref() != Some(tid.as_str()) {
            return err_out(400, "bad_root", "tid 与 root 公钥不匹配");
        }
        if !self.verify_admin_or_root_post(req, "/v1/billing/redeem", body_bytes, body, &root, &tid, now_s) {
            return err_out(403, "denied", "Team 根或管理员密钥签名校验未通过");
        }
        let code_str = body.str("code").map(|s| s.trim().to_string()).unwrap_or_default();
        let Some(def) = self.load_redeem_code_def(&code_str) else {
            return err_out(401, "invalid_code", "无效或不存在的商业订阅激活码");
        };

        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        // 同一个 Team 再输一次用过的码：照它现在的套餐重发凭证（换了管理员的电脑、凭证丢了时用），不延期，
        // 也不会把后来升的档位换回这个码的
        let again = match st.redeemed_codes.get(&code_str) {
            Some(bound_tid) if bound_tid != &tid => {
                return err_out(403, "code_used", "该商业订阅激活码已绑定到其他 Team");
            }
            Some(_) => match st.paid_teams.get(&tid) {
                Some(p) if p.exp <= now_s => {
                    return err_out(403, "code_expired", "这个激活码的套餐已经到期了：要换一个新的激活码");
                }
                p => p.is_some(),
            },
            None => false,
        };
        if !again {
            st.redeemed_codes.insert(code_str, tid.clone());
            // 升级为付费 Team 后，将其从免费 Team 占用名额中释放
            for tids in st.owner_free_teams.values_mut() {
                tids.retain(|x| x != &tid);
            }
            st.paid_teams.insert(
                tid.clone(),
                PaidEntitlement {
                    plan: def.plan,
                    max_profiles: def.max_profiles,
                    max_seats: def.max_seats,
                    vault_versions: def.vault_versions,
                    vault_max_bytes: def.vault_max_bytes,
                    exp: now_s.saturating_add(def.ttl),
                },
            );
        }
        let Some((grant, roster)) = self.issue_for_team(&mut st, &tid, &root, now_s) else {
            return err_out(500, "sign", "签发商业配额凭证失败");
        };
        if st.save(&self.state_file).is_err() {
            return err_out(500, "disk", "保存商业授权账本失败");
        }
        json_out(200, crate::dict! { "v" => 1, "grant" => grant.to_dict(), "roster" => roster.to_dict() })
    }

    fn handle_owner_challenge(&self, req: &Request, body_bytes: &[u8], body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        if self.owner_pubkey.is_none() {
            return err_out(403, "disabled", "网关未启用维护者公钥直签通道");
        }
        let Some(tid) = body.str("tid").filter(|s| hex32(s)).map(|s| s.to_string()) else {
            return err_out(400, "bad_tid", "tid 格式不正确");
        };
        let Some(root) = body.str("root").and_then(|r| root_line(&r)) else {
            return err_out(400, "bad_root", "root 公钥格式不正确");
        };
        if team_id(&root).as_deref() != Some(tid.as_str()) {
            return err_out(400, "bad_root", "tid 与 root 公钥不匹配");
        }
        if !self.verify_admin_or_root_post(req, "/v1/billing/owner-challenge", body_bytes, body, &root, &tid, now_s) {
            return err_out(403, "denied", "Team 根或管理员密钥签名校验未通过");
        }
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
            return err_out(403, "disabled", "网关未启用维护者公钥直签通道");
        };
        let Some(tid) = body.str("tid").filter(|s| hex32(s)).map(|s| s.to_string()) else {
            return err_out(400, "bad_tid", "tid 格式不正确");
        };
        let Some(root) = body.str("root").and_then(|r| root_line(&r)) else {
            return err_out(400, "bad_root", "root 公钥格式不正确");
        };
        if team_id(&root).as_deref() != Some(tid.as_str()) {
            return err_out(400, "bad_root", "tid 与 root 公钥不匹配");
        }
        let asked = body.str("plan").map(|s| s.trim().to_string()).unwrap_or_else(|| "pro".into());
        let Some(plan) = paid_plan(&asked) else {
            return err_out(400, "bad_plan", &format!("维护者直签的套餐只有 {}", paid_ids()));
        };
        let cid = body.str("challenge_id").map(|s| s.trim().to_string()).unwrap_or_default();
        let owner_sig = body.str("owner_sig").map(|s| s.trim().to_string()).unwrap_or_default();
        if cid.is_empty() || owner_sig.is_empty() || owner_sig.len() > 4096 {
            return err_out(400, "bad_sig", "缺少 challenge_id 或 owner_sig");
        }
        if !self.verify_admin_or_root_post(req, "/v1/billing/owner-grant", body_bytes, body, &root, &tid, now_s) {
            return err_out(403, "denied", "Team 根或管理员密钥签名校验未通过");
        }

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

        for tids in st.owner_free_teams.values_mut() {
            tids.retain(|x| x != &tid);
        }
        let (max_profiles, max_seats, vault_versions, vault_max_bytes) = plan.owner_quota();
        st.paid_teams.insert(
            tid.clone(),
            PaidEntitlement {
                plan: plan.id.to_string(),
                max_profiles,
                max_seats,
                vault_versions,
                vault_max_bytes,
                exp: now_s.saturating_add(OWNER_GRANT_TTL),
            },
        );
        let Some((grant, roster)) = self.issue_for_team(&mut st, &tid, &root, now_s) else {
            return err_out(500, "sign", "签发商业配额凭证失败");
        };
        if st.save(&self.state_file).is_err() {
            return err_out(500, "disk", "保存商业授权账本失败");
        }
        json_out(200, crate::dict! { "v" => 1, "grant" => grant.to_dict(), "roster" => roster.to_dict() })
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

    fn handle_team_roster(&self, req: &Request, body_bytes: &[u8], body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let Some(tid) = body.str("tid").filter(|s| hex32(s)).map(|s| s.to_string()) else {
            return err_out(400, "bad_tid", "tid 格式不正确");
        };
        let Some(grant) =
            body.dict("grant").and_then(|g| PlanGrant::from_dict(&g)).filter(|g| g.verify_with(&self.pubkey_line, &tid, None))
        else {
            return err_out(403, "bad_grant", "Grant 签名无效");
        };
        if grant.is_expired_at(now_s) {
            return err_out(402, "expired", "当前套餐凭证已过期，请刷新激活或续订");
        }
        if !self.verify_admin_or_root_post(req, "/v1/team/roster", body_bytes, body, &grant.root, &tid, now_s) {
            return err_out(403, "denied", "管理员签名校验未通过");
        }
        let Some(raw_list) = body.list("pids") else {
            return err_out(400, "bad_pids", "缺少 pids 列表");
        };
        let max_p = grant.effective_max_profiles();
        let mut wanted = Vec::new();
        for item in raw_list.items() {
            let Some(p) = item.as_str().filter(|s| hex32(s)) else {
                return err_out(400, "bad_pids", "pid 必须是 32 位小写十六进制字符");
            };
            if !wanted.iter().any(|x| x == p) {
                wanted.push(p.to_string());
            }
        }
        if wanted.len() > max_p {
            return err_out(
                402,
                "profile_limit",
                &format!("当前套餐每个 Team 最多启用 {max_p} 个独立浏览器 Profile（请求了 {} 个）", wanted.len()),
            );
        }

        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let rec = st.rosters.entry(tid.clone()).or_insert_with(|| TeamRosterRecord {
            rev: 0,
            pids: Vec::new(),
            cooldown_until: HashMap::new(),
        });
        rec.cooldown_until.retain(|_, until| *until > now_s);

        // 免费版 72 小时解绑冷却防脚本高频轮换槽位
        if !grant.is_paid() && self.swap_cooldown > 0 {
            let mut next_cd = rec.cooldown_until.clone();
            for old_p in &rec.pids {
                if !wanted.iter().any(|w| w == old_p) {
                    next_cd.insert(old_p.clone(), now_s.saturating_add(self.swap_cooldown));
                }
            }
            for w in &wanted {
                next_cd.remove(w);
            }
            let occupied_plus_cooling = wanted.len().saturating_add(next_cd.len());
            if occupied_plus_cooling > max_p {
                return err_out(
                    402,
                    "swap_cooldown",
                    "免费版刚解绑的浏览器 Profile 槽位处于冷却期（防高频轮换）：请等待冷却结束，或升级商业版解锁无限制换绑",
                );
            }
            rec.cooldown_until = next_cd;
        } else if grant.is_paid() {
            rec.cooldown_until.clear();
        }

        rec.rev = rec.rev.saturating_add(1).max(1);
        rec.pids = wanted.clone();
        let next_rev = rec.rev;
        let Some(roster) = ProfileRoster::sign(&self.signing_kp, &tid, next_rev, &wanted, now_s) else {
            return err_out(500, "sign", "签发 Roster 失败");
        };
        if st.save(&self.state_file).is_err() {
            return err_out(500, "disk", "保存名册状态失败");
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

    fn handle_kernel_resolve(&self, req: &Request, body_bytes: &[u8], body: &Dict, v09: bool, now_f: f64, now_s: i64) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let Some(tid) = body.str("tid").filter(|s| hex32(s)).map(|s| s.to_string()) else {
            return err_out(400, "bad_tid", "tid 格式不正确");
        };
        let Some(grant) =
            body.dict("grant").and_then(|g| PlanGrant::from_dict(&g)).filter(|g| g.verify_with(&self.pubkey_line, &tid, None))
        else {
            return err_out(403, "bad_grant", "Grant 签名无效");
        };
        if grant.is_expired_at(now_s) {
            return err_out(402, "expired", "当前套餐凭证已过期，请刷新激活或续订");
        }
        let admins = body.dict("admins").and_then(|a| verify_admins_pure(&grant.root, &tid, &a));
        let Some(seat) = body
            .dict("seat")
            .and_then(|s| MemberSeat::from_dict(&s))
            .filter(|s| s.tid == tid && s.verify(&grant.root, admins.as_ref()))
        else {
            return err_out(403, "bad_seat", "设备席位凭证 Seat 签名无效");
        };
        if !self.verify_post_sig(req, "/v1/kernel/resolve", body_bytes, body, &seat.pub_key, now_s) {
            return err_out(403, "denied", "设备实时请求签名校验未通过");
        }
        {
            let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            if !st.check_and_touch_seat(&tid, &seat.dev, grant.max_seats, now_s) {
                return err_out(402, "seat_limit", "该 Team 近 24 小时活跃设备席位数已达套餐上限");
            }
        }

        let arch = body.str("arch").map(|s| s.to_string()).unwrap_or_else(|| "arm64".into());
        let manifest = match self.load_release_manifest(now_s) {
            Ok(Some(m)) => m,
            Ok(None) => return err_out(404, "no_release", "Cloudflare R2 尚未上架内核发布清单"),
            Err(_) => return err_out(502, "r2_error", "无法从 Cloudflare R2 读取内核发布清单"),
        };
        let entry = match manifest.dict(&arch) {
            Some(sub) => sub,
            None => {
                if manifest.str("arch").is_some_and(|a| !a.trim().is_empty() && a.trim() != arch) {
                    return err_out(404, "no_release", "当前芯片架构暂无对应的 CCA-Chromium 内核包");
                }
                manifest.copy()
            }
        };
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
            return err_out(500, "bad_manifest", "网关内核发布清单配置不完整");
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
            return err_out(404, "no_release", "网关未配置 Cloudflare R2 内核存储");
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

    fn authenticate_vault_raw(
        &self,
        req: &Request,
        target_path: &str,
        tid: &str,
        pid: &str,
        body_bytes: &[u8],
        require_unexpired: bool,
        now_s: i64,
    ) -> Result<(PlanGrant, MemberSeat, Dict), (u16, &'static str, String)> {
        if !hex32(tid) || !hex32(pid) {
            return Err((400, "bad_id", "tid 或 pid 格式不正确".into()));
        }
        let Some((meta, meta_b64, sig_nonce_sha)) = self.verify_raw_meta_sig(req, body_bytes, now_s) else {
            return Err((403, "bad_meta", "缺少或过期的请求签名头".into()));
        };
        let mut parts = sig_nonce_sha.split('\n');
        let sig = parts.next().unwrap_or("");
        let nonce = parts.next().unwrap_or("");
        let body_sha = parts.next().unwrap_or("");

        if meta.str("tid").as_deref() != Some(tid) || meta.str("pid").as_deref() != Some(pid) {
            return Err((403, "mismatch", "请求头与路径中的 tid/pid 不一致".into()));
        }
        let Some(grant) =
            meta.dict("grant").and_then(|g| PlanGrant::from_dict(&g)).filter(|g| g.verify_with(&self.pubkey_line, tid, None))
        else {
            return Err((403, "bad_grant", "Grant 签名无效".into()));
        };
        if require_unexpired && grant.is_expired_at(now_s) {
            return Err((402, "expired", "当前套餐凭证已过期，无法上传新云端备份".into()));
        }
        let max_p = grant.effective_max_profiles();
        let Some(roster) =
            meta.dict("roster").and_then(|r| ProfileRoster::from_dict(&r)).filter(|r| r.verify_with(&self.pubkey_line, tid, max_p))
        else {
            return Err((403, "bad_roster", "Roster 名册签名无效或超出套餐配额".into()));
        };
        if !roster.contains(pid) {
            return Err((402, "profile_limit", format!("该浏览器 Profile 未包含在已签发的 {max_p} 个配额槽位名册内")));
        }
        let admins = meta.dict("admins").and_then(|a| verify_admins_pure(&grant.root, tid, &a));
        let Some(seat) = meta
            .dict("seat")
            .and_then(|s| MemberSeat::from_dict(&s))
            .filter(|s| s.tid == tid && s.verify(&grant.root, admins.as_ref()))
        else {
            return Err((403, "bad_seat", "设备席位凭证 Seat 签名无效".into()));
        };
        let req_msg = format!("POST\0{target_path}\0{meta_b64}\0{body_sha}");
        if !verify_hybrid_sig(&seat.pub_key, NS_REQ, req_msg.as_bytes(), sig) {
            return Err((403, "denied", "设备实时请求签名校验未通过".into()));
        }
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !st.check_and_record_nonce(nonce, now_s) {
            return Err((403, "replay", "重复的请求随机数 nonce".into()));
        }
        if let Some(rec) = st.rosters.get(tid) {
            if roster.rev < rec.rev || !rec.pids.iter().any(|x| x == pid) {
                return Err((402, "stale_roster", "该 Profile 槽位已从最新名册中移除，请先同步 Team 配置".into()));
            }
        }
        if !st.check_and_touch_seat(tid, &seat.dev, grant.max_seats, now_s) {
            return Err((402, "seat_limit", "该 Team 近 24 小时活跃设备席位数已达套餐上限".into()));
        }
        Ok((grant, seat, meta))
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
            out.push(VaultVersionMeta { version: ver, at, size, dev });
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
            }));
        }
        let doc = crate::dict! { "v" => 1, "versions" => V::List(List::from_vec(arr)) };
        json::dumps(&V::Dict(doc), json::Fmt::new().utf8().compact())
    }

    fn vault_load_index(&self, tid: &str, pid: &str, now_s: i64) -> Result<Vec<VaultVersionMeta>, String> {
        if let Some(r2) = &self.r2 {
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
        if let Some(r2) = &self.r2 {
            let key = format!("vault/{tid}/{pid}/index.json");
            return s3_put_object(r2, &key, raw.as_bytes(), "application/json", now_s);
        }
        let fp = path::join(&self.vault_slot_dir(tid, pid), "index.json");
        atomic_write_0600(&fp, raw.as_bytes()).map_err(|e| os_error_text(&e))
    }

    fn vault_put_blob(&self, tid: &str, pid: &str, ver_id: &str, bytes: &[u8], now_s: i64) -> Result<(), String> {
        if let Some(r2) = &self.r2 {
            let key = format!("vault/{tid}/{pid}/{ver_id}.ccab");
            return s3_put_object(r2, &key, bytes, "application/octet-stream", now_s);
        }
        let blob_path = path::join(&self.vault_slot_dir(tid, pid), &format!("{ver_id}.ccab"));
        atomic_write_0600(&blob_path, bytes).map_err(|e| os_error_text(&e))
    }

    fn vault_get_blob(&self, tid: &str, pid: &str, ver_id: &str, max_bytes: usize, now_s: i64) -> Result<Option<Vec<u8>>, String> {
        if let Some(r2) = &self.r2 {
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
        if let Some(r2) = &self.r2 {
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
        let (grant, seat, _) = match self.authenticate_vault_raw(req, &target_path, tid, pid, &body_bytes, true, now_s) {
            Ok(x) => x,
            Err((c, e, m)) => return err_out(c, e, &m),
        };
        let limit_bytes = usize::try_from(grant.vault_max_bytes.max(1024)).unwrap_or(5 * 1024 * 1024);
        if body_bytes.len() > limit_bytes {
            return err_out(413, "too_big", "加密浏览器资料超出当前套餐单槽大小上限");
        }
        match peek_kdf(&body_bytes) {
            Ok(PackKdf::Team { tid: pkt_tid, pid: pkt_pid, .. }) if pkt_tid == tid && pkt_pid == pid => {}
            _ => return err_out(400, "bad_pack", "上传的不是匹配当前 Team 与槽位的零知识 CCAB 密文包"),
        }

        let ver_id = format!("{now_s}-{}", token_hex(4));
        if self.vault_put_blob(tid, pid, &ver_id, &body_bytes, now_s).is_err() {
            return err_out(502, "storage", "写入 Cloudflare R2 云端加密快照失败");
        }
        let keep = usize::try_from(grant.vault_versions.clamp(1, 100)).unwrap_or(2);
        let mut index = match self.vault_load_index(tid, pid, now_s) {
            Ok(idx) => idx,
            Err(_) => return err_out(502, "storage", "读取 Cloudflare R2 快照索引失败"),
        };
        index.insert(0, VaultVersionMeta { version: ver_id.clone(), at: now_s, size: body_bytes.len() as u64, dev: seat.dev });
        while index.len() > keep {
            if let Some(old) = index.pop() {
                self.vault_delete_blob(tid, pid, &old.version, now_s);
            }
        }
        if self.vault_save_index(tid, pid, &index, now_s).is_err() {
            return err_out(502, "storage", "更新 Cloudflare R2 云端快照索引失败");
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
        let (_, _, meta) = match self.authenticate_vault_raw(req, &target_path, tid, pid, &body_bytes, false, now_s) {
            Ok(x) => x,
            Err((c, e, m)) => return err_out(c, e, &m),
        };
        let index = match self.vault_load_index(tid, pid, now_s) {
            Ok(idx) => idx,
            Err(_) => return err_out(502, "storage", "读取 Cloudflare R2 快照索引失败"),
        };
        let wanted = meta.str("version").map(|s| s.to_string()).unwrap_or_else(|| "latest".into());
        let picked =
            if wanted.is_empty() || wanted == "latest" { index.first() } else { index.iter().find(|v| v.version == wanted) };
        let Some(entry) = picked else {
            return err_out(404, "not_found", "云端尚未存有该账号的加密浏览器快照");
        };
        let bytes = match self.vault_get_blob(tid, pid, &entry.version, max_abs, now_s) {
            Ok(Some(b)) => b,
            Ok(None) => return err_out(404, "not_found", "云端快照对象不存在"),
            Err(_) => return err_out(502, "storage", "从 Cloudflare R2 读取云端快照失败"),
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
        let Some(grant) =
            body_dict.dict("grant").and_then(|g| PlanGrant::from_dict(&g)).filter(|g| g.verify_with(&self.pubkey_line, tid, None))
        else {
            return err_out(403, "bad_grant", "Grant 签名无效");
        };
        let max_p = grant.effective_max_profiles();
        let Some(roster) = body_dict
            .dict("roster")
            .and_then(|ro| ProfileRoster::from_dict(&ro))
            .filter(|ro| ro.verify_with(&self.pubkey_line, tid, max_p) && ro.contains(pid))
        else {
            return err_out(402, "profile_limit", "该 Profile 不在有效的配额名册内");
        };
        let _ = roster;
        let admins = body_dict.dict("admins").and_then(|a| verify_admins_pure(&grant.root, tid, &a));
        let Some(seat) = body_dict
            .dict("seat")
            .and_then(|s| MemberSeat::from_dict(&s))
            .filter(|s| s.tid == tid && s.verify(&grant.root, admins.as_ref()))
        else {
            return err_out(403, "bad_seat", "Seat 签名无效");
        };
        let target_path = format!("/v1/vault/{tid}/{pid}/versions");
        if !self.verify_post_sig(req, &target_path, &body_bytes, &body_dict, &seat.pub_key, now_s) {
            return err_out(403, "denied", "设备实时请求签名校验未通过");
        }
        let index = match self.vault_load_index(tid, pid, now_s) {
            Ok(idx) => idx,
            Err(_) => return err_out(502, "storage", "读取 Cloudflare R2 快照索引失败"),
        };
        let mut arr = Vec::with_capacity(index.len());
        for v in index {
            arr.push(V::Dict(crate::dict! {
                "version" => v.version,
                "at" => v.at,
                "size" => i64::try_from(v.size).unwrap_or(0),
                "dev" => v.dev,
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
    let state_file = path::join(&a.data_dir, "commercial-state.json");
    let loaded_state = CommercialState::load(&state_file);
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
        r2_manifest_cache: Mutex::new(None),
        codes_file: a.codes_file,
        otp_log: a.otp_log,
        swap_cooldown: a.swap_cooldown,
        state: Mutex::new(loaded_state),
        ip_buckets: Mutex::new(HashMap::new()),
        active: AtomicUsize::new(0),
    });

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
