//! 按（Team、工具、账号）专属的 CCA-Chromium 配置（docs/dev/browser.md「配置的同步」）。
//!
//! 一份配置就是一台「电脑」的样子：机型、芯片、核数、屏幕、macOS 版本、噪声的种子……网站看到的设备由它定。以前每台设备各抽各的，
//! 同一个账号在两台 Mac 上打开像是两台电脑；现在 Team 的管理员定一份（`config.browser_configs`），随 Team 的配置发到拿到这个账号的
//! 每台设备，第一次打开时就用它。已经在用自己那一份的设备**不悄悄换**（网站会当成换了电脑，可能要重新验证登录）：照实说，给一个按钮。
//!
//! - Team 里：`{工具: {邮箱: {"rev", "at", "by", "fp"}}}`。`fp` 只写和默认值不一样的（`pack`），一份约 200 字节；带着定下来的 macOS 版本
//!   （照种子现算的话，各台设备的指纹目录更新有早有晚，会不一样），不带 Chrome 的小版本（跟着各台设备装的内核走）。
//! - 设备上：`browser.json` 的 `fingerprint` 是正在用的；`cfg` 记它从哪来：`{"src": "team", "team", "rev", "sha", "at"}`，或者
//!   `{"src": "own", "at"}`（明说过用这台自己的）；`own` 是换成 Team 的之前这台自己用的那一份，能换回来。没有 `cfg` 的是以前的 cca 建的、
//!   导入的、从云端拉下来的。
//! - 默认（第 3 版起）用每台 Mac 自己的真实硬件（`hardware_mode` 是 host，过验证：identity.rs 的 `HOST`）：同一份配置在每台 Mac 上网站看到的
//!   硬件不一样（各是各的那台），种子、噪声这些还是同一份。机型那几项照旧带着：旧版的 cca 照它们

use super::identity::{self, sample_apple_silicon_fingerprint, valid_fingerprint};
use super::kernel::{self, KernelKind};
use super::license::Want;
use super::{ensure_record, has_content, last_kernel, record_of, refuse, RECORD};
use crate::cmd::team::commercial::{all_team_browser_views, find_in, resolve_account_browser, TeamBrowserView};
use crate::core::base::Lock;
use crate::core::model::{adir, parse_key};
use crate::core::team::Team;
use crate::core::tool::{t, Tool};
use crate::py::fs::save_json;
use crate::py::hash::sha256_hex;
use crate::py::obj::{Dict, V};
use crate::py::time::{strftime_local, time};
use crate::py::{json, path, R};
use crate::{dict, out, re};

/// 一项的种类：默认值、取值的范围
enum Kind {
    Int(i64, i64, i64),
    Num(f64, f64, f64),
    /// 最长多少字
    Text(&'static str, usize),
    Flag(bool),
    /// 没有默认值、可以没有的数（经纬度）
    Geo(f64),
}
use Kind::{Flag, Geo, Int, Num, Text};

/// 配置里有哪些项（`seed` 另外，一定要有）。Chrome 的小版本（`brand_version`）只在锁定版本时带（`version_policy` 是 locked）；
/// `webgl_renderer` 的默认值照芯片拼；`fp_v` 是指纹策略的版本（identity.rs），各项的默认值就是第 2 版的
const FIELDS: &[(&str, Kind)] = &[
    ("fp_v", Int(2, 1, 1000)),
    ("os", Text("macos", 16)),
    ("os_version", Text("", 32)),
    ("brand", Text("Chrome", 32)),
    ("hardware_tier_id", Text("", 64)),
    ("chip", Text("", 64)),
    ("hardware_concurrency", Int(10, 2, 64)),
    // 网页读到的内存：4.1.1 及以前最多 8（以前的 Chrome 封顶 8），后来照这一款的内存报到 32（Chrome 147 起）。写了内存（`memory_gb`）的默认值
    // 照内存算（default_of）：打包时省掉，旧版的 cca 拿到的是 8、不会因为超出它的范围整份不认
    ("device_memory", Int(8, 4, 32)),
    ("device_scale_factor", Num(2.0, 1.0, 4.0)),
    ("storage_quota_gb", Int(512, 64, 65536)),
    ("screen_width", Int(1512, 640, 16384)),
    ("screen_height", Int(982, 480, 16384)),
    ("menu_bar_height", Int(38, 0, 200)),
    ("color_depth", Int(30, 16, 64)),
    ("webgl_vendor", Text("Google Inc. (Apple)", 160)),
    ("webgl_renderer", Text("", 200)),
    ("webgpu_vendor", Text("apple", 32)),
    ("webgpu_architecture", Text("metal-3", 32)),
    ("canvas_noise", Flag(false)),
    ("audio_noise", Flag(false)),
    ("client_rects_noise", Flag(false)),
    ("fonts_noise", Flag(false)),
    ("webgl_spoof", Flag(true)),
    ("anti_tamper_mode", Flag(true)),
    ("version_policy", Text("follow_kernel", 32)),
    ("brand_version", Text("", 32)),
    ("latitude", Geo(90.0)),
    ("longitude", Geo(180.0)),
    ("accuracy", Geo(100_000.0)),
    // 这台「电脑」的内存（GB，这一款真卖过的那几种之一）：4.1.1 及以前的没有，是 0：照机型、种子补（identity::settle_hardware）
    ("memory_gb", MEMORY),
    // 用不用每台 Mac 自己的真实硬件（identity::HOST，过验证）：是的话上面机型那几项是留给旧版 cca 的。4.1.5 及以前的没有，是 tier：
    // 第 3 版的策略换成 host（identity::upgrade_policy）；旧版的 cca 不认它，照机型那几项
    ("hardware_mode", Text("tier", 8)),
];

/// 一份配置（打包的）最大多少字节：一项都不省也才约 700
const PACKED_MAX: usize = 2048;

fn renderer_for(chip: &str) -> String {
    let chip = if chip.is_empty() { "Apple M4" } else { chip };
    format!("ANGLE (Apple, ANGLE Metal Renderer: {chip}, Unspecified Version)")
}

/// 这一项的值合不合规矩：合的换成规整的值，不合的是 None
fn clean(kind: &Kind, v: &V) -> Option<V> {
    match kind {
        Int(_, lo, hi) => v.as_int().filter(|n| (lo..=hi).contains(&n)).map(V::Int),
        Num(_, lo, hi) => v.as_num().filter(|n| (lo..=hi).contains(&n)).map(V::from),
        Geo(max) => v.as_num().filter(|n| n.abs() <= *max).map(V::from),
        Flag(_) => v.as_bool().map(V::Bool),
        Text(_, max) => {
            v.as_str().map(str::trim).filter(|s| s.chars().count() <= *max && !s.chars().any(char::is_control)).map(V::from)
        }
    }
}

/// 照别的项算默认值的那几项要的：芯片（`webgl_renderer`）、内存（`device_memory`）
struct Base {
    chip: String,
    ram: i64,
}

impl Base {
    /// `memory_gb` 不像话的不算（拆开时整份不认，这里先当没写）
    fn of(chip: String, d: &Dict) -> Base {
        let ram = d.get("memory_gb").and_then(|v| clean(&MEMORY, &v)).and_then(|v| v.as_int()).unwrap_or(0);
        Base { chip, ram }
    }
}

/// `memory_gb` 那一项（FIELDS 的最后一项）
const MEMORY: Kind = Int(0, 0, 4096);

fn default_of(name: &str, kind: &Kind, base: &Base) -> Option<V> {
    let chip = base.chip.as_str();
    match kind {
        // 写了内存的，网页读到的照它算（Chrome 报的那个数）：打包时省掉，4.1.1 及以前的 cca 照旧当 8，整份照样认得
        Int(..) if name == "device_memory" && base.ram > 0 => Some(V::Int(identity::device_memory_for(base.ram))),
        Int(d, ..) => Some(V::Int(*d)),
        Num(d, ..) => Some(V::from(*d)),
        Flag(d) => Some(V::Bool(*d)),
        Geo(_) => None,
        Text(..) if name == "webgl_renderer" => Some(V::from(renderer_for(chip))),
        Text(d, _) => Some(V::from(*d)),
    }
}

fn seed_of(fp: &Dict) -> Option<i64> {
    fp.get("seed").and_then(|v| v.as_int()).filter(|s| *s > 0)
}

/// 打包：只留种子和跟默认值不一样的项（键的先后固定：同样的配置打出来一样）。没有种子的不算配置。旧版策略的先规整：打开浏览器时就地升级
/// （ensure_record）以前、以后打出来是同一份，旧的默认噪声也不会发给别的设备。内存、硬盘不是这一款卖过的也先规整（打开时也会这样换）
pub fn pack(fp: &Dict) -> Option<Dict> {
    let seed = seed_of(fp)?;
    let fp = fp.copy();
    identity::upgrade_policy(&fp);
    identity::settle_hardware(&fp);
    let out = dict! { "seed" => seed };
    let base = Base::of(fp.str("chip").map(|s| s.trim().to_string()).unwrap_or_default(), &fp);
    let locked = fp.str("version_policy").as_deref() == Some("locked");
    for (name, kind) in FIELDS {
        if *name == "brand_version" && !locked {
            continue;
        }
        let mut v = fp.get(name).and_then(|v| clean(kind, &v)).or_else(|| default_of(name, kind, &base));
        if *name == "os_version" {
            // 没写定的照种子挑、这个机型装不上的换成装得上的（identity.rs）：各台设备打出来是同一个
            fp.set("os_version", v.unwrap_or_else(|| V::from("")));
            v = Some(V::from(identity::os_version_of(&fp)));
        }
        let Some(v) = v else { continue };
        if default_of(name, kind, &base).is_none_or(|d| !d.py_eq(&v)) {
            out.set(*name, v);
        }
    }
    Some(out)
}

/// 拆开：默认值补齐，每一项都核对。有一项不像话整份不认（宁可用这台自己的，也不拿半份）；不认得的键不看（以后加的）
pub fn unpack(packed: &Dict) -> Option<Dict> {
    let out = dict! { "seed" => seed_of(packed)? };
    let chip = match packed.get("chip") {
        Some(v) => v.as_str()?.trim().to_string(),
        None => String::new(),
    };
    let base = Base::of(chip, packed);
    for (name, kind) in FIELDS {
        match packed.get(name) {
            Some(v) => out.set(*name, clean(kind, &v)?),
            None => {
                if let Some(d) = default_of(name, kind, &base) {
                    out.set(*name, d);
                }
            }
        }
    }
    identity::upgrade_policy(&out);
    Some(out)
}

/// 样子对不对（管理员发布前、设备收到后都查：doc.rs 的 doc_problems）。只看有没有种子、大小、值的种类；
/// 以后的 cca 多写几项、换了范围不算错（不认得的那一份设备上不用就是了）
pub fn entry_ok(v: &V) -> bool {
    let Some(d) = v.as_dict() else { return false };
    let rev = d.get("rev").and_then(|n| n.as_int()).is_some_and(|n| (1..=1_000_000_000).contains(&n));
    let at = d.get("at").and_then(|n| n.as_int()).is_some_and(|n| n >= 0);
    let by = d.get("by").is_none_or(|b| b.as_str().is_some_and(|s| s.chars().count() <= 64 && !s.chars().any(char::is_control)));
    let fp = d.dict("fp").is_some_and(|fp| {
        seed_of(&fp).is_some()
            && fp.items().iter().all(|(k, v)| k.len() <= 40 && (v.is_str() || v.is_bool() || v.isinstance_num()))
            && json::dumps(&V::Dict(fp), json::Fmt::new().utf8().compact()).len() <= PACKED_MAX
    });
    rev && at && by && fp
}

fn sha_of(packed: &Dict) -> String {
    sha256_hex(json::dumps(&V::Dict(packed.clone()), json::Fmt::new().utf8().compact()).as_bytes())[..16].to_string()
}

/// 两份是不是同一台「电脑」：一项项比，没写定 macOS 版本的（以前建的：照种子现算）不比那一项
fn same(a: &Dict, b: &Dict) -> bool {
    let (Some(pa), Some(pb)) = (pack(a), pack(b)) else { return false };
    if [a, b].iter().any(|d| d.str("os_version").is_none_or(|s| s.trim().is_empty())) {
        pa.pop("os_version");
        pb.pop("os_version");
    }
    V::Dict(pa).py_eq(&V::Dict(pb))
}

/// 给人看的硬件：机型、芯片、核数、屏幕……（机型照指纹目录里那一档的名字，目录里没有的是空的）
#[derive(Clone, Debug, PartialEq)]
pub struct Hardware {
    pub model: String,
    pub chip: String,
    pub cores: i64,
    /// GPU 的核数（目录里那一款写的，Geekbench 排行上同一款分 GPU 的核数）：网站看不到，给人分清是哪一款；没写的是 0
    pub gpu: i64,
    /// 这台「电脑」的内存（不是网页读到的那个档）；认不出机型、目录里没写它卖过哪几种的是 0
    pub memory_gb: i64,
    pub screen: String,
    pub os: String,
    pub storage_gb: i64,
    /// 这台 Mac 的真实硬件（identity::HOST）：机型写的是 [`HOST_MODEL`]
    pub host: bool,
}

/// 用真实硬件时机型那一栏写的
pub const HOST_MODEL: &str = "真实硬件";

/// 用真实硬件的单独写成一行时（账号页、`cca browser list`、手机上）：不写芯片和系统，网站看到的就是打开它的那台 Mac
pub const HOST_TITLE: &str = "真实硬件（过验证）";

/// 硬盘给人看：`512 GB`、`1 TB`
pub fn disk_text(gb: i64) -> String {
    if gb >= 1024 && gb % 1024 == 0 {
        format!("{} TB", gb / 1024)
    } else {
        format!("{gb} GB")
    }
}

impl Hardware {
    /// 照打开时网站会看到的说：第 3 版以前的换成真实硬件（identity::upgrade_policy），机型不再给选了、内存硬盘不是这一款卖过的，照打开以前
    /// 会换成的那样说（identity::settle_hardware），和系统的版本一样
    pub fn of(fp: &Dict, models: &Dict) -> Hardware {
        Hardware::as_is(&settled(fp), models)
    }

