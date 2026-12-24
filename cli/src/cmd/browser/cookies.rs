//! `CCA-Chromium` 免弹窗钥匙串主密钥与离线 SQLite `v10`/`v11` Cookie 加解密引擎
//! （对齐 `cca-browser` 的 `keychain_crypto.py`、`chrome_cookies_db.py` 与 `012-macos-keychain-free-os-crypt.patch`）：
//! - 256-bit 随机主密钥只存进 macOS 登录钥匙串（服务名 `cca-browser-safe-storage`，经 Apple 签名的 `/usr/bin/security -i` stdin 读写），
//!   派生 `CCA_OS_CRYPT_PASSWORD` 经账号备份目录下的一次性 `0600` 文件交给 `CCA-Chromium`（内核读取后立即 `unlink`，消除 Ad-hoc 签名周更弹窗）。
//! - 纯 Rust 实现 FIPS-197 AES-128-CBC + PKCS#7（零外部依赖、四个编译目标通用），配合 `ring::pbkdf2::PBKDF2_HMAC_SHA1` 与 `sha2::Sha256`
//!   完整支持 Chromium `v11`（自定义 `--user-data-dir` 的 `pepper` 盐）和 `v10`（`saltysalt` 盐）及 M100+ 32 字节 `SHA256(host_key)` 前缀校验。
//! - 按需 `dlopen("/usr/lib/libsqlite3.dylib")`（不在启动路径上链接任何系统库）：离线提取、注入、原地重加密 `Default/Cookies`（完整保留
//!   分区 Cookie CHIPS `top_frame_site_key` / `has_cross_site_ancestor`、`SameSite`、`HttpOnly`、`Secure`、`Priority` 等全部属性）。

use super::super::dock::home_swapped;
use super::super::secrets::{keyfile_del, keyfile_read, keyfile_store, keyfile_write, ks_del, ks_read, ks_write};
use crate::core::base::{Lock, RO};
use crate::dict;
use crate::py::fail::{die, R};
use crate::py::fs::{self, makedirs_mode};
use crate::py::obj::Dict;
use crate::py::proc::getenv;
use crate::py::time::time;
use crate::py::url::urlsplit;
use crate::py::{base64, path, rand};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::num::NonZeroU32;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

pub const KEYCHAIN_SVC: &str = "cca-browser-safe-storage";
pub const KEYCHAIN_ACCT: &str = "master-key-v1";

/// WebKit 时间起点（1601-01-01）到 Unix 纪元（1970-01-01）的秒数差
const WEBKIT_EPOCH_DELTA_SECONDS: f64 = 11_644_473_600.0;
const CHROME_AES_IV: [u8; 16] = [b' '; 16];
const HOST_HASH_LEN: usize = 32;

/// 没有分区的 Cookie，浏览器在 `has_cross_site_ancestor` 里写的是 1（2026-12-24 拿真的 Chrome、CCA-Chromium 159 试的）。它换掉、删掉一条时连这
/// 一列一起比，写成 0 的那一行它动不了：网站换了新的，旧的还在，再打开一次它清理重复的，删掉的反而是新的那一行，从此又是旧的；网站删掉的
/// （退出了登录）下次又回来。4.1.16 及以前离线写的都是 0：打开以前就地改对（[`rekey_cookies_db_with_pw`]）
const NO_PARTITION: i64 = 1;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RekeyStats {
    pub kept: usize,
    pub rekeyed: usize,
    pub opaque: usize,
    /// 以前离线写错了 [`NO_PARTITION`] 的几行：改对了，或者浏览器后来又写过同一条、去掉了旧的
    pub mended: usize,
}

// ============================================================================
// 1. 纯 Rust FIPS-197 AES-128 + CBC + PKCS#7（零新增 crate、全平台静态可用）
// ============================================================================

mod aes128 {
    const SBOX: [u8; 256] = [
        0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76, 0xca, 0x82, 0xc9, 0x7d,
        0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0, 0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc,
        0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15, 0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2,
        0xeb, 0x27, 0xb2, 0x75, 0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
        0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf, 0xd0, 0xef, 0xaa, 0xfb,
        0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8, 0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5,
        0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2, 0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d,
        0x64, 0x5d, 0x19, 0x73, 0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
        0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79, 0xe7, 0xc8, 0x37, 0x6d,
        0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08, 0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6,
        0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a, 0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9,
        0x86, 0xc1, 0x1d, 0x9e, 0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
        0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
    ];

    const INV_SBOX: [u8; 256] = [
        0x52, 0x09, 0x6a, 0xd5, 0x30, 0x36, 0xa5, 0x38, 0xbf, 0x40, 0xa3, 0x9e, 0x81, 0xf3, 0xd7, 0xfb, 0x7c, 0xe3, 0x39, 0x82,
        0x9b, 0x2f, 0xff, 0x87, 0x34, 0x8e, 0x43, 0x44, 0xc4, 0xde, 0xe9, 0xcb, 0x54, 0x7b, 0x94, 0x32, 0xa6, 0xc2, 0x23, 0x3d,
        0xee, 0x4c, 0x95, 0x0b, 0x42, 0xfa, 0xc3, 0x4e, 0x08, 0x2e, 0xa1, 0x66, 0x28, 0xd9, 0x24, 0xb2, 0x76, 0x5b, 0xa2, 0x49,
        0x6d, 0x8b, 0xd1, 0x25, 0x72, 0xf8, 0xf6, 0x64, 0x86, 0x68, 0x98, 0x16, 0xd4, 0xa4, 0x5c, 0xcc, 0x5d, 0x65, 0xb6, 0x92,
        0x6c, 0x70, 0x48, 0x50, 0xfd, 0xed, 0xb9, 0xda, 0x5e, 0x15, 0x46, 0x57, 0xa7, 0x8d, 0x9d, 0x84, 0x90, 0xd8, 0xab, 0x00,
        0x8c, 0xbc, 0xd3, 0x0a, 0xf7, 0xe4, 0x58, 0x05, 0xb8, 0xb3, 0x45, 0x06, 0xd0, 0x2c, 0x1e, 0x8f, 0xca, 0x3f, 0x0f, 0x02,
        0xc1, 0xaf, 0xbd, 0x03, 0x01, 0x13, 0x8a, 0x6b, 0x3a, 0x91, 0x11, 0x41, 0x4f, 0x67, 0xdc, 0xea, 0x97, 0xf2, 0xcf, 0xce,
        0xf0, 0xb4, 0xe6, 0x73, 0x96, 0xac, 0x74, 0x22, 0xe7, 0xad, 0x35, 0x85, 0xe2, 0xf9, 0x37, 0xe8, 0x1c, 0x75, 0xdf, 0x6e,
        0x47, 0xf1, 0x1a, 0x71, 0x1d, 0x29, 0xc5, 0x89, 0x6f, 0xb7, 0x62, 0x0e, 0xaa, 0x18, 0xbe, 0x1b, 0xfc, 0x56, 0x3e, 0x4b,
        0xc6, 0xd2, 0x79, 0x20, 0x9a, 0xdb, 0xc0, 0xfe, 0x78, 0xcd, 0x5a, 0xf4, 0x1f, 0xdd, 0xa8, 0x33, 0x88, 0x07, 0xc7, 0x31,
        0xb1, 0x12, 0x10, 0x59, 0x27, 0x80, 0xec, 0x5f, 0x60, 0x51, 0x7f, 0xa9, 0x19, 0xb5, 0x4a, 0x0d, 0x2d, 0xe5, 0x7a, 0x9f,
        0x93, 0xc9, 0x9c, 0xef, 0xa0, 0xe0, 0x3b, 0x4d, 0xae, 0x2a, 0xf5, 0xb0, 0xc8, 0xeb, 0xbb, 0x3c, 0x83, 0x53, 0x99, 0x61,
        0x17, 0x2b, 0x04, 0x7e, 0xba, 0x77, 0xd6, 0x26, 0xe1, 0x69, 0x14, 0x63, 0x55, 0x21, 0x0c, 0x7d,
    ];

