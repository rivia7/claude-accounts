//! 移植的正确性：解析数字的用例照 lm-detector 的 sdk/conformance/parse.json 抄进来；打分要和它的 analyze.json 逐项对，
//! 那份数据大（参考库 18 MB、检测器 6.5 MB）、仓库里不放：设了 CCA_FP_CONFORMANCE（lm-detector 的 sdk/conformance 目录）和
//! CCA_FP_DATA（和 analyze.json 同一次构建的 data 目录：unified_bank.json、shared_detector.bin）才跑，没设时跳过。
//! 怎么拿到那一版数据见 docs/dev/fingerprint.md「测试」。

use super::analysis::analyze_outputs;
use super::challenge::generate;
use super::data::decode_data;
use super::features::parse_numbers;
use crate::py::obj::V;

#[test]
fn parse_cases() {
    let cases: &[(&str, &[u32])] = &[
        ("12, 13, 14", &[12, 13, 14]),
        ("abc 12, 13 def 9", &[12, 13]),
        ("-5, 007, 3.5, 99999, 400, 355, 0, 1", &[5, 7, 3, 5, 355, 1]),
        ("1、2、3。４５ 6", &[1, 2, 3, 6]),
        ("中12，13文14 15", &[12, 13]),
        ("été 1 2 3 x 4 5", &[1, 2, 3]),
        ("1\n2\r\n3\t4", &[1, 2, 3, 4]),
        ("", &[]),
        ("ｱ1 2", &[1, 2]),
        ("1e5 2 3", &[5, 2, 3]),
        ("١٢٣ 5 6", &[5, 6]),
    ];
    for (text, want) in cases {
        assert_eq!(parse_numbers(text), *want, "{text:?}");
    }
}

#[test]
fn challenges_have_distinct_counts() {
    for _ in 0..20 {
        let cs = generate(3);
        assert_eq!(cs.len(), 3);
        let mut counts: Vec<u64> = cs.iter().map(|c| c.expected_count).collect();
        assert!(counts.iter().all(|n| (292..=332).contains(n)));
        assert!(cs.iter().all(|c| c.prompt.contains(&c.expected_count.to_string())));
        counts.sort();
        counts.dedup();
        assert_eq!(counts.len(), 3);
    }
}

/// 照 lm-detector 的 conformance.rs：数在相对 1e-9 以内算一样，别的要一模一样
fn compare(expected: &V, actual: &V, path: &str, fails: &mut Vec<String>) {
    let num = |v: &V| if v.is_bool() { None } else { v.as_num() };
    match (expected, actual) {
        (V::Dict(a), V::Dict(b)) => {
            let (ka, kb) = (a.keys(), b.keys());
            if ka.len() != kb.len() || ka.iter().any(|k| !b.has(k)) {
                fails.push(format!("{path}: 键不一样 {ka:?} / {kb:?}"));
                return;
            }
            for k in ka {
                compare(&a.at(&k), &b.at(&k), &format!("{path}.{k}"), fails);
            }
        }
        (V::List(a), V::List(b)) => {
            if a.len() != b.len() {
                fails.push(format!("{path}: 长度 {} / {}", a.len(), b.len()));
                return;
            }
            for (i, (x, y)) in a.items().iter().zip(b.items().iter()).enumerate() {
                compare(x, y, &format!("{path}[{i}]"), fails);
            }
        }
        _ if num(expected).is_some() || num(actual).is_some() => match (num(expected), num(actual)) {
            (Some(a), Some(b)) if (a - b).abs() <= 1e-9 * 1f64.max(a.abs()).max(b.abs()) => {}
            _ => fails.push(format!("{path}: {} / {}", expected.py_repr(), actual.py_repr())),
        },
        _ => {
            if !expected.py_eq(actual) {
                fails.push(format!("{path}: {} / {}", expected.py_repr(), actual.py_repr()));
            }
        }
    }
}

#[test]
fn conformance() {
    let (Ok(dir), Ok(data_dir)) = (std::env::var("CCA_FP_CONFORMANCE"), std::env::var("CCA_FP_DATA")) else {
        eprintln!("没设 CCA_FP_CONFORMANCE / CCA_FP_DATA：跳过 lm-detector 的一致性测试");
        return;
    };
    let read = |p: String| std::fs::read(&p).unwrap_or_else(|e| panic!("读不了 {p}：{e}"));
    let templates = read(format!("{dir}/templates.json"));
    assert_eq!(templates, include_bytes!("templates.json"), "templates.json 和 lm-detector 的不一样了");
    let data = decode_data(&read(format!("{data_dir}/unified_bank.json")), &read(format!("{data_dir}/shared_detector.bin")))
        .unwrap_or_else(|e| panic!("{e}"));
    let fixture = crate::py::json::loads(&String::from_utf8(read(format!("{dir}/analyze.json"))).unwrap()).unwrap();
    let fixture = fixture.as_dict().unwrap();
    let built = fixture.dict("data").and_then(|d| d.str("built_at")).unwrap();
    assert_eq!(&*built, data.built_at, "CCA_FP_DATA 不是 analyze.json 那一次的数据");
    let mut fails = Vec::new();
    let cases = fixture.list("cases").unwrap();
    for case in cases.items() {
        let case = case.as_dict().unwrap();
        let name = case.str("name").unwrap();
        let strict = case.truthy("strict");
        let outputs: Vec<(String, u64)> = case
            .list("outputs")
            .unwrap()
            .items()
            .iter()
            .map(|o| {
                let o = o.as_dict().unwrap();
                (o.str("text").unwrap().to_string(), o.at("expected_count").as_int().unwrap() as u64)
            })
            .collect();
        let actual = match analyze_outputs(&outputs, &data, strict) {
            Ok(a) => a.to_v(),
            Err(e) => {
                let d = crate::py::obj::Dict::new();
                d.set("error", V::str(e));
                V::Dict(d)
            }
        };
        compare(&case.at("expected"), &actual, &format!("{name}"), &mut fails);
    }
    assert!(fails.is_empty(), "和 lm-detector 对不上的 {} 处：\n{}", fails.len(), fails.join("\n"));
    eprintln!("lm-detector 一致性测试：{} 个用例都对上了", cases.len());
}
