//! `CCA-Chromium` 指纹身份与目录引擎（对齐 `cca-browser` 的 `catalog.py`、`consistency.py`、`launcher.py`、`backup_transfer.py`）：
//! - 按需读取内置的 `fingerprint_catalog.json`（M1~M6 Apple Silicon 硬件档位、macOS 15/26/27 系统版本池、主流 Chrome 四段版本权重池），
//!   并无损合并 `~/.cca/kernels/cca-chromium/fingerprint_catalog.json` 热更新目录（不在启动路径上加载）。
//! - 新建账号资料（或旧资料首次升级）时在 `browser.json` 固定 `fingerprint`（`seed` + Apple Silicon 硬件档位；默认不注入破坏标准
//!   Web API 确定性行为的 Canvas / Audio / DOMRect / 字体噪声，启用干净隔离的 `anti_tamper_mode`），改别名、换节点、本机备份恢复
//!   和跨 Mac 导出导入都跟着这份资料走。
//! - 每次冷启动 `CCA-Chromium` 前写 `<chrome>/cca-identity.json`（`0600`）：0ms C++ 单例读取，自动对齐账号出口的公网 IP（WebRTC）、
//!   确定性城市级经纬度偏移与原生标题栏账号标识；仅在开启「时区跟出口」且拿到有效出口时区时才一并对齐时区与出口国家语言，关闭时不强行
//!   改写浏览器语言。
//! - 内核版本升级或回滚时（`<chrome>/cca-kernel-state.json`）只清理编译好的着色器与 V8 字节码缓存，100% 保留 Cookie、Local Storage、
//!   IndexedDB 和书签，并按 `follow_kernel` 对齐跨大版本的 `brand_version`。

use crate::core::base::CCA_HOME;
use crate::core::model::{adir, name_of};
use crate::core::tool::t;
use crate::py::fail::R;
use crate::py::fs::{self, load_quiet, save_json};
use crate::py::obj::{Dict, List, V};
use crate::py::time::time;
use crate::py::{json, path, rand};
use crate::{dict, re};
use std::cell::{OnceCell, RefCell};
use std::os::unix::fs::MetadataExt;

const BUILTIN_CATALOG_JSON: &str = include_str!("fingerprint_catalog.json");

/// 默认指纹策略版本：`2` 起采用不破坏标准 Web API 行为的干净隔离配置（默认开启 `anti_tamper_mode`，关闭 Canvas / Audio / DOMRect / 字体噪声）
pub const FINGERPRINT_POLICY_VERSION: i64 = 2;

/// 内核升级/切换时清理的二进制编译缓存目录（保留所有登录态和站点存储）
const KERNEL_UPGRADE_SCRUB_CACHE_DIRS: &[&str] =
    &["Code Cache", "GPUCache", "DawnGraphiteCache", "DawnWebGPUCache", "GrShaderCache", "ShaderCache", "GraphiteDawnCache"];

