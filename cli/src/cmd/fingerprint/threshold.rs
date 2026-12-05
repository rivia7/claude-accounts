//! 模型检测的阈值（docs/dev/fingerprint.md「阈值」）：回答像要的模型的比例（verdict.rs 的 share）四舍五入到百分之几，不到阈值算
//! 疑似降智。每种工具一个（Claude、ChatGPT、Gemini 的参考数据不一样，比例高低也不一样），默认 60%；config.json 的 `fp_threshold`
//! （{"claude": 70, …}，默认的不写）。`cca [codex|agy] fingerprint threshold`、Mac App 的设置、手机的远程管理改它；改了以后已有的
//! 结果也照新的阈值说（report.rs 读的时候重新判断，不用再检测）

use crate::cmd::arity;
use crate::core::base::{Lock, CFG};
use crate::core::ctx::cfg_save;
use crate::core::model::cfg_load;
use crate::core::tool::{t, tools};
use crate::dict;
use crate::out;
use crate::py::fs::load_quiet;
use crate::py::obj::{Dict, List, V};
use crate::py::{exit, R};
use std::sync::Mutex;
use std::time::SystemTime;

/// 没设时的阈值（百分之几）
pub const DEFAULT: i64 = 60;
/// 能设的范围
pub const MIN: i64 = 1;
pub const MAX: i64 = 99;
/// App、手机的选择栏里给的几个（别的值在终端里设，App、手机照样显示）
pub const CHOICES: [i64; 14] = [30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95];
/// config.json 里的这一项（不是默认的才写）
const KEY: &str = "fp_threshold";

/// 设置里这种工具的（config.json 的 fp_threshold）：没设、不像样的是 DEFAULT
pub fn threshold_in(c: &Dict, tool: &str) -> i64 {
    let v = c.dict(KEY).and_then(|d| d.get(tool));
    v.and_then(|v| v.as_int()).filter(|n| (MIN..=MAX).contains(n)).unwrap_or(DEFAULT)
}