    const RCON: [u8; 10] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1b, 0x36];

    #[inline]
    fn gf_mul(mut a: u8, mut b: u8) -> u8 {
        let mut p = 0u8;
        for _ in 0..8 {
            if (b & 1) != 0 {
                p ^= a;
            }
            let hi = a & 0x80;
            a <<= 1;
            if hi != 0 {
                a ^= 0x1b;
            }
            b >>= 1;
        }
        p
    }

    fn expand_key(key: &[u8; 16]) -> [[u8; 16]; 11] {
        let mut rk = [[0u8; 16]; 11];
        rk[0] = *key;
        for r in 0..10 {
            let prev = rk[r];
            let t = [SBOX[prev[13] as usize] ^ RCON[r], SBOX[prev[14] as usize], SBOX[prev[15] as usize], SBOX[prev[12] as usize]];
            let mut next = [0u8; 16];
            for i in 0..4 {
                next[i] = prev[i] ^ t[i];
            }
            for col in 1..4 {
                for i in 0..4 {
                    next[col * 4 + i] = prev[col * 4 + i] ^ next[(col - 1) * 4 + i];
                }
            }
            rk[r + 1] = next;
        }
        rk
    }

    #[inline]
    fn add_round_key(s: &mut [u8; 16], k: &[u8; 16]) {
        for i in 0..16 {
            s[i] ^= k[i];
        }
    }

    #[inline]
    fn shift_rows(s: &mut [u8; 16]) {
        let t = s[1];
        s[1] = s[5];
        s[5] = s[9];
        s[9] = s[13];
        s[13] = t;

        s.swap(2, 10);
        s.swap(6, 14);

        let t = s[15];
        s[15] = s[11];
        s[11] = s[7];
        s[7] = s[3];
        s[3] = t;
    }

    #[inline]
    fn inv_shift_rows(s: &mut [u8; 16]) {
        let t = s[13];
        s[13] = s[9];
        s[9] = s[5];
        s[5] = s[1];
        s[1] = t;

        s.swap(2, 10);
        s.swap(6, 14);

        let t = s[3];
        s[3] = s[7];
        s[7] = s[11];
        s[11] = s[15];
        s[15] = t;
    }

    #[inline]
    fn mix_columns(s: &mut [u8; 16]) {
        for c in 0..4 {
            let i = c * 4;
            let (s0, s1, s2, s3) = (s[i], s[i + 1], s[i + 2], s[i + 3]);
            s[i] = gf_mul(2, s0) ^ gf_mul(3, s1) ^ s2 ^ s3;
            s[i + 1] = s0 ^ gf_mul(2, s1) ^ gf_mul(3, s2) ^ s3;
            s[i + 2] = s0 ^ s1 ^ gf_mul(2, s2) ^ gf_mul(3, s3);
            s[i + 3] = gf_mul(3, s0) ^ s1 ^ s2 ^ gf_mul(2, s3);
        }
    }

    #[inline]
    fn inv_mix_columns(s: &mut [u8; 16]) {
        for c in 0..4 {
            let i = c * 4;
            let (s0, s1, s2, s3) = (s[i], s[i + 1], s[i + 2], s[i + 3]);
            s[i] = gf_mul(14, s0) ^ gf_mul(11, s1) ^ gf_mul(13, s2) ^ gf_mul(9, s3);
            s[i + 1] = gf_mul(9, s0) ^ gf_mul(14, s1) ^ gf_mul(11, s2) ^ gf_mul(13, s3);
            s[i + 2] = gf_mul(13, s0) ^ gf_mul(9, s1) ^ gf_mul(14, s2) ^ gf_mul(11, s3);
            s[i + 3] = gf_mul(11, s0) ^ gf_mul(13, s1) ^ gf_mul(9, s2) ^ gf_mul(14, s3);
        }
    }

    pub(super) fn encrypt_block_rk(rk: &[[u8; 16]; 11], block: &[u8; 16]) -> [u8; 16] {
        let mut s = *block;
        add_round_key(&mut s, &rk[0]);
        for rk_r in &rk[1..10] {
            for b in &mut s {
                *b = SBOX[*b as usize];
            }
            shift_rows(&mut s);
            mix_columns(&mut s);
            add_round_key(&mut s, rk_r);
        }
        for b in &mut s {
            *b = SBOX[*b as usize];
        }
        shift_rows(&mut s);
        add_round_key(&mut s, &rk[10]);
        s
    }

    pub(super) fn decrypt_block_rk(rk: &[[u8; 16]; 11], block: &[u8; 16]) -> [u8; 16] {
        let mut s = *block;
        add_round_key(&mut s, &rk[10]);
        for r in (1..10).rev() {
            inv_shift_rows(&mut s);
            for b in &mut s {
                *b = INV_SBOX[*b as usize];
            }
            add_round_key(&mut s, &rk[r]);
            inv_mix_columns(&mut s);
        }
        inv_shift_rows(&mut s);
        for b in &mut s {
            *b = INV_SBOX[*b as usize];
        }
        add_round_key(&mut s, &rk[0]);
        s
    }

    #[cfg(test)]
    pub(super) fn encrypt_block(key: &[u8; 16], block: &[u8; 16]) -> [u8; 16] {
        encrypt_block_rk(&expand_key(key), block)
    }

    #[cfg(test)]
    pub(super) fn decrypt_block(key: &[u8; 16], block: &[u8; 16]) -> [u8; 16] {
        decrypt_block_rk(&expand_key(key), block)
    }

    pub fn cbc_encrypt(key: &[u8; 16], iv: &[u8; 16], data: &[u8]) -> Vec<u8> {
        let rk = expand_key(key);
        let pad = 16 - (data.len() % 16);
        let mut out = Vec::with_capacity(data.len() + pad);
        let mut prev = *iv;

        let (chunks, rem) = data.as_chunks::<16>();
        for chunk in chunks {
            let mut blk = [0u8; 16];
            for i in 0..16 {
                blk[i] = chunk[i] ^ prev[i];
            }
            let ct = encrypt_block_rk(&rk, &blk);
            out.extend_from_slice(&ct);
            prev = ct;
        }
        let mut last = [pad as u8; 16];
        last[..rem.len()].copy_from_slice(rem);
        for i in 0..16 {
            last[i] ^= prev[i];
        }
        let ct = encrypt_block_rk(&rk, &last);
        out.extend_from_slice(&ct);
        out
    }

    pub fn cbc_decrypt(key: &[u8; 16], iv: &[u8; 16], data: &[u8]) -> Option<Vec<u8>> {
        if data.is_empty() || !data.len().is_multiple_of(16) {
            return None;
        }
        let rk = expand_key(key);
        let mut out = Vec::with_capacity(data.len());
        let mut prev = *iv;
        for ct in data.as_chunks::<16>().0 {
            let mut pt = decrypt_block_rk(&rk, ct);
            for i in 0..16 {
                pt[i] ^= prev[i];
            }
            out.extend_from_slice(&pt);
            prev = *ct;
        }
        let pad = *out.last()? as usize;
        if !(1..=16).contains(&pad) || out.len() < pad {
            return None;
        }
        let mut bad = 0u8;
        for &b in &out[out.len() - pad..] {
            bad |= b ^ (pad as u8);
        }
        if bad != 0 {
            return None;
        }
        out.truncate(out.len() - pad);
        Some(out)
    }
}

// ============================================================================
// 2. 钥匙串主密钥与一次性 `CCA_OS_CRYPT_PASSWORD_FILE` 交付
// ============================================================================

fn security_is_system() -> bool {
    let pathenv = getenv("PATH").unwrap_or_default();
    for dir in pathenv.split(':').filter(|d| !d.is_empty()) {
        let cand = path::join(dir, "security");
        if path::isfile(&cand) {
            return path::realpath(&cand) == "/usr/bin/security";
        }
    }
    true
}

/// 沙箱测试（`home_swapped()`）且 PATH 上没有假 `security`（即指向系统 `/usr/bin/security`）时，用沙箱内的密钥文件，
/// 既保证绝不触碰宿主机真正的 macOS 登录钥匙串，又让不同沙箱拥有各自独立的主密钥（模拟两台不同 Mac）
fn use_sandbox_keyfile() -> bool {
    if cfg!(test) || keyfile_store() {
        return false;
    }
    home_swapped() && security_is_system()
}

fn master_read() -> (i32, String) {
    if use_sandbox_keyfile() {
        keyfile_read(KEYCHAIN_ACCT, KEYCHAIN_SVC)
    } else {
        ks_read(KEYCHAIN_SVC, KEYCHAIN_ACCT)
    }
}

fn master_write(secret: &str) -> R<bool> {
    if use_sandbox_keyfile() {
        keyfile_write(KEYCHAIN_ACCT, KEYCHAIN_SVC, secret)?;
        Ok(keyfile_read(KEYCHAIN_ACCT, KEYCHAIN_SVC).1 == secret)
    } else {
        ks_write(KEYCHAIN_SVC, KEYCHAIN_ACCT, secret)
    }
}

/// 只读获取已存在的主密钥（钥匙串里还没有时返回 `Ok(None)`，锁住或读取失败返回 `Err`）
pub fn try_get_master_key() -> R<Option<String>> {
    if *RO {
        return Ok(None);
    }
    let (rc, s) = master_read();
    if rc == 0 && !s.is_empty() {
        return Ok(Some(s));
    }
    if rc == 0 || rc == 44 {
        return Ok(None);
    }
    die("无法读取钥匙串中的浏览器安全主密钥（钥匙串被锁住了？）")
}

/// 读取或首次生成 256-bit 浏览器安全主密钥（64 位十六进制，经 `security -i` stdin 存入钥匙串）
pub fn get_or_create_master_key() -> R<String> {
    if let Some(existing) = try_get_master_key()? {
        return Ok(existing);
    }
    if *RO {
        return die("只读模式下不能初始化浏览器主密钥");
    }
    let fresh = rand::token_hex(32);
    if !master_write(&fresh)? {
        return die("无法写入钥匙串中的浏览器安全主密钥（钥匙串被锁住了？）");
    }
    Ok(fresh)
}

/// 卸载（`cca restore`）时清除钥匙串里的浏览器主密钥
pub fn forget_master_key() -> R<()> {
    if use_sandbox_keyfile() {
        keyfile_del(KEYCHAIN_SVC)
    } else {
        ks_del(KEYCHAIN_SVC, None)
    }
}

/// 从主密钥派生 Chromium `OSCrypt` 口令（与 `cca-browser` `keychain_crypto.get_os_crypt_password` 完全一致）
pub fn derive_os_crypt_password(master_key: &str) -> String {
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, master_key.as_bytes());
    let tag = ring::hmac::sign(&key, b"cca-chromium-os-crypt-password-v1");
    base64::urlsafe_b64encode(tag.as_ref()).trim_end_matches('=').to_string()
}

/// 拿着 `Lock` 调：主密钥没有就建一把
pub fn active_os_crypt_password() -> R<String> {
    Ok(derive_os_crypt_password(&get_or_create_master_key()?))
}

/// 同上，没拿着 `Lock` 的地方用：要建的时候自己拿。两条命令同时各建一把，后写进去的换掉前面的，前一条命令用它加密的 Cookie 就再也读不出来
pub fn os_crypt_password() -> R<String> {
    if let Some(master) = try_get_master_key()? {
        return Ok(derive_os_crypt_password(&master));
    }
    let _lock = Lock::acquire()?;
    active_os_crypt_password()
}

