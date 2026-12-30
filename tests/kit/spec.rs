//! 照 server/README.md 独立实现的那一头（原来的 tests/spec_wire.py）：密钥派生、封装的密文、配对码和配对的消息、会话通道、
//! 入口说的那一行、Team 的邀请链接和配置、带签名的请求。测试拿它扮演别的设备和管理员；不看、不用辅助程序里对应的代码，两边对得上才算对。
//!
//! 函数名、参数的先后都照原来的 Python（Python 里有默认值的参数这里要写出来：标签写 [`COST`] 这样的常量）。几处写法不一样：
//! - 随机的那几样（nonce、握手的随机数、cn）另有一个 `_with` 的写法把它交进来：对照数据（tests/vectors/spec_wire.json）靠它逐字节比
//! - Python 里抛异常的地方：文档写明“不对是 ValueError / None”的返回 `Result` / `Option`；别的（十六进制、base64 不成样子，
//!   密文少了键，明文不是 JSON）在这里 panic——测试里那就是这个用例失败
//! - base64 解得比 Python 严（不跳过字母表以外的字符，= 要带齐）：被测的程序写得不规矩应该看得出来
//! - 折合金额的压缩用 miniz_oxide：压出来的字节和 Python 的 zlib 不一样（解出来一样），所以比的都是明文

use crate::crypto::{
    b64, b64_decode, b64_nopad, b64url_nopad, b64url_nopad_decode, ct_eq, hex, hmac_sha256, pbkdf2_hmac_sha256, random, sha256,
    sha256_hex, token_hex, unhex,
};
use crate::fsx::TempDir;
use crate::json::{self, Style, Value};
use crate::proc::{Cmd, Stdio};
use crate::{http, obj, py, tls};
use std::io;
use std::path::Path;
use std::time::Duration;

/// 记下的 API key 的标签
pub const KEYSHARE: &str = "cca-keyshare-v1";
/// 折合金额的标签（3.6.6 起：密钥整个 Team 共用）
pub const COST: &str = "cca-cost-v2";
/// 3.6.5 及以前的折合金额的标签（密钥照 [`derive`]）
pub const COST_V1: &str = "cca-cost-v1";
/// 折合金额里认不出是哪个账号的那一份：账号摘要里“工具”的位置写它
pub const ORPHAN: &str = "cca-cost-orphan";
/// 折合金额里第三方 API 账号的清单（4.0.25 起）：账号摘要里“工具”的位置写它
pub const API_INDEX: &str = "cca-cost-api";
/// 各账号的额度的标签：账号摘要里“工具”的位置写它加 `:工具`
pub const USAGE: &str = "cca-usage-v1";
/// Crockford base32 的字母表（配对码）
pub const B32: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 邀请链接的开头
pub const TEAM_LINK: &str = "cca-team1.";
/// 设备的配置的标签
pub const TEAM_DOC: &str = "cca-team-doc-v1";
/// 管理员名单签名时前面的标签（3.6.15 起）
pub const TEAM_ADMINS: &str = "cca-team-admins-v1";
/// 几位管理员共用的状态的标签（3.6.15 起）
pub const TEAM_ASTATE: &str = "cca-team-astate-v1";
/// 配对时放到服务器上的那一份的标签
pub const PAIR: &str = "cca-remote-pair";
/// 会话的说明的标签
pub const DIR: &str = "cca-remote-dir";
/// 推送的通知的标签
pub const NOTE: &str = "cca-remote-note";
/// 账号的状态的标签（手机的「账号」页，3.7.5 起）
pub const STATUS: &str = "cca-remote-status";
/// 启动器的说明的标签（手机上用模板新建会话，3.7.6 起）
pub const LAUNCH: &str = "cca-remote-launch";
/// 独立浏览器的授权的标签（docs/dev/browser.md「内核自己验授权」，4.1.0 起）
pub const IDENTITY: &str = "cca-identity-license-v1";

/// 两把密钥：（加密, 认证）
pub type Keys = ([u8; 32], [u8; 32]);

/// `bytes.fromhex`：不是十六进制就 panic
fn fromhex(text: &str) -> Vec<u8> {
    unhex(text).unwrap_or_else(|e| panic!("{text:?} 不是十六进制：{e}"))
}

/// `base64.b64decode`：不是规矩的 base64 就 panic
fn unb64(text: &str) -> Vec<u8> {
    b64_decode(text).unwrap_or_else(|e| panic!("{text:?} 不是 base64：{e}"))
}

/// 补齐到 block 的整数倍
fn pad(mut data: Vec<u8>, block: usize, with: u8) -> Vec<u8> {
    let short = (block - data.len() % block) % block;
    data.resize(data.len() + short, with);
    data
}

/// 两段字节逐个异或（长的那段多出来的不要）
fn xor(a: &[u8], b: &[u8]) -> Vec<u8> {
    a.iter().zip(b).map(|(x, y)| x ^ y).collect()
}

/// 明文读成 JSON（后面补的空格不碍事）；读不出来就 panic
fn loads(plain: &[u8]) -> Value {
    json::parse_bytes(plain).unwrap_or_else(|e| panic!("认证过的明文不是 JSON：{e}"))
}

/// 公钥那一行（`ssh-ed25519 AAAA… 备注`）里 base64 的那一段解出来的字节
fn pub_blob(line: &str) -> Vec<u8> {
    let parts: Vec<&str> = py::split(line).collect();
    let Some(body) = parts.get(1) else { panic!("不是公钥的那一行（要“类型 base64 [备注]”）：{line:?}") };
    unb64(body)
}

/// 公钥那一行（`ssh-ed25519 AAAA… 备注`）的前两段，中间一个空格：加入 Team 时交的、allowed_signers 里写的都是这个样子
pub fn pub_line(line: &str) -> String {
    py::split(line).take(2).collect::<Vec<_>>().join(" ")
}

/// HMAC-SHA256
pub fn h(key: &[u8], msg: &[u8]) -> [u8; 32] {
    hmac_sha256(key, msg)
}

/// 两把 HMAC 密钥（加密、认证）：root = HMAC(盐（十六进制解出来的字节）, info)，再各 HMAC 一次 enc、mac
pub fn keys_of(salt: &str, info: &[u8]) -> Keys {
    let root = h(&fromhex(salt), info);
    (h(&root, b"enc"), h(&root, b"mac"))
}

/// 由 Team 的配置里的盐、工具、邮箱（小写）和登录身份派生（记下的 API key；3.6.5 及以前的折合金额，标签是 [`COST_V1`]）
pub fn derive(label: &str, salt: &str, tool: &str, email: &str, ident: &str) -> Keys {
    keys_of(salt, format!("{label}\0{tool}\0{}\0{ident}", email.to_lowercase()).as_bytes())
}

/// 整个 Team 共用的两把密钥：只由盐派生（3.6.6 起的折合金额，标签是 [`COST`]）
pub fn team_keys(salt: &str, label: &str) -> Keys {
    keys_of(salt, label.as_bytes())
}

/// 密钥流：HMAC(enc, nonce + 8 字节大端的块号)，每块 32 字节（给的是整块的，可能比 size 长）
pub fn stream(enc: &[u8], n: &[u8], size: usize) -> Vec<u8> {
    let blocks = size.div_ceil(32);
    let mut out = Vec::with_capacity(blocks * 32);
    for i in 0..blocks as u64 {
        out.extend_from_slice(&h(enc, &[n, &i.to_be_bytes()].concat()));
    }
    out
}

