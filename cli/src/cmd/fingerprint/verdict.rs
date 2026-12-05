//! 结论：要的是哪个系列，回复像哪个模型（lm-detector 的排序和闭集概率），算不算降智。
//!
//! 查的是每种工具的旗舰和次旗舰两个系列（维护者定的：Claude 是 Fable、Opus，GPT 是 Astra、Sol，Gemini 是 Carbon、Neon）。
//! 参考库里的模型按系列合成几组：要的那个系列一组，同一家的别的系列各一组（认不出系列的旧型号合成一组），别家的按家分组。
//! 有校准过的概率时按组把概率加起来，最大的那一组定结论；没有（有效回复不到三份、校准和检测器对不上）时看排第一的那个模型，
//! 结论只供参考。系列里的版本不细分（要 Fable、回复像 Fable 5.1 也算正常：维护者说的是系列）。

use super::analysis::{Analysis, Decision};
use crate::core::tool::{Kind, Tool};

/// 查的一个系列：参考库里模型名带着的那个词、给人看的写法
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub series: &'static str,
    pub label: &'static str,
}

/// 每种工具查的两个系列：旗舰在前
pub fn targets(kind: Kind) -> [Target; 2] {
    let t = |series, label| Target { series, label };
    match kind {
        Kind::Claude => [t("fable", "Fable"), t("opus", "Opus")],
        Kind::Codex => [t("astra", "Astra"), t("sol", "Sol")],
        Kind::Agy => [t("carbon", "Carbon"), t("neon", "Neon")],
    }
}