/// 在 `<acc_dir>/chrome/`（受 `CCA_DIR_PRIVATE` 保护，且不会提前建出空的 `browser-backups` 目录）下写一次性 `0600` 的 `.oscrypt-<rand>.key`：
/// `CCA-Chromium` 启动时（Patch 012）读取后立即 `unlink`，不进命令行，也不留在磁盘上。bash 的 `chrome_key_taken` 等它读走，别抢在前面删
pub fn write_ephemeral_oscrypt_file(acc_dir: &str) -> R<String> {
    let pw = active_os_crypt_password()?;
    let dir = path::join(acc_dir, "chrome");
    makedirs_mode(&dir, 0o700)?;
    fs::chmod(&dir, 0o700)?;

    let now = time();
    for name in fs::listdir_sorted(&dir).unwrap_or_default() {
        if name.starts_with(".oscrypt-") && name.ends_with(".key") {
            let p = path::join(&dir, &name);
            if let Ok(st) = std::fs::symlink_metadata(&p) {
                if now - (st.mtime() as f64) > 120.0 {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    }

    let key_path = path::join(&dir, &format!(".oscrypt-{}.key", rand::token_hex(12)));
    let mut f =
        std::fs::OpenOptions::new().write(true).create_new(true).custom_flags(libc::O_NOFOLLOW).mode(0o600).open(&key_path)?;
    f.write_all(pw.as_bytes())?;
    f.write_all(b"\n")?;
    fs::fsync(&f)?;
    Ok(key_path)
}

// ============================================================================
// 3. Chromium `v10` / `v11` Cookie 值加解密
// ============================================================================

pub fn derive_v10_key(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 16] {
    let mut dk = [0u8; 16];
    let n = NonZeroU32::new(iterations.max(1)).expect("非零");
    ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA1, n, salt, password, &mut dk);
    dk
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().into()
}

pub fn unix_to_webkit_us(unix_ts: f64) -> i64 {
    if unix_ts <= 0.0 {
        0
    } else {
        ((unix_ts + WEBKIT_EPOCH_DELTA_SECONDS) * 1_000_000.0) as i64
    }
}

pub fn webkit_us_to_unix(webkit_us: i64) -> Option<f64> {
    if webkit_us <= 0 {
        return None;
    }
    let v = (webkit_us as f64 / 1_000_000.0) - WEBKIT_EPOCH_DELTA_SECONDS;
    (v > 0.0).then_some(v)
}

/// 用指定的 `OSCrypt` 口令加密一条 Chromium Cookie 值（默认写 `v11` + `pepper` 盐，匹配 Chromium M159+ 自定义 `--user-data-dir`）
pub fn encrypt_cookie_value(plaintext: &str, host_key: &str, include_host_hash: bool, os_crypt_pw: &str, tag: &[u8; 3]) -> Vec<u8> {
    let effective_tag = if tag == b"v10" { b"v10" } else { b"v11" };
    let salt: &[u8] = if effective_tag == b"v11" { b"pepper" } else { b"saltysalt" };
    let mut payload = Vec::with_capacity(HOST_HASH_LEN + plaintext.len());
    if include_host_hash {
        payload.extend_from_slice(&sha256_bytes(host_key.as_bytes()));
    }
    payload.extend_from_slice(plaintext.as_bytes());
    let aes_key = derive_v10_key(os_crypt_pw.as_bytes(), salt, 1003);
    let ct = aes128::cbc_encrypt(&aes_key, &CHROME_AES_IV, &payload);
    let mut out = Vec::with_capacity(3 + ct.len());
    out.extend_from_slice(effective_tag);
    out.extend_from_slice(&ct);
    out
}

/// 解密一条 Chromium `v10` / `v11` Cookie 密文（验证 32 字节 `SHA256(host_key)` 完整性前缀；可选回退 `"peanuts"`）
pub fn decrypt_cookie_value(
    encrypted: &[u8],
    host_key: &str,
    os_crypt_pw: Option<&str>,
    allow_legacy_peanuts: bool,
) -> Option<String> {
    if encrypted.is_empty() {
        return Some(String::new());
    }
    if encrypted.len() < 3 {
        return None;
    }
    let tag = &encrypted[..3];
    if tag != b"v10" && tag != b"v11" {
        return None;
    }
    let body = &encrypted[3..];
    if body.is_empty() {
        return Some(String::new());
    }

    let mut keys: Vec<[u8; 16]> = Vec::with_capacity(5);
    if let Some(pw) = os_crypt_pw.filter(|s| !s.is_empty()) {
        let (first_salt, second_salt): (&[u8], &[u8]) =
            if tag == b"v11" { (b"pepper", b"saltysalt") } else { (b"saltysalt", b"pepper") };
        keys.push(derive_v10_key(pw.as_bytes(), first_salt, 1003));
        keys.push(derive_v10_key(pw.as_bytes(), second_salt, 1003));
    }
    if allow_legacy_peanuts {
        for k in [
            derive_v10_key(b"peanuts", b"pepper", 1003),
            derive_v10_key(b"peanuts", b"saltysalt", 1003),
            derive_v10_key(b"peanuts", b"saltysalt", 1),
        ] {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }

    let expected_hash = sha256_bytes(host_key.as_bytes());
    let mut short_plaintexts: Vec<Vec<u8>> = Vec::new();

    for k in &keys {
        let Some(pt) = aes128::cbc_decrypt(k, &CHROME_AES_IV, body) else { continue };
        if pt.len() >= HOST_HASH_LEN && pt[..HOST_HASH_LEN] == expected_hash {
            if let Ok(s) = String::from_utf8(pt[HOST_HASH_LEN..].to_vec()) {
                return Some(s);
            }
            continue;
        }
        if pt.len() < HOST_HASH_LEN {
            short_plaintexts.push(pt);
        }
    }
    // meta < 24 的旧库没有 32 字节 host_key 哈希前缀
    for pt in short_plaintexts {
        if let Ok(s) = String::from_utf8(pt) {
            return Some(s);
        }
    }
    None
}

// ============================================================================
// 4. 按需 `dlopen` SQLite3 与离线 Chromium `Default/Cookies` 读写 / 原地重加密
// ============================================================================

mod sqlite {
    use crate::py::fail::{die, R};
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::sync::OnceLock;

    pub const SQLITE_OK: c_int = 0;
    pub const SQLITE_ROW: c_int = 100;
    pub const SQLITE_DONE: c_int = 101;
    pub const SQLITE_NULL: c_int = 5;

    pub const SQLITE_OPEN_READONLY: c_int = 0x0000_0001;
    pub const SQLITE_OPEN_READWRITE: c_int = 0x0000_0002;
    pub const SQLITE_OPEN_CREATE: c_int = 0x0000_0004;
    pub const SQLITE_OPEN_NOMUTEX: c_int = 0x0000_8000;

    const SQLITE_TRANSIENT: isize = -1;

    struct Lib {
        open_v2: unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int,
        close: unsafe extern "C" fn(*mut c_void) -> c_int,
        busy_timeout: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
        exec: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_void, *mut c_void, *mut *mut c_char) -> c_int,
        free: unsafe extern "C" fn(*mut c_void),
        errmsg: unsafe extern "C" fn(*mut c_void) -> *const c_char,
        prepare_v2: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void, *mut *const c_char) -> c_int,
        finalize: unsafe extern "C" fn(*mut c_void) -> c_int,
        step: unsafe extern "C" fn(*mut c_void) -> c_int,
        bind_int64: unsafe extern "C" fn(*mut c_void, c_int, i64) -> c_int,
        bind_text: unsafe extern "C" fn(*mut c_void, c_int, *const c_char, c_int, isize) -> c_int,
        bind_blob: unsafe extern "C" fn(*mut c_void, c_int, *const c_void, c_int, isize) -> c_int,
        column_type: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
        column_int64: unsafe extern "C" fn(*mut c_void, c_int) -> i64,
        column_text: unsafe extern "C" fn(*mut c_void, c_int) -> *const u8,
        column_blob: unsafe extern "C" fn(*mut c_void, c_int) -> *const u8,
        column_bytes: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
    }

    unsafe fn sym<T: Copy>(h: *mut c_void, name: &CStr) -> Option<T> {
        assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
        // SAFETY: h 来自 dlopen，name 以 \0 结尾
        let p = unsafe { libc::dlsym(h, name.as_ptr()) };
        (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
    }

    fn lib() -> Option<&'static Lib> {
        static LIB: OnceLock<Option<Lib>> = OnceLock::new();
        LIB.get_or_init(|| {
            let candidates: &[&CStr] =
                if cfg!(target_os = "macos") { &[c"/usr/lib/libsqlite3.dylib"] } else { &[c"libsqlite3.so.0", c"libsqlite3.so"] };
            let mut h: *mut c_void = std::ptr::null_mut();
            for cand in candidates {
                // SAFETY: cand 以 \0 结尾；加载后常驻不 dlclose
                h = unsafe { libc::dlopen(cand.as_ptr(), libc::RTLD_LAZY) };
                if !h.is_null() {
                    break;
                }
            }
            if h.is_null() {
                return None;
            }
            // SAFETY: 函数签名与 sqlite3.h C ABI 完全一致
            unsafe {
                Some(Lib {
                    open_v2: sym(h, c"sqlite3_open_v2")?,
                    close: sym(h, c"sqlite3_close")?,
                    busy_timeout: sym(h, c"sqlite3_busy_timeout")?,
                    exec: sym(h, c"sqlite3_exec")?,
                    free: sym(h, c"sqlite3_free")?,
                    errmsg: sym(h, c"sqlite3_errmsg")?,
                    prepare_v2: sym(h, c"sqlite3_prepare_v2")?,
                    finalize: sym(h, c"sqlite3_finalize")?,
                    step: sym(h, c"sqlite3_step")?,
                    bind_int64: sym(h, c"sqlite3_bind_int64")?,
                    bind_text: sym(h, c"sqlite3_bind_text")?,
                    bind_blob: sym(h, c"sqlite3_bind_blob")?,
                    column_type: sym(h, c"sqlite3_column_type")?,
                    column_int64: sym(h, c"sqlite3_column_int64")?,
                    column_text: sym(h, c"sqlite3_column_text")?,
                    column_blob: sym(h, c"sqlite3_column_blob")?,
                    column_bytes: sym(h, c"sqlite3_column_bytes")?,
                })
            }
        })
        .as_ref()
    }

    pub struct Db {
        raw: *mut c_void,
        api: &'static Lib,
    }

    impl Db {
        pub fn open(file_path: &str, write: bool) -> R<Self> {
            let Some(api) = lib() else {
                return die("系统未提供 libsqlite3 动态库，无法离线读写 Cookie 数据库");
            };
            let c_path = CString::new(file_path).map_err(|_| crate::py::Fail::Value("路径含非法空字节".into()))?;
            let flags = if write {
                SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_NOMUTEX
            } else {
                SQLITE_OPEN_READONLY | SQLITE_OPEN_NOMUTEX
            };
            let mut db: *mut c_void = std::ptr::null_mut();
            // SAFETY: c_path 以 \0 结尾，db 接收连接指针
            let rc = unsafe { (api.open_v2)(c_path.as_ptr(), &mut db, flags, std::ptr::null()) };
            if rc != SQLITE_OK || db.is_null() {
                if !db.is_null() {
                    // SAFETY: 关闭失败返回的部分句柄
                    unsafe { (api.close)(db) };
                }
                return die(format!("无法打开浏览器 Cookie 数据库：{file_path}"));
            }
            // SAFETY: db 有效
            unsafe { (api.busy_timeout)(db, 5000) };
            Ok(Self { raw: db, api })
        }

        fn last_err(&self) -> String {
            // SAFETY: self.raw 有效
            unsafe {
                let p = (self.api.errmsg)(self.raw);
                if p.is_null() {
                    "sqlite error".to_string()
                } else {
                    CStr::from_ptr(p).to_string_lossy().into_owned()
                }
            }
        }

        pub fn exec(&self, sql: &str) -> R<()> {
            let c_sql = CString::new(sql).map_err(|_| crate::py::Fail::Value("SQL 含空字节".into()))?;
            let mut errmsg: *mut c_char = std::ptr::null_mut();
            // SAFETY: self.raw 和 c_sql 均有效
            let rc = unsafe { (self.api.exec)(self.raw, c_sql.as_ptr(), std::ptr::null(), std::ptr::null_mut(), &mut errmsg) };
            if rc != SQLITE_OK {
                let msg = if errmsg.is_null() {
                    self.last_err()
                } else {
                    // SAFETY: errmsg 由 sqlite3_exec 分配，读取后用 sqlite3_free 释放
                    unsafe {
                        let s = CStr::from_ptr(errmsg).to_string_lossy().into_owned();
                        (self.api.free)(errmsg.cast());
                        s
                    }
                };
                return die(format!("操作浏览器 Cookie 数据库失败：{msg}"));
            }
            Ok(())
        }

        pub fn prepare<'a>(&'a self, sql: &str) -> R<Stmt<'a>> {
            let mut stmt: *mut c_void = std::ptr::null_mut();
            // SAFETY: sql.as_ptr() 在调用期间有效，显式传字节长度
            let rc = unsafe {
                (self.api.prepare_v2)(self.raw, sql.as_ptr().cast(), sql.len() as c_int, &mut stmt, std::ptr::null_mut())
            };
            if rc != SQLITE_OK || stmt.is_null() {
                return die(format!("准备 Cookie 查询失败：{}", self.last_err()));
            }
            Ok(Stmt { raw: stmt, db: self })
        }
    }

    impl Drop for Db {
        fn drop(&mut self) {
            if !self.raw.is_null() {
                // SAFETY: 只在 Drop 时关闭一次（所有 Stmt 生命周期均短于 Db）
                unsafe { (self.api.close)(self.raw) };
            }
        }
    }

    pub struct Stmt<'a> {
        raw: *mut c_void,
        db: &'a Db,
    }

    impl Stmt<'_> {
        pub fn bind_i64(&self, idx: c_int, val: i64) -> R<()> {
            // SAFETY: self.raw 有效
            let rc = unsafe { (self.db.api.bind_int64)(self.raw, idx, val) };
            if rc != SQLITE_OK {
                return die(format!("绑定整数参数失败：{}", self.db.last_err()));
            }
            Ok(())
        }

        pub fn bind_str(&self, idx: c_int, val: &str) -> R<()> {
            let ptr = if val.is_empty() { c"".as_ptr() } else { val.as_ptr().cast() };
            // SAFETY: SQLITE_TRANSIENT 让 SQLite 立即拷贝字节串
            let rc = unsafe { (self.db.api.bind_text)(self.raw, idx, ptr, val.len() as c_int, SQLITE_TRANSIENT) };
            if rc != SQLITE_OK {
                return die(format!("绑定文本参数失败：{}", self.db.last_err()));
            }
            Ok(())
        }

        pub fn bind_bytes(&self, idx: c_int, val: &[u8]) -> R<()> {
            let ptr: *const c_void = if val.is_empty() { c"".as_ptr().cast() } else { val.as_ptr().cast() };
            // SAFETY: SQLITE_TRANSIENT 让 SQLite 立即拷贝字节数组
            let rc = unsafe { (self.db.api.bind_blob)(self.raw, idx, ptr, val.len() as c_int, SQLITE_TRANSIENT) };
            if rc != SQLITE_OK {
                return die(format!("绑定二进制参数失败：{}", self.db.last_err()));
            }
            Ok(())
        }

        pub fn step(&self) -> R<bool> {
            // SAFETY: self.raw 有效
            let rc = unsafe { (self.db.api.step)(self.raw) };
            match rc {
                SQLITE_ROW => Ok(true),
                SQLITE_DONE => Ok(false),
                _ => die(format!("执行 Cookie 语句失败：{}", self.db.last_err())),
            }
        }

        pub fn col_is_null(&self, col: c_int) -> bool {
            // SAFETY: self.raw 处在 SQLITE_ROW 状态
            unsafe { (self.db.api.column_type)(self.raw, col) == SQLITE_NULL }
        }

        pub fn col_i64(&self, col: c_int) -> i64 {
            // SAFETY: self.raw 处在 SQLITE_ROW 状态
            unsafe { (self.db.api.column_int64)(self.raw, col) }
        }

        pub fn col_str(&self, col: c_int) -> String {
            // SAFETY: 先调 column_text 再调 column_bytes（符合 SQLite 类型转换顺序规范）
            unsafe {
                let p = (self.db.api.column_text)(self.raw, col);
                let n = (self.db.api.column_bytes)(self.raw, col);
                if p.is_null() || n <= 0 {
                    String::new()
                } else {
                    String::from_utf8_lossy(std::slice::from_raw_parts(p, n as usize)).into_owned()
                }
            }
        }

        pub fn col_blob(&self, col: c_int) -> Vec<u8> {
            // SAFETY: 先调 column_blob 再调 column_bytes
            unsafe {
                let p = (self.db.api.column_blob)(self.raw, col);
                let n = (self.db.api.column_bytes)(self.raw, col);
                if p.is_null() || n <= 0 {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(p, n as usize).to_vec()
                }
            }
        }
    }

    impl Drop for Stmt<'_> {
        fn drop(&mut self) {
            if !self.raw.is_null() {
                // SAFETY: 只 finalize 一次
                unsafe { (self.db.api.finalize)(self.raw) };
            }
        }
    }
}