/// 认证码：标签和 ad（账号摘要；折合金额还有设备指纹）各跟一个 \0，接着 nonce 和密文
pub fn tag(label: &str, mac: &[u8], ad: &[&str], n: &[u8], c: &[u8]) -> [u8; 32] {
    let mut msg = Vec::new();
    for part in std::iter::once(&label).chain(ad) {
        msg.extend_from_slice(part.as_bytes());
        msg.push(0);
    }
    msg.extend_from_slice(n);
    msg.extend_from_slice(c);
    h(mac, &msg)
}

/// 封一份：`{"n": nonce, "c": 密文, "t": 认证码}`（base64），nonce 是 16 个随机字节
pub fn seal(label: &str, keys: &Keys, ad: &[&str], pt: &[u8]) -> Value {
    seal_with(label, keys, ad, pt, &random(16))
}

/// 同 [`seal`]，nonce 是给的（对照数据用）
pub fn seal_with(label: &str, keys: &Keys, ad: &[&str], pt: &[u8], n: &[u8]) -> Value {
    let c = xor(pt, &stream(&keys.0, n, pt.len()));
    obj! { "n" => b64(n), "c" => b64(&c), "t" => b64(&tag(label, &keys.1, ad, n, &c)) }
}

/// 认证过的明文；认证不过是 None
pub fn unseal(label: &str, keys: &Keys, ad: &[&str], blob: &Value) -> Option<Vec<u8>> {
    let [n, c, t] = ["n", "c", "t"].map(|k| unb64(blob[k].str()));
    if !ct_eq(&t, &tag(label, &keys.1, ad, &n, &c)) {
        return None;
    }
    Some(xor(&c, &stream(&keys.0, &n, c.len())))
}

/// 记下的 API key：明文是 JSON，空格补齐到 256 字节的整数倍；认证带着账号摘要
pub fn keyshare_seal(keys: &Keys, aid: &str, doc: &Value) -> Value {
    seal(KEYSHARE, keys, &[aid], &keyshare_plain(doc))
}

/// 记下的 API key 的明文（`json.dumps` 默认的写法，补齐）
pub fn keyshare_plain(doc: &Value) -> Vec<u8> {
    pad(json::dumps(doc, &Style::default()).into_bytes(), 256, b' ')
}

/// 解开记下的 API key；认证不过是 None
pub fn keyshare_open(keys: &Keys, aid: &str, blob: &Value) -> Option<Value> {
    unseal(KEYSHARE, keys, &[aid], blob).map(|pt| loads(&pt))
}

/// 折合金额的明文：4 字节大端的长度 + zlib 压缩的 JSON，零补齐到 1024 字节的整数倍
pub fn cost_plain(z: &[u8]) -> Vec<u8> {
    let len = u32::try_from(z.len()).unwrap_or_else(|_| panic!("压缩后的内容太长（{} 字节）", z.len()));
    pad([&len.to_be_bytes()[..], z].concat(), 1024, 0)
}

/// 封一份折合金额：认证带着标签、账号摘要和设备指纹（3.6.5 及以前的标签是 [`COST_V1`]，密钥照 [`derive`]）
pub fn cost_seal(keys: &Keys, aid: &str, fp: &str, doc: &Value, label: &str) -> Value {
    let text = json::dumps(doc, &Style::default());
    cost_seal_raw(keys, aid, fp, &miniz_oxide::deflate::compress_to_vec_zlib(text.as_bytes(), 6), label)
}

/// 同 [`cost_seal`]，直接给压缩好的（测解压炸弹之类；原来的 `raw=`）
pub fn cost_seal_raw(keys: &Keys, aid: &str, fp: &str, raw: &[u8], label: &str) -> Value {
    seal(label, keys, &[aid, fp], &cost_plain(raw))
}

/// 折合金额的明文读成文档：没补齐到 1024 字节的整数倍、补的不是零、解压不了、不是 JSON 都说出来
pub fn cost_unpack(pt: &[u8]) -> Result<Value, String> {
    if pt.len() < 4 {
        return Err(format!("明文只有 {} 个字节：连长度都放不下", pt.len()));
    }
    let size = u32::from_be_bytes([pt[0], pt[1], pt[2], pt[3]]) as usize;
    let end = pt.len().min(4usize.saturating_add(size));
    if !pt.len().is_multiple_of(1024) || pt[end..].iter().any(|b| *b != 0) {
        return Err("补齐到 1024 字节的整数倍，补的是零".to_string());
    }
    let text = miniz_oxide::inflate::decompress_to_vec_zlib(&pt[4..end]).map_err(|e| format!("解压不了：{e}"))?;
    json::parse_bytes(&text).map_err(|e| format!("解压出来的不是 JSON：{e}"))
}

/// 解开一份折合金额；认证不过是 None。明文不成样子（见 [`cost_unpack`]）就 panic
pub fn cost_open(keys: &Keys, aid: &str, fp: &str, blob: &Value, label: &str) -> Option<Value> {
    unseal(label, keys, &[aid, fp], blob).map(|pt| cost_unpack(&pt).unwrap_or_else(|e| panic!("{e}")))
}

/// 封一份额度：明文的写法和折合金额的一样（[`cost_plain`]），认证带着标签和账号摘要
pub fn usage_seal(keys: &Keys, aid: &str, doc: &Value) -> Value {
    let text = json::dumps(doc, &Style::default());
    seal(USAGE, keys, &[aid], &cost_plain(&miniz_oxide::deflate::compress_to_vec_zlib(text.as_bytes(), 6)))
}

/// 解开一份额度；认证不过是 None。明文不成样子（见 [`cost_unpack`]）就 panic
pub fn usage_open(keys: &Keys, aid: &str, blob: &Value) -> Option<Value> {
    unseal(USAGE, keys, &[aid], blob).map(|pt| cost_unpack(&pt).unwrap_or_else(|e| panic!("{e}")))
}

/// 上报用的账号摘要：HMAC(盐, 工具 \0 邮箱) 的前 32 个十六进制字符
pub fn aid_of(salt: &str, tool: &str, email: &str) -> String {
    hex(&h(&fromhex(salt), format!("{tool}\0{email}").as_bytes()))[..32].to_string()
}

/// 折合金额里认不出是哪个账号的那一份的账号摘要：HMAC(盐, "cca-cost-orphan" \0) 的前 32 个十六进制字符
/// （和 [`aid_of`] 的工具写它、邮箱是空的一样）
pub fn orphan_aid(salt: &str) -> String {
    aid_of(salt, ORPHAN, "")
}

/// 折合金额里第三方 API 账号的清单的账号摘要：HMAC(盐, "cca-cost-api" \0) 的前 32 个十六进制字符
pub fn index_aid(salt: &str) -> String {
    aid_of(salt, API_INDEX, "")
}

/// 公钥那一行的指纹 `SHA256:…`（base64 那一段解出来的字节的 SHA-256，base64 不带 =）
pub fn fp_of_line(line: &str) -> String {
    format!("SHA256:{}", b64_nopad(&sha256(&pub_blob(line))))
}

/// 设备在 Team 里的那把密钥（公钥文件）的指纹 `SHA256:…`
pub fn fp_of(pubfile: impl AsRef<Path>) -> String {
    fp_of_line(&crate::fsx::read_text(pubfile))
}

// ---------------------------------------------------------------- 远程会话（server/README.md「远程会话的中转」）

