//! 导出的文件（换一台 Mac 用的那一份）：
//!
//! ```text
//! "CCAB" | 版本（1 字节，1）| 头的长度（4 字节，大端）| 头（JSON，明文）| 密文（AES-256-GCM，16 字节的标签接在最后）
//! ```
//!
//! 头写着口令怎么变成密钥：`{"v":1,"kdf":"pbkdf2-sha256","rounds":600000,"salt":"…","nonce":"…"}`（盐 16 字节、nonce 12 字节，base64）。
//! 密钥是 PBKDF2-HMAC-SHA256(口令, 盐, 轮数) 的 32 字节；前面这些字节（到头的最后一个字节）是附加数据，改了一个字节就解不开。
//! 明文是 zlib 压缩过的一段 JSON（`browser.rs` 的 `payload`）。每个文件的盐、nonce 都是新的随机数，同一个密钥不会用两次。

use crate::py::base64;
use crate::py::fail::{die, R};
use crate::py::json;
use crate::py::obj::V;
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

/// 打不开的原因（bash 照它说给用户：不是导出的文件、版本太新、口令不对）
#[derive(Debug, PartialEq)]
pub enum Bad {
    /// 不是 cca 导出的浏览器资料
    NotOurs,
    /// 更新的 cca 导出的（这一版不认）
    Newer,
    /// 口令不对，或者文件被改过、不完整
    Pass,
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

/// 用口令打开：解密、核对标签、解压
pub fn open(pass: &[u8], data: &[u8]) -> R<Result<Vec<u8>, Bad>> {
    if data.len() < 9 || &data[..4] != MAGIC {
        return Ok(Err(Bad::NotOurs));
    }
    if data[4] != VERSION {
        return Ok(Err(if data[4] > VERSION { Bad::Newer } else { Bad::NotOurs }));
    }
    let hlen = u32::from_be_bytes(data[5..9].try_into().expect("4 个字节")) as usize;
    if hlen > HEAD_MAX || data.len() < 9 + hlen + 16 {
        return Ok(Err(Bad::NotOurs));
    }
    let Ok(head) = json::loads(&String::from_utf8_lossy(&data[9..9 + hlen])) else { return Ok(Err(Bad::NotOurs)) };
    let Some(head) = head.as_dict() else { return Ok(Err(Bad::NotOurs)) };
    if head.get("v").and_then(|v| v.as_int()) != Some(1) || head.str("kdf").as_deref() != Some("pbkdf2-sha256") {
        return Ok(Err(Bad::Newer));
    }
    let rounds = head.get("rounds").and_then(|r| r.as_int()).filter(|r| (1..=ROUNDS_MAX as i64).contains(r));
    let salt = head.str("salt").and_then(|s| base64::b64decode(&s, true).ok());
    let nonce = head.str("nonce").and_then(|s| base64::b64decode(&s, true).ok()).filter(|n| n.len() == NONCE_LEN);
    let (Some(rounds), Some(salt), Some(nonce)) = (rounds, salt, nonce) else { return Ok(Err(Bad::NotOurs)) };
    let n: [u8; NONCE_LEN] = nonce.as_slice().try_into().expect("上面核对过长度");
    let mut body = data[9 + hlen..].to_vec();
    let key = key_of(pass, &salt, rounds as u32)?;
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
}
