//! 一份源码切成一块一块：函数、别的有名字的（常量、类型、宏）、剩下的各行。`--changed` 拿两版比出改的是哪几块，`--record` 照行号找
//! 是哪个函数。注释、空行不算；Rust 里只给测试用的（`#[cfg(test)]`）、`use` 也不算

use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Function,
    /// 常量、类型、宏
    Item,
    /// 哪一块都不是的一行：bash 最外层的命令，Rust 的属性、impl 的开头
    Rest,
}

#[derive(Debug)]
pub struct Piece {
    pub kind: Kind,
    /// Rest 没有名字
    pub name: String,
    /// 第几行到第几行（从 0 起，不含结尾）
    pub lines: Range<usize>,
    /// 去掉注释、空行以后的
    pub code: String,
    /// 里面的各个词：看用没用到谁
    pub words: HashSet<String>,
}

impl Piece {
    fn new(kind: Kind, name: String, lines: Range<usize>, code: String) -> Piece {
        Piece { kind, name, lines, words: words(&code), code }
    }
}

/// 一段代码里的各个词（名字里用得了的字连成的一串）
pub fn words(code: &str) -> HashSet<String> {
    code.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|w| !w.is_empty()).map(String::from).collect()
}

/// 去掉 shell 的注释：整行的，和行尾隔着两个以上空格的「  # 说明」（前面的单引号要成对：引号里的不是注释）
pub fn shell_code(line: &str) -> &str {
    if line.trim_start().starts_with('#') {
        return "";
    }
    let cut = line.match_indices("  # ").map(|(i, _)| i).find(|i| {
        let before = line[..*i].trim_end();
        !before.is_empty() && before.matches('\'').count().is_multiple_of(2)
    });
    cut.map_or(line, |i| line[..i].trim_end())
}