/// 配对码：10 个字节写成 16 个字符，四个一组
pub fn code_text(c: &[u8]) -> String {
    // 当成一个大端的整数，取低 80 位，5 位一个字符
    let mut n = [0u8; 10];
    let take = c.len().min(10);
    n[10 - take..].copy_from_slice(&c[c.len() - take..]);
    let n = n.iter().fold(0u128, |acc, b| acc << 8 | *b as u128);
    let chars: Vec<char> = (0..16).rev().map(|i| B32.as_bytes()[(n >> (5 * i) & 31) as usize] as char).collect();
    chars.chunks(4).map(|group| group.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// 输入的配对码（大小写、横线、空格随意；I L 当 1、O 当 0）；不对是 None
pub fn code_bytes(text: &str) -> Option<Vec<u8>> {
    let s: Vec<char> = text
        .to_uppercase()
        .chars()
        .filter(|c| *c != '-' && *c != ' ')
        .map(|c| match c {
            'I' | 'L' => '1',
            'O' => '0',
            c => c,
        })
        .collect();
    if s.len() != 16 {
        return None;
    }
    let mut n = 0u128;
    for ch in s {
        n = n * 32 + B32.chars().position(|b| b == ch)? as u128;
    }
    Some(n.to_be_bytes()[6..].to_vec())
}

/// 配对码 → (Kc, 配对消息的两把密钥, 服务器上认这次配对的编号)。配对码只有 80 位，所以这一步故意算得慢
pub fn pair_keys(c: &[u8]) -> ([u8; 32], Keys, String) {
    let mut kc = [0u8; 32];
    kc.copy_from_slice(&pbkdf2_hmac_sha256(c, b"cca-remote/v1/pair", 65536, 32));
    let rid = hex(&h(&kc, b"rid"))[..32].to_string();
    (kc, (h(&kc, b"enc"), h(&kc, b"mac")), rid)
}

/// 配对时放到服务器上的那一份：role 是 "a"（显示配对码的）/ "b"（输入的）
pub fn pair_msg(keys: &Keys, rid: &str, role: &str, fp: &str, nonce: &[u8], name: &str) -> Value {
    seal(PAIR, keys, &[rid, role], &pair_plain(fp, nonce, name))
}

/// 配对的那一份的明文：紧凑的 JSON（非 ASCII 原样写），空格补齐到 256 字节的整数倍
pub fn pair_plain(fp: &str, nonce: &[u8], name: &str) -> Vec<u8> {
    pad(obj! { "v" => 1, "fp" => fp, "n" => hex(nonce), "name" => name }.compact().into_bytes(), 256, b' ')
}

/// 共享的链接两头放的那一份（server/README.md「会话共享」）：比配对的多一项 `x`（只用这一次的 X25519 公钥），宿主的（role 是 "a"）再多一项
/// `share`（`{"sid":会话编号,"ttl":秒}`）。more 是这两项，原样写进去（测试也拿它写不像样的）
pub fn share_msg(keys: &Keys, rid: &str, role: &str, fp: &str, nonce: &[u8], name: &str, more: &Value) -> Value {
    let mut doc = obj! { "v" => 1, "fp" => fp, "n" => hex(nonce), "name" => name };
    for (k, v) in more.obj().iter() {
        doc.as_obj_mut().expect("是对象").insert(k, v.clone());
    }
    seal(PAIR, keys, &[rid, role], &pad(doc.compact().into_bytes(), 256, b' '))
}

/// 共享的链接的密钥 P 和编号：照配对算出来的 p0（[`pair_secret`]）再掺进两把一次性密钥算出来的 z；xa、xb 是两头的公钥
pub fn link_secret(p0: &[u8], z: &[u8], xa: &[u8], xb: &[u8]) -> ([u8; 32], String) {
    let p = h(p0, &[b"cca-remote/v1/share-dh\0", z, xa, xb].concat());
    let pid = hex(&h(&p, b"cca-remote/v1/pid"))[..32].to_string();
    (p, pid)
}

/// 解开对方放的那一份；认证不过（不知道配对码的人放的）是 None
pub fn pair_open(keys: &Keys, rid: &str, role: &str, blob: &Value) -> Option<Value> {
    unseal(PAIR, keys, &[rid, role], blob).map(|pt| loads(&pt))
}

/// 两台机器之间的密钥 P，和它的编号（服务器只知道编号）
pub fn pair_secret(kc: &[u8], na: &[u8], nb: &[u8], fpa: &str, fpb: &str) -> ([u8; 32], String) {
    let p = h(kc, &[b"secret\0", na, nb, fpa.as_bytes(), b"\0", fpb.as_bytes(), b"\0"].concat());
    let pid = hex(&h(&p, b"cca-remote/v1/pid"))[..32].to_string();
    (p, pid)
}

/// 封会话的说明用的两把密钥
pub fn dir_keys(p: &[u8]) -> Keys {
    let k = h(p, b"cca-remote/v1/dir");
    (h(&k, b"enc"), h(&k, b"mac"))
}

/// 会话的说明的明文：紧凑的 JSON（非 ASCII 原样写），空格补齐到 256 字节的整数倍
pub fn dir_plain(doc: &Value) -> Vec<u8> {
    pad(doc.compact().into_bytes(), 256, b' ')
}

/// 封一份会话的说明：认证带着配对的编号和会话的编号
pub fn dir_seal(p: &[u8], pid: &str, sid: &str, doc: &Value) -> Value {
    seal(DIR, &dir_keys(p), &[pid, sid], &dir_plain(doc))
}

/// 解开会话的说明；认证不过是 None
pub fn dir_open(p: &[u8], pid: &str, sid: &str, blob: &Value) -> Option<Value> {
    unseal(DIR, &dir_keys(p), &[pid, sid], blob).map(|pt| loads(&pt))
}

/// 封启动器的说明用的两把密钥（启动器：设备上能远程起会话的那个常驻进程，在服务器上登记成一个会话）
pub fn launch_keys(p: &[u8]) -> Keys {
    let k = h(p, b"cca-remote/v1/launch");
    (h(&k, b"enc"), h(&k, b"mac"))
}

/// 启动器的说明的明文：紧凑的 JSON（非 ASCII 原样写），空格补齐到 256 字节的整数倍
pub fn launch_plain(doc: &Value) -> Vec<u8> {
    pad(doc.compact().into_bytes(), 256, b' ')
}

/// 封一份启动器的说明：认证带着配对的编号和启动器的编号（它登记成的那个会话的）
pub fn launch_seal(p: &[u8], pid: &str, sid: &str, doc: &Value) -> Value {
    seal(LAUNCH, &launch_keys(p), &[pid, sid], &launch_plain(doc))
}

/// 解开启动器的说明；认证不过（包括拿会话的说明来解的）是 None
pub fn launch_open(p: &[u8], pid: &str, sid: &str, blob: &Value) -> Option<Value> {
    unseal(LAUNCH, &launch_keys(p), &[pid, sid], blob).map(|pt| loads(&pt))
}

/// 封推送的通知用的两把密钥（手机上解它的通知扩展只拿得到这两把，拿不到 P）
pub fn note_keys(p: &[u8]) -> Keys {
    let k = h(p, b"cca-remote/v1/note");
    (h(&k, b"enc"), h(&k, b"mac"))
}

/// 推送的通知的明文：紧凑的 JSON（非 ASCII 原样写），空格补齐到 256 字节的整数倍
pub fn note_plain(doc: &Value) -> Vec<u8> {
    pad(doc.compact().into_bytes(), 256, b' ')
}

/// 封一条推送的通知：认证带着配对的编号
pub fn note_seal(p: &[u8], pid: &str, doc: &Value) -> Value {
    seal(NOTE, &note_keys(p), &[pid], &note_plain(doc))
}

/// 解开推送的通知；认证不过是 None
pub fn note_open(p: &[u8], pid: &str, blob: &Value) -> Option<Value> {
    unseal(NOTE, &note_keys(p), &[pid], blob).map(|pt| loads(&pt))
}

/// 封账号的状态用的两把密钥（宿主放到服务器上、手机查会话列表时取走的那一份）
pub fn status_keys(p: &[u8]) -> Keys {
    let k = h(p, b"cca-remote/v1/status");
    (h(&k, b"enc"), h(&k, b"mac"))
}

/// 账号的状态的明文：紧凑的 JSON（非 ASCII 原样写）用 zlib 压过（3.8.0 起），空格补齐到 256 字节的整数倍
pub fn status_plain(doc: &Value) -> Vec<u8> {
    pad(miniz_oxide::deflate::compress_to_vec_zlib(doc.compact().as_bytes(), 9), 256, b' ')
}

/// 封一份账号的状态：认证带着配对的编号
pub fn status_seal(p: &[u8], pid: &str, doc: &Value) -> Value {
    seal(STATUS, &status_keys(p), &[pid], &status_plain(doc))
}

/// 解开账号的状态；认证不过、解压不了（解出来超过 4 MiB 也算）是 None。解开后第一个字节是 `{` 的是以前的 cca 放的、没压过的 JSON
pub fn status_open(p: &[u8], pid: &str, blob: &Value) -> Option<Value> {
    let pt = unseal(STATUS, &status_keys(p), &[pid], blob)?;
    if pt.first() == Some(&b'{') {
        return Some(loads(&pt));
    }
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&pt, 4 << 20).ok().map(|raw| loads(&raw))
}

/// 两头之间的加密通道。握手：接入方发 hello()，宿主回 reply()，接入方再发 confirm()，宿主 accept()；之后两个方向各用各的密钥、
/// 各从 0 数序号。role 是 "host" / "viewer"；fph、fpv 是各自记着的宿主、接入方的指纹
pub struct Channel {
    role: String,
    ka: [u8; 32],
    pid: String,
    sid: String,
    fph: String,
    fpv: String,
    send_seq: u64,
    recv_seq: u64,
    nv: Option<Vec<u8>>,
    nh: Option<Vec<u8>>,
    tagh: Option<Vec<u8>>,
    tagv: Option<Vec<u8>>,
    /// 自己发的那个方向的（加密, 认证）
    out: Option<Keys>,
    /// 对方发的那个方向的
    inn: Option<Keys>,
}

impl Channel {
    /// 握手的版本
    pub const VER: u8 = 1;

    pub fn new(role: &str, p: &[u8], pid: &str, sid: &str, fph: &str, fpv: &str) -> Channel {
        Channel {
            role: role.to_string(),
            ka: h(p, b"cca-remote/v1/auth"),
            pid: pid.to_string(),
            sid: sid.to_string(),
            fph: fph.to_string(),
            fpv: fpv.to_string(),
            send_seq: 0,
            recv_seq: 0,
            nv: None,
            nh: None,
            tagh: None,
            tagv: None,
            out: None,
            inn: None,
        }
    }

    /// 握手里那几样还没有（步骤的先后不对）就 panic
    fn part<'a>(slot: &'a Option<Vec<u8>>, what: &str) -> &'a [u8] {
        slot.as_deref().unwrap_or_else(|| panic!("握手的先后不对：还没有 {what}"))
    }

    fn ctx(&self) -> Vec<u8> {
        [
            &[Self::VER][..],
            &fromhex(&self.pid),
            &fromhex(&self.sid),
            Self::part(&self.nv, "nV"),
            Self::part(&self.nh, "nH"),
            self.fph.as_bytes(),
            b"\0",
            self.fpv.as_bytes(),
            b"\0",
        ]
        .concat()
    }

    fn keys(&mut self) {
        let ks =
            h(&self.ka, &[b"session\0", &self.ctx()[..], Self::part(&self.tagh, "tagH"), Self::part(&self.tagv, "tagV")].concat());
        let pair = |dir: &str| (h(&ks, format!("{dir}-enc").as_bytes()), h(&ks, format!("{dir}-mac").as_bytes()));
        let (mine, theirs) = if self.role == "host" { ("h2v", "v2h") } else { ("v2h", "h2v") };
        self.out = Some(pair(mine));
        self.inn = Some(pair(theirs));
    }

    fn tag_host(&self) -> [u8; 32] {
        h(&self.ka, &[b"host\0", &self.ctx()[..]].concat())
    }

    fn tag_viewer(&self) -> [u8; 32] {
        h(&self.ka, &[b"viewer\0", &self.ctx()[..], Self::part(&self.tagh, "tagH")].concat())
    }

    /// 接入方 → 宿主（52 字节）
    pub fn hello(&mut self) -> Vec<u8> {
        self.hello_with(&random(32))
    }

    /// 同 [`Channel::hello`]，随机数是给的
    pub fn hello_with(&mut self, nv: &[u8]) -> Vec<u8> {
        self.nv = Some(nv.to_vec());
        [b"CR\x01", &[Self::VER][..], nv, &fromhex(&self.pid)].concat()
    }

    /// 宿主 → 接入方（68 字节）；hello 不对是 None
    pub fn reply(&mut self, hello: &[u8]) -> Option<Vec<u8>> {
        self.reply_with(hello, &random(32))
    }

    /// 同 [`Channel::reply`]，随机数是给的
    pub fn reply_with(&mut self, hello: &[u8], nh: &[u8]) -> Option<Vec<u8>> {
        if hello.len() != 52 || hello[..4] != [b'C', b'R', 1, Self::VER] || hello[36..] != fromhex(&self.pid)[..] {
            return None;
        }
        self.nv = Some(hello[4..36].to_vec());
        self.nh = Some(nh.to_vec());
        let tagh = self.tag_host();
        self.tagh = Some(tagh.to_vec());
        Some([b"CR\x02", &[Self::VER][..], nh, &tagh].concat())
    }

    /// 接入方 → 宿主（35 字节）；宿主的证明不对是 None
    pub fn confirm(&mut self, reply: &[u8]) -> Option<Vec<u8>> {
        if reply.len() != 68 || reply[..4] != [b'C', b'R', 2, Self::VER] {
            return None;
        }
        self.nh = Some(reply[4..36].to_vec());
        self.tagh = Some(reply[36..].to_vec());
        if !ct_eq(&reply[36..], &self.tag_host()) {
            return None;
        }
        let tagv = self.tag_viewer();
        self.tagv = Some(tagv.to_vec());
        self.keys();
        Some([b"CR\x03", &tagv[..]].concat())
    }

    /// 宿主收到接入方的证明：对不对
    pub fn accept(&mut self, confirm: &[u8]) -> bool {
        if confirm.len() != 35 || confirm[..3] != *b"CR\x03" {
            return false;
        }
        self.tagv = Some(confirm[3..].to_vec());
        if !ct_eq(&confirm[3..], &self.tag_viewer()) {
            return false;
        }
        self.keys();
        true
    }

    /// 一个方向的两把密钥；握手还没做完就 panic
    fn side(slot: &Option<Keys>) -> &Keys {
        slot.as_ref().unwrap_or_else(|| panic!("握手还没做完：这个方向的密钥还没有"))
    }

    /// 一条记录：序号(8) 密文长度(2) 密文 认证(16)。明文是 长度(2) 内容 零补齐到 32 的整数倍；内容超过 16384 字节就 panic
    pub fn seal(&mut self, data: &[u8]) -> Vec<u8> {
        assert!(data.len() <= 16384, "一条记录的内容最长 16384 字节（给的是 {}）", data.len());
        let (enc, mac) = Self::side(&self.out);
        let pt = pad([&(data.len() as u16).to_be_bytes()[..], data].concat(), 32, 0);
        let seq = self.send_seq.to_be_bytes();
        let ct = xor(&pt, &stream(enc, &seq, pt.len()));
        let record = [&seq[..], &(ct.len() as u16).to_be_bytes(), &ct].concat();
        let tag = h(mac, &record);
        self.send_seq += 1;
        [&record[..], &tag[..16]].concat()
    }

    /// buf 开头的一条记录：内容（从 buf 里拿走这一条）；还不够一条是 Ok(None)；长度、序号和认证、补齐不对是
    /// Err("len" / "auth" / "pad")（原来抛 ValueError；"pad" 时这一条已经拿走、序号已经往前数了）
    pub fn open(&mut self, buf: &mut Vec<u8>) -> Result<Option<Vec<u8>>, &'static str> {
        if buf.len() < 10 {
            return Ok(None);
        }
        let n = u16::from_be_bytes([buf[8], buf[9]]) as usize;
        if n > 16384 + 2 + 31 || !n.is_multiple_of(32) || n == 0 {
            return Err("len");
        }
        if buf.len() < 10 + n + 16 {
            return Ok(None);
        }
        let (enc, mac) = Self::side(&self.inn);
        let (head, ct, tag) = (&buf[..10], &buf[10..10 + n], &buf[10 + n..26 + n]);
        if head[..8] != self.recv_seq.to_be_bytes() || !ct_eq(tag, &h(mac, &buf[..10 + n])[..16]) {
            return Err("auth");
        }
        let pt = xor(ct, &stream(enc, &head[..8], n));
        self.recv_seq += 1;
        buf.drain(..26 + n);
        let size = u16::from_be_bytes([pt[0], pt[1]]) as usize;
        if size > n - 2 || pt[2 + size..].iter().any(|b| *b != 0) {
            return Err("pad");
        }
        Ok(Some(pt[2..2 + size].to_vec()))
    }
}