    /// 这台 Mac 的真实硬件
    pub fn host(h: &super::host::Host) -> Hardware {
        Hardware {
            model: HOST_MODEL.into(),
            chip: h.chip.clone(),
            cores: h.cores,
            gpu: 0,
            memory_gb: h.memory_gb,
            screen: String::new(),
            os: h.os.clone(),
            storage_gb: disk_sold(h.disk_gb),
            host: true,
        }
    }

    /// 照这份配置现在写着的说，不规整（换以前是什么样）
    pub fn as_is(fp: &Dict, models: &Dict) -> Hardware {
        if let Some(h) = identity::host_of(fp) {
            return Hardware::host(&h);
        }
        let int = |k: &str, d: i64| fp.get(k).and_then(|v| v.as_int()).unwrap_or(d);
        let rec = dict! { "fingerprint" => fp.clone() };
        let said = fp.str("os_version").is_some_and(|s| !s.trim().is_empty());
        let tier = fp.str("hardware_tier_id").filter(|s| !s.is_empty()).and_then(|id| identity::tier_of(&id));
        Hardware {
            model: fp.str("hardware_tier_id").and_then(|id| models.str(&id)).map(|s| s.to_string()).unwrap_or_default(),
            chip: identity::chip_of(&rec).unwrap_or_default(),
            cores: int("hardware_concurrency", 0),
            gpu: tier.and_then(|t| t.get("gpu_cores")).and_then(|v| v.as_int()).unwrap_or(0),
            memory_gb: int("memory_gb", 0),
            screen: match (int("screen_width", 0), int("screen_height", 0)) {
                (w, h) if w > 0 && h > 0 => format!("{w}×{h}"),
                _ => String::new(),
            },
            os: if said || seed_of(fp).is_some() { identity::os_version_of(fp) } else { String::new() },
            storage_gb: int("storage_quota_gb", 0),
            host: false,
        }
    }

    /// `MacBook Pro (14-inch, 2024) · Apple M4 Pro · 12 核 · 16 核 GPU · macOS 26.7.4`。用真实硬件的只写「真实硬件」：网站看到的就是这台 Mac，
    /// 不用再说它是什么芯片、哪一版系统，说了反而像是定死了一台；要和别的机型比、要排查的地方用 [`Hardware::specs`]
    pub fn line(&self) -> String {
        if self.host {
            return HOST_MODEL.to_string();
        }
        [self.model.clone(), self.specs()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
    }

    /// 单独写成一行的：用真实硬件的写明过验证，别的同 [`Hardware::line`]
    pub fn title(&self) -> String {
        if self.host {
            HOST_TITLE.to_string()
        } else {
            self.line()
        }
    }

    /// 芯片、核数、系统：`Apple M4 Pro · 14 核 · macOS 26.7.4`
    pub fn specs(&self) -> String {
        let mut parts: Vec<String> = Some(self.chip.clone()).filter(|s| !s.is_empty()).into_iter().collect();
        if self.cores > 0 {
            parts.push(format!("{} 核", self.cores));
        }
        if self.gpu > 0 {
            parts.push(format!("{} 核 GPU", self.gpu));
        }
        if !self.os.is_empty() {
            parts.push(format!("macOS {}", self.os));
        }
        parts.join(" · ")
    }

    fn doc(&self) -> V {
        let text = |s: &str| if s.is_empty() { V::None } else { V::from(s) };
        let num = |n: i64| if n > 0 { V::Int(n) } else { V::None };
        let d = dict! {
            "model" => text(&self.model), "chip" => text(&self.chip), "cores" => num(self.cores), "gpu_cores" => num(self.gpu),
            "memory_gb" => num(self.memory_gb),
            "screen" => text(&self.screen), "os" => text(&self.os), "storage_gb" => num(self.storage_gb),
        };
        // 4.1.6 起：用的是这台 Mac 的真实硬件（过验证）
        if self.host {
            d.set("host", true);
        }
        V::Dict(d)
    }
}

/// 系统读到的硬盘多大（GB，1000³ 字节）换成卖的时候说的那一档：512 GB 的读到约 494，1 TB 的约 994
fn disk_sold(gb: i64) -> i64 {
    [128, 256, 512, 1024, 2048, 4096, 8192, 16384].into_iter().find(|s| *s >= gb).unwrap_or(gb)
}

/// 指纹目录里各档的机型（不再给选的也有：说换以前是什么）：`{档位的编号: MacBook Pro (14-inch, 2024)}`。目录里写着 `model` 的照它，
/// 没写的（以前的、内核带的目录里的）取名字「芯片 · 几核 · 机型 (屏幕)」的最后一段
pub fn models() -> Dict {
    let out = Dict::new();
    for tier in identity::mac_tiers() {
        let Some(id) = tier.str("id") else { continue };
        if let Some(model) = tier.str("model").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            out.set(&*id, model.as_str());
            continue;
        }
        let Some(label) = tier.str("label") else { continue };
        let Some(last) = label.rsplit(" · ").next() else { continue };
        out.set(&*id, last.split(" (").next().unwrap_or(last).trim());
    }
    out
}

/// 能选的机型：Geekbench 单核排行前 50 的那几款（identity::selectable），目录里的先后（分数高的在前）
pub fn tiers() -> Vec<Dict> {
    identity::mac_tiers().into_iter().filter(identity::selectable).collect()
}

/// Team 给这个账号定的配置
#[derive(Clone, Debug)]
pub struct TeamConfig {
    pub tid: String,
    pub team: String,
    pub rev: i64,
    pub at: i64,
    pub by: String,
    /// 拆开、补齐的
    pub fp: Dict,
    sha: String,
}

impl TeamConfig {
    fn read(tid: &str, team: &str, entry: &Dict) -> Option<TeamConfig> {
        if !entry_ok(&V::Dict(entry.clone())) {
            return None;
        }
        let packed = entry.dict("fp")?;
        let int = |k: &str| entry.get(k).and_then(|n| n.as_int()).unwrap_or(0);
        Some(TeamConfig {
            tid: tid.to_string(),
            team: team.to_string(),
            rev: int("rev"),
            at: int("at"),
            by: entry.str("by").map(|s| s.to_string()).unwrap_or_default(),
            fp: unpack(&packed)?,
            sha: sha_of(&packed),
        })
    }

