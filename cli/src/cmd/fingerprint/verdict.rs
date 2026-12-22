//! 结论：要的是哪个系列，回复像哪个模型（lm-detector 的排序和闭集概率），正常还是疑似降智。
//!
//! 查的是每种工具的旗舰和次旗舰两个系列（维护者定的：Claude 是 Fable、Opus，GPT 是 Astra、Sol，Gemini 是 Carbon、Neon）。
//! 参考库里的模型按系列合成几组：要的那个系列一组，同一家的别的系列各一组（认不出系列的旧型号合成一组），别家的按家分组。
//! 要的那个系列那一组的概率加起来就是「像要的模型的比例」（share）：四舍五入到百分之几，不低于阈值（每种工具一个，默认 60%，
//! threshold.rs）算正常；低于阈值时看除了要的系列以外最像的那一组：同一家更高的系列是「和要的不一样」（不算降智），别的（更低的
//! 系列、认不出系列的旧型号、别家的模型）是疑似降智。比例和两边最像的那一组都存着，阈值改了以后已有的结果照新的阈值说（report.rs
//! 的 rejudge）。概率是打分时校准过的（三份有效回复）；有效回复不到三份时 lm-detector 不给概率（analysis.rs 照它），这里照参考
//! 数据校准用的同一个温度把这几份的排序分换成概率（ranker.rs 的 calibrate），一样算比例、比阈值，结论只供参考（2026-12-06 维护者：
//! 不到阈值的也要说比例）。参考数据的校准和检测器对不上（没有温度）时只能看排第一的那个模型，没有比例，只供参考。系列里的版本
//! 不细分（要 Fable、回复像 Fable 5.1 也算正常：维护者说的是系列）。

use super::analysis::{Analysis, Decision, Ranked};
use super::data;
use super::ranker::calibrate;
use crate::core::tool::{Kind, Tool, EFFORTS};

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
        Kind::Agy => ("gemini", &["carbon", "neon", "argon", "helium", "hydrogen"]),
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

