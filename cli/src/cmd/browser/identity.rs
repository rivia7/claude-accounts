//! `CCA-Chromium` 指纹身份与目录引擎（对齐 `cca-browser` 的 `catalog.py`、`consistency.py`、`launcher.py`、`backup_transfer.py`）：
//! - 按需读取内置的 `fingerprint_catalog.json`（M1~M6 Apple Silicon 硬件档位、macOS 15/26/27 系统版本池、主流 Chrome 四段版本权重池），
//!   并无损合并 `~/.cca/kernels/cca-chromium/fingerprint_catalog.json` 热更新目录（不在启动路径上加载）。
//! - 新建账号资料（或旧资料首次升级）时在 `browser.json` 固定 `fingerprint`（`seed` + 用这台 Mac 的真实硬件（`hardware_mode` 是
//!   [`HOST`]，过验证）或者指定的一款 Apple Silicon 机型；默认不注入破坏标准 Web API 确定性行为的 Canvas / Audio / DOMRect / 字体噪声，
//!   启用干净隔离的 `anti_tamper_mode`），改别名、换节点、本机备份恢复和跨 Mac 导出导入都跟着这份资料走。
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

/// 默认指纹策略版本：`2` 起采用不破坏标准 Web API 行为的干净隔离配置（默认开启 `anti_tamper_mode`，关闭 Canvas / Audio / DOMRect / 字体噪声）；
/// `3` 起默认用这台 Mac 的真实硬件（[`HOST`]，过验证：维护者 2026-12-22 定的，已经在用的也换，[`upgrade_policy`]）
pub const FINGERPRINT_POLICY_VERSION: i64 = 3;

/// 配置的 `hardware_mode` 是它的：网站看到的是这台 Mac 的真实硬件和系统（过验证，和这台 Mac 上的 Chrome 一样），机型那几项留着给旧版
/// cca 用、读不出这台的硬件时也照它们。别的（`tier`、没写的）是配置里写着的那一款机型
pub const HOST: &str = "host";

/// 这份配置说的是不是用真实硬件（[`HOST`]）
pub fn is_host(fp: &Dict) -> bool {
    fp.str("hardware_mode").as_deref() == Some(HOST)
}

/// 用真实硬件的配置在这台 Mac 上是什么样：这台的硬件。不用的、读不出来的是 None（照配置里写着的那一款机型）
pub fn host_of(fp: &Dict) -> Option<super::host::Host> {
    is_host(fp).then(super::host::host).flatten()
}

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

/// 目录里一款机型的这几项是 cca 自己的（cca-browser 的那一份没有）：最早装得上的系统、卖过的内存和硬盘、Geekbench 排行上的编号、
/// 不再给选的换成哪一款、机型的名字、GPU 的核数
const CCA_TIER_KEYS: [&str; 7] = ["min_os", "memory_gb", "storage_gb", "geekbench", "replaced_by", "model", "gpu_cores"];

