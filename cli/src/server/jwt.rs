//! ES256 的 JWT：苹果的推送服务（`gateway/apns.rs`）和 App Store Connect 的 API（`cmd/testflight.rs`）都要，拿开发者账号里建的 .p8
//! （PKCS#8 的 P-256 私钥）签。头、内容各自写成紧凑的 JSON 再 base64url（不补 =），签名是 r‖s（64 个字节）。

use crate::py::base64::urlsafe_b64encode;
use crate::py::json::{self, Fmt};
use crate::py::obj::{Dict, V};
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::PrivateKeyDer;

/// base64url，不补 =
pub fn b64url(data: &[u8]) -> String {
    urlsafe_b64encode(data).trim_end_matches('=').to_string()
}

/// .p8 文件的内容（PEM）→ 签名用的私钥。读不了、用不了是 Err（给人看的一句话，不带私钥的内容）
pub fn p8_key(pem: &[u8]) -> Result<EcdsaKeyPair, String> {
    match PrivateKeyDer::from_pem_slice(pem) {
        Ok(PrivateKeyDer::Pkcs8(der)) => p8_der(der.secret_pkcs8_der()),
        Ok(_) => Err("不是 PKCS#8 的私钥（.p8 的开头是 -----BEGIN PRIVATE KEY-----）".into()),
        Err(_) => Err("读不出私钥（要的是开发者账号里建的那个 .p8 文件）".into()),
    }
}

/// 同上，PEM 里的那段已经解成 DER 了
pub fn p8_der(der: &[u8]) -> Result<EcdsaKeyPair, String> {
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, der, &SystemRandom::new())
        .map_err(|e| format!("私钥用不了（{e}）：要的是 P-256 的"))
}

/// 签一个令牌：头、内容照字典里的先后写
pub fn es256(key: &EcdsaKeyPair, rng: &SystemRandom, head: &Dict, claims: &Dict) -> Result<String, String> {
    let part = |d: &Dict| b64url(json::dumps(&V::from(d), Fmt::new().compact()).as_bytes());
    let input = format!("{}.{}", part(head), part(claims));
    let sig = key.sign(rng, input.as_bytes()).map_err(|_| "签不了令牌".to_string())?;
    Ok(format!("{input}.{}", b64url(sig.as_ref())))
}