const CHROMIUM_COOKIES_DDL_V24: &str = "
CREATE TABLE IF NOT EXISTS meta(key LONGVARCHAR NOT NULL UNIQUE PRIMARY KEY, value LONGVARCHAR);
INSERT OR IGNORE INTO meta VALUES('mmap_status', '-1');
INSERT OR IGNORE INTO meta VALUES('version', '24');
INSERT OR IGNORE INTO meta VALUES('last_compatible_version', '24');
CREATE TABLE IF NOT EXISTS cookies(
    creation_utc INTEGER NOT NULL,
    host_key TEXT NOT NULL,
    top_frame_site_key TEXT NOT NULL DEFAULT '',
    name TEXT NOT NULL,
    value TEXT NOT NULL,
    encrypted_value BLOB NOT NULL,
    path TEXT NOT NULL,
    expires_utc INTEGER NOT NULL,
    is_secure INTEGER NOT NULL,
    is_httponly INTEGER NOT NULL,
    last_access_utc INTEGER NOT NULL,
    has_expires INTEGER NOT NULL,
    is_persistent INTEGER NOT NULL,
    priority INTEGER NOT NULL DEFAULT 1,
    samesite INTEGER NOT NULL DEFAULT -1,
    source_scheme INTEGER NOT NULL DEFAULT 2,
    source_port INTEGER NOT NULL DEFAULT 443,
    last_update_utc INTEGER NOT NULL DEFAULT 0,
    source_type INTEGER NOT NULL DEFAULT 0,
    has_cross_site_ancestor INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX IF NOT EXISTS cookies_unique_index
    ON cookies(host_key, top_frame_site_key, has_cross_site_ancestor, name, path, source_scheme, source_port);
";

/// 判断文件是不是真 SQLite3 数据库（前 16 字节为 `"SQLite format 3\0"`）
pub fn is_sqlite_file(file_path: &str) -> bool {
    let Ok(mut f) = std::fs::File::open(file_path) else { return false };
    let mut magic = [0u8; 16];
    use std::io::Read;
    f.read_exact(&mut magic).is_ok() && &magic == b"SQLite format 3\0"
}

pub fn resolve_cookies_db_path(profile_dir: &str, for_write: bool) -> R<Option<String>> {
    let def_dir = path::join(profile_dir, "Default");
    for cand in [path::join_all(&[&def_dir, "Network", "Cookies"]), path::join(&def_dir, "Cookies")] {
        if path::isfile(&cand) && !path::islink(&cand) {
            return Ok(Some(cand));
        }
    }
    if for_write {
        makedirs_mode(&def_dir, 0o700)?;
        return Ok(Some(path::join(&def_dir, "Cookies")));
    }
    Ok(None)
}

fn read_meta_version(db: &sqlite::Db) -> i64 {
    let Ok(stmt) = db.prepare("SELECT value FROM meta WHERE key='version'") else { return 24 };
    if stmt.step().ok() == Some(true) {
        stmt.col_str(0).trim().parse::<i64>().unwrap_or(24)
    } else {
        24
    }
}

fn table_columns(db: &sqlite::Db) -> Vec<String> {
    let Ok(stmt) = db.prepare("PRAGMA table_info(cookies)") else { return Vec::new() };
    let mut cols = Vec::new();
    while stmt.step().ok() == Some(true) {
        cols.push(stmt.col_str(1));
    }
    cols
}

fn int_to_samesite(v: i64) -> Option<&'static str> {
    match v {
        0 => Some("None"),
        1 => Some("Lax"),
        2 => Some("Strict"),
        _ => None,
    }
}