// ---------------------------------------------------------------- 会话共享（server/README.md「会话共享」）

/// 共享给 Team 里设备的会话，握手前两头各说的那一段：签名签的东西最前面写它
pub const MEMBER: &str = "cca-remote/v1/member";

/// 共享给 Team 里一台设备（指纹 fpm）的密钥，和它的编号：fph 是宿主那台设备的指纹，seed 是服务器转交的随机数（32 个十六进制字符）
pub fn share_secret(salt: &str, seed: &str, fph: &str, fpm: &str) -> ([u8; 32], String) {
    let k = h(salt.as_bytes(), b"cca-remote/v1/share");
    let p = h(&k, &[&b"member\0"[..], &fromhex(seed), fph.as_bytes(), b"\0", fpm.as_bytes(), b"\0"].concat());
    let pid = hex(&h(&p, b"cca-remote/v1/pid"))[..32].to_string();
    (p, pid)
}

/// 两把临时密钥算出来的 z 掺进共享的密钥 p：接着的握手用它
pub fn member_mix(p: &[u8], z: &[u8], xv: &[u8], xh: &[u8]) -> [u8; 32] {
    h(p, &[&b"cca-remote/v1/member-dh\0"[..], z, xv, xh].concat())
}

/// 一台设备自己的私钥（ssh-keygen 生成的、没有口令的 Ed25519）：自己读文件、自己签名（不是 SSHSIG，就是 Ed25519 的 64 个字节）
pub struct DeviceKey(ring::signature::Ed25519KeyPair);

