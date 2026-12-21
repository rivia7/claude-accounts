//! 各节用到的函数、变量都有定义（`cca-test lint sects regress.sh`）
//!
//! 各节不是一条直线：一节看得到的只有脚本开头的那一段、它自己、它接着的那一串。少了定义不会报错——函数是「没有这个命令」，变量是空的，
//! 取反的断言（`! grep …`）照样过，等于没测。这里粗看一遍（不是真的解析 bash）：引号里的、heredoc 里的一样算；拿不准的算有定义，
//! 所以只会少报、不会乱报

use super::plan;
use super::source::shell_code;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};

/// 从环境里来的（还有 CCA_ 开头的：假命令、run 带着的）
const FROM_ENV: [&str; 17] = [
    "BASH_LINENO",
    "DEBUG_OUT",
    "HOME",
    "HOSTNAME",
    "IFS",
    "LINENO",
    "OPTARG",
    "PATH",
    "PWD",
    "RANDOM",
    "SECONDS",
    "SL_CMD",
    "TERM",
    "TIMING",
    "TMPDIR",
    "UID",
    "USER",
];

struct Rules {
    function: Regex,
    assign: Regex,
    list: Regex,
    read: Regex,
    uses: Regex,
    word: Regex,
}

impl Rules {
    fn new() -> Rules {
        let re = |s: &str| Regex::new(s).expect("写死的正则");
        Rules {
            function: re(r"(?:^|[;{(&|]\s*)([A-Za-z_]\w*)\(\)\s*\{"),
            // 赋值、命令前面带的、命令参数里的 名字=值
            assign: re(r#"(?:^|[\s;&|(){"'`])([A-Za-z_]\w*)\+?="#),
            list: re(r"\b(?:for|local|printf -v|select)\s+((?:[A-Za-z_]\w*(?:=\S*)?\s*)+)"),
            read: re(r#"\bread((?:\s+-[A-Za-z]+(?:\s+(?:''|"[^"]*"|[0-9.]+))?)*)((?:\s+[A-Za-z_]\w*)+)"#),
            uses: re(r"(^|.)\$(\{?)([A-Za-z_]\w*)(.?)"),
            word: re(r"[A-Za-z_]\w*"),
        }
    }
}

#[derive(Default)]
struct Defined<'a> {
    functions: BTreeSet<&'a str>,
    variables: BTreeSet<&'a str>,
}

fn defined<'a>(rules: &Rules, lines: &[&'a str]) -> Defined<'a> {
    let mut got = Defined::default();
    for line in lines.iter().map(|l| shell_code(l)) {
        got.functions.extend(rules.function.captures_iter(line).filter_map(|c| c.get(1)).map(|m| m.as_str()));
        got.variables.extend(rules.assign.captures_iter(line).filter_map(|c| c.get(1)).map(|m| m.as_str()));
        let lists = rules.list.captures_iter(line).filter_map(|c| c.get(1));
        for names in lists.chain(rules.read.captures_iter(line).filter_map(|c| c.get(2))) {
            got.variables.extend(names.as_str().split_whitespace().filter_map(|w| rules.word.find(w)).map(|m| m.as_str()));
        }
    }
    got
}

/// 这一行里有没有把 name 当命令用：在开头、分隔符、引号后面，后面是空格、分隔符、引号或者行尾。双引号里单独一个词（`"other"`）是值；
/// 单引号里的是断言（`ok '说明' 'cx_clean'`）
fn runs(line: &str, name: &str) -> bool {
    let before = |text: &str| {
        let text = text.trim_end_matches(' ');
        let word = text.rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or_default();
        text.is_empty()
            || text.ends_with([';', '&', '|', '(', '{', '!', '`', '"', '\'', '\t'])
            || ["do", "then", "else", "eval", "if", "while", "until"].contains(&word)
    };
    let after = |text: &str| text.is_empty() || text.starts_with([' ', ';', '&', '|', ')', '"', '\'', '`']);
    line.match_indices(name).any(|(i, _)| {
        let (head, tail) = (&line[..i], &line[i + name.len()..]);
        before(head) && after(tail) && !(head.ends_with('"') && tail.starts_with('"'))
    })
}