fn parse_samesite(v: Option<&str>) -> Result<i64, ()> {
    match v.map(str::trim) {
        None | Some("") => Ok(-1),
        Some(s) if s.eq_ignore_ascii_case("none") || s.eq_ignore_ascii_case("no_restriction") => Ok(0),
        Some(s) if s.eq_ignore_ascii_case("lax") => Ok(1),
        Some(s) if s.eq_ignore_ascii_case("strict") => Ok(2),
        Some(s) if s.eq_ignore_ascii_case("unspecified") || s.eq_ignore_ascii_case("default") => Ok(-1),
        Some(_) => Err(()),
    }
}

fn int_to_priority(v: i64) -> &'static str {
    match v {
        0 => "Low",
        2 => "High",
        _ => "Medium",
    }
}

fn priority_to_int(v: Option<&str>) -> i64 {
    match v.map(str::trim) {
        Some(s) if s.eq_ignore_ascii_case("low") => 0,
        Some(s) if s.eq_ignore_ascii_case("high") => 2,
        _ => 1,
    }
}

fn int_to_source_scheme(v: i64, is_secure: bool) -> &'static str {
    match v {
        1 => "NonSecure",
        2 => "Secure",
        0 => {
            if is_secure {
                "Secure"
            } else {
                "NonSecure"
            }
        }
        _ => {
            if is_secure {
                "Secure"
            } else {
                "NonSecure"
            }
        }
    }
}

fn source_scheme_to_int(v: Option<&str>, is_secure: bool) -> i64 {
    match v.map(str::trim) {
        Some(s) if s.eq_ignore_ascii_case("secure") => 2,
        Some(s) if s.eq_ignore_ascii_case("nonsecure") => 1,
        Some(s) if s.eq_ignore_ascii_case("unset") => 0,
        _ => {
            if is_secure {
                2
            } else {
                1
            }
        }
    }
}

/// 没有到期日的 Cookie 浏览器重开一次就丢掉：导入的给它这么多秒
pub const SESSION_KEEP: f64 = 30.0 * 86400.0;

/// 离线读取并解密 `<profile_dir>/Default/Cookies`：返回 `(解密出的未过期 Cookie 列表, 外部钥匙串加密无法解开的行数)`。解不开的里面
/// 没有到期日的不算：浏览器重开一次本来就丢掉它们
pub fn extract_cookies_with_pw(profile_dir: &str, os_crypt_pw: Option<&str>) -> R<(Vec<Dict>, usize)> {
    let Some(db_path) = resolve_cookies_db_path(profile_dir, false)? else {
        return Ok((Vec::new(), 0));
    };
    if !is_sqlite_file(&db_path) {
        return Ok((Vec::new(), 0));
    }
    // 浏览器上次没写完就断了的（旁边留着没用掉的日志）：SQLite 要先照它收拾好才读得了，只读的打不开
    let unfinished = ["-journal", "-wal"].iter().any(|s| std::fs::metadata(format!("{db_path}{s}")).is_ok_and(|m| m.len() > 0));
    let db = sqlite::Db::open(&db_path, unfinished)?;
    let cols = table_columns(&db);
    let has_col = |c: &str| cols.iter().any(|x| x == c);
    if !["host_key", "name", "value", "encrypted_value", "path"].iter().all(|c| has_col(c)) {
        return Ok((Vec::new(), 0));
    }

    let sel_top = if has_col("top_frame_site_key") { "top_frame_site_key" } else { "''" };
    let sel_anc = if has_col("has_cross_site_ancestor") { "has_cross_site_ancestor" } else { "0" };
    let sel_pri = if has_col("priority") { "priority" } else { "1" };
    let sel_ss = if has_col("samesite") { "samesite" } else { "-1" };
    let sel_sch = if has_col("source_scheme") { "source_scheme" } else { "0" };
    let sel_prt = if has_col("source_port") { "source_port" } else { "-1" };

    let sql = format!(
        "SELECT host_key, name, value, encrypted_value, path, expires_utc, is_secure, is_httponly, has_expires, \
         {sel_ss}, {sel_pri}, {sel_sch}, {sel_prt}, {sel_top}, {sel_anc} FROM cookies ORDER BY rowid"
    );
    let stmt = db.prepare(&sql)?;
    let now_ts = time();
    let mut out = Vec::new();
    let mut opaque_count = 0usize;

    while stmt.step()? {
        let host_key = stmt.col_str(0);
        let name = stmt.col_str(1);
        if host_key.is_empty() || name.is_empty() {
            continue;
        }
        let has_expires = stmt.col_i64(8) != 0;
        let expires_utc = stmt.col_i64(5);
        let mut unix_exp_opt = None;
        if has_expires && expires_utc > 0 {
            if let Some(u) = webkit_us_to_unix(expires_utc) {
                if u <= now_ts {
                    continue; // 已经过期的 Cookie 不导出
                }
                unix_exp_opt = Some((u * 1000.0).round() / 1000.0);
            }
        }

        let mut val = stmt.col_str(2);
        let enc = stmt.col_blob(3);
        if val.is_empty() && !enc.is_empty() {
            match decrypt_cookie_value(&enc, &host_key, os_crypt_pw, true) {
                Some(pt) => val = pt,
                None => {
                    opaque_count += usize::from(unix_exp_opt.is_some());
                    continue;
                }
            }
        }

        let is_secure = stmt.col_i64(6) != 0;
        let is_httponly = stmt.col_i64(7) != 0;
        let path_val = {
            let p = stmt.col_str(4);
            if p.is_empty() {
                "/".to_string()
            } else {
                p
            }
        };
        let samesite_i = if stmt.col_is_null(9) { -1 } else { stmt.col_i64(9) };
        let priority_i = stmt.col_i64(10);
        let scheme_i = stmt.col_i64(11);
        let port_i = stmt.col_i64(12);
        let top_site = stmt.col_str(13);
        let cross_anc = stmt.col_i64(14) != 0;

        let item = dict! {
            "name" => name.as_str(),
            "value" => val.as_str(),
            "domain" => host_key.as_str(),
            "path" => path_val.as_str(),
            "secure" => is_secure,
            "httpOnly" => is_httponly,
            "priority" => int_to_priority(priority_i),
            "sourceScheme" => int_to_source_scheme(scheme_i, is_secure),
            "sourcePort" => if port_i > 0 { port_i } else if is_secure { 443 } else { 80 },
        };
        if let Some(exp) = unix_exp_opt {
            item.set("expires", exp);
        }
        if let Some(ss) = int_to_samesite(samesite_i) {
            item.set("sameSite", ss);
        }
        if !top_site.trim().is_empty() {
            item.set(
                "partitionKey",
                dict! {
                    "topLevelSite" => top_site.trim(),
                    "hasCrossSiteAncestor" => cross_anc,
                },
            );
        }
        out.push(item);
    }
    Ok((newest(out), opaque_count))
}

/// 在哪个分区：（上层的网站，`hasCrossSiteAncestor`）；没有分区的网站是空的，写得不对的是 None。以前的 Chrome 给的 `partitionKey` 只是那个网站，不是字典
fn partition(c: &Dict) -> Option<(String, bool)> {
    let Some(p) = c.get("partitionKey").filter(|v| !v.is_none()) else { return Some((String::new(), false)) };
    let (site, cross) = match p.as_dict() {
        Some(d) => (d.str("topLevelSite")?.to_string(), d.truthy("hasCrossSiteAncestor")),
        None => (p.as_str()?.to_string(), false),
    };
    let site = site.trim().trim_end_matches('/').to_string();
    (!site.is_empty()).then_some((site, cross))
}

/// 放在哪：域名、名字、路径、分区。浏览器里同一处只有一条
pub fn spot(c: &Dict) -> (String, String, String, String, bool) {
    let s = |k: &str| c.str(k).map(|v| v.trim().to_string()).unwrap_or_default();
    let at = s("path");
    let (top, cross) = partition(c).unwrap_or_default();
    (s("domain"), s("name"), if at.is_empty() { "/".into() } else { at }, top, cross)
}

/// 同一处的只留最后一份。4.1.16 及以前离线写过的库（[`NO_PARTITION`]）、照它存的备份里，网站换过的 Cookie 有旧的、新的两份，后写的在后面
pub fn newest(mut all: Vec<Dict>) -> Vec<Dict> {
    let mut seen = HashSet::new();
    all.reverse();
    all.retain(|c| seen.insert(spot(c)));
    all.reverse();
    all
}