    /// 这个账号的 Team 定的那一份（账号在浏览器的槽位里才有）
    pub fn of(view: &TeamBrowserView, tool: &str, email: &str) -> Option<TeamConfig> {
        let norm = email.trim().to_lowercase();
        if !view.enabled_profiles().iter().any(|(x, e)| *x == tool && *e == norm) {
            return None;
        }
        let entry = view.doc.dict("browser_configs")?.dict(tool)?.dict(&norm)?;
        TeamConfig::read(&view.team.id, &view.team.name, &entry)
    }

    /// 给界面的一行：第几版、谁在什么时候定的、什么机型（用真实硬件的是每台 Mac 各用自己的，不写这台 Mac 的芯片和系统）
    pub fn brief(&self, models: &Dict) -> V {
        let hw = Hardware::of(&self.fp, models);
        let text = |s: &str| if s.is_empty() { V::None } else { V::from(s) };
        let (chip, os) = if hw.host { ("", "") } else { (hw.chip.as_str(), hw.os.as_str()) };
        let d = dict! {
            "rev" => self.rev, "at_epoch" => if self.at > 0 { V::Int(self.at) } else { V::None }, "by" => text(&self.by),
            "model" => text(&hw.model), "chip" => text(chip), "os" => text(os),
        };
        if hw.host {
            d.set("host", true);
        }
        V::Dict(d)
    }

    fn mark(&self) -> Dict {
        dict! { "src" => "team", "team" => self.tid.as_str(), "rev" => self.rev, "sha" => self.sha.as_str(), "at" => time().floor() }
    }
}

/// 这台设备上的这个账号和 Team 的配置对得怎样
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Team 没给它定配置
    None,
    /// 还没打开过：第一次打开时用 Team 的
    First,
    /// 就是 Team 的这一版
    Synced,
    /// Team 换了新的一版：下次打开时换上
    Pending,
    /// 用的是这台自己的，和 Team 的不一样：不悄悄换
    Differs,
}

impl State {
    pub fn id(self) -> &'static str {
        match self {
            State::None => "none",
            State::First => "first",
            State::Synced => "synced",
            State::Pending => "pending",
            State::Differs => "differs",
        }
    }
}

/// 照记录和 Team 的配置定是哪一种。used：浏览器拿现在这份指纹打开过没有（没打开过的换了谁也看不出来）
pub fn state_of(rec: Option<&Dict>, used: bool, team: Option<&TeamConfig>) -> State {
    let Some(team) = team else { return State::None };
    let cur = rec.and_then(|r| r.dict("fingerprint")).filter(|fp| seed_of(fp).is_some());
    let is_same = cur.as_ref().is_some_and(|fp| same(fp, &team.fp));
    let mark = rec.and_then(|r| r.dict("cfg"));
    let of = |k: &str| mark.as_ref().and_then(|m| m.str(k)).map(|s| s.to_string()).unwrap_or_default();
    match of("src").as_str() {
        "own" if is_same => State::Synced,
        "own" => State::Differs,
        // 跟着同一个 Team 的：它定的换了一版，下次打开时换上
        "team" if of("team") == team.tid => {
            if of("sha") == team.sha && is_same {
                State::Synced
            } else {
                State::Pending
            }
        }
        _ if is_same => State::Synced,
        _ if cur.is_none() || !used => State::First,
        _ => State::Differs,
    }
}

/// 网站见过现在这份指纹没有：有记录、记录里有指纹，资料目录里也有东西，上次也不是拿 Google Chrome 打开的（它用的是这台 Mac 自己的样子）
pub fn used(acc: &str) -> bool {
    let live = path::join(acc, "chrome");
    record_of(acc).and_then(|r| r.dict("fingerprint")).is_some_and(|fp| seed_of(&fp).is_some())
        && has_content(&live)
        && last_kernel(&live) != KernelKind::SystemChrome.id()
}

/// 网站看到的是什么样的电脑：正在用的那一份；还没打开过的是第一次打开会用的（Team 定的）。都没有的是 None
pub fn computer(acc: &str, rec: Option<&Dict>, team: Option<&TeamConfig>, models: &Dict) -> Option<Hardware> {
    let first = state_of(rec, used(acc), team) == State::First;
    let fp = match team.filter(|_| first) {
        Some(c) => Some(c.fp.clone()),
        None => rec.and_then(|r| r.dict("fingerprint")).filter(|fp| seed_of(fp).is_some()),
    };
    fp.map(|fp| Hardware::of(&fp, models))
}

/// 用的就是 Team 定的那一份（`take` 写的记号）
pub fn follows_team(rec: &Dict) -> bool {
    rec.dict("cfg").is_some_and(|m| m.str("src").as_deref() == Some("team"))
}

/// 把 Team 的那一份写进记录。keep：把这台自己原来的留着（能换回来）
fn take(rec: &Dict, team: &TeamConfig, keep: bool) {
    if keep {
        if let Some(fp) = rec.dict("fingerprint").filter(|fp| !same(fp, &team.fp)) {
            rec.set("own", fp);
        }
    }
    rec.set("fingerprint", team.fp.copy());
    rec.set("cfg", team.mark());
}

/// 打开浏览器之前：该换上 Team 的就换上，返回要跟人说的一句（第一次打开、本来就一样的不说）。拿着 Lock 调
pub fn before_launch(key: &str, was_used: bool) -> R<Option<String>> {
    let (_, email) = parse_key(key);
    let views = crate::cmd::team::commercial::all_team_browser_views();
    let Some(team) = find_in(&views, t(), &email).and_then(|v| TeamConfig::of(v, t().name, &email)) else { return Ok(None) };
    let rec = ensure_record(key)?;
    let state = state_of(Some(&rec), was_used, Some(&team));
    let marked = rec.dict("cfg").and_then(|m| m.str("sha")).as_deref() == Some(team.sha.as_str());
    let say = match state {
        State::None | State::Differs => return Ok(None),
        State::Synced if marked || rec.dict("cfg").is_some_and(|m| m.str("src").as_deref() == Some("own")) => return Ok(None),
        State::Synced | State::First => None,
        State::Pending => Some(format!(
            "已换上「{}」定的浏览器配置（第 {} 版：{}）",
            team.team,
            team.rev,
            Hardware::of(&team.fp, &models()).line()
        )),
    };
    take(&rec, &team, false);
    save_record(key, &rec)?;
    Ok(say)
}

/// 管理员把这台正在用的那一份定给 Team 以后：这台从此也跟着 Team（以后别的设备上换了新的一版，和别的设备一样下次打开时换上；在这台上换的见 `adopt`）。
/// 记录里的和定下来的不是同一份（这中间换过了）就不动。调用的拿着 Team 的锁，没拿着 Lock
pub fn follow(acc: &str, tid: &str, team: &str, entry: &Dict) -> R<()> {
    let Some(team) = TeamConfig::read(tid, team, entry) else { return Ok(()) };
    let _lock = Lock::acquire()?;
    let Some(rec) = record_of(acc).filter(|r| r.dict("fingerprint").is_some_and(|fp| same(&fp, &team.fp))) else { return Ok(()) };
    take(&rec, &team, false);
    save_json(&path::join(acc, RECORD), &V::Dict(rec), Some(0o600), false)
}

/// 管理员在这台设备上给 Team 换了一版以后（`py team-browser-config Team pick|new`）：这台跟着这个 Team、浏览器又没开着的当场换上，
/// 界面上马上就是新的那一台电脑，打开时不用再说；开着的照旧下次打开时换上（开着的窗口用的还是原来那一份）。用着自己那一份的不动。
/// 返回换上了没有。调用的拿着 Team 的锁，没拿着 Lock
pub fn adopt(acc: &str, tid: &str, team: &str, entry: &Dict) -> R<bool> {
    let Some(team) = TeamConfig::read(tid, team, entry) else { return Ok(false) };
    // 开没开着要问 ps：不拿着 Lock 问
    if super::in_use(&path::join(acc, "chrome")) {
        return Ok(false);
    }
    let _lock = Lock::acquire()?;
    let follows =
        |r: &Dict| r.dict("cfg").is_some_and(|m| m.str("src").as_deref() == Some("team") && m.str("team").as_deref() == Some(tid));
    let Some(rec) = record_of(acc).filter(follows) else { return Ok(false) };
    take(&rec, &team, false);
    save_json(&path::join(acc, RECORD), &V::Dict(rec), Some(0o600), false)?;
    Ok(true)
}

fn save_record(key: &str, rec: &Dict) -> R<()> {
    save_json(&path::join(&adir(key), RECORD), &V::Dict(rec.clone()), Some(0o600), false)
}

/// 导入、从云端拉下来以后：指纹换成了来源的，重新定它算不算跟着 Team 的（一样的算；不一样的当没说过，界面上照实说不一样）
pub fn after_import(key: &str, rec: &Dict) {
    rec.pop("cfg");
    rec.pop("own");
    let (_, email) = parse_key(key);
    let views = crate::cmd::team::commercial::all_team_browser_views();
    if let Some(team) = find_in(&views, t(), &email).and_then(|v| TeamConfig::of(v, t().name, &email)) {
        if rec.dict("fingerprint").is_some_and(|fp| same(&fp, &team.fp)) {
            take(rec, &team, false);
        }
    }
}