/// 各行是不是在一个 here-document 里面（结束的那一行也算）
fn heredocs(lines: &[&str]) -> Vec<bool> {
    // <<< 不是它
    let quoted = Regex::new(r#""(?:[^"\\]|\\.)*""#).expect("写死的正则");
    let begin = Regex::new(r#"(?:^|[^<])<<(-?)\s*(?:'(\w+)'|"(\w+)"|([A-Za-z_]\w*))"#).expect("写死的正则");
    let mut end: Option<(String, bool)> = None;
    let inside = |line: &&str| {
        if let Some((word, tabs)) = &end {
            if (if *tabs { line.trim_start_matches('\t') } else { line }) == word {
                end = None;
            }
            return true;
        }
        if line.contains("<<") && !line.trim_start().starts_with('#') {
            let bare = quoted.replace_all(line, |c: &regex::Captures| {
                // 引号里的 << 是字；<<"EOF" 的引号留着
                if c[0].contains("<<") {
                    String::new()
                } else {
                    c[0].to_string()
                }
            });
            end = begin.captures(&bare).map(|c| {
                let word = (2..5).find_map(|i| c.get(i)).map_or("", |m| m.as_str());
                (word.to_string(), &c[1] == "-")
            });
        }
        false
    };
    lines.iter().map(inside).collect()
}

/// 从 at 那一行开始的赋值到哪一行为止（不含）：引号都收了。给出赋了值的各个名字（一行里可以有几个）；不是赋值就是 None
fn assigned(lines: &[&str], at: usize) -> Option<(Vec<String>, usize)> {
    let head = Regex::new(r"^([A-Za-z_]\w*)\+?=").expect("写死的正则");
    head.captures(lines[at])?;
    let mut names = Vec::new();
    let mut quote = None;
    for (i, line) in lines.iter().enumerate().skip(at) {
        let code = if quote.is_none() { shell_code(line) } else { line };
        let (mut escaped, mut fresh) = (false, i == at);
        for (from, c) in code.char_indices() {
            if fresh && quote.is_none() {
                names.extend(head.captures(&code[from..]).map(|c| c[1].to_string()));
            }
            fresh = quote.is_none() && c == ' ';
            match (c, quote) {
                _ if escaped => escaped = false,
                ('\\', None | Some('"')) => escaped = true,
                ('\'' | '"', None) => quote = Some(c),
                (_, Some(q)) if q == c => quote = None,
                _ => {}
            }
        }
        if quote.is_none() {
            return Some((names, i + 1));
        }
    }
    Some((names, lines.len()))
}

/// bash 脚本：行首的 `名字() {` 到行首的 `}`（写在一行里的就是那一行）是一个函数；最外层的赋值（可以有好几行）是有名字的一块，一行里
/// 赋几个名字就是几块
pub fn bash(text: &str) -> Vec<Piece> {
    let head = Regex::new(r"^([A-Za-z_]\w*)\(\)\s*\{").expect("写死的正则");
    let lines: Vec<&str> = text.lines().collect();
    let inside = heredocs(&lines);
    let code = |range: Range<usize>| {
        // here-document 里的照原样：里面的注释也是内容
        let own = range.map(|i| if inside[i] { lines[i] } else { shell_code(lines[i]) });
        own.filter(|l| !l.trim().is_empty()).collect::<Vec<&str>>().join("\n")
    };
    let mut pieces = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let own = shell_code(lines[at]);
        let (kind, names, end) = if let Some(c) = head.captures(own) {
            let one_line = own.ends_with(" }") || own.ends_with(";}");
            let last = if one_line { Some(at) } else { (at..lines.len()).find(|i| lines[*i] == "}" && !inside[*i]) };
            (Kind::Function, vec![c[1].to_string()], last.map_or(lines.len(), |i| i + 1))
        } else if let Some((names, end)) = assigned(&lines, at) {
            (Kind::Item, names, end)
        } else {
            (Kind::Rest, vec![String::new()], at + 1)
        };
        // 好几行的值里，像注释的也是内容
        let code = if kind == Kind::Item && end > at + 1 { lines[at..end].join("\n") } else { code(at..end) };
        if !code.is_empty() {
            pieces.extend(names.into_iter().map(|name| Piece::new(kind, name, at..end, code.clone())));
        }
        at = end;
    }
    pieces
}

/// Rust 的一行：去掉注释以后的代码，开头时在第几层括号里，开头是不是还在一个字符串或者块注释里
#[derive(Debug, Default)]
struct Line {
    code: String,
    depth: usize,
    inside: bool,
}

fn rust_lines(text: &str) -> Vec<Line> {
    enum In {
        Code,
        Comment(usize),
        Text,
        Raw(usize),
    }
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let (mut lines, mut line) = (Vec::new(), Line::default());
    let (mut state, mut depth, mut i) = (In::Code, 0usize, 0);
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            let next = Line { code: String::new(), depth, inside: !matches!(state, In::Code) };
            lines.push(std::mem::replace(&mut line, next));
            i += 1;
            continue;
        }
        // 这一步吃掉几个字符；注释里的不留
        let mut take = 1;
        let mut keep = true;
        match state {
            In::Comment(deep) => {
                keep = false;
                match (c, at(i + 1)) {
                    ('*', '/') => {
                        take = 2;
                        state = if deep == 1 { In::Code } else { In::Comment(deep - 1) };
                    }
                    ('/', '*') => {
                        take = 2;
                        state = In::Comment(deep + 1);
                    }
                    _ => {}
                }
            }
            In::Text => match c {
                '\\' if at(i + 1) != '\n' => take = 2,
                '"' => state = In::Code,
                _ => {}
            },
            In::Raw(marks) => {
                if c == '"' && (1..=marks).all(|n| at(i + n) == '#') {
                    take = 1 + marks;
                    state = In::Code;
                }
            }
            In::Code => match c {
                '/' if at(i + 1) == '/' => {
                    keep = false;
                    take = chars[i..].iter().take_while(|c| **c != '\n').count();
                }
                '/' if at(i + 1) == '*' => {
                    keep = false;
                    take = 2;
                    state = In::Comment(1);
                }
                '"' => state = In::Text,
                // r"…"、r#"…"#（前面可以有 b、c）；别的名字里的 r 不是
                'r' if i == 0 || !word(at(i - 1)) || ("bc".contains(at(i - 1)) && (i == 1 || !word(at(i - 2)))) => {
                    let marks = chars[i + 1..].iter().take_while(|c| **c == '#').count();
                    if at(i + 1 + marks) == '"' {
                        take = 2 + marks;
                        state = In::Raw(marks);
                    }
                }
                // 一个字符，还是生命周期的名字
                '\'' if at(i + 1) == '\\' => take = 3 + chars[i + 3..].iter().take_while(|c| **c != '\'').count() + 1,
                '\'' if at(i + 2) == '\'' => take = 3,
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                _ => {}
            },
        }
        if keep {
            line.code.extend(&chars[i..(i + take).min(chars.len())]);
        }
        i += take;
    }
    lines.push(line);
    lines
}

