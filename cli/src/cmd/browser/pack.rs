//! 导出的文件（换一台 Mac 用的那一份）：
//!
//! ```text
//! "CCAB" | 版本（1 字节，1）| 头的长度（4 字节，大端）| 头（JSON，明文）| 密文（AES-256-GCM，16 字节的标签接在最后）
//! ```
//!
//! 头写着口令怎么变成密钥：`{"v":1,"kdf":"pbkdf2-sha256","rounds":600000,"salt":"…","nonce":"…"}`（盐 16 字节、nonce 12 字节，base64）。
//! 密钥是 PBKDF2-HMAC-SHA256(口令, 盐, 轮数) 的 32 字节；前面这些字节（到头的最后一个字节）是附加数据，改了一个字节就解不开。
//! 明文是 zlib 压缩过的一段 JSON（`browser.rs` 的 `payload`）。每个文件的盐、nonce 都是新的随机数，同一个密钥不会用两次。

use crate::cmd::hub::hex32;
use crate::py::base64;
use crate::py::fail::{die, R};
use crate::py::hash::hmac_sha256;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::{rand, zlib};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use std::num::NonZeroU32;

const MAGIC: &[u8; 4] = b"CCAB";
const VERSION: u8 = 1;
/// PBKDF2 的轮数（OWASP 2023 给 PBKDF2-HMAC-SHA256 的建议；这台 Mac 上约 0.3 秒）
pub const ROUNDS: u32 = 600_000;
/// 读别人的文件时认的轮数上限：头是明文，写个很大的数能让导入卡上很久
const ROUNDS_MAX: u32 = 10_000_000;
const HEAD_MAX: usize = 4096;
const SALT_LEN: usize = 16;
/// 解压出来最多多大（Local Storage、书签、几千条 Cookie 远远用不了这么多）
pub const PLAIN_MAX: usize = 512 << 20;

/// 打不开的原因（bash 照它说给用户：不是导出的文件、版本太新、口令不对、缺 Team 密钥）
#[derive(Debug, PartialEq)]
pub enum Bad {
    /// 不是 cca 导出的浏览器资料
    NotOurs,
    /// 更新的 cca 导出的（这一版不认）
    Newer,
    /// 口令不对，或者文件被改过、不完整
    Pass,
    /// Team 免口令加密包，但这台设备未加入该 Team 或未获授此账号的浏览器密钥
    NoTeamKey,
}

/// `.ccab` 头部声明的密钥派生方式
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackKdf {
    Pass,
    Team { tid: String, pid: String, epoch: i64 },
}

fn parse_header(data: &[u8]) -> Result<(usize, Dict), Bad> {
    if data.len() < 9 || &data[..4] != MAGIC {
        return Err(Bad::NotOurs);
    }
    if data[4] != VERSION {
        return Err(if data[4] > VERSION { Bad::Newer } else { Bad::NotOurs });
    }
    let hlen = u32::from_be_bytes(data[5..9].try_into().expect("4 个字节")) as usize;
    if hlen > HEAD_MAX || data.len() < 9 + hlen + 16 {
        return Err(Bad::NotOurs);
    }
    let Ok(head) = json::loads(&String::from_utf8_lossy(&data[9..9 + hlen])) else {
        return Err(Bad::NotOurs);
    };
    let Some(head) = head.as_dict() else {
        return Err(Bad::NotOurs);
    };
    if head.get("v").and_then(|v| v.as_int()) != Some(1) {
        return Err(Bad::Newer);
    }
    Ok((hlen, head))
}