/// 与 `cca-chromium` C++ 内核 `cca::SplitMix64` 及 `cca-browser` `consistency.splitmix64` 完全一致的无状态确定性 PRNG
pub fn splitmix64(seed: u64, stream: u64) -> u64 {
    let mut z = seed.wrapping_add(stream.wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 生成 `100_000_000..=2_147_483_647` 范围内的随机种子
pub fn generate_seed() -> i64 {
    let b = rand::urandom(8);
    let raw = u64::from_le_bytes(b.try_into().expect("8 字节"));
    let span = 2_147_483_647u64 - 100_000_000u64 + 1;
    (100_000_000u64 + (raw % span)) as i64
}

pub fn extract_major(ver: &str) -> String {
    let s = ver.trim().trim_start_matches(['v', 'V']);
    let head = s.split('.').next().unwrap_or("");
    if !head.is_empty() && head.bytes().all(|b| b.is_ascii_digit()) {
        head.to_string()
    } else {
        String::new()
    }
}

fn ver_tuple(s: &str) -> Vec<u64> {
    re!(r"\d+").findall(s).into_iter().filter_map(|tok| tok.parse::<u64>().ok()).collect()
}

fn builtin_catalog() -> Dict {
    thread_local! {
        static BUILTIN: OnceCell<Dict> = const { OnceCell::new() };
    }
    BUILTIN.with(|c| {
        c.get_or_init(|| {
            json::loads(BUILTIN_CATALOG_JSON)
                .ok()
                .and_then(|v| v.as_dict())
                .expect("内置 fingerprint_catalog.json 必须是合法 JSON 对象")
        })
        .copy()
    })
}

pub fn catalog_override_path() -> String {
    path::join_all(&[&CCA_HOME, "kernels", "cca-chromium", "fingerprint_catalog.json"])
}

/// 热更新的那一份的改动时间、大小：没有是 None
type Stamp = Option<(i64, i64, u64)>;

/// 加载当前生效的指纹目录：内置基线 + 热更新的 `kernels/cca-chromium/fingerprint_catalog.json` 无损合并。一个账号一个账号地看时
/// （`_gui state`）要好几次：文件没动过就用上次拼好的
pub fn load_effective_catalog() -> Dict {
    thread_local! {
        static LAST: RefCell<Option<(Stamp, Dict)>> = const { RefCell::new(None) };
    }
    let over_path = catalog_override_path();
    let stamp: Stamp = std::fs::metadata(&over_path).ok().map(|m| (m.mtime(), m.mtime_nsec(), m.len()));
    if let Some(d) = LAST.with(|c| c.borrow().as_ref().filter(|(s, _)| *s == stamp).map(|(_, d)| d.copy())) {
        return d;
    }
    let base = builtin_catalog();
    let got = match load_quiet(&over_path).and_then(|v| v.as_dict()) {
        Some(inc) => merge_catalogs(&base, &inc),
        None => base,
    };
    LAST.with(|c| *c.borrow_mut() = Some((stamp, got.copy())));
    got
}

fn merge_catalogs(base: &Dict, inc: &Dict) -> Dict {
    let out = base.copy();
    // 1. OS 版本池求并集并按版本号排序
    if let (Some(b_os), Some(i_os)) = (base.dict("os_versions"), inc.dict("os_versions")) {
        let merged_os = b_os.copy();
        for plat in ["macos", "windows", "linux"] {
            let mut set: Vec<String> = b_os
                .list(plat)
                .map(|l| l.items().into_iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default();
            if let Some(il) = i_os.list(plat) {
                for item in il.items() {
                    if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        if !set.iter().any(|x| x == s) {
                            set.push(s.to_string());
                        }
                    }
                }
            }
            set.sort_by_key(|v| ver_tuple(v));
            merged_os.set(plat, V::List(List::from_vec(set.into_iter().map(V::from).collect())));
        }
        out.set("os_versions", merged_os);
    }
    // 2. 硬件档位按 id 覆盖/追加
    if let Some(i_tiers) = inc.list("hardware_tiers") {
        let mut tiers: Vec<Dict> =
            base.list("hardware_tiers").map(|l| l.items().into_iter().filter_map(|v| v.as_dict()).collect()).unwrap_or_default();
        for item in i_tiers.items() {
            let Some(d) = item.as_dict() else { continue };
            let Some(id) = d.str("id").filter(|s| !s.is_empty()) else { continue };
            if let Some(slot) = tiers.iter_mut().find(|t| t.str("id").as_deref() == Some(&*id)) {
                // 那一份可能还不认得这一项（cca-browser 的目录以前没有）：留着内置的
                if let Some(min) = slot.str("min_os").filter(|_| !d.has("min_os")) {
                    d.set("min_os", &*min);
                }
                *slot = d;
            } else {
                tiers.push(d);
            }
        }
        if !tiers.is_empty() {
            out.set("hardware_tiers", V::List(List::from_vec(tiers.into_iter().map(V::Dict).collect())));
        }
    }
    // 3. 浏览器四段版本池按大版本号合并
    if let Some(i_bv) = inc.dict("browser_versions") {
        let merged_bv = base.dict("browser_versions").map(|d| d.copy()).unwrap_or_default();
        for (maj, entries) in i_bv.items() {
            if entries.as_list().is_some_and(|l| !l.is_empty()) {
                merged_bv.set(maj, entries);
            }
        }
        out.set("browser_versions", merged_bv);
    }
    if let Some(cv) = inc.str("catalog_version").filter(|s| !s.is_empty()) {
        let bv = base.str("catalog_version").unwrap_or_default();
        if ver_tuple(&cv) >= ver_tuple(&bv) {
            out.set("catalog_version", &*cv);
        }
    }
    out
}

fn infer_mac_menu_bar(width: i64, height: i64) -> i64 {
    if matches!((width, height), (1470, 956) | (1512, 982) | (1710, 1112) | (1728, 1117)) {
        return 38;
    }
    if width >= 1450 && height > 0 {
        let ratio = width as f64 / height as f64;
        if (1.53..=1.555).contains(&ratio) {
            return 38;
        }
    }
    25
}

fn clamp_w3c_device_memory(val: i64) -> i64 {
    if val <= 4 {
        4
    } else {
        8
    }
}

/// 按权重随机抽取一个 macOS Apple Silicon 硬件档位，生成账号固定的 `fingerprint` 配置（写进 `browser.json`）
pub fn sample_apple_silicon_fingerprint() -> Dict {
    let cat = load_effective_catalog();
    let mut tiers: Vec<Dict> = cat
        .list("hardware_tiers")
        .map(|l| {
            l.items()
                .into_iter()
                .filter_map(|v| v.as_dict())
                .filter(|d| d.str("os").as_deref().unwrap_or("macos") == "macos")
                .collect()
        })
        .unwrap_or_default();

    let seed = generate_seed();
    let chosen = if tiers.is_empty() {
        dict! {
            "id" => "apple-m4-mbp14",
            "chip" => "Apple M4",
            "hardware_concurrency" => 10,
            "device_memory" => 8,
            "device_scale_factor" => 2.0,
            "screen_width" => 1512,
            "screen_height" => 982,
            "menu_bar_height" => 38,
            "color_depth" => 30,
            "webgl_vendor" => "Google Inc. (Apple)",
            "webgl_renderer" => "ANGLE (Apple, ANGLE Metal Renderer: Apple M4, Unspecified Version)",
            "webgpu_vendor" => "apple",
            "webgpu_architecture" => "metal-3",
        }
    } else {
        let weights: Vec<u64> =
            tiers.iter().map(|t| t.get("weight").and_then(|w| w.as_int()).unwrap_or(10).max(1) as u64).collect();
        let total: u64 = weights.iter().sum();
        let draw = u64::from_le_bytes(rand::urandom(8).try_into().expect("8 字节")) % total.max(1);
        let mut acc = 0u64;
        let mut idx = tiers.len() - 1;
        for (i, w) in weights.iter().enumerate() {
            acc += *w;
            if draw < acc {
                idx = i;
                break;
            }
        }
        tiers.swap_remove(idx)
    };

    let os = draw_os_version(&chosen, seed as u64);
    let quotas: Vec<i64> = cat
        .list("storage_quotas_gb")
        .map(|l| l.items().into_iter().filter_map(|q| q.as_int()).filter(|q| *q >= 64).collect())
        .filter(|v: &Vec<i64>| !v.is_empty())
        .unwrap_or_else(|| vec![256, 512, 1024, 2048]);
    let q_idx = (splitmix64(seed as u64, 0x202) as usize) % quotas.len();
    let sw = chosen.get("screen_width").and_then(|v| v.as_int()).unwrap_or(1512);
    let sh = chosen.get("screen_height").and_then(|v| v.as_int()).unwrap_or(982);
    let mb = chosen.get("menu_bar_height").and_then(|v| v.as_int()).unwrap_or_else(|| infer_mac_menu_bar(sw, sh));

    dict! {
        "fp_v" => FINGERPRINT_POLICY_VERSION,
        "seed" => seed,
        "os" => "macos",
        "os_version" => os.as_str(), // 这个机型装得上的里面挑的，从此不变
        "brand" => "Chrome",
        "brand_version" => "",
        "hardware_tier_id" => chosen.str("id").unwrap_or_default().as_ref(),
        "chip" => chosen.str("chip").unwrap_or_else(|| "Apple M4".into()).as_ref(),
        "hardware_concurrency" => chosen.get("hardware_concurrency").and_then(|v| v.as_int()).unwrap_or(10),
        "device_memory" => clamp_w3c_device_memory(chosen.get("device_memory").and_then(|v| v.as_int()).unwrap_or(8)),
        "device_scale_factor" => chosen.get("device_scale_factor").and_then(|v| v.as_num()).unwrap_or(2.0),
        "storage_quota_gb" => quotas[q_idx],
        "screen_width" => sw,
        "screen_height" => sh,
        "menu_bar_height" => mb,
        "color_depth" => chosen.get("color_depth").and_then(|v| v.as_int()).unwrap_or(30),
        "webgl_vendor" => chosen.str("webgl_vendor").unwrap_or_else(|| "Google Inc. (Apple)".into()).as_ref(),
        "webgl_renderer" => chosen
            .str("webgl_renderer")
            .unwrap_or_else(|| "ANGLE (Apple, ANGLE Metal Renderer: Apple M4, Unspecified Version)".into())
            .as_ref(),
        "webgpu_vendor" => chosen.str("webgpu_vendor").unwrap_or_else(|| "apple".into()).as_ref(),
        "webgpu_architecture" => chosen.str("webgpu_architecture").unwrap_or_else(|| "metal-3".into()).as_ref(),
        "canvas_noise" => false,
        "audio_noise" => false,
        "client_rects_noise" => false,
        "fonts_noise" => false,
        "webgl_spoof" => true,
        "anti_tamper_mode" => true,
        "version_policy" => "follow_kernel",
    }
}

/// 把一档硬件写进指纹（给账号指定机型：config.rs 的 fresh、set）；种子、存储、系统的版本这些别的不动
pub fn apply_tier(fp: &Dict, tier: &Dict) {
    if let Some(id) = tier.str("id") {
        fp.set("hardware_tier_id", &*id);
    }
    for k in ["chip", "webgl_vendor", "webgl_renderer", "webgpu_vendor", "webgpu_architecture"] {
        if let Some(v) = tier.str(k).filter(|s| !s.trim().is_empty()) {
            fp.set(k, &*v);
        }
    }
    for k in ["hardware_concurrency", "screen_width", "screen_height", "menu_bar_height", "color_depth"] {
        if let Some(n) = tier.get(k).and_then(|v| v.as_int()) {
            fp.set(k, n);
        }
    }
    if let Some(n) = tier.get("device_scale_factor").and_then(|v| v.as_num()) {
        fp.set("device_scale_factor", n);
    }
    if let Some(n) = tier.get("device_memory").and_then(|v| v.as_int()) {
        fp.set("device_memory", clamp_w3c_device_memory(n));
    }
}

/// 旧版（`fp_v < 2`，没写的算 1）的默认噪声配置就地升级为干净隔离策略；种子、机型不动。配置的同步打包、比较以前也照它规整（config.rs）
pub fn upgrade_policy(fp: &Dict) {
    if fp.get("fp_v").and_then(|v| v.as_int()).unwrap_or(1) >= FINGERPRINT_POLICY_VERSION {
        return;
    }
    fp.set("fp_v", FINGERPRINT_POLICY_VERSION);
    for k in ["canvas_noise", "audio_noise", "client_rects_noise", "fonts_noise"] {
        fp.set(k, false);
    }
    fp.set("anti_tamper_mode", true);
}

/// 校验导入或磁盘上已有的 `fingerprint` 字典：有效就保留（补齐缺省值，并将旧版 `fp_v < 2` 的默认噪声配置升级为干净隔离策略），无效返回 None
pub fn valid_fingerprint(d: &Dict) -> Option<Dict> {
    let seed = d.get("seed").and_then(|v| v.as_int()).filter(|s| *s > 0)?;
    let d = d.copy();
    upgrade_policy(&d);
    let out = sample_apple_silicon_fingerprint();
    out.set("os_version", ""); // 原来没写定的还是没写定：补上的是新抽的那一份的，和这份配置没关系
    for (k, v) in d.items() {
        out.set(k, v);
    }
    out.set("seed", seed);
    let mem = out.get("device_memory").and_then(|v| v.as_int()).unwrap_or(8);
    out.set("device_memory", clamp_w3c_device_memory(mem));
    Some(out)
}

/// 从记录里给给人看的硬件摘要（如 `"Apple M4"`）
pub fn chip_of(rec: &Dict) -> Option<String> {
    let fp = rec.dict("fingerprint")?;
    if let Some(c) = fp.str("chip").filter(|s| !s.trim().is_empty()) {
        return Some(c.trim().to_string());
    }
    let rend = fp.str("webgl_renderer").unwrap_or_default();
    re!(r"ANGLE Metal Renderer:\s*([^,)]+)").search(&rend).map(|m| m.g(1).trim().to_string())
}

/// 目录里一种系统的各个版本（`X.Y.Z`，旧的在前）
pub fn os_pool(os_name: &str) -> Vec<String> {
    let plat = if matches!(os_name, "windows" | "linux") { os_name } else { "macos" };
    load_effective_catalog()
        .dict("os_versions")
        .and_then(|d| d.list(plat).or_else(|| d.list("macos")))
        .map(|l| l.items().into_iter().filter_map(|v| v.as_str().map(String::from)).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

/// 按种子确定性挑选 macOS 真实系统版本号（`X.Y.Z`，对齐 UA-CH `platformVersion`）：不看机型，写定、核对在 [`os_version_of`]
pub fn select_deterministic_os_version(os_name: &str, seed: u64) -> String {
    let pool = os_pool(os_name);
    if pool.is_empty() {
        return "15.7.2".to_string();
    }
    let idx = (splitmix64(seed, 0x302) as usize) % pool.len();
    pool[idx].clone()
}

/// 比版本用的三段（`26.3` 和 `26.3.0` 一样）
fn ver3(s: &str) -> [u64; 3] {
    let t = ver_tuple(s);
    std::array::from_fn(|i| t.get(i).copied().unwrap_or(0))
}

/// 一个机型最早能装哪一版 macOS（Mac 装不了比出厂时更旧的系统）：目录里那一档写着的（`min_os`，照各机型出厂带的）；没写的照芯片是第几代推，
/// M3 及以前的目录里的都装得上，是空的
fn min_os(tier: Option<&Dict>, chip: &str) -> String {
    if let Some(v) = tier.and_then(|t| t.str("min_os")).filter(|s| !s.trim().is_empty()) {
        return v.trim().to_string();
    }
    let gen = re!(r"\bM(\d+)").search(chip).and_then(|m| m.g(1).parse::<u64>().ok()).unwrap_or(0);
    match gen {
        0..=3 => String::new(),
        4 => "15.0.0".into(),
        // M5 是 macOS 26 那一年的，M6 是 27：再往后照一年一代推
        n => format!("{}.0.0", n + 21),
    }
}

/// 目录里 macOS 的这一档（`hardware_tier_id`）
fn tier_of(id: &str) -> Option<Dict> {
    let all = load_effective_catalog().list("hardware_tiers")?;
    all.items().into_iter().filter_map(|v| v.as_dict()).find(|d| d.str("id").as_deref() == Some(id))
}

/// 目录里这一档机型装得上的 macOS，旧的在前。一个都装不上的（目录比机型旧）给最新的那一个
pub fn os_versions_for(tier: &Dict) -> Vec<String> {
    let pool = os_pool("macos");
    let min = ver3(&min_os(Some(tier), &tier.str("chip").unwrap_or_default()));
    let at = pool.iter().position(|v| ver3(v) >= min).unwrap_or(pool.len().saturating_sub(1));
    pool.get(at..).unwrap_or_default().to_vec()
}

/// 新抽一份配置时写定的系统：按种子在这个机型装得上的里面挑
pub fn draw_os_version(tier: &Dict, seed: u64) -> String {
    let pool = os_versions_for(tier);
    pool.get((splitmix64(seed, 0x302) as usize) % pool.len().max(1)).cloned().unwrap_or_default()
}

/// 这份配置的机型装得上的 macOS，旧的在前（目录里没有这个机型的照芯片推）
pub fn os_versions_of(fp: &Dict) -> Vec<String> {
    let tier = fp.str("hardware_tier_id").filter(|s| !s.is_empty()).and_then(|id| tier_of(&id));
    os_versions_for(&tier.unwrap_or_else(|| dict! { "chip" => &*fp.str("chip").unwrap_or_default() }))
}

/// 这几版里和人写的是同一版的（`26.3` 就是 `26.3.0`）
pub fn find_os_version(list: &[String], want: &str) -> Option<String> {
    let ok = re!(r"^\d{1,3}(\.\d{1,3}){0,2}$").matches(want);
    list.iter().find(|v| ok && ver3(v) == ver3(want)).cloned()
}

/// 这份配置对网站报的系统版本。写定了的就是它，没写定的照种子挑；这个机型装不上的（4.1.0-beta.5 及以前挑的时候不看机型，`M6` 的 Mac
/// 会报成 macOS 15）换成它装得上的最早的一版：各台设备的目录更新有早有晚，再照种子挑一次的话会不一样
pub fn os_version_of(fp: &Dict) -> String {
    let os = fp.str("os").map_or("macos".to_string(), |s| s.to_ascii_lowercase());
    let seed = fp.get("seed").and_then(|v| v.as_int()).filter(|s| *s > 0).unwrap_or(123_456_789);
    let said = fp.str("os_version").map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let ver = said.unwrap_or_else(|| select_deterministic_os_version(&os, seed as u64));
    if matches!(os.as_str(), "windows" | "linux") {
        return ver;
    }
    let tier = fp.str("hardware_tier_id").filter(|s| !s.is_empty()).and_then(|id| tier_of(&id));
    let min = min_os(tier.as_ref(), &fp.str("chip").unwrap_or_default());
    if ver3(&ver) >= ver3(&min) {
        return ver;
    }
    let pool = os_pool(&os);
    pool.iter().find(|v| ver3(v) >= ver3(&min)).or(pool.last()).cloned().unwrap_or(ver)
}

/// 打开浏览器时把系统的版本写定（以前建的记录里是空的，每次现算）：目录里加了新的版本以后，算出来的会变，网站看到的就像是系统一会儿新一会儿旧。
/// 改了返回 true
pub fn settle_os_version(fp: &Dict) -> bool {
    let empty = fp.str("os_version").is_none_or(|s| s.trim().is_empty());
    if empty {
        fp.set("os_version", os_version_of(fp));
    }
    empty
}

/// 按种子和 Google 放量权重确定性挑选同主版本的 Chrome 四段真实版本号；目录未收录该主版本时返回空串交由 C++ 内核回退
pub fn select_deterministic_browser_version(kernel_cr_ver: &str, seed: u64) -> String {
    let maj = extract_major(kernel_cr_ver);
    if maj.is_empty() {
        return String::new();
    }
    let cat = load_effective_catalog();
    let pool: Vec<(String, u64)> = cat
        .dict("browser_versions")
        .and_then(|d| d.list(&maj))
        .map(|l| {
            l.items()
                .into_iter()
                .filter_map(|item| {
                    if let Some(s) = item.as_str() {
                        Some((s.trim().to_string(), 10u64))
                    } else if let Some(d) = item.as_dict() {
                        let v = d.str("version")?.trim().to_string();
                        let w = d.get("weight").and_then(|x| x.as_int()).unwrap_or(10).max(1) as u64;
                        Some((v, w))
                    } else {
                        None
                    }
                })
                .filter(|(v, _)| extract_major(v) == maj && v.split('.').count() == 4)
                .collect()
        })
        .unwrap_or_default();
    if pool.is_empty() {
        return String::new();
    }
    let total: u64 = pool.iter().map(|(_, w)| *w).sum();
    if total == 0 {
        return pool[0].0.clone();
    }
    let draw = splitmix64(seed, 0x305) % total;
    let mut acc = 0u64;
    for (ver, w) in &pool {
        acc += *w;
        if draw < acc {
            return ver.clone();
        }
    }
    pool.last().expect("非空").0.clone()
}

/// 内核跨大版本升级时对齐 `brand_version`（遵循 `follow_kernel` 策略，防止老主版本号穿帮）
pub fn reconcile_fingerprint_for_kernel_version(fp: &Dict, kernel_cr_ver: &str) -> bool {
    let ker_major = extract_major(kernel_cr_ver);
    if ker_major.is_empty() {
        return false;
    }
    if fp.str("version_policy").as_deref() == Some("locked") {
        return false;
    }
    let mut changed = false;
    if let Some(bv) = fp.str("brand_version").filter(|s| !s.trim().is_empty()) {
        let bv_major = extract_major(&bv);
        if !bv_major.is_empty() && bv_major != ker_major {
            fp.set("brand_version", "");
            changed = true;
        }
    }
    changed
}

fn scrub_cache_dirs_recursive(dir: &str) -> u64 {
    let mut scrubbed = 0u64;
    let Ok(names) = fs::listdir_sorted(dir) else { return 0 };
    for name in names {
        let p = path::join(dir, &name);
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        if !m.file_type().is_dir() {
            continue;
        }
        if KERNEL_UPGRADE_SCRUB_CACHE_DIRS.contains(&name.as_str()) {
            scrubbed += dir_bytes(&p);
            let _ = fs::rmtree(&p);
        } else {
            scrubbed += scrub_cache_dirs_recursive(&p);
        }
    }
    scrubbed
}

fn dir_bytes(dir: &str) -> u64 {
    let mut sum = 0u64;
    let Ok(names) = fs::listdir_sorted(dir) else { return 0 };
    for name in names {
        let p = path::join(dir, &name);
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        if m.file_type().is_dir() {
            sum += dir_bytes(&p);
        } else if m.file_type().is_file() {
            sum += m.len();
        }
    }
    sum
}

/// 跟踪 `<profile_dir>/cca-kernel-state.json`：内核版本或类型切换时仅清理着色器与 V8 字节码缓存，100% 保留登录状态与存储
pub fn reconcile_profile_dir_on_kernel_change(
    profile_dir: &str,
    kernel_id: &str,
    kernel_version: &str,
    chromium_version: &str,
) -> R<bool> {
    fs::makedirs_mode(profile_dir, 0o700)?;
    let state_file = path::join(profile_dir, super::KERNEL_STATE);
    let old = load_quiet(&state_file).and_then(|v| v.as_dict());
    let prev_id = old.as_ref().and_then(|d| d.str("kernel_id")).map(|s| s.to_string()).unwrap_or_default();
    let prev_ver = old.as_ref().and_then(|d| d.str("kernel_version")).map(|s| s.to_string()).unwrap_or_default();
    let prev_cr = old.as_ref().and_then(|d| d.str("chromium_version")).map(|s| s.to_string()).unwrap_or_default();

    let cur_ver = if kernel_version.is_empty() { chromium_version } else { kernel_version };
    let changed =
        (!prev_ver.is_empty() && !cur_ver.is_empty() && prev_ver != cur_ver) || (!prev_id.is_empty() && prev_id != kernel_id);
    if changed {
        let _ = scrub_cache_dirs_recursive(profile_dir);
    }
    let new_state = dict! {
        "kernel_id" => kernel_id,
        "kernel_version" => cur_ver,
        "chromium_version" => chromium_version,
        "previous_kernel_version" => if changed { prev_ver.as_str() } else { "" },
        "previous_chromium_version" => if changed { prev_cr.as_str() } else { "" },
        "updated_at" => time(),
    };
    save_json(&state_file, &V::Dict(new_state), Some(0o600), false)?;
    Ok(changed)
}

/// 出口国家/地区代码 → 合理的浏览器 `Accept-Language` / `navigator.languages` 列表（与 `cca-browser` `COUNTRY_LANGUAGE_MAP` 对齐）
pub fn languages_for_country(country_code: &str) -> Vec<&'static str> {
    match country_code.trim().to_ascii_uppercase().as_str() {
        "US" => vec!["en-US", "en"],
        "GB" => vec!["en-GB", "en-US", "en"],
        "CA" => vec!["en-CA", "en-US", "en"],
        "AU" => vec!["en-AU", "en-US", "en"],
        "SG" => vec!["en-SG", "en-US", "en"],
        "IN" => vec!["en-IN", "en-US", "en"],
        "CN" => vec!["zh-CN", "zh", "en-US", "en"],
        "HK" => vec!["zh-HK", "zh-TW", "zh", "en-US", "en"],
        "TW" => vec!["zh-TW", "zh", "en-US", "en"],
        "JP" => vec!["ja-JP", "ja", "en-US", "en"],
        "KR" => vec!["ko-KR", "ko", "en-US", "en"],
        "DE" => vec!["de-DE", "de", "en-US", "en"],
        "FR" => vec!["fr-FR", "fr", "en-US", "en"],
        "ES" => vec!["es-ES", "es", "en-US", "en"],
        "MX" => vec!["es-MX", "es", "en-US", "en"],
        "BR" => vec!["pt-BR", "pt", "en-US", "en"],
        "PT" => vec!["pt-PT", "pt", "en-US", "en"],
        "IT" => vec!["it-IT", "it", "en-US", "en"],
        "NL" => vec!["nl-NL", "nl", "en-US", "en"],
        "RU" => vec!["ru-RU", "ru", "en-US", "en"],
        "UA" => vec!["uk-UA", "uk", "en-US", "en"],
        "TR" => vec!["tr-TR", "tr", "en-US", "en"],
        "VN" => vec!["vi-VN", "vi", "en-US", "en"],
        "TH" => vec!["th-TH", "th", "en-US", "en"],
        "ID" => vec!["id-ID", "id", "en-US", "en"],
        "MY" => vec!["ms-MY", "en-MY", "en"],
        "PH" => vec!["en-PH", "en-US", "en"],
        "AE" => vec!["ar-AE", "en-US", "en"],
        _ => vec!["en-US", "en"],
    }
}

/// 同一出口节点上按账号 `seed` 派生确定性城市级微偏移（±0.012° ≈ 1.2km），避免多账号 6 位小数 GPS 完全重合
pub fn derive_profile_coordinates(base_lat: f64, base_lon: f64, seed: u64) -> (f64, f64) {
    let h_lat = splitmix64(seed, 0x4C4154) & 0xFFFF_FFFF;
    let h_lon = splitmix64(seed, 0x4C4F4E) & 0xFFFF_FFFF;
    let norm_lat = (h_lat as f64 / 4_294_967_295.0) * 2.0 - 1.0;
    let norm_lon = (h_lon as f64 / 4_294_967_295.0) * 2.0 - 1.0;
    let round6 = |v: f64| (v * 1_000_000.0).round() / 1_000_000.0;
    let lat = round6(base_lat + norm_lat * 0.012).clamp(-89.9, 89.9);
    let lon = round6(base_lon + norm_lon * 0.012).clamp(-179.9, 179.9);
    (lat, lon)
}

/// 冷启动要交给 bash 的参数（由 `cca-identity.json` 写出）
pub struct LaunchIdentity {
    pub identity_file: String,
    pub window_size: String,
    pub primary_lang: String,
    pub accept_lang: String,
}

/// 读取账号最近一次 `preflight` 写下的 `health.json`（公网出口 IP、两字母国家码）
fn account_exit_geo(key: &str) -> (String, String) {
    let Some(h) = load_quiet(&path::join(&adir(key), "health.json")).and_then(|v| v.as_dict()) else {
        return (String::new(), String::new());
    };
    let ip = h.str("ip").map(|s| s.trim().to_string()).unwrap_or_default();
    let cc = h.str("country").map(|s| s.trim().to_ascii_uppercase()).unwrap_or_default();
    (ip, cc)
}

/// 配置里网站看得到、每次打开都一样的那些：授权管的就是它们（license.rs 的 `fixed_text` 照这里的先后、写法算摘要）。
/// **先后、键名、取值的写法定了就不改**：改了，每个账号都要再向网关要一次授权。系统和 Chrome 的小版本、时区、语言、出口 IP、经纬度会跟着时间和
/// 出口变，不在里面
pub fn fixed_part(fp: &Dict) -> Dict {
    let int = |k: &str, d: i64| fp.get(k).and_then(|v| v.as_int()).unwrap_or(d);
    let os_plat = fp.str("os").map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| "macos".into());
    let mac = os_plat == "macos";
    let brand =
        fp.str("brand").filter(|s| !s.is_empty() && &**s != "Firefox").map(|s| s.to_string()).unwrap_or_else(|| "Chrome".into());
    let (screen_w, screen_h) = (int("screen_width", 1512).max(900), int("screen_height", 982).max(640));
    let anti_tamper = fp.get("anti_tamper_mode").is_none_or(|v| v.truthy());
    let webgl_spoof = fp.get("webgl_spoof").is_none_or(|v| v.truthy());
    let out = dict! {
        "seed" => fp.get("seed").and_then(|v| v.as_int()).filter(|s| *s > 0).unwrap_or(123_456_789),
        "platform" => os_plat.as_str(),
        "brand" => brand.as_str(),
        "hardware_concurrency" => int("hardware_concurrency", 10).clamp(2, 64),
        "device_memory" => clamp_w3c_device_memory(int("device_memory", 8)),
        "screen_width" => screen_w,
        "screen_height" => screen_h,
        "device_scale_factor" => fp.get("device_scale_factor").and_then(|v| v.as_num()).unwrap_or(if mac { 2.0 } else { 1.0 }),
        "storage_quota_gb" => int("storage_quota_gb", 512).max(64),
        "canvas_noise" => !anti_tamper && fp.truthy("canvas_noise"),
        "audio_noise" => !anti_tamper && fp.truthy("audio_noise"),
        "client_rects_noise" => !anti_tamper && fp.truthy("client_rects_noise"),
        "fonts_noise" => !anti_tamper && fp.truthy("fonts_noise"),
        "webgl_spoof" => webgl_spoof,
        "anti_tamper_mode" => anti_tamper,
    };
    if mac {
        let bar = fp.get("menu_bar_height").and_then(|v| v.as_int()).unwrap_or_else(|| infer_mac_menu_bar(screen_w, screen_h));
        out.set("avail_top", bar);
        out.set("color_depth", int("color_depth", 30));
    }
    if webgl_spoof {
        for (k, def) in [
            ("webgl_vendor", "Google Inc. (Apple)"),
            ("webgl_renderer", "ANGLE (Apple, ANGLE Metal Renderer: Apple M4, Unspecified Version)"),
            ("webgpu_vendor", if mac { "apple" } else { "" }),
            ("webgpu_architecture", if mac { "metal-3" } else { "" }),
        ] {
            let v = fp.str(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| def.to_string());
            if !v.is_empty() {
                out.set(k, v.as_str());
            }
        }
    }
    out
}

/// 组装并落盘 `<profile_dir>/cca-identity.json`（`0600`），返回冷启动参数。
/// `follow_exit_tz` 为真（即「时区跟出口」开启且拿到有效出口时区）且已知出口国家时才同步对齐浏览器语言；关闭时不强制改写浏览器语言。
/// license：授权管的那段原文和授权（license.rs）。平铺着的那几项照旧写：不验授权的旧内核读它们，验授权的只认原文里的
pub fn write_launch_identity(
    key: &str,
    profile_dir: &str,
    fp: &Dict,
    kernel_cr_ver: &str,
    resolved_tz: &str,
    follow_exit_tz: bool,
    license: Option<(String, Dict)>,
) -> R<LaunchIdentity> {
    let fixed = fixed_part(fp);
    let int = |k: &str| fixed.get(k).and_then(|v| v.as_int()).unwrap_or(0);
    let (seed, screen_w, screen_h) = (int("seed") as u64, int("screen_width"), int("screen_height"));
    let os_plat = fixed.str("platform").map(|s| s.to_string()).unwrap_or_default();
    let brand = fixed.str("brand").map(|s| s.to_string()).unwrap_or_default();

    let req_bv = fp.str("brand_version").map(|s| s.trim().to_string()).unwrap_or_default();
    let valid_bv = if !req_bv.is_empty() && (extract_major(&req_bv) == extract_major(kernel_cr_ver) || kernel_cr_ver.is_empty()) {
        req_bv
    } else if brand.eq_ignore_ascii_case("chromium") || brand.eq_ignore_ascii_case("ungoogled-chromium") {
        kernel_cr_ver.to_string()
    } else {
        select_deterministic_browser_version(kernel_cr_ver, seed)
    };

    let effective_os_ver = os_version_of(fp);
    let (exit_ip, exit_cc) = account_exit_geo(key);
    let (langs, primary_lang, accept_lang) = if follow_exit_tz && !exit_cc.is_empty() {
        let l = languages_for_country(&exit_cc);
        let p = l.first().copied().unwrap_or("en-US").to_string();
        let a = l.join(",");
        (Some(l), p, a)
    } else {
        (None, String::new(), String::new())
    };

    let label = format!("{} · {}", t().label, name_of(key));
    let identity = dict! { "enabled" => true };
    for (k, v) in fixed.items() {
        identity.set(&*k, v);
    }
    for (k, v) in [
        ("platform_version", effective_os_ver.as_str()),
        ("webrtc_mode", "disable_non_proxied_udp"),
        ("webrtc_public_ip", exit_ip.as_str()),
        ("window_label", label.as_str()),
    ] {
        identity.set(k, v);
    }
    if !resolved_tz.is_empty() {
        identity.set("timezone", resolved_tz);
    }
    if let Some(l) = langs {
        identity.set("languages", V::List(List::from_vec(l.iter().map(|s| V::from(*s)).collect())));
    }
    if !valid_bv.is_empty() {
        identity.set("brand_version", valid_bv.as_str());
    }
    if let (Some(lat), Some(lon)) = (fp.get("latitude").and_then(|v| v.as_num()), fp.get("longitude").and_then(|v| v.as_num())) {
        let (jlat, jlon) = derive_profile_coordinates(lat, lon, seed);
        identity.set("latitude", jlat);
        identity.set("longitude", jlon);
        identity.set("accuracy", fp.get("accuracy").and_then(|v| v.as_num()).unwrap_or(35.0));
    }
    if let Some((text, lic)) = license {
        identity.set("fixed", text);
        identity.set("license", lic);
    }

    let avail_h = screen_h - if os_plat == "macos" { 92 } else { 48 };
    let win_w = 900.max(screen_w.min(1600) - (splitmix64(seed, 0x501) % 48) as i64);
    let win_h = 620.max(avail_h.clamp(640, 980) - (splitmix64(seed, 0x502) % 36) as i64);

    let identity_file = path::join(profile_dir, "cca-identity.json");
    save_json(&identity_file, &V::Dict(identity), Some(0o600), false)?;

    Ok(LaunchIdentity { identity_file, window_size: format!("{win_w},{win_h}"), primary_lang, accept_lang })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix_and_catalog_match_cca_browser() {
        // 与 cca-browser consistency.splitmix64 同种子同流一致
        let a = splitmix64(123_456_789, 0x302);
        let b = splitmix64(123_456_789, 0x302);
        assert_eq!(a, b);
        assert_ne!(a, splitmix64(123_456_789, 0x305));

        let fp = sample_apple_silicon_fingerprint();
        assert_eq!(fp.str("os").as_deref(), Some("macos"));
        assert_eq!(fp.get("fp_v").and_then(|v| v.as_int()), Some(FINGERPRINT_POLICY_VERSION));
        assert_eq!(fp.get("device_memory").and_then(|v| v.as_int()), Some(8), "严格遵守 W3C 8GB 上限");
        assert!(fp.truthy("anti_tamper_mode"), "默认启用干净隔离的 anti_tamper_mode");
        for k in ["canvas_noise", "audio_noise", "client_rects_noise", "fonts_noise"] {
            assert_eq!(fp.get(k).and_then(|v| v.as_bool()), Some(false), "默认关闭破坏标准 Web API 行为的 {k}");
        }
        assert!(chip_of(&dict! { "fingerprint" => fp.clone() }).unwrap_or_default().starts_with("Apple M"));

        // 旧版（无 fp_v）带噪声的记录经 valid_fingerprint 自动升级为干净配置，同时保留固定的 seed 与硬件档位
        let legacy_fp = dict! {
            "seed" => 987_654_321,
            "chip" => "Apple M3 Max",
            "hardware_tier_id" => "apple-m3-max-mbp16",
            "canvas_noise" => true,
            "audio_noise" => true,
            "client_rects_noise" => true,
            "fonts_noise" => true,
            "anti_tamper_mode" => false,
        };
        let upgraded = valid_fingerprint(&legacy_fp).expect("合法旧指纹");
        assert_eq!(upgraded.get("seed").and_then(|v| v.as_int()), Some(987_654_321));
        assert_eq!(upgraded.str("chip").as_deref(), Some("Apple M3 Max"));
        assert_eq!(upgraded.get("fp_v").and_then(|v| v.as_int()), Some(FINGERPRINT_POLICY_VERSION));
        assert_eq!(upgraded.get("anti_tamper_mode").and_then(|v| v.as_bool()), Some(true));
        for k in ["canvas_noise", "audio_noise", "client_rects_noise", "fonts_noise"] {
            assert_eq!(upgraded.get(k).and_then(|v| v.as_bool()), Some(false), "旧记录 {k} 自动关闭");
        }

        let bv = select_deterministic_browser_version("159.0.8154.108", 123_456_789);
        assert!(bv.starts_with("159.0.8154."), "{bv}");
        let osv = select_deterministic_os_version("macos", 123_456_789);
        assert_eq!(osv.split('.').count(), 3, "{osv}");
    }

    #[test]
    fn follow_kernel_clears_cross_major_brand_version() {
        let fp = sample_apple_silicon_fingerprint();
        fp.set("brand_version", "158.0.8127.108");
        assert!(reconcile_fingerprint_for_kernel_version(&fp, "159.0.8154.108"));
        assert_eq!(fp.str("brand_version").as_deref(), Some(""));
        fp.set("brand_version", "159.0.8154.112");
        assert!(!reconcile_fingerprint_for_kernel_version(&fp, "159.0.8154.108"));
        assert_eq!(fp.str("brand_version").as_deref(), Some("159.0.8154.112"));
    }

    #[test]
    fn country_languages_and_coordinate_jitter() {
        assert_eq!(languages_for_country("jp")[0], "ja-JP");
        assert_eq!(languages_for_country("US")[0], "en-US");
        let (lat1, lon1) = derive_profile_coordinates(37.7749, -122.4194, 111111111);
        let (lat2, lon2) = derive_profile_coordinates(37.7749, -122.4194, 222222222);
        assert_ne!((lat1, lon1), (lat2, lon2), "不同账号不会报完全一样的 6 位小数经纬度");
        assert!((lat1 - 37.7749).abs() <= 0.013 && (lon1 - -122.4194).abs() <= 0.013);
    }
}