impl DeviceKey {
    pub fn read(keyfile: impl AsRef<Path>) -> DeviceKey {
        let text = crate::fsx::read_text(keyfile);
        let body: String = text.lines().filter(|l| !l.starts_with("-----")).collect();
        let raw = unb64(&body);
        let mut at = b"openssh-key-v1\0".len();
        assert_eq!(&raw[..at], b"openssh-key-v1\0", "不是 OpenSSH 的私钥文件");
        let mut take = |n: usize| {
            at += n;
            raw[at - n..at].to_vec()
        };
        let len = |b: Vec<u8>| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
        // 加密的算法、口令的做法、它的参数（没有口令：none、none、空的）；几把；公钥
        for want in ["none", "none", ""] {
            let n = len(take(4));
            assert_eq!(take(n), want.as_bytes(), "私钥文件有口令");
        }
        assert_eq!(len(take(4)), 1);
        let n = len(take(4));
        take(n);
        // 私钥那一段：两个一样的数、种类、公钥、种子(32) + 公钥(32)
        take(4 + 8);
        for _ in 0..2 {
            let n = len(take(4));
            take(n);
        }
        assert_eq!(len(take(4)), 64);
        let pair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&take(32));
        DeviceKey(pair.unwrap_or_else(|e| panic!("读不出 Ed25519 的私钥：{e}")))
    }

    pub fn sign(&self, data: &[u8]) -> Vec<u8> {
        self.0.sign(data).as_ref().to_vec()
    }
}

/// 一次共享、一个会话、两台设备（宿主 fph、接入方 fpm）：握手前那一段签的是它们
#[derive(Clone)]
pub struct Shared {
    pub pid: String,
    pub sid: String,
    pub fph: String,
    pub fpm: String,
}

impl Shared {
    /// 签的那一串：role 是 "viewer"（xs 是 xv）、"host"（xs 是 xv、xh）
    pub fn signed(&self, role: &str, xs: &[&[u8]]) -> Vec<u8> {
        let ids = [&fromhex(&self.pid)[..], &fromhex(&self.sid)].concat();
        let who = [self.fph.as_bytes(), b"\0", self.fpm.as_bytes(), b"\0"].concat();
        [MEMBER.as_bytes(), b"\0", role.as_bytes(), b"\0", &[Channel::VER], &ids, &who, &xs.concat()].concat()
    }

    /// 接入方 → 宿主的那一段（116 字节）：拿 key 签名，xv 是临时公钥
    pub fn knock(&self, key: &DeviceKey, xv: &[u8]) -> Vec<u8> {
        [b"CR\x04", &[Channel::VER][..], &fromhex(&self.pid), xv, &key.sign(&self.signed("viewer", &[xv]))].concat()
    }

    /// 宿主回的那一段（100 字节）：是不是 host（公钥那一行，服务器说的）那台设备说的。是的话给出它的临时公钥 xh
    pub fn answered(&self, answer: &[u8], host: &str, xv: &[u8]) -> Option<Vec<u8>> {
        if answer.len() != 100 || answer[..4] != [b'C', b'R', 5, Channel::VER] {
            return None;
        }
        let (xh, sig) = answer[4..].split_at(32);
        let blob = pub_blob(host);
        let key = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, &blob[blob.len() - 32..]);
        key.verify(&self.signed("host", &[xv, xh]), sig).ok()?;
        Some(xh.to_vec())
    }
}

/// 只用一次的 X25519 密钥
pub struct Once {
    private: ring::agreement::EphemeralPrivateKey,
    pub public: Vec<u8>,
}

impl Once {
    pub fn new() -> Once {
        use ring::agreement::{EphemeralPrivateKey, X25519};
        let made = EphemeralPrivateKey::generate(&X25519, &ring::rand::SystemRandom::new());
        let private = made.unwrap_or_else(|e| panic!("造不出 X25519 的密钥：{e}"));
        let public = private.compute_public_key().unwrap_or_else(|e| panic!("算不出 X25519 的公钥：{e}")).as_ref().to_vec();
        Once { private, public }
    }