/// 模型名说的是 series 的哪一版：(主版本, 小版本)。工具记下的（claude-opus-5-6、claude-opus-5-5[1m]、gpt-6.3-astra、gemini-4-carbon-low）
/// 和参考库里的（claude-opus-5.6）写法不一样，都照这个认：Claude 的版本在系列后面，GPT、Gemini 的在系列前面；最后面只认日期、思考的
/// 档这些。只写了系列的（opus）、第三方接口自己起的名字（claude-opus-5-6-thinking）认不出，是 None
fn version_of(kind: Kind, series: &str, name: &str) -> Option<(u32, u32)> {
    if name.chars().any(char::is_control) {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let at = words.iter().position(|w| *w == series)?;
    // 版本号的一段最多三位（再长的是日期）
    let number = |w: &&str| w.parse::<u32>().ok().filter(|_| w.len() <= 3);
    let after = &words[at + 1..];
    let (version, rest) = if kind == Kind::Claude {
        let v: Vec<u32> = after.iter().map_while(number).take(2).collect();
        let rest = &after[v.len()..];
        (v, rest)
    } else {
        let mut v: Vec<u32> = words[..at].iter().rev().map_while(number).take(2).collect();
        v.reverse();
        (v, after)
    };
    let known = |w: &&str| w.bytes().all(|b| b.is_ascii_digit()) || EFFORTS.contains(w) || ["minimal", "preview", "1m"].contains(w);
    if !rest.iter().all(known) {
        return None;
    }
    Some((*version.first()?, version.get(1).copied().unwrap_or(0)))
}

/// 参考库里有没有工具记下的这一版（served）：Some(false) 是还没有——新版本刚出来，库里没有它的样子，回复像谁都说明不了是不是它
/// （2026-12-22：Opus 5.6 出来的那天，四个真账号都说成了「和要的不一样」）。认不出是哪一版的（没记模型、第三方接口自己起的名字）是 None
pub fn listed(kind: Kind, series: &str, served: &str, models: &[data::Model]) -> Option<bool> {
    let want = version_of(kind, series, served)?;
    let (fam, _) = family(kind);
    // 合在一起收的，显示名写着两个（gpt-6-astra/6.1-sol）：一个个认
    let has = |m: &data::Model| {
        std::iter::once(m.id.as_str()).chain(m.display_name.split('/')).any(|n| version_of(kind, series, n) == Some(want))
    };
    Some(models.iter().any(|m| m.family == fam && has(m)))
}

/// 参考库里一个模型属于这一家的哪几个系列：名字（和显示名，gpt-6-astra 和 gpt-6.1-sol 合在一起收的，显示名两个都写着）里带着的
fn series_of(id: &str, display: &str, ranks: &[&'static str]) -> Vec<&'static str> {
    let text = format!("{id} {display}").to_ascii_lowercase();
    ranks.iter().copied().filter(|s| text.contains(s)).collect()
}

/// 参考库里的一个模型（一组里最像的那一个）
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// 它自己在参考库里的概率（没有概率时是 None：参考数据的校准和检测器对不上）
    pub p: Option<f64>,
}

/// 合成的一组
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    /// 像什么：系列（Opus）、认不出系列的旧型号（gpt-5.4）、别家（DeepSeek）
    pub like: String,
    /// 这一组的概率加起来（0～1；没有概率时是 None）
    pub p: Option<f64>,
    /// 和要的系列比：same（就是它）| higher（同一家更高的系列）| lower（同一家更低的系列、认不出系列的旧型号）| other（别家）
    pub dir: &'static str,
    /// 组里最像的那个模型
    pub top: Model,
}

/// 结论
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    /// ok | downgraded | mismatch | unscorable | not_model（3.9.19 以前还有 other_vendor：别家的那一组最大，现在算疑似降智）
    pub code: &'static str,
    /// 只供参考：有效回复不到三份（概率是照温度从这几份换算的）、没有概率（只看了第一名）、最像的那一组概率不到 40%
    pub tentative: bool,
    /// 像要的系列的比例（那一组的概率加起来，0～1；参考库里没有这个系列的模型时是 0，没有概率时是 None）
    pub share: Option<f64>,
    /// 要的系列那一组（参考库里没有这个系列的模型时是 None）
    pub own: Option<Side>,
    /// 除了要的系列以外最像的那一组（没有别的组时是 None）
    pub alt: Option<Side>,
}

impl Verdict {
    /// 没比出来的（没有比例、像什么）
    pub fn bare(code: &'static str) -> Verdict {
        Verdict { code, tentative: false, share: None, own: None, alt: None }
    }

    /// 结论说的是哪一组：正常的是要的系列，别的是 alt
    pub fn side(&self) -> Option<&Side> {
        if self.code == "ok" {
            self.own.as_ref()
        } else {
            self.alt.as_ref()
        }
    }
}

/// 百分之几（四舍五入）：和阈值比、给人看都照它（App、手机照同一个算法显示：PROTOCOL 3.6）
pub fn percent(p: f64) -> i64 {
    (p * 100.0).round() as i64
}

/// 有比例时的结论：不低于阈值是正常；低于阈值时，最像的另一组是同一家更高的系列算「和要的不一样」，别的算疑似降智
pub fn code_for(share: f64, threshold: i64, alt_dir: Option<&str>) -> &'static str {
    if percent(share) >= threshold {
        "ok"
    } else if alt_dir == Some("higher") {
        "mismatch"
    } else {
        "downgraded"
    }
}