fn merge_catalogs(base: &Dict, inc: &Dict) -> Dict {
    let out = base.copy();
    // 两份都有的照目录的版本（catalog_version）新的那一份；一样新的用内置的（内核带的那一份是 cca-browser 的，可能还是改以前的样子：
    // 像 Mac mini M6 写成 10 核，系统还列着占有率低了的那几版）
    let newer =
        ver_tuple(&inc.str("catalog_version").unwrap_or_default()) > ver_tuple(&base.str("catalog_version").unwrap_or_default());
    // 1. 系统的版本：新的那一份写了的那种系统整个用它的（不并在一起：内置的删掉的版本，旧的那一份不会又加回来），按版本号排
    if let (true, Some(b_os), Some(i_os)) = (newer, base.dict("os_versions"), inc.dict("os_versions")) {
        let merged_os = b_os.copy();
        for plat in ["macos", "windows", "linux"] {
            let Some(il) = i_os.list(plat) else { continue };
            let mut set: Vec<String> = Vec::new();
            for item in il.items() {
                if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    if !set.iter().any(|x| x == s) {
                        set.push(s.to_string());
                    }
                }
            }
            if set.is_empty() {
                continue;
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
                if !newer {
                    continue;
                }
                // cca 自己的几项那一份没有（cca-browser 规整目录时也只留它认得的）：留着内置的
                for k in CCA_TIER_KEYS {
                    if let Some(v) = slot.get(k).filter(|_| !d.has(k)) {
                        d.set(k, v);
                    }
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

/// 网页读到的内存（`navigator.deviceMemory`）的档：和内核一样分（cca-chromium 补丁 000 的 `FinalizeDerivedFields`：4 及以下算 4，
/// 再往上 8、16、32），内核再照 Chromium 自己的上下限截一次（Chrome 147 起桌面上是 2～32，以前封顶 8）。
/// 4.1.1 及以前写下的只有 4 和 8：还是它们，授权管的那段原文（[`fixed_part`]）不变
fn device_memory_bucket(val: i64) -> i64 {
    match val {
        ..=4 => 4,
        5..=8 => 8,
        9..=16 => 16,
        _ => 32,
    }
}

/// 真的 Chrome 在这么大内存（GB）的 Mac 上报的 `navigator.deviceMemory`：取最近的 2 的幂，一样近取小的（规范的算法：24 GB 报 16，
/// 36、48 GB 报 32），桌面上最多 32（Chrome 147 起；这台 16 GB 的 Mac 上 Chrome 159 报的就是 16）
pub fn device_memory_for(ram_gb: i64) -> i64 {
    let ram = ram_gb.max(1) as u64;
    let lower = 1u64 << (63 - ram.leading_zeros());
    let near = if ram - lower <= (lower << 1) - ram { lower } else { lower << 1 };
    device_memory_bucket(near.min(32) as i64)
}

/// 这一档机型卖过的内存或硬盘（`memory_gb`、`storage_gb`，GB：标配在最前，常见的在前，只有从低配的那一款改芯片才订得到的放在最后）：目录里没写的是空的
fn tier_options(tier: &Dict, key: &str) -> Vec<i64> {
    tier.list(key).map(|l| l.items().into_iter().filter_map(|v| v.as_int()).filter(|n| *n > 0).collect()).unwrap_or_default()
}

/// 按种子挑一个，越靠前的越常见（第 i 个的份量是后一个的两倍）：同一个种子在哪台设备上挑出来都一样
fn weighted_pick(opts: &[i64], seed: u64, stream: u64) -> Option<i64> {
    let n = opts.len().min(16);
    let mut draw = splitmix64(seed, stream) % ((1u64 << n) - 1).max(1);
    for (i, v) in opts.iter().take(n).enumerate() {
        let w = 1u64 << (n - 1 - i);
        if draw < w {
            return Some(*v);
        }
        draw -= w;
    }
    opts.first().copied()
}

/// 让一份配置的内存、硬盘是这一档机型真卖过的（目录里的 `memory_gb`、`storage_gb`）：本来就是的不动。内存不是的，在网页读到的内存
/// 不变的几档里按种子挑，没有这样的（M4 起没有 8 GB 的了）在全部里挑；硬盘不是的换成往上最近的一档，比哪一档都大的换成最大的。
/// 网页读到的内存（`device_memory`）照内存算。目录里没写这两项的不动。改了返回 true
pub fn fit_hardware(fp: &Dict, tier: &Dict) -> bool {
    let seed = fp.get("seed").and_then(|v| v.as_int()).filter(|s| *s > 0).unwrap_or(123_456_789) as u64;
    let int = |k: &str| fp.get(k).and_then(|v| v.as_int());
    let mut changed = false;
    let mems = tier_options(tier, "memory_gb");
    if let Some(&first) = mems.first() {
        let has = int("memory_gb");
        let ram = has.filter(|m| mems.contains(m)).unwrap_or_else(|| {
            let shown = int("device_memory").map(device_memory_bucket);
            let same: Vec<i64> = mems.iter().copied().filter(|m| Some(device_memory_for(*m)) == shown).collect();
            weighted_pick(if same.is_empty() { &mems } else { &same }, seed, 0x206).unwrap_or(first)
        });
        let dm = device_memory_for(ram);
        if has != Some(ram) {
            fp.set("memory_gb", ram);
            changed = true;
        }
        if int("device_memory") != Some(dm) {
            fp.set("device_memory", dm);
            changed = true;
        }
    }
    let disks = tier_options(tier, "storage_gb");
    if let Some(&most) = disks.iter().max() {
        let has = int("storage_quota_gb");
        if !has.is_some_and(|s| disks.contains(&s)) {
            let s = has.unwrap_or(0);
            fp.set("storage_quota_gb", disks.iter().copied().filter(|d| *d >= s).min().unwrap_or(most));
            changed = true;
        }
    }
    changed
}

/// 能选、能抽的机型：目录里照 Geekbench 单核排行前 50 写的那几款（有 `geekbench`）。不再给选的（`replaced_by`）、只在内核带的目录里有的
/// 认得，不给选
pub fn selectable(tier: &Dict) -> bool {
    tier.str("geekbench").is_some_and(|s| !s.is_empty()) && tier.str("replaced_by").is_none_or(|s| s.is_empty())
}

/// 目录里 macOS 的各档机型（目录里的先后）
pub fn mac_tiers() -> Vec<Dict> {
    load_effective_catalog()
        .list("hardware_tiers")
        .map(|l| l.items().into_iter().filter_map(|v| v.as_dict()).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|d| d.str("os").as_deref().unwrap_or("macos") == "macos" && d.str("id").is_some_and(|s| !s.is_empty()))
        .collect()
}

/// 这份配置的机型现在该是哪一档：不再给选的（`replaced_by`）顺着换成它指的那一款；认不出的是 None
fn settled_tier(id: &str) -> Option<Dict> {
    let mut tier = tier_of(id)?;
    for _ in 0..8 {
        let Some(next) = tier.str("replaced_by").filter(|s| !s.is_empty()).and_then(|n| tier_of(&n)) else { break };
        tier = next;
    }
    Some(tier)
}

/// 让一份配置是目录里一台真有的 Mac，机型照这份配置的 `hardware_tier_id` 在目录里找，认不出的不动：
/// - 这一款不再给选了的（掉出 Geekbench 单核排行前 50、目录写错了的，`replaced_by`）换成它指的那一款（同一类里分数最接近的）：
///   机型那几项照新的那一款写（[`apply_tier`]，内存、硬盘新的那一款也卖的不动）。系统不动，新的那一款装不上的照它装得上的最早一版报
///   （[`os_version_of`]）。一个编号说的那一款定了就不改：改正是加一个新的编号、旧的指过去
/// - 内存、硬盘不是这一款卖过的换成卖过的（[`fit_hardware`]）：4.1.1 及以前抽的不看机型，会有「M4 Max、8 GB 内存、256 GB 硬盘」
///
/// 打开浏览器以前、打包和比较配置、给人看的时候都照它。只看目录、种子和这份配置本身：各台设备算出来一样，Team 的那一份不用重新发
pub fn settle_hardware(fp: &Dict) -> bool {
    let Some(id) = fp.str("hardware_tier_id").filter(|s| !s.is_empty()) else { return false };
    let Some(tier) = settled_tier(&id) else { return false };
    if tier.str("id").as_deref() != Some(&*id) {
        apply_tier(fp, &tier);
        return true;
    }
    fit_hardware(fp, &tier)
}

/// 新的一份账号固定的 `fingerprint` 配置（写进 `browser.json`）：用这台 Mac 的真实硬件（[`HOST`]）。机型照旧按权重抽一款写着：
/// 旧版的 cca、读不出这台的硬件时照它，指定机型时在它上面换
pub fn sample_apple_silicon_fingerprint() -> Dict {
    let cat = load_effective_catalog();
    // 只在能选的那几款（Geekbench 单核排行前 50）里抽
    let mut tiers: Vec<Dict> = mac_tiers().into_iter().filter(selectable).collect();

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

    let os = latest_os_version(&chosen);
    // 内存、硬盘在这一档真卖过的里面按种子挑（标配最常见）；目录里没写的照以前：硬盘在通用的几档里挑，网页读到的内存照这一档写的
    let storage = weighted_pick(&tier_options(&chosen, "storage_gb"), seed as u64, 0x202).unwrap_or_else(|| {
        let quotas: Vec<i64> = cat
            .list("storage_quotas_gb")
            .map(|l| l.items().into_iter().filter_map(|q| q.as_int()).filter(|q| *q >= 64).collect())
            .filter(|v: &Vec<i64>| !v.is_empty())
            .unwrap_or_else(|| vec![256, 512, 1024, 2048]);
        quotas[(splitmix64(seed as u64, 0x202) as usize) % quotas.len()]
    });
    let ram = weighted_pick(&tier_options(&chosen, "memory_gb"), seed as u64, 0x205);
    let shown_memory = ram
        .map_or_else(|| device_memory_bucket(chosen.get("device_memory").and_then(|v| v.as_int()).unwrap_or(8)), device_memory_for);
    let sw = chosen.get("screen_width").and_then(|v| v.as_int()).unwrap_or(1512);
    let sh = chosen.get("screen_height").and_then(|v| v.as_int()).unwrap_or(982);
    let mb = chosen.get("menu_bar_height").and_then(|v| v.as_int()).unwrap_or_else(|| infer_mac_menu_bar(sw, sh));

    let fp = dict! {
        "fp_v" => FINGERPRINT_POLICY_VERSION,
        "seed" => seed,
        "os" => "macos",
        "os_version" => os.as_str(), // 这个机型装得上的最新一版，从此不变（目录里以后加了新的，这一份不跟着变）
        "brand" => "Chrome",
        "brand_version" => "",
        "hardware_tier_id" => chosen.str("id").unwrap_or_default().as_ref(),
        "chip" => chosen.str("chip").unwrap_or_else(|| "Apple M4".into()).as_ref(),
        "hardware_concurrency" => chosen.get("hardware_concurrency").and_then(|v| v.as_int()).unwrap_or(10),
        "device_memory" => shown_memory,
        "device_scale_factor" => chosen.get("device_scale_factor").and_then(|v| v.as_num()).unwrap_or(2.0),
        "storage_quota_gb" => storage,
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
        "hardware_mode" => HOST,
    };
    if let Some(m) = ram {
        fp.set("memory_gb", m);
    }
    fp
}

/// 把一档硬件写进指纹（给账号指定机型：config.rs 的 fresh、set）；种子、系统的版本这些别的不动。内存、硬盘这一款也有的不动，
/// 没有的换成它有的（[`fit_hardware`]）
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
    if tier_options(tier, "memory_gb").is_empty() {
        // 目录里没写这一款卖过哪几种内存：网页读到的照它写的，原来那一款的内存不算数了
        fp.pop("memory_gb");
        if let Some(n) = tier.get("device_memory").and_then(|v| v.as_int()) {
            fp.set("device_memory", device_memory_bucket(n));
        }
    }
    fit_hardware(fp, tier);
}

fn policy_version(fp: &Dict) -> i64 {
    fp.get("fp_v").and_then(|v| v.as_int()).unwrap_or(1)
}

/// 旧版的配置就地升级成现在的策略（种子、机型不动），返回改了没有。配置的同步打包、比较以前也照它规整（config.rs）：
/// - `fp_v < 2`（没写的算 1）：默认噪声关掉，开干净隔离的 `anti_tamper_mode`（[`upgrade_noise`]）
/// - `fp_v < 3`：改用这台 Mac 的真实硬件（[`HOST`]）。原来那一款机型留着：旧版的 cca 照它，读不出这台的硬件时也照它
///
/// 网站看到的变了，验授权的内核要另一份授权：打开浏览器时经 session.rs 的 `Prepared::Refit`，要到了才换，没要到的照原来的打开
pub fn upgrade_policy(fp: &Dict) -> bool {
    if policy_version(fp) >= FINGERPRINT_POLICY_VERSION {
        return false;
    }
    upgrade_noise(fp);
    fp.set("hardware_mode", HOST);
    fp.set("fp_v", FINGERPRINT_POLICY_VERSION);
    true
}

/// 第 2 版的那一步：旧版（`fp_v < 2`）的默认噪声配置就地升级为干净隔离策略（读记录、导入时就换：那么旧的还没有授权）
pub fn upgrade_noise(fp: &Dict) {
    if policy_version(fp) >= 2 {
        return;
    }
    fp.set("fp_v", 2);
    for k in ["canvas_noise", "audio_noise", "client_rects_noise", "fonts_noise"] {
        fp.set(k, false);
    }
    fp.set("anti_tamper_mode", true);
}

/// 校验导入或磁盘上已有的 `fingerprint` 字典：有效就保留（补齐缺省值，并将旧版 `fp_v < 2` 的默认噪声配置升级为干净隔离策略），无效返回 None。
/// 换成真实硬件（第 3 版）不在这里：打开时经 `Prepared::Refit`，先要到授权
pub fn valid_fingerprint(d: &Dict) -> Option<Dict> {
    let seed = d.get("seed").and_then(|v| v.as_int()).filter(|s| *s > 0)?;
    let d = d.copy();
    upgrade_noise(&d);
    let out = sample_apple_silicon_fingerprint();
    out.set("os_version", ""); // 原来没写定的还是没写定：补上的是新抽的那一份的，和这份配置没关系
    out.pop("memory_gb"); // 内存也是：以前的没写（照机型补，settle_hardware）
    out.pop("hardware_mode"); // 没写的是 4.1.5 及以前的：照写着的那一款机型，换成真实硬件经 upgrade_policy
    for (k, v) in d.items() {
        out.set(k, v);
    }
    out.set("seed", seed);
    let mem = out.get("device_memory").and_then(|v| v.as_int()).unwrap_or(8);
    out.set("device_memory", device_memory_bucket(mem));
    Some(out)
}

/// 从记录里给给人看的硬件摘要（如 `"Apple M4"`）：照打开时网站会看到的（第 3 版以前的会换成真实硬件，[`upgrade_policy`]）
pub fn chip_of(rec: &Dict) -> Option<String> {
    let fp = rec.dict("fingerprint")?.copy();
    upgrade_policy(&fp);
    if let Some(h) = host_of(&fp) {
        return Some(h.chip);
    }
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

/// 目录里 macOS 的这一档（`hardware_tier_id`），不再给选的也认得
pub fn tier_of(id: &str) -> Option<Dict> {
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

/// 新定一份配置时写定的系统：这个机型装得上的最新一版（维护者 2026-12-21 定的：cca 替人挑的都用最新的，真的 Mac 多半跟着更新）。
/// 4.1.1 及以前按种子在装得上的里面挑，已经定下的不跟着变
pub fn latest_os_version(tier: &Dict) -> String {
    os_versions_for(tier).last().cloned().unwrap_or_default()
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
    /// `宽,高`；用真实硬件的是空的（不指定：Chrome 照这台 Mac 的屏幕、上次的窗口自己定）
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
/// 出口变，不在里面。用真实硬件的是另一种样子（[`host_fixed`]）
pub fn fixed_part(fp: &Dict) -> Dict {
    if let Some(h) = host_of(fp) {
        return host_fixed(fp, &h);
    }
    let int = |k: &str, d: i64| fp.get(k).and_then(|v| v.as_int()).unwrap_or(d);
    let os_plat = fp.str("os").map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| "macos".into());
    let mac = os_plat == "macos";
    let brand = brand_of(fp);
    let (screen_w, screen_h) = (int("screen_width", 1512).max(900), int("screen_height", 982).max(640));
    let anti_tamper = fp.get("anti_tamper_mode").is_none_or(|v| v.truthy());
    let webgl_spoof = fp.get("webgl_spoof").is_none_or(|v| v.truthy());
    let out = dict! {
        "seed" => fp.get("seed").and_then(|v| v.as_int()).filter(|s| *s > 0).unwrap_or(123_456_789),
        "platform" => os_plat.as_str(),
        "brand" => brand.as_str(),
        "hardware_concurrency" => int("hardware_concurrency", 10).clamp(2, 64),
        "device_memory" => device_memory_bucket(int("device_memory", 8)),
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

fn brand_of(fp: &Dict) -> String {
    fp.str("brand").filter(|s| !s.is_empty() && &**s != "Firefox").map(|s| s.to_string()).unwrap_or_else(|| "Chrome".into())
}

/// 用真实硬件（[`HOST`]）的那一段原文：核数、网页读到的内存、硬盘照这台 Mac 的写；屏幕、像素比、色深、显卡不写、也不伪装显卡（内核照这台
/// Mac 自己的报），系统的版本每次打开时照这台的写（不在授权里：升级系统不用重新要）。所以一份配置在每台 Mac 上各是一段原文、各要一份授权。
/// 和 [`fixed_part`] 一样，**先后、键名、取值的写法定了就不改**
pub fn host_fixed(fp: &Dict, h: &super::host::Host) -> Dict {
    let anti_tamper = fp.get("anti_tamper_mode").is_none_or(|v| v.truthy());
    dict! {
        "seed" => fp.get("seed").and_then(|v| v.as_int()).filter(|s| *s > 0).unwrap_or(123_456_789),
        "platform" => "macos",
        "brand" => brand_of(fp).as_str(),
        "hardware_concurrency" => h.cores.clamp(2, 64),
        "device_memory" => device_memory_for(h.memory_gb),
        "storage_quota_gb" => h.disk_gb.max(64),
        "canvas_noise" => !anti_tamper && fp.truthy("canvas_noise"),
        "audio_noise" => !anti_tamper && fp.truthy("audio_noise"),
        "client_rects_noise" => !anti_tamper && fp.truthy("client_rects_noise"),
        "fonts_noise" => !anti_tamper && fp.truthy("fonts_noise"),
        "webgl_spoof" => false,
        "anti_tamper_mode" => anti_tamper,
    }
}

/// 网站看到的 macOS 版本：用真实硬件的是这台 Mac 的，别的照配置（[`os_version_of`]）
pub fn os_shown(fp: &Dict) -> String {
    host_of(fp).map_or_else(|| os_version_of(fp), |h| h.os)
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

    let host = host_of(fp);
    let effective_os_ver = os_shown(fp);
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

    let window_size = if host.is_some() {
        String::new()
    } else {
        let avail_h = screen_h - if os_plat == "macos" { 92 } else { 48 };
        let win_w = 900.max(screen_w.min(1600) - (splitmix64(seed, 0x501) % 48) as i64);
        let win_h = 620.max(avail_h.clamp(640, 980) - (splitmix64(seed, 0x502) % 36) as i64);
        format!("{win_w},{win_h}")
    };

    let identity_file = path::join(profile_dir, "cca-identity.json");
    save_json(&identity_file, &V::Dict(identity), Some(0o600), false)?;

    Ok(LaunchIdentity { identity_file, window_size, primary_lang, accept_lang })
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
        let ram = fp.get("memory_gb").and_then(|v| v.as_int()).expect("新抽的写着内存");
        assert_eq!(fp.get("device_memory").and_then(|v| v.as_int()), Some(device_memory_for(ram)), "网页读到的内存照内存算");
        assert!(fp.truthy("anti_tamper_mode"), "默认启用干净隔离的 anti_tamper_mode");
        for k in ["canvas_noise", "audio_noise", "client_rects_noise", "fonts_noise"] {
            assert_eq!(fp.get(k).and_then(|v| v.as_bool()), Some(false), "默认关闭破坏标准 Web API 行为的 {k}");
        }
        assert!(chip_of(&dict! { "fingerprint" => fp.clone() }).unwrap_or_default().starts_with("Apple "));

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
        // 噪声当场关掉；换成真实硬件（第 3 版）要另一份授权，打开时经 Refit 才换
        assert_eq!((upgraded.get("fp_v").and_then(|v| v.as_int()), is_host(&upgraded)), (Some(2), false));
        assert_eq!(upgraded.get("anti_tamper_mode").and_then(|v| v.as_bool()), Some(true));
        for k in ["canvas_noise", "audio_noise", "client_rects_noise", "fonts_noise"] {
            assert_eq!(upgraded.get(k).and_then(|v| v.as_bool()), Some(false), "旧记录 {k} 自动关闭");
        }

        let bv = select_deterministic_browser_version("159.0.8154.108", 123_456_789);
        assert!(bv.starts_with("159.0.8154."), "{bv}");
        let osv = select_deterministic_os_version("macos", 123_456_789);
        assert_eq!(osv.split('.').count(), 3, "{osv}");
    }

    fn int(fp: &Dict, k: &str) -> i64 {
        fp.get(k).and_then(|v| v.as_int()).unwrap_or(0)
    }

    fn mac_tiers() -> Vec<Dict> {
        builtin_catalog()
            .list("hardware_tiers")
            .expect("内置目录有机型")
            .items()
            .into_iter()
            .filter_map(|v| v.as_dict())
            .filter(|d| d.str("os").as_deref() == Some("macos"))
            .collect()
    }

    use crate::cmd::browser::host::tests::{mini, with_host};
    use crate::cmd::browser::host::Host;

    #[test]
    fn new_configs_use_this_macs_own_hardware() {
        let fp = sample_apple_silicon_fingerprint();
        assert!(is_host(&fp) && int(&fp, "fp_v") == 3, "{}", V::Dict(fp.clone()).py_repr());
        let fixed = with_host(Some(mini()), || fixed_part(&fp));
        // 授权管的那一段：核数、网页读到的内存、硬盘照这台 Mac 的；屏幕、显卡不写（内核报这台自己的），不伪装显卡
        let keys: Vec<String> = fixed.keys().iter().map(|k| k.to_string()).collect();
        assert_eq!(
            keys,
            [
                "seed",
                "platform",
                "brand",
                "hardware_concurrency",
                "device_memory",
                "storage_quota_gb",
                "canvas_noise",
                "audio_noise",
                "client_rects_noise",
                "fonts_noise",
                "webgl_spoof",
                "anti_tamper_mode"
            ]
        );
        let at = |k: &str| fixed.at(k).py_repr();
        assert_eq!(
            ["hardware_concurrency", "device_memory", "storage_quota_gb", "webgl_spoof", "anti_tamper_mode", "platform"].map(at),
            ["14", "16", "994", "False", "True", "'macos'"]
        );
        assert_eq!(with_host(Some(mini()), || os_shown(&fp)), "26.7.4", "网站看到的系统是这台的");
        assert_eq!(with_host(Some(mini()), || chip_of(&dict! { "fingerprint" => fp.clone() })), Some("Apple M4 Pro".into()));
        // 换了一台 Mac：原文跟着变（每台 Mac 各要一份授权）；系统的版本不在里面
        let other = Host { chip: "Apple M3".into(), cores: 8, memory_gb: 8, disk_gb: 245, os: "26.6.2".into() };
        let there = with_host(Some(other.clone()), || fixed_part(&fp));
        assert_eq!(["hardware_concurrency", "device_memory", "storage_quota_gb"].map(|k| there.at(k).py_repr()), ["8", "8", "245"]);
        let newer = Host { os: "27.4.0".into(), ..mini() };
        assert!(V::Dict(with_host(Some(newer), || fixed_part(&fp))).py_eq(&V::Dict(fixed.clone())), "只升级了系统：授权不变");
        // 读不出这台的硬件：照留着的那一款机型（和 4.1.5 及以前一样的样子）
        let tier = fp.copy();
        tier.set("hardware_mode", "tier");
        let fallback = with_host(None, || fixed_part(&fp));
        assert!(fallback.has("screen_width") && V::Dict(fallback).py_eq(&V::Dict(with_host(Some(other), || fixed_part(&tier)))));
    }

    #[test]
    fn configs_from_before_move_to_the_real_hardware() {
        let fp = sample_apple_silicon_fingerprint();
        fp.pop("hardware_mode");
        fp.set("fp_v", 2);
        let tier_fixed = with_host(Some(mini()), || fixed_part(&fp));
        assert!(tier_fixed.has("screen_width") && tier_fixed.truthy("webgl_spoof"), "4.1.5 及以前的：一款机型的样子");
        // 读记录时不换（换了要另一份授权：打开时经 Refit 先要到）；升级策略时换成真实硬件，机型那几项留着
        let read = valid_fingerprint(&fp).expect("有种子");
        assert!(!is_host(&read) && int(&read, "fp_v") == 2);
        let up = fp.copy();
        assert!(upgrade_policy(&up) && is_host(&up) && int(&up, "fp_v") == 3);
        for k in ["hardware_tier_id", "chip", "screen_width", "webgl_renderer", "os_version", "memory_gb"] {
            assert!(up.at(k).py_eq(&fp.at(k)), "{k} 留着");
        }
        assert!(!upgrade_policy(&up), "升级过的不再升级");
        let fixed = with_host(Some(mini()), || fixed_part(&up));
        assert!(!fixed.has("screen_width") && !V::Dict(fixed).py_eq(&V::Dict(tier_fixed)), "网站看到的变了：要另一份授权");
        // 自己选了一款机型的（第 3 版的 tier）不再换
        let picked = up.copy();
        picked.set("hardware_mode", "tier");
        assert!(!upgrade_policy(&picked) && !is_host(&picked));
        // 4.1.0-beta.3 以前的：噪声关掉，也换成真实硬件
        let v1 = fp.copy();
        v1.pop("fp_v");
        v1.set("canvas_noise", true);
        v1.set("anti_tamper_mode", false);
        assert!(upgrade_policy(&v1) && is_host(&v1) && !v1.truthy("canvas_noise") && v1.truthy("anti_tamper_mode"));
    }

    #[test]
    fn device_memory_is_what_chrome_reports() {
        // 规范的算法：最近的 2 的幂，一样近取小的；Chrome 147 起桌面上最多 32（这台 16 GB 的 Mac 上 Chrome 159 报 16）
        for (ram, shown) in
            [(8, 8), (16, 16), (18, 16), (24, 16), (32, 32), (36, 32), (48, 32), (64, 32), (96, 32), (128, 32), (512, 32)]
        {
            assert_eq!(device_memory_for(ram), shown, "{ram} GB");
        }
        // 授权管的那段原文：以前写下的 4、8 不变（已经签过的授权照样对得上），16、32 照写，和内核分档一样
        for (v, want) in [(2, 4), (4, 4), (6, 8), (8, 8), (12, 16), (16, 16), (32, 32), (64, 32)] {
            let fixed = fixed_part(&dict! { "seed" => 7, "device_memory" => v });
            assert_eq!(fixed.get("device_memory").and_then(|x| x.as_int()), Some(want), "{v}");
        }
    }

    #[test]
    fn every_mac_drawn_is_one_apple_sold() {
        let tiers = mac_tiers();
        assert!(tiers.len() >= 10);
        for t in &tiers {
            let id = t.str("id").unwrap_or_default();
            let (mems, disks) = (tier_options(t, "memory_gb"), tier_options(t, "storage_gb"));
            assert!(!mems.is_empty() && !disks.is_empty(), "{id}：要写它卖过哪几种内存、硬盘");
            let distinct = |v: &[i64]| v.iter().enumerate().all(|(i, x)| !v[..i].contains(x));
            assert!(distinct(&mems) && distinct(&disks), "{id}：一种只写一次");
            assert_eq!(int(t, "device_memory"), device_memory_for(mems[0]), "{id}：写着的网页读到的内存是标配的");
        }
        // 新抽的：内存、硬盘是那一款卖过的，网页读到的内存照内存算
        for _ in 0..400 {
            let fp = sample_apple_silicon_fingerprint();
            let t = tier_of(&fp.str("hardware_tier_id").unwrap_or_default()).expect("目录里的机型");
            let (ram, disk) = (int(&fp, "memory_gb"), int(&fp, "storage_quota_gb"));
            assert!(tier_options(&t, "memory_gb").contains(&ram), "{ram} GB");
            assert!(tier_options(&t, "storage_gb").contains(&disk), "{disk} GB");
            assert_eq!(int(&fp, "device_memory"), device_memory_for(ram));
            assert!(!settle_hardware(&fp), "新抽的不用再换");
        }
        // 越靠前越常见（标配过半），同一个种子挑出来一样（固定的种子：每次跑结果一样）
        let opts = [16, 24, 32];
        let mut n = [0; 3];
        for seed in 1..=3000u64 {
            let got = weighted_pick(&opts, seed, 0x205).expect("有得挑");
            assert_eq!(weighted_pick(&opts, seed, 0x205), Some(got));
            n[opts.iter().position(|o| *o == got).expect("挑的是里面的")] += 1;
        }
        assert!(n[0] * 2 > 3000 && n[0] > n[1] && n[1] > n[2] && n[2] > 0, "{n:?}");
        assert_eq!((weighted_pick(&[], 7, 1), weighted_pick(&[512], 7, 1)), (None, Some(512)));
    }

    #[test]
    fn old_configs_become_macs_that_exist() {
        let tier = |id: &str| tier_of(id).expect("目录里的机型");
        // 4.1.1 及以前抽的：网页读到的内存一律 8，硬盘在 256 GB～2 TB 里随便挑
        let old = |id: &str, disk: i64| dict! { "seed" => 424_242_424, "hardware_tier_id" => id, "device_memory" => 8, "storage_quota_gb" => disk };
        let max = old("apple-m4-max-mbp16", 256);
        assert!(settle_hardware(&max));
        let (mems, disks) =
            (tier_options(&tier("apple-m4-max-mbp16"), "memory_gb"), tier_options(&tier("apple-m4-max-mbp16"), "storage_gb"));
        assert!(mems.contains(&int(&max, "memory_gb")) && !mems.contains(&8), "M4 Max 没有 8 GB 的");
        assert_eq!(int(&max, "device_memory"), 32, "它的内存在 Chrome 里报 32");
        assert_eq!(Some(int(&max, "storage_quota_gb")), disks.iter().copied().filter(|g| *g >= 256).min(), "256 GB 往上最近的一档");
        assert!(!settle_hardware(&max), "换过的不再换");
        let again = old("apple-m4-max-mbp16", 256);
        settle_hardware(&again);
        assert!(V::Dict(again).py_eq(&V::Dict(max)), "各台设备换出来一样");
        // 那一款真有 8 GB 的：网页看到的什么都不变，只是记下内存（M1 的 Air 不给选了，打开时还要换机型：这里只看内存、硬盘）
        let air = old("apple-m1-air13", 256);
        assert!(fit_hardware(&air, &tier("apple-m1-air13")));
        assert_eq!([int(&air, "memory_gb"), int(&air, "device_memory"), int(&air, "storage_quota_gb")], [8, 8, 256]);
        assert_eq!(fixed_part(&air).get("device_memory").and_then(|v| v.as_int()), Some(8));
        // 比哪一档都大的硬盘换成最大的；认不出的机型不动
        let big = old("apple-m4-mbp14", 65_536);
        settle_hardware(&big);
        assert_eq!(int(&big, "storage_quota_gb"), *tier_options(&tier("apple-m4-mbp14"), "storage_gb").last().expect("有"));
        let unknown = old("someone-elses-mac", 256);
        assert!(!settle_hardware(&unknown) && int(&unknown, "memory_gb") == 0);
    }

    #[test]
    fn switching_models_keeps_what_the_new_one_also_had() {
        let tier = |id: &str| tier_of(id).expect("目录里的机型");
        let fp = sample_apple_silicon_fingerprint();
        apply_tier(&fp, &tier("apple-m1-air13"));
        fp.set("memory_gb", 16);
        fp.set("storage_quota_gb", 1024);
        fit_hardware(&fp, &tier("apple-m1-air13"));
        assert_eq!([int(&fp, "memory_gb"), int(&fp, "device_memory"), int(&fp, "storage_quota_gb")], [16, 16, 1024]);
        // M4 Max 也有 1 TB 的，没有 16 GB 的
        apply_tier(&fp, &tier("apple-m4-max-mbp16"));
        assert_eq!(int(&fp, "storage_quota_gb"), 1024);
        assert!(tier_options(&tier("apple-m4-max-mbp16"), "memory_gb").contains(&int(&fp, "memory_gb")));
        assert_eq!(int(&fp, "device_memory"), device_memory_for(int(&fp, "memory_gb")));
        // 换回 M1 Air：它最大 16 GB，网页读到的内存没有一样的，在它有的里面挑；硬盘还是 1 TB
        apply_tier(&fp, &tier("apple-m1-air13"));
        assert!([8, 16].contains(&int(&fp, "memory_gb")) && int(&fp, "storage_quota_gb") == 1024);
        // 目录里没写卖过哪几种的机型（以后热更新加的）：网页读到的照它写的，原来的内存不算数了
        let bare = dict! { "id" => "apple-m9-future", "chip" => "Apple M9", "device_memory" => 16 };
        apply_tier(&fp, &bare);
        assert_eq!((int(&fp, "memory_gb"), int(&fp, "device_memory")), (0, 16));
    }

    #[test]
    fn a_kernel_catalog_without_the_options_keeps_ours() {
        // cca-browser 规整目录时只留它认得的几项：内核带来的那一份没有 min_os、内存、硬盘、Geekbench 的编号这些
        let base = builtin_catalog();
        let ours = tier_of("apple-m4-max-mbp16").expect("内置的");
        let theirs = |version: &str| {
            dict! {
                "catalog_version" => version,
                "os_versions" => dict! { "macos" => V::List(List::from_vec(vec![V::from("27.3.0"), V::from("14.0.0")])) },
                "hardware_tiers" => V::List(List::from_vec(vec![V::Dict(dict! {
                    "id" => "apple-m4-max-mbp16", "os" => "macos", "chip" => "Apple M4 Max", "device_memory" => 8, "weight" => 3,
                })])),
            }
        };
        let macos = |cat: &Dict| -> Vec<String> {
            cat.dict("os_versions")
                .and_then(|d| d.list("macos"))
                .map(|l| l.items().iter().map(|v| v.py_str()).collect())
                .unwrap_or_default()
        };
        // 系统的版本：新的那一份整个用它的；不比内置的新的不并进来（内置的删掉的不会又回来）
        assert_eq!(macos(&merge_catalogs(&base, &theirs("2099.1.1"))), ["14.0.0", "27.3.0"]);
        assert_eq!(macos(&merge_catalogs(&base, &theirs("2026.12.3"))), macos(&base));
        let merged_tier = |inc: &Dict| {
            merge_catalogs(&base, inc)
                .list("hardware_tiers")
                .expect("有")
                .items()
                .into_iter()
                .filter_map(|v| v.as_dict())
                .find(|d| d.str("id").as_deref() == Some("apple-m4-max-mbp16"))
                .expect("还在")
        };
        // 比内置的新的：照它的，cca 自己的几项留着内置的
        let t = merged_tier(&theirs("2099.1.1"));
        for k in CCA_TIER_KEYS {
            assert!(ours.get(k).is_none_or(|o| t.get(k).is_some_and(|v| o.py_eq(&v))), "{k} 留着内置的");
        }
        assert!(selectable(&t), "还能选");
        assert_eq!(int(&t, "weight"), 3, "别的照它的");
        // 不比内置的新（内核带的多半是 cca-browser 改正以前的那一份）：用内置的
        for old in ["", "2026.12.3", &base.str("catalog_version").expect("内置的有版本")] {
            assert!(V::Dict(merged_tier(&theirs(old))).py_eq(&V::Dict(ours.clone())), "{old}");
        }
    }

    #[test]
    fn the_fifty_from_geekbench() {
        let all = mac_tiers();
        let fifty: Vec<Dict> = all.iter().filter(|t| selectable(t)).cloned().collect();
        assert_eq!(fifty.len(), 50, "Geekbench 单核排行前 50");
        let mut ids = std::collections::HashSet::new();
        let mut slugs = std::collections::HashSet::new();
        for t in &all {
            let id = t.str("id").expect("有编号").to_string();
            assert!(ids.insert(id.clone()), "{id} 重了");
            if let Some(slug) = t.str("geekbench").filter(|s| !s.is_empty()) {
                assert!(slugs.insert(slug.to_string()), "{id}：{slug} 重了");
            }
            if selectable(t) {
                for k in ["label", "model", "chip", "min_os", "webgl_renderer"] {
                    assert!(t.str(k).is_some_and(|s| !s.trim().is_empty()), "{id} 没有 {k}");
                }
                for k in ["hardware_concurrency", "gpu_cores", "screen_width", "screen_height", "menu_bar_height", "weight"] {
                    assert!(int(t, k) > 0, "{id} 没有 {k}");
                }
                assert!(!tier_options(t, "memory_gb").is_empty() && !tier_options(t, "storage_gb").is_empty(), "{id}");
                assert_eq!(int(t, "device_memory"), device_memory_for(tier_options(t, "memory_gb")[0]), "{id}：照标配的内存算");
                let min = ver3(&t.str("min_os").expect("有"));
                assert!(os_pool("macos").iter().any(|v| ver3(v) >= min), "{id} 装得上目录里的系统");
                assert!(t.str("webgl_renderer").is_some_and(|r| r.contains(&*t.str("chip").expect("有"))), "{id}");
            } else {
                // 不给选的：以前写进过配置，一直认得，打开时换成接替它的那一款（能选的，一步到）
                let next = t.str("replaced_by").and_then(|n| tier_of(&n)).unwrap_or_else(|| panic!("{id} 没说换成哪一款"));
                assert!(selectable(&next), "{id} → {:?}", next.str("id"));
            }
        }
        // 只在这 50 款里抽
        for _ in 0..300 {
            let fp = sample_apple_silicon_fingerprint();
            let id = fp.str("hardware_tier_id").expect("有");
            assert!(fifty.iter().any(|t| t.str("id").as_deref() == Some(&*id)), "{id}");
        }
    }

    #[test]
    fn models_that_left_the_fifty_become_the_closest_one() {
        let tier = |id: &str| tier_of(id).expect("目录里的机型");
        for old in mac_tiers().into_iter().filter(|t| !selectable(t)) {
            let (id, next) = (old.str("id").expect("有"), tier(&old.str("replaced_by").expect("有")));
            for os in ["15.2.0", "26.3.1", "27.3.0"] {
                let fp = sample_apple_silicon_fingerprint();
                apply_tier(&fp, &old);
                fp.set("os_version", os);
                let before = fixed_part(&fp);
                assert!(settle_hardware(&fp), "{id}");
                assert_eq!(fp.str("hardware_tier_id"), next.str("id"), "{id}");
                for k in ["chip", "webgl_renderer", "hardware_concurrency", "screen_width", "screen_height", "menu_bar_height"] {
                    assert!(fp.at(k).py_eq(&next.at(k)), "{id}：{k}");
                }
                assert!(tier_options(&next, "memory_gb").contains(&int(&fp, "memory_gb")), "{id}：内存是新的那一款卖过的");
                assert!(!settle_hardware(&fp), "{id}：换过的不再换");
                // 系统不动（不在能选的里了也留着）；新的那一款装不上的，照它装得上的最早一版报
                let can = os_versions_for(&next);
                let min = ver3(&min_os(Some(&next), &next.str("chip").unwrap_or_default()));
                let want = if ver3(os) >= min { os.to_string() } else { can[0].clone() };
                assert_eq!(os_version_of(&fp), want, "{id} {os}");
                assert!(!V::Dict(before).py_eq(&V::Dict(fixed_part(&fp))), "{id}：网站看到的变了，要另一份授权");
            }
        }
        // 目录写错了的也是这样改：Mac mini M6 没有 10 核的
        let fp = sample_apple_silicon_fingerprint();
        apply_tier(&fp, &tier("apple-m6-mini"));
        assert_eq!(int(&fp, "hardware_concurrency"), 10);
        settle_hardware(&fp);
        assert_eq!((fp.str("hardware_tier_id").as_deref(), int(&fp, "hardware_concurrency")), (Some("apple-m6-mini-12c"), 12));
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