/// Rust 的源码（rustfmt 排过的：一样东西从新的一行开始、在行尾结束）。impl、trait、mod 里面的一样一样算；函数里面的算它外面的那个
pub fn rust(text: &str) -> Vec<Piece> {
    let re = |s: &str| Regex::new(s).expect("写死的正则");
    let function = re(r#"^(?:pub(?:\([^)]*\))? )?(?:(?:default|async|unsafe|const|extern "[^"]*") )*fn (\w+)"#);
    let item = re(r"^(?:pub(?:\([^)]*\))? )?(?:(?:const|static|static mut|type|struct|enum|union) (\w+)|macro_rules! (\w+))");
    let skipped = re(r"^(?:pub(?:\([^)]*\))? )?(?:use |mod \w+;|extern crate )");
    let lines = rust_lines(text);
    // 从 at 开始的这一样到哪一行为止（不含）：括号都收了，那一行以 ; 或者 } 结尾
    let end = |at: usize| {
        let closed = |i: usize| lines.get(i + 1).is_none_or(|next| next.depth <= lines[at].depth && !next.inside);
        let ends = |i: &usize| closed(*i) && lines[*i].code.trim_end().ends_with([';', '}']);
        (at..lines.len()).find(ends).map_or(lines.len(), |i| i + 1)
    };
    let mut pieces = Vec::new();
    // 属性算它下面那一样的
    let mut attributes = String::new();
    let (mut at, mut test) = (0, false);
    while at < lines.len() {
        let code = lines[at].code.trim();
        if code.is_empty() || code == "}" {
            at += 1;
            continue;
        }
        if code == "#[cfg(test)]" {
            test = true;
            at += 1;
            continue;
        }
        if code.starts_with("#[") {
            let to = (at + 1..lines.len()).find(|i| lines[*i].depth <= lines[at].depth).unwrap_or(lines.len());
            lines[at..to].iter().for_each(|l| attributes += &format!("{}\n", l.code.trim_end()));
            at = to;
            continue;
        }
        let attributes = std::mem::take(&mut attributes);
        if std::mem::take(&mut test) || skipped.is_match(code) {
            at = end(at);
            continue;
        }
        let (kind, name, to) = if let Some(c) = function.captures(code) {
            (Kind::Function, c[1].to_string(), end(at))
        } else if let Some(c) = item.captures(code) {
            (Kind::Item, c.get(1).or(c.get(2)).map_or("", |m| m.as_str()).to_string(), end(at))
        } else {
            (Kind::Rest, String::new(), at + 1)
        };
        let own: Vec<&str> = lines[at..to].iter().map(|l| l.code.trim_end()).filter(|l| !l.is_empty()).collect();
        pieces.push(Piece::new(kind, name, at..to, attributes + &own.join("\n")));
        at = to;
    }
    pieces
}

/// Rust 的源码去掉注释
pub fn rust_code(text: &str) -> String {
    rust_lines(text).iter().map(|l| l.code.trim_end()).filter(|l| !l.is_empty()).collect::<Vec<&str>>().join("\n")
}

/// 去掉了注释的 Rust 源码用到 roots（`kit|crate` 这样写）里的哪些名字：`kit::名字`、`use kit::{…}` 里写着的，和各个宏
pub fn modules(code: &str, roots: &str) -> BTreeSet<String> {
    let re = |s: String| Regex::new(&s).expect("写死的正则");
    let path = re(format!(r"\b(?:{roots})::(\w+)"));
    let uses = re(format!(r"(?m)^\s*(?:pub(?:\([^)]*\))? )?use (?:{roots})::([^;]*);"));
    let call = re(r"\b(\w+)!\s?[\[({]".to_string());
    let mut all: BTreeSet<String> = path.captures_iter(code).chain(call.captures_iter(code)).map(|c| c[1].to_string()).collect();
    uses.captures_iter(code).for_each(|c| all.extend(words(&c[1])));
    all
}

#[derive(Debug, Default, PartialEq)]
pub struct Changed {
    pub functions: BTreeSet<String>,
    pub items: BTreeSet<String>,
    pub rest: BTreeSet<String>,
}

pub fn changed(old: &[Piece], new: &[Piece]) -> Changed {
    // 重名的（几个 impl 里都有 new）接在一起比
    let named = |pieces: &[Piece], kind: Kind| {
        let mut all: BTreeMap<String, String> = BTreeMap::new();
        for p in pieces.iter().filter(|p| p.kind == kind) {
            let code = all.entry(p.name.clone()).or_default();
            *code += &p.code;
            code.push('\n');
        }
        all
    };
    let differ = |kind: Kind| {
        let (old, new) = (named(old, kind), named(new, kind));
        old.keys().chain(new.keys()).filter(|n| old.get(*n) != new.get(*n)).cloned().collect()
    };
    let lines = |pieces: &[Piece]| -> BTreeSet<String> {
        pieces.iter().filter(|p| p.kind == Kind::Rest).map(|p| p.code.trim().to_string()).collect()
    };
    let (before, after) = (lines(old), lines(new));
    Changed {
        functions: differ(Kind::Function),
        items: differ(Kind::Item),
        rest: before.symmetric_difference(&after).cloned().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brief(pieces: &[Piece]) -> Vec<String> {
        let one = |p: &Piece| format!("{:?} {} {}-{}", p.kind, p.name, p.lines.start + 1, p.lines.end);
        pieces.iter().map(one).collect()
    }

    const SH: &str = r##"#!/bin/bash
VERSION="1"   # 说明
A=1 B='x y' C="$(echo "a b")"
USAGE="用法: x
  # 不是注释 A=2
  it's \"y\""
say() { echo "$1"; }

# 说明
list() {   # 说明
	cat <<'SH'
inner() {
	# 这一行是内容
}
SH
	echo "cat <<'EOF'"
}
short() { local a=${1}
	:
}
case "$1" in
	list) list ;;
esac
"##;

    #[test]
    fn bash_functions_and_the_rest() {
        let pieces = bash(SH);
        let want = [
            "Item VERSION 2-2",
            "Item A 3-3",
            "Item B 3-3",
            "Item C 3-3",
            "Item USAGE 4-6",
            "Function say 7-7",
            "Function list 10-17",
            "Function short 18-20",
            "Rest  21-21",
            "Rest  22-22",
            "Rest  23-23",
        ];
        assert_eq!(brief(&pieces), want);
        assert_eq!(pieces[0].code, "VERSION=\"1\"");
        assert!(pieces[6].code.contains("# 这一行是内容") && !pieces[6].code.contains("# 说明"));
    }

    const RS: &str = r##"//! 说明
use std::io;

/// 说明
const NAMES: [&str; 2] =
    ["a", "}"];
const SCRIPT: &str = r#"
fn not_this() {
"#;

#[derive(Debug)]
struct Box<'a> {
    name: &'a str, // 说明
}

impl<'a> Box<'a> {
    pub(crate) const fn new(name: &'a str) -> Box<'a> {
        Box { name }
    }

    async fn run<T>(&self, c: char) -> bool
    where
        T: Copy,
    {
        fn inner() {}
        c == '"' || c == '\'' || c == '{' /* 说明 { */
    }
}

#[cfg(test)]
mod tests {
    fn unit() {}
}

pub fn last() {}
"##;

    #[test]
    fn rust_functions_and_items() {
        let want = [
            "Item NAMES 5-6",
            "Item SCRIPT 7-9",
            "Item Box 12-14",
            "Rest  16-16",
            "Function new 17-19",
            "Function run 21-27",
            "Function last 35-35",
        ];
        let pieces = rust(RS);
        assert_eq!(brief(&pieces), want);
        assert!(pieces[2].code.starts_with("#[derive(Debug)]\nstruct Box"), "{:?}", pieces[2]);
    }

    #[test]
    fn modules_come_from_paths_and_uses() {
        let code = [
            "use kit::{",
            "    json::{self, Obj},",
            "};",
            "// kit::not",
            "pub use crate::relay::Phone;",
            "fn f() { kit::fsx::read(x); io::y(); list![1] }",
        ];
        let code = rust_code(&code.join("\n"));
        let names = |roots: &str| modules(&code, roots).into_iter().collect::<Vec<String>>().join(" ");
        assert_eq!(names("kit"), "Obj fsx json list self");
        assert_eq!(names("super|crate"), "Phone list relay");
    }

    #[test]
    fn only_code_counts_as_a_change() {
        let diff = |old: &str, new: &str| changed(&rust(old), &rust(new));
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<BTreeSet<String>>();
        let noise = RS
            .replace("/// 说明", "/// 别的说明\n")
            .replace("// 说明", "// 别的")
            .replace("fn unit() {}", "fn unit() { x }")
            .replace("std::io", "std::fs");
        assert_eq!(diff(RS, &noise), Changed::default());
        assert_eq!(diff(RS, &RS.replace("Box { name }", "Box { name: \"\" }")).functions, names(&["new"]));
        let got = diff(RS, &RS.replace("\"a\"", "\"b\"").replace("pub fn last() {}", "").replace("(Debug)", "(Clone)"));
        assert_eq!((got.functions, got.items, got.rest), (names(&["last"]), names(&["NAMES", "Box"]), names(&[])));
        assert_eq!(
            diff(RS, &RS.replace("impl<'a> Box<'a> {", "impl Box<'_> {")).rest,
            names(&["impl Box<'_> {", "impl<'a> Box<'a> {"])
        );
        let new = SH.replace("VERSION=\"1\"", "VERSION=\"2\"").replace("是内容", "也是内容").replace("esac", "esac; x");
        let sh = changed(&bash(SH), &bash(&new));
        assert_eq!((sh.functions, sh.items, sh.rest), (names(&["list"]), names(&["VERSION"]), names(&["esac", "esac; x"])));
    }
}