/// 概率合成的一组
#[derive(Clone, PartialEq)]
enum Group {
    /// 这一家的某个系列
    Series(&'static str),
    /// 这一家认不出系列的（旧型号）
    Older,
    /// 别家：家的显示名
    Vendor(String),
}

fn label_of(series: &str) -> String {
    let mut c = series.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// 给要 series 的这一次下结论（threshold：阈值，百分之几；tau：参考数据校准用的温度，有效回复不到三份时拿它把排序分换成概率）
pub fn judge(kind: Kind, series: &str, a: &Analysis, threshold: i64, tau: Option<f64>) -> Verdict {
    judge_ranked(kind, series, a.decision, &a.results, threshold, tau)
}

/// 同 judge，照排好的结果（results 按排序分从高到低；存着的打分细节里读回来的也行）
pub fn judge_ranked(kind: Kind, series: &str, decision: Decision, results: &[Ranked], threshold: i64, tau: Option<f64>) -> Verdict {
    match decision {
        Decision::Unscorable => return Verdict::bare("unscorable"),
        Decision::NotModel => return Verdict::bare("not_model"),
        Decision::Scored | Decision::Partial => {}
    }
    let (fam, ranks) = family(kind);
    let group_of = |r: &Ranked| -> Group {
        if r.family != fam {
            return Group::Vendor(r.family_name.clone());
        }
        let found = series_of(&r.model, &r.display_name, ranks);
        if found.contains(&series) {
            return Group::Series(ranks.iter().copied().find(|s| *s == series).unwrap_or("?"));
        }
        found.first().map_or(Group::Older, |s| Group::Series(s))
    };
    let rank = |s: &str| ranks.iter().position(|x| *x == s).unwrap_or(usize::MAX);
    let dir_of = |g: &Group| match g {
        Group::Series(s) if *s == series => "same",
        Group::Series(s) if rank(s) < rank(series) => "higher",
        Group::Series(_) | Group::Older => "lower",
        Group::Vendor(_) => "other",
    };
    // 每个模型的概率：打分时校准过的（三份有效回复）；没有时照参考数据的温度把排序分换成概率（有效回复不到三份：lm-detector
    // 不给）；连温度也没有时是 None，只看第一名（它那一组算 1）
    let probs: Option<Vec<f64>> = if !results.is_empty() && results.iter().all(|r| r.probability.is_some()) {
        Some(results.iter().map(|r| r.probability.unwrap_or(0.0)).collect())
    } else {
        tau.filter(|_| !results.is_empty()).map(|t| calibrate(&results.iter().map(|r| r.score).collect::<Vec<_>>(), t))
    };
    // 每组的概率和组里最像的那个模型（在 results 里的位置：results 已经按排序分从高到低，组里先出现的就是）
    let mut groups: Vec<(Group, f64, usize)> = Vec::new();
    for (i, r) in results.iter().enumerate() {
        let p = match &probs {
            Some(ps) => ps[i],
            None if i == 0 => 1.0,
            None => 0.0,
        };
        let g = group_of(r);
        match groups.iter_mut().find(|(x, _, _)| *x == g) {
            Some(e) => e.1 += p,
            None => groups.push((g, p, i)),
        }
    }
    let Some(first) = groups.first() else { return Verdict::bare("unscorable") };
    let calibrated = probs.is_some();
    let side = |(g, p, i): &(Group, f64, usize)| {
        let r = &results[*i];
        Side {
            like: match g {
                Group::Series(s) => label_of(s),
                Group::Older => r.display_name.clone(),
                Group::Vendor(name) => name.clone(),
            },
            p: calibrated.then_some(*p),
            dir: dir_of(g),
            top: Model { id: r.model.clone(), name: r.display_name.clone(), p: probs.as_ref().map(|ps| ps[*i]) },
        }
    };
    let own = groups.iter().find(|g| dir_of(&g.0) == "same").map(side);
    // 别的组里概率最大的（一样大时先出现的、排序分更高的那一组）
    let alt = groups.iter().filter(|g| dir_of(&g.0) != "same").fold(None::<&(Group, f64, usize)>, |best, g| match best {
        Some(b) if b.1 >= g.1 => Some(b),
        _ => Some(g),
    });
    let alt = alt.map(side);
    let share = calibrated.then(|| own.as_ref().and_then(|o| o.p).unwrap_or(0.0));
    let code = match share {
        Some(s) => code_for(s, threshold, alt.as_ref().map(|a| a.dir)),
        // 没有概率（参考数据的校准和检测器对不上）：排第一的那个模型那一组定
        None => match dir_of(&first.0) {
            "same" => "ok",
            "higher" => "mismatch",
            _ => "downgraded",
        },
    };
    let biggest = groups.iter().map(|g| g.1).fold(0.0, f64::max);
    Verdict { code, tentative: decision == Decision::Partial || !calibrated || biggest < 0.4, share, own, alt }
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
        assert_eq!(req(codex(), Kind::Codex), [Some("gpt-6.3-astra".into()), Some("gpt-6.2-sol".into())]);
        assert_eq!(req(agy(), Kind::Agy), [Some("gemini-4-carbon".into()), Some("gemini-4-neon".into())]);
    }

    #[test]
    fn series_probabilities_add_up() {
        // 第一名是 Fable 5.1，Fable 合起来 0.6：正好到默认的阈值，正常；版本不细分
        let a = analysis(
            Decision::Scored,
            vec![
                ranked("claude-fable-5.1", "claude", Some(0.35)),
                ranked("claude-opus-5.5", "claude", Some(0.3)),
                ranked("claude-fable-5.2", "claude", Some(0.25)),
                ranked("deepseek-v4-pro", "deepseek", Some(0.1)),
            ],
        );
        let v = judge(Kind::Claude, "fable", &a, 60, None);
        assert_eq!((v.code, v.tentative), ("ok", false));
        assert!((v.share.unwrap() - 0.6).abs() < 1e-12);
        let own = v.side().unwrap();
        assert_eq!((own.like.as_str(), own.dir, own.top.name.as_str()), ("Fable", "same", "claude-fable-5.1"));
        // 比这一份严的阈值：疑似降智，说的是除了 Fable 以外最像的那一组（Opus，更低的系列）
        let v = judge(Kind::Claude, "fable", &a, 61, None);
        assert_eq!(v.code, "downgraded");
        let alt = v.side().unwrap();
        assert_eq!((alt.like.as_str(), alt.dir, alt.p), ("Opus", "lower", Some(0.3)));
        // 要 Opus：像 Opus 的只有 30%，最像的另一组是更高的 Fable，不算降智
        let v = judge(Kind::Claude, "opus", &a, 60, None);
        assert_eq!((v.code, v.side().map(|s| s.like.as_str())), ("mismatch", Some("Fable")));
        assert_eq!(judge(Kind::Claude, "opus", &a, 30, None).code, "ok", "阈值低：正常");
        // Sonnet 最大：降智
        let b = analysis(
            Decision::Scored,
            vec![ranked("claude-sonnet-5.5", "claude", Some(0.7)), ranked("claude-fable-5.2", "claude", Some(0.3))],
        );
        let v = judge(Kind::Claude, "fable", &b, 60, None);
        assert_eq!((v.code, v.side().map(|s| s.like.as_str()), v.share), ("downgraded", Some("Sonnet"), Some(0.3)));
        // 别家最大：也算疑似降智（3.9.19 以前是 other_vendor）
        let c = analysis(
            Decision::Scored,
            vec![ranked("deepseek-v4-pro", "deepseek", Some(0.55)), ranked("claude-fable-5.2", "claude", Some(0.45))],
        );
        let v = judge(Kind::Claude, "fable", &c, 60, None);
        let alt = v.side().unwrap();
        assert_eq!(
            (v.code, alt.like.as_str(), alt.dir, alt.top.name.as_str()),
            ("downgraded", "DeepSeek", "other", "deepseek-v4-pro")
        );
        // 要的系列是最大的一组、但不到阈值（2026-12-04 真账号上 Neon 46.7%、Hydrogen 43.9% 那样）：疑似降智
        let d = analysis(
            Decision::Scored,
            vec![
                ranked("gemini-4-neon", "gemini", Some(0.467)),
                ranked("gemini-3-hydrogen", "gemini", Some(0.439)),
                ranked("gemini-4-carbon", "gemini", Some(0.094)),
            ],
        );
        let v = judge(Kind::Agy, "neon", &d, 60, None);
        assert_eq!((v.code, v.side().map(|s| s.like.as_str())), ("downgraded", Some("Hydrogen")));
        assert_eq!(judge(Kind::Agy, "neon", &d, 45, None).code, "ok", "Gemini 的阈值设低了：正常");
        // 名字里没有版本号的系列（Gemini Helium）也认得：不和认不出系列的旧型号混在一起算
        let e = analysis(
            Decision::Scored,
            vec![
                ranked("gemini-helium", "gemini", Some(0.5)),
                ranked("gemini-4-neon", "gemini", Some(0.3)),
                ranked("gemini-3.8-flash", "gemini", Some(0.2)),
            ],
        );
        let v = judge(Kind::Agy, "neon", &e, 60, None);
        let alt = v.side().unwrap();
        assert_eq!((v.code, alt.like.as_str(), alt.dir, alt.p), ("downgraded", "Helium", "lower", Some(0.5)));
    }

    #[test]
    fn percents_round_like_the_apps() {
        assert_eq!(percent(0.6), 60);
        assert_eq!(percent(0.595), 60);
        assert_eq!(percent(0.5949), 59);
        assert_eq!(percent(1.0), 100);
        assert_eq!(code_for(0.595, 60, Some("lower")), "ok", "显示 60% 的不会说不到 60%");
        assert_eq!(code_for(0.594, 60, Some("lower")), "downgraded");
        assert_eq!(code_for(0.2, 60, Some("higher")), "mismatch");
        assert_eq!(code_for(0.2, 60, None), "downgraded");
    }

    #[test]
    fn merged_labels_and_older_models() {
        // gpt-6-astra 和 gpt-6.1-sol 合在一起收的：要 Astra、要 Sol 都算对得上
        let a = analysis(Decision::Scored, vec![ranked("gpt-6-astra", "gpt", Some(0.8)), ranked("gpt-6-luna", "gpt", Some(0.2))]);
        assert_eq!(judge(Kind::Codex, "astra", &a, 60, None).code, "ok");
        assert_eq!(judge(Kind::Codex, "sol", &a, 60, None).code, "ok");
        // 认不出系列的旧型号：降智，像的是那个型号
        let b = analysis(Decision::Scored, vec![ranked("gpt-5.4", "gpt", Some(0.9)), ranked("gpt-6.2-sol", "gpt", Some(0.1))]);
        let v = judge(Kind::Codex, "sol", &b, 60, None);
        assert_eq!((v.code, v.side().map(|s| (s.like.as_str(), s.dir))), ("downgraded", Some(("gpt-5.4", "lower"))));
        let c = analysis(
            Decision::Scored,
            vec![ranked("gemini-3.5-flash", "gemini", Some(0.6)), ranked("gemini-4-carbon", "gemini", Some(0.4))],
        );
        assert_eq!(judge(Kind::Agy, "carbon", &c, 60, None).code, "downgraded");
        // 参考库里没有要的系列：比例是 0
        let v =
            judge(Kind::Agy, "carbon", &analysis(Decision::Scored, vec![ranked("gemini-4-neon", "gemini", Some(1.0))]), 60, None);
        assert_eq!((v.code, v.share, v.own.is_none()), ("downgraded", Some(0.0), true));
    }

    #[test]
    fn fewer_replies_use_the_reference_temperature() {
        // 有效回复不到三份：lm-detector 不给概率，照参考数据的温度把排序分换成概率，一样算比例、比阈值，只供参考
        let scored = |model: &str, family: &str, score: f64| Ranked { score, ..ranked(model, family, None) };
        let a = analysis(
            Decision::Partial,
            vec![
                scored("claude-opus-5.5", "claude", 2.0),
                scored("claude-fable-5.2", "claude", 1.0),
                scored("deepseek-v4-pro", "deepseek", 0.0),
            ],
        );
        let p = calibrate(&[2.0, 1.0, 0.0], 3.0);
        let v = judge(Kind::Claude, "opus", &a, 60, Some(3.0));
        assert_eq!((v.code, v.tentative, v.share.map(percent)), ("ok", true, Some(95)));
        assert_eq!(v.side().map(|s| (s.like.as_str(), s.top.p)), Some(("Opus", Some(p[0]))));
        // 要 Fable：像 Fable 的只有 5%，最像的另一组是更低的 Opus：疑似降智（不再只看第一名、不管阈值）
        let v = judge(Kind::Claude, "fable", &a, 60, Some(3.0));
        assert_eq!((v.code, v.share.map(percent)), ("downgraded", Some(5)));
        assert_eq!(v.side().map(|s| (s.like.as_str(), s.p)), Some(("Opus", Some(p[0]))));
        assert_eq!(judge(Kind::Claude, "fable", &a, 5, Some(3.0)).code, "ok", "阈值照样管得着");
        // 打分时校准过的（三份有效回复）照打分的概率，不拿温度重算
        let b = analysis(
            Decision::Scored,
            vec![ranked("claude-fable-5.2", "claude", Some(0.7)), ranked("claude-opus-5.5", "claude", Some(0.3))],
        );
        assert_eq!(judge(Kind::Claude, "fable", &b, 60, Some(3.0)).share, Some(0.7));
    }

    #[test]
    fn without_probabilities_the_first_decides_and_it_is_tentative() {
        // 参考数据的校准和检测器对不上（没有温度）：只看第一名，没有比例
        let a = analysis(
            Decision::Partial,
            vec![ranked("claude-opus-5.5", "claude", None), ranked("claude-fable-5.2", "claude", None)],
        );
        let v = judge(Kind::Claude, "fable", &a, 60, None);
        assert_eq!((v.code, v.tentative, v.share), ("downgraded", true, None));
        assert_eq!(v.side().map(|s| (s.like.as_str(), s.p)), Some(("Opus", None)));
        assert_eq!(judge(Kind::Claude, "fable", &a, 1, None).code, "downgraded", "没有比例：阈值管不着");
        let low = analysis(
            Decision::Scored,
            vec![
                ranked("claude-fable-5.2", "claude", Some(0.35)),
                ranked("claude-opus-5.5", "claude", Some(0.33)),
                ranked("claude-sonnet-5.5", "claude", Some(0.32)),
            ],
        );
        let v = judge(Kind::Claude, "fable", &low, 30, None);
        assert_eq!((v.code, v.tentative), ("ok", true), "最像的一组也不到 40%：只供参考");
        assert_eq!(judge(Kind::Claude, "fable", &analysis(Decision::Unscorable, Vec::new()), 60, None).code, "unscorable");
        assert_eq!(judge(Kind::Claude, "fable", &analysis(Decision::NotModel, Vec::new()), 60, None).code, "not_model");
    }

    #[test]
    fn served_models_are_checked_by_series() {
        assert!(served_matches("claude-fable-5-2", "fable"));
        assert!(served_matches("gemini-4-carbon-low", "carbon"));
        assert!(served_matches("", "astra"));
        assert!(!served_matches("claude-opus-5-5", "fable"));
    }

    #[test]
    fn versions_read_the_same_in_every_spelling() {
        use Kind::{Agy, Claude, Codex};
        for (kind, series, name, want) in [
            (Claude, "opus", "claude-opus-5-6", Some((5, 6))),
            (Claude, "opus", "claude-opus-5.6", Some((5, 6))),
            (Claude, "opus", "Claude Opus 5.6", Some((5, 6))),
            (Claude, "opus", "claude-opus-5-6[1m]", Some((5, 6))),
            (Claude, "opus", "claude-opus-5", Some((5, 0))),
            (Claude, "opus", "claude-opus-5-0", Some((5, 0))),
            (Claude, "opus", "claude-opus-4-1-20250805", Some((4, 1))),
            (Claude, "opus", "claude-opus-5-20261222", Some((5, 0))),
            (Claude, "opus", "claude-opus-5-2026-12-22", Some((5, 0))),
            (Claude, "opus", "anthropic/claude-opus-5.6", Some((5, 6))),
            (Codex, "astra", "gpt-6.3-astra", Some((6, 3))),
            (Codex, "astra", "gpt-6-astra", Some((6, 0))),
            (Codex, "sol", "6.1-sol", Some((6, 1))),
            (Agy, "carbon", "gemini-4-carbon-low", Some((4, 0))),
            (Agy, "carbon", "gemini-4.5-carbon-preview", Some((4, 5))),
            // 认不出是哪一版的：别的系列、只写了系列、别家自己起的名字、混着控制字符的
            (Claude, "opus", "claude-sonnet-5-6", None),
            (Claude, "opus", "opus", None),
            (Claude, "opus", "claude-3-opus-20240229", None),
            (Claude, "opus", "claude-opus-5-6-thinking", None),
            (Claude, "opus", "claude-opusplus-5-6", None),
            (Claude, "opus", "claude-opus-5-6\u{1b}[31m", None),
            (Codex, "astra", "gpt-astra", None),
            (Codex, "astra", "", None),
        ] {
            assert_eq!(version_of(kind, series, name), want, "{name:?}");
        }
    }

    #[test]
    fn the_library_may_not_have_the_version_yet() {
        let m = |id: &str, name: &str, family: &str| data::Model {
            id: id.into(),
            display_name: name.into(),
            family: family.into(),
            family_name: String::new(),
        };
        // lm-detector 2026-12-18 的那一份里的写法
        let bank = [
            m("claude-opus-5", "claude-opus-5", "claude"),
            m("claude-opus-5.5", "claude-opus-5.5", "claude"),
            m("claude-sonnet-5.6", "claude-sonnet-5.6", "claude"),
            m("gpt-6-astra", "gpt-6-astra/6.1-sol", "gpt"),
            m("gpt-6.3-astra", "gpt-6.3-astra", "gpt"),
            m("gemini-4-carbon", "gemini-4-carbon", "gemini"),
            m("claude-opus-9", "claude-opus-9", "other"),
        ];
        let has = |kind, series, served| listed(kind, series, served, &bank);
        assert_eq!(has(Kind::Claude, "opus", "claude-opus-5-5"), Some(true));
        assert_eq!(has(Kind::Claude, "opus", "claude-opus-5-6"), Some(false), "只有 Sonnet 是 5.6");
        assert_eq!(has(Kind::Claude, "opus", "claude-opus-9"), Some(false), "别家的不算");
        assert_eq!(has(Kind::Codex, "astra", "gpt-6.3-astra"), Some(true));
        assert_eq!(has(Kind::Codex, "astra", "gpt-6-astra"), Some(true));
        assert_eq!(has(Kind::Codex, "sol", "gpt-6.1-sol"), Some(true), "和 GPT-6 Astra 合在一起收的");
        assert_eq!(has(Kind::Codex, "sol", "gpt-6.2-sol"), Some(false));
        assert_eq!(has(Kind::Agy, "carbon", "gemini-4-carbon-low"), Some(true));
        assert_eq!(has(Kind::Agy, "neon", "gemini-4-neon"), Some(false), "库里没有这个系列");
        assert_eq!(has(Kind::Claude, "opus", ""), None, "工具没记模型");
        assert_eq!(has(Kind::Claude, "opus", "my-opus"), None, "第三方接口自己起的名字：照平常的判断");
    }
}
