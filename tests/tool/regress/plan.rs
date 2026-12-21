//! 回归有哪些节、谁接着谁：从 regress.sh 里 `if sect 名字 …; then` 那些行读出来
//!
//! 写法：`if sect 名字 [after 哪一节] [with 哪几节…]; then`
//! - after：接着哪一节跑完以后的沙箱跑（那时的变量、函数也带上）；不写是写在它上面的那一节，`after -` 是刚建好的沙箱
//! - with：还要等这几节跑完（要用它们存在 `$CCA_SECT_RUN/guifx` 里的东西），选中了的才等；`suite` 是等 suite 各模块和单元测试，
//!   `swift` 是等 App 的契约测试编好
//!
//! 名字里带点的是一节拆出来的一份（`10f3.lim`）：点名 `10f3` 就是它和它的各份

use std::collections::BTreeSet;

/// 一节
#[derive(Clone, Debug, PartialEq)]
pub struct Sect {
    pub name: String,
    /// 它那一行是脚本的第几行
    pub line: usize,
    /// 接着哪一节（在表里的位置）；None 是刚建好的沙箱
    pub after: Option<usize>,
    /// 还要等哪几节
    pub with: Vec<usize>,
    /// 还要等 suite 和单元测试
    pub suite: bool,
    /// 还要等 App 的契约测试编好
    pub swift: bool,
}

/// 读出各节，照脚本里的先后。写错了（重名、接着一个没有的、写在后面的）说出是哪一行
pub fn parse(script: &str) -> Result<Vec<Sect>, String> {
    let mut sects: Vec<Sect> = Vec::new();
    for (i, line) in script.lines().enumerate() {
        let Some(rest) = line.strip_prefix("if sect ") else { continue };
        let bad = |why: String| format!("regress.sh 第 {} 行：{why}", i + 1);
        let Some(words) = rest.strip_suffix("; then") else { return Err(bad("写法是 if sect 名字 …; then".to_string())) };
        let mut words = words.split_whitespace();
        let name = words.next().unwrap_or_default().to_string();
        let find = |n: &str| sects.iter().position(|s| s.name == n).ok_or_else(|| bad(format!("上面没有 {n} 这一节")));
        if name.is_empty() || find(&name).is_ok() {
            return Err(bad(format!("节名空着，或者上面已经有了：{name}")));
        }
        let mut sect = Sect { name, line: i + 1, after: sects.len().checked_sub(1), with: Vec::new(), suite: false, swift: false };
        let mut words = words.peekable();
        if words.next_if_eq(&"after").is_some() {
            sect.after = match words.next() {
                Some("-") => None,
                Some(n) => Some(find(n)?),
                None => return Err(bad("after 后面没写哪一节".to_string())),
            };
        }
        match words.next() {
            None => {}
            Some("with") => {
                for n in words {
                    match n {
                        "suite" => sect.suite = true,
                        "swift" => sect.swift = true,
                        _ => sect.with.push(find(n)?),
                    }
                }
            }
            Some(word) => return Err(bad(format!("不认识 {word}"))),
        }
        sects.push(sect);
    }
    Ok(sects)
}

/// 点名这一节：它自己，和它拆出来的各份
pub fn named(sects: &[Sect], name: &str) -> Vec<usize> {
    let part = |s: &Sect| s.name == name || s.name.strip_prefix(name).is_some_and(|rest| rest.starts_with('.'));
    (0..sects.len()).filter(|i| part(&sects[*i])).collect()
}

/// 选中这几节时要跑的：它们自己，和它们接着的那一串（前面的不跑，后面的没有沙箱可接）。只靠 with 等别的节的（App 的契约测试），
/// 它等的那些里有选中的就也跑——那几节存下的东西就是给它查的
pub fn closure(sects: &[Sect], picked: &BTreeSet<usize>) -> BTreeSet<usize> {
    let mut all = picked.clone();
    let pull = |all: &mut BTreeSet<usize>, mut at: usize| {
        while let Some(up) = sects[at].after {
            if !all.insert(up) {
                break;
            }
            at = up;
        }
    };
    for at in picked {
        pull(&mut all, *at);
    }
    for (at, sect) in sects.iter().enumerate() {
        if !sect.with.is_empty() && sect.with.iter().any(|w| picked.contains(w)) && all.insert(at) {
            pull(&mut all, at);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "\
#!/bin/bash
sect() { return 0; }
if sect 1 after -; then
fi
if sect 2; then
if [ -n x ]; then
fi
fi
if sect 10f3 after 1; then
fi
if sect 10f3.lim after 10f3; then
fi
if sect 10hc after - with swift 2 10f3; then
fi
if sect unit after - with suite; then
fi
";

    fn names(sects: &[Sect], picked: &[&str]) -> Vec<String> {
        let at = |n: &&str| sects.iter().position(|s| s.name == **n).unwrap();
        closure(sects, &picked.iter().map(at).collect()).into_iter().map(|i| sects[i].name.clone()).collect()
    }

    #[test]
    fn sections_and_who_follows_whom() {
        let sects = parse(SCRIPT).unwrap();
        let brief: Vec<(&str, Option<usize>, &[usize], bool, bool)> =
            sects.iter().map(|s| (s.name.as_str(), s.after, &s.with[..], s.suite, s.swift)).collect();
        assert_eq!(
            brief,
            [
                ("1", None, &[][..], false, false),
                ("2", Some(0), &[], false, false),
                ("10f3", Some(0), &[], false, false),
                ("10f3.lim", Some(2), &[], false, false),
                ("10hc", None, &[1, 2], false, true),
                ("unit", None, &[], true, false)
            ]
        );
        for (line, why) in [
            ("if sect 2; then", "第 1 行"),
            ("if sect 2 after 9; then", "上面没有 9 这一节"),
            ("if sect 2 after; then", "after 后面没写哪一节"),
            ("if sect 2 befor 1; then", "不认识 befor"),
            ("if sect 2 after - with 3; then", "上面没有 3 这一节"),
            ("if sect 2 || true; then", "不认识 ||"),
            ("if sect 2 ; then # 说明", "写法是"),
        ] {
            // 头一条：同一个名字写了两遍
            let text = if why == "第 1 行" { format!("{line}\n{line}\n") } else { format!("{line}\n") };
            let got = parse(&text).unwrap_err();
            assert!(got.contains(if why == "第 1 行" { "第 2 行" } else { why }), "{line}: {got}");
        }
    }

    #[test]
    fn a_name_stands_for_its_parts_too() {
        let sects = parse(SCRIPT).unwrap();
        assert_eq!(named(&sects, "10f3"), [2, 3]);
        assert_eq!(named(&sects, "10f3.lim"), [3]);
        assert_eq!(named(&sects, "10f"), Vec::<usize>::new(), "10f3 不是 10f 的一份");
    }

    #[test]
    fn a_pick_brings_what_it_needs() {
        let sects = parse(SCRIPT).unwrap();
        assert_eq!(names(&sects, &["1"]), ["1"]);
        // 2 接着 1；10hc 查它存下的东西
        assert_eq!(names(&sects, &["2"]), ["1", "2", "10hc"]);
        // 带进来的前几节自己不引出 10hc 以外的；unit 只照 suite 的选择定（不在这里）
        assert_eq!(names(&sects, &["10hc"]), ["10hc"]);
        assert_eq!(names(&sects, &[]), Vec::<String>::new());
    }
}