/// 参考库里这一家叫什么（bundle.json 的 family）、各系列从高到低（Gemini 只知道 Carbon 在 Neon 上面，别的系列当作更低）
fn family(kind: Kind) -> (&'static str, &'static [&'static str]) {
    match kind {
        Kind::Claude => ("claude", &["fable", "opus", "sonnet", "haiku"]),
        Kind::Codex => ("gpt", &["astra", "sol", "terra", "luna"]),
        Kind::Agy => ("gemini", &["carbon", "neon", "argon", "hydrogen"]),
    }
}

/// 要哪个模型：工具的模型表里第一个带这个系列名的（Claude Code 是别名 fable、opus，跟着账号能用的最新的那一版；Codex、agy 是
/// 表里最新的那一版）。表里没有（工具改了模型表）时是 None
pub fn request_model(tool: &Tool, series: &str) -> Option<String> {
    tool.models.iter().find(|m| m.to_ascii_lowercase().contains(series)).map(|m| m.to_string())
}

/// 工具记下的模型是不是这个系列的（工具没记、记的是别的系列：换了模型）
pub fn served_matches(served: &str, series: &str) -> bool {
    served.is_empty() || served.to_ascii_lowercase().contains(series)
}

/// 参考库里一个模型属于这一家的哪几个系列：名字（和显示名，gpt-6-astra 和 gpt-6.1-sol 合在一起收的，显示名两个都写着）里带着的
fn series_of(id: &str, display: &str, ranks: &[&'static str]) -> Vec<&'static str> {
    let text = format!("{id} {display}").to_ascii_lowercase();
    ranks.iter().copied().filter(|s| text.contains(s)).collect()
}

/// 结论
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    /// ok | downgraded | mismatch | other_vendor | unscorable | not_model
    pub code: &'static str,
    /// 只供参考：有效回复不到三份、没有校准过的概率、最像的那一组概率不到 40%
    pub tentative: bool,
    /// 定结论的那一组在参考库里的概率（没有校准过的概率时是 None）
    pub confidence: Option<f64>,
    /// 回复像什么：系列（Opus）、认不出系列的旧型号（gpt-5.4）、别家（DeepSeek）；正常的是要的系列
    pub like: String,
}

/// 概率合成的一组
#[derive(Clone, PartialEq)]
enum Group {
    /// 这一家的某个系列
    Series(&'static str),
    /// 这一家认不出系列的（旧型号）：记着里面最像的那一个的显示名
    Older,
    /// 别家：家的显示名
    Vendor(String),
}

fn label_of(series: &str) -> String {
    let mut c = series.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// 给要 series 的这一次下结论
pub fn judge(kind: Kind, series: &str, a: &Analysis) -> Verdict {
    let none = |code| Verdict { code, tentative: false, confidence: None, like: String::new() };
    match a.decision {
        Decision::Unscorable => return none("unscorable"),
        Decision::NotModel => return none("not_model"),
        Decision::Scored | Decision::Partial => {}
    }
    let (fam, ranks) = family(kind);
    let group_of = |r: &super::analysis::Ranked| -> Group {
        if r.family != fam {
            return Group::Vendor(r.family_name.clone());
        }
        let found = series_of(&r.model, &r.display_name, ranks);
        if found.contains(&series) {
            return Group::Series(ranks.iter().copied().find(|s| *s == series).unwrap_or("?"));
        }
        found.first().map_or(Group::Older, |s| Group::Series(s))
    };
    // 每组的概率（没有概率时只看第一名：它那一组算 1）和组里最像的那个模型的显示名（results 已经按排序分从高到低）
    let calibrated = a.results.iter().all(|r| r.probability.is_some()) && !a.results.is_empty();
    let mut groups: Vec<(Group, f64, String)> = Vec::new();
    for (i, r) in a.results.iter().enumerate() {
        let p = if calibrated {
            r.probability.unwrap_or(0.0)
        } else if i == 0 {
            1.0
        } else {
            0.0
        };
        let g = group_of(r);
        match groups.iter_mut().find(|(x, _, _)| *x == g) {
            Some(e) => e.1 += p,
            None => groups.push((g, p, r.display_name.clone())),
        }
    }
    // 概率一样大时先出现的（排序分更高的）那一组赢
    let Some((winner, mass, top)) = groups.iter().fold(None::<&(Group, f64, String)>, |best, g| match best {
        Some(b) if b.1 >= g.1 => Some(b),
        _ => Some(g),
    }) else {
        return none("unscorable");
    };
    let rank = |s: &str| ranks.iter().position(|x| *x == s).unwrap_or(usize::MAX);
    let (code, like) = match winner {
        Group::Series(s) if *s == series => ("ok", label_of(s)),
        Group::Series(s) if rank(s) < rank(series) => ("mismatch", label_of(s)),
        Group::Series(s) => ("downgraded", label_of(s)),
        Group::Older => ("downgraded", top.clone()),
        Group::Vendor(name) => ("other_vendor", name.clone()),
    };
    let confidence = calibrated.then_some(*mass);
    Verdict {
        code,
        tentative: a.decision == Decision::Partial || !calibrated || confidence.is_some_and(|p| p < 0.4),
        confidence,
        like,
    }
}

#[cfg(test)]
mod tests {
    use super::super::analysis::{Analysis, Decision, Evidence, Ranked};
    use super::*;

    fn ranked(model: &str, family: &str, p: Option<f64>) -> Ranked {
        let family_name = match family {
            "claude" => "Claude",
            "gpt" => "GPT",
            "gemini" => "Gemini",
            _ => "DeepSeek",
        };
        Ranked {
            model: model.into(),
            display_name: if model == "gpt-6-astra" { "gpt-6-astra/6.1-sol".into() } else { model.into() },
            family: family.into(),
            family_name: family_name.into(),
            score: 0.0,
            probability: p,
        }
    }

    fn analysis(decision: Decision, results: Vec<Ranked>) -> Analysis {
        Analysis {
            decision,
            prediction: String::new(),
            prediction_name: String::new(),
            family_prediction: String::new(),
            family_prediction_name: String::new(),
            results,
            ranking_score: None,
            probability: None,
            calibrated: false,
            calibration: None,
            used_outputs: 3,
            diagnostics: Vec::new(),
            sequence: None,
            method: String::new(),
            base_sha256: String::new(),
            evidence: Evidence { label: String::new(), reason: String::new(), method: String::new() },
        }
    }

    #[test]
    fn requests_follow_the_model_tables() {
        use crate::core::tool::{agy, claude, codex};
        let req = |tool: &Tool, k| targets(k).map(|t| request_model(tool, t.series));
        assert_eq!(req(claude(), Kind::Claude), [Some("fable".into()), Some("opus".into())]);
        assert_eq!(req(codex(), Kind::Codex), [Some("gpt-6.2-astra".into()), Some("gpt-6.2-sol".into())]);
        assert_eq!(req(agy(), Kind::Agy), [Some("gemini-4-carbon".into()), Some("gemini-4-neon".into())]);
    }

    #[test]
    fn series_probabilities_add_up() {
        // 第一名是 Fable 5.1，Fable 合起来 0.6：正常；版本不细分
        let a = analysis(
            Decision::Scored,
            vec![
                ranked("claude-fable-5.1", "claude", Some(0.35)),
                ranked("claude-opus-5.5", "claude", Some(0.3)),
                ranked("claude-fable-5.2", "claude", Some(0.25)),
                ranked("deepseek-v4-pro", "deepseek", Some(0.1)),
            ],
        );
        let v = judge(Kind::Claude, "fable", &a);
        assert_eq!((v.code, v.like.as_str(), v.tentative), ("ok", "Fable", false));
        assert!((v.confidence.unwrap() - 0.6).abs() < 1e-12);
        // 要 Opus：Fable 那一组最大，是更高的系列，不算降智
        assert_eq!(judge(Kind::Claude, "opus", &a).code, "mismatch");
        // Sonnet 最大：降智
        let b = analysis(
            Decision::Scored,
            vec![ranked("claude-sonnet-5.5", "claude", Some(0.7)), ranked("claude-fable-5.2", "claude", Some(0.3))],
        );
        let v = judge(Kind::Claude, "fable", &b);
        assert_eq!((v.code, v.like.as_str()), ("downgraded", "Sonnet"));
        // 别家最大
        let c = analysis(
            Decision::Scored,
            vec![ranked("deepseek-v4-pro", "deepseek", Some(0.55)), ranked("claude-fable-5.2", "claude", Some(0.45))],
        );
        let v = judge(Kind::Claude, "fable", &c);
        assert_eq!((v.code, v.like.as_str()), ("other_vendor", "DeepSeek"));
    }

    #[test]
    fn merged_labels_and_older_models() {
        // gpt-6-astra 和 gpt-6.1-sol 合在一起收的：要 Astra、要 Sol 都算对得上
        let a = analysis(Decision::Scored, vec![ranked("gpt-6-astra", "gpt", Some(0.8)), ranked("gpt-6-luna", "gpt", Some(0.2))]);
        assert_eq!(judge(Kind::Codex, "astra", &a).code, "ok");
        assert_eq!(judge(Kind::Codex, "sol", &a).code, "ok");
        // 认不出系列的旧型号：降智，像的是那个型号
        let b = analysis(Decision::Scored, vec![ranked("gpt-5.4", "gpt", Some(0.9)), ranked("gpt-6.2-sol", "gpt", Some(0.1))]);
        let v = judge(Kind::Codex, "sol", &b);
        assert_eq!((v.code, v.like.as_str()), ("downgraded", "gpt-5.4"));
        let c = analysis(
            Decision::Scored,
            vec![ranked("gemini-3.5-flash", "gemini", Some(0.6)), ranked("gemini-4-carbon", "gemini", Some(0.4))],
        );
        assert_eq!(judge(Kind::Agy, "carbon", &c).code, "downgraded");
    }

    #[test]
    fn without_probabilities_the_first_decides_and_it_is_tentative() {
        let a = analysis(
            Decision::Partial,
            vec![ranked("claude-opus-5.5", "claude", None), ranked("claude-fable-5.2", "claude", None)],
        );
        let v = judge(Kind::Claude, "fable", &a);
        assert_eq!((v.code, v.tentative, v.confidence), ("downgraded", true, None));
        let low = analysis(
            Decision::Scored,
            vec![
                ranked("claude-fable-5.2", "claude", Some(0.35)),
                ranked("claude-opus-5.5", "claude", Some(0.33)),
                ranked("claude-sonnet-5.5", "claude", Some(0.32)),
            ],
        );
        let v = judge(Kind::Claude, "fable", &low);
        assert_eq!((v.code, v.tentative), ("ok", true));
        assert_eq!(judge(Kind::Claude, "fable", &analysis(Decision::Unscorable, Vec::new())).code, "unscorable");
        assert_eq!(judge(Kind::Claude, "fable", &analysis(Decision::NotModel, Vec::new())).code, "not_model");
    }

    #[test]
    fn served_models_are_checked_by_series() {
        assert!(served_matches("claude-fable-5-2", "fable"));
        assert!(served_matches("gemini-4-carbon-low", "carbon"));
        assert!(served_matches("", "astra"));
        assert!(!served_matches("claude-opus-5-5", "fable"));
    }
}