    /// 和对面的公钥算出来的 z
    pub fn agree(self, theirs: &[u8]) -> Vec<u8> {
        let theirs = ring::agreement::UnparsedPublicKey::new(&ring::agreement::X25519, theirs);
        ring::agreement::agree_ephemeral(self.private, &theirs, |z| z.to_vec()).unwrap_or_else(|e| panic!("对面的公钥不对：{e}"))
    }
}

/// 共享的链接（`cca-remote://share?…`）里的几样：服务器的地址、证书指纹、入口（`主机:端口`）、配对码、机器和 Team 的名字
pub struct ShareLink {
    pub url: String,
    pub pins: Vec<String>,
    pub alt: Vec<String>,
    pub code: String,
    pub machine: String,
    pub team: String,
}

/// 读一个共享的链接；不是的话 None
pub fn share_link(text: &str) -> Option<ShareLink> {
    let query = text.strip_prefix("cca-remote://share?")?;
    let value = |v: &str| {
        let (mut out, mut rest) = (Vec::new(), v.as_bytes());
        while let Some((b, tail)) = rest.split_first() {
            if *b == b'%' {
                let two = std::str::from_utf8(tail.get(..2)?).ok()?;
                out.push(u8::from_str_radix(two, 16).ok()?);
                rest = &tail[2..];
            } else {
                out.push(*b);
                rest = tail;
            }
        }
        String::from_utf8(out).ok()
    };
    let mut got: Vec<(&str, String)> = Vec::new();
    for part in query.split('&') {
        let (k, v) = part.split_once('=')?;
        got.push((k, value(v)?));
    }
    let all = |k: &str| got.iter().filter(|(x, _)| *x == k).map(|(_, v)| v.clone()).collect::<Vec<String>>();
    let one = |k: &str| all(k).into_iter().next();
    if one("v")? != "1" {
        return None;
    }
    Some(ShareLink {
        url: one("u")?,
        pins: all("p"),
        alt: one("a").map(|v| v.split(',').map(str::to_string).collect()).unwrap_or_default(),
        code: one("c")?,
        machine: one("n").unwrap_or_default(),
        team: one("t").unwrap_or_default(),
    })
}

/// 连数据端口时说的那一行（role：host / view / listen 用票据的编号和密钥，join 用令牌和控制连接那张票据的密钥），和该回的那一行
pub fn relay_line(role: &str, ident: &str, key: &[u8]) -> (Vec<u8>, Vec<u8>) {
    relay_line_with(role, ident, key, &token_hex(8))
}

/// 同 [`relay_line`]，cn（客户端出的 16 个十六进制字符）是给的
pub fn relay_line_with(role: &str, ident: &str, key: &[u8], cn: &str) -> (Vec<u8>, Vec<u8>) {
    let lead = if role == "join" { "j".to_string() } else { format!("c{role}") };
    let mac = b64url_nopad(&h(key, format!("{lead}{ident}{cn}").as_bytes()));
    let back = b64url_nopad(&h(key, format!("s{ident}{cn}").as_bytes()));
    (format!("CCA-RELAY/1 {role} {ident} {cn} {mac}\n").into_bytes(), format!("CCA-RELAY/1 OK {back}\n").into_bytes())
}

// ---------------------------------------------------------------- 入口（server/README.md「入口」）

/// 入口的那一行签的那一段开头的标签
pub const ENTRY: &str = "cca-entry-v1";

/// 入口的编号：公钥（Ed25519，32 个字节）的 SHA-256 的前 16 个十六进制字符。public 是登记到服务器上的写法：那 32 个字节的 base64
pub fn entry_id(public: &str) -> String {
    sha256_hex(&unb64(public))[..16].to_string()
}

/// 入口的那一行签的那一段：标签、Team 的编号、种类、入口的编号、设备的地址、时间、随机数，各项之间一个空格
pub fn entry_signed(team: &str, kind: &str, eid: &str, ip: &str, ts: &str, nonce: &str) -> Vec<u8> {
    format!("{ENTRY} {team} {kind} {eid} {ip} {ts} {nonce}").into_bytes()
}

/// 测试扮演入口时手里的那把密钥（Ed25519）
pub struct EntryKey(ring::signature::Ed25519KeyPair);

impl EntryKey {
    /// 新的一把
    pub fn new() -> EntryKey {
        let pair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&random(32));
        EntryKey(pair.unwrap_or_else(|e| panic!("造不出 Ed25519 的密钥：{e}")))
    }

    /// 公钥：32 个字节的 base64（登记到服务器上的就是它）
    pub fn public(&self) -> String {
        use ring::signature::KeyPair;
        b64(self.0.public_key().as_ref())
    }

    /// 入口的编号
    pub fn id(&self) -> String {
        entry_id(&self.public())
    }

    /// 入口对数据端口说的那一行（带结尾的换行）：种类 kind（pipe、ping）、设备的地址 ip、时间 ts（秒）、随机数 nonce（16 个十六进制
    /// 字符）；签名是 base64（`-`、`_` 的那一种，不带 `=`）。team 是签给哪个 Team 的
    pub fn line(&self, team: &str, kind: &str, ip: &str, ts: i64, nonce: &str) -> Vec<u8> {
        let eid = self.id();
        let sig = self.0.sign(&entry_signed(team, kind, &eid, ip, &ts.to_string(), nonce));
        format!("CCA-ENTRY/1 {kind} {eid} {ip} {ts} {nonce} {}\n", b64url_nopad(sig.as_ref())).into_bytes()
    }
}

/// 读入口说的那一行（不带结尾的换行），照登记的公钥验：对了是 (种类, 设备的地址, 时间, 随机数)；样子不对、不是这把公钥给这个 Team
/// 签的是 None
pub fn entry_open(line: &str, team: &str, public: &str) -> Option<(String, String, i64, String)> {
    let words: Vec<&str> = line.split(' ').collect();
    let [lead, kind, eid, ip, ts, nonce, sig] = words.as_slice() else { return None };
    if *lead != "CCA-ENTRY/1" || !matches!(*kind, "pipe" | "ping") || *eid != entry_id(public) {
        return None;
    }
    let sig = b64url_nopad_decode(sig).ok()?;
    let key = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, unb64(public));
    key.verify(&entry_signed(team, kind, eid, ip, ts, nonce), &sig).ok()?;
    Some((kind.to_string(), ip.to_string(), ts.parse().ok()?, nonce.to_string()))
}

// ---------------------------------------------------------------- Team（server/README.md「Team 的同步服务器」）

/// Team 的编号：根公钥（'ssh-ed25519 AAAA…' 里 base64 那一段解出来的字节）的 SHA-256 的前 32 个十六进制字符
pub fn team_id(root_pub: &str) -> String {
    sha256_hex(&pub_blob(root_pub))[..32].to_string()
}

/// 邀请里的那串随机数（32 个小写十六进制字符，解出来的 16 个字节当 HMAC 的密钥）派生出来的三样：加入时交给服务器的令牌、
/// 这台设备在 Team 里的编号、它那份配置的两把密钥（加密、认证）。不是那个样子是 Err（原来的 ValueError）
pub fn invite_parts(secret: &str) -> Result<(String, String, Keys), String> {
    if secret.chars().count() != 32 || !secret.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
        return Err("那串随机数要是 32 个小写十六进制字符".to_string());
    }
    let k = fromhex(secret);
    let root = h(&k, b"cca-team-key-v1");
    let token = hex(&h(&k, b"cca-team-token-v1")[..16]);
    let dev = hex(&h(&k, b"cca-team-dev-v1")[..8]);
    Ok((token, dev, (h(&root, b"enc"), h(&root, b"mac"))))
}

