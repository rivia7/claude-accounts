//! 给三份回复打分（lm-detector 的 `analysis.rs`，原版 analyzeSharedOutputs）。输出照它的规范形状（英文的说明也照抄）：
//! 存进结果文件备查，也让一致性测试能逐项对。cca 给人看的结论在 verdict.rs。

use super::data::Data;
use super::features::{minimum_numbers, parse_numbers, raw_out_of_range_count, requested_numbers};
use super::ranker::{calibrate, sequence_shape, Sequence};
use crate::py::obj::{Dict, List, V};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Decision {
    Scored,
    Partial,
    Unscorable,
    NotModel,
}

impl Decision {
    pub fn name(self) -> &'static str {
        match self {
            Decision::Scored => "scored",
            Decision::Partial => "partial",
            Decision::Unscorable => "unscorable",
            Decision::NotModel => "not_model",
        }
    }
}

pub struct Ranked {
    pub model: String,
    pub display_name: String,
    pub family: String,
    pub family_name: String,
    pub score: f64,
    pub probability: Option<f64>,
}

pub struct Diagnostic {
    pub index: usize,
    pub parsed_numbers: usize,
    pub minimum_numbers: u64,
    pub accepted: bool,
    pub raw_out_of_range_count: usize,
}

pub struct Evidence {
    pub label: String,
    pub reason: String,
    pub method: String,
}

pub struct Analysis {
    pub decision: Decision,
    pub prediction: String,
    pub prediction_name: String,
    pub family_prediction: String,
    pub family_prediction_name: String,
    /// 按排序分从高到低；只有 Scored、Partial 才有
    pub results: Vec<Ranked>,
    pub ranking_score: Option<f64>,
    /// 第一名在参考库里的闭集概率
    pub probability: Option<f64>,
    pub calibrated: bool,
    pub calibration: Option<super::data::Calibration>,
    pub used_outputs: usize,
    pub diagnostics: Vec<Diagnostic>,
    pub sequence: Option<Sequence>,
    pub method: String,
    pub base_sha256: String,
    pub evidence: Evidence,
}

pub const SCORING_FAILED: &str = "Scoring failed. Check that the reference bank and detector files are valid.";
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

fn evidence(label: &str, reason: String, method: &str) -> Evidence {
    Evidence { label: label.into(), reason, method: method.into() }
}

pub fn join(numbers: &[u32]) -> String {
    numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
}

/// 照 `fpd --input` 给存下来的回复打分：宽松模式下多出来的数截掉，太短的当没有
pub fn analyze_outputs(outputs: &[(String, u64)], data: &Data, strict: bool) -> Result<Analysis, String> {
    if outputs.is_empty() || outputs.len() > 3 || outputs.iter().any(|(_, e)| *e == 0 || *e > MAX_SAFE_INTEGER) {
        return Err("Each input round must contain one to three outputs with text and a positive integer expected_count.".into());
    }
    let prepared: Vec<(String, u64)> = outputs
        .iter()
        .map(|(text, expected)| {
            let numbers = parse_numbers(text);
            let text = if (numbers.len() as u64) < minimum_numbers(*expected) {
                String::new()
            } else if !strict && numbers.len() as u64 > *expected {
                join(&numbers[..*expected as usize])
            } else {
                text.clone()
            };
            (text, *expected)
        })
        .collect();
    let prepared: Vec<(&str, u64)> = prepared.iter().map(|(text, expected)| (text.as_str(), *expected)).collect();
    score(&prepared, data, strict)
}