/// 库里有没有还没过期的、合 `want`（网站、名字）的 Cookie：只看名字，不解密、不碰钥匙串
pub fn any_alive(profile_dir: &str, want: impl Fn(&str, &str) -> bool) -> R<bool> {
    let Some(db_path) = resolve_cookies_db_path(profile_dir, false)?.filter(|p| is_sqlite_file(p)) else { return Ok(false) };
    let unfinished = ["-journal", "-wal"].iter().any(|s| std::fs::metadata(format!("{db_path}{s}")).is_ok_and(|m| m.len() > 0));
    let db = sqlite::Db::open(&db_path, unfinished)?;
    if !["host_key", "name", "expires_utc", "has_expires"].iter().all(|c| table_columns(&db).iter().any(|x| x == c)) {
        return Ok(false);
    }
    let stmt = db.prepare("SELECT host_key, name, expires_utc, has_expires FROM cookies")?;
    let now = time();
    while stmt.step()? {
        let due = (stmt.col_i64(3) != 0).then(|| webkit_us_to_unix(stmt.col_i64(2))).flatten();
        if due.is_none_or(|t| t > now) && want(&stmt.col_str(0), &stmt.col_str(1)) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn extract_cookies(profile_dir: &str) -> R<(Vec<Dict>, usize)> {
    let pw = try_get_master_key()?.map(|mk| derive_os_crypt_password(&mk));
    extract_cookies_with_pw(profile_dir, pw.as_deref())
}

/// 原地把没加密的、用旧的 `"peanuts"` 加密的 Cookie 换成当前钥匙串主密钥派生的 `v11` 密文；别的钥匙加密的（opaque）不动。以前离线写错了
/// [`NO_PARTITION`] 的一起改对：浏览器后来又写过同一条的，留后写的那一行
pub fn rekey_cookies_db_with_pw(profile_dir: &str, os_crypt_pw: &str) -> R<RekeyStats> {
    let mut stats = RekeyStats::default();
    let Some(db_path) = resolve_cookies_db_path(profile_dir, false)? else {
        return Ok(stats);
    };
    if !is_sqlite_file(&db_path) {
        return Ok(stats);
    }
    let db = sqlite::Db::open(&db_path, true)?;
    let cols = table_columns(&db);
    if !["host_key", "value", "encrypted_value"].iter().all(|c| cols.iter().any(|x| x == *c)) {
        return Ok(stats);
    }
    let use_host_hash = read_meta_version(&db) >= 24;
    let mut updates: Vec<(i64, Vec<u8>)> = Vec::new();
    // 没有分区、读得出来的：放在哪 → 那几行（行号，是不是写错了的），照写的先后
    let mut loose: HashMap<(String, String, String), Vec<(i64, bool)>> = HashMap::new();
    {
        let split = ["name", "path", "top_frame_site_key", "has_cross_site_ancestor"].iter().all(|c| cols.iter().any(|x| x == *c));
        let more = if split { "name, path, top_frame_site_key, has_cross_site_ancestor" } else { "'', '', '-', 1" };
        let stmt = db.prepare(&format!("SELECT rowid, host_key, value, encrypted_value, {more} FROM cookies ORDER BY rowid"))?;
        while stmt.step()? {
            let (rid, host_key, plain, enc) = (stmt.col_i64(0), stmt.col_str(1), stmt.col_str(2), stmt.col_blob(3));
            if host_key.is_empty() {
                continue;
            }
            if enc.is_empty() && plain.is_empty() {
                // 空的值没加密过：没有要换的
            } else if enc.starts_with(b"v11") && decrypt_cookie_value(&enc, &host_key, Some(os_crypt_pw), false).is_some() {
                stats.kept += 1;
            } else {
                let pt = if enc.is_empty() { Some(plain) } else { decrypt_cookie_value(&enc, &host_key, Some(os_crypt_pw), true) };
                let Some(pt) = pt else {
                    stats.opaque += 1;
                    continue;
                };
                updates.push((rid, encrypt_cookie_value(&pt, &host_key, use_host_hash, os_crypt_pw, b"v11")));
                stats.rekeyed += 1;
            }
            if stmt.col_str(6).is_empty() {
                let at = (host_key, stmt.col_str(4), stmt.col_str(5));
                loose.entry(at).or_default().push((rid, stmt.col_i64(7) != NO_PARTITION));
            }
        }
    }
    let (mut wrong, mut old) = (Vec::new(), Vec::new());
    for rows in loose.values().filter(|r| r.iter().any(|(_, bad)| *bad)) {
        let (last, before) = rows.split_last().expect("有写错了的那一行");
        old.extend(before.iter().map(|r| r.0));
        wrong.extend(last.1.then_some(last.0));
    }
    stats.mended = wrong.len() + old.len();
    if updates.is_empty() && stats.mended == 0 {
        return Ok(stats);
    }
    db.exec("BEGIN IMMEDIATE TRANSACTION")?;
    let done = (|| -> R<()> {
        for (rid, blob) in &updates {
            let upd = db.prepare("UPDATE cookies SET value = '', encrypted_value = ?1 WHERE rowid = ?2")?;
            upd.bind_bytes(1, blob)?;
            upd.bind_i64(2, *rid)?;
            upd.step()?;
        }
        for rid in &old {
            let del = db.prepare("DELETE FROM cookies WHERE rowid = ?1")?;
            del.bind_i64(1, *rid)?;
            del.step()?;
        }
        for rid in &wrong {
            // 撞上一行读不懂的：先这样，读不懂的那一行另外处理（`switch.rs`），下次再改
            let fix = db.prepare("UPDATE OR IGNORE cookies SET has_cross_site_ancestor = ?1 WHERE rowid = ?2")?;
            fix.bind_i64(1, NO_PARTITION)?;
            fix.bind_i64(2, *rid)?;
            fix.step()?;
        }
        Ok(())
    })();
    if let Err(e) = done {
        let _ = db.exec("ROLLBACK");
        return Err(e);
    }
    db.exec("COMMIT")?;
    Ok(stats)
}

struct ValidatedCookie {
    host_key: String,
    top_frame_site_key: String,
    has_cross_site_ancestor: i64,
    name: String,
    value: String,
    path: String,
    expires_unix: Option<f64>,
    is_secure: bool,
    is_httponly: bool,
    priority: i64,
    samesite: i64,
    source_scheme: i64,
    source_port: i64,
}

/// 严格照 Chromium `CanonicalCookie::CreateSanitizedCookie` 规则核验一条导入的 Cookie：不合规的计入 `refused`
fn validate_cookie_for_inject(c: &Dict) -> Option<ValidatedCookie> {
    let name = c.str("name")?.trim().to_string();
    if name.is_empty() || name.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return None;
    }
    let value = c.get("value").map_or_else(String::new, |v| v.py_str());
    if value.bytes().any(|b| b < 0x20 && b != b'\t') {
        return None;
    }

    let mut is_secure = c.truthy("secure");
    let mut host_key = c.str("domain").map(|s| s.trim().to_string()).unwrap_or_default();
    if host_key.is_empty() {
        if let Some(u) = c.str("url") {
            if let Ok(parsed) = urlsplit(&u) {
                host_key = parsed.hostname().unwrap_or_default();
                if parsed.scheme == "https" {
                    is_secure = true;
                }
            }
        }
    }
    if host_key.is_empty() || host_key.contains(['/', ' ', '\t', '\n', '\r']) {
        return None;
    }

    let path_val = c.str("path").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "/".into());
    let samesite = parse_samesite(c.str("sameSite").as_deref()).ok()?;
    // Chromium 铁律：SameSite=None 必须同时是 Secure，否则拒绝收下
    if samesite == 0 && !is_secure {
        return None;
    }
    // __Host- / __Secure- 前缀约束
    if name.starts_with("__Host-") && (!is_secure || path_val != "/" || host_key.starts_with('.')) {
        return None;
    }
    if name.starts_with("__Secure-") && !is_secure {
        return None;
    }

    let (top_frame_site_key, cross) = partition(c)?;
    let has_cross_site_ancestor = if top_frame_site_key.is_empty() { NO_PARTITION } else { i64::from(cross) };

    let is_httponly = c.truthy("httpOnly") || c.truthy("httponly");
    let session = c.truthy("session");
    let expires_unix = if session { None } else { c.get("expires").and_then(|e| e.as_num()).filter(|e| *e > 0.0) };
    let priority = priority_to_int(c.str("priority").as_deref());
    let source_scheme = source_scheme_to_int(c.str("sourceScheme").as_deref(), is_secure);
    let source_port = c.get("sourcePort").and_then(|p| p.as_int()).filter(|p| *p > 0).unwrap_or(if is_secure { 443 } else { 80 });

    Some(ValidatedCookie {
        host_key,
        top_frame_site_key,
        has_cross_site_ancestor,
        name,
        value,
        path: path_val,
        expires_unix,
        is_secure,
        is_httponly,
        priority,
        samesite,
        source_scheme,
        source_port,
    })
}

