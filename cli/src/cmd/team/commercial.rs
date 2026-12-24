//! 浏览器服务的套餐在 cca 这一头（docs/dev/browser.md「套餐」，网关在 `server/commercial.rs`）：
//! - 按独立浏览器的个数分档（按 `(工具, 邮箱)` 数，只在终端里用的账号不占），设备不限；云端备份付费的才有，别的功能都一样。叫法、档位、
//!   默认配额在 `plans.rs`；各个账号的浏览器配置怎么定、怎么下发在 `browserconf.rs`。
//! - 免费版不用注册：要用浏览器时拿 Team 的密钥向网关登记（`py team-activate free`）。一台 Mac 上最多 2 个免费 Team（加入付费的 Team 不占）。
//! - 一个 Team 现在是哪一档以网关的账本为准，手里的 `PlanGrant` 是它签的一份：打开浏览器时只在本机核对签名，到期了的也照常打得开；
//!   续上、换档、退款以后由管理员的设备换新的一份（`refresh_plans`，后台隔几天问一次），跟着 Team 的配置发到各台设备。
//! - 维护者直签（`--owner`）：维护者的私钥只在维护者的电脑上，对网关给的一次性挑战签名；源码里没有它的公钥（网关启动时给）。
//! - 签名都用 `ring` 的 Ed25519 / SSHSIG（`server::sshsig`）和 `HMAC-SHA256`。

use super::doc::{root_line, team_id, team_name_ok, AdminList, Signer, SEQ_MAX};
pub use super::plans::plan_ok;
use super::plans::{
    badge, bar, card, cloud_of, label_of as plan_label, mb_text, next_doc, next_of, paid_ids, paid_labels, paid_plan, plan_of,
    tier_of, Mark, Paint, Quota, FREE, SEATS,
};
use super::{admin, browserconf, fail, find_team, now, pub_line};
use crate::cmd::browser::license::{dev_license, host_digest, License};
use crate::cmd::dock::home_swapped;
use crate::cmd::hub::hex32;
use crate::cmd::presence::{key_at, url_ok, PRESENCE_PIN_RE, PRESENCE_SALT_RE};
use crate::core::policy::policy_sources;
use crate::core::team::{forget_grants, grants, load_team, teams, Role, Team};
use crate::core::tool::{tools, Tool};
use crate::py::base64::{b64decode, b64encode};
use crate::py::fs::{load_quiet, read_text};
use crate::py::hash::{from_hex, hmac_sha256, sha256_hex, to_hex};
use crate::py::io::read_stdin_text;
use crate::py::obj::{str_list, Dict, List, V};
use crate::py::proc::{getenv, Cmd as Proc, Out};
use crate::py::rand::token_hex;
use crate::py::time::{strftime_local, time};
use crate::py::uni::width;
use crate::py::{json, path, signal, Fail, R};
use crate::server::sshsig;
use crate::{dict, out};
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;

mod pay;
pub use pay::cmd_team_pay;

/// 官方商业授权网关默认 HTTPS 地址（Cloudflare 代理隐藏源站 IP，可由 `--endpoint` 或 `CCA_COMMERCIAL_ENDPOINT` 覆盖）
pub const DEFAULT_COMMERCIAL_ENDPOINT: &str = "https://cca.ccax.ai";
/// 官方商业配额签发根公钥（和 `RELEASE_KEY` 一样钉死在二进制里；私钥仅驻留商业网关服务器 `0600`；沙箱测试 `home_swapped()` 下可经 `CCA_COMMERCIAL_PUBKEY` 替换）
pub const DEFAULT_COMMERCIAL_PUBKEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAII0VIH+e9MH5yAZ3fm+thMoZ3a0paJjgVAkoDw1OjmfW";
/// 维护者直签（`--owner`）用的私钥，没写 `--owner-key` 时找这里。和发版的签名密钥分开：丢了一把，另一把还能用；公钥在网关那头给（`--owner-pubkey`）
const OWNER_KEY: &str = "~/.ssh/cca_owner_ed25519";

/// 一台 Mac 上最多几个免费 Team（加入别人付了费的 Team 不算）
pub const FREE_MAX_TEAMS: usize = 2;
/// 免费版每个 Team 最多几个独立浏览器（按 `(工具, 邮箱)` 数）
pub const FREE_MAX_PROFILES: usize = 3;
/// 免费版槽位解绑/替换冷却期（72 小时，防脚本高频切槽复用；商业版无冷却）
pub const FREE_SWAP_COOLDOWN_SECS: i64 = 72 * 3600;
/// 默认单份加密浏览器资料上界（5 MiB）
pub const DEFAULT_VAULT_MAX_BYTES: i64 = 5 * 1024 * 1024;
/// 单份加密浏览器资料绝对硬上限（64 MiB）
pub const ABS_VAULT_MAX_BYTES: i64 = 64 * 1024 * 1024;

pub const NS_GRANT: &str = "cca-commercial-grant-v1";
pub const NS_ROSTER: &str = "cca-commercial-roster-v1";
pub const NS_SEAT: &str = "cca-team-seat-v1";
pub const NS_REQ: &str = "cca-commercial-req-v1";
pub const NS_OWNER: &str = "cca-commercial-owner-v1";

/// 维护者 `--owner` 挑战应答签名的明文负载（外层由 `NS_OWNER` 域隔离，绑定一次性 `challenge_id` + 256-bit `challenge` + `tid` + `root` + `plan`）
pub fn owner_grant_payload_without_ns(challenge_id: &str, challenge: &str, tid: &str, root: &str, plan: &str) -> Vec<u8> {
    format!("owner-grant\0{challenge_id}\0{challenge}\0{tid}\0{root}\0{plan}").into_bytes()
}

const SSH_ED25519_PREFIX: &[u8; 19] = b"\0\0\0\x0bssh-ed25519\0\0\0\x20";

/// 当前生效的官方商业验签公钥（仅在沙箱测试换过 HOME 时允许 `CCA_COMMERCIAL_PUBKEY` 覆盖）
pub fn commercial_pubkey() -> String {
    if home_swapped() {
        if let Some(ov) = getenv("CCA_COMMERCIAL_PUBKEY") {
            if let Some(line) = root_line(&ov) {
                return line;
            }
        }
    }
    DEFAULT_COMMERCIAL_PUBKEY.to_string()
}

/// 从 `ssh-ed25519 <base64>` 提取 32 字节原始 Ed25519 公钥
pub fn ed25519_pub32(line: &str) -> Option<[u8; 32]> {
    let norm = root_line(line)?;
    let b64 = norm.split(' ').nth(1)?;
    let raw = b64decode(b64, true).ok()?;
    if raw.len() != 51 || !raw.starts_with(SSH_ED25519_PREFIX) {
        return None;
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&raw[19..51]);
    Some(out)
}

/// 32 字节原始 Ed25519 公钥编码成 `ssh-ed25519 <base64>`
pub fn ed25519_pub_line(pub32: &[u8; 32]) -> String {
    let mut raw = Vec::with_capacity(51);
    raw.extend_from_slice(SSH_ED25519_PREFIX);
    raw.extend_from_slice(pub32);
    format!("ssh-ed25519 {}", b64encode(&raw))
}

fn read_ssh_str<'a>(buf: &'a [u8], pos: &mut usize) -> Option<&'a [u8]> {
    let end_len = pos.checked_add(4)?;
    let len_bytes: [u8; 4] = buf.get(*pos..end_len)?.try_into().ok()?;
    let n = usize::try_from(u32::from_be_bytes(len_bytes)).ok()?;
    let end_body = end_len.checked_add(n)?;
    let out = buf.get(end_len..end_body)?;
    *pos = end_body;
    Some(out)
}