/// 给 (回复, 要的个数) 打分；超过要的个数的数不进排序。只有排序分不是有限数时出错
pub fn score(outputs: &[(&str, u64)], data: &Data, strict: bool) -> Result<Analysis, String> {
    let parsed: Vec<Vec<u32>> = outputs.iter().map(|(text, _)| parse_numbers(text)).collect();
    let diagnostics: Vec<Diagnostic> = outputs
        .iter()
        .zip(&parsed)
        .enumerate()
        .map(|(index, ((text, expected), numbers))| {
            let minimum = minimum_numbers(*expected);
            Diagnostic {
                index,
                parsed_numbers: numbers.len(),
                minimum_numbers: minimum,
                accepted: numbers.len() as u64 >= minimum,
                raw_out_of_range_count: raw_out_of_range_count(text),
            }
        })
        .collect();
    // 诊断数的是写了多少；排序看的是参考库收录时留下的那一截
    let scored: Vec<Vec<u32>> =
        parsed.iter().zip(outputs).map(|(numbers, (_, expected))| requested_numbers(numbers, *expected).to_vec()).collect();
    let accepted: Vec<Vec<u32>> = scored.iter().zip(&diagnostics).filter(|(_, d)| d.accepted).map(|(n, _)| n.clone()).collect();
    let used = accepted.len();
    let sequence = (used > 0).then(|| sequence_shape(&accepted));
    let model_like = sequence.as_ref().is_some_and(|s| s.model_like);
    let mut analysis = Analysis {
        decision: Decision::Unscorable,
        prediction: String::new(),
        prediction_name: "Not scored".into(),
        family_prediction: String::new(),
        family_prediction_name: String::new(),
        results: Vec::new(),
        ranking_score: None,
        probability: None,
        calibrated: false,
        calibration: None,
        used_outputs: used,
        diagnostics,
        sequence,
        method: "shared-detector-v2".into(),
        base_sha256: data.base_sha256.clone(),
        evidence: evidence(
            "Not enough valid samples",
            format!("Received {used}/3 valid samples. Three valid samples are required."),
            "complete-three-answers",
        ),
    };
    let partial = !strict && used > 0 && used < 3 && outputs.len() <= 3;
    if !partial && (outputs.len() != 3 || used != 3) {
        return Ok(analysis);
    }
    if !model_like {
        analysis.decision = Decision::NotModel;
        analysis.prediction_name = "Not a model reply".into();
        analysis.evidence = evidence(
            "Not like a language model reply",
            "Consecutive numbers change differently from the language-model replies in the reference bank. Program-generated, sorted or shuffled numbers often do this. No ranking was produced.".into(),
            "sequence-shape",
        );
        return Ok(analysis);
    }
    let ranking = data.ranker.rank(if partial { &accepted } else { &scored }).ok_or(SCORING_FAILED)?;
    let calibration = if partial { None } else { data.calibration.as_ref() };
    let probabilities = calibration.map(|c| calibrate(&ranking, c.tau));
    // 稳定排序：同分的照参考库的先后
    let mut order: Vec<usize> = (0..ranking.len()).collect();
    order.sort_by(|&i, &j| ranking[j].total_cmp(&ranking[i]));
    analysis.results = order
        .iter()
        .map(|&i| {
            let model = &data.models[i];
            Ranked {
                model: model.id.clone(),
                display_name: model.display_name.clone(),
                family: model.family.clone(),
                family_name: model.family_name.clone(),
                score: ranking[i],
                probability: probabilities.as_ref().map(|p| p[i]),
            }
        })
        .collect();
    let first = &data.models[order[0]];
    analysis.prediction = first.id.clone();
    analysis.prediction_name = first.display_name.clone();
    analysis.family_prediction = first.family.clone();
    analysis.family_prediction_name = first.family_name.clone();
    analysis.ranking_score = Some(ranking[order[0]]);
    if partial {
        analysis.decision = Decision::Partial;
        analysis.method = "shared-ranker-partial-v1".into();
        let plural = if used == 1 { "" } else { "s" };
        analysis.evidence = evidence(
            "Partial sample ranking",
            format!("Ranked {used} valid sample{plural}. Confidence requires three valid samples."),
            "partial-sample-ranking",
        );
        return Ok(analysis);
    }
    analysis.decision = Decision::Scored;
    analysis.probability = analysis.results[0].probability;
    analysis.evidence = match calibration {
        Some(c) => {
            analysis.calibrated = true;
            analysis.calibration = Some(c.clone());
            evidence(
                "Calibrated ranking",
                "Confidence is a closed-set probability within the reference bank.".into(),
                "reference-calibrated-ranking",
            )
        }
        None => evidence(
            "Uncalibrated ranking",
            "The confidence calibration does not match this detector. Confidence is unavailable.".into(),
            "uncalibrated-ranking",
        ),
    };
    Ok(analysis)
}

