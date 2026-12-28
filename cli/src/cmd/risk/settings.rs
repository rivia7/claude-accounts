//! 账号风控的可调设置（`config.json` 的 `risk` 一节，默认的不写，都是默认时整项去掉）：
//! - `claude` / `codex` / `agy`：这种工具的官方账号查不查（打分、标签、疑似封禁）。默认只查 Claude（`WATCH`，维护者 2026-12-25 定的），
//!   ChatGPT、Gemini 想查的自己打开；关着的只留确认过封禁以后的 30 天保护（`model::watched_report`）
//! - `intercept`：查着的工具，启动前遇到高危硬冲突时问不问（`RiskSettings::asks`）。默认 `false`（维护者 2026-12-26 定的：「修改默认为关闭
//!   风险检查，但会统计 Claude 账号的风险」）：打分、标签、关联不看它；账号自己封了、落在烧毁出口上的，关着也硬阻断。下面三项只在它开着时用
//! - `cooldown`：同仓库跨官方账号切号接力的冷却窗口（分钟，默认 `5`，`0` 是不拦同仓切号）
//! - `travel`：同一官方账号跨国出口跳变（不可能旅行）的判定窗口（分钟，默认 `60`，`0` 是不拦跨国跳变）
//! - `quarantine`：死号仓库替身隔离期（小时，默认 `48`，`0` 是不拦死号仓库隔离期）
//! - `safeguard`：Claude 账号触发 SafeGuard 以后提不提醒（safeguard.rs，默认 `true`）。关着的次数照样统计；和 `claude`（查不查）、`intercept`
//!   没有关系：它只提醒，不拦、不问
//!
//! 测试环境变量 `CCA_RISK`：`off` / `0` 整个关掉启动前拦截与列表高风险标记（回归的 `run` 默认带 `off`，避免假环境多账号同 IP 干扰旧用例），
//! 或逗号分隔覆盖单项（如 `codex=1,intercept=1,cooldown=5,travel=60,quarantine=48`）。

use crate::core::base::{Lock, CFG};
use crate::core::ctx::cfg_save;
use crate::core::model::cfg_load;
use crate::core::tool::{tools, Tool};
use crate::dict;
use crate::py::fs::load_quiet;
use crate::py::obj::{Dict, List, V};
use crate::py::proc::getenv;
use crate::py::text;
use crate::py::{exit, R};

pub const CFG_KEY: &str = "risk";

/// 哪种工具的官方账号查（项的名字就是工具的）、默认查不查，照 TOOLS 的先后
pub const WATCH: [(&str, bool); 3] = [("claude", true), ("codex", false), ("agy", false)];

/// 启动前问不问，默认不问
pub const INTERCEPT: bool = false;

/// 触发 SafeGuard 以后提不提醒，默认提醒
pub const SAFEGUARD: bool = true;

/// 这个项是不是「哪种工具查」（远程管理的 `i`、`cca risk set` 的项）
pub fn watch_key(key: &str) -> Option<&'static str> {
    WATCH.iter().find(|(k, _)| *k == key).map(|(k, _)| *k)
}

fn watch_at(key: &str) -> Option<usize> {
    WATCH.iter().position(|(k, _)| *k == key)
}

/// 只有开、关的那几项（远程管理的 `i` 带 `on` 的）
pub fn switch_key(key: &str) -> Option<&'static str> {
    ["intercept", "safeguard"].into_iter().find(|k| *k == key).or_else(|| watch_key(key))
}

/// 只有开、关的那几项默认是什么：启动前问不问、触发 SafeGuard 以后提不提醒、哪种工具查；别的项（数）是 None
fn switch_default(key: &str) -> Option<bool> {
    match key {
        "intercept" => Some(INTERCEPT),
        "safeguard" => Some(SAFEGUARD),
        _ => WATCH.iter().find(|(k, _)| *k == key).map(|(_, on)| *on),
    }
}

/// 开关的写法（命令行、`CCA_RISK`）
fn on_off(v: &str) -> Option<bool> {
    match v {
        "1" | "on" | "true" => Some(true),
        "0" | "off" | "false" => Some(false),
        _ => None,
    }
}

pub struct IntKnob {
    pub key: &'static str,
    pub default: i64,
    pub max: i64,
    pub unit: &'static str,
    pub choices: &'static [i64],
}

pub const INT_KNOBS: [IntKnob; 3] = [
    IntKnob { key: "cooldown", default: 5, max: 240, unit: "minutes", choices: &[0, 1, 3, 5, 10, 15, 30, 60] },
    IntKnob { key: "travel", default: 60, max: 1440, unit: "minutes", choices: &[0, 15, 30, 60, 120, 180, 360] },
    IntKnob { key: "quarantine", default: 48, max: 720, unit: "hours", choices: &[0, 12, 24, 48, 72, 168] },
];