/// 设备加入时给自己的公钥（'ssh-ed25519 AAAA…' 那一行的前两段）算的认证码：HMAC(HMAC(k, "cca-team-pub-v1"), 那一行)，base64
pub fn team_pub_proof(secret: &str, public: &str) -> String {
    let key = h(&fromhex(secret), b"cca-team-pub-v1");
    b64(&h(&key, pub_line(public).as_bytes()))
}

/// 邀请链接：`cca-team1.<base64url(紧凑的 JSON)，不带 =>.<前面这一段的 SHA-256 的前 4 个十六进制字符>`。exp 是什么时候过期
/// （JSON 的数，可以没有），device 是管理员给这台设备起的名字（空的和没有一样：不写 d）
pub fn invite_encode(
    url: &str,
    pins: &[&str],
    root_pub: &str,
    secret: &str,
    name: &str,
    exp: Option<&Value>,
    device: Option<&str>,
) -> String {
    let parts: Vec<&str> = py::split(root_pub).collect();
    let Some(root) = parts.get(1) else { panic!("不是公钥的那一行（要“类型 base64 [备注]”）：{root_pub:?}") };
    let mut doc = obj! { "u" => url, "p" => pins.to_vec(), "r" => *root, "k" => secret, "n" => name };
    let fields = doc.as_obj_mut().expect("obj! 拼的是对象");
    if let Some(exp) = exp {
        fields.insert("e", exp);
    }
    if let Some(device) = device.filter(|d| !d.is_empty()) {
        fields.insert("d", device);
    }
    let head = format!("{TEAM_LINK}{}", b64url_nopad(doc.compact().as_bytes()));
    format!("{head}.{}", &sha256_hex(head.as_bytes())[..4])
}

/// 读邀请链接（中间的空白不算）：`{"u", "p", "r", "k", "n"[, "e"][, "d"]}`；不对是 Err（原来的 ValueError）
pub fn invite_decode(link: &str) -> Result<Value, String> {
    let s: String = link.chars().filter(|c| !py::isspace(*c)).collect();
    let (head, check) = s.rsplit_once('.').unwrap_or(("", &s));
    if !head.starts_with(TEAM_LINK) || &sha256_hex(head.as_bytes())[..4] != check {
        return Err("不是邀请链接，或者抄错了".to_string());
    }
    let raw = b64url_nopad_decode(&head[TEAM_LINK.len()..]).map_err(|e| format!("邀请链接里的 base64 解不开：{e}"))?;
    json::parse_bytes(&raw).map_err(|e| format!("邀请链接里的不是 JSON：{e}"))
}

/// 一台设备的配置的明文：紧凑的 JSON（UTF-8，非 ASCII 原样写），空格补齐到 1024 字节的整数倍
pub fn team_doc_plain(doc: &Value) -> Vec<u8> {
    pad(doc.compact().into_bytes(), 1024, b' ')
}

/// 封一台设备的配置：认证带着 Team 的编号、设备的编号、序号（十进制的数字）
pub fn team_doc_seal(keys: &Keys, tid: &str, dev: &str, seq: i64, doc: &Value) -> Value {
    seal(TEAM_DOC, keys, &[tid, dev, &seq.to_string()], &team_doc_plain(doc))
}

/// 认证过的配置；认证不过（别的设备的、别的序号的、改过的）是 None
pub fn team_doc_open(keys: &Keys, tid: &str, dev: &str, seq: i64, ct: &Value) -> Option<Value> {
    unseal(TEAM_DOC, keys, &[tid, dev, &seq.to_string()], ct).map(|pt| loads(&pt))
}

/// 根密钥签的那一段字节：标签、Team 的编号、设备的编号、序号各跟一个 \0，接着 nonce、密文、认证码（解出来的字节）
pub fn team_doc_signed(tid: &str, dev: &str, seq: i64, ct: &Value) -> Vec<u8> {
    let mut out = format!("{TEAM_DOC}\0{tid}\0{dev}\0{seq}\0").into_bytes();
    for k in ["n", "c", "t"] {
        out.extend_from_slice(&unb64(ct[k].str()));
    }
    out
}

/// `ssh-keygen -Y sign`：拿这把私钥（文件）给 data 签名，命名空间 ns；给的是 armored 的签名。ssh-keygen 只带着 PATH：
/// 不碰 ssh-agent，也不读真的 HOME。quiet：它在 stderr 上说的不要（不然原样说出来）
pub fn ssh_sign(keyfile: &Path, ns: &str, data: &[u8], quiet: bool) -> io::Result<Vec<u8>> {
    let mut cmd = Cmd::new("ssh-keygen");
    cmd.args(["-Y", "sign", "-q", "-n", ns, "-f"]).arg(keyfile).pass_env(&["PATH"]).input(data);
    cmd.stderr(if quiet { Stdio::Null } else { Stdio::Inherit });
    let out = cmd.output()?;
    if !out.status.success() {
        return Err(io::Error::other(format!("ssh-keygen -Y sign（{}）没成：{}", keyfile.display(), out.status)));
    }
    Ok(out.stdout)
}

/// `ssh-keygen -Y verify`：sig（armored 的签名）是不是这把公钥（'ssh-ed25519 AAAA…'）在命名空间 ns 里给 data 签的
/// （allowed_signers 里只有它）
pub fn ssh_verify(public: &str, ns: &str, data: &[u8], sig: &[u8]) -> bool {
    let dir = TempDir::new("cca-spec-sig-");
    crate::fsx::write(dir.join("signers"), format!("{ns} {}\n", pub_line(public)));
    crate::fsx::write(dir.join("sig"), sig);
    let mut cmd = Cmd::new("ssh-keygen");
    cmd.args(["-Y", "verify", "-f"]).arg(dir.join("signers")).args(["-I", ns, "-n", ns, "-s"]).arg(dir.join("sig"));
    cmd.pass_env(&["PATH"]).input(data).stdout(Stdio::Null).stderr(Stdio::Null);
    cmd.output().unwrap_or_else(|e| panic!("{e}")).status.success()
}

/// 根密钥（私钥文件）签名，命名空间 cca-team；传的是 armored 签名的 base64。签不了就 panic
pub fn team_doc_sign(rootkey: impl AsRef<Path>, tid: &str, dev: &str, seq: i64, ct: &Value) -> String {
    let sig = ssh_sign(rootkey.as_ref(), "cca-team", &team_doc_signed(tid, dev, seq, ct), true).unwrap_or_else(|e| panic!("{e}"));
    b64(&sig)
}

/// 是不是这把根公钥签的（`ssh-keygen -Y verify`；allowed_signers 里只有它）
pub fn team_doc_verify(root_pub: &str, tid: &str, dev: &str, seq: i64, ct: &Value, sig: &str) -> bool {
    ssh_verify(root_pub, "cca-team", &team_doc_signed(tid, dev, seq, ct), &unb64(sig))
}

