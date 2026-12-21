//! 哪个函数哪些样跑到过（`tests/regress.map`）：`--record` 写（record.rs），`--changed` 照它挑（changed.rs）。
//! 一样是 regress.sh 的一节、suite 的一个模块，长的模块是一个用例（`模块::用例`）
//!
//! 文件里：第一行是说明；第二行是记的时候有的各样，空格隔开，编号从 0 起；`= 文件` 下面一行是一组函数——跑到它们的是哪几样
//! （编号，连着的写成 a-b，一样都没有是 -），后面是函数名

use std::collections::{BTreeMap, BTreeSet};

const ABOUT: &str =
    "# 哪些函数哪些节、哪些用例跑到过：bash tests/regress.sh --record 写的，别手改（怎么读见 tests/tool/regress/map.rs）";

#[derive(Debug, Default, PartialEq)]
pub struct Map {
    pub units: Vec<String>,
    /// 文件 → 函数 → 跑到它的各样的编号。记的时候有、一样都没跑到的也在
    files: BTreeMap<String, BTreeMap<String, BTreeSet<usize>>>,
}

impl Map {
    pub fn new(units: Vec<String>) -> Map {
        Map { units, files: BTreeMap::new() }
    }

    /// 有这个函数；by 是跑到它的一样
    pub fn add(&mut self, file: &str, function: &str, by: Option<usize>) {
        self.files.entry(file.to_string()).or_default().entry(function.to_string()).or_default().extend(by);
    }

    /// 跑到过它的各样；没见过这个函数（记了以后才有的）是 None
    pub fn runs(&self, file: &str, function: &str) -> Option<BTreeSet<&str>> {
        let at = self.files.get(file)?.get(function)?;
        Some(at.iter().map(|i| self.units[*i].as_str()).collect())
    }

    pub fn functions(&self) -> usize {
        self.files.values().map(BTreeMap::len).sum()
    }

    pub fn text(&self) -> String {
        let mut text = format!("{ABOUT}\n{}\n", self.units.join(" "));
        for (file, functions) in &self.files {
            text += &format!("= {file}\n");
            let mut groups: BTreeMap<&BTreeSet<usize>, Vec<&str>> = BTreeMap::new();
            for (name, units) in functions {
                groups.entry(units).or_default().push(name);
            }
            for (units, names) in groups {
                text += &format!("{} {}\n", ranges(units), names.join(" "));
            }
        }
        text
    }

    pub fn parse(text: &str) -> Result<Map, String> {
        let mut lines = text.lines().enumerate().skip(1);
        let units = lines.next().map(|(_, l)| l.split_whitespace().map(String::from).collect()).unwrap_or_default();
        let mut map = Map::new(units);
        let mut file = "";
        for (i, line) in lines {
            if let Some(name) = line.strip_prefix("= ") {
                file = name;
                continue;
            }
            let (units, names) = line.split_once(' ').ok_or(format!("regress.map 第 {} 行读不懂", i + 1))?;
            let units = unranges(units, map.units.len()).ok_or(format!("regress.map 第 {} 行的编号读不懂", i + 1))?;
            for name in names.split(' ') {
                map.files.entry(file.to_string()).or_default().insert(name.to_string(), units.clone());
            }
        }
        Ok(map)
    }
}

fn ranges(units: &BTreeSet<usize>) -> String {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for i in units {
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == *i => *last = *i,
            _ => runs.push((*i, *i)),
        }
    }
    let one = |(a, b): &(usize, usize)| if a == b { a.to_string() } else { format!("{a}-{b}") };
    let all: Vec<String> = runs.iter().map(one).collect();
    if all.is_empty() {
        "-".to_string()
    } else {
        all.join(",")
    }
}

fn unranges(text: &str, count: usize) -> Option<BTreeSet<usize>> {
    let mut units = BTreeSet::new();
    for part in text.split(',').filter(|p| *p != "-") {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let (a, b): (usize, usize) = (a.parse().ok()?, b.parse().ok()?);
        if b >= count {
            return None;
        }
        units.extend(a..=b);
    }
    Some(units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_reads_back_the_same() {
        let mut map = Map::new(["1", "2", "2.more", "team::join"].map(String::from).into());
        for (file, function, by) in [
            ("cca", "say", Some(0)),
            ("cca", "say", Some(1)),
            ("cca", "say", Some(2)),
            ("cca", "ask", Some(0)),
            ("cca", "ask", Some(3)),
            ("cca", "info", Some(0)),
            ("cca", "info", Some(1)),
            ("cca", "info", Some(2)),
            ("cca", "never", None),
            ("cli/src/a.rs", "new", Some(3)),
        ] {
            map.add(file, function, by);
        }
        let text = map.text();
        let body: Vec<&str> = text.lines().skip(1).collect();
        assert_eq!(body, ["1 2 2.more team::join", "= cca", "- never", "0-2 info say", "0,3 ask", "= cli/src/a.rs", "3 new"]);
        assert_eq!(Map::parse(&text), Ok(map));
        let map = Map::parse(&text).unwrap();
        assert_eq!(map.runs("cca", "ask"), Some(BTreeSet::from(["1", "team::join"])));
        assert_eq!((map.runs("cca", "never"), map.runs("cca", "new"), map.functions()), (Some(BTreeSet::new()), None, 5));
        for bad in ["0-4 x", "a x", "0"] {
            assert!(Map::parse(&format!("#\n1 2\n= cca\n{bad}\n")).is_err(), "{bad}");
        }
    }
}