pub fn int_knob(key: &str) -> Option<&'static IntKnob> {
    INT_KNOBS.iter().find(|k| k.key == key)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RiskSettings {
    /// 哪种工具的官方账号查，照 `WATCH` 的先后（看 `watches`）
    pub watch: [bool; 3],
    pub intercept: bool,
    pub cooldown_mins: i64,
    pub travel_mins: i64,
    pub quarantine_hours: i64,
    /// 触发 SafeGuard 以后提不提醒（看 `reminds`）
    pub safeguard: bool,
    /// `CCA_RISK=off`：测试沙箱里整个关闭风控拦截与列表尾注
    pub env_off: bool,
}

impl Default for RiskSettings {
    fn default() -> Self {
        Self {
            watch: WATCH.map(|(_, on)| on),
            intercept: INTERCEPT,
            cooldown_mins: 5,
            travel_mins: 60,
            quarantine_hours: 48,
            safeguard: SAFEGUARD,
            env_off: false,
        }
    }
}

impl RiskSettings {
    /// 这种工具的官方账号查不查：关着的不打分、不标、不认疑似封禁，启动前也不问
    pub fn watches(&self, tool: &Tool) -> bool {
        watch_at(tool.name).is_some_and(|i| self.watch[i])
    }

    /// 这种工具的官方账号启动前查不查、问不问（也就要不要去问 Team 的服务器别的设备在不在用）：只查着、没开启动前检查的只打分
    pub fn asks(&self, tool: &Tool) -> bool {
        self.intercept && self.watches(tool)
    }

    /// 触发 SafeGuard 以后提不提醒
    pub fn reminds(&self) -> bool {
        self.safeguard && !self.env_off
    }

    pub fn from_cfg(c: &Dict) -> Self {
        let mut s = Self::default();
        if let Some(d) = c.dict(CFG_KEY) {
            for (i, (k, _)) in WATCH.iter().enumerate() {
                if let Some(b) = d.get(k).and_then(|v| v.as_bool()) {
                    s.watch[i] = b;
                }
            }
            if let Some(b) = d.get("intercept").and_then(|v| v.as_bool()) {
                s.intercept = b;
            }
            if let Some(b) = d.get("safeguard").and_then(|v| v.as_bool()) {
                s.safeguard = b;
            }
            for k in &INT_KNOBS {
                if let Some(n) = d.get(k.key).and_then(|v| v.as_int()).filter(|n| (0..=k.max).contains(n)) {
                    match k.key {
                        "cooldown" => s.cooldown_mins = n,
                        "travel" => s.travel_mins = n,
                        "quarantine" => s.quarantine_hours = n,
                        _ => {}
                    }
                }
            }
        }
        s
    }

    pub fn current() -> Self {
        let base = if cfg!(test) {
            Self::default()
        } else {
            Self::from_cfg(&load_quiet(&CFG).and_then(|v| v.as_dict()).unwrap_or_default())
        };
        Self::apply_spec(base, getenv("CCA_RISK").as_deref())
    }

    pub fn current_with_cfg(c: &Dict) -> Self {
        Self::apply_spec(Self::from_cfg(c), getenv("CCA_RISK").as_deref())
    }

    pub fn apply_spec(mut base: Self, spec: Option<&str>) -> Self {
        let Some(raw) = spec.map(str::trim).filter(|s| !s.is_empty()) else {
            return base;
        };
        if matches!(raw, "off" | "0" | "false") {
            base.intercept = false;
            base.env_off = true;
            return base;
        }
        if matches!(raw, "on" | "1" | "true") {
            base.env_off = false;
            return base;
        }
        for item in raw.split(',') {
            let (k, _, v) = text::partition(item.trim(), "=");
            let (k, v) = (k.trim(), v.trim());
            if let Some(i) = watch_at(k) {
                base.watch[i] = on_off(v).unwrap_or(base.watch[i]);
                continue;
            }
            match k {
                "intercept" => base.intercept = on_off(v).unwrap_or(base.intercept),
                "safeguard" => base.safeguard = on_off(v).unwrap_or(base.safeguard),
                "cooldown" => {
                    if let Some(n) = text::to_int(v).filter(|n| (0..=240).contains(n)) {
                        base.cooldown_mins = n;
                    }
                }
                "travel" => {
                    if let Some(n) = text::to_int(v).filter(|n| (0..=1440).contains(n)) {
                        base.travel_mins = n;
                    }
                }
                "quarantine" => {
                    if let Some(n) = text::to_int(v).filter(|n| (0..=720).contains(n)) {
                        base.quarantine_hours = n;
                    }
                }
                _ => {}
            }
        }
        base
    }

    pub fn knob_val(&self, key: &str) -> Option<i64> {
        match key {
            "cooldown" => Some(self.cooldown_mins),
            "travel" => Some(self.travel_mins),
            "quarantine" => Some(self.quarantine_hours),
            _ => None,
        }
    }
}