/// 解析商业私钥种子：既接受 64 位十六进制种子，也接受未加密的 `ssh-keygen -t ed25519` OpenSSH 私钥文件文本
pub fn parse_ed25519_seed(raw: &str) -> Option<[u8; 32]> {
    let trimmed = raw.trim();
    if trimmed.len() == 64 {
        if let Some(bytes) = from_hex(trimmed) {
            let mut seed = [0u8; 32];
            seed.copy_from_slice(&bytes);
            return Some(seed);
        }
    }
    const BEGIN: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
    const END: &str = "-----END OPENSSH PRIVATE KEY-----";
    let lines: Vec<&str> = trimmed.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let (first, rest) = lines.split_first()?;
    let (last, middle) = rest.split_last()?;
    if *first != BEGIN || *last != END || middle.is_empty() {
        return None;
    }
    let blob = b64decode(&middle.concat(), true).ok()?;
    const MAGIC: &[u8] = b"openssh-key-v1\0";
    if !blob.starts_with(MAGIC) {
        return None;
    }
    let mut pos = MAGIC.len();
    let cipher = read_ssh_str(&blob, &mut pos)?;
    let kdf = read_ssh_str(&blob, &mut pos)?;
    let _kdf_opts = read_ssh_str(&blob, &mut pos)?;
    if cipher != b"none" || kdf != b"none" {
        return None;
    }
    let nkeys_end = pos.checked_add(4)?;
    let nkeys = u32::from_be_bytes(blob.get(pos..nkeys_end)?.try_into().ok()?);
    pos = nkeys_end;
    if nkeys != 1 {
        return None;
    }
    let _pub0 = read_ssh_str(&blob, &mut pos)?;
    let priv_blob = read_ssh_str(&blob, &mut pos)?;
    let mut ppos = 0usize;
    let chk_end = ppos.checked_add(8)?;
    let chk = priv_blob.get(ppos..chk_end)?;
    if chk.get(0..4) != chk.get(4..8) {
        return None;
    }
    ppos = chk_end;
    let ktype = read_ssh_str(priv_blob, &mut ppos)?;
    if ktype != b"ssh-ed25519" {
        return None;
    }
    let pub32 = read_ssh_str(priv_blob, &mut ppos)?;
    let priv64 = read_ssh_str(priv_blob, &mut ppos)?;
    if pub32.len() != 32 || priv64.len() != 64 || priv64.get(32..64) != Some(pub32) {
        return None;
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(priv64.get(0..32)?);
    Some(seed)
}

/// 从私钥文本构造 `(Ed25519KeyPair, "ssh-ed25519 AAAA…")`
pub fn load_ed25519_keypair(raw: &str) -> Option<(Ed25519KeyPair, String)> {
    let seed = parse_ed25519_seed(raw)?;
    let kp = Ed25519KeyPair::from_seed_unchecked(&seed).ok()?;
    let mut pub32 = [0u8; 32];
    pub32.copy_from_slice(kp.public_key().as_ref());
    Some((kp, ed25519_pub_line(&pub32)))
}

/// 纯内存验 Ed25519 原始签名（base64 64 字节）
pub fn verify_raw_ed25519(pub_line: &str, msg: &[u8], sig_b64: &str) -> bool {
    let (Some(pub32), Ok(sig)) = (ed25519_pub32(pub_line), b64decode(sig_b64, true)) else {
        return false;
    };
    sig.len() == 64 && UnparsedPublicKey::new(&ED25519, pub32).verify(msg, &sig).is_ok()
}

/// 既支持 `ssh-keygen -Y sign` 的 armored SSHSIG（base64），也支持纯内存 64 字节原始 Ed25519 签名（base64）
pub fn verify_hybrid_sig(pub_line: &str, ns: &str, payload_without_ns: &[u8], sig_b64: &str) -> bool {
    let mut full = Vec::with_capacity(ns.len() + 1 + payload_without_ns.len());
    full.extend_from_slice(ns.as_bytes());
    full.push(0);
    full.extend_from_slice(payload_without_ns);
    if verify_raw_ed25519(pub_line, &full, sig_b64) {
        return true;
    }
    let (Some(pub_blob), Ok(armored)) = (sshsig::key_blob(pub_line), b64decode(sig_b64, true)) else {
        return false;
    };
    sshsig::ssh_verify(&pub_blob, ns, &full, &armored)
}

/// 用本机 OpenSSH 私钥签名（先试纯内存读取未加密私钥零子进程签名，读不了时回退 `ssh-keygen -Y sign`）
pub fn sign_with_keyfile(key_path: &str, ns: &str, payload_without_ns: &[u8]) -> R<Option<String>> {
    let mut full = Vec::with_capacity(ns.len() + 1 + payload_without_ns.len());
    full.extend_from_slice(ns.as_bytes());
    full.push(0);
    full.extend_from_slice(payload_without_ns);
    if let Ok(raw) = read_text(key_path) {
        if let Some((kp, _)) = load_ed25519_keypair(&raw) {
            return Ok(Some(b64encode(kp.sign(&full).as_ref())));
        }
    }
    let done = Proc::new(["ssh-keygen", "-Y", "sign", "-q", "-n", ns, "-f", key_path])
        .input(full)
        .stdout(Out::Capture)
        .stderr(Out::Null)
        .timeout(10.0)
        .run();
    signal::check()?;
    Ok(done.ok().filter(|d| d.rc == 0 && !d.stdout.is_empty()).map(|d| b64encode(&d.stdout)))
}

/// 官方签发给某个 Team（绑定 `tid` + `root`）的套餐配额凭证
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanGrant {
    pub v: i64,
    pub tid: String,
    pub root: String,
    pub plan: String,
    pub max_profiles: i64,
    pub max_seats: i64,
    pub vault_versions: i64,
    pub vault_max_bytes: i64,
    pub iat: i64,
    pub exp: i64,
    pub sig: String,
}

impl PlanGrant {
    pub fn signing_bytes(&self) -> Vec<u8> {
        format!(
            "{NS_GRANT}\0{}\0{}\0{}\0{}\0{}\0{}\0{}\0{}\0{}\0{}",
            self.v,
            self.tid,
            self.root,
            self.plan,
            self.max_profiles,
            self.max_seats,
            self.vault_versions,
            self.vault_max_bytes,
            self.iat,
            self.exp
        )
        .into_bytes()
    }

    pub fn sign(kp: &Ed25519KeyPair, tid: &str, root: &str, plan: &str, quota: Quota, iat: i64, exp: i64) -> Option<PlanGrant> {
        let root = root_line(root)?;
        if team_id(&root).as_deref() != Some(tid) || !plan_ok(plan) {
            return None;
        }
        let q = quota.clamped();
        let mut g = PlanGrant {
            v: 1,
            tid: tid.to_string(),
            root,
            plan: plan.to_string(),
            max_profiles: if plan == "free" { q.profiles.min(FREE_MAX_PROFILES as i64) } else { q.profiles },
            max_seats: SEATS,
            vault_versions: q.versions,
            vault_max_bytes: q.vault_bytes,
            iat,
            exp,
            sig: String::new(),
        };
        g.sig = b64encode(kp.sign(&g.signing_bytes()).as_ref());
        Some(g)
    }

    pub fn from_dict(d: &Dict) -> Option<PlanGrant> {
        let v = d.get("v")?.as_int().filter(|&v| v == 1)?;
        let tid = d.str("tid").filter(|s| hex32(s))?.to_string();
        let root = root_line(&d.str("root")?)?;
        if team_id(&root).as_deref() != Some(tid.as_str()) {
            return None;
        }
        let plan = d.str("plan").filter(|p| plan_ok(p))?.to_string();
        let max_profiles = d.get("max_profiles")?.as_int().filter(|&n| (1..=10_000).contains(&n))?;
        if plan == "free" && max_profiles > FREE_MAX_PROFILES as i64 {
            return None;
        }
        let max_seats = d.get("max_seats")?.as_int().filter(|&n| (1..=10_000).contains(&n))?;
        let vault_versions = d.get("vault_versions")?.as_int().filter(|&n| (1..=100).contains(&n))?;
        let vault_max_bytes = d.get("vault_max_bytes")?.as_int().filter(|&n| (1024..=ABS_VAULT_MAX_BYTES).contains(&n))?;
        let iat = d.get("iat")?.as_int().filter(|&n| n > 0)?;
        let exp = d.get("exp")?.as_int().filter(|&n| n >= iat)?;
        let sig = d.str("sig").filter(|s| !s.is_empty() && s.len() <= 512)?.to_string();
        Some(PlanGrant { v, tid, root, plan, max_profiles, max_seats, vault_versions, vault_max_bytes, iat, exp, sig })
    }

    pub fn verify_with(&self, commercial_pub: &str, expected_tid: &str, expected_root: Option<&str>) -> bool {
        if self.tid != expected_tid {
            return false;
        }
        if let Some(r) = expected_root {
            if root_line(r).as_deref() != Some(self.root.as_str()) {
                return false;
            }
        }
        verify_raw_ed25519(commercial_pub, &self.signing_bytes(), &self.sig)
    }

    pub fn is_paid(&self) -> bool {
        self.plan != "free"
    }

    /// 这一档有没有云端备份。照档位看，不看凭证里的份数：以前签的免费版凭证里还写着 2 份
    pub fn has_cloud(&self) -> bool {
        cloud_of(&self.plan)
    }

    /// 现在存得上云端吗（到期了的存不上，以前存的取得回来）
    pub fn saves_cloud_at(&self, ts: i64) -> bool {
        self.has_cloud() && !self.is_expired_at(ts)
    }

    /// 用到什么时候。免费版没有到期这回事（凭证里的 exp 只是格式要有）
    pub fn expires(&self) -> Option<i64> {
        self.is_paid().then_some(self.exp)
    }

    pub fn is_expired_at(&self, ts: i64) -> bool {
        self.expires().is_some_and(|exp| ts > exp)
    }

    pub fn quota(&self) -> Quota {
        Quota { profiles: self.max_profiles, versions: self.vault_versions, vault_bytes: self.vault_max_bytes }
    }

    pub fn effective_max_profiles(&self) -> usize {
        if self.plan == "free" {
            (self.max_profiles.max(1) as usize).min(FREE_MAX_PROFILES)
        } else {
            self.max_profiles.max(1) as usize
        }
    }

    pub fn to_dict(&self) -> Dict {
        dict! {
            "v" => self.v,
            "tid" => self.tid.as_str(),
            "root" => self.root.as_str(),
            "plan" => self.plan.as_str(),
            "max_profiles" => self.max_profiles,
            "max_seats" => self.max_seats,
            "vault_versions" => self.vault_versions,
            "vault_max_bytes" => self.vault_max_bytes,
            "iat" => self.iat,
            "exp" => self.exp,
            "sig" => self.sig.as_str(),
        }
    }
}

/// 官方签发的 Team 活跃浏览器匿名 Profile 槽位名册
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileRoster {
    pub v: i64,
    pub tid: String,
    pub rev: i64,
    pub pids: Vec<String>,
    pub iat: i64,
    pub sig: String,
}

impl ProfileRoster {
    pub fn signing_bytes(&self) -> Vec<u8> {
        format!("{NS_ROSTER}\0{}\0{}\0{}\0{}\0{}", self.v, self.tid, self.rev, self.pids.join(","), self.iat).into_bytes()
    }

    pub fn sign(kp: &Ed25519KeyPair, tid: &str, rev: i64, pids: &[String], iat: i64) -> Option<ProfileRoster> {
        if !hex32(tid) || rev < 1 || pids.len() > 10_000 {
            return None;
        }
        let mut clean = Vec::with_capacity(pids.len());
        for p in pids {
            if !hex32(p) {
                return None;
            }
            if !clean.iter().any(|x| x == p) {
                clean.push(p.clone());
            }
        }
        let mut r = ProfileRoster { v: 1, tid: tid.to_string(), rev, pids: clean, iat, sig: String::new() };
        r.sig = b64encode(kp.sign(&r.signing_bytes()).as_ref());
        Some(r)
    }

    pub fn from_dict(d: &Dict) -> Option<ProfileRoster> {
        let v = d.get("v")?.as_int().filter(|&v| v == 1)?;
        let tid = d.str("tid").filter(|s| hex32(s))?.to_string();
        let rev = d.get("rev")?.as_int().filter(|&n| n >= 1)?;
        let raw_pids = d.list("pids")?.items();
        if raw_pids.len() > 10_000 {
            return None;
        }
        let mut pids = Vec::with_capacity(raw_pids.len());
        for item in raw_pids {
            let p = item.as_str().filter(|s| hex32(s))?.to_string();
            if pids.iter().any(|x| x == &p) {
                return None;
            }
            pids.push(p);
        }
        let iat = d.get("iat")?.as_int().filter(|&n| n > 0)?;
        let sig = d.str("sig").filter(|s| !s.is_empty() && s.len() <= 512)?.to_string();
        Some(ProfileRoster { v, tid, rev, pids, iat, sig })
    }

    pub fn verify_with(&self, commercial_pub: &str, expected_tid: &str, max_profiles: usize) -> bool {
        self.tid == expected_tid
            && self.pids.len() <= max_profiles
            && verify_raw_ed25519(commercial_pub, &self.signing_bytes(), &self.sig)
    }

    pub fn contains(&self, pid: &str) -> bool {
        self.pids.iter().any(|x| x == pid)
    }

    pub fn to_dict(&self) -> Dict {
        dict! {
            "v" => self.v,
            "tid" => self.tid.as_str(),
            "rev" => self.rev,
            "pids" => str_list(&self.pids),
            "iat" => self.iat,
            "sig" => self.sig.as_str(),
        }
    }
}

/// Team 根密钥（或根签名的共管管理员）为某台已加入设备签发的席位凭证
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberSeat {
    pub v: i64,
    pub tid: String,
    pub dev: String,
    pub pub_key: String,
    pub epoch: i64,
    pub by: Option<String>,
    pub sig: String,
}

impl MemberSeat {
    pub fn payload_without_ns(tid: &str, dev: &str, pub_key: &str, epoch: i64) -> Vec<u8> {
        format!("1\0{tid}\0{dev}\0{pub_key}\0{epoch}").into_bytes()
    }

    pub fn sign_with_signer(signer: &Signer, tid: &str, dev: &str, dev_pub: &str, epoch: i64) -> R<Option<MemberSeat>> {
        let Some(pub_key) = root_line(dev_pub) else { return Ok(None) };
        if !hex32(tid) || !dev_id_ok(dev) || epoch < 0 {
            return Ok(None);
        }
        let payload = Self::payload_without_ns(tid, dev, &pub_key, epoch);
        let Some(sig) = sign_with_keyfile(&signer.key, NS_SEAT, &payload)? else {
            return Ok(None);
        };
        Ok(Some(MemberSeat {
            v: 1,
            tid: tid.to_string(),
            dev: dev.to_string(),
            pub_key,
            epoch,
            by: signer.by.as_deref().and_then(root_line),
            sig,
        }))
    }

    pub fn from_dict(d: &Dict) -> Option<MemberSeat> {
        let v = d.get("v")?.as_int().filter(|&v| v == 1)?;
        let tid = d.str("tid").filter(|s| hex32(s))?.to_string();
        let dev = d.str("dev").filter(|s| dev_id_ok(s))?.to_string();
        let pub_key = root_line(&d.str("pub")?)?;
        let epoch = d.get("epoch").and_then(|e| e.as_int()).filter(|&e| e >= 0).unwrap_or(0);
        let by = match d.get("by") {
            None | Some(V::None) => None,
            Some(x) => Some(root_line(x.as_str()?)?),
        };
        let sig = d.str("sig").filter(|s| !s.is_empty() && s.len() <= 2048)?.to_string();
        Some(MemberSeat { v, tid, dev, pub_key, epoch, by, sig })
    }

    pub fn verify(&self, team_root: &str, admins: Option<&AdminList>) -> bool {
        let Some(team_root) = root_line(team_root) else { return false };
        let signer_pub = match &self.by {
            None => team_root.as_str(),
            Some(by) if by == &team_root => team_root.as_str(),
            Some(by) => match admins {
                Some(list) if list.epoch >= self.epoch && list.has(by) => by.as_str(),
                _ => return false,
            },
        };
        let payload = Self::payload_without_ns(&self.tid, &self.dev, &self.pub_key, self.epoch);
        verify_hybrid_sig(signer_pub, NS_SEAT, &payload, &self.sig)
    }

    pub fn to_dict(&self) -> Dict {
        let d = dict! {
            "v" => self.v,
            "tid" => self.tid.as_str(),
            "dev" => self.dev.as_str(),
            "pub" => self.pub_key.as_str(),
            "epoch" => self.epoch,
            "sig" => self.sig.as_str(),
        };
        if let Some(by) = &self.by {
            d.set("by", by.as_str());
        }
        d
    }
}

pub fn dev_id_ok(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn hex64_ok(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) fn email_norm_ok(e: &str) -> bool {
    e.contains('@') && e == e.to_lowercase() && e.trim() == e && !e.chars().any(char::is_control)
}

/// 商业服务端点地址：支持 `https://域名` 或 `https://地址:端口`
pub fn endpoint_ok(u: &str) -> bool {
    let trimmed = u.trim_end_matches('/');
    if trimmed.is_empty() || trimmed.len() > 256 || !trimmed.starts_with("https://") {
        return false;
    }
    if url_ok(trimmed) {
        return true;
    }
    let host = &trimmed["https://".len()..];
    !host.is_empty()
        && !host.contains('/')
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
}

/// 零知识匿名 Profile 槽位号 `pid`（32 位小写 hex，由 Team `salt` 派生：各成员设备算出来一致，商业网关无 `salt` 无法反推邮箱）
pub fn profile_pid(salt: &str, tool: &str, email: &str) -> Option<String> {
    let compact: String = salt.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    PRESENCE_SALT_RE.fullmatch(&compact)?;
    let key = from_hex(&compact)?;
    let norm_email = email.trim().to_lowercase();
    if !email_norm_ok(&norm_email) || !tools().iter().any(|t| t.name == tool) {
        return None;
    }
    let mac = hmac_sha256(&key, format!("cca-browser-pid-v1\0{tool}\0{norm_email}").as_bytes());
    Some(to_hex(&mac[..16]))
}

/// 每账号零知识备份密钥 `K_acct`（64 位小写 hex = 256-bit，由管理员 `master` 派生，按设备 `grants` 隔离下发）
pub fn derive_browser_key(master: &str, epoch: i64, tool: &str, email: &str) -> Option<String> {
    if !hex64_ok(master) || !(1..=1_000_000).contains(&epoch) {
        return None;
    }
    let key = from_hex(master)?;
    let norm_email = email.trim().to_lowercase();
    if !email_norm_ok(&norm_email) || !tools().iter().any(|t| t.name == tool) {
        return None;
    }
    let mac = hmac_sha256(&key, format!("cca-team-browser-key-v1\0{epoch}\0{tool}\0{norm_email}").as_bytes());
    Some(to_hex(&mac))
}

/// 从 `config` 或 `doc` 中读取规整后的 `browser_profiles`：`Vec<(tool_name, email)>`，仅保留 `accounts` 中现存的官方账号
pub fn doc_browser_profiles(d: &Dict) -> Vec<(&'static str, String)> {
    let (Some(bp), Some(accts)) = (d.dict("browser_profiles"), d.dict("accounts")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for t in tools().iter() {
        let (Some(list), Some(have)) = (bp.list(t.name), accts.dict(t.name)) else { continue };
        let mut seen = BTreeSet::new();
        for item in list.items() {
            if let Some(e) = item.as_str().map(|s| s.trim().to_lowercase()).filter(|e| email_norm_ok(e) && have.has(e)) {
                if seen.insert(e.clone()) {
                    out.push((t.name, e));
                }
            }
        }
    }
    out
}

/// 写成 `{tool: [email…]}`，空的返回 `None`
pub fn browser_profiles_dict(list: &[(&'static str, String)], keep: impl Fn(&str, &str) -> bool) -> Option<Dict> {
    let out = Dict::new();
    for t in tools().iter() {
        let es: Vec<&str> = list.iter().filter(|(x, e)| *x == t.name && keep(x, e)).map(|(_, e)| e.as_str()).collect();
        if !es.is_empty() {
            out.set(t.name, str_list(es));
        }
    }
    (!out.is_empty()).then_some(out)
}

pub fn put_browser_profiles(config: &Dict, list: &[(&'static str, String)]) {
    match browser_profiles_dict(list, |_, _| true) {
        Some(m) => config.set("browser_profiles", m),
        None => {
            config.pop("browser_profiles");
        }
    }
}

/// 读取某账号当前的备份密钥纪元（默认 `1`）
pub fn key_epoch_of(config: &Dict, tool: &str, email: &str) -> i64 {
    config
        .dict("browser_key_epochs")
        .and_then(|m| m.dict(tool))
        .and_then(|r| r.get(email))
        .and_then(|v| v.as_int())
        .filter(|&n| (1..=1_000_000).contains(&n))
        .unwrap_or(1)
}

/// 清理已从 `config.accounts` 移除的账号留在 `browser_profiles` / `browser_key_epochs` / `browser_configs` 里的陈旧项
pub fn prune_stale_browser_config(config: &Dict) {
    browserconf::prune(config);
    if config.has("browser_profiles") {
        let clean = doc_browser_profiles(config);
        put_browser_profiles(config, &clean);
    }
    if let (Some(ep), Some(accts)) = (config.dict("browser_key_epochs"), config.dict("accounts")) {
        let next = Dict::new();
        for t in tools().iter() {
            let (Some(rows), Some(have)) = (ep.dict(t.name), accts.dict(t.name)) else { continue };
            let kept = Dict::new();
            for (e, v) in rows.items() {
                if have.has(&e) && v.as_int().is_some_and(|n| (2..=1_000_000).contains(&n)) {
                    kept.set(&*e, v);
                }
            }
            if !kept.is_empty() {
                next.set(t.name, kept);
            }
        }
        if next.is_empty() {
            config.pop("browser_key_epochs");
        } else {
            config.set("browser_key_epochs", next);
        }
    }
}

/// `doc.rs` 的 `doc_problems` 用的结构校验：只验样子和上界（不因版本演进或证书过期作废整份 Team 配置）
pub fn doc_browser_problems(doc: &Dict) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(bs) = doc.get("browser_service") {
        let ok = bs.as_dict().is_some_and(|d| {
            let ep_ok = d.get("endpoint").is_none_or(|u| u.as_str().is_some_and(|s| s.is_empty() || endpoint_ok(s)));
            let pins_ok = d.get("pins").is_none_or(|p| {
                p.as_list().is_some_and(|l| {
                    l.len() <= 4 && l.items().iter().all(|x| x.as_str().is_some_and(|s| PRESENCE_PIN_RE.fullmatch(s).is_some()))
                })
            });
            let grant_ok = d.get("grant").is_none_or(|g| g.is_none() || g.is_dict());
            let roster_ok = d.get("roster").is_none_or(|r| r.is_none() || r.is_dict());
            let seat_ok = d.get("seat").is_none_or(|s| s.is_none() || s.is_dict());
            let admins_ok = d.get("admins").is_none_or(|a| a.is_none() || a.is_dict());
            ep_ok && pins_ok && grant_ok && roster_ok && seat_ok && admins_ok
        });
        if !ok {
            out.push("browser_service 不对".into());
        }
    }
    if let Some(bp) = doc.get("browser_profiles") {
        let ok = bp.as_dict().is_some_and(|m| {
            m.values().iter().all(|l| {
                l.as_list().is_some_and(|l| {
                    l.len() <= 10_000 && l.items().iter().all(|x| x.as_str().is_some_and(|e| e.len() <= 256 && email_norm_ok(e)))
                })
            })
        });
        if !ok {
            out.push("browser_profiles 不对".into());
        }
    }
    if let Some(bk) = doc.get("browser_keys") {
        let ok = bk.as_dict().is_some_and(|m| {
            m.values().iter().all(|rows| {
                rows.as_dict().is_some_and(|rows| {
                    rows.items().iter().all(|(e, entry)| {
                        email_norm_ok(e)
                            && entry.as_dict().is_some_and(|d| {
                                d.get("epoch").and_then(|n| n.as_int()).is_some_and(|n| (1..=1_000_000).contains(&n))
                                    && d.str("key").is_some_and(|k| hex64_ok(&k))
                            })
                    })
                })
            })
        });
        if !ok {
            out.push("browser_keys 不对".into());
        }
    }
    out.extend(browserconf::problems(doc));
    out
}

/// `browser_service` 里管理员的设备的名单（在 Team 里的编号）：跟着配置发给每台设备。4.1.2 起的 cca 先看 [`OWNER`]，以前的只认它
const LEAD: &str = "lead";

/// `browser_service` 里建 Team 的那台设备（在 Team 里的编号，4.1.2 起）：两台设备同时用了一个账号的浏览器时只有它的为准，给了管理员身份的
/// 和成员一样（维护者 2026-12-21 定的）。以前的 cca 不认它，发布时原样留着
const OWNER: &str = "owner";

/// 管理员的设备：建 Team 的那台（n 是 0）和给了管理员身份的
fn lead_of(a: &Dict) -> V {
    let admins = a.dict("admins").unwrap_or_default();
    let devs = a.dict("devices").unwrap_or_default();
    let first = |d: &V| d.as_dict().and_then(|d| d.get("n")).and_then(|n| n.as_int()) == Some(0);
    let mut out: Vec<String> =
        devs.items().iter().filter(|(dev, d)| first(d) || admins.has(dev)).map(|(dev, _)| dev.to_string()).collect();
    out.sort();
    V::List(str_list(&out))
}

/// 建 Team 的那台（n 是 0）；还没登记好的是 None
fn owner_of(a: &Dict) -> Option<V> {
    let devs = a.dict("devices").unwrap_or_default();
    let first = |d: &V| d.as_dict().and_then(|d| d.get("n")).and_then(|n| n.as_int()) == Some(0);
    devs.items().iter().find(|(_, d)| first(d)).map(|(dev, _)| V::from(dev.to_string().as_str()))
}

/// 名单、建 Team 的那台还没写进配置，或者换过了：要发布一次
pub fn lead_due(a: &Dict) -> bool {
    let bs = a.dict("config").and_then(|c| c.dict("browser_service"));
    let same = |b: &Dict, k: &str, v: &V| b.get(k).is_some_and(|x| x.py_eq(v));
    bs.is_some_and(|b| !same(&b, LEAD, &lead_of(a)) || owner_of(a).is_some_and(|o| !same(&b, OWNER, &o)))
}

/// 发布以前配置里的名单和建 Team 的那台（还没写进去的是 None）：这一次没发到每台设备时由 [`lead_back`] 放回去，`lead_due` 下一趟还算没发过
pub fn lead_held(a: &Dict) -> [Option<V>; 2] {
    let bs = a.dict("config").and_then(|c| c.dict("browser_service"));
    [LEAD, OWNER].map(|k| bs.as_ref().and_then(|b| b.get(k)))
}

/// 放回 [`lead_held`] 记下的那一份
pub fn lead_back(a: &Dict, held: [Option<V>; 2]) {
    if let Some(bs) = a.dict("config").and_then(|c| c.dict("browser_service")) {
        for (k, v) in [LEAD, OWNER].into_iter().zip(held) {
            match v {
                Some(v) => bs.set(k, v),
                None => {
                    bs.pop(k);
                }
            }
        }
    }
}

/// 在管理员发布前为已登记公钥的设备补齐（或刷新）`seat` 缓存，使 `build_doc` 保持纯函数与摘要稳定；管理员的设备的名单也在这里写好
pub fn ensure_device_seats(t: &Team, a: &Dict, signer: &Signer) -> R<()> {
    let Some(bs) = a.dict("config").and_then(|c| c.dict("browser_service")) else { return Ok(()) };
    bs.set(LEAD, lead_of(a));
    if let Some(o) = owner_of(a) {
        bs.set(OWNER, o);
    }
    let epoch = a.get("admins_epoch").and_then(|e| e.as_int()).unwrap_or(0);
    let devs = a.dict("devices").unwrap_or_default();
    for (dev_id, row) in devs.items() {
        let Some(d) = row.as_dict() else { continue };
        let dev_pub = match d.str("pub").and_then(|p| root_line(&p)) {
            Some(p) => p,
            None if *dev_id == *t.dev => match pub_line(&t.path("id_ed25519")).ok().and_then(|p| root_line(&p)) {
                Some(p) => {
                    d.set("pub", p.as_str());
                    p
                }
                None => continue,
            },
            None => continue,
        };
        let reuse = d.dict("seat").and_then(|s| MemberSeat::from_dict(&s)).is_some_and(|s| {
            s.tid == t.id
                && s.dev == *dev_id
                && s.pub_key == dev_pub
                && s.epoch == epoch
                && s.by == signer.by.as_deref().and_then(root_line)
        });
        if reuse {
            continue;
        }
        if let Some(seat) = MemberSeat::sign_with_signer(signer, &t.id, &dev_id, &dev_pub, epoch)? {
            d.set("seat", seat.to_dict());
        }
    }
    Ok(())
}

/// `build_doc` 调用：将 `browser_service`、`browser_profiles` 和按 `accounts`（该设备获授账号）过滤的 `browser_keys`、`browser_configs` 注入 `doc`
pub fn inject_device_browser_fields(t: &Team, a: &Dict, dev: &Dict, granted_accounts: &Dict, doc: &Dict) {
    let config = a.dict("config").unwrap_or_default();
    let master = a.str("master").map(|s| s.to_string()).unwrap_or_default();
    let profiles = doc_browser_profiles(&config);
    if let Some(bp) = browser_profiles_dict(&profiles, |x, e| granted_accounts.dict(x).is_some_and(|m| m.has(e))) {
        doc.set("browser_profiles", bp);
    }
    browserconf::inject(&config, &profiles, granted_accounts, doc);
    // 只有已启用独立浏览器的获授账号才下发 browser_keys（最小权限隔离）
    if hex64_ok(&master) && !profiles.is_empty() {
        let bk = Dict::new();
        for tool in tools().iter() {
            let Some(have) = granted_accounts.dict(tool.name) else { continue };
            let rows = Dict::new();
            for (_, e) in profiles.iter().filter(|(x, e)| *x == tool.name && have.has(e)) {
                let epoch = key_epoch_of(&config, tool.name, e);
                if let Some(k) = derive_browser_key(&master, epoch, tool.name, e) {
                    rows.set(e.as_str(), dict! { "epoch" => epoch, "key" => k.as_str() });
                }
            }
            if !rows.is_empty() {
                bk.set(tool.name, rows);
            }
        }
        if !bk.is_empty() {
            doc.set("browser_keys", bk);
        }
    }
    if let Some(bs) = config.dict("browser_service") {
        let out_bs = bs.copy();
        if let Some(seat) = dev.dict("seat") {
            out_bs.set("seat", seat);
        }
        if let Some(adm) = load_quiet(&t.path("admins.json")).and_then(|v| v.as_dict()) {
            if let (Some(list), Some(sig)) = (adm.str("list"), adm.str("sig")) {
                out_bs.set("admins", dict! { "list" => &*list, "sig" => &*sig });
            }
        }
        doc.set("browser_service", out_bs);
    }
}

/// 一个 Team 在本机可读到的有效配置视图（既支持已接同步服务器的 `doc.json`，也支持未接服务器的单机本地管理员 `admin.json`）
pub struct TeamBrowserView {
    pub team: Team,
    pub salt: String,
    /// 手里的配置是第几版（没接上同步服务器的是 0）：和 Team 同步过、换上了新的就变
    pub seq: i64,
    pub doc: Dict,
    pub grant: Option<PlanGrant>,
    pub roster: Option<ProfileRoster>,
    pub seat: Option<MemberSeat>,
    pub endpoint: String,
    pub pins: Vec<String>,
}

impl TeamBrowserView {
    pub fn is_activated(&self) -> bool {
        self.grant.is_some()
    }

    pub fn is_paid(&self) -> bool {
        self.grant.as_ref().is_some_and(PlanGrant::is_paid)
    }

    pub fn max_profiles(&self) -> usize {
        self.grant.as_ref().map_or(FREE_MAX_PROFILES, PlanGrant::effective_max_profiles)
    }

    pub fn enabled_profiles(&self) -> Vec<(&'static str, String)> {
        doc_browser_profiles(&self.doc)
    }
}

/// 纯内存（无子进程、无临时文件、`CCA_RO=1` 与 `FROM scratch` 容器均安全）验根密钥签名的 `admins` 名单
pub fn verify_admins_pure(root: &str, tid: &str, v: &Dict) -> Option<AdminList> {
    let (list, sig) = (v.str("list")?.to_string(), v.str("sig")?.to_string());
    let d = json::loads(&list).ok()?.as_dict()?;
    let epoch = d.get("epoch")?.as_int().filter(|e| (1..SEQ_MAX).contains(e))?;
    if !d.get("v").is_some_and(|x| x.py_eq(&V::Int(1))) || d.str("team").as_deref() != Some(tid) {
        return None;
    }
    let mut admins = Vec::new();
    for item in d.list("admins")?.items() {
        let a = item.as_dict()?;
        admins.push((root_line(&a.str("pub")?)?, a.str("name").filter(|n| team_name_ok(n))?.to_string()));
    }
    let root_blob = sshsig::key_blob(&root_line(root)?)?;
    let armored = b64decode(&sig, true).ok()?;
    let mut signed_msg = b"cca-team-admins-v1\0".to_vec();
    signed_msg.extend_from_slice(list.as_bytes());
    if !sshsig::ssh_verify(&root_blob, "cca-team", &signed_msg, &armored) {
        return None;
    }
    Some(AdminList { list, sig, epoch, admins })
}

fn view_from_doc(t: Team, seq: i64, doc: Dict) -> TeamBrowserView {
    let salt = doc.str("salt").map(|s| s.to_string()).unwrap_or_default();
    let comm_pub = commercial_pubkey();
    let bs = doc.dict("browser_service");
    let endpoint = bs
        .as_ref()
        .and_then(|b| b.str("endpoint"))
        .map(|s| s.trim_end_matches('/').to_string())
        .filter(|s| endpoint_ok(s))
        .unwrap_or_default();
    let pins: Vec<String> = bs
        .as_ref()
        .and_then(|b| b.list("pins"))
        .map(|l| {
            l.items()
                .into_iter()
                .filter_map(|x| x.as_str().map(String::from))
                .filter(|p| PRESENCE_PIN_RE.fullmatch(p).is_some())
                .collect()
        })
        .unwrap_or_default();
    let grant = bs
        .as_ref()
        .and_then(|b| b.dict("grant"))
        .and_then(|g| PlanGrant::from_dict(&g))
        .filter(|g| g.verify_with(&comm_pub, &t.id, Some(&t.root)));
    let max_p = grant.as_ref().map_or(FREE_MAX_PROFILES, PlanGrant::effective_max_profiles);
    let roster = bs
        .as_ref()
        .and_then(|b| b.dict("roster"))
        .and_then(|r| ProfileRoster::from_dict(&r))
        .filter(|r| r.verify_with(&comm_pub, &t.id, max_p));
    let admins = bs
        .as_ref()
        .and_then(|b| b.dict("admins"))
        .or_else(|| load_quiet(&t.path("admins.json")).and_then(|v| v.as_dict()))
        .and_then(|a| verify_admins_pure(&t.root, &t.id, &a));
    let seat = bs
        .as_ref()
        .and_then(|b| b.dict("seat"))
        .and_then(|s| MemberSeat::from_dict(&s))
        .filter(|s| s.tid == t.id && s.verify(&t.root, admins.as_ref()));
    TeamBrowserView { team: t, salt, seq, doc, grant, roster, seat, endpoint, pins }
}

/// 读取某个 Team 的浏览器鉴权视图（`CCA_RO=1` 安全：只读不写）
pub fn load_team_browser_view(t: &Team) -> Option<TeamBrowserView> {
    let gs = grants();
    if let Some(g) = gs.iter().find(|g| g.id == t.id) {
        // 建 Team 的设备改了、还没发布到（或者还没同步回来）的，照自己的 admin.json。同步到的比自己上次发布的还新，是别的管理员改过、发布了的
        //（刚启用、移出了一个账号）：自己这一份要等下次在这台上管 Team 时才取新的，照同步到的
        let doc = g.doc.copy();
        if t.role == Role::Admin {
            if let Some(a) = load_quiet(&t.path("admin.json")).and_then(|v| v.as_dict()) {
                let dev = a.dict("devices").and_then(|ds| ds.dict(&t.dev)).unwrap_or_default();
                if dev.get("seq").and_then(|n| n.as_int()).unwrap_or(0) >= g.seq {
                    let accts = doc.dict("accounts").unwrap_or_default();
                    inject_device_browser_fields(t, &a, &dev, &accts, &doc);
                }
            }
        }
        return Some(view_from_doc(t.clone(), g.seq, doc));
    }
    // 未接同步服务器的单机本地 Team（`url == ""` 且是管理员）：直接从 admin.json 合成视图，免 VPS 开箱即用
    if !t.attached() && t.role == Role::Admin {
        let a = load_quiet(&t.path("admin.json"))?.as_dict()?;
        let config = a.dict("config").unwrap_or_default();
        let accts = config.dict("accounts").unwrap_or_default();
        let dev = a.dict("devices").and_then(|ds| ds.dict(&t.dev)).unwrap_or_default();
        let doc = dict! {
            "v" => 1,
            "name" => t.name.as_str(),
            "salt" => a.at("salt"),
            "accounts" => accts.copy(),
        };
        inject_device_browser_fields(t, &a, &dev, &accts, &doc);
        return Some(view_from_doc(t.clone(), 0, doc));
    }
    None
}

/// 本机全部 Team 的浏览器鉴权视图（按加入先后）
pub fn all_team_browser_views() -> Vec<TeamBrowserView> {
    teams().iter().filter_map(load_team_browser_view).collect()
}

/// 本机已激活了免费版浏览器服务（`plan == "free"`）的 Team 列表（商业付费版 Team 不计入此配额）
pub fn active_free_browser_teams() -> Vec<String> {
    all_team_browser_views().into_iter().filter(|v| v.is_activated() && !v.is_paid()).map(|v| v.team.id).collect()
}

/// 给 `team_row`（`cca team ls --json` 与 `_gui state` 的 `config.teams`）附上的只读商业配额摘要（绝不露密钥）。
/// 叫法、档位、往上一档照 `plans.rs`：界面不自己算，也不写死哪一档给多少
pub fn team_plan_summary(t: &Team) -> V {
    let Some(view) = load_team_browser_view(t) else {
        return V::None;
    };
    let used = view.enabled_profiles();
    if !view.is_activated() && used.is_empty() {
        return V::None;
    }
    let bp = browser_profiles_dict(&used, |_, _| true).unwrap_or_default();
    let configs = configs_brief(&view, &used);
    let idle = idle_profiles(t, &view, &used);
    match &view.grant {
        Some(g) => V::Dict(dict! {
            "activated" => true,
            "plan" => g.plan.as_str(),
            "label" => plan_label(&g.plan),
            "tier" => tier_of(&g.plan),
            "next" => next_doc(&g.plan, g.effective_max_profiles() as i64),
            "paid" => g.is_paid(),
            "max_profiles" => g.effective_max_profiles() as i64,
            "used_profiles" => used.len() as i64,
            "max_seats" => SEATS,
            "vault_versions" => if g.has_cloud() { g.vault_versions } else { 0 },
            "vault_max_bytes" => if g.has_cloud() { g.vault_max_bytes } else { 0 },
            "expires_epoch" => g.expires().map_or(V::None, V::from),
            "expired" => g.is_expired_at(now()),
            "later" => later_doc(&later_of(view.doc.dict("browser_service").as_ref())),
            "endpoint" => if view.endpoint.is_empty() { V::None } else { V::from(view.endpoint.as_str()) },
            "browser_profiles" => bp,
            "browser_configs" => configs,
            "idle_profiles" => idle,
        }),
        None => V::Dict(dict! {
            "activated" => false,
            "plan" => FREE.id,
            "label" => FREE.label,
            "tier" => FREE.tier,
            "next" => next_doc(FREE.id, FREE.profiles),
            "paid" => false,
            "max_profiles" => FREE_MAX_PROFILES as i64,
            "used_profiles" => used.len() as i64,
            "max_seats" => V::None,
            "vault_versions" => V::None,
            "vault_max_bytes" => V::None,
            "expires_epoch" => V::None,
            "expired" => false,
            "later" => later_doc(&[]),
            "endpoint" => V::None,
            "browser_profiles" => bp,
            "browser_configs" => configs,
            "idle_profiles" => idle,
        }),
    }
}

/// 这个 Team 里还没启用独立浏览器的账号（`{工具: [邮箱]}`）：界面的「启用账号」列它们。只有管得了它的设备定得了，成员的是 None
fn idle_profiles(t: &Team, view: &TeamBrowserView, used: &[(&'static str, String)]) -> V {
    if !is_admin(t) {
        return V::None;
    }
    let accounts = view.doc.dict("accounts").unwrap_or_default();
    let mut idle = Vec::new();
    for x in tools().iter() {
        for (email, _) in accounts.dict(x.name).map(|m| m.items()).unwrap_or_default() {
            let email = email.trim().to_lowercase();
            if !used.iter().any(|(u, e)| *u == x.name && *e == email) {
                idle.push((x.name, email));
            }
        }
    }
    V::Dict(browser_profiles_dict(&idle, |_, _| true).unwrap_or_default())
}

/// 给启用了独立浏览器的账号定的配置：`{工具: {邮箱: {rev, at_epoch, by, model, chip}}}`（还没定的不写）
fn configs_brief(view: &TeamBrowserView, used: &[(&'static str, String)]) -> Dict {
    let out = Dict::new();
    if used.is_empty() || !view.doc.has(browserconf::KEY) {
        return out;
    }
    let models = crate::cmd::browser::config::models();
    for (tool, email) in used {
        let Some(c) = crate::cmd::browser::config::TeamConfig::of(view, tool, email) else { continue };
        let rows = out.dict(tool).unwrap_or_default();
        rows.set(email.as_str(), c.brief(&models));
        out.set(*tool, rows);
    }
    out
}

/// 管理员手里这个 Team 现在的套餐（没激活的当免费版）
pub fn plan_id_of(t: &Team, config: &Dict) -> String {
    grant_of(t, config).map_or(FREE.id.to_string(), |g| g.plan)
}

/// 管理员的 config 里签名对得上的套餐凭证
fn grant_of(t: &Team, config: &Dict) -> Option<PlanGrant> {
    config
        .dict("browser_service")
        .and_then(|b| b.dict("grant"))
        .and_then(|g| PlanGrant::from_dict(&g))
        .filter(|g| g.verify_with(&commercial_pubkey(), &t.id, Some(&t.root)))
}

/// 单个账号在 Team 中的浏览器备份/云同步密钥与离线许可证信息
#[derive(Clone, Debug)]
pub struct AccountBrowserAccess {
    pub tid: String,
    pub team_name: String,
    /// 照的是 Team 的第几版配置（[`TeamBrowserView::seq`]）
    pub seq: i64,
    /// Team 的随机数（授权的盐从它派生，网关没有）
    pub salt: String,
    pub id_key_path: String,
    pub pid: String,
    pub key_epoch: i64,
    pub key_hex: String,
    pub endpoint: String,
    pub pins: Vec<String>,
    pub grant: Option<PlanGrant>,
    pub roster: Option<ProfileRoster>,
    pub seat: Option<MemberSeat>,
    /// 这台设备管得了这个 Team
    pub admin: bool,
    /// 这台设备是建 Team 的那台：只有它往云端存自己点的备份、「全部备份」（4.1.2 起）
    pub creator: bool,
    /// 以前的管理员发的名单（在 Team 里的编号）：配置里还没有 [`Self::owner`] 时照它（browser/sync.rs）
    pub lead: Vec<String>,
    /// 建 Team 的那台（在 Team 里的编号，4.1.2 起的管理员发的）：两台设备同时用了这个账号的浏览器时只有它的为准
    pub owner: Option<String>,
}

impl AccountBrowserAccess {
    /// 两台设备同时用了这个账号的浏览器时以这台（在 Team 里的编号）的为准：建 Team 的那台（`browser_service.owner`，4.1.2 起）。
    /// 4.1.2 以前的管理员发的配置里没有它：照以前，名单里的管理员的设备都算；名单也没发过的只知道自己是不是
    pub fn leads(&self, dev: &str) -> bool {
        match &self.owner {
            Some(o) => o == dev,
            None => self.lead.iter().any(|d| d == dev) || (self.admin && self.seat.as_ref().is_some_and(|s| s.dev == dev)),
        }
    }
}

/// 查找某个 `(tool, email)` 归属的 Team 浏览器视图（优先按 `policy_sources` 匹配已同步 Team，再匹配单机未挂载本地 Team）。
/// `views` 是 `all_team_browser_views()`：一次看很多账号时（`_gui state`）只验一遍签名
pub fn find_in<'a>(views: &'a [TeamBrowserView], tool: &Tool, email: &str) -> Option<&'a TeamBrowserView> {
    let norm = email.trim().to_lowercase();
    if norm.is_empty() {
        return None;
    }
    if let Some(tid) = policy_sources(tool).str(&norm) {
        return views.iter().find(|v| v.team.id == *tid);
    }
    views
        .iter()
        .find(|v| !v.team.attached() && v.doc.dict("accounts").and_then(|a| a.dict(tool.name)).is_some_and(|m| m.has(&norm)))
}

/// 这台设备给这个账号「全部备份」、往云端存自己点的备份（4.1.2 起，维护者 2026-12-21 定的）：不是 Team 给的，或者给它的 Team 是这台建的。
/// 成员、给了管理员身份的设备只同步。给它的 Team 读不出来的（刚退出）照不是 Team 给的
pub fn owns(tool: &Tool, email: &str) -> bool {
    match policy_sources(tool).str(&email.trim().to_lowercase()) {
        Some(tid) => load_team(&tid).is_none_or(|t| t.role == Role::Admin),
        None => true,
    }
}

/// 激活了浏览器服务的 Team，照加入的先后
pub fn live_marks() -> Vec<Mark> {
    all_team_browser_views().iter().filter_map(mark_of).collect()
}

/// 账号所在的 Team；不在 Team 里的、Team 没激活浏览器服务的是 None（启动时的横幅）
pub fn account_mark(tool: &Tool, email: &str) -> Option<Mark> {
    find_in(&all_team_browser_views(), tool, email).and_then(mark_of)
}

fn mark_of(v: &TeamBrowserView) -> Option<Mark> {
    let g = v.grant.as_ref()?;
    Some(Mark { id: g.plan.clone(), late: g.is_expired_at(now()), name: v.team.name.clone() })
}

/// 为什么这个账号现在用不了独立浏览器（安装引导照它给下一步：browser/setup.rs）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// 没加进槽位，还有空位
    Slot,
    /// 没加进槽位，槽位满了；或者排在上限后面
    Full,
    /// 免费的 Team 太多
    FreeTeams,
    /// 槽位还没签进网关的名册（名册没有、签名不对的也是）：再对一遍就好
    Roster,
    /// 这台设备还没拿到它的备份密钥（没同步过）
    NoKey,
}

/// 这个账号启用了独立浏览器没有：启用了的是它的密钥和凭证；没启用的（不在激活过的 Team 里、没轮到名额）是 None，用本机的 Google Chrome。
/// 启用了、这会儿还用不了的（名单没和网关对上、这台设备没同步到它的配置）是 Err：资料在独立浏览器那边，不能悄悄换成 Chrome
pub fn resolve_account_browser(tool: &Tool, email: &str) -> Result<Option<AccountBrowserAccess>, (&'static str, String)> {
    slot_in(&all_team_browser_views(), tool, email).map_err(|why| ("browser_quota", why))
}

/// 同 `resolve_account_browser`，看给的这几份视图
pub fn slot_in(views: &[TeamBrowserView], tool: &Tool, email: &str) -> Result<Option<AccountBrowserAccess>, String> {
    match resolve_in(views, tool, email) {
        Ok(a) => Ok(a),
        Err((Block::Roster | Block::NoKey, why)) => Err(why),
        Err(_) => Ok(None),
    }
}

/// 管理员看到的是怎么做，成员看到的是请谁做
fn slot_hint(view: &TeamBrowserView) -> String {
    if is_admin(&view.team) {
        "运行 cca browser setup，按提示给它启用".into()
    } else {
        format!("请「{}」的管理员给它启用", view.team.name)
    }
}

/// 同 `resolve_account_browser`，看给的这几份视图；用不了时带着是哪一种
pub fn resolve_in(views: &[TeamBrowserView], tool: &Tool, email: &str) -> Result<Option<AccountBrowserAccess>, (Block, String)> {
    let norm = email.trim().to_lowercase();
    let Some(view) = find_in(views, tool, &norm) else {
        return Ok(None);
    };
    let enabled = view.enabled_profiles();
    if !view.is_activated() && enabled.is_empty() {
        return Ok(None);
    }
    // 1. 免费 Team 总数检查：若该 Team 是免费版，它必须位于本机前 FREE_MAX_TEAMS（2）个激活的免费 Team 内
    if !view.is_paid() {
        let free_ids = views.iter().filter(|v| v.is_activated() && !v.is_paid()).map(|v| &v.team.id);
        if let Some(pos) = free_ids.into_iter().position(|id| id == &view.team.id) {
            if pos >= FREE_MAX_TEAMS {
                return Err((
                    Block::FreeTeams,
                    format!(
                        "免费版最多在 {FREE_MAX_TEAMS} 个 Team 里用，「{}」是多出来的那个：给它换成付费的套餐，或者退出不用的免费 Team",
                        view.team.name
                    ),
                ));
            }
        }
    }
    // 2. 单 Team 独立 Profile 槽位检查
    let max_p = view.max_profiles();
    let pos = enabled.iter().position(|(x, e)| *x == tool.name && *e == norm);
    let label = view.grant.as_ref().map_or(FREE.label.to_string(), |g| plan_label(&g.plan));
    let Some(idx) = pos else {
        let full = enabled.len() >= max_p;
        return Err((
            if full { Block::Full } else { Block::Slot },
            format!(
                "「{}」还没有给 {} 账号 {norm} 启用独立浏览器（{label} 套餐，已用 {}/{max_p}；终端里照常能用）：{}{}",
                view.team.name,
                tool.label,
                enabled.len(),
                slot_hint(view),
                if full { "，或者升级套餐" } else { "" }
            ),
        ));
    };
    let admin = is_admin(&view.team);
    let behind = || {
        let how = if admin {
            "升级套餐，或者把不用的账号移出去"
        } else {
            "请它的管理员升级套餐，或者移出不用的账号"
        };
        let name = &view.team.name;
        let why = format!("「{name}」的 {label} 套餐最多 {max_p} 个独立浏览器，{} 账号 {norm} 排在后面：{how}", tool.label);
        Err((Block::Full, why))
    };
    if idx >= max_p {
        return behind();
    }
    let Some(pid) = profile_pid(&view.salt, tool.name, &norm) else {
        return Err((Block::NoKey, format!("这台 Mac 上「{}」的配置不完整：先运行 cca team sync 同步一次", view.team.name)));
    };
    // 激活过的 Team：这个账号要在网关签的名册里
    if view.is_activated() && !view.roster.as_ref().is_some_and(|r| r.contains(&pid)) {
        // 成员只看得到分给自己的账号，数不出排第几：名册满了、里面没有它，就是排在名额后面
        if !admin && view.roster.as_ref().is_some_and(|r| r.pids.len() >= max_p) {
            return behind();
        }
        return Err((
            Block::Roster,
            format!(
                "{} 账号 {norm} 启用过了，名单还没有和授权网关对上：请「{}」的管理员运行 cca team browser-profile {} sync",
                tool.label,
                view.team.name,
                &view.team.id[..8]
            ),
        ));
    }
    let key_entry = view.doc.dict("browser_keys").and_then(|m| m.dict(tool.name)).and_then(|r| r.dict(&norm));
    let (key_epoch, key_hex) = match key_entry {
        Some(d) => (
            d.get("epoch").and_then(|n| n.as_int()).unwrap_or(1),
            d.str("key").map(|s| s.to_string()).filter(|k| hex64_ok(k)).unwrap_or_default(),
        ),
        None => (1, String::new()),
    };
    if key_hex.is_empty() {
        return Err((
            Block::NoKey,
            format!(
                "这台设备还没有拿到「{}」给 {} 账号 {norm} 的浏览器配置：先运行 cca team sync 同步一次",
                view.team.name, tool.label
            ),
        ));
    }
    Ok(Some(AccountBrowserAccess {
        tid: view.team.id.clone(),
        team_name: view.team.name.clone(),
        seq: view.seq,
        salt: view.salt.clone(),
        id_key_path: view.team.path("id_ed25519"),
        pid,
        key_epoch,
        key_hex,
        endpoint: view.endpoint.clone(),
        pins: view.pins.clone(),
        grant: view.grant.clone(),
        roster: view.roster.clone(),
        seat: view.seat.clone(),
        admin,
        creator: view.team.role == Role::Admin,
        lead: view
            .doc
            .dict("browser_service")
            .and_then(|b| b.list(LEAD))
            .map(|l| l.items().iter().filter_map(|x| x.as_str().map(String::from)).collect())
            .unwrap_or_default(),
        owner: view.doc.dict("browser_service").and_then(|b| b.str(OWNER)).map(|s| s.to_string()),
    }))
}

/// 按 `(tid, pid, epoch)` 在本机已加入的 Team 配置中查找 `.ccab` 免口令导入所需的解密密钥（导入文件只给了 `tid` 和匿名 `pid` 时也能精准匹配）
pub fn find_team_key_for_pack(tid: &str, pid: &str, epoch: i64) -> Option<(String, &'static str, String)> {
    let t = load_team(tid)?;
    let view = load_team_browser_view(&t)?;
    let bk = view.doc.dict("browser_keys")?;
    for tool in tools().iter() {
        let Some(rows) = bk.dict(tool.name) else { continue };
        for (email, entry) in rows.items() {
            let Some(d) = entry.as_dict() else { continue };
            let ep = d.get("epoch").and_then(|n| n.as_int()).unwrap_or(1);
            let Some(k) = d.str("key").filter(|k| hex64_ok(k)) else { continue };
            if ep == epoch && profile_pid(&view.salt, tool.name, &email).as_deref() == Some(pid) {
                return Some((k.to_string(), tool.name, email.to_string()));
            }
        }
    }
    None
}

/// 经哪个 Team 下载内核：第一个激活过的
pub fn active_kernel_service_team() -> Option<TeamBrowserView> {
    all_team_browser_views().into_iter().find(gives_kernel)
}

/// 这个 Team 能不能用来下载内核：激活过、这台设备的凭证发下来了。哪一档都行，到期了的也行
pub fn gives_kernel(v: &TeamBrowserView) -> bool {
    v.is_activated() && v.seat.is_some()
}

/// 这个 Team 的授权网关：（地址，证书指纹）。离线激活的没有记着，用官方的
pub fn service_of(v: &TeamBrowserView) -> Result<(String, Vec<String>), (&'static str, String)> {
    gateway_of(v.doc.dict("browser_service").as_ref(), None, None)
}

// ---- 与官方商业网关的 HTTPS 签名通信 ----

/// 向商业网关发送 `NS_REQ` 签名的 JSON 请求（支持 `pins` 自签证书钉住，与 `presence_post` 一致直连不走账号代理）
pub fn commercial_post(
    endpoint: &str,
    pins: &[String],
    path_rel: &str,
    key_path: Option<&str>,
    payload: &Dict,
    timeout: i64,
) -> R<(i64, Dict)> {
    let doc = payload.copy();
    doc.set("v", 1);
    doc.set("ts", time().trunc() as i64);
    doc.set("nonce", token_hex(16));
    let mut headers: Vec<String> = ["-H".into(), "Content-Type: application/json".into(), "-H".into(), "Expect:".into()].to_vec();
    if let Some(kp) = key_path {
        let Some((key_file, fp)) = key_at(kp)? else {
            return Ok((0, dict! { "error" => "sign" }));
        };
        doc.set("key", fp);
        let body = json::dumps(&V::Dict(doc), json::Fmt::new().utf8().compact());
        let req_msg = format!("POST\0/{}\0{}", path_rel.trim_start_matches('/'), sha256_hex(body.as_bytes()));
        let Some(sig) = sign_with_keyfile(&key_file, NS_REQ, req_msg.as_bytes())? else {
            return Ok((0, dict! { "error" => "sign" }));
        };
        headers.extend(["-H".into(), format!("X-Cca-Sig: {sig}")]);
        return past_misdirected(&MISDIRECTED_WAITS, || {
            commercial_curl(endpoint, pins, path_rel, &headers, Some(body.as_bytes()), timeout)
        });
    }
    let body = json::dumps(&V::Dict(doc), json::Fmt::new().utf8().compact());
    past_misdirected(&MISDIRECTED_WAITS, || commercial_curl(endpoint, pins, path_rel, &headers, Some(body.as_bytes()), timeout))
}

/// 碰到 421 隔多久再送（毫秒）；这几次都是 421 就照报
const MISDIRECTED_WAITS: [u64; 4] = [100, 300, 600, 1000];

/// 网关重起的那几秒里，CDN 连到反向代理（Traefik）的连接用的是默认的 TLS 选项；网关回来以后，这些连接送来的它都回 421，要等连接断开才好。
/// 请求没有到网关（nonce 没有用掉），别的连接是好的，所以同一份再送一次就行，存云端备份也一样（RFC 9110 15.5.20）
fn past_misdirected<T>(waits: &[u64], mut send: impl FnMut() -> R<(i64, T)>) -> R<(i64, T)> {
    for ms in waits {
        let got = send()?;
        if got.0 != 421 {
            return Ok(got);
        }
        std::thread::sleep(std::time::Duration::from_millis(*ms));
        signal::check()?;
    }
    send()
}

/// 向商业网关传输二进制密文（云端零知识 Vault 的 `PUT` / `GET`）
pub fn commercial_raw(
    method: &str,
    endpoint: &str,
    pins: &[String],
    path_rel: &str,
    key_path: &str,
    auth_meta: &Dict,
    body: Option<&[u8]>,
    timeout: i64,
) -> R<(i64, Vec<u8>)> {
    let Some((key_file, fp)) = key_at(key_path)? else {
        return Ok((0, Vec::new()));
    };
    let meta = auth_meta.copy();
    meta.set("v", 1);
    meta.set("key", fp);
    meta.set("ts", time().trunc() as i64);
    meta.set("nonce", token_hex(16));
    let meta_json = json::dumps(&V::Dict(meta), json::Fmt::new().utf8().compact());
    let meta_b64 = b64encode(meta_json.as_bytes());
    let body_sha = sha256_hex(body.unwrap_or(&[]));
    let clean_rel = path_rel.trim_start_matches('/');
    let req_msg = format!("{method}\0/{clean_rel}\0{meta_b64}\0{body_sha}");
    let Some(sig) = sign_with_keyfile(&key_file, NS_REQ, req_msg.as_bytes())? else {
        return Ok((0, Vec::new()));
    };
    let pinned = !pins.is_empty();
    let mut args: Vec<String> = ["curl", "-q", "-sS", "-X", method].map(String::from).to_vec();
    if pinned {
        args.push("-k".into());
    }
    args.extend(
        ["--proxy", "", "--noproxy", "*", "--proto", "=https", "--max-redirs", "0", "--connect-timeout", "8", "-m"]
            .map(String::from),
    );
    args.push(timeout.to_string());
    if pinned {
        args.extend(["--pinnedpubkey".into(), pins.join(";")]);
    }
    args.extend([
        "-H".into(),
        "Content-Type: application/octet-stream".into(),
        "-H".into(),
        format!("X-Cca-Meta: {meta_b64}"),
        "-H".into(),
        format!("X-Cca-Sig: {sig}"),
        "-H".into(),
        "Expect:".into(),
    ]);
    let tmp = crate::py::fs::TempDir::new()?;
    if let Some(b) = body {
        let req_file = path::join(&tmp.path, "req.bin");
        std::fs::write(&req_file, b)?;
        args.extend(["--data-binary".into(), format!("@{req_file}")]);
    } else if method == "POST" {
        args.extend(["-H".into(), "Content-Length: 0".into()]);
    }
    let out_file = path::join(&tmp.path, "body.bin");
    args.extend(["-o".into(), out_file.clone(), "-w".into(), "%{http_code}".into()]);
    args.push(format!("{}/{clean_rel}", endpoint.trim_end_matches('/')));
    past_misdirected(&MISDIRECTED_WAITS, || {
        // 回答是空的时 curl 不一定写这个文件：先删掉，别读到上一次的
        let _ = std::fs::remove_file(&out_file);
        let sent = Proc::new(args.clone()).stdout(Out::Capture).stderr(Out::Null).timeout((timeout + 5) as f64).run();
        signal::check()?;
        let Ok(r) = sent else { return Ok((0, Vec::new())) };
        if r.rc != 0 {
            return Ok((0, Vec::new()));
        }
        let code = std::str::from_utf8(&r.stdout).ok().and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(0);
        Ok((code, std::fs::read(&out_file).unwrap_or_default()))
    })
}

fn commercial_curl(
    endpoint: &str,
    pins: &[String],
    path_rel: &str,
    extra: &[String],
    body: Option<&[u8]>,
    timeout: i64,
) -> R<(i64, Dict)> {
    let pinned = !pins.is_empty();
    let mut args: Vec<String> = ["curl", "-q", "-sS"].map(String::from).to_vec();
    if pinned {
        args.push("-k".into());
    }
    args.extend(
        ["--proxy", "", "--noproxy", "*", "--proto", "=https", "--max-redirs", "0", "--connect-timeout", "5", "-m"]
            .map(String::from),
    );
    args.push(timeout.to_string());
    if pinned {
        args.extend(["--pinnedpubkey".into(), pins.join(";")]);
    }
    args.extend(extra.iter().cloned());
    let tmp = crate::py::fs::TempDir::new()?;
    if let Some(b) = body {
        let req_file = path::join(&tmp.path, "req.bin");
        std::fs::write(&req_file, b)?;
        args.extend(["--data-binary".into(), format!("@{req_file}")]);
    }
    args.extend(["-w".into(), "\n%{http_code}".into()]);
    args.push(format!("{}/{}", endpoint.trim_end_matches('/'), path_rel.trim_start_matches('/')));
    let sent = Proc::new(args).stdout(Out::Capture).stderr(Out::Null).timeout((timeout + 5) as f64).run();
    signal::check()?;
    let Ok(r) = sent else { return Ok((0, dict! { "error" => "unreachable" })) };
    if r.rc != 0 {
        let why = match r.rc {
            60 | 51 => "cert",
            90 => "pin",
            _ => "unreachable",
        };
        return Ok((0, dict! { "error" => why }));
    }
    let raw = r.stdout;
    let Some(cut) = raw.iter().rposition(|&b| b == b'\n') else {
        return Ok((0, dict! { "error" => "unreachable" }));
    };
    let code = std::str::from_utf8(&raw[cut + 1..]).ok().and_then(|c| c.trim().parse::<i64>().ok()).unwrap_or(0);
    let parsed = std::str::from_utf8(&raw[..cut])
        .ok()
        .and_then(|s| if s.trim().is_empty() { Some(V::Dict(Dict::new())) } else { json::loads(s).ok() })
        .and_then(|v| v.as_dict())
        .unwrap_or_default();
    Ok((code, parsed))
}

// ---- CLI 子命令（`team-activate`、`team-browser-profile`、`commercial-issue`） ----

/// 激活以后启用哪几个账号（没启用的接着用本机的 Google Chrome）：
/// 1. 已经启用的照旧，比名额多也留着（换小了：多出来的排在后面用不了，续上、升级以后又能用）；
/// 2. 这次点名的（`want`：安装引导里正在弄的那个账号），没有空位时不挤掉别人；
/// 3. 第一次激活，或者原来是满的、这次换了更大的套餐：剩下的空位接着给别的账号——这台 Mac 上已经在用独立浏览器的先（`used`：不让它激活
///    以后反而换回 Google Chrome），然后照工具、邮箱的先后。自己移出去过账号的（原来没满）不再自动加；这次点了名的，没点到、也没在用
///    独立浏览器的不动：网站会当成换了一台电脑，不悄悄换
fn default_profiles_for_team(
    config: &Dict,
    max_profiles: usize,
    old_max: usize,
    want: &[(&'static str, String)],
    used: impl Fn(&Tool, &str) -> bool,
) -> Vec<(&'static str, String)> {
    let existing = doc_browser_profiles(config);
    let fill = existing.is_empty() || (existing.len() >= old_max && max_profiles > old_max);
    let mut picked = existing;
    let Some(accts) = config.dict("accounts") else { return picked };
    let mut rest: Vec<(&'static str, String)> = Vec::new();
    if fill {
        let mut later = Vec::new();
        for tool in tools().iter() {
            let Some(m) = accts.dict(tool.name) else { continue };
            let mut keys = m.keys();
            keys.sort();
            for e in keys.iter().map(|e| e.trim().to_lowercase()).filter(|e| email_norm_ok(e)) {
                if used(tool, &e) {
                    rest.push((tool.name, e));
                } else {
                    later.push((tool.name, e));
                }
            }
        }
        if want.is_empty() {
            rest.extend(later);
        }
    }
    for x in want.iter().cloned().chain(rest) {
        if picked.len() >= max_profiles {
            break;
        }
        if !picked.contains(&x) {
            picked.push(x);
        }
    }
    picked
}

fn parse_pins_csv(s: &str) -> Result<Vec<String>, String> {
    if s.trim().is_empty() || s.trim() == "-" {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for tok in s.split([';', ',']) {
        let p = tok.trim();
        if p.is_empty() {
            continue;
        }
        if PRESENCE_PIN_RE.fullmatch(p).is_none() {
            return Err(format!("证书公钥指纹格式不对（要 sha256//…=）：{p}"));
        }
        if !out.iter().any(|x| x == p) {
            out.push(p.to_string());
        }
    }
    if out.len() > 4 {
        return Err("证书公钥指纹最多 4 个".into());
    }
    Ok(out)
}

/// 离线发证工具（维护者自己用、沙箱测试用）：
/// - `py commercial-issue pubkey`
/// - `… bundle --tid <tid> --root <root> --plan <free|pro|max|ultra> [--max-profiles N] [--vault-versions N] [--vault-max-bytes N]
///   [--pids p1,p2] [--ttl 秒]`：`Grant` + `Roster`。没写的数用这一档的默认值（plans.rs）
/// - `… license --tid <tid> --pid <pid> --fixed-file <文件>`：一个账号的浏览器的授权（`license.rs`），文件里是配置的原文。不经网关试内核用
/// - `… kernel-dev --name <名字> [--host <摘要>]`：开发者许可，没写 `--host` 的是这台 Mac
///
/// 私钥（64-hex 种子或未加密 OpenSSH 私钥）从 stdin 读入，不进命令行参数或环境变量。
pub fn cmd_commercial_issue(args: &[String]) -> R<()> {
    let Some((sub, rest)) = args.split_first() else {
        return Err(Fail::Die("用法: py commercial-issue pubkey | bundle … | license … | kernel-dev …".into()));
    };
    let raw_key = read_stdin_text();
    let Some((kp, pub_line_str)) = load_ed25519_keypair(&raw_key) else {
        return Err(Fail::Die("stdin 里的商业签名私钥格式不对（需 64 位 hex 种子或未加密 OpenSSH ed25519 私钥）".into()));
    };
    if sub == "pubkey" {
        out!("{pub_line_str}");
        return Ok(());
    }
    if sub == "license" || sub == "kernel-dev" {
        return issue_kernel(&kp, sub, rest);
    }
    if sub != "bundle" {
        return Err(Fail::Die(format!("未知的 commercial-issue 子命令：{sub}")));
    }
    let (mut tid, mut root, mut plan) = (String::new(), String::new(), FREE.id.to_string());
    let (mut max_profiles, mut vault_versions, mut vault_bytes) = (0i64, 0i64, 0i64);
    let (mut ttl, mut rev, mut pids_csv) = (365 * 86400i64, 1i64, String::new());
    let mut it = rest.iter();
    while let Some(k) = it.next() {
        let Some(v) = it.next() else {
            return Err(Fail::Die(format!("选项 {k} 缺少参数")));
        };
        match k.as_str() {
            "--tid" => tid = v.trim().to_string(),
            "--root" => root = v.trim().to_string(),
            "--plan" => plan = v.trim().to_string(),
            "--max-profiles" => max_profiles = v.parse::<i64>().unwrap_or(0),
            "--vault-versions" => vault_versions = v.parse::<i64>().unwrap_or(0),
            "--vault-max-bytes" => vault_bytes = v.parse::<i64>().unwrap_or(0),
            "--ttl" => ttl = v.parse::<i64>().unwrap_or(365 * 86400),
            "--rev" => rev = v.parse::<i64>().unwrap_or(1),
            "--pids" => pids_csv = v.trim().to_string(),
            _ => return Err(Fail::Die(format!("不认识的选项：{k}"))),
        }
    }
    let Some(row) = plan_of(&plan) else {
        return Err(Fail::Die(format!("--plan 只有 {}、{}", FREE.id, paid_ids())));
    };
    let or = |n: i64, default: i64| if n > 0 { n } else { default };
    let ts = now();
    let quota = Quota {
        profiles: or(max_profiles, row.profiles),
        versions: or(vault_versions, row.versions),
        vault_bytes: or(vault_bytes, row.vault_bytes),
    };
    let Some(grant) = PlanGrant::sign(&kp, &tid, &root, row.id, quota, ts, ts + ttl.max(60)) else {
        return Err(Fail::Die("签发 Grant 失败：请检查 --tid、--root 与 --plan".into()));
    };
    let pids: Vec<String> = if pids_csv.is_empty() || pids_csv == "-" {
        Vec::new()
    } else {
        pids_csv.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    };
    let Some(roster) = ProfileRoster::sign(&kp, &tid, rev, &pids, ts) else {
        return Err(Fail::Die("签发 Roster 失败：--pids 需为 32 位小写 hex".into()));
    };
    let bundle = dict! {
        "pubkey" => pub_line_str,
        "grant" => grant.to_dict(),
        "roster" => roster.to_dict(),
    };
    out!("{}", json::dumps(&V::Dict(bundle), json::Fmt::new().utf8().compact()));
    Ok(())
}

/// `commercial-issue license | kernel-dev`：内核认的两种
fn issue_kernel(kp: &Ed25519KeyPair, sub: &str, rest: &[String]) -> R<()> {
    let (mut tid, mut pid, mut fixed, mut name, mut host) = ("", "", "", "", "");
    let mut it = rest.iter();
    while let Some(k) = it.next() {
        let Some(v) = it.next() else {
            return Err(Fail::Die(format!("选项 {k} 缺少参数")));
        };
        match (sub, k.as_str()) {
            ("license", "--tid") => tid = v.trim(),
            ("license", "--pid") => pid = v.trim(),
            ("license", "--fixed-file") => fixed = v,
            ("kernel-dev", "--name") => name = v.trim(),
            ("kernel-dev", "--host") => host = v.trim(),
            _ => return Err(Fail::Die(format!("不认识的选项：{k}"))),
        }
    }
    let issued = if sub == "license" {
        let text = std::fs::read(fixed).map_err(|e| Fail::Die(format!("读不了配置的原文（--fixed-file）：{e}")))?;
        License::sign(kp, tid, pid, &sha256_hex(&text), now()).map(|l| l.to_dict()).ok_or("--tid、--pid 要 32 位小写 hex")
    } else {
        let here = if host.is_empty() { host_digest() } else { Some(host.to_string()) };
        here.and_then(|h| dev_license(kp, name, &h, now())).ok_or("要写 --name；不是 Mac 的还要写 --host（64 位小写 hex）")
    };
    let issued = issued.map_err(|why| Fail::Die(format!("没有签：{why}")))?;
    out!("{}", json::dumps(&V::Dict(issued), json::Fmt::new().utf8().compact()));
    Ok(())
}

pub(crate) fn gateway_fault(code: i64, j: &Dict) -> (&'static str, String) {
    let err = j.str("error").map(|s| s.to_string()).unwrap_or_default();
    let msg = j.str("message").map(|s| s.to_string()).unwrap_or_default();
    // 认得的自己说（网关可能是旧版的，它的说法是照协议写的）；带着数、带着日期的和不认得的照网关说的
    let said = |own: &str| if msg.is_empty() { own.to_string() } else { msg.clone() };
    match (code, err.as_str()) {
        (0, "pin") => ("pin", "授权网关的证书和记着的不一样，没有连：它换过证书的话，用 --pins 带上新的指纹".into()),
        (0, "cert") => ("cert", "授权网关的证书没通过校验，没有连".into()),
        (0, "sign") => ("sign", "没法用这个 Team 的密钥签名".into()),
        (0, _) => ("unreachable", "连不上授权网关：看看网络，过会儿再试".into()),
        // 这一种可以当场重输（bash 的 team_activate_code 照原因码重问）
        (401, "invalid_code") => ("bad_code", "没有这个激活码：看看有没有漏字、多字".into()),
        (401, _) => ("auth", said("没有通过验证")),
        (402, "profile_limit") => ("profile_limit", said("启用的账号比套餐给的名额多：先移出几个，或者升级套餐")),
        (402, "swap_cooldown") => (
            "swap_cooldown",
            format!(
                "免费版移出的名额要过 {} 小时才空出来，现在换不了：过了再来，或者升级套餐（付费的随时能换）",
                FREE_SWAP_COOLDOWN_SECS / 3600
            ),
        ),
        (402, _) => ("quota", said("套餐给的不够用，或者到期了")),
        (400, "bad_offer") => ("bad_offer", "授权网关现在不卖这一种：再选一次，还是这样就先更新 cca".into()),
        (400, "bad_plan") => ("bad_plan", "授权网关还不认得这一档套餐：要先更新网关，或者换一档".into()),
        (403, "code_used") => ("denied", "这个激活码已经用在别的 Team 上了：一个激活码只管一个 Team".into()),
        (403, "code_expired") => ("denied", "这个激活码的天数已经用完了：要一个新的激活码".into()),
        (403, "code_revoked") => ("denied", "这个激活码已经退款作废了：要一个新的激活码".into()),
        (403, "pay_off") => ("pay_off", "授权网关还没有开通在线付款：有激活码的用 cca team upgrade --code".into()),
        (403, _) => ("denied", said("授权网关没有答应：签名或者凭证不对")),
        (404, "no_order") => ("pay_missing", "授权网关查不到这一笔付款".into()),
        (404, _) => ("not_found", said("授权网关上没有这个")),
        (429, _) => ("busy", said("太频繁了，过一会儿再试")),
        _ => ("server", said(&format!("授权网关出错了（HTTP {code}）"))),
    }
}

/// 启用的名单（匿名的 pid）和授权网关对一遍（记着网关的地址的），存下来、发布给各台设备，返回存上了几台。signed：已经有签好的名册（离线包里的、
/// 激活时一起给的），不用再问网关
pub(crate) fn sync_roster_and_publish(
    t: &Team,
    a: &Dict,
    profiles: &[(&'static str, String)],
    signed: Option<ProfileRoster>,
) -> R<Result<usize, (&'static str, String)>> {
    let config = a.dict("config").unwrap_or_default();
    let before = doc_browser_profiles(&config);
    let salt = a.str("salt").map(|s| s.to_string()).unwrap_or_default();
    let mut pids = Vec::with_capacity(profiles.len());
    for (tool, email) in profiles {
        let Some(pid) = profile_pid(&salt, tool, email) else {
            return Ok(Err(("bad_profile", format!("{tool}:{email} 启用不了：这个 Team 的配置不完整"))));
        };
        pids.push(pid);
    }
    put_browser_profiles(&config, profiles);
    if let Some(bs) = config.dict("browser_service") {
        let comm_pub = commercial_pubkey();
        let grant =
            bs.dict("grant").and_then(|g| PlanGrant::from_dict(&g)).filter(|g| g.verify_with(&comm_pub, &t.id, Some(&t.root)));
        let max_p = grant.as_ref().map_or(FREE_MAX_PROFILES, PlanGrant::effective_max_profiles);
        // 只往外移的不拦：换小以后比名额多的，一个个移得出去
        if pids.len() > max_p && profiles.iter().any(|p| !before.contains(p)) {
            return Ok(Err((
                "profile_limit",
                format!("这一档最多启用 {max_p} 个独立浏览器（现在是 {} 个）：先移出几个，或者升级套餐", pids.len()),
            )));
        }
        pids.truncate(max_p); // 排在名额后面的用不了，不占网关那头的
        if let Some(r) = signed {
            if !r.verify_with(&comm_pub, &t.id, max_p) {
                return Ok(Err(("denied", "凭证里的账号名单签名不对，或者比套餐给的名额多".into())));
            }
            bs.set("roster", r.to_dict());
        } else if let (Some(g), Some(ep)) = (grant, bs.str("endpoint").map(|s| s.to_string()).filter(|s| endpoint_ok(s))) {
            let pins: Vec<String> = bs
                .list("pins")
                .map(|l| l.items().into_iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();
            let req = team_request(t);
            req.set("grant", g.to_dict());
            req.set("pids", str_list(&pids));
            let (code, j) = commercial_post(&ep, &pins, "v1/team/roster", Some(&signer_key(t)), &req, 20)?;
            if code != 200 {
                return Ok(Err(gateway_fault(code, &j)));
            }
            let Some(roster) =
                j.dict("roster").and_then(|r| ProfileRoster::from_dict(&r)).filter(|r| r.verify_with(&comm_pub, &t.id, max_p))
            else {
                return Ok(Err(("server", "授权网关签回来的账号名单没通过校验".into())));
            };
            bs.set("roster", roster.to_dict());
        }
        config.set("browser_service", bs);
    }
    a.set("config", config);
    let stored = admin::save_and_publish_if_attached(t, a)?;
    forget_grants();
    Ok(Ok(stored))
}

/// 这台设备管得了它
fn is_admin(t: &Team) -> bool {
    t.role == Role::Admin || t.coadmin()
}

/// 管理员发给授权网关的请求用哪把私钥签
fn signer_key(t: &Team) -> String {
    t.path(if t.coadmin() { "id_ed25519" } else { "root_ed25519" })
}

/// 管理员发给授权网关的请求都带着的：是哪个 Team、它的管理员名单（根密钥以外的管理员签的照它认）
fn team_request(t: &Team) -> Dict {
    let req = dict! { "tid" => t.id.as_str(), "root" => t.root.as_str() };
    if let Some(adm) = load_quiet(&t.path("admins.json")).and_then(|v| v.as_dict()) {
        req.set("admins", adm);
    }
    req
}

/// 请求里带上手里的凭证：还没用完的付费凭证、网关却没有记着的（换过服务器、离线激活的），它照着补记，剩的天数不会丢
fn with_grant(req: Dict, bs: Option<&Dict>) -> Dict {
    if let Some(g) = bs.and_then(|b| b.dict("grant")) {
        req.set("grant", g);
    }
    req
}

/// 授权网关的（地址，证书指纹）：这次写明的 → 环境变量 → Team 记着的（bs 是它的 `browser_service`）→ 官方的
fn gateway_of(
    bs: Option<&Dict>,
    ep_arg: Option<&str>,
    pins_arg: Option<&str>,
) -> Result<(String, Vec<String>), (&'static str, String)> {
    let ep = ep_arg
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .or_else(|| getenv("CCA_COMMERCIAL_ENDPOINT").filter(|s| !s.trim().is_empty()))
        .or_else(|| bs.and_then(|b| b.str("endpoint").map(|s| s.to_string())).filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| DEFAULT_COMMERCIAL_ENDPOINT.to_string());
    let ep = ep.trim_end_matches('/').to_string();
    if !endpoint_ok(&ep) {
        return Err(("usage", "授权网关的地址要是 https:// 开头的（--endpoint https://…）".into()));
    }
    let pins = match pins_arg {
        Some(csv) => parse_pins_csv(csv).map_err(|w| ("usage", w))?,
        None => match getenv("CCA_COMMERCIAL_PINS") {
            Some(csv) => parse_pins_csv(&csv).map_err(|w| ("usage", w))?,
            None => bs
                .and_then(|b| b.list("pins"))
                .map(|l| l.items().into_iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default(),
        },
    };
    Ok((ep, pins))
}

/// 秒数说成天（不满一天的算一天）
fn days(secs: i64) -> i64 {
    secs.max(0).saturating_add(86399) / 86400
}

/// 用到哪天、还有几天：给人看的
fn days_left(exp: i64) -> String {
    let day = strftime_local("%Y-%m-%d", exp as f64);
    match exp - now() {
        left if left < 0 => format!("{day}（已经到期）"),
        left => format!("{day}（还有 {} 天）", days(left)),
    }
}

/// 现在这一档用完以后接着用的：（档位，还有多少秒），从先到后。网关说的，只用来给人看
fn later_of(from: Option<&Dict>) -> Vec<(String, i64)> {
    let rows = from.and_then(|d| d.list("later")).map(|l| l.items()).unwrap_or_default();
    let one = |r: &V| {
        let r = r.as_dict()?;
        Some((r.str("plan").filter(|p| plan_ok(p))?.to_string(), r.get("secs")?.as_int().filter(|n| *n > 0)?))
    };
    rows.iter().filter_map(one).take(8).collect()
}

fn later_doc(later: &[(String, i64)]) -> V {
    let row = |(p, secs): &(String, i64)| V::Dict(dict! { "plan" => p.as_str(), "label" => plan_label(p), "days" => days(*secs) });
    V::List(List::from_vec(later.iter().map(row).collect()))
}

/// 「Pro 265 天」，几个的用顿号隔开
fn later_line(later: &[(String, i64)]) -> String {
    later.iter().map(|(p, secs)| format!("{} {} 天", plan_label(p), days(*secs))).collect::<Vec<_>>().join("、")
}

/// `cca team activate [Team] --status`：这个 Team 的浏览器服务现在怎样，给人看的
fn show_status(t: &Team, view: Option<&TeamBrowserView>, paint: Paint) {
    let id = &t.id[..8];
    let admin = is_admin(t);
    let used = view.map(TeamBrowserView::enabled_profiles).unwrap_or_default();
    let Some(g) = view.and_then(|v| v.grant.as_ref()) else {
        out!("「{}」还没有激活浏览器服务", t.name);
        if admin {
            out!("  免费版就能用：{} 个独立浏览器，不用注册", FREE.profiles);
            out!("    cca team activate {id}");
            out!("  要更多（{}）：", paid_labels());
            out!("    cca team upgrade {id}");
            out!("  各档的区别：cca team plans");
        } else {
            out!("  要它的管理员激活：管理员在自己的 Mac 上运行 cca team activate（免费版就可以）");
        }
        return;
    };
    let max = g.effective_max_profiles() as i64;
    let late = g.is_expired_at(now());
    let mut rows = Vec::new();
    rows.push(format!("独立浏览器    {}{}", bar(used.len() as i64, max, paint), if admin { "" } else { "（这台设备拿到的）" }));
    rows.push(match (g.has_cloud(), late) {
        (false, _) => "云端备份      没有（付费的套餐才有）".to_string(),
        (true, true) => "云端备份      存不上新的（以前存的还取得回来）".to_string(),
        (true, false) => format!("云端备份      每个账号留 {} 份，一份最大 {}", g.vault_versions, mb_text(g.vault_max_bytes)),
    });
    if let Some(exp) = g.expires() {
        rows.push(format!("用到          {}", days_left(exp)));
    }
    if late {
        rows.push(format!("              启用过的账号照常打得开；再启用新的按免费版算（{} 个）", FREE.profiles));
        rows.push(format!("              续上：cca team upgrade {id}"));
    }
    let later = later_of(view.and_then(|v| v.doc.dict("browser_service")).as_ref());
    if !later.is_empty() {
        rows.push(format!("接着用        {}", later_line(&later)));
    }
    if let Some(up) = next_of(&g.plan, max).filter(|_| !late) {
        rows.push(format!("再往上        {}：{} 个独立浏览器（cca team upgrade {id}）", badge(up.id, paint), up.profiles));
    }
    let head = format!("{}  {}", paint.bold(&t.name), paint.dim(super::role_say(t)));
    for l in card(&g.plan, late, &head, &rows, 0, paint) {
        out!("{l}");
    }
    out!("");
    if used.is_empty() {
        out!(
            "还没有给账号启用独立浏览器{}",
            if admin { format!("：cca team browser-profile {id} add 账号") } else { String::new() }
        );
        return;
    }
    out!("启用了独立浏览器的账号");
    let models = crate::cmd::browser::config::models();
    let wide = used.iter().map(|(_, e)| width(e)).max().unwrap_or(0);
    for (tool, email) in &used {
        let label = tools().iter().find(|x| x.name == *tool).map_or("", |x| x.label);
        let conf = view.and_then(|v| crate::cmd::browser::config::TeamConfig::of(v, tool, email));
        // 用真实硬件的（过验证）每台 Mac 是它自己的：不说这台的
        let hw = conf.map_or(String::new(), |c| match crate::cmd::browser::config::Hardware::of(&c.fp, &models) {
            h if h.host => format!("  {}（每台 Mac 用自己的，配置第 {} 版）", h.line(), c.rev),
            h => format!("  {}（配置第 {} 版）", h.line(), c.rev),
        });
        let pad = " ".repeat(wide.saturating_sub(width(email)));
        out!("{}", format!("  {label:<8} {email}{pad}{hw}").trim_end());
    }
}

/// 输了激活码以后天数怎么算的（网关回的 `kind`，server/commercial/ledger.rs 的 `Redeemed`）：给人看的一句；没有要说的是空的
fn redeemed_line(kind: &str, g: &PlanGrant, later: &[(String, i64)]) -> String {
    let until = g.expires().map_or(String::new(), |e| strftime_local("%Y-%m-%d", e as f64));
    let label = plan_label(&g.plan);
    let first = match kind {
        "new" => format!("用到 {until}"),
        "more" => format!("天数加上了，用到 {until}"),
        "up" => format!("马上换成了 {label}，用到 {until}"),
        "later" => format!("现在的 {label} 更大，先用到 {until}，新的排在后面"),
        "again" => format!("这个激活码早就用在这个 Team 上了，天数没有变，用到 {until}"),
        _ => return String::new(),
    };
    if later.is_empty() {
        return first;
    }
    format!("{first}；用完以后接着用 {}", later_line(later))
}

/// `py team-activate`：一个 Team 的浏览器服务：激活、换档、现在是哪一档
/// - `status [Team] [--color]`：编号、名字、`档位|unactivated\t已用\t上限\t到期（付费的才有，别的是 -）\t网关\t徽标\t角色\t到期了（1|0）`，再一个账号一行
/// - `show [Team] [--color]`：同一件事，给人看的几行
/// - `free <Team>`：照授权网关记着的激活（没登记过的当场开成免费版，不用填什么）
/// - `redeem <Team>`：兑换激活码（从 stdin 读）
/// - `owner <Team> [--plan pro|max|ultra] [--owner-key <私钥>]`：维护者直签
/// - `bundle <Team>`：离线激活，stdin 是 `commercial-issue bundle` 的 JSON
/// - `lead`：后台那一趟：管理员的设备的名单还没发过的补发（`admin::publish_lead_due`），stdout 不说什么
/// - `refresh [Team]`：开过付款页、还没等到结果的问一问（`pay::settle`）；付费的和授权网关对一遍（续费、换档、退款记在它那头）。变了就换上、发布，
///   stdout 一行一个变了的 Team 的编号。写了 Team 的现在就问；没写的是后台那一趟，套餐各个 Team 到时候（`check_due`）才问，不说哪里没成
///
/// 激活的几种都可以带 `--endpoint <url>`、`--pins <sha256//…>`、`--want 工具:邮箱`（可以几个）：有空位时先启用它们、`--color`：徽标上色
pub fn cmd_team_activate(args: &[String]) -> R<()> {
    const USE: &str =
        "用法: cca team activate [Team] [--free | --code | --owner [--plan pro|max|ultra] [--owner-key 私钥] | --status]";
    let paint = Paint::of(args.iter().any(|a| a == "--color"));
    let args: Vec<String> = args.iter().filter(|a| *a != "--color").cloned().collect();
    let Some((mode, rest)) = args.split_first() else {
        return fail("usage", USE);
    };
    if mode == "refresh" && rest.is_empty() {
        return refresh_due();
    }
    if mode == "lead" && rest.is_empty() {
        return admin::publish_lead_due();
    }
    if matches!(mode.as_str(), "show" | "status" | "refresh") {
        let t = match find_team(rest.first().map(String::as_str)) {
            Ok(t) => t,
            Err(why) => return fail("no_team", &why),
        };
        let view = load_team_browser_view(&t);
        match mode.as_str() {
            "show" => show_status(&t, view.as_ref(), paint),
            "status" => print_status(&t, view.as_ref(), paint),
            _ => {
                if view.as_ref().map(pay::settle).transpose()? == Some(true) {
                    out!("{}", t.id);
                    return Ok(());
                }
                match view.map(|v| refresh_plan(&v)).transpose()? {
                    Some(Ok(true)) => out!("{}", t.id),
                    Some(Err((c, w))) => return fail(c, &w),
                    _ => {}
                }
            }
        }
        return Ok(());
    }

    let Some((sel, tail)) = rest.split_first() else {
        return fail("usage", USE);
    };
    let (mut ep_arg, mut pins_arg, mut owner_key_arg, mut plan_arg) = (None, None, None, None);
    let mut want: Vec<(&'static str, String)> = Vec::new();
    let mut it = tail.iter();
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--endpoint" => ep_arg = it.next().map(String::as_str),
            "--pins" => pins_arg = it.next().map(String::as_str),
            "--owner-key" => owner_key_arg = it.next().map(String::as_str),
            "--plan" => plan_arg = it.next().map(String::as_str),
            "--want" => {
                let Some((x, e)) = it.next().and_then(|s| s.split_once(':')) else { return fail("usage", USE) };
                if let Some(x) = tools().iter().find(|t| t.name == x) {
                    want.push((x.name, e.trim().to_lowercase()));
                }
            }
            _ => return fail("usage", USE),
        }
    }

    let (t, a, _lk) = admin::open_admin_for_team(sel)?;
    let config = a.dict("config").unwrap_or_default();
    // 点名的账号要真在这个 Team 里
    let accounts = config.dict("accounts").unwrap_or_default();
    want.retain(|(x, e)| accounts.dict(x).is_some_and(|m| m.has(e)));
    let extra = Extra { want: &want, paint };
    let bs = config.dict("browser_service");
    let (ep, pins) = match (mode.as_str(), ep_arg) {
        // 离线包：没写网关就是不联网，不拿官方的顶上
        ("bundle", None) => (String::new(), Vec::new()),
        _ => match gateway_of(bs.as_ref(), ep_arg, pins_arg) {
            Ok(x) => x,
            Err((c, w)) => return fail(c, &w),
        },
    };

    match mode.as_str() {
        "free" => match ask_plan(&t, bs.as_ref(), &ep, &pins)? {
            Ok(j) => apply_activated_grant(&t, &a, &ep, &pins, &j, false, &extra),
            Err((c, w)) => fail(c, &w),
        },
        "redeem" => {
            let license_code = read_stdin_text().trim().to_string();
            if license_code.is_empty() || license_code.len() > 512 || license_code.chars().any(char::is_control) {
                return fail("bad_code", "激活码是空的，或者里面有奇怪的字：重新粘贴一次");
            }
            let req = with_grant(team_request(&t), bs.as_ref());
            req.set("code", license_code.as_str());
            let (code, j) = commercial_post(&ep, &pins, "v1/billing/redeem", Some(&signer_key(&t)), &req, 20)?;
            if code != 200 {
                let (c, w) = gateway_fault(code, &j);
                return fail(c, &w);
            }
            apply_activated_grant(&t, &a, &ep, &pins, &j, false, &extra)
        }
        "owner" => {
            // 直签哪一档：签名的原文里有它，网关照它给配额（不写是 Pro）
            let Some(plan) = paid_plan(plan_arg.unwrap_or("pro")) else {
                return fail("bad_plan", &format!("--plan 只有 {}", paid_ids()));
            };
            let owner_key_file = path::expanduser(owner_key_arg.filter(|s| !s.trim().is_empty()).unwrap_or(OWNER_KEY));
            let Ok(meta) = std::fs::symlink_metadata(&owner_key_file) else {
                return fail("bad_owner_key", &format!("没有维护者的私钥 {owner_key_file}：用 --owner-key 写明在哪"));
            };
            if !meta.file_type().is_file() || meta.mode() & 0o077 != 0 {
                return fail("bad_owner_key", &format!("维护者私钥文件必须是权限 0600/0400 的普通文件：{owner_key_file}"));
            }
            let Some(root_norm) = root_line(&t.root) else {
                return fail("bad_root", "Team 根公钥格式不正确");
            };
            // 1. 向商业网关申请绑定 (tid, root) 的 60 秒一次性 256-bit 随机挑战
            let key = signer_key(&t);
            let (ch_code, ch_j) = commercial_post(&ep, &pins, "v1/billing/owner-challenge", Some(&key), &team_request(&t), 15)?;
            if ch_code != 200 {
                let (c, w) = gateway_fault(ch_code, &ch_j);
                return fail(c, &w);
            }
            let cid = ch_j.str("challenge_id").map(|s| s.to_string()).unwrap_or_default();
            let challenge_hex = ch_j.str("challenge").map(|s| s.to_string()).unwrap_or_default();
            if cid.is_empty() || challenge_hex.len() < 32 {
                return fail("server", "授权网关的回答不完整：过会儿再试");
            }
            // 2. 在本机用维护者私钥对挑战做域隔离签名（私钥永不离开本机）
            let owner_payload = owner_grant_payload_without_ns(&cid, &challenge_hex, &t.id, &root_norm, plan.id);
            let Some(owner_sig) = sign_with_keyfile(&owner_key_file, NS_OWNER, &owner_payload)? else {
                return fail("bad_owner_key", "无法使用维护者私钥完成挑战签名（请确认私钥与网关配置的维护者公钥配对）");
            };
            // 3. 提交双层签名（外层 Team 根/管理员密钥签名请求，内层维护者私钥签名一次性挑战），换取网关签发的这一档的凭证
            let req = with_grant(team_request(&t), bs.as_ref());
            req.set("challenge_id", cid.as_str());
            req.set("plan", plan.id);
            req.set("owner_sig", owner_sig.as_str());
            let (g_code, g_j) = commercial_post(&ep, &pins, "v1/billing/owner-grant", Some(&key), &req, 20)?;
            if g_code != 200 {
                let (c, w) = gateway_fault(g_code, &g_j);
                return fail(c, &w);
            }
            apply_activated_grant(&t, &a, &ep, &pins, &g_j, false, &extra)
        }
        "bundle" => {
            let Some(j) = json::loads(&read_stdin_text()).ok().and_then(|v| v.as_dict()) else {
                return fail("bad_bundle", "离线凭证包不是有效的 JSON 对象");
            };
            apply_activated_grant(&t, &a, &ep, &pins, &j, true, &extra)
        }
        _ => fail("usage", USE),
    }
}

fn print_status(t: &Team, view: Option<&TeamBrowserView>, paint: Paint) {
    let role = if is_admin(t) { "admin" } else { "member" };
    let used = view.map(TeamBrowserView::enabled_profiles).unwrap_or_default();
    out!("{}\n{}", t.id, t.name);
    match view.and_then(|v| Some((v, v.grant.as_ref()?))) {
        Some((v, g)) => out!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{role}\t{}",
            g.plan,
            used.len(),
            g.effective_max_profiles(),
            g.expires().map_or("-".to_string(), |e| e.to_string()),
            if v.endpoint.is_empty() { "-" } else { v.endpoint.as_str() },
            badge(&g.plan, paint),
            i32::from(g.is_expired_at(now()))
        ),
        None => out!("unactivated\t{}\t{FREE_MAX_PROFILES}\t-\t-\t-\t{role}\t0", used.len()),
    }
    for (tool, email) in used {
        out!("{tool}\t{email}");
    }
}

/// 问授权网关这个 Team 现在是哪一档（没见过的 Team 当场登记成免费版），给签回来的凭证、名册。bs 是它现在的 `browser_service`；
/// 这台 Mac 上的东西都不动
fn ask_plan(t: &Team, bs: Option<&Dict>, ep: &str, pins: &[String]) -> R<Result<Dict, (&'static str, String)>> {
    let req = team_request(t);
    for k in ["grant", "roster"] {
        if let Some(have) = bs.and_then(|b| b.dict(k)) {
            req.set(k, have);
        }
    }
    let (code, j) = commercial_post(ep, pins, "v1/team/activate", Some(&signer_key(t)), &req, 15)?;
    Ok(match code {
        200 => Ok(j),
        // 4.1.0-beta.4 及以前的网关没有这个接口
        404 => Err(("not_found", "授权网关还没有更新，现在开不了免费版：过几天再试，有激活码的现在就能用（--code）".into())),
        _ => Err(gateway_fault(code, &j)),
    })
}

/// 网关签回来的凭证：签名对、是这个 Team 的才要
fn signed_grant(t: &Team, reply: &Dict) -> Result<PlanGrant, (&'static str, String)> {
    reply
        .dict("grant")
        .and_then(|g| PlanGrant::from_dict(&g))
        .filter(|g| g.verify_with(&commercial_pubkey(), &t.id, Some(&t.root)))
        .ok_or_else(|| ("denied", "授权网关签回来的凭证没通过校验，没有存：过会儿再试，还是这样就联系维护者".into()))
}

/// 激活时顺带的：先启用哪几个账号、徽标上不上色
struct Extra<'a> {
    want: &'a [(&'static str, String)],
    paint: Paint,
}

/// 把网关签回来的凭证写进 Team、启用账号、发布。stdout：编号、名字、档位、已用、上限、存上了几台、徽标、点名的都启用了没有（1 | 0 | -）、
/// 激活码的天数怎么算的（给人看的一句，没有是 -）
fn apply_activated_grant(
    t: &Team,
    a: &Dict,
    ep: &str,
    pins: &[String],
    reply: &Dict,
    is_offline_bundle: bool,
    extra: &Extra,
) -> R<()> {
    let grant = match signed_grant(t, reply) {
        Ok(g) => g,
        Err((c, w)) => return fail(c, &w),
    };
    if !grant.is_paid() {
        let free_ids = active_free_browser_teams();
        if !free_ids.contains(&t.id) && free_ids.len() >= FREE_MAX_TEAMS {
            return fail(
                "free_team_limit",
                &format!(
                    "这台 Mac 上已经有 {FREE_MAX_TEAMS} 个免费 Team 激活过了（最多就这么多）：升级这一个（cca team upgrade {}），或者先退出一个不用的",
                    &t.id[..8]
                ),
            );
        }
    }
    let config = a.dict("config").unwrap_or_default();
    let max_p = grant.effective_max_profiles();
    let old_max = grant_of(t, &config).map_or(FREE_MAX_PROFILES, |g| g.effective_max_profiles());
    let used_here = |x: &Tool, e: &str| crate::cmd::browser::config::used(&browserconf::account_dir(x, e));
    let profiles = default_profiles_for_team(&config, max_p, old_max, extra.want, used_here);
    let stored = match store_grant(t, a, ep, pins, reply, &grant, &profiles, is_offline_bundle || ep.is_empty())? {
        Ok(n) => n,
        Err((c, w)) => return fail(c, &w),
    };
    let wanted = match extra.want {
        [] => "-",
        w if w.iter().all(|x| profiles.iter().take(max_p).any(|p| p == x)) => "1",
        _ => "0",
    };
    let mark = badge(&grant.plan, extra.paint);
    let line = redeemed_line(&reply.str("kind").unwrap_or_default(), &grant, &later_of(Some(reply)));
    let line = if line.is_empty() { "-" } else { line.as_str() };
    out!("{}\n{}\n{}\n{}\n{max_p}\n{stored}\n{mark}\n{wanted}\n{line}", t.id, t.name, grant.plan, profiles.len());
    Ok(())
}

/// 凭证写进 Team 的配置，名单和它一起给的对得上就不再问网关，存下来、发布；返回存上了几台。offline：没有网关可问，名单只能是给的那一份
fn store_grant(
    t: &Team,
    a: &Dict,
    ep: &str,
    pins: &[String],
    reply: &Dict,
    grant: &PlanGrant,
    profiles: &[(&'static str, String)],
    offline: bool,
) -> R<Result<usize, (&'static str, String)>> {
    let config = a.dict("config").unwrap_or_default();
    let bs = dict! { "grant" => grant.to_dict() };
    if !ep.is_empty() {
        bs.set("endpoint", ep);
    }
    if !pins.is_empty() {
        bs.set("pins", str_list(pins));
    }
    let later = later_of(Some(reply));
    if !later.is_empty() {
        let rows = later.iter().map(|(p, secs)| V::Dict(dict! { "plan" => p.as_str(), "secs" => *secs }));
        bs.set("later", V::List(List::from_vec(rows.collect())));
    }
    config.set("browser_service", bs);
    a.set("config", config);
    let max_p = grant.effective_max_profiles();
    let salt = a.str("salt").map(|s| s.to_string()).unwrap_or_default();
    let pids: Vec<String> = profiles.iter().take(max_p).filter_map(|(x, e)| profile_pid(&salt, x, e)).collect();
    let same = |r: &ProfileRoster| r.pids.len() == pids.len() && pids.iter().all(|p| r.contains(p));
    let signed = reply
        .dict("roster")
        .and_then(|r| ProfileRoster::from_dict(&r))
        .filter(|r| offline || (same(r) && r.verify_with(&commercial_pubkey(), &t.id, max_p)));
    sync_roster_and_publish(t, a, profiles, signed)
}

// ---- 付费的隔几天和授权网关对一遍 ----

/// 隔多久问一次
const PLAN_CHECK_EVERY: i64 = 7 * 86400;
/// 到期了的勤一点：后面可能还排着别的档位，也可能在别的设备上续过了
const PLAN_CHECK_EXPIRED: i64 = 86400;
/// 上次问成的时候（秒），在这个 Team 的目录里
const PLAN_CHECKED: &str = "plan.checked";

/// 后台那一趟现在该不该问。last 是上次问成的时候（没问过是 None）
fn check_due(g: &PlanGrant, last: Option<i64>, now: i64) -> bool {
    let Some(last) = last.filter(|l| *l <= now) else { return true };
    let late = g.is_expired_at(now);
    // 上次问的时候还没到期、现在到了的马上问
    now - last >= if late { PLAN_CHECK_EXPIRED } else { PLAN_CHECK_EVERY } || (late && !g.is_expired_at(last))
}

/// 后台那一趟：有一笔付款在等结果的先问它；再是这台设备管得了的、付费的、记着网关的 Team。没问成的下一趟再问
fn refresh_due() -> R<()> {
    for v in all_team_browser_views() {
        if matches!(pay::settle(&v), Ok(true)) {
            out!("{}", v.team.id);
            continue;
        }
        let Some(g) = v.grant.as_ref().filter(|g| g.is_paid() && is_admin(&v.team) && !v.endpoint.is_empty()) else { continue };
        let file = v.team.path(PLAN_CHECKED);
        let last = read_text(&file).ok().and_then(|s| s.trim().parse::<i64>().ok());
        if !check_due(g, last, now()) {
            continue;
        }
        if let Ok(Ok(changed)) = refresh_plan(&v) {
            std::fs::write(&file, format!("{}\n", now()))?;
            if changed {
                out!("{}", v.team.id);
            }
        }
        signal::check()?;
    }
    Ok(())
}

/// 付费的问一次授权网关，变了就换上（`take_plan`）
fn refresh_plan(v: &TeamBrowserView) -> R<Result<bool, (&'static str, String)>> {
    if !(v.is_paid() && is_admin(&v.team)) {
        return Ok(Ok(false));
    }
    let (ep, pins) = match service_of(v) {
        Ok(x) => x,
        Err(e) => return Ok(Err(e)),
    };
    match ask_plan(&v.team, v.doc.dict("browser_service").as_ref(), &ep, &pins)? {
        Ok(j) => take_plan(v, &ep, &pins, &j),
        Err(e) => Ok(Err(e)),
    }
}

/// 授权网关说的和手里的不一样就换上、发布，换了是 true；启用着的账号照旧。还没到期就回来是免费版的是退款了；自己到期的不换成免费版：
/// 启用过的账号照手里这一份还打得开
fn take_plan(v: &TeamBrowserView, ep: &str, pins: &[String], reply: &Dict) -> R<Result<bool, (&'static str, String)>> {
    let new = match signed_grant(&v.team, reply) {
        Ok(g) => g,
        Err(e) => return Ok(Err(e)),
    };
    let old = v.grant.as_ref();
    let lapsed = !new.is_paid() && old.is_some_and(|g| g.is_expired_at(now()));
    let same = old.is_some_and(|g| new.plan == g.plan && new.quota() == g.quota() && new.exp == g.exp);
    if lapsed || (same && later_of(Some(reply)) == later_of(v.doc.dict("browser_service").as_ref())) {
        return Ok(Ok(false));
    }
    let (t, a, _lk) = admin::open_admin_for_team(&v.team.id)?;
    let config = a.dict("config").unwrap_or_default();
    if grant_of(&t, &config).as_ref() != old {
        return Ok(Ok(false)); // 问的这会儿，别处已经换过了
    }
    let profiles = doc_browser_profiles(&config);
    Ok(store_grant(&t, &a, ep, pins, reply, &new, &profiles, false)?.map(|_| true))
}

pub(super) fn match_team_account(config: &Dict, t: &Team, sel: &str) -> Result<(&'static Tool, String), (&'static str, String)> {
    let sel = sel.trim().to_lowercase();
    let accounts = config.dict("accounts").unwrap_or_default();
    let has = |x: &Tool, e: &str| accounts.dict(x.name).is_some_and(|m| m.has(e));
    let none = |e: &str| ("no_account", format!("「{}」里没有账号 {e}", t.name));
    if let Some((x, e)) = sel.split_once(':').and_then(|(n, e)| tools().iter().find(|x| x.name == n).map(|x| (x, e.trim()))) {
        if !has(x, e) {
            return Err(none(e));
        }
        return Ok((x, e.to_string()));
    }
    let found: Vec<&'static Tool> = tools().iter().filter(|x| has(x, &sel)).collect();
    match found.as_slice() {
        [x] => Ok((x, sel)),
        [] => Err(none(&sel)),
        many => {
            let ways: Vec<String> = many.iter().map(|x| format!("{}:{sel}", x.name)).collect();
            Err(("ambiguous", format!("「{}」里 {sel} 有几种工具的账号，各用各的浏览器：写成 {}", t.name, ways.join(" 或 "))))
        }
    }
}

/// `py team-browser-profile Team [list | add <账号> | rm <账号> | swap <换下的> <换上的> | sync | rotate-key <账号>] [--color]`
/// 管理该 Team 中占用独立浏览器 Profile 槽位的 `(tool, email)` 名单并同步签名 `Roster`。
/// swap 一次换好：网关不答应时（免费版的冷却期）两个都和原来一样，不会先移掉一个、另一个又加不上
pub fn cmd_team_browser_profile(args: &[String]) -> R<()> {
    const USE: &str =
        "用法: cca team browser-profile Team [list | add 账号 | rm 账号 | swap 换下的账号 换上的账号 | sync | rotate-key 账号]";
    let paint = Paint::of(args.iter().any(|a| a == "--color"));
    let args: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--color").collect();
    let (sel, verb, target, other) = match args.as_slice() {
        [s] => (*s, "list", None, None),
        [s, v] if matches!(*v, "list" | "sync") => (*s, *v, None, None),
        [s, v, who] if matches!(*v, "add" | "rm" | "rotate-key") => (*s, *v, Some(*who), None),
        [s, "swap", out, new] => (*s, "swap", Some(*new), Some(*out)),
        _ => return fail("usage", USE),
    };
    let (t, a, _lk) = admin::open_admin_for_team(sel)?;
    let config = a.dict("config").unwrap_or_default();
    let grant = grant_of(&t, &config);
    let max_p = grant.as_ref().map_or(FREE_MAX_PROFILES, PlanGrant::effective_max_profiles);
    let plan_name = grant.as_ref().map_or(FREE.id, |g| g.plan.as_str());
    let mut current = doc_browser_profiles(&config);

    match verb {
        "list" => {
            out!("{}\n{}\n{plan_name}\t{}\t{max_p}\t{}", t.id, t.name, current.len(), badge(plan_name, paint));
            for (tool_name, email) in &current {
                let label = tools().iter().find(|x| x.name == *tool_name).map_or("", |x| x.label);
                out!("{tool_name}\t{email}\t{label}");
            }
            Ok(())
        }
        "sync" => {
            let stored = match sync_roster_and_publish(&t, &a, &current, None)? {
                Ok(n) => n,
                Err((c, w)) => return fail(c, &w),
            };
            out!("{}\n{}\n{}\n{max_p}\n{stored}", t.name, badge(plan_name, paint), current.len());
            Ok(())
        }
        "add" => {
            // 若该 Team 尚未在商业网关激活，检查本机未付费的启用浏览器 Profile 的 Team 数量不超过 2 个
            if grant.as_ref().is_none_or(|g| !g.is_paid()) {
                let free_like: Vec<String> = all_team_browser_views()
                    .into_iter()
                    .filter(|v| !v.is_paid() && (v.is_activated() || !v.enabled_profiles().is_empty()))
                    .map(|v| v.team.id)
                    .collect();
                if !free_like.contains(&t.id) && free_like.len() >= FREE_MAX_TEAMS {
                    return fail(
                        "free_team_limit",
                        &format!(
                            "免费版最多在 {FREE_MAX_TEAMS} 个 Team 里用：先给这个 Team 升级套餐，或者把别的免费 Team 里启用的账号都移出来"
                        ),
                    );
                }
            }
            let (tool, email) = match match_team_account(&config, &t, target.unwrap_or_default()) {
                Ok(x) => x,
                Err((c, w)) => return fail(c, &w),
            };
            if !current.iter().any(|(x, e)| *x == tool.name && *e == email) {
                if current.len() >= max_p {
                    return fail(
                        "profile_limit",
                        &format!(
                            "「{}」的 {} 套餐最多启用 {max_p} 个独立浏览器，已经满了（{}/{max_p}）：先移出一个不用的（cca team browser-profile {} rm 账号），{}",
                            t.name,
                            plan_label(plan_name),
                            current.len(),
                            &t.id[..8],
                            next_of(plan_name, max_p as i64).map_or("或者联系维护者".to_string(), |up| format!(
                                "或者升到 {}（{} 个，cca team upgrade {}）",
                                up.label,
                                up.profiles,
                                &t.id[..8]
                            ))
                        ),
                    );
                }
                current.push((tool.name, email.clone()));
            }
            let stored = match sync_roster_and_publish(&t, &a, &current, None)? {
                Ok(n) => n,
                Err((c, w)) => return fail(c, &w),
            };
            out!("{}\n{}\n{email}\n{}\n{max_p}\n{stored}", t.name, tool.name, current.len());
            Ok(())
        }
        "swap" => {
            let pick = |who: Option<&str>| match_team_account(&config, &t, who.unwrap_or_default());
            let ((old_tool, old), (tool, email)) = match (pick(other), pick(target)) {
                (Ok(a), Ok(b)) => (a, b),
                (Err((c, w)), _) | (_, Err((c, w))) => return fail(c, &w),
            };
            let Some(at) = current.iter().position(|(x, e)| *x == old_tool.name && *e == old) else {
                return fail("no_slot", &format!("「{}」没有给 {} 账号 {old} 启用独立浏览器", t.name, old_tool.label));
            };
            if current.iter().any(|(x, e)| *x == tool.name && *e == email) {
                return fail("profile_limit", &format!("{} 账号 {email} 已经启用了，不用换", tool.label));
            }
            if let Some(slot) = current.get_mut(at) {
                *slot = (tool.name, email.clone());
            }
            let stored = match sync_roster_and_publish(&t, &a, &current, None)? {
                Ok(n) => n,
                Err((c, w)) => return fail(c, &w),
            };
            out!("{}\n{}\n{email}\n{}\n{max_p}\n{stored}", t.name, tool.name, current.len());
            Ok(())
        }
        "rm" => {
            let (tool, email) = match match_team_account(&config, &t, target.unwrap_or_default()) {
                Ok(x) => x,
                Err((c, w)) => return fail(c, &w),
            };
            current.retain(|(x, e)| !(*x == tool.name && *e == email));
            let stored = match sync_roster_and_publish(&t, &a, &current, None)? {
                Ok(n) => n,
                Err((c, w)) => return fail(c, &w),
            };
            out!("{}\n{}\n{email}\n{}\n{max_p}\n{stored}", t.name, tool.name, current.len());
            Ok(())
        }
        "rotate-key" => {
            let (tool, email) = match match_team_account(&config, &t, target.unwrap_or_default()) {
                Ok(x) => x,
                Err((c, w)) => return fail(c, &w),
            };
            let next_epoch = key_epoch_of(&config, tool.name, &email) + 1;
            let ep_map = config.dict("browser_key_epochs").unwrap_or_default();
            let rows = ep_map.dict(tool.name).unwrap_or_default();
            rows.set(email.as_str(), next_epoch);
            ep_map.set(tool.name, rows);
            config.set("browser_key_epochs", ep_map);
            a.set("config", config);
            let stored = admin::save_and_publish_if_attached(&t, &a)?;
            forget_grants();
            out!("{}\n{}\n{email}\n{next_epoch}\n{stored}", t.name, tool.name);
            Ok(())
        }
        _ => fail("usage", USE),
    }
}

/// `team-join` 同步完首份 `doc` 后的免费 Team 数量守卫：
/// 若加入的目标 Team **不是商业付费版**（`plan == "free"` 且已启用 `browser_service`/`browser_profiles`），而本机已激活了 2 个别的免费 Team，
/// 则拒绝把第 3 个免费浏览器 Team 挂进来；若目标 Team 是 **商业付费版**（`plan != "free"`）或纯终端 CLI Team，则直接放行！
pub fn allow_joining_team_doc(new_tid: &str, new_root: &str, doc: &Dict) -> Result<(), String> {
    let view = view_from_doc(
        Team {
            id: new_tid.to_string(),
            name: doc.str("name").map(|s| s.to_string()).unwrap_or_default(),
            url: String::new(),
            pins: Vec::new(),
            root: new_root.to_string(),
            role: Role::Member,
            dev: String::new(),
            device: String::new(),
            raw: Dict::new(),
        },
        0, // 刚取回来的，还没记下是第几版：这里只看套餐
        doc.copy(),
    );
    // 已付费商业版 Team 或未启用浏览器服务的普通 CLI Team 永远放行
    if view.is_paid() || (!view.is_activated() && view.enabled_profiles().is_empty()) {
        return Ok(());
    }
    let free_other: usize = active_free_browser_teams().into_iter().filter(|id| id != new_tid).count();
    if free_other >= FREE_MAX_TEAMS {
        return Err(format!(
            "这台设备已经在 {free_other} 个用免费版浏览器服务的 Team 里了（最多 {FREE_MAX_TEAMS} 个）：先退出一个不用的，或者请这个 Team 的管理员升级套餐"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_SEED: &str = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20";
    const SAMPLE_TEAM_ROOT: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPUL7hSEVHXfYDWvDx/ozOeLVzcLMWYwN8Ru2CqCdG8d";
    const SAMPLE_TID: &str = "45391bb0e9129a8a817e3e03219a08a8";
    const SAMPLE_SALT: &str = "aabbccddeeff00112233445566778899";
    const SAMPLE_MASTER: &str = "1111111111111111222222222222222233333333333333334444444444444444";

    #[test]
    fn a_421_is_sent_again() {
        // 一次次回什么；给出最后交回的和一共送了几次
        let run = |answers: &[i64]| {
            let mut sent = 0;
            let got = past_misdirected(&[0, 0, 0], || {
                sent += 1;
                Ok((answers[sent - 1], sent))
            });
            (got.unwrap(), sent)
        };
        assert_eq!(run(&[421, 421, 200]), ((200, 3), 3), "交回的是最后那一次的");
        assert_eq!(run(&[421, 421, 421, 200]), ((200, 4), 4));
        assert_eq!(run(&[421, 421, 421, 421, 200]), ((421, 4), 4), "一直是 421：照报");
        for code in [0, 200, 401, 429, 502] {
            assert_eq!(run(&[code, 200]), ((code, 1), 1), "别的都只送一次");
        }
    }

    #[test]
    fn grant_and_roster_signatures_and_quotas() {
        let (kp, pub_line_str) = load_ed25519_keypair(SAMPLE_SEED).unwrap();
        // Free plan automatically clamps max_profiles to FREE_MAX_PROFILES (3)
        let wide = Quota { profiles: 99, versions: 2, vault_bytes: DEFAULT_VAULT_MAX_BYTES };
        let g = PlanGrant::sign(&kp, SAMPLE_TID, SAMPLE_TEAM_ROOT, "free", wide, 1000, 2000).unwrap();
        assert_eq!(g.max_profiles, 3);
        assert_eq!(g.effective_max_profiles(), 3);
        assert!(!g.is_paid());
        assert!(g.verify_with(&pub_line_str, SAMPLE_TID, Some(SAMPLE_TEAM_ROOT)));
        assert!(!g.verify_with(DEFAULT_COMMERCIAL_PUBKEY, SAMPLE_TID, Some(SAMPLE_TEAM_ROOT)));

        // Tampering max_profiles invalidates both deserialization (for free > 3) and signature
        let tampered = g.to_dict();
        tampered.set("plan", "pro");
        tampered.set("max_profiles", 50);
        let parsed_tampered = PlanGrant::from_dict(&tampered).unwrap();
        assert!(!parsed_tampered.verify_with(&pub_line_str, SAMPLE_TID, Some(SAMPLE_TEAM_ROOT)));

        let p1 = profile_pid(SAMPLE_SALT, "claude", "alice@example.com").unwrap();
        let p2 = profile_pid(SAMPLE_SALT, "codex", "alice@example.com").unwrap();
        let p3 = profile_pid(SAMPLE_SALT, "agy", "bob@example.com").unwrap();
        let p4 = profile_pid(SAMPLE_SALT, "claude", "dave@example.com").unwrap();
        // Same email across claude & codex yields distinct physical profile IDs!
        assert_ne!(p1, p2);

        let r3 = ProfileRoster::sign(&kp, SAMPLE_TID, 1, &[p1.clone(), p2.clone(), p3.clone()], 1005).unwrap();
        assert!(r3.verify_with(&pub_line_str, SAMPLE_TID, g.effective_max_profiles()));
        assert!(r3.contains(&p1) && !r3.contains(&p4));

        // A 4-profile roster fails verification against a Free grant's max_profiles (3)
        let r4 = ProfileRoster::sign(&kp, SAMPLE_TID, 2, &[p1, p2, p3, p4], 1010).unwrap();
        assert!(!r4.verify_with(&pub_line_str, SAMPLE_TID, g.effective_max_profiles()));
        assert!(r4.verify_with(&pub_line_str, SAMPLE_TID, 10));
    }

    #[test]
    fn browser_keys_are_scoped_exclusively_to_granted_profiles() {
        let k1 = derive_browser_key(SAMPLE_MASTER, 1, "claude", "alice@example.com").unwrap();
        let k1_rot = derive_browser_key(SAMPLE_MASTER, 2, "claude", "alice@example.com").unwrap();
        let k2 = derive_browser_key(SAMPLE_MASTER, 1, "codex", "alice@example.com").unwrap();
        assert_ne!(k1, k1_rot);
        assert_ne!(k1, k2);
        assert!(hex64_ok(&k1));

        let t = Team {
            id: SAMPLE_TID.into(),
            name: "测试组".into(),
            url: "https://127.0.0.1:18443".into(),
            pins: Vec::new(),
            root: SAMPLE_TEAM_ROOT.into(),
            role: Role::Admin,
            dev: "0123456789abcdef".into(),
            device: "mac".into(),
            raw: Dict::new(),
        };
        let a = dict! {
            "master" => SAMPLE_MASTER,
            "salt" => SAMPLE_SALT,
            "config" => dict! {
                "accounts" => dict! {
                    "claude" => dict! { "alice@example.com" => "US-A", "bob@example.com" => "US-B" },
                    "codex" => dict! { "alice@example.com" => "US-A" },
                },
                "browser_profiles" => dict! {
                    "claude" => str_list(["alice@example.com", "bob@example.com"]),
                    "codex" => str_list(["alice@example.com"]),
                },
            },
        };
        // Member device granted ONLY claude:alice@example.com must NEVER receive bob's or codex:alice's browser_keys!
        let granted = dict! {
            "claude" => dict! { "alice@example.com" => "US-A" },
        };
        let doc = dict! {};
        inject_device_browser_fields(&t, &a, &Dict::new(), &granted, &doc);
        assert!(doc_browser_problems(&doc).is_empty());
        let bk = doc.dict("browser_keys").unwrap();
        assert!(bk.dict("codex").is_none());
        let claude_bk = bk.dict("claude").unwrap();
        assert!(claude_bk.dict("alice@example.com").is_some());
        assert!(claude_bk.dict("bob@example.com").is_none());
    }

    /// 一份签好的凭证；配额照那一档的
    fn grant(plan: &str, iat: i64, exp: i64) -> PlanGrant {
        let (kp, _) = load_ed25519_keypair(SAMPLE_SEED).unwrap();
        let quota = crate::cmd::team::plans::paid_plan(plan).map_or(FREE.quota(), |p| p.quota());
        PlanGrant::sign(&kp, SAMPLE_TID, SAMPLE_TEAM_ROOT, plan, quota, iat, exp).unwrap()
    }

    #[test]
    fn the_free_plan_never_runs_out() {
        let free = grant("free", 1000, 2000);
        assert_eq!(free.expires(), None);
        assert!(!free.is_expired_at(i64::MAX));
        let pro = grant("pro", 1000, 2000);
        assert_eq!(pro.expires(), Some(2000));
        assert!(!pro.is_expired_at(2000) && pro.is_expired_at(2001));
    }

    #[test]
    fn when_the_plan_is_checked_again() {
        let now = 1_000_000_000;
        let live = grant("pro", now - 100 * 86400, now + 86400);
        assert!(check_due(&live, None, now), "没问过的马上问");
        assert!(!check_due(&live, Some(now - PLAN_CHECK_EVERY + 1), now));
        assert!(check_due(&live, Some(now - PLAN_CHECK_EVERY), now));
        assert!(check_due(&live, Some(now + 60), now), "记着的时间在以后（改过系统的钟）：再问一次");
        let late = grant("pro", now - 100 * 86400, now - 3600);
        assert!(check_due(&late, Some(now - 7200), now), "上次问的时候还没到期，现在到了");
        assert!(!check_due(&late, Some(now - 1800), now));
        assert!(!check_due(&late, Some(now - 1800), now - 1800 + PLAN_CHECK_EXPIRED - 1));
        assert!(check_due(&late, Some(now - 1800), now - 1800 + PLAN_CHECK_EXPIRED));
    }

    #[test]
    fn what_comes_after_the_current_plan() {
        let rows = json::loads(
            r#"{"later": [{"plan": "pro", "secs": 86401}, {"plan": "Bad Plan", "secs": 5}, {"plan": "max", "secs": 0}, {"secs": 9}, 3, {"plan": "zz-new", "secs": 1}]}"#,
        )
        .unwrap()
        .as_dict()
        .unwrap();
        let later = later_of(Some(&rows));
        assert_eq!(later, [("pro".to_string(), 86401), ("zz-new".to_string(), 1)], "不像样的不要，不认得的档位留着");
        assert_eq!(later_line(&later), "Pro 2 天、Zz-new 1 天");
        assert!(later_of(None).is_empty() && later_of(Some(&Dict::new())).is_empty());
        let many = Dict::new();
        many.set("later", V::List(List::from_vec((0..20).map(|_| V::Dict(dict! { "plan" => "pro", "secs" => 1 })).collect())));
        assert_eq!(later_of(Some(&many)).len(), 8);
    }

    #[test]
    fn what_a_code_did_to_the_days() {
        let g = grant("max", 1000, 1_900_000_000);
        let until = strftime_local("%Y-%m-%d", 1_900_000_000.0);
        let none: &[(String, i64)] = &[];
        assert_eq!(redeemed_line("new", &g, none), format!("用到 {until}"));
        assert_eq!(redeemed_line("more", &g, none), format!("天数加上了，用到 {until}"));
        assert_eq!(
            redeemed_line("up", &g, &[("pro".into(), 10 * 86400)]),
            format!("马上换成了 Max，用到 {until}；用完以后接着用 Pro 10 天")
        );
        assert!(redeemed_line("later", &g, none).contains("排在后面"));
        assert!(redeemed_line("again", &g, none).contains("天数没有变"));
        assert_eq!(redeemed_line("", &g, none), "", "开免费版、直签、以前的网关没有这一项");
    }

    #[test]
    fn which_accounts_are_enabled_on_activation() {
        let config = dict! {
            "accounts" => dict! {
                "claude" => dict! { "a@example.com" => "US-A", "b@example.com" => "US-A", "c@example.com" => "US-A" },
                "codex" => dict! { "d@example.com" => "US-A" },
            },
        };
        let names = |l: &[(&'static str, String)]| l.iter().map(|(t, e)| format!("{t}:{e}")).collect::<Vec<_>>();
        let c = |e: &str| vec![("claude", e.to_string())];
        // 第一次激活：正在用独立浏览器的在前，别的照工具、邮箱的先后补满
        let first = default_profiles_for_team(&config, 3, 3, &[], |t, _| t.name == "codex");
        assert_eq!(names(&first), ["codex:d@example.com", "claude:a@example.com", "claude:b@example.com"]);
        // 点名启用一个的：别的账号接着用 Google Chrome，不顺带换掉
        let one = default_profiles_for_team(&config, 3, 3, &c("c@example.com"), |t, _| t.name == "codex");
        assert_eq!(names(&one), ["claude:c@example.com", "codex:d@example.com"]);
        // 原来满着、换到更大的一档：补上剩下的；没满的是自己移出过，不再自动加
        config.set("browser_profiles", browser_profiles_dict(&first, |_, _| true).unwrap());
        assert_eq!(default_profiles_for_team(&config, 20, 3, &[], |_, _| false).len(), 4);
        assert_eq!(default_profiles_for_team(&config, 20, 20, &[], |_, _| false).len(), 3);
        // 换小了：启用过的都留着（多出来的排在后面），点名的挤不掉别人
        let small = default_profiles_for_team(&config, 1, 20, &c("c@example.com"), |_, _| false);
        assert_eq!(small.len(), 3);
        assert!(!names(&small).contains(&"claude:c@example.com".to_string()));
    }

    #[test]
    fn a_member_is_told_when_the_list_is_full() {
        let claude = tools().iter().find(|t| t.name == "claude").unwrap();
        let view = |pids: &[String]| {
            let (kp, _) = load_ed25519_keypair(SAMPLE_SEED).unwrap();
            TeamBrowserView {
                team: Team {
                    id: SAMPLE_TID.into(),
                    name: "测试组".into(),
                    url: String::new(),
                    pins: Vec::new(),
                    root: SAMPLE_TEAM_ROOT.into(),
                    role: Role::Member,
                    dev: "0123456789abcdef".into(),
                    device: "mac".into(),
                    raw: Dict::new(),
                },
                salt: SAMPLE_SALT.into(),
                seq: 1,
                doc: dict! {
                    "accounts" => dict! { "claude" => dict! { "alice@example.com" => "US-A" } },
                    "browser_profiles" => dict! { "claude" => str_list(["alice@example.com"]) },
                },
                grant: Some(grant("free", 1000, 2000)),
                roster: ProfileRoster::sign(&kp, SAMPLE_TID, 1, pids, 1000),
                seat: None,
                endpoint: String::new(),
                pins: Vec::new(),
            }
        };
        let pid = |e: &str| profile_pid(SAMPLE_SALT, "claude", e).unwrap();
        let others = [pid("x@example.com"), pid("y@example.com"), pid("z@example.com")];
        // 名册满了、里面没有它：排在后面，不是「名单还没对上」
        let (why, text) = resolve_in(&[view(&others)], claude, "alice@example.com").err().unwrap();
        assert_eq!(why, Block::Full);
        assert!(text.contains("请它的管理员升级套餐"), "{text}");
        let (why, _) = resolve_in(&[view(&others[..2])], claude, "alice@example.com").err().unwrap();
        assert_eq!(why, Block::Roster);
        // 在名册里了，差的是这台设备的备份密钥
        let (why, _) = resolve_in(&[view(&[pid("alice@example.com")])], claude, "alice@example.com").err().unwrap();
        assert_eq!(why, Block::NoKey);
    }

    #[test]
    fn parses_unencrypted_openssh_ed25519_private_key() {
        let tmp = crate::py::fs::TempDir::new().unwrap();
        let kf = path::join(&tmp.path, "test_ed25519");
        crate::cmd::hub::keygen(&kf, "test").unwrap();
        let priv_txt = read_text(&kf).unwrap();
        let pub_txt = pub_line(&kf).unwrap();
        let (kp, derived_pub) = load_ed25519_keypair(&priv_txt).unwrap();
        assert_eq!(derived_pub, root_line(&pub_txt).unwrap());
        let sig = b64encode(kp.sign(b"hello").as_ref());
        assert!(verify_raw_ed25519(&derived_pub, b"hello", &sig));
    }
}