/// 这台设备现在的（threshold_in）。_gui state 一个账号问一次：记着读过的 config.json 的修改时间、大小，变了才重读。单元测试里
/// 总是默认的（不读这台机器上真的 config.json）
pub fn threshold(tool: &str) -> i64 {
    if cfg!(test) {
        return DEFAULT;
    }
    type Stamp = Option<(SystemTime, u64)>;
    static SEEN: Mutex<Option<(Stamp, Vec<(&'static str, i64)>)>> = Mutex::new(None);
    let stamp: Stamp = std::fs::metadata(&*CFG).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let fresh = matches!(&*seen, Some((s, _)) if *s == stamp);
    if !fresh {
        let c = load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default();
        *seen = Some((stamp, tools().iter().map(|t| (t.name, threshold_in(&c, t.name))).collect()));
    }
    seen.as_ref().and_then(|(_, all)| all.iter().find(|(n, _)| *n == tool)).map_or(DEFAULT, |(_, v)| *v)
}

/// _gui state 的 config.fingerprint_threshold（PROTOCOL 2.2）、手机上那台电脑的一栏（remote/status.rs 的 host_of）：默认的、能设的
/// 范围、选择栏里给的几个，三种工具现在各是多少
pub fn doc(c: &Dict) -> Dict {
    let now = Dict::new();
    for tool in tools() {
        now.set(tool.name, threshold_in(c, tool.name));
    }
    let choices: Vec<V> = CHOICES.iter().map(|n| V::Int(*n)).collect();
    dict! { "default" => DEFAULT, "min" => MIN, "max" => MAX, "choices" => V::List(List::from_vec(choices)), "tools" => now }
}

/// 认得的写法：1～99 的整数，后面可以带 %；default 是默认的
fn parse(s: &str) -> Option<i64> {
    if s == "default" {
        return Some(DEFAULT);
    }
    let digits = s.strip_suffix('%').unwrap_or(s);
    if digits.is_empty() || digits.len() > 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<i64>().ok().filter(|n| (MIN..=MAX).contains(n))
}

/// `fp-threshold status|default|百分比`（bash 的 `cca [codex|agy] fingerprint threshold`，当前工具的）。status：打印现在是多少、
/// 怎么改（两行）。default、百分比：改 config.json（拿着锁读了再写整份；默认的不写，去掉这一项），手机上那台电脑的
/// 一栏跟着变，打印改完的那一句；本来就是它的只说一句。不认得的：打印能设哪些，退出码 3
pub fn cmd_fp_threshold(args: &[String]) -> R<()> {
    arity("cmd_fp_threshold", args, 1, 1)?;
    let tool = t();
    let range = format!("{MIN}～{MAX}");
    if args[0] == "status" {
        let now = threshold_in(&load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default(), tool.name);
        let tail = if now == DEFAULT { "（默认）" } else { "" };
        out!("{} 的模型检测：回答像要的模型的比例不到 {now}% 算疑似降智{tail}", tool.label);
        let cmd = tool.cmd;
        out!("改成别的：{cmd} fingerprint threshold 百分比（{range}），改回默认的 {DEFAULT}%：{cmd} fingerprint threshold default");
        return Ok(());
    }
    let Some(want) = parse(&args[0]) else {
        out!("阈值要是 {range} 之间的整数（百分比），比如 70；改回默认的 {DEFAULT}% 用 default");
        return exit(3);
    };
    let before = {
        let _lock = Lock::acquire()?;
        let c = cfg_load()?;
        let before = threshold_in(&c, tool.name);
        let all = c.dict(KEY).unwrap_or_default();
        if want == DEFAULT {
            all.pop(tool.name);
        } else {
            all.set(tool.name, want);
        }
        // 别的工具的不像样的值留着不动（threshold_in 照默认的算），全是默认的就去掉这一项
        if all.is_empty() {
            c.pop(KEY);
        } else {
            c.set(KEY, V::Dict(all));
        }
        cfg_save(&c)?;
        before
    };
    if before == want {
        out!("{} 的阈值本来就是 {want}%", tool.label);
        return Ok(());
    }
    crate::cmd::remote::status_kick(); // 手机上那台电脑的一栏、账号的检测结果照新的说（remote/status.rs）
    let head = if want == DEFAULT { "已改回默认" } else { "已改好" };
    out!("{head}：{} 的回答像要的模型的比例不到 {want}% 算疑似降智，已有的结果也照这个说", tool.label);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_values() {
        let c = |v: V| dict! { "fp_threshold" => v };
        assert_eq!(threshold_in(&Dict::new(), "claude"), DEFAULT, "没设：默认的");
        assert_eq!(threshold_in(&c(V::Dict(dict! { "agy" => 45 })), "agy"), 45);
        assert_eq!(threshold_in(&c(V::Dict(dict! { "agy" => 45 })), "claude"), DEFAULT, "各是各的");
        for odd in [V::Int(0), V::Int(100), V::Int(-5), V::from("70"), V::None, V::Float(60.5)] {
            assert_eq!(threshold_in(&c(V::Dict(dict! { "codex" => odd })), "codex"), DEFAULT, "不像样的照默认");
        }
        assert_eq!(threshold_in(&c(V::from("x")), "codex"), DEFAULT);
        assert_eq!(threshold("claude"), DEFAULT, "单元测试里不读真的 config.json");
        assert_eq!(parse("70"), Some(70));
        assert_eq!(parse("45%"), Some(45));
        assert_eq!(parse("default"), Some(DEFAULT));
        for bad in ["", "0", "100", "-1", "6O", "70%%", "１", "007a", "1000"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        let d = doc(&c(V::Dict(dict! { "agy" => 45 })));
        let now = d.dict("tools").unwrap();
        let got: Vec<(String, i64)> = now.items().iter().map(|(k, v)| (k.to_string(), v.as_int().unwrap())).collect();
        assert_eq!(got, vec![("claude".into(), 60), ("codex".into(), 60), ("agy".into(), 45)], "照 TOOLS 的先后");
        assert_eq!(d.get("default").and_then(|v| v.as_int()), Some(DEFAULT));
        assert!(CHOICES.contains(&DEFAULT) && CHOICES.iter().all(|n| (MIN..=MAX).contains(n)));
    }
}