/// `_gui state` 的 `config.risk`
pub fn doc(c: &Dict) -> Dict {
    let s = RiskSettings::from_cfg(c);
    let out = dict! {
        "intercept" => dict! { "value" => s.intercept, "default" => INTERCEPT },
        "safeguard" => dict! { "value" => s.safeguard, "default" => SAFEGUARD },
    };
    for ((k, default), on) in WATCH.iter().zip(s.watch) {
        out.set(*k, dict! { "value" => on, "default" => *default });
    }
    for k in &INT_KNOBS {
        let val = s.knob_val(k.key).unwrap_or(k.default);
        out.set(
            k.key,
            dict! {
                "value" => val,
                "default" => k.default,
                "max" => k.max,
                "unit" => k.unit,
                "choices" => List::from_vec(k.choices.iter().map(|&n| V::Int(n)).collect()),
            },
        );
    }
    out
}

/// 改完一项后说的那句（四端共用同一套口径）
pub fn describe(key: &str, s: &RiskSettings) -> String {
    if let Some(tool) = watch_key(key).and_then(|k| tools().iter().find(|t| t.name == k)) {
        return if s.watches(tool) {
            let first = if s.asks(tool) { "，启动前先检查" } else { "" };
            format!("{} 账号的风控检测已打开：显示风险评分{first}", tool.label)
        } else {
            format!("{} 账号的风控检测已关闭：不评分，启动前也不检查（已封号的账号和它用过的出口仍然不能用）", tool.label)
        };
    }
    // 三项间隔只在启动前检查时用：关着的时候改了，说一句什么时候才用得上
    let later = if s.intercept { "" } else { "（打开启动前检查后才用得上）" };
    let gap = |n: i64, what: &str, unit: &str, none: &str| {
        if n <= 0 {
            none.to_string()
        } else {
            format!("{what}已设为 {n} {unit}{later}")
        }
    };
    match key {
        "default" => "账号风控的设置已恢复默认（只检测 Claude 账号，启动前不检查）".into(),
        "intercept" => {
            if s.intercept {
                "启动前会检查风险，发现问题先问你".into()
            } else {
                "启动前不再检查风险（已封号的账号和它用过的出口仍然不能用）".into()
            }
        }
        "safeguard" => super::safeguard::switch_text(s.safeguard),
        "cooldown" => gap(s.cooldown_mins, "同一项目换账号间隔", "分钟", "同一项目换账号不再检查间隔"),
        "travel" => gap(s.travel_mins, "出口换国家间隔", "分钟", "出口换国家不再检查间隔"),
        "quarantine" => gap(s.quarantine_hours, "被封账号的项目隔离期", "小时", "被封账号用过的项目不再隔离"),
        _ => String::new(),
    }
}