fn num(x: Option<f64>) -> V {
    x.map_or(V::None, V::Float)
}

impl Analysis {
    /// 规范形状（和各个 SDK 的一样，每一项都在）
    pub fn to_v(&self) -> V {
        let d = Dict::new();
        d.set("decision", V::str(self.decision.name()));
        d.set("prediction", V::str(&self.prediction));
        d.set("prediction_name", V::str(&self.prediction_name));
        d.set("family_prediction", V::str(&self.family_prediction));
        d.set("family_prediction_name", V::str(&self.family_prediction_name));
        let results = List::new();
        for r in &self.results {
            let e = Dict::new();
            e.set("model", V::str(&r.model));
            e.set("display_name", V::str(&r.display_name));
            e.set("family", V::str(&r.family));
            e.set("family_name", V::str(&r.family_name));
            e.set("score", V::Float(r.score));
            e.set("probability", num(r.probability));
            results.push(V::Dict(e));
        }
        d.set("results", V::List(results));
        d.set("ranking_score", num(self.ranking_score));
        d.set("probability", num(self.probability));
        d.set("probability_status", V::str(if self.calibrated { "reference_calibrated" } else { "unavailable" }));
        d.set("probability_scope", if self.calibrated { V::str("reference-closed-set") } else { V::None });
        d.set(
            "calibration",
            match &self.calibration {
                Some(c) => {
                    let e = Dict::new();
                    e.set("method", V::str("ranking-temperature"));
                    e.set("run", V::str(&c.run));
                    e.set("tau", V::Float(c.tau));
                    e.set("sha256", c.sha256.as_deref().map_or(V::None, V::str));
                    V::Dict(e)
                }
                None => V::None,
            },
        );
        d.set("used_outputs", V::Int(self.used_outputs as i64));
        let diags = List::new();
        for g in &self.diagnostics {
            let e = Dict::new();
            e.set("index", V::Int(g.index as i64));
            e.set("parsed_numbers", V::Int(g.parsed_numbers as i64));
            e.set("minimum_numbers", V::Int(g.minimum_numbers as i64));
            e.set("accepted", V::Bool(g.accepted));
            e.set("raw_out_of_range_count", V::Int(g.raw_out_of_range_count as i64));
            diags.push(V::Dict(e));
        }
        d.set("diagnostics", V::List(diags));
        d.set(
            "sequence",
            match &self.sequence {
                Some(s) => {
                    let e = Dict::new();
                    e.set("autocorrelation", V::Float(s.autocorrelation));
                    e.set("small_step_share", V::Float(s.small_step_share));
                    e.set("model_like", V::Bool(s.model_like));
                    V::Dict(e)
                }
                None => V::None,
            },
        );
        d.set("method", V::str(&self.method));
        let version = Dict::new();
        version.set("base_sha256", V::str(&self.base_sha256));
        d.set("model_version", V::Dict(version));
        let ev = Dict::new();
        ev.set("insufficient", V::Bool(true));
        ev.set("label", V::str(&self.evidence.label));
        ev.set("reason", V::str(&self.evidence.reason));
        ev.set("threshold", V::None);
        ev.set("method", V::str(&self.evidence.method));
        d.set("evidence", V::Dict(ev));
        V::Dict(d)
    }
}