/// 只读 `.ccab` 头部，判断是传统手工口令包还是 Team 零知识账号密钥包
pub fn peek_kdf(data: &[u8]) -> Result<PackKdf, Bad> {
    let (_, head) = parse_header(data)?;
    match head.str("kdf").as_deref() {
        Some("pbkdf2-sha256") => Ok(PackKdf::Pass),
        Some("team-hmac-sha256") => {
            let tid = head.str("tid").filter(|s| hex32(s)).ok_or(Bad::NotOurs)?.to_string();
            let pid = head.str("pid").filter(|s| hex32(s)).ok_or(Bad::NotOurs)?.to_string();
            let epoch = head.get("epoch").and_then(|e| e.as_int()).filter(|&e| (1..=1_000_000).contains(&e)).ok_or(Bad::NotOurs)?;
            Ok(PackKdf::Team { tid, pid, epoch })
        }
        _ => Err(Bad::Newer),
    }
}

fn team_aead_key(account_key32: &[u8; 32], salt: &[u8]) -> R<LessSafeKey> {
    let derived = hmac_sha256(account_key32, salt);
    match UnboundKey::new(&AES_256_GCM, &derived) {
        Ok(u) => Ok(LessSafeKey::new(u)),
        Err(_) => die("AES-256-GCM 的密钥不对"),
    }
}

fn key_of(pass: &[u8], salt: &[u8], rounds: u32) -> R<LessSafeKey> {
    let mut k = [0u8; 32];
    let Some(n) = NonZeroU32::new(rounds) else { return die("PBKDF2 的轮数不能是 0") };
    ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA256, n, salt, pass, &mut k);
    match UnboundKey::new(&AES_256_GCM, &k) {
        Ok(u) => Ok(LessSafeKey::new(u)),
        Err(_) => die("AES-256-GCM 的密钥不对"),
    }
}

/// 用口令封好明文（先压缩）
pub fn seal(pass: &[u8], plain: &[u8]) -> R<Vec<u8>> {
    seal_rounds(pass, plain, ROUNDS)
}

pub fn seal_rounds(pass: &[u8], plain: &[u8], rounds: u32) -> R<Vec<u8>> {
    let salt = rand::urandom(SALT_LEN);
    let nonce = rand::urandom(NONCE_LEN);
    let head = crate::dict! {
        "v" => 1, "kdf" => "pbkdf2-sha256", "rounds" => rounds as i64,
        "salt" => base64::b64encode(&salt), "nonce" => base64::b64encode(&nonce),
    };
    let head = json::dumps(&V::Dict(head), json::LINE).into_bytes();
    let mut out = Vec::with_capacity(plain.len() / 2 + head.len() + 64);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.extend_from_slice(&(head.len() as u32).to_be_bytes());
    out.extend_from_slice(&head);
    let mut body = zlib::compress(plain, 6);
    let n: [u8; NONCE_LEN] = nonce.as_slice().try_into().expect("NONCE_LEN 个字节");
    if key_of(pass, &salt, rounds)?
        .seal_in_place_append_tag(Nonce::assume_unique_for_key(n), Aad::from(&out[..]), &mut body)
        .is_err()
    {
        return die("加密失败");
    }
    out.extend_from_slice(&body);
    Ok(out)
}

/// 用 Team 下发的每账号 256-bit 零知识密钥封好明文（免口令 `.ccab` 与云端 Vault 共用）
pub fn seal_team(tid: &str, pid: &str, epoch: i64, account_key32: &[u8; 32], plain: &[u8]) -> R<Vec<u8>> {
    if !hex32(tid) || !hex32(pid) || !(1..=1_000_000).contains(&epoch) {
        return die("Team 浏览器备份包参数不对");
    }
    let salt = rand::urandom(SALT_LEN);
    let nonce = rand::urandom(NONCE_LEN);
    let head = crate::dict! {
        "v" => 1,
        "kdf" => "team-hmac-sha256",
        "tid" => tid,
        "pid" => pid,
        "epoch" => epoch,
        "salt" => base64::b64encode(&salt),
        "nonce" => base64::b64encode(&nonce),
    };
    let head = json::dumps(&V::Dict(head), json::LINE).into_bytes();
    let mut out = Vec::with_capacity(plain.len() / 2 + head.len() + 64);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.extend_from_slice(&(head.len() as u32).to_be_bytes());
    out.extend_from_slice(&head);
    let mut body = zlib::compress(plain, 6);
    let n: [u8; NONCE_LEN] = nonce.as_slice().try_into().expect("NONCE_LEN 个字节");
    if team_aead_key(account_key32, &salt)?
        .seal_in_place_append_tag(Nonce::assume_unique_for_key(n), Aad::from(&out[..]), &mut body)
        .is_err()
    {
        return die("加密失败");
    }
    out.extend_from_slice(&body);
    Ok(out)
}