/// 离线把 Cookie 列表用当前钥匙串主密钥（`v11` + 32 字节 `SHA256(host_key)`）写进 `<profile_dir>/Default/Cookies`：
/// 返回 `(写进去几条, 被拒绝的不合规条数)`；同一处的有几份，只写最后一份、算一条
pub fn inject_cookies_with_pw(profile_dir: &str, cookies: &[Dict], os_crypt_pw: &str) -> R<(usize, usize)> {
    let mut valid = Vec::with_capacity(cookies.len());
    let mut refused = 0usize;
    for c in cookies {
        match validate_cookie_for_inject(c) {
            Some(vc) => valid.push(vc),
            None => refused += 1,
        }
    }
    if valid.is_empty() {
        return Ok((0, refused));
    }

    let db_path = resolve_cookies_db_path(profile_dir, true)?.expect("for_write=true 必返回路径");
    let db = sqlite::Db::open(&db_path, true)?;
    db.exec(CHROMIUM_COOKIES_DDL_V24)?;
    let _ = fs::chmod(&db_path, 0o600);

    let use_host_hash = read_meta_version(&db) >= 24;
    let now_ts = time();
    let now_us = unix_to_webkit_us(now_ts);
    let mut written = HashSet::new();

    db.exec("BEGIN IMMEDIATE TRANSACTION")?;
    let tx_res = (|| -> R<()> {
        for (idx, vc) in valid.iter().enumerate() {
            // 冷启动时 SQLitePersistentCookieStore 会清理 is_persistent=0 的行：会话 Cookie 也给一个到期日
            let expires_utc = unix_to_webkit_us(vc.expires_unix.unwrap_or(now_ts + SESSION_KEEP));
            let enc_blob = encrypt_cookie_value(&vc.value, &vc.host_key, use_host_hash, os_crypt_pw, b"v11");
            let creation_utc = now_us + (idx as i64);

            {
                let del = db.prepare(
                    "DELETE FROM cookies WHERE host_key = ?1 AND top_frame_site_key = ?2 \
                     AND (top_frame_site_key = '' OR has_cross_site_ancestor = ?3) AND name = ?4 AND path = ?5",
                )?;
                del.bind_str(1, &vc.host_key)?;
                del.bind_str(2, &vc.top_frame_site_key)?;
                del.bind_i64(3, vc.has_cross_site_ancestor)?;
                del.bind_str(4, &vc.name)?;
                del.bind_str(5, &vc.path)?;
                del.step()?;
            }

            let ins = db.prepare(
                "INSERT INTO cookies (
                    creation_utc, host_key, top_frame_site_key, name, value, encrypted_value, path,
                    expires_utc, is_secure, is_httponly, last_access_utc, has_expires, is_persistent,
                    priority, samesite, source_scheme, source_port, last_update_utc, source_type, has_cross_site_ancestor
                ) VALUES (?1, ?2, ?3, ?4, '', ?5, ?6, ?7, ?8, ?9, ?10, 1, 1, ?11, ?12, ?13, ?14, ?15, 0, ?16)",
            )?;
            ins.bind_i64(1, creation_utc)?;
            ins.bind_str(2, &vc.host_key)?;
            ins.bind_str(3, &vc.top_frame_site_key)?;
            ins.bind_str(4, &vc.name)?;
            ins.bind_bytes(5, &enc_blob)?;
            ins.bind_str(6, &vc.path)?;
            ins.bind_i64(7, expires_utc)?;
            ins.bind_i64(8, i64::from(vc.is_secure))?;
            ins.bind_i64(9, i64::from(vc.is_httponly))?;
            ins.bind_i64(10, now_us)?;
            ins.bind_i64(11, vc.priority)?;
            ins.bind_i64(12, vc.samesite)?;
            ins.bind_i64(13, vc.source_scheme)?;
            ins.bind_i64(14, vc.source_port)?;
            ins.bind_i64(15, now_us)?;
            ins.bind_i64(16, vc.has_cross_site_ancestor)?;
            ins.step()?;
            written.insert((&vc.host_key, &vc.top_frame_site_key, vc.has_cross_site_ancestor, &vc.name, &vc.path));
        }
        Ok(())
    })();
    match tx_res {
        Ok(()) => db.exec("COMMIT")?,
        Err(e) => {
            let _ = db.exec("ROLLBACK");
            return Err(e);
        }
    }
    let _ = fs::chmod(&db_path, 0o600);
    Ok((written.len(), refused))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::py::hash::{from_hex, to_hex};
    #[cfg(target_os = "macos")]
    use crate::py::shutil::TemporaryDirectory;

    #[test]
    fn aes128_matches_nist_fips197_vectors_and_cbc_pkcs7() {
        // NIST FIPS-197 Appendix B
        let k1: [u8; 16] = from_hex("2b7e151628aed2a6abf7158809cf4f3c").unwrap().try_into().unwrap();
        let p1: [u8; 16] = from_hex("3243f6a8885a308d313198a2e0370734").unwrap().try_into().unwrap();
        let c1 = aes128::encrypt_block(&k1, &p1);
        assert_eq!(to_hex(&c1), "3925841d02dc09fbdc118597196a0b32");
        assert_eq!(aes128::decrypt_block(&k1, &c1), p1);

        // NIST FIPS-197 Appendix C.1
        let k2: [u8; 16] = from_hex("000102030405060708090a0b0c0d0e0f").unwrap().try_into().unwrap();
        let p2: [u8; 16] = from_hex("00112233445566778899aabbccddeeff").unwrap().try_into().unwrap();
        let c2 = aes128::encrypt_block(&k2, &p2);
        assert_eq!(to_hex(&c2), "69c4e0d86a7b0430d8cdb78070b4c55a");
        assert_eq!(aes128::decrypt_block(&k2, &c2), p2);

        // CBC + PKCS#7 各种长度（0、1、15、16、31、32、73 字节）往返与篡改拒绝
        for len in [0usize, 1, 15, 16, 31, 32, 73] {
            let msg: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let ct = aes128::cbc_encrypt(&k1, &CHROME_AES_IV, &msg);
            assert_eq!(ct.len(), (len / 16 + 1) * 16);
            assert_eq!(aes128::cbc_decrypt(&k1, &CHROME_AES_IV, &ct).as_deref(), Some(msg.as_slice()));
            assert_eq!(aes128::cbc_decrypt(&k2, &CHROME_AES_IV, &ct), None);
        }
    }

    #[test]
    fn v10_and_v11_cookie_crypto_with_host_hash_and_peanuts_fallback() {
        let pw_a = derive_os_crypt_password("master-key-mac-a");
        let pw_b = derive_os_crypt_password("master-key-mac-b");
        assert_ne!(pw_a, pw_b);

        let blob = encrypt_cookie_value("sk-ant-sid01-secret", ".claude.ai", true, &pw_a, b"v11");
        assert!(blob.starts_with(b"v11"));
        assert_eq!(decrypt_cookie_value(&blob, ".claude.ai", Some(&pw_a), false).as_deref(), Some("sk-ant-sid01-secret"));
        // 换了域名（host_key 32 字节 SHA-256 不匹配）或换了另一台 Mac 的主密钥都解不开
        assert_eq!(decrypt_cookie_value(&blob, ".evil.example", Some(&pw_a), false), None);
        assert_eq!(decrypt_cookie_value(&blob, ".claude.ai", Some(&pw_b), true), None);

        // 旧的 "peanuts"（v10 saltysalt / v11 pepper）在 allow_legacy_peanuts=true 时可无损读取
        let legacy_blob = encrypt_cookie_value("legacy-val", ".openai.com", true, "peanuts", b"v10");
        assert_eq!(decrypt_cookie_value(&legacy_blob, ".openai.com", Some(&pw_a), false), None);
        assert_eq!(decrypt_cookie_value(&legacy_blob, ".openai.com", Some(&pw_a), true).as_deref(), Some("legacy-val"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn sqlite_offline_inject_extract_chips_and_rekey() {
        let tmp = TemporaryDirectory::new("cca-cookies-test-", &crate::py::fs::gettempdir()).unwrap();
        let prof = path::join(&tmp.name, "chrome");
        let pw_a = derive_os_crypt_password("mac-a-secret-key");
        let pw_b = derive_os_crypt_password("mac-b-secret-key");

        let future = time() + 86400.0;
        let cookies = vec![
            dict! {
                "name" => "sessionKey",
                "value" => "sk-secret-1",
                "domain" => ".claude.ai",
                "path" => "/",
                "expires" => future,
                "secure" => true,
                "httpOnly" => true,
                "sameSite" => "Lax",
            },
            dict! {
                "name" => "__Host-chips",
                "value" => "part-val-2",
                "domain" => "embed.example.com",
                "path" => "/",
                "secure" => true,
                "httpOnly" => true,
                "partitionKey" => dict! { "topLevelSite" => "https://top.example.com", "hasCrossSiteAncestor" => false },
            },
            // SameSite=None 但非 Secure：必须拒绝并计数
            dict! {
                "name" => "bad_none",
                "value" => "nope",
                "domain" => "plain.example.com",
                "path" => "/",
                "secure" => false,
                "sameSite" => "None",
            },
        ];

        let (written, refused) = inject_cookies_with_pw(&prof, &cookies, &pw_a).unwrap();
        assert_eq!((written, refused), (2, 1));

        // 同一台 Mac 的密钥完整读回（含 CHIPS partitionKey）；另一台 Mac 的密钥看到 2 条 opaque
        let (got_a, opaque_a) = extract_cookies_with_pw(&prof, Some(&pw_a)).unwrap();
        assert_eq!((got_a.len(), opaque_a), (2, 0));
        let chips = got_a.iter().find(|c| c.str("name").as_deref() == Some("__Host-chips")).expect("CHIPS Cookie");
        assert_eq!(chips.dict("partitionKey").and_then(|p| p.str("topLevelSite")).as_deref(), Some("https://top.example.com"));

        let (got_b, opaque_b) = extract_cookies_with_pw(&prof, Some(&pw_b)).unwrap();
        assert_eq!((got_b.len(), opaque_b), (0, 2));
        // 没有到期日的解不开也不算：浏览器重开一次就丢掉
        let db = sqlite::Db::open(&resolve_cookies_db_path(&prof, false).unwrap().unwrap(), true).unwrap();
        db.exec("UPDATE cookies SET has_expires = 0, is_persistent = 0, expires_utc = 0 WHERE name = '__Host-chips'").unwrap();
        drop(db);
        assert_eq!(extract_cookies_with_pw(&prof, Some(&pw_b)).unwrap().1, 1);
        assert_eq!(extract_cookies_with_pw(&prof, Some(&pw_a)).unwrap().0.len(), 2);

        // 测试原地重加密："peanuts" 旧行自动升级为当前钥匙串 v11 密文
        let prof2 = path::join(&tmp.name, "chrome2");
        inject_cookies_with_pw(&prof2, &cookies[..1], "peanuts").unwrap();
        let st = rekey_cookies_db_with_pw(&prof2, &pw_a).unwrap();
        assert_eq!((st.kept, st.rekeyed, st.opaque), (0, 1, 0));
        let st2 = rekey_cookies_db_with_pw(&prof2, &pw_a).unwrap();
        assert_eq!((st2.kept, st2.rekeyed, st2.opaque), (1, 0, 0));
        assert_eq!(rekey_cookies_db_with_pw(&prof2, &pw_b).unwrap().opaque, 1, "别的钥匙加密的只数，不动");
        assert_eq!(extract_cookies_with_pw(&prof2, Some(&pw_a)).unwrap().0.len(), 1);

        let _ = tmp.cleanup();
    }

    #[cfg(target_os = "macos")]
    fn jar_at(prof: &str) -> sqlite::Db {
        sqlite::Db::open(&resolve_cookies_db_path(prof, false).unwrap().unwrap(), true).unwrap()
    }

    /// 真的浏览器怎么动库里的一条（2026-12-24 拿 Chrome、CCA-Chromium 159 试的）：照唯一索引的那七列删掉原来的，再写一行新的。value 是 None 就是
    /// 网站删掉了它
    #[cfg(target_os = "macos")]
    fn browser_sets(prof: &str, name: &str, value: Option<&str>, pw: &str) {
        let db = jar_at(prof);
        db.exec(&format!(
            "DELETE FROM cookies WHERE host_key='.example.com' AND top_frame_site_key='' AND has_cross_site_ancestor=1 \
             AND name='{name}' AND path='/' AND source_scheme=2 AND source_port=443"
        ))
        .unwrap();
        let Some(value) = value else { return };
        let ins = db
            .prepare(&format!(
                "INSERT INTO cookies SELECT creation_utc + 9, '.example.com', '', '{name}', '', ?1, '/', expires_utc, 1, 1, \
                 last_access_utc, 1, 1, 1, 1, 2, 443, last_update_utc, 0, 1 FROM cookies LIMIT 1"
            ))
            .unwrap();
        ins.bind_bytes(1, &encrypt_cookie_value(value, ".example.com", true, pw, b"v11")).unwrap();
        ins.step().unwrap();
    }

    /// 库里的几行：名字、`has_cross_site_ancestor`，照写的先后
    #[cfg(target_os = "macos")]
    fn rows(prof: &str) -> Vec<String> {
        let db = jar_at(prof);
        let st = db.prepare("SELECT name || has_cross_site_ancestor FROM cookies ORDER BY rowid").unwrap();
        let mut out = Vec::new();
        while st.step().unwrap() {
            out.push(st.col_str(0));
        }
        out
    }

    /// 读出来的：名字=值，照名字排
    #[cfg(target_os = "macos")]
    fn held(prof: &str, pw: &str) -> Vec<String> {
        let (got, opaque) = extract_cookies_with_pw(prof, Some(pw)).unwrap();
        assert_eq!(opaque, 0);
        let mut all: Vec<String> = got.iter().map(|c| format!("{}={}", c.at("name").py_str(), c.at("value").py_str())).collect();
        all.sort();
        all
    }

    #[cfg(target_os = "macos")]
    fn three(pw: &str, prof: &str) {
        let c = |name: &str| {
            dict! {
                "name" => name, "value" => "old", "domain" => ".example.com", "path" => "/", "expires" => time() + 86400.0,
                "secure" => true, "httpOnly" => true, "sameSite" => "Lax", "sourceScheme" => "Secure", "sourcePort" => 443,
            }
        };
        let part = c("part");
        part.set("partitionKey", dict! { "topLevelSite" => "https://top.example.com", "hasCrossSiteAncestor" => false });
        assert_eq!(inject_cookies_with_pw(prof, &[c("kept"), c("changed"), c("gone"), part], pw).unwrap(), (4, 0));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn the_browser_can_replace_and_delete_what_was_written() {
        let tmp = TemporaryDirectory::new("cca-cookies-own-", &crate::py::fs::gettempdir()).unwrap();
        let (prof, pw) = (path::join(&tmp.name, "p"), derive_os_crypt_password("k"));
        three(&pw, &prof);
        assert_eq!(rows(&prof), ["kept1", "changed1", "gone1", "part0"], "没有分区的写 1，分区的照它自己的");
        browser_sets(&prof, "changed", Some("new"), &pw);
        browser_sets(&prof, "gone", None, &pw);
        assert_eq!(rows(&prof), ["kept1", "part0", "changed1"], "旧的没有留下");
        assert_eq!(held(&prof, &pw), ["changed=new", "kept=old", "part=old"]);
        let _ = tmp.cleanup();
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn what_older_versions_wrote_is_put_right() {
        let tmp = TemporaryDirectory::new("cca-cookies-old-", &crate::py::fs::gettempdir()).unwrap();
        let (prof, pw) = (path::join(&tmp.name, "p"), derive_os_crypt_password("k"));
        three(&pw, &prof);
        jar_at(&prof).exec("UPDATE cookies SET has_cross_site_ancestor = 0").unwrap(); // 4.1.16 及以前写的样子
        browser_sets(&prof, "changed", Some("new"), &pw);
        assert_eq!(rows(&prof), ["kept0", "changed0", "gone0", "part0", "changed1"], "它换不掉旧的，两行都在");
        assert_eq!(held(&prof, &pw), ["changed=new", "gone=old", "kept=old", "part=old"], "只读出新的那一条");

        let st = rekey_cookies_db_with_pw(&prof, &pw).unwrap();
        assert_eq!((st.kept, st.rekeyed, st.opaque, st.mended), (5, 0, 0, 3), "旧的 changed 去掉，kept、gone 改对");
        assert_eq!(rows(&prof), ["kept1", "gone1", "part0", "changed1"]);
        assert_eq!(rekey_cookies_db_with_pw(&prof, &pw).unwrap().mended, 0, "改过一次就好了");
        browser_sets(&prof, "gone", None, &pw);
        assert_eq!(held(&prof, &pw), ["changed=new", "kept=old", "part=old"], "从此网站删得掉");

        // 新的那一行是别的钥匙加密的：读得懂的先留着，不拿它换掉、也不删
        let other = path::join(&tmp.name, "other");
        three(&pw, &other);
        jar_at(&other).exec("UPDATE cookies SET has_cross_site_ancestor = 0").unwrap();
        browser_sets(&other, "changed", Some("theirs"), &derive_os_crypt_password("another"));
        let st = rekey_cookies_db_with_pw(&other, &pw).unwrap();
        assert_eq!((st.opaque, rows(&other)), (1, ["kept1", "changed0", "gone1", "part0", "changed1"].map(String::from).to_vec()));
        let _ = tmp.cleanup();
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_cookie_listed_twice_is_written_once() {
        let tmp = TemporaryDirectory::new("cca-cookies-twice-", &crate::py::fs::gettempdir()).unwrap();
        let (prof, pw) = (path::join(&tmp.name, "p"), derive_os_crypt_password("k"));
        // 4.1.16 及以前存的备份：网站换过的旧的、新的都在，新的在后面；来源、端口不一样的也是同一条
        let c = |value: &str, port: i64| {
            dict! {
                "name" => "sid", "value" => value, "domain" => ".example.com", "path" => "/", "expires" => time() + 86400.0,
                "secure" => true, "sourcePort" => port,
            }
        };
        let twice = vec![c("old", 443), c("newer", 8443), c("newest", 443)];
        assert_eq!(inject_cookies_with_pw(&prof, &twice, &pw).unwrap(), (1, 0), "写进去的就是一条");
        assert_eq!(held(&prof, &pw), ["sid=newest"]);
        let left = newest(twice);
        assert_eq!(left.iter().map(|c| c.at("value").py_str()).collect::<Vec<_>>(), ["newest"]);
        let _ = tmp.cleanup();
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_store_cut_off_mid_write_is_put_right_before_reading() {
        let tmp = TemporaryDirectory::new("cca-cookies-cut-", &crate::py::fs::gettempdir()).unwrap();
        let (whole, cut) = (path::join(&tmp.name, "whole"), path::join(&tmp.name, "cut"));
        let pw = derive_os_crypt_password("k");
        let many: Vec<Dict> = (0..300)
            .map(|i| {
                dict! {
                    "name" => format!("c{i}"), "value" => "v".repeat(300), "domain" => ".example.com", "secure" => true,
                    "expires" => time() + 86400.0,
                }
            })
            .collect();
        inject_cookies_with_pw(&whole, &many, &pw).unwrap();
        // 写到一半（改过的页已经有一些落了盘，日志还留着）的样子：照原样拷一份出来
        let file = resolve_cookies_db_path(&whole, false).unwrap().unwrap();
        let db = sqlite::Db::open(&file, true).unwrap();
        db.exec("PRAGMA cache_size = 5; BEGIN IMMEDIATE; UPDATE cookies SET encrypted_value = zeroblob(300)").unwrap();
        makedirs_mode(&path::join(&cut, "Default"), 0o700).unwrap();
        for suf in ["", "-journal"] {
            std::fs::copy(format!("{file}{suf}"), format!("{}{suf}", path::join_all(&[&cut, "Default", "Cookies"]))).unwrap();
        }
        db.exec("ROLLBACK").unwrap();
        let (got, opaque) = extract_cookies_with_pw(&cut, Some(&pw)).unwrap();
        assert_eq!((got.len(), opaque), (300, 0));
        assert!(got.iter().all(|c| c.str("value").as_deref() == Some("v".repeat(300).as_str())), "是写之前的那一份");
        let _ = tmp.cleanup();
    }
}