/// 管理员名单的文字：`{"v": 1, "team", "epoch", "admins": [{"pub", "name"}…]}`，紧凑的 JSON（非 ASCII 原样写）
pub fn team_admins_text(tid: &str, epoch: i64, admins: &[(&str, &str)]) -> String {
    let rows: Vec<Value> = admins.iter().map(|(p, n)| crate::obj! { "pub" => pub_line(p), "name" => *n }).collect();
    crate::obj! { "v" => 1, "team" => tid, "epoch" => epoch, "admins" => Value::List(rows) }.compact()
}

/// 根密钥给名单签名（命名空间 cca-team，签的是 `"cca-team-admins-v1\0"` 接着名单的文字）：armored 签名的 base64
pub fn team_admins_sign(rootkey: impl AsRef<Path>, list: &str) -> String {
    let data = [format!("{TEAM_ADMINS}\0").as_bytes(), list.as_bytes()].concat();
    b64(&ssh_sign(rootkey.as_ref(), "cca-team", &data, true).unwrap_or_else(|e| panic!("{e}")))
}

/// 名单是不是这把根公钥签的
pub fn team_admins_verify(root_pub: &str, list: &str, sig: &str) -> bool {
    let data = [format!("{TEAM_ADMINS}\0").as_bytes(), list.as_bytes()].concat();
    ssh_verify(root_pub, "cca-team", &data, &unb64(sig))
}

/// 共用的状态的两把密钥：root = HMAC(管理员密钥（64 个十六进制字符解出来的 32 个字节）, "cca-team-astate-v1")，再各 HMAC 一次 enc、mac
pub fn astate_keys(akey: &str) -> Keys {
    let root = h(&fromhex(akey), TEAM_ASTATE.as_bytes());
    (h(&root, b"enc"), h(&root, b"mac"))
}

/// 封共用的状态：明文是紧凑的 JSON，空格补齐到 1024 字节的整数倍；认证带着 Team 的编号、版本号（十进制）
pub fn astate_seal(keys: &Keys, tid: &str, rev: i64, doc: &Value) -> Value {
    seal(TEAM_ASTATE, keys, &[tid, &rev.to_string()], &pad(doc.compact().into_bytes(), 1024, b' '))
}

/// 认证过的共用的状态；认证不过（别的 Team、别的版本号、改过的、密钥换了）是 None
pub fn astate_open(keys: &Keys, tid: &str, rev: i64, ct: &Value) -> Option<Value> {
    unseal(TEAM_ASTATE, keys, &[tid, &rev.to_string()], ct).map(|pt| loads(&pt))
}

/// 签过名的请求的 body：extra（put / get 这些）后面接上 v、op、key（签名的那把密钥的指纹）、ts、nonce——extra 里已经有的键
/// 留在原来的位置、换成这里的值（`dict(extra, v=1, …)`）；紧凑的 JSON，非 ASCII 转义
pub fn post_body(extra: &Value, op: &str, key_fp: &str, ts: f64, nonce: &str) -> Vec<u8> {
    let mut body = extra.obj().clone();
    body.insert("v", 1);
    body.insert("op", op);
    body.insert("key", key_fp);
    body.insert("ts", ts);
    body.insert("nonce", nonce);
    json::dumps(&Value::Obj(body), &Style { compact: true, ..Style::default() }).into_bytes()
}

/// 用 keyfile（设备在 Team 里的密钥，或者管理员的根密钥）签名，向 127.0.0.1:port 的测试服务器发 op 请求（extra 是 put / get 这些）；
/// 限流（429 `rate`）时等 2 秒再试，一共试 6 次；别的 429（`busy`、`shares` 这些）是回答，不再试。回 (状态码, JSON)；空的回应当成 `{}`。服务器的证书不验（测试证书是现造的自签证书）。
/// 连不上、签不了名、回的不是 JSON 是 Err
pub fn try_post(keyfile: impl AsRef<Path>, port: u16, op: &str, extra: &Value) -> io::Result<(u16, Value)> {
    // 每台设备每 2 秒一个请求，攒得下 30 个
    post_retrying(keyfile.as_ref(), port, op, extra, Duration::from_secs(2))
}

/// [`try_post`] 的本体；pause 是 429 之后等多久（单元测试里调短）
fn post_retrying(keyfile: &Path, port: u16, op: &str, extra: &Value, pause: Duration) -> io::Result<(u16, Value)> {
    let mut pubfile = keyfile.as_os_str().to_os_string();
    pubfile.push(".pub");
    let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let raw = post_body(extra, op, &fp_of(&pubfile), ts, &token_hex(16));
    let sig = ssh_sign(keyfile, "cca-presence", &raw, false)?;
    let request = http::Request::new("POST", &format!("https://127.0.0.1:{port}/v1/{op}"))
        .header("Content-Type", "application/json")
        .header("X-Cca-Sig", &b64(&sig))
        .body(raw)
        .tls(tls::Client::insecure())
        .timeout(Duration::from_secs(10));
    let mut tries = 0;
    loop {
        let reply = request.send()?;
        let body: &[u8] = if reply.body.is_empty() { b"{}" } else { &reply.body };
        let j = json::parse_bytes(body).map_err(|e| {
            io::Error::new(io::ErrorKind::InvalidData, format!("{op}：服务器回的（{}）不是 JSON：{e}", reply.status))
        })?;
        tries += 1;
        if reply.status != 429 || j.get("error").and_then(Value::as_str) != Some("rate") || tries == 6 {
            return Ok((reply.status, j));
        }
        std::thread::sleep(pause);
    }
}

/// 同 [`try_post`]；连不上、签不了名、回的不是 JSON 就 panic（原来是抛异常）
pub fn post(keyfile: impl AsRef<Path>, port: u16, op: &str, extra: &Value) -> (u16, Value) {
    try_post(keyfile, port, op, extra).unwrap_or_else(|e| panic!("{e}"))
}

/// 账号在授权网关那里的编号：Team 的随机数（解出来的字节）对「工具、邮箱（小写）」算 HMAC，前 16 个字节
pub fn browser_pid(salt: &str, tool: &str, email: &str) -> String {
    hex(&h(&fromhex(salt), format!("cca-browser-pid-v1\0{tool}\0{}", email.to_lowercase()).as_bytes())[..16])
}

/// 掺进浏览器配置原文里的盐：Team 的随机数对账号的编号算 HMAC，前 16 个字节
pub fn identity_salt(salt: &str, pid: &str) -> String {
    hex(&h(&fromhex(salt), format!("cca-identity-salt-v1\0{pid}").as_bytes())[..16])
}

/// CCA-Chromium 打开以前做的那几步：`cca-identity.json` 里 `fixed` 那段文字的 SHA-256 就是授权里写的，授权是网关（gateway：公钥那一行）签的。
/// 对得上给出 `fixed` 里的配置，对不上说差在哪
pub fn identity_open(doc: &Value, gateway: &str) -> Result<Value, &'static str> {
    let fixed = doc["fixed"].as_str().ok_or("没有 fixed")?;
    let l = doc.get("license").ok_or("没有授权")?;
    if l["v"].i64() != 1 {
        return Err("不认识的版本");
    }
    if sha256_hex(fixed.as_bytes()) != l["cfg"].str() {
        return Err("配置对不上");
    }
    let text = format!("{IDENTITY}\0{}\0{}\0{}\0{}", l["tid"].str(), l["pid"].str(), l["cfg"].str(), l["iat"].i64());
    let blob = pub_blob(gateway);
    let key = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, &blob[blob.len() - 32..]);
    key.verify(text.as_bytes(), &unb64(l["sig"].str())).map_err(|_| "不是网关签的")?;
    Ok(loads(fixed.as_bytes()))
}

#[cfg(test)]
mod vectors;
