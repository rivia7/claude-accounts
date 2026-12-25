//! 账号风控的可调设置（`config.json` 的 `risk` 一节，默认的不写，都是默认时整项去掉）：
//! - `intercept`：启动前遇到高危硬冲突时是否弹窗/交互拦截（默认 `true`；烧毁出口在开启拦截时硬阻断）
//! - `cooldown`：同仓库跨官方账号切号接力的冷却窗口（分钟，默认 `5`，`0` 是不拦同仓切号）
//! - `travel`：同一官方账号跨国出口跳变（不可能旅行）的判定窗口（分钟，默认 `60`，`0` 是不拦跨国跳变）
//! - `quarantine`：死号仓库替身隔离期（小时，默认 `48`，`0` 是不拦死号仓库隔离期）
//!
//! 测试环境变量 `CCA_RISK`：`off` / `0` 整个关掉启动前拦截与列表高风险标记（回归的 `run` 默认带 `off`，避免假环境多账号同 IP 干扰旧用例），
//! 或逗号分隔覆盖单项（如 `intercept=1,cooldown=5,travel=60,quarantine=48`）。

use crate::core::base::{Lock, CFG};
use crate::core::ctx::cfg_save;
use crate::core::model::cfg_load;
use crate::dict;
use crate::py::fs::load_quiet;
use crate::py::obj::{Dict, List, V};
use crate::py::proc::getenv;
use crate::py::text;
use crate::py::{exit, R};

pub const CFG_KEY: &str = "risk";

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
    pub intercept: bool,
    pub cooldown_mins: i64,
    pub travel_mins: i64,
    pub quarantine_hours: i64,
    /// `CCA_RISK=off`：测试沙箱里整个关闭风控拦截与列表尾注
    pub env_off: bool,
}

impl Default for RiskSettings {
    fn default() -> Self {
        Self { intercept: true, cooldown_mins: 5, travel_mins: 60, quarantine_hours: 48, env_off: false }
    }
}

impl RiskSettings {
    pub fn from_cfg(c: &Dict) -> Self {
        let mut s = Self::default();
        if let Some(d) = c.dict(CFG_KEY) {
            if let Some(b) = d.get("intercept").and_then(|v| v.as_bool()) {
                s.intercept = b;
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
            match k {
                "intercept" => {
                    if matches!(v, "1" | "on" | "true") {
                        base.intercept = true;
                    } else if matches!(v, "0" | "off" | "false") {
                        base.intercept = false;
                    }
                }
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
        "intercept" => dict! { "value" => s.intercept, "default" => true },
    };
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
    match key {
        "default" => "账号风控的设置已全部恢复为默认（启动前拦截：开 · 同仓切号冷却：5 分钟 · 跨国跳变窗口：60 分钟 · 死号仓库隔离期：48 小时）".into(),
        "intercept" => {
            if s.intercept {
                "启动前高危风控拦截已开启".into()
            } else {
                "启动前高危风控拦截已关闭（仍记录轨迹与展示风险评分）".into()
            }
        }
        "cooldown" => {
            if s.cooldown_mins <= 0 {
                "同仓库跨账号切号冷却拦截已设为不限制".into()
            } else {
                format!("同仓库跨账号切号冷却窗口已设为 {} 分钟", s.cooldown_mins)
            }
        }
        "travel" => {
            if s.travel_mins <= 0 {
                "跨国出口跳变拦截已设为不限制".into()
            } else {
                format!("跨国出口跳变判定窗口已设为 {} 分钟", s.travel_mins)
            }
        }
        "quarantine" => {
            if s.quarantine_hours <= 0 {
                "死号仓库隔离期拦截已设为不限制".into()
            } else {
                format!("死号仓库替身隔离期已设为 {} 小时", s.quarantine_hours)
            }
        }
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
    match key {
        "intercept" => match val {
            "default" | "on" | "1" | "true" => {
                d.pop("intercept");
            }
            "off" | "0" | "false" => {
                d.set("intercept", false);
            }
            _ => return exit(3),
        },
        _ => {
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
        assert!(d.dict("intercept").unwrap().at("value").py_eq(&V::Bool(true)));
        assert!(d.dict("cooldown").unwrap().at("default").py_eq(&V::Int(5)));
        assert!(d.dict("travel").unwrap().at("default").py_eq(&V::Int(60)));
        assert!(d.dict("quarantine").unwrap().at("default").py_eq(&V::Int(48)));

        let off = RiskSettings::apply_spec(s, Some("off"));
        assert!(!off.intercept);
        assert!(off.env_off);

        let custom = RiskSettings::apply_spec(s, Some("intercept=0,cooldown=15,travel=120,quarantine=24"));
        assert!(!custom.intercept);
        assert_eq!(custom.cooldown_mins, 15);
        assert_eq!(custom.travel_mins, 120);
        assert_eq!(custom.quarantine_hours, 24);
    }
}