/// `_gui state` 账号的 `browser.config`（PROTOCOL 2.2）：只读。of：给了这个账号独立浏览器的 Team（没有的不能指定机型、系统）
pub fn state_view(acc: &str, rec: Option<&Dict>, team: Option<&TeamConfig>, of: Option<&Team>, models: &Dict) -> V {
    let was_used = used(acc);
    let state = state_of(rec, was_used, team);
    let now = rec.and_then(|r| r.dict("fingerprint")).map(|fp| Hardware::of(&fp, models));
    let theirs =
        team.filter(|_| matches!(state, State::First | State::Pending | State::Differs)).map(|c| Hardware::of(&c.fp, models));
    let text = |s: &str| if s.is_empty() { V::None } else { V::from(s) };
    V::Dict(dict! {
        "state" => state.id(),
        "team" => team.map_or(V::None, |c| V::from(c.team.as_str())),
        "rev" => team.map_or(V::None, |c| V::Int(c.rev)),
        "at_epoch" => team.map_or(V::None, |c| V::Int(c.at)),
        "by" => team.map_or(V::None, |c| text(&c.by)),
        // 正在用的这一份；还没打开过的没有
        "now" => now.map_or(V::None, |h| h.doc()),
        // Team 定的那一份（和正在用的一样时不重复写）
        "theirs" => theirs.map_or(V::None, |h| h.doc()),
        // 这台自己原来的还留着，能换回去（cca browser config own）
        "own_kept" => rec.is_some_and(|r| r.dict("own").is_some_and(|fp| seed_of(&fp).is_some())),
        // 能给它指定机型、系统（cca browser config set）：下次打开时是哪个机型（用真实硬件的是 host）、哪个系统；team：改了全组的设备都换
        "pick" => of.map_or(V::None, |t| {
            let x = target_of(rec, was_used, team, Some(t));
            let fp = x.base.map(|fp| settled(&fp)).unwrap_or_default();
            let os = if fp.is_empty() { String::new() } else { identity::os_shown(&fp) };
            V::Dict(dict! { "model" => text(&model_of(&fp)), "os" => text(&os), "team" => x.team.is_some() })
        }),
    })
}

fn day(ts: i64) -> String {
    strftime_local("%Y-%m-%d %H:%M", ts as f64)
}

/// 「第 2 版，MacBook Pro 在 2026-12-18 19:20 定的」
fn who(c: &TeamConfig) -> String {
    let by = if c.by.is_empty() { String::new() } else { format!("{} 在 ", c.by) };
    format!("第 {} 版，{by}{} 定的", c.rev, day(c.at))
}