#[cfg(test)]
pub fn open(pass: &[u8], data: &[u8]) -> R<Result<Vec<u8>, Bad>> {
    open_with(pass, data, |_, _, _| None)
}

/// 自动按头部选择手工口令或 Team 零知识账号密钥打开 `.ccab`
pub fn open_with(
    pass: &[u8],
    data: &[u8],
    mut find_team_key: impl FnMut(&str, &str, i64) -> Option<[u8; 32]>,
) -> R<Result<Vec<u8>, Bad>> {
    let (hlen, head) = match parse_header(data) {
        Ok(x) => x,
        Err(b) => return Ok(Err(b)),
    };
    let kdf = match peek_kdf(data) {
        Ok(k) => k,
        Err(b) => return Ok(Err(b)),
    };
    let salt = head.str("salt").and_then(|s| base64::b64decode(&s, true).ok()).filter(|s| !s.is_empty());
    let nonce = head.str("nonce").and_then(|s| base64::b64decode(&s, true).ok()).filter(|n| n.len() == NONCE_LEN);
    let (Some(salt), Some(nonce)) = (salt, nonce) else { return Ok(Err(Bad::NotOurs)) };
    let key = match kdf {
        PackKdf::Pass => {
            let Some(rounds) = head.get("rounds").and_then(|r| r.as_int()).filter(|r| (1..=ROUNDS_MAX as i64).contains(r)) else {
                return Ok(Err(Bad::NotOurs));
            };
            key_of(pass, &salt, rounds as u32)?
        }
        PackKdf::Team { tid, pid, epoch } => {
            let Some(k32) = find_team_key(&tid, &pid, epoch) else {
                return Ok(Err(Bad::NoTeamKey));
            };
            team_aead_key(&k32, &salt)?
        }
    };
    let n: [u8; NONCE_LEN] = nonce.as_slice().try_into().expect("上面核对过长度");
    let mut body = data[9 + hlen..].to_vec();
    let Ok(plain) = key.open_in_place(Nonce::assume_unique_for_key(n), Aad::from(&data[..9 + hlen]), &mut body) else {
        return Ok(Err(Bad::Pass));
    };
    match zlib::decompress_limited(plain, PLAIN_MAX) {
        Some((raw, false)) => Ok(Ok(raw)),
        Some((_, true)) => die("解压出来太大了"),
        None => Ok(Err(Bad::Pass)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST: u32 = 1000;

    #[test]
    fn round_trip() {
        let plain = br#"{"v":1,"cookies":[]}"#.repeat(50);
        let sealed = seal_rounds(b"correct horse", &plain, FAST).unwrap();
        assert_eq!(&sealed[..4], b"CCAB");
        assert_eq!(open(b"correct horse", &sealed).unwrap(), Ok(plain.clone()));
        let again = seal_rounds(b"correct horse", &plain, FAST).unwrap();
        assert_ne!(sealed, again, "每次的盐、nonce 都是新的");
    }

    #[test]
    fn wrong_pass_and_tampering_never_open() {
        let sealed = seal_rounds(b"correct horse", b"secret cookies", FAST).unwrap();
        assert_eq!(open(b"wrong horse", &sealed).unwrap(), Err(Bad::Pass));
        let body = sealed.len() - 5;
        for i in [10, body] {
            let mut bad = sealed.clone();
            bad[i] ^= 1;
            assert!(open(b"correct horse", &bad).unwrap().is_err(), "改了第 {i} 个字节");
        }
        assert_eq!(open(b"correct horse", &sealed[..sealed.len() - 1]).unwrap(), Err(Bad::Pass), "截掉一截");
    }

    /// 换掉头里的一项，照样拼回去（密文不动）
    fn with_head(sealed: &[u8], k: &str, v: V) -> Vec<u8> {
        let hlen = u32::from_be_bytes(sealed[5..9].try_into().unwrap()) as usize;
        let head = json::loads(&String::from_utf8_lossy(&sealed[9..9 + hlen])).unwrap().as_dict().unwrap();
        head.set(k, v);
        let head = json::dumps(&V::Dict(head), json::LINE);
        let mut out = b"CCAB\x01".to_vec();
        out.extend_from_slice(&(head.len() as u32).to_be_bytes());
        out.extend_from_slice(head.as_bytes());
        out.extend_from_slice(&sealed[9 + hlen..]);
        out
    }

    #[test]
    fn foreign_and_newer_files() {
        assert_eq!(open(b"x", b"{\"cookies\":[]}").unwrap(), Err(Bad::NotOurs));
        let mut newer = seal_rounds(b"x", b"y", FAST).unwrap();
        newer[4] = 2;
        assert_eq!(open(b"x", &newer).unwrap(), Err(Bad::Newer));
        let sealed = seal_rounds(b"x", b"y", FAST).unwrap();
        assert_eq!(open(b"x", &with_head(&sealed, "rounds", V::Int(FAST as i64))).unwrap(), Ok(b"y".to_vec()), "原样拼回去打得开");
        // 头里的轮数大得离谱：不去算（不然能卡住导入）
        assert_eq!(open(b"x", &with_head(&sealed, "rounds", V::Int(99_999_999))).unwrap(), Err(Bad::NotOurs));
        assert_eq!(open(b"x", &with_head(&sealed, "kdf", V::from("argon2id"))).unwrap(), Err(Bad::Newer), "不认识的算法");
    }

    #[test]
    fn the_header_is_authenticated() {
        // 头里换一个盐：密钥变了、附加数据也变了，解不开
        let sealed = seal_rounds(b"x", b"payload", FAST).unwrap();
        let other = with_head(&sealed, "salt", V::from(base64::b64encode(&[7u8; SALT_LEN])));
        assert_eq!(open(b"x", &other).unwrap(), Err(Bad::Pass));
    }

    #[test]
    fn team_key_round_trip_and_aad_protection() {
        let tid = "45391bb0e9129a8a817e3e03219a08a8";
        let pid = "9f86d081884c7d659a2feaa0c55ad015";
        let k32 = [0x42u8; 32];
        let plain = br#"{"v":1,"tool":"claude","cookies":[{"name":"sessionKey"}]}"#;
        let sealed = seal_team(tid, pid, 1, &k32, plain).unwrap();
        assert_eq!(peek_kdf(&sealed), Ok(PackKdf::Team { tid: tid.into(), pid: pid.into(), epoch: 1 }));
        assert_eq!(open(b"", &sealed).unwrap(), Err(Bad::NoTeamKey));
        let opened = open_with(b"", &sealed, |t, p, ep| (t == tid && p == pid && ep == 1).then_some(k32)).unwrap();
        assert_eq!(opened, Ok(plain.to_vec()));
        // Wrong key or tampered pid in header fails AEAD authentication
        let wrong_key = open_with(b"", &sealed, |_, _, _| Some([0x99u8; 32])).unwrap();
        assert_eq!(wrong_key, Err(Bad::Pass));
        let tampered_pid = with_head(&sealed, "pid", V::from("11111111111111112222222222222222"));
        let res_tampered = open_with(b"", &tampered_pid, |_, _, _| Some(k32)).unwrap();
        assert_eq!(res_tampered, Err(Bad::Pass));
    }
}