/// 一节用到、却没有定义的：（节名、脚本的第几行、名字）。脚本里各节的先后写错了是 Err
pub fn undefined(script: &str) -> Result<Vec<(String, usize, String)>, String> {
    let sects = plan::parse(script)?;
    let rules = Rules::new();
    let lines: Vec<&str> = script.lines().collect();
    let body = |i: usize| &lines[sects[i].line..sects.get(i + 1).map_or(lines.len(), |next| next.line - 1)];
    let shared = defined(&rules, &lines[..sects.first().map_or(lines.len(), |s| s.line - 1)]);
    let own: Vec<Defined> = (0..sects.len()).map(|i| defined(&rules, body(i))).collect();
    let everywhere: BTreeSet<&str> = own.iter().flat_map(|d| d.functions.iter().copied()).collect();

    let mut missing = Vec::new();
    for (i, sect) in sects.iter().enumerate() {
        let mut seen = vec![&shared, &own[i]];
        let mut up = sect.after;
        while let Some(at) = up {
            seen.push(&own[at]);
            up = sects[at].after;
        }
        let variable = |n: &str| n.starts_with("CCA_") || FROM_ENV.contains(&n) || seen.iter().any(|d| d.variables.contains(n));
        let function = |n: &str| seen.iter().any(|d| d.functions.contains(n));
        // 同一个名字只说头一处
        let mut first: BTreeMap<String, usize> = BTreeMap::new();
        for (at, line) in body(i).iter().map(|l| shell_code(l)).enumerate() {
            let mut miss = |name: String| {
                first.entry(name).or_insert(sect.line + 1 + at);
            };
            for c in rules.uses.captures_iter(line) {
                // \$名字 是字面的；${名字:-…} 这种带着缺省的，没有也不要紧
                let (escaped, optional) = (&c[1] == "\\", &c[2] == "{" && [":", "-", "+", "="].contains(&&c[4]));
                if !escaped && !optional && !variable(&c[3]) {
                    miss(format!("${}", &c[3]));
                }
            }
            for word in rules.word.find_iter(line).map(|m| m.as_str()) {
                if everywhere.contains(word) && !function(word) && runs(line, word) {
                    miss(word.to_string());
                }
            }
        }
        missing.extend(first.into_iter().map(|(name, line)| (sect.name.clone(), line, name)));
    }
    Ok(missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(script: &str) -> Vec<String> {
        undefined(script).unwrap().into_iter().map(|(sect, line, name)| format!("{sect}:{line} {name}")).collect()
    }

    const SCRIPT: &str = r#"#!/bin/bash
T=$HOME; say() { echo "$1"; }
if sect 1 after -; then
A=1; tool() { :; }
read -r -t 1 one two < x
for i in 1 2; do say "$i $A $one $two ${LATER:-}"; done
fi
if sect 2; then
tool "$A"; B=1
ok "说明" 'tool && [ "$B" = 1 ]'   # $GONE 在注释里
fi
if sect 3 after 1; then
[ "$B" = 1 ] || printf '%s' "\$C $CCA_T"
ok "说明" '! helper x && [ "$A" = 1 ]'
fi
if sect 4 after 1; then
helper() { tool; }
fi
"#;

    #[test]
    fn names_come_from_the_shared_part_and_the_ones_before() {
        // 2 接着 1：看得到 A、tool。3 也接着 1：看不到 2 的 B、4 的 helper
        assert_eq!(found(SCRIPT), ["3:13 $B", "3:14 helper"]);
        assert_eq!(found(&SCRIPT.replace("if sect 3 after 1", "if sect 3 after 2")), ["3:14 helper"]);
        assert!(undefined("if sect 2 after 1; then\nfi\n").is_err());
    }

    #[test]
    fn only_commands_count_as_calls() {
        assert!(runs("helper x", "helper") && runs("a && helper", "helper") && runs("out=$(helper)", "helper"));
        assert!(runs("ok '! helper x'", "helper") && runs("if helper; then", "helper") && runs("ok 'helper'", "helper"));
        assert!(!runs("echo helper", "helper") && !runs("helper-more", "helper") && !runs("my_helper x", "helper"));
        assert!(!runs(r#"{"name":"helper"}"#, "helper"));
    }
}