/// 解析并写入 `config.json` 的 `risk` 一项；不认的键或超出范围返回退出码 3
pub fn apply_setting(key: &str, raw_val: Option<&str>) -> R<String> {
    let _lock = Lock::acquire()?;
    let c = cfg_load()?;
    if key == "default" && raw_val.is_none() {
        c.pop(CFG_KEY);
        cfg_save(&c)?;
        crate::cmd::remote::status_kick();
        return Ok(describe("default", &RiskSettings::default()));
    }
    let Some(val) = raw_val else {
        return exit(3);
    };
    let d = c.dict(CFG_KEY).unwrap_or_default();
    // 和默认一样的不写
    if let Some(default) = switch_default(key) {
        let on = if val == "default" { Some(default) } else { on_off(val) };
        match on {
            None => return exit(3),
            Some(on) if on == default => {
                d.pop(key);
            }
            Some(on) => d.set(key, on),
        }
    } else {
        let Some(k) = int_knob(key) else {
            return exit(3);
        };
        if val == "default" {
            d.pop(k.key);
        } else if let Some(n) = text::to_int(val).filter(|n| (0..=k.max).contains(n)) {
            if n == k.default {
                d.pop(k.key);
            } else {
                d.set(k.key, n);
            }
        } else {
            return exit(3);
        }
    }
    if d.is_empty() {
        c.pop(CFG_KEY);
    } else {
        c.set(CFG_KEY, d);
    }
    cfg_save(&c)?;
    crate::cmd::remote::status_kick();
    let after = RiskSettings::from_cfg(&c);
    Ok(describe(key, &after))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_defaults_and_overrides() {
        let c = Dict::new();
        let s = RiskSettings::from_cfg(&c);
        assert_eq!(s, RiskSettings::default());
        let d = doc(&c);
        let ic = d.dict("intercept").unwrap();
        assert!(ic.at("value").py_eq(&V::Bool(false)) && ic.at("default").py_eq(&V::Bool(false)));
        // 默认只查 Claude，启动前谁的都不问；打开以后只问查着的
        let open = RiskSettings { intercept: true, ..s };
        for (tool, on) in tools().iter().zip([true, false, false]) {
            assert_eq!((s.watches(tool), s.asks(tool), open.asks(tool)), (on, false, on), "{}", tool.name);
            let item = d.dict(tool.name).unwrap();
            assert!(item.at("value").py_eq(&V::Bool(on)) && item.at("default").py_eq(&V::Bool(on)), "{}", tool.name);
        }
        assert!(d.dict("cooldown").unwrap().at("default").py_eq(&V::Int(5)));
        assert!(d.dict("travel").unwrap().at("default").py_eq(&V::Int(60)));
        assert!(d.dict("quarantine").unwrap().at("default").py_eq(&V::Int(48)));

        let off = RiskSettings::apply_spec(s, Some("off"));
        assert!(!off.intercept);
        assert!(off.env_off);

        let custom = RiskSettings::apply_spec(s, Some("intercept=1,cooldown=15,travel=120,quarantine=24"));
        assert!(custom.intercept);
        assert_eq!(custom.cooldown_mins, 15);
        assert_eq!(custom.travel_mins, 120);
        assert_eq!(custom.quarantine_hours, 24);
        assert_eq!(custom.watch, s.watch);
    }

    /// 触发 SafeGuard 以后的提醒：默认开，和查不查、问不问没有关系；测试环境整个关掉时也不提醒
    #[test]
    fn safeguard_reminders() {
        let s = RiskSettings::from_cfg(&Dict::new());
        assert!(s.reminds() && watch_key("safeguard").is_none() && switch_key("safeguard").is_some());
        let off = RiskSettings::from_cfg(&dict! { CFG_KEY => dict! { "safeguard" => false } });
        assert_eq!(off, RiskSettings { safeguard: false, ..s });
        assert!(!off.reminds());
        let quiet = RiskSettings::from_cfg(&dict! { CFG_KEY => dict! { "claude" => false, "safeguard" => "off" } });
        assert!(quiet.reminds());
        let item = doc(&dict! { CFG_KEY => dict! { "safeguard" => false } }).dict("safeguard").unwrap();
        assert!(item.at("value").py_eq(&V::Bool(false)) && item.at("default").py_eq(&V::Bool(true)));
        assert!(!RiskSettings::apply_spec(s, Some("off")).reminds());
        assert!(!RiskSettings::apply_spec(s, Some("safeguard=0")).reminds());
        assert_ne!(describe("safeguard", &s), describe("safeguard", &off));
    }

    /// 哪种工具查：config.json 里改过的照它，样子不对的当没写；`CCA_RISK` 能单项改
    #[test]
    fn watch_per_tool() {
        assert_eq!(WATCH.map(|(k, _)| k), [tools()[0].name, tools()[1].name, tools()[2].name]);
        let set = |c: &Dict| RiskSettings::from_cfg(c).watch;
        let c = dict! { CFG_KEY => dict! { "claude" => false, "codex" => true, "agy" => "on" } };
        assert_eq!(set(&c), [false, true, false]);
        let d = doc(&c);
        assert!(d.dict("claude").unwrap().at("value").py_eq(&V::Bool(false)));
        assert!(d.dict("claude").unwrap().at("default").py_eq(&V::Bool(true)));
        assert!(d.dict("codex").unwrap().at("value").py_eq(&V::Bool(true)));
        assert!(d.dict("codex").unwrap().at("default").py_eq(&V::Bool(false)));
        let spec = |raw| RiskSettings::apply_spec(RiskSettings::default(), Some(raw)).watch;
        assert_eq!(spec("codex=1,agy=on,cooldown=0"), [true, true, true]);
        assert_eq!(spec("claude=off,codex=maybe"), [false, false, false]);

        let said = |key: &str, s: &RiskSettings| describe(key, s);
        let s = RiskSettings::from_cfg(&c);
        assert!(said("codex", &s).starts_with("ChatGPT 账号的风控检测已打开"), "{}", said("codex", &s));
        assert!(said("agy", &s).starts_with("Gemini 账号的风控检测已关闭"), "{}", said("agy", &s));
        // 启动前检查关着的，不说会先检查，间隔说一句什么时候才用得上
        let open = RiskSettings { intercept: true, ..s };
        for (s, first, later) in [(&s, false, true), (&open, true, false)] {
            assert_eq!(said("codex", s).ends_with("，启动前先检查"), first, "{}", said("codex", s));
            for key in ["cooldown", "travel", "quarantine"] {
                assert_eq!(said(key, s).ends_with("（打开启动前检查后才用得上）"), later, "{}", said(key, s));
            }
        }
        assert!(watch_key("intercept").is_none() && watch_key("agy") == Some("agy"));
    }
}