/// `cca browser config [账号]` 在硬件那一行下面接着说的：屏幕、内存、硬盘。用真实硬件的连这台 Mac 的芯片、系统（别处都不写）
fn details(h: &Hardware) -> Vec<String> {
    let parts = [
        Some(h).filter(|h| h.host).map(|h| format!("这台 Mac：{}", h.specs())),
        Some(h.screen.clone()).filter(|s| !s.is_empty()).map(|s| format!("屏幕 {s}")),
        Some(h.memory_gb).filter(|n| *n > 0).map(|n| format!("内存 {n} GB")),
        Some(h.storage_gb).filter(|n| *n > 0).map(|n| format!("硬盘 {}", disk_text(n))),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    let mut out: Vec<String> = Some(parts.join("，")).filter(|s| !s.is_empty()).into_iter().collect();
    if h.host {
        out.push("网站看到的和这台 Mac 上的 Chrome 一样；在别的 Mac 上是那一台自己的".into());
    }
    out.into_iter().map(|l| format!("            {l}")).collect()
}

/// 终端里说配置的几行（`cca browser [账号]`、`cca browser config [账号]` 共用）。full：连屏幕、内存这些细节也说
pub fn lines(acc: &str, rec: Option<&Dict>, team: Option<&TeamConfig>, name: &str, cmd: &str, full: bool) -> Vec<String> {
    let models = models();
    let state = state_of(rec, used(acc), team);
    let mut out = Vec::new();
    let shown = crate::py::text::sh_quote(name);
    let now = rec.and_then(|r| r.dict("fingerprint")).filter(|fp| seed_of(fp).is_some());
    if let Some(h) = now.filter(|_| state != State::First).map(|fp| Hardware::of(&fp, &models)) {
        out.push(format!("  硬件配置  {}", h.title()));
        if full {
            out.extend(details(&h));
        }
    }
    let Some(c) = team else {
        if full {
            out.push("  配置来源  只在这台 Mac 上（没有 Team 给这个账号定配置）".into());
        }
        return out;
    };
    let theirs_hw = Hardware::of(&c.fp, &models);
    let theirs = if theirs_hw.host { "每台 Mac 用自己的真实硬件".to_string() } else { theirs_hw.line() };
    out.push(match state {
        State::None => return out,
        State::Synced => format!("  配置来源  和「{}」一致（{}）", c.team, who(c)),
        State::First if theirs_hw.host => {
            format!("  硬件配置  {}：第一次打开时用这台 Mac 自己的（「{}」定的，{}）", theirs_hw.title(), c.team, who(c))
        }
        State::First => format!("  硬件配置  第一次打开时用「{}」定的：{theirs}（{}）", c.team, who(c)),
        State::Pending => format!("  配置来源  「{}」换了新的一版，下次打开时换上：{theirs}（{}）", c.team, who(c)),
        State::Differs => format!("  配置来源  这台 Mac 自己的；「{}」定的是 {theirs}（{}）", c.team, who(c)),
    });
    if full && state == State::First && theirs_hw.host {
        out.extend(details(&theirs_hw));
    }
    if state == State::Differs {
        out.push(format!(
            "            换成 Team 的：{cmd} browser config team {shown}（网站会当成换了一台电脑，可能要重新验证登录）"
        ));
    }
    if full && rec.is_some_and(|r| r.dict("own").is_some()) {
        out.push(format!("            换回这台自己原来的：{cmd} browser config own {shown}"));
    }
    out
}

/// `py browser-data config 账号 peek`：给 bash 拼同意的问题。一行：状态、Team 的名字、第几版、Team 定的、现在的、这台自己原来的（没有的是 -）
pub fn peek(key: &str) -> R<()> {
    let (_, email) = parse_key(key);
    let acc = adir(key);
    let team = team_config(&crate::cmd::team::commercial::all_team_browser_views(), t(), &email);
    let rec = record_of(&acc);
    let models = models();
    let line = |fp: Option<Dict>| {
        let s = fp.filter(|fp| seed_of(fp).is_some()).map(|fp| Hardware::of(&fp, &models).line()).unwrap_or_default();
        if s.is_empty() {
            "-".to_string()
        } else {
            s
        }
    };
    out!(
        "{}\t{}\t{}\t{}\t{}\t{}",
        state_of(rec.as_ref(), used(&acc), team.as_ref()).id(),
        team.as_ref().map_or("-", |c| c.team.as_str()),
        team.as_ref().map_or("-".to_string(), |c| c.rev.to_string()),
        line(team.as_ref().map(|c| c.fp.clone())),
        line(rec.as_ref().and_then(|r| r.dict("fingerprint"))),
        line(rec.as_ref().and_then(|r| r.dict("own")))
    );
    Ok(())
}

/// `py browser-data config 账号 [team|own]`：改用 Team 定的配置、换回这台自己的。下次打开这个账号的浏览器时生效。
/// stdout：Team 的名字、换成的硬件
pub fn switch(key: &str, to: &str) -> R<()> {
    let (_, email) = parse_key(key);
    let views = crate::cmd::team::commercial::all_team_browser_views();
    let team = find_in(&views, t(), &email).and_then(|v| TeamConfig::of(v, t().name, &email));
    let was_used = used(&adir(key));
    let rec = ensure_record(key)?;
    let models = models();
    match to {
        "team" => {
            let Some(team) = team else {
                return refuse(
                    "browser_config_none",
                    "这个账号没有 Team 给它定的浏览器配置（管理员在 cca team browser-config 里定）",
                );
            };
            let state = state_of(Some(&rec), was_used, Some(&team));
            take(&rec, &team, was_used && state == State::Differs);
            save_record(key, &rec)?;
            out!("{}\t{}", team.team, Hardware::of(&team.fp, &models).line());
            Ok(())
        }
        "own" => {
            // 留着原来的就换回那一份；没留着的（一直用的就是 Team 的）照现在的样子不再跟着 Team 换
            if let Some(fp) = rec.dict("own").and_then(|fp| valid_fingerprint(&fp)) {
                rec.set("fingerprint", fp);
            } else if rec.dict("fingerprint").is_none() {
                rec.set("fingerprint", sample_apple_silicon_fingerprint());
            }
            rec.pop("own");
            rec.set("cfg", dict! { "src" => "own", "at" => time().floor() });
            save_record(key, &rec)?;
            let h = rec.dict("fingerprint").map(|fp| Hardware::of(&fp, &models).line()).unwrap_or_default();
            out!("{}\t{h}", team.map_or("-".to_string(), |c| c.team));
            Ok(())
        }
        _ => refuse("usage", "只有 team（用 Team 定的）和 own（用这台自己的）"),
    }
}

/// 这个账号的 Team 定的配置（几种工具一起看的地方用：不经 `t()`）
pub fn team_config(views: &[TeamBrowserView], tool: &Tool, email: &str) -> Option<TeamConfig> {
    find_in(views, tool, email).and_then(|v| TeamConfig::of(v, tool.name, email))
}

// ---- 管理员这一边：Team 的 config.browser_configs ----

/// 管理员定新的一份：在原来的版本号上加一
pub fn entry(prev: Option<&Dict>, fp: &Dict, by: &str) -> Option<Dict> {
    let rev = prev.and_then(|p| p.get("rev")).and_then(|n| n.as_int()).filter(|n| *n > 0).unwrap_or(0);
    let by: String = re!(r"\s+").sub(" ", by).chars().filter(|c| !c.is_control()).take(40).collect();
    Some(dict! { "rev" => (rev + 1).min(1_000_000_000), "at" => time().floor() as i64, "by" => by.trim(), "fp" => pack(fp)? })
}

/// 抽一款机型（`cca team browser-config Team new 账号 any`）：不用真实硬件，常见的机型里按权重抽一款
pub const ANY: &str = "any";

/// 一份新的配置：种子新抽，默认用真实硬件。tier、os：指定机型（目录里那一档的编号；[`ANY`] 是随便抽一款，`host` 和不写一样）、系统（同 [`pick`]）
pub fn fresh(tier: Option<&str>, os: Option<&str>) -> Result<Dict, Refused> {
    let fp = sample_apple_silicon_fingerprint();
    match tier {
        None | Some(identity::HOST) => {}
        Some(ANY) => fp.set("hardware_mode", "tier"),
        Some(id) => {
            let d = tier_named(id)?;
            identity::apply_tier(&fp, &d);
            fp.set("hardware_mode", "tier");
            // 没指定系统的：这个机型装得上的最新一版
            fp.set("os_version", identity::latest_os_version(&d));
        }
    }
    pick(&fp, None, os)
}

/// 现在是哪个机型：目录里那一档的编号，用真实硬件的是 `host`（state_view 的 `pick.model`、`target` 那一行）。读不出这台 Mac 的硬件时和
/// 网站看到的一样，是留着的那一款
fn model_of(fp: &Dict) -> String {
    if identity::host_of(fp).is_some() {
        identity::HOST.to_string()
    } else {
        fp.str("hardware_tier_id").map(|s| s.to_string()).unwrap_or_default()
    }
}

// ---- 给账号指定机型、系统（cca browser config set，docs/dev/browser.md「指定机型和系统」）----

/// 没做成的：原因码和说的话
pub type Refused = (&'static str, String);

fn tier_named(id: &str) -> Result<Dict, Refused> {
    tiers().into_iter().find(|d| d.str("id").as_deref() == Some(id)).ok_or_else(|| {
        let how = "能选的在 cca browser config models 里";
        let id: String = id.chars().filter(|c| !c.is_control()).take(40).collect();
        let why = if identity::tier_of(&id).is_some() {
            format!("「{id}」这一款不在能选的机型里了（Geekbench 单核排行前 50）：{how}")
        } else {
            format!("没有「{id}」这个机型：{how}")
        };
        ("browser_config_bad", why)
    })
}

/// 一个机型给人看的一行：`MacBook Pro (14-inch, 2024) · Apple M4 Pro · 14 核 · 20 核 GPU`
fn tier_line(d: &Dict, models: &Dict) -> String {
    let int = |k: &str| d.get(k).and_then(|v| v.as_int()).unwrap_or(0);
    let id = d.str("id").unwrap_or_default();
    Hardware {
        model: models.str(&id).map(|s| s.to_string()).unwrap_or_default(),
        chip: d.str("chip").map(|s| s.to_string()).unwrap_or_default(),
        cores: int("hardware_concurrency"),
        gpu: int("gpu_cores"),
        memory_gb: 0,
        screen: String::new(),
        os: String::new(),
        storage_gb: 0,
        host: false,
    }
    .line()
}

/// 选机型时真实硬件那一项说明的这台 Mac（要和别的机型比，只有这里和 `cca browser config 账号` 写出来）：`Apple M4 Pro · 14 核 · macOS 26.7.4`。
/// 读不出来的是 None（不给选）
pub fn host_line() -> Option<String> {
    super::host::host().map(|h| Hardware::host(&h).specs())
}

/// 在一份配置上换机型、换系统（None 的不换）：种子、存储这些别的不动。tier 是 `host` 的换成真实硬件（系统就是每台 Mac 自己的：不能另外指定）；
/// 只换机型时，现在的系统装得上就不变，装不上的用它装得上的最新一版；指定的系统要在目录里、这个机型装得上
pub fn pick(fp: &Dict, tier: Option<&str>, os: Option<&str>) -> Result<Dict, Refused> {
    let out = fp.copy();
    identity::upgrade_policy(&out); // 第 3 版以前的先换成真实硬件（打开时也会这样换）：没指定机型的就是它
    identity::settle_os_version(&out); // 没写定的先照原来的机型定下：换了机型再照种子挑的话，没说要换的系统也会变
    identity::settle_hardware(&out); // 不再给选的机型先换成接替它的那一款（打开时也会这样换）：只换系统的也照它要授权、比较
    match tier {
        // 读不出这台 Mac 的硬件（不给选这一项）：网站看到的还会是留着的那一款，不收
        Some(identity::HOST) if super::host::host().is_none() => {
            return Err(("browser_config_bad", "读不出这台电脑的硬件，用不了真实硬件：选一款机型".to_string()));
        }
        Some(identity::HOST) => out.set("hardware_mode", identity::HOST),
        Some(id) => {
            identity::apply_tier(&out, &tier_named(id)?);
            out.set("hardware_mode", "tier");
        }
        None => {}
    }
    if identity::is_host(&out) {
        return match os {
            None => Ok(out),
            Some(want) => Err((
                "browser_config_bad",
                format!(
                    "用真实硬件时系统就是每台 Mac 自己的，不能指定 macOS {}：要指定系统，先选一款机型",
                    want.chars().filter(|c| !c.is_control()).take(20).collect::<String>()
                ),
            )),
        };
    }
    let ver = match os {
        None => {
            let ver = identity::os_version_of(&out);
            let stored = out.str("os_version").map(|s| s.trim().to_string()).unwrap_or_default();
            match tier {
                // 换了机型、现在的系统它装不上：用它装得上的最新一版（cca 替人挑的都用最新的）。什么都没指定的照旧
                Some(_) if ver != stored => identity::os_versions_of(&out).last().cloned().unwrap_or(ver),
                _ => ver,
            }
        }
        Some(want) => {
            let fits = identity::os_versions_of(&out);
            match identity::find_os_version(&fits, want) {
                Some(v) => v,
                None => {
                    let h = Hardware::of(&out, &models());
                    let what = if h.model.is_empty() { h.chip.clone() } else { format!("{} · {}", h.model, h.chip) };
                    let why = match (identity::find_os_version(&identity::os_pool("macos"), want), fits.first()) {
                        (Some(v), Some(first)) => format!("{what} 装不了 macOS {v}：它最早的是 macOS {first}"),
                        _ => format!(
                            "没有 macOS {} 可选：能选的在 cca browser config models 里",
                            want.chars().filter(|c| !c.is_control()).take(20).collect::<String>()
                        ),
                    };
                    return Err(("browser_config_bad", why));
                }
            }
        }
    };
    out.set("os_version", ver);
    Ok(out)
}

/// 给账号指定机型、系统时改的是哪一份
pub struct Target {
    /// 这台设备管得了的 Team（编号、名字）：改它定的那一份，拿到账号的每台 Mac 下次打开时都换上。没有的只改这台 Mac 的：这台是成员，
    /// 或者用的是这台自己那一份
    pub team: Option<(String, String)>,
    /// 在哪一份上改：下次打开时要用的那一份；还没有的是 None
    pub base: Option<Dict>,
    /// 只改这台的、现在跟着 Team 的：改了以后不再跟着的是哪个 Team
    pub leaves: Option<String>,
}

/// rec：这台的记录；view：给了这个账号的 Team（这台设备管不管得了它在里面）
fn target_of(rec: Option<&Dict>, used: bool, team: Option<&TeamConfig>, view: Option<&Team>) -> Target {
    let state = state_of(rec, used, team);
    let mine = rec.and_then(|r| r.dict("fingerprint")).and_then(|fp| valid_fingerprint(&fp));
    let theirs = team.map(|c| c.fp.copy());
    let managed = view.filter(|t| state != State::Differs && super::setup::admin_of(t)).map(|t| (t.id.clone(), t.name.clone()));
    let follows = matches!(state, State::First | State::Pending | State::Synced);
    Target {
        leaves: team.filter(|_| managed.is_none() && follows).map(|c| c.team.clone()),
        team: managed,
        base: if matches!(state, State::First | State::Pending) { theirs.or(mine) } else { mine.or(theirs) },
    }
}

fn target(key: &str) -> Target {
    let (_, email) = parse_key(key);
    let acc = adir(key);
    let views = all_team_browser_views();
    let view = find_in(&views, t(), &email);
    let team = view.and_then(|v| TeamConfig::of(v, t().name, &email));
    target_of(record_of(&acc).as_ref(), used(&acc), team.as_ref(), view.map(|v| &v.team))
}

/// 打开时会是的样子（第 3 版以前的换成真实硬件，identity::upgrade_policy；不再给选的机型换成接替它的那一款、内存硬盘这一款卖过的，
/// identity::settle_hardware）：现在是哪一款照它说
fn settled(fp: &Dict) -> Dict {
    let out = fp.copy();
    identity::upgrade_policy(&out);
    identity::settle_hardware(&out);
    out
}

/// 在这个账号的那一份上换（还没有的新抽一份）
fn picked(base: Option<&Dict>, tier: Option<&str>, os: Option<&str>) -> Result<Dict, Refused> {
    base.map_or_else(|| fresh(tier, os), |fp| pick(fp, tier, os))
}

/// `py browser-data config 账号 target [机型|- 系统|-]`：给 bash 的：指定机型、系统改的是哪一份、会换成什么样。一行：`team` 或者 `own`（只改这台的）、
/// Team 的编号、Team 的名字（只改这台的是从此不再跟着的那个 Team）、现在的机型的编号、系统、那一行硬件、换成的那一行硬件（没指定、没变的也是 -）。
/// 指定的不行时是原因
pub fn target_line(key: &str, tier: Option<&str>, os: Option<&str>) -> R<()> {
    let x = target(key);
    let models = models();
    let next = if tier.is_none() && os.is_none() {
        None
    } else {
        match picked(x.base.as_ref(), tier, os) {
            Ok(fp) => Some(fp).filter(|fp| !x.base.as_ref().is_some_and(|b| same(b, fp))),
            Err((code, why)) => return refuse(code, why),
        }
    };
    let (tid, name) = x.team.clone().unwrap_or_else(|| ("-".into(), x.leaves.clone().unwrap_or_else(|| "-".into())));
    let dash = |s: String| if s.is_empty() { "-".to_string() } else { s };
    let (id, hw) = match &x.base {
        Some(fp) => (model_of(&settled(fp)), Some(Hardware::of(fp, &models))),
        None => (String::new(), None),
    };
    out!(
        "{}\t{tid}\t{name}\t{}\t{}\t{}\t{}",
        if x.team.is_some() { "team" } else { "own" },
        dash(id),
        dash(hw.as_ref().map(|h| h.os.clone()).unwrap_or_default()),
        dash(hw.map(|h| h.line()).unwrap_or_default()),
        dash(next.map(|fp| Hardware::of(&fp, &models).line()).unwrap_or_default())
    );
    Ok(())
}

/// `py browser-data config 账号 set 机型的编号|- 系统的版本|-`：只改这台 Mac 的（管理员给全组改的是 `py team-browser-config Team pick`），
/// 从此不跟着 Team 换（换回去是 `config team`）。下次打开时生效。stdout：`own`（没变的是 `same`）、换成的硬件。要联网（授权）：别拿着锁调
pub fn assign(key: &str, tier: Option<&str>, os: Option<&str>) -> R<()> {
    let base = target(key).base;
    let fp = match picked(base.as_ref(), tier, os) {
        Ok(fp) => fp,
        Err((code, why)) => return refuse(code, why),
    };
    let line = Hardware::of(&fp, &models()).line();
    if base.is_some_and(|b| same(&b, &fp)) {
        out!("same\t{line}");
        return Ok(());
    }
    if let Err((code, why)) = license_first(key, &fp)? {
        return refuse(code, why);
    }
    let _lock = Lock::acquire()?;
    let rec = ensure_record(key)?;
    rec.set("fingerprint", fp);
    rec.set("cfg", dict! { "src" => "own", "at" => time().floor() });
    save_record(key, &rec)?;
    out!("own\t{line}");
    Ok(())
}

/// 内核自己验授权的，换了机型要向网关另要一份（一个账号 30 天里给的份数有限）。定下来以前先要：满了就不换，原来的照常打得开；连不上网的不拦，
/// 打开时再要。换系统不用（授权不管它）。联网：别拿着 Lock 调
pub fn license_first(key: &str, fp: &Dict) -> R<Result<(), Refused>> {
    let (_, email) = parse_key(key);
    let Ok(Some(access)) = resolve_account_browser(t(), &email) else { return Ok(Ok(())) };
    let strict = super::setup::browser_of(key, true)
        .is_some_and(|b| b.kind == KernelKind::CcaChromium && kernel::license_level(&b.app_path) > 0);
    let Some(want) = Want::of(&access, fp).filter(|_| strict) else { return Ok(Ok(())) };
    if record_of(&adir(key)).is_some_and(|rec| want.held(&rec).is_some()) {
        return Ok(Ok(()));
    }
    Ok(match want.get(key)? {
        Err((code, why)) if code == "browser_quota" => Err((code, why)),
        _ => Ok(()),
    })
}

/// `py browser-data models all|show|机型的编号`：能指定的机型和系统。all 是给 bash 的（编号、名字、最早的系统），show 给人看，写一个编号是它装得上的
/// 系统（新的在前，一行一个）。读得出这台 Mac 的硬件时，最前面是用它的真实硬件（过验证，默认的）：编号 `host`，最早的系统那一栏空着
/// （系统就是每台 Mac 自己的，`models host` 是这台的那一个）
pub fn cmd_models(which: &str) -> R<()> {
    let (tiers, models, host) = (tiers(), models(), host_line());
    match which {
        "all" => {
            if let Some(line) = &host {
                out!("{}	{line}	", identity::HOST);
            }
            for d in &tiers {
                let first = identity::os_versions_for(d).first().cloned().unwrap_or_default();
                out!("{}\t{}\t{first}", d.at("id").py_str(), tier_line(d, &models));
            }
        }
        "show" => {
            let width = crate::py::uni::width;
            let rows: Vec<(String, String, String)> = tiers
                .iter()
                .map(|d| {
                    (d.at("id").py_str(), tier_line(d, &models), identity::os_versions_for(d).first().cloned().unwrap_or_default())
                })
                .collect();
            let wide = |f: &dyn Fn(&(String, String, String)) -> usize| rows.iter().map(f).max().unwrap_or(0);
            let (a, b) = (wide(&|r| width(&r.0)).max(width(identity::HOST)), wide(&|r| width(&r.1)));
            if let Some(line) = &host {
                out!("默认用这台 Mac 的真实硬件（过验证：和这台 Mac 上的 Chrome 一样，最少被要求做人机验证；每台 Mac 用自己的）：");
                out!("  {}{}  {line}", identity::HOST, " ".repeat(a - width(identity::HOST)));
            }
            out!("能指定的机型（网站看到的就是这样一台电脑）：");
            for (id, line, first) in &rows {
                out!("  {id}{}  {line}{}  macOS {first} 起", " ".repeat(a - width(id)), " ".repeat(b - width(line)));
            }
            out!("能指定的 macOS：");
            for part in identity::os_pool("macos").chunks(8) {
                out!("  {}", part.join("  "));
            }
        }
        identity::HOST => {
            if let Some(h) = super::host::host() {
                out!("{}", h.os);
            }
        }
        id => match tier_named(id) {
            Ok(d) => {
                for v in identity::os_versions_for(&d).iter().rev() {
                    out!("{v}");
                }
            }
            Err((code, why)) => return refuse(code, why),
        },
    }
    Ok(())
}

/// 能指定的机型和系统，给手机的（status.rs）：`{"models": [{id, name, from}], "systems": [旧的在前], "host"?: 这台的真实硬件}`，`from` 是它装得上的从
/// systems 的第几个开始；`host`（4.1.6 起，读得出这台的硬件时）：能选用这台 Mac 的真实硬件（机型 `host`，不带系统），是它给人看的一行
pub fn catalog_doc() -> Dict {
    let (pool, models) = (identity::os_pool("macos"), models());
    let list = crate::py::obj::List::new();
    for d in tiers() {
        let from = pool.len().saturating_sub(identity::os_versions_for(&d).len());
        list.push(dict! { "id" => d.at("id"), "name" => tier_line(&d, &models), "from" => from as i64 });
    }
    let out = dict! { "models" => list, "systems" => crate::py::obj::str_list(&pool) };
    if let Some(line) = host_line() {
        out.set("host", line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn team(fp: &Dict, rev: i64) -> TeamConfig {
        let e = entry(None, fp, "mac").expect("有种子");
        e.set("rev", rev);
        TeamConfig::read("t1", "个人组", &e).expect("样子对")
    }

    #[test]
    fn packing_loses_nothing_and_stays_small() {
        for _ in 0..40 {
            let fp = sample_apple_silicon_fingerprint();
            let packed = pack(&fp).expect("有种子");
            let text = json::dumps(&V::Dict(packed.clone()), json::Fmt::new().utf8().compact());
            assert!(text.len() < 320, "{} 字节：{text}", text.len());
            let back = unpack(&packed).expect("自己打的拆得开");
            assert!(!back.str("os_version").unwrap_or_default().is_empty(), "macOS 的版本要定下来");
            assert!(V::Dict(back).py_eq(&V::Dict(fp)), "{text}");
        }
    }

    #[test]
    fn every_field_survives_when_it_is_not_the_default() {
        let fp = fresh(Some("apple-m4-pro-mbp14-12c"), None).expect("认得的机型"); // 装得上 26.1.0 的
        for (k, v) in [
            ("os_version", V::from("26.1.0")),
            ("canvas_noise", V::Bool(true)),
            ("anti_tamper_mode", V::Bool(false)),
            ("device_scale_factor", V::from(1.25)),
            ("webgl_renderer", V::from("ANGLE (Apple, ANGLE Metal Renderer: Apple M9, Unspecified Version)")),
            ("version_policy", V::from("locked")),
            ("brand_version", V::from("159.0.8154.112")),
            ("latitude", V::from(37.7749)),
            ("longitude", V::from(-122.4194)),
            ("accuracy", V::from(35.0)),
        ] {
            fp.set(k, v);
        }
        let back = unpack(&pack(&fp).expect("有种子")).expect("拆得开");
        assert!(V::Dict(back).py_eq(&V::Dict(fp)));
    }

    #[test]
    fn a_bad_field_refuses_the_whole_config() {
        let packed = pack(&sample_apple_silicon_fingerprint()).expect("有种子");
        for (k, v) in [
            ("hardware_concurrency", V::Int(0)),
            ("screen_width", V::from("1512")),
            ("chip", V::from("Apple\nM4")),
            ("latitude", V::from(123.0)),
            ("canvas_noise", V::Int(1)),
            ("fp_v", V::Int(0)),
            ("device_memory", V::Int(64)),
            ("memory_gb", V::from("16")),
        ] {
            let bad = packed.copy();
            bad.set(k, v.clone());
            assert!(unpack(&bad).is_none(), "{k} = {}", v.py_repr());
        }
        let newer = packed.copy();
        newer.set("some_day", "x");
        assert!(unpack(&newer).is_some(), "以后加的键不算错");
        assert!(unpack(&Dict::new()).is_none(), "没有种子不算配置");
        let e = entry(None, &sample_apple_silicon_fingerprint(), "mac").expect("有种子");
        assert!(entry_ok(&V::Dict(e.copy())));
        e.set("rev", 0);
        assert!(!entry_ok(&V::Dict(e)));
    }

    #[test]
    fn a_device_that_uses_its_own_is_never_switched_silently() {
        let (mine, theirs) = (sample_apple_silicon_fingerprint(), sample_apple_silicon_fingerprint());
        let cfg = team(&theirs, 1);
        let rec = dict! { "fingerprint" => mine.clone() };
        assert_eq!(state_of(Some(&rec), true, Some(&cfg)), State::Differs);
        assert_eq!(state_of(Some(&rec), false, Some(&cfg)), State::First, "还没打开过：直接用 Team 的");
        assert_eq!(state_of(None, false, Some(&cfg)), State::First);
        assert_eq!(state_of(Some(&rec), true, None), State::None);

        take(&rec, &cfg, true);
        assert_eq!(state_of(Some(&rec), true, Some(&cfg)), State::Synced);
        assert!(rec.dict("own").is_some_and(|o| V::Dict(o).py_eq(&V::Dict(mine.clone()))), "原来的留着");
        // Team 换了一版：跟着它的下次打开时换上；说过用自己的不跟
        let next = team(&sample_apple_silicon_fingerprint(), 2);
        assert_eq!(state_of(Some(&rec), true, Some(&next)), State::Pending);
        rec.set("cfg", dict! { "src" => "own", "at" => 1 });
        assert_eq!(state_of(Some(&rec), true, Some(&next)), State::Differs);
    }

    #[test]
    fn the_admins_own_browser_counts_as_synced() {
        // 管理员这台的那一份发给了 Team：以前的记录里没写定 macOS 版本、没有 cfg，也认得出是同一份
        let fp = sample_apple_silicon_fingerprint();
        fp.set("os_version", "");
        let rec = dict! { "fingerprint" => fp.clone() };
        assert_eq!(state_of(Some(&rec), true, Some(&team(&fp, 1))), State::Synced);
        // 换到另一个 Team、它定的不一样：不悄悄换
        let mut other = team(&sample_apple_silicon_fingerprint(), 1);
        other.tid = "t2".into();
        take(&rec, &team(&fp, 1), false);
        assert_eq!(state_of(Some(&rec), true, Some(&other)), State::Differs);
    }

    #[test]
    fn the_old_noise_policy_never_travels() {
        // 4.1.0-beta.3 及以前的记录：没有 fp_v、带着默认噪声，打开浏览器时才就地升级
        let old = sample_apple_silicon_fingerprint();
        old.pop("fp_v");
        for k in ["canvas_noise", "audio_noise", "client_rects_noise", "fonts_noise"] {
            old.set(k, true);
        }
        old.set("anti_tamper_mode", false);
        let cfg = team(&old, 1);
        assert!(!cfg.fp.truthy("canvas_noise") && cfg.fp.truthy("anti_tamper_mode"), "旧的噪声不发给别的设备");
        let rec = dict! { "fingerprint" => old.clone() };
        assert_eq!(state_of(Some(&rec), true, Some(&cfg)), State::Synced, "还没升级的这台不说成不一样");
        rec.set("fingerprint", valid_fingerprint(&old).expect("有种子"));
        assert_eq!(state_of(Some(&rec), true, Some(&cfg)), State::Synced, "升级以后还是同一份");
        assert!(old.truthy("canvas_noise"), "比较、打包不改记录");
        // 以后的 cca 换了策略：照它写的收下，不按这一版的改
        let later = identity::FINGERPRINT_POLICY_VERSION + 1;
        let newer = unpack(&dict! { "seed" => 7, "fp_v" => later, "canvas_noise" => true }).expect("认得的项都合规矩");
        assert_eq!((newer.get("fp_v").and_then(|v| v.as_int()), newer.truthy("canvas_noise")), (Some(later), true));
        assert!(!identity::is_host(&newer), "也不替它换成真实硬件");
    }

    #[test]
    fn the_real_hardware_by_default() {
        use crate::cmd::browser::host::tests::{mini, with_host};
        with_host(Some(mini()), || {
            // 新的一份、Team 新定的：用真实硬件；指定 any 的是随便一款机型
            let fp = fresh(None, None).expect("抽得出");
            assert!(identity::is_host(&fp) && !identity::is_host(&fresh(Some(ANY), None).expect("抽得出")));
            let h = Hardware::of(&fp, &models());
            assert_eq!((h.line().as_str(), h.title().as_str()), ("真实硬件", "真实硬件（过验证）"), "不写这台 Mac 的芯片和系统");
            assert_eq!(host_line().as_deref(), Some("Apple M4 Pro · 14 核 · macOS 26.7.4"), "选机型时写出来，好和别的比");
            assert_eq!((h.memory_gb, h.storage_gb, h.host, h.screen.as_str()), (24, 1024, true, ""), "硬盘照卖的那一档说");
            let brief = team(&fp, 1).brief(&models()).as_dict().expect("摘要是字典");
            assert!(
                brief.truthy("host") && matches!(brief.get("chip"), Some(V::None)) && matches!(brief.get("os"), Some(V::None)),
                "Team 摘要不写本机芯片和系统：{brief:?}"
            );
            // 打包带着它和留着的那一款机型（旧版的 cca 照机型那几项），拆开还是它
            let packed = pack(&fp).expect("有种子");
            assert_eq!(
                (packed.str("hardware_mode").as_deref(), packed.get("fp_v").and_then(|v| v.as_int())),
                (Some("host"), Some(3))
            );
            let back = unpack(&packed).expect("样子对");
            assert!(same(&fp, &back) && identity::is_host(&back));
            for k in ["hardware_tier_id", "chip", "screen_width", "webgl_renderer", "memory_gb"] {
                assert!(back.at(k).py_eq(&fp.at(k)), "{k}");
            }
            // 4.1.5 及以前定的（第 2 版、没写 hardware_mode）：收到的时候就换成真实硬件，和这台还没换的记录算同一份
            let old = fp.copy();
            old.set("fp_v", 2);
            old.pop("hardware_mode");
            let packed_old = pack(&old).expect("有种子");
            assert!(identity::is_host(&unpack(&packed_old).expect("样子对")), "打包时就升级");
            let cfg = team(&old, 1);
            assert!(identity::is_host(&cfg.fp));
            assert_eq!(state_of(Some(&dict! { "fingerprint" => old.clone() }), true, Some(&cfg)), State::Synced);
            // 指定：换成一款机型、再换回真实硬件；真实硬件不能另外指定系统
            let tier = pick(&fp, Some("apple-m4-pro-mbp14-12c"), None).expect("认得的机型");
            assert!(!identity::is_host(&tier) && !same(&fp, &tier));
            assert_eq!(Hardware::of(&tier, &models()).model, "MacBook Pro (14-inch, 2024)");
            let again = pick(&tier, Some(identity::HOST), None).expect("换回真实硬件");
            assert!(
                identity::is_host(&again) && again.str("hardware_tier_id").as_deref() == Some("apple-m4-pro-mbp14-12c"),
                "机型那几项留着"
            );
            assert_eq!(pick(&fp, None, Some("26.6")).expect_err("系统是每台自己的").0, "browser_config_bad");
            assert_eq!(pick(&tier, Some(identity::HOST), Some("26.6")).expect_err("同上").0, "browser_config_bad");
            assert!(!identity::is_host(&pick(&tier, None, Some("26.6")).expect("机型的照旧能换系统")));
        });
        // 读不出这台的硬件（Linux 上）：照留着的那一款机型说
        let fp = with_host(Some(mini()), || fresh(None, None).expect("抽得出"));
        assert!(!with_host(None, || Hardware::of(&fp, &models())).host);
        // 读不出来时不给换成真实硬件；现在是哪一款照网站看到的那一款说
        let tier = with_host(Some(mini()), || pick(&fp, Some("apple-m4-pro-mbp14-12c"), None).expect("认得的机型"));
        assert_eq!(with_host(None, || pick(&tier, Some(identity::HOST), None)).expect_err("读不出来").0, "browser_config_bad");
        assert_eq!(with_host(None, || model_of(&fp)), fp.str("hardware_tier_id").map(|s| s.to_string()).unwrap_or_default());
        assert_eq!(with_host(Some(mini()), || model_of(&fp)), identity::HOST);
    }

    #[test]
    fn hardware_is_readable() {
        let d = tiers().into_iter().find(|d| d.str("id").as_deref() == Some("apple-m4-pro-mbp14-12c")).expect("内置目录里有");
        let fp = fresh(d.str("id").as_deref(), Some("26.6")).expect("认得的机型");
        let h = Hardware::of(&fp, &models());
        assert_eq!(h.line(), "MacBook Pro (14-inch, 2024) · Apple M4 Pro · 12 核 · 16 核 GPU · macOS 26.6.0");
        assert_eq!(h.screen, "1512×982");
        assert!(sold(&d, "memory_gb").contains(&h.memory_gb) && sold(&d, "storage_gb").contains(&h.storage_gb), "{h:?}");
        assert_eq!(h.os, "26.6.0");
        // 4.1.1 及以前抽的：内存没写、网页读到的一律 8，硬盘不看机型。照打开以前会换成的那样说：这一款卖过的
        let old = fp.copy();
        for (k, v) in [("device_memory", 8), ("storage_quota_gb", 256)] {
            old.set(k, v);
        }
        old.pop("memory_gb");
        let h = Hardware::of(&old, &models());
        let up = sold(&d, "storage_gb").into_iter().filter(|g| *g >= 256).min();
        assert!(sold(&d, "memory_gb").contains(&h.memory_gb) && Some(h.storage_gb) == up, "{h:?}");
        assert!(old.get("memory_gb").is_none(), "给人看不改记录");
        assert_eq!((disk_text(512), disk_text(2048), disk_text(1536)), ("512 GB".into(), "2 TB".into(), "1536 GB".into()));
        assert_eq!(fresh(Some("no-such-mac"), None).expect_err("不认得的").0, "browser_config_bad");
    }

    /// 这一款卖过的内存或硬盘（目录里写的）
    fn sold(tier: &Dict, k: &str) -> Vec<i64> {
        tier.list(k).map(|l| l.items().iter().filter_map(|v| v.as_int()).collect()).unwrap_or_default()
    }

    /// 除了机型那几项和系统，两份是一样的；内存、硬盘新的那一款也卖的不变，不卖的换成它卖的
    fn same_seed_parts(a: &Dict, b: &Dict) {
        for k in ["seed", "canvas_noise", "version_policy", "brand"] {
            assert!(a.at(k).py_eq(&b.at(k)), "{k}");
        }
        let id = b.str("hardware_tier_id");
        let tier = tiers().into_iter().find(|d| d.str("id") == id).expect("内置目录里有");
        for (k, opts) in [("memory_gb", "memory_gb"), ("storage_quota_gb", "storage_gb")] {
            let (had, has, sold) = (a.at(k).as_int(), b.at(k).as_int().unwrap_or(0), sold(&tier, opts));
            assert!(sold.contains(&has), "{k} = {has}");
            if had.is_some_and(|v| sold.contains(&v)) {
                assert_eq!(Some(has), had, "{k}");
            }
        }
    }

    #[test]
    fn picking_a_mac_and_a_system() {
        let m3 = fresh(Some("apple-m4-pro-mbp14-12c"), Some("15.7.9")).expect("装得上");
        // 只换系统：机型、种子都不动
        let up = pick(&m3, None, Some("26.6")).expect("装得上");
        assert_eq!(up.str("os_version").as_deref(), Some("26.6.0"));
        assert_eq!(up.str("hardware_tier_id"), m3.str("hardware_tier_id"));
        same_seed_parts(&m3, &up);
        assert!(!same(&m3, &up), "换了系统不是同一份");
        // 只换机型：现在的系统装得上就不变，装不上的用它装得上的最新一版
        let m4 = pick(&m3, Some("apple-m4-mbp14"), None).expect("认得的机型");
        assert_eq!((m4.str("os_version").as_deref(), m4.str("chip").as_deref()), (Some("15.7.9"), Some("Apple M4")));
        same_seed_parts(&m3, &m4);
        let m6 = pick(&m3, Some("apple-m6-mbp14"), None).expect("认得的机型");
        assert_eq!(m6.str("os_version"), identity::os_versions_of(&m6).last().map(|s| s.as_str().into()));
        assert!(identity::os_versions_of(&m6).len() > 1, "M6 装得上不止一版：最新的和最早的不一样，测得出来");
        // 一起指定；写的是装不上的系统：说清楚最早是哪一版，不悄悄换一个
        let both = pick(&m3, Some("apple-m5-mbp14"), Some("26.5.1")).expect("装得上");
        assert_eq!(
            Hardware::of(&both, &models()).line(),
            "MacBook Pro (14-inch, 2025) · Apple M5 · 10 核 · 10 核 GPU · macOS 26.5.1"
        );
        let (code, why) = pick(&m3, Some("apple-m6-mbp14"), Some("15.7.9")).expect_err("M6 装不了 macOS 15");
        assert_eq!(code, "browser_config_bad");
        assert!(why.contains("macOS 15.7.9") && why.contains("macOS 27.2.0"), "{why}");
        // 不在能选的里的（写错的、占有率低的 26.3.1）：说能选的在哪
        for bad in ["10.15.7", "x", "26.3.1.1", "99", "26.3.1"] {
            let (_, why) = pick(&m3, None, Some(bad)).expect_err(bad);
            assert!(why.contains("config models"), "{why}");
        }
        // 原来那一份没写定系统的（4.1.0-beta.5 及以前）：换机型不会顺手换了系统
        let old = m3.copy();
        old.set("os_version", "");
        let was = identity::os_version_of(&old);
        let now = pick(&old, Some("apple-m4-mbp14"), None).expect("认得的机型");
        assert_eq!(now.str("os_version").as_deref(), Some(was.as_str()));
        // 什么都不指定：还是同一份
        assert!(same(&m3, &pick(&m3, None, None).expect("没什么要查的")));
    }

    #[test]
    fn models_that_left_the_fifty_cannot_be_picked() {
        // 不给选了（掉出 Geekbench 单核排行前 50）：说清楚，不当成不认得
        let (code, why) = fresh(Some("apple-m3-pro-mbp14"), None).expect_err("不给选了");
        assert_eq!(code, "browser_config_bad");
        assert!(why.contains("不在能选的机型里了") && why.contains("config models"), "{why}");
        assert!(!tiers().iter().any(|d| d.str("id").as_deref() == Some("apple-m3-pro-mbp14")));
        assert!(!catalog_doc()
            .list("models")
            .expect("有")
            .items()
            .iter()
            .filter_map(|v| v.as_dict())
            .any(|m| m.at("id").py_str() == "apple-m3-pro-mbp14"));
        // 用着它的：只换系统时机型换成接替它的那一款（打开时也会这样换），说的、比的、要授权的都是换了以后的
        let old = fresh(Some("apple-m4-pro-mbp14-12c"), Some("15.7.9")).expect("装得上");
        identity::apply_tier(&old, &identity::tier_of("apple-m3-pro-mbp14").expect("还认得"));
        let next = identity::tier_of("apple-m3-pro-mbp14").and_then(|t| t.str("replaced_by").map(|s| s.to_string())).expect("有");
        let up = pick(&old, None, Some("26.6")).expect("装得上");
        assert_eq!(
            (up.str("hardware_tier_id").map(|s| s.to_string()), up.str("os_version").as_deref()),
            (Some(next.clone()), Some("26.6.0"))
        );
        assert!(same(&settled(&old), &pick(&old, None, None).expect("没什么要查的")), "没指定什么：就是打开时会换成的那一份");
        assert_eq!(Hardware::of(&old, &models()).line(), Hardware::of(&settled(&old), &models()).line(), "给人看的是换了以后的");
    }

    #[test]
    fn new_configs_use_the_newest_macos() {
        let newest = |id: &str| {
            tiers()
                .into_iter()
                .find(|d| d.str("id").as_deref() == Some(id))
                .and_then(|d| identity::os_versions_for(&d).last().cloned())
        };
        for _ in 0..40 {
            let fp = sample_apple_silicon_fingerprint();
            let id = fp.str("hardware_tier_id").unwrap_or_default().to_string();
            assert_eq!(fp.str("os_version").map(|s| s.to_string()), newest(&id), "新抽的：{id}");
        }
        for d in tiers() {
            let id = d.str("id").unwrap_or_default().to_string();
            let fp = fresh(Some(&id), None).expect("认得的机型");
            assert_eq!(fp.str("os_version").map(|s| s.to_string()), newest(&id), "只指定机型的：{id}");
        }
        // 自己选的、以前定下的照旧：目录里有了新的也不跟着变，不在能选的里了（只留占有率高的，15.3.1 拿掉了）也不变
        for was in ["15.8.3", "15.3.1"] {
            let old = fresh(Some("apple-m4-mbp14"), Some("15.8.3")).expect("装得上");
            old.set("os_version", was);
            assert_eq!(
                (identity::os_version_of(&old), pick(&old, None, None).expect("没什么要查的").str("os_version")),
                (was.into(), Some(was.into()))
            );
        }
    }

    #[test]
    fn the_listed_systems_are_the_ones_that_can_be_picked() {
        let pool = identity::os_pool("macos");
        let doc = catalog_doc();
        let systems = doc.list("systems").expect("有");
        assert_eq!(systems.len(), pool.len());
        for m in doc.list("models").expect("有").items().iter().filter_map(|v| v.as_dict()) {
            let id = m.str("id").expect("有编号").to_string();
            let from = m.at("from").as_int().expect("有") as usize;
            assert!(m.str("name").is_some_and(|n| n.contains(" · Apple ") && n.ends_with("核 GPU")), "{id}");
            let base = fresh(Some(&id), None).expect("认得的机型");
            for (i, v) in pool.iter().enumerate() {
                assert_eq!(pick(&base, None, Some(v)).is_ok(), i >= from, "{id} {v}");
            }
        }
    }

    #[test]
    fn who_gets_the_change() {
        let t = |role| Team {
            id: "t1".into(),
            name: "个人组".into(),
            url: String::new(),
            pins: Vec::new(),
            root: String::new(),
            role,
            dev: String::new(),
            device: String::new(),
            raw: Dict::new(),
        };
        use crate::core::team::Role;
        let (mine, theirs) = (sample_apple_silicon_fingerprint(), sample_apple_silicon_fingerprint());
        let cfg = team(&theirs, 1);
        let rec = dict! { "fingerprint" => mine.clone() };
        let is = |x: Target, team: bool, fp: &Dict| {
            assert_eq!(x.team.is_some(), team);
            assert!(x.base.is_some_and(|b| same(&b, fp)));
        };
        // 管理员：改 Team 的那一份；还没打开过的、等着换新版的在 Team 那一份上改
        is(target_of(None, false, Some(&cfg), Some(&t(Role::Admin))), true, &theirs);
        is(target_of(Some(&rec), false, Some(&cfg), Some(&t(Role::Admin))), true, &theirs);
        // Team 还没定过：在这台正在用的上面改，定给 Team
        is(target_of(Some(&rec), true, None, Some(&t(Role::Admin))), true, &mine);
        // 这台用的是自己那一份（和 Team 的不一样）：只改这台的，管理员也一样
        is(target_of(Some(&rec), true, Some(&cfg), Some(&t(Role::Admin))), false, &mine);
        // 成员：只改这台的
        is(target_of(Some(&rec), true, None, Some(&t(Role::Member))), false, &mine);
        is(target_of(None, false, Some(&cfg), Some(&t(Role::Member))), false, &theirs);
        assert!(target_of(None, false, None, Some(&t(Role::Admin))).base.is_none(), "从来没有过的：新抽一份");
    }
}
