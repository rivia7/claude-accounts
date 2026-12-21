//! `--changed`：和一个提交比，照改动挑要跑的。
//!
//! - 改了的函数（cca 的、cli/src 的）照 regress.map（map.rs）：哪些节、哪些用例跑到过它就跑哪些；常量、类型照用到它的函数算。注释不算改动。
//!   map 比它旧（记了以后才加的）照调用它的函数算，往上找不到 map 见过的（只写在子命令表里、照名字调的）不知道谁跑到它：全量
//! - tests/ 里改了哪一节就跑那一节和接着它的；改了哪个用例、支持库的哪个函数，就跑用到它的用例（uses.rs）
//! - 别的文件看谁的源码里写着它的名字
//! - cca 最外层的代码、沙箱（setup.sh）、依赖这些谁都靠它的：全量
//!
//! 每次都带上查各处约定的那一节（[`LINTS`]）和还没记进 regress.map 的。
//!
//! 挑出来的过了不等于全量会过：一样东西存坏了、后面哪一节读它才看得出来的，照函数挑不到。所以发布总是全量

use super::map::Map;
use super::record::TOOL;
use super::source::{self, Changed, Kind, Piece};
use super::uses::{module_of, named, rust_files, users, Hit, Names, Tests, ANY};
use super::All;
use kit::fsx;
use kit::proc::Cmd;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

/// 各处的约定（lint）都在这一节里查：几秒钟，每次都跑
const LINTS: &str = "11";
/// 不写名字就调得到的（离开作用域、格式化、运算、转换）：看不出谁在用，改了就算整个文件都改了
const IMPLICIT: [&str; 12] =
    ["drop", "fmt", "deref", "deref_mut", "from", "from_str", "next", "default", "eq", "cmp", "partial_cmp", "index"];
/// 常量里是一张表的（子命令 → 函数）：改一行只碰那一行里写着的
const TABLES: [&str; 2] = [": &[Cmd] =", ": &[&[Cmd]] ="];
/// 还没记进 regress.map 的多过这么多样：说一声该重新记了
const STALE: usize = 10;

/// 改了的一个文件：改以前、现在的内容（没有是 None）
pub struct Change {
    pub path: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

impl Change {
    fn pieces(&self, parse: fn(&str) -> Vec<Piece>) -> [Vec<Piece>; 2] {
        [&self.old, &self.new].map(|t| parse(t.as_deref().unwrap_or_default()))
    }
}

/// 挑出来的
#[derive(Debug, Default)]
pub struct Chosen {
    /// 各节、suite 的模块、`模块::用例`
    pub units: Names,
    /// 单元测试、排版
    pub cargo: bool,
    /// 界面 App 自己的测试（macos/test.sh）
    pub app: bool,
    /// 得全量：为什么
    pub full: Option<String>,
    /// 给人看的，一个文件一行：改了什么，跑什么
    pub why: Vec<String>,
    /// 这里跑不了、要另外跑的
    pub also: BTreeSet<&'static str>,
}

/// 一个文件挑出来的
#[derive(Debug, Default)]
struct Found {
    units: Names,
    /// 改了的叫什么
    names: Names,
    /// 改了、可是哪一样都没跑到的函数
    untested: Names,
    /// 改了、regress.map 却比它旧，往上也找不到它见过的：不知道哪一样跑到它
    lost: Names,
    full: Option<String>,
    cargo: bool,
    app: bool,
    also: BTreeSet<&'static str>,
}

/// 改了哪些文件：不写 base 是和 main 分开的地方（在 main 上是 origin/main），没提交的、没跟踪的都算；`A..B` 是两个提交比
pub fn changes(repo: &Path, base: Option<&str>) -> Result<(String, Vec<Change>), String> {
    let git = |args: &[&str]| {
        let out = Cmd::new("git").arg("-C").arg(repo).args(args).env_inherit().output().map_err(|e| format!("git：{e}"))?;
        if out.status.success() {
            Ok(out.out())
        } else {
            Err(format!("git {}：{}", args.join(" "), out.err().trim()))
        }
    };
    let commit = |name: &str| git(&["rev-parse", "--verify", &format!("{name}^{{commit}}")]);
    let (from, to) = match base.map(|b| (b, b.split_once(".."))) {
        Some((_, Some((from, to)))) => (commit(from)?, Some(to)),
        Some((from, None)) => (commit(from)?, None),
        None => {
            let on_main = git(&["symbolic-ref", "--short", "-q", "HEAD"]).is_ok_and(|b| b.trim() == "main");
            (git(&["merge-base", "HEAD", if on_main { "origin/main" } else { "main" }])?, None)
        }
    };
    let from = from.trim().to_string();
    let names = |text: String| text.split('\0').filter(|n| !n.is_empty()).map(String::from).collect::<Vec<String>>();
    let mut paths = names(git(&[&["diff", "--name-only", "--no-renames", "-z", &from][..], to.as_slice()].concat())?);
    if to.is_none() {
        paths.extend(names(git(&["ls-files", "--others", "--exclude-standard", "-z"])?));
    }
    let at = |commit: &str, path: &str| git(&["show", &format!("{commit}:{path}")]).ok();
    let one = |path: String| {
        let new = match to {
            Some(to) => at(to, &path),
            None => std::fs::read(repo.join(&path)).ok().map(|d| String::from_utf8_lossy(&d).into_owned()),
        };
        Change { old: at(&from, &path), new, path }
    };
    Ok((from.chars().take(8).collect(), paths.into_iter().map(one).collect()))
}

/// 照改动挑
pub fn choose(repo: &Path, map: &Map, all: &All, changes: &[Change]) -> Chosen {
    let mut chosen = Chosen { units: Names::from([LINTS.to_string()]), ..Chosen::default() };
    if map.units.is_empty() {
        chosen.full = Some("还没有 tests/regress.map（bash tests/regress.sh --record 记一次）".to_string());
        chosen.cargo = true;
        return chosen;
    }
    let picker = Picker::new(repo, map, all);
    let mut idle = Names::new();
    for change in changes {
        let mut found = picker.file(change);
        if found.full.is_none() && !found.lost.is_empty() {
            let lost = some(&found.lost, 4);
            found.full =
                Some(format!("regress.map 比它旧：没有 {lost}，也找不到谁用它（bash tests/regress.sh --record 重新记一次）"));
        }
        let mut runs = Vec::new();
        match &found.full {
            Some(why) => runs.push(format!("全量（{why}）")),
            None if !found.units.is_empty() => runs.push(some(&found.units, 8)),
            None => {}
        }
        if found.app {
            runs.push("界面 App 的契约测试".to_string());
        }
        if !found.untested.is_empty() {
            runs.push(format!("哪一样都没跑到的：{}", some(&found.untested, 6)));
        }
        if runs.is_empty() {
            idle.insert(change.path.clone());
        } else {
            let what = if found.names.is_empty() { String::new() } else { format!("：{}", some(&found.names, 6)) };
            chosen.why.push(format!("{}{what} → {}", change.path, runs.join("；")));
        }
        chosen.units.extend(found.units);
        chosen.cargo |= found.cargo;
        chosen.app |= found.app;
        chosen.also.extend(found.also);
        chosen.full = chosen.full.take().or(found.full.map(|why| format!("{}：{why}", change.path)));
    }
    if !idle.is_empty() {
        chosen.why.push(format!("没有哪一样用到的：{}", some(&idle, 6)));
    }
    // 记了以后才有的：不知道它们跑到哪些函数，都带上
    let new = unknown(map, all);
    if !new.is_empty() {
        let stale = if new.len() > STALE { "（多了：bash tests/regress.sh --record 重新记一次）" } else { "" };
        chosen.why.push(format!("还没记进 regress.map 的 → {}{stale}", some(&new, 8)));
        chosen.units.extend(new);
    }
    chosen
}

/// regress.map 里没有的：新加的节、模块，一个用例一个用例记的模块里新加的用例
fn unknown(map: &Map, all: &All) -> Names {
    let known: BTreeSet<&str> = map.units.iter().map(String::as_str).collect();
    let mut new: Names = all.sects.iter().filter(|s| !known.contains(s.name.as_str())).map(|s| s.name.clone()).collect();
    for (module, cases) in all.cases.iter().filter(|(m, _)| !known.contains(m.as_str())) {
        let some: Names = cases.iter().map(|c| format!("{module}::{c}")).filter(|n| !known.contains(n.as_str())).collect();
        new.extend(if some.len() == cases.len() { Names::from([module.clone()]) } else { some });
    }
    new
}

/// 头几个，多了说一共几个
fn some(names: &Names, most: usize) -> String {
    let most = if names.len() <= most + 1 { most + 1 } else { most };
    let first: Vec<&str> = names.iter().take(most).map(String::as_str).collect();
    let rest = if first.len() < names.len() { format!(" 等 {} 个", names.len()) } else { String::new() };
    first.join("、") + &rest
}

/// text 里写着 name 没有：前后不是路径里的字，也不是 others 里哪一个（别的目录下同名的）的后半截
fn writes(text: &str, name: &str, others: &[String]) -> bool {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || "_-.".contains(c));
    let alone = |i: usize| !part(text[..i].chars().next_back()) && !part(text[i + name.len()..].chars().next());
    let other = |i: usize| others.iter().any(|o| text[..i + name.len()].ends_with(o.as_str()));
    !name.is_empty() && text.match_indices(name).any(|(i, _)| alone(i) && !other(i))
}

/// `impl … for X {`、`impl X {` 说的是哪个类型；不是 impl 的开头就是 None
fn subject(line: &str) -> Option<String> {
    let rest = line.trim_start_matches("unsafe ").strip_prefix("impl")?;
    let mut depth = 0;
    // `<…>` 里的不看：剩下「 Trait for a::X {」
    let mut outside = |c: &char| {
        depth += i32::from(*c == '<');
        let keep = depth == 0;
        depth -= i32::from(*c == '>');
        keep
    };
    let flat: String = rest.chars().filter(|c| outside(c)).collect();
    let of = flat.rsplit(" for ").next()?.trim_start_matches([' ', '&']);
    let path: String = of.chars().take_while(|c| c.is_alphanumeric() || "_:".contains(*c)).collect();
    path.rsplit("::").next().filter(|n| !n.is_empty()).map(String::from)
}

/// regress.sh 的一节
struct Section {
    text: String,
    words: HashSet<String>,
}

struct Picker<'a> {
    map: &'a Map,
    all: &'a All,
    /// 现在的 cca、cli/src 的各个文件
    bash: Vec<Piece>,
    helper: BTreeMap<String, Vec<Piece>>,
    /// cli/src 的全文，单元测试也在
    raw: String,
    tests: Tests,
    /// regress.sh：各节，和几节都用的那些函数、变量
    sects: BTreeMap<String, Section>,
    shared: Vec<Piece>,
    setup: String,
    app_test: String,
    /// 仓库里的各个文件
    files: Vec<String>,
}

impl<'a> Picker<'a> {
    fn new(repo: &Path, map: &'a Map, all: &'a All) -> Picker<'a> {
        let text = |path: &str| fsx::try_read_text(repo.join(path)).unwrap_or_default();
        let files = Cmd::new("git").arg("-C").arg(repo).args(["ls-files", "-z"]).env_inherit().output().map(|o| o.out());
        let helper = rust_files(&repo.join("cli/src"));
        let sects = sections(&text("tests/regress.sh"));
        Picker {
            map,
            all,
            bash: source::bash(&text("cca")),
            raw: helper.iter().map(|(_, t)| t.as_str()).collect(),
            helper: helper.iter().map(|(n, t)| (format!("cli/src/{n}"), source::rust(t))).collect(),
            tests: Tests::read(&repo.join("tests"), &all.cases.keys().collect::<Vec<&String>>()),
            shared: source::bash(sects.get("").map_or("", String::as_str)),
            sects: sects.into_iter().map(|(n, text)| (n, Section { words: source::words(&text), text })).collect(),
            setup: text("tests/setup.sh"),
            app_test: text("macos/test.sh"),
            files: files.unwrap_or_default().split('\0').map(String::from).collect(),
        }
    }

    fn file(&self, change: &Change) -> Found {
        let path = change.path.as_str();
        let (rust, docs) = (path.ends_with(".rs"), path.ends_with(".md"));
        let full = |why: &str| Found { full: Some(why.to_string()), cargo: true, ..Found::default() };
        let cargo = |found: Found| Found { cargo: true, ..found };
        // 给 Claude 看的规矩只有各处的约定那一节查（别处写着的 CLAUDE.md 是沙箱里的）
        if path == "CLAUDE.md" || path.starts_with(".claude/") {
            return Found::default();
        }
        if docs {
            return self.named_by(path);
        }
        // 单元测试里也有照着 cca 查的
        if path == "cca" {
            return cargo(self.cca(change));
        }
        if let Some(name) = path.strip_prefix("cli/") {
            return match name.split_once('/') {
                Some(("src", _)) if rust => cargo(self.helper(change)),
                Some(("src" | "tests", _)) => cargo(self.named_by(path)),
                _ => full("怎么编辅助程序"),
            };
        }
        if let Some(name) = path.strip_prefix("tests/") {
            return match (name, name.split_once('/')) {
                ("regress.sh", _) => self.script(change),
                ("setup.sh", _) => full("各节的沙箱都是它建的"),
                ("Cargo.toml", _) => full("怎么编测试程序"),
                // 新加的模块在「还没记进 regress.map 的」里
                ("regress.map" | "regress.times" | "suite.rs", _) => cargo(Found::default()),
                (_, Some(("tool", name))) if name.starts_with("regress/") => full("跑回归的就是它"),
                (_, Some(("tool", name))) if rust => cargo(self.tool(name, change)),
                (_, Some(("kit", name))) if rust => cargo(self.kit(module_of(name), change)),
                (_, None) if rust => cargo(self.suite(name.trim_end_matches(".rs"), change)),
                ("box.sh", _) | (_, Some(("box", _))) => full("测试机上跑 suite 的就是它"),
                ("linux.sh", _) => {
                    Found { also: BTreeSet::from(["bash tests/linux.sh（Linux 上的测试）"]), ..self.named_by(path) }
                }
                _ => cargo(self.named_by(path)),
            };
        }
        let mut found = self.named_by(path);
        match path.split_once('/') {
            Some(("macos", name)) if name.starts_with("Sources/CcaKit/") || name.starts_with("Tests/") || name == "test.sh" => {
                found.app = true
            }
            Some(("macos", _)) => drop(found.also.insert("bash macos/build.sh（编界面 App）")),
            Some(("ios", _)) => {
                found.app = writes(&self.app_test, path, &[]);
                found.units.extend(self.known("ios_kit"));
                found.also.insert("bash ios/test.sh（编 iPhone App、截图）");
            }
            Some(("android", _)) => {
                found.units.extend(self.known("android_kit"));
                found.also.insert("bash android/box.sh test（Android App，在测试机上）");
            }
            _ => {}
        }
        // 拿各节存下的真实输出去解码的，用的是这两处
        if path.starts_with("macos/Sources/CcaKit/Protocol/") || path == "macos/Tests/ContractTests/Generic.swift" {
            found.units.extend(self.contract());
        }
        found
    }

    /// 有这一样（改了名、去掉了的就没有）
    fn known(&self, unit: &str) -> Option<String> {
        self.all.has(unit).then(|| unit.to_string())
    }

    /// 跑到过这几个函数的各样，和记的时候哪一样都没跑到的函数。regress.map 没见过的（记了以后才加的）照用到它的函数算；
    /// 往上找到头也没有 map 见过的（只写在子命令表里的、照名字调的）放进 lost：不知道哪一样跑到它
    fn runs(&self, file: &str, names: &Names) -> Reach {
        let mut reach = Reach::default();
        for root in names {
            let (mut seen, mut known) = (BTreeSet::new(), false);
            let mut left = vec![(file.to_string(), root.clone())];
            while let Some((file, name)) = left.pop() {
                if !seen.insert((file.clone(), name.clone())) {
                    continue;
                }
                match self.map.runs(&file, &name) {
                    Some(by) if by.is_empty() => drop(reach.untested.insert(name)),
                    Some(by) => reach.units.extend(by.into_iter().filter_map(|u| self.known(u))),
                    None => {
                        left.extend(self.callers(&file, &name));
                        continue;
                    }
                }
                known = true;
            }
            if !known {
                reach.lost.insert(root.clone());
            }
        }
        reach
    }

    /// 用到它的函数：（文件，函数）。Rust 的是同一个文件里的，和也提到它所在模块的别的文件里的
    fn callers(&self, file: &str, name: &str) -> Vec<(String, String)> {
        let name = Names::from([name.to_string()]);
        let of = |at: &str, pieces: &[Piece]| -> Vec<(String, String)> {
            let found = &users(pieces, &name, &[Kind::Item]) & &named(pieces, &[Kind::Function]);
            found.into_iter().map(|f| (at.to_string(), f)).collect()
        };
        if file == "cca" {
            return of("cca", &self.bash);
        }
        let module = file.trim_end_matches(".rs").trim_end_matches("/mod").rsplit('/').next().unwrap_or_default();
        let near = |pieces: &[Piece]| pieces.iter().any(|p| p.words.contains(module));
        self.helper.iter().filter(|(at, pieces)| *at == file || near(pieces)).flat_map(|(at, pieces)| of(at, pieces)).collect()
    }

    /// cca：函数照 map；最外层的变量照用到它的函数；别的最外层的代码全量。新加的函数不用管：用起来要改调用它的地方，那里算
    fn cca(&self, change: &Change) -> Found {
        let [old, new] = change.pieces(source::bash);
        let Changed { functions, items, rest } = source::changed(&old, &new);
        let (was, now) = (named(&old, &[Kind::Function]), named(&new, &[Kind::Function]));
        let (mut touched, mut narrowed, mut quiet, mut lost) = (Names::new(), Names::new(), Names::new(), Names::new());
        for name in functions.intersection(&was) {
            // 只改了 case 里写在一行的几条（分发命令的函数人人都跑）：跑到它、也跑到那几行里写着的函数的才算。那几行里没有函数、
            // 记的时候哪一样都没同时跑到两样的，照跑到它的算
            match arms(&old, &new, name) {
                Some(words) => {
                    let callees: Names = was.union(&now).filter(|f| words.contains(*f) && *f != name).cloned().collect();
                    let mine = self.runs("cca", &Names::from([name.clone()]));
                    let both = &mine.units & &self.runs("cca", &callees).units;
                    narrowed.extend(if both.is_empty() { mine.units } else { both });
                    quiet.extend(mine.untested);
                    lost.extend(mine.lost);
                }
                None => drop(touched.insert(name.clone())),
            }
        }
        let used = users(&new, &items, &[Kind::Item]);
        let variables = &(&used & &named(&new, &[Kind::Item])) | &items;
        touched.extend(used);
        let reach = self.runs("cca", &(&touched & &was));
        let (units, untested, lost) = (&reach.units | &narrowed, &reach.untested | &quiet, &reach.lost | &lost);
        let mut found = Found { units, untested, lost, names: &functions | &items, ..Found::default() };
        // 测试从 cca 里切出来单独跑的（kit::cca_src）、照着变量名改它的
        found.units.extend(self.cases(&self.tests.spread("cca_src", &(&functions | &variables))));
        found.units.extend(self.sections(|s| items.iter().any(|n| s.words.contains(n))));
        let outer = new.iter().find(|p| p.kind == Kind::Rest && variables.iter().any(|n| p.words.contains(n)));
        if let Some(line) = rest.first().map(String::as_str).or(outer.map(|p| p.code.trim())) {
            found.full = Some(format!("最外层的代码：{}", line.chars().take(40).collect::<String>()));
        }
        found
    }

    /// 辅助程序的一个文件。新加的函数、常量一样不用管
    fn helper(&self, change: &Change) -> Found {
        let file = change.path.as_str();
        let stem = file.trim_end_matches(".rs").rsplit('/').next().unwrap_or_default();
        if Regex::new(&format!(r"#\[cfg\(test\)\]\s*mod {stem};")).is_ok_and(|only| only.is_match(&self.raw)) {
            return Found::default(); // 单元测试自己的文件
        }
        let [old, new] = change.pieces(source::rust);
        let Changed { functions, items, rest } = source::changed(&old, &new);
        let was = named(&old, &[Kind::Function]);
        let mut touched = &functions & &was;
        let mut used = &items & &named(&old, &[Kind::Item]);
        for line in &rest {
            match subject(line) {
                Some(of) => drop(used.insert(of)),
                // 看不出说的是谁：这个文件的都算
                None => touched.extend(was.iter().cloned()),
            }
        }
        let mut found = Found { names: &functions | &items, ..Found::default() };
        let mut quiet = Names::new();
        for item in &used {
            let of =
                |pieces: &[Piece]| pieces.iter().filter(|p| p.name == *item).map(|p| p.code.clone() + "\n").collect::<String>();
            let (before, after) = (of(&old), of(&new));
            if TABLES.iter().any(|t| before.contains(t)) {
                // 一张表的表（cmd/mod.rs 的 MODULES：各模块的 CMDS）：改的是一整个模块的子命令
                if before.contains(TABLES[1]) {
                    found.full = Some(format!("子命令的总表（{file} 的 {item}）"));
                    continue;
                }
                // 表里写着的函数常在别的文件里（hub.rs 的 `deploy::cmd_hub_installer`）：哪个文件里有这个名字的函数都算
                let words = words_changed(&before, &after);
                touched.extend(was.iter().filter(|f| words.contains(*f)).cloned());
                for (at, pieces) in &self.helper {
                    let here: Names = named(pieces, &[Kind::Function]).into_iter().filter(|f| words.contains(f)).collect();
                    let reach = self.runs(at, &here);
                    found.units.extend(reach.units);
                    quiet.extend(reach.untested);
                    found.lost.extend(reach.lost);
                }
                continue;
            }
            for (at, name) in self.callers(file, item) {
                let reach = self.runs(&at, &Names::from([name]));
                found.units.extend(reach.units);
                found.lost.extend(reach.lost);
            }
        }
        let reach = self.runs(file, &touched);
        found.units.extend(reach.units);
        found.lost.extend(reach.lost);
        Found { untested: &reach.untested | &quiet, ..found }
    }

    /// 这样的各节
    fn sections(&self, which: impl Fn(&Section) -> bool) -> Names {
        self.sects.iter().filter(|(_, s)| which(s)).filter_map(|(n, _)| self.known(n)).collect()
    }

    /// 用到开头那一段里这几个函数、变量的各节（转一手的也算）
    fn sections_using(&self, names: &Names) -> Names {
        let names = &users(&self.shared, names, ANY) | names;
        self.sections(|s| names.iter().any(|n| s.words.contains(n)))
    }

    /// regress.sh：改了的各节、接着它们的（从改了的那一节的沙箱开始）；几节都用的函数、变量照用到它的节
    fn script(&self, change: &Change) -> Found {
        let [was, now] = [&change.old, &change.new].map(|t| sections(t.as_deref().unwrap_or_default()));
        let edited: Names = now.iter().filter(|(n, t)| !n.is_empty() && was.get(*n) != Some(*t)).map(|(n, _)| n.clone()).collect();
        let shared = |all: &BTreeMap<String, String>| source::bash(all.get("").map_or("", String::as_str));
        let Changed { functions, items, rest } = source::changed(&shared(&was), &shared(&now));
        let own = &functions | &items;
        let touched = &edited | &self.sections_using(&own);
        let sects = &self.all.sects;
        let after = |at: usize| std::iter::successors(Some(at), |at| sects[*at].after).any(|at| touched.contains(&sects[at].name));
        let units = (0..sects.len()).filter(|at| after(*at)).map(|at| sects[at].name.clone()).collect();
        Found { units, names: &edited | &own, full: (!rest.is_empty()).then(|| "开头那一段".to_string()), ..Found::default() }
    }

    /// 碰到了的名字里有哪些用例（一个模块的都碰到了就是整个模块）
    fn cases(&self, hit: &Hit) -> Names {
        let mut units = Names::new();
        for (module, names) in hit {
            let cases = self.all.cases.get(module).map_or(&[][..], Vec::as_slice);
            let some: Names = cases.iter().filter(|c| names.contains(*c)).map(|c| format!("{module}::{c}")).collect();
            units.extend(if !some.is_empty() && some.len() == cases.len() { Names::from([module.clone()]) } else { some });
        }
        units
    }

    /// tests/ 的一个文件里改了的名字。看不出谁在用的：里面的都算
    fn edited(&self, change: &Change) -> Names {
        let [old, new] = change.pieces(source::rust);
        let Changed { functions, items, rest } = source::changed(&old, &new);
        let mut names = &functions | &items;
        // 这张表只是列着有哪些用例
        names.remove("MODULE");
        names.extend(rest.iter().filter_map(|line| subject(line)));
        let unclear = rest.iter().any(|line| subject(line).is_none()) || names.iter().any(|n| IMPLICIT.contains(&n.as_str()));
        if unclear {
            &named(&new, ANY) | &names
        } else {
            names
        }
    }

    /// suite 的一个模块：改了的用例，和用到改了的东西的那几个（别的模块里的也算）；说不清的整个模块
    fn suite(&self, module: &str, change: &Change) -> Found {
        let names = self.edited(change);
        let mut units = self.cases(&self.tests.spread(module, &names));
        if units.is_empty() && !names.is_empty() {
            units.extend(self.known(module));
        }
        Found { units, names, ..Found::default() }
    }

    /// 支持库：用到改了的东西的用例；cca-test 的哪个文件也用到，用它的子命令的也算
    fn kit(&self, module: &str, change: &Change) -> Found {
        let names = self.edited(change);
        if module == "lib" && !names.is_empty() {
            return Found { names, full: Some("支持库的入口".to_string()), ..Found::default() };
        }
        let hit = self.tests.spread(module, &names);
        let mut found = Found { units: self.cases(&hit), names, ..Found::default() };
        for (file, used) in self.tests.tool_files(&hit) {
            let by = self.commands(file, &used);
            found.units.extend(by.units);
            found.full = found.full.or(by.full);
        }
        found
    }

    /// cca-test 的一个文件
    fn tool(&self, file: &str, change: &Change) -> Found {
        let names = self.edited(change);
        if names.is_empty() {
            return Found::default();
        }
        let used = self.tests.tool.get(file).map(|m| users(&m.pieces, &names, ANY)).unwrap_or_default();
        Found { names: names.clone(), ..self.commands(file, &(&used | &names)) }
    }

    /// cca-test 的一个文件里碰到了 names：是它的哪几个子命令，谁在用。子命令在它自己的 `CMDS` 表里，没有的在同一个目录的 mod.rs 里
    /// （`("fp-claude", fp::claude)`）；都没有的是各处都用的
    fn commands(&self, file: &str, names: &Names) -> Found {
        let row = Regex::new(r#"\("([a-z][a-z0-9-]*)",([^\n]*)"#).expect("写死的正则");
        let table = |file: &str| -> Vec<(String, HashSet<String>)> {
            let pieces = self.tests.tool.get(file).map_or(&[][..], |m| &m.pieces);
            let code = pieces.iter().filter(|p| p.name == "CMDS").map(|p| p.code.as_str()).collect::<String>();
            row.captures_iter(&code).map(|c| (c[1].to_string(), source::words(&c[2]))).collect()
        };
        let mut rows = table(file);
        if let (true, Some((dir, name))) = (rows.is_empty(), file.rsplit_once('/')) {
            rows = table(&format!("{dir}/mod.rs"));
            rows.retain(|(_, to)| to.contains(name.trim_end_matches(".rs")));
        }
        if rows.is_empty() {
            return Found { full: Some(format!("cca-test 各处都用 {file}")), ..Found::default() };
        }
        let hit = |to: &HashSet<String>| names.iter().any(|n| to.contains(n));
        if rows.iter().any(|(_, to)| hit(to)) {
            rows.retain(|(_, to)| hit(to));
        }
        let mut found = Found::default();
        for (name, _) in &rows {
            match self.map.runs(TOOL, name) {
                Some(by) => found.units.extend(by.into_iter().filter_map(|u| self.known(u))),
                None if ["cca-test\" ", "cca-test "].iter().any(|t| writes(&self.setup, &format!("{t}{name}"), &[])) => {
                    found.full = Some(format!("沙箱里的假命令用着 cca-test {name}"))
                }
                None => {}
            }
            // 节里直接用的，和经开头那一段的函数用的
            let direct = format!("\"$TESTBIN\" {name} ");
            let by: Vec<&Piece> = self.shared.iter().filter(|p| p.code.contains(&direct)).collect();
            if by.iter().any(|p| p.kind == Kind::Rest) {
                found.full = Some(format!("开头那一段用着 cca-test {name}"));
            }
            found.units.extend(self.sections_using(&by.iter().map(|p| p.name.clone()).collect()));
            found.units.extend(self.sections(|s| s.text.contains(&direct)));
            let quoted = format!("\"{name}\"");
            let by = self.tests.modules.iter().filter(|(_, m)| m.code.contains(&quoted));
            found.units.extend(by.filter_map(|(module, _)| self.known(module)));
        }
        found
    }

    /// App 的契约测试那一节，和它等着的那几节（给它存下真实输出的）
    fn contract(&self) -> Names {
        let sects = &self.all.sects;
        let with = sects.iter().filter(|s| s.swift && s.with.len() > 1);
        with.flat_map(|s| s.with.iter().map(|i| sects[*i].name.clone()).chain([s.name.clone()])).collect()
    }

    /// 别的文件：谁的源码里写着它的名字。有重名的：连它的目录一起写着才算；仓库最外面的那个：不算写着别的目录的
    fn named_by(&self, path: &str) -> Found {
        let tail = |f: &str| f.rsplitn(3, '/').take(2).collect::<Vec<&str>>().into_iter().rev().collect::<Vec<&str>>().join("/");
        let name = path.rsplit('/').next().unwrap_or(path);
        let same = self.files.iter().filter(|f| *f != path && f.rsplit('/').next() == Some(name));
        let mut others: Vec<String> = same.map(|f| tail(f)).collect();
        let mut name = name.to_string();
        if !others.is_empty() && path.contains('/') {
            others.clear();
            name = tail(path);
        }
        let writes = |text: &str| writes(text, &name, &others);
        let (mut units, mut lost) = (self.sections(|s| writes(&s.text)), Names::new());
        for (module, at) in &self.tests.modules {
            let names: Names = at.pieces.iter().filter(|p| writes(&p.code)).map(|p| p.name.clone()).collect();
            if !names.is_empty() {
                units.extend(self.cases(&self.tests.spread(module, &names)));
            }
        }
        // 编进辅助程序的（include_str!、include_bytes!：路径照写它的那个文件所在的目录算）
        for (file, pieces) in &self.helper {
            for p in pieces.iter().filter(|p| p.code.contains("include_") && included(file, &p.code).iter().any(|f| f == path)) {
                let used =
                    if p.kind == Kind::Function { vec![(file.clone(), p.name.clone())] } else { self.callers(file, &p.name) };
                for (at, name) in used {
                    let reach = self.runs(&at, &Names::from([name]));
                    units.extend(reach.units);
                    lost.extend(reach.lost);
                }
            }
        }
        Found { units, lost, cargo: writes(&self.raw), ..Found::default() }
    }
}

/// runs 找到的
#[derive(Default)]
struct Reach {
    /// 跑到过它们的各样
    units: Names,
    /// 记的时候哪一样都没跑到的
    untested: Names,
    /// regress.map 比它们旧，往上也找不到它见过的
    lost: Names,
}

/// 一段 Rust 代码编进去的文件（`include_str!("…")`、`include_bytes!("…")`）：照写它的文件 file 所在的目录解开成仓库里的路径
fn included(file: &str, code: &str) -> Vec<String> {
    let re = Regex::new(r#"include_(?:str|bytes)!\(\s*"([^"]+)"\s*\)"#).expect("写死的正则");
    let dir = file.rsplit_once('/').map_or("", |(dir, _)| dir);
    let resolve = |rel: &str| {
        let mut at: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
        for part in rel.split('/') {
            match part {
                "" | "." => {}
                ".." => drop(at.pop()),
                part => at.push(part),
            }
        }
        at.join("/")
    };
    re.captures_iter(code).map(|c| resolve(&c[1])).collect()
}

/// regress.sh 切成各节（去掉注释）；空名字的是开头那一段
fn sections(script: &str) -> BTreeMap<String, String> {
    let mut all: BTreeMap<String, String> = BTreeMap::new();
    let mut at = String::new();
    for line in script.lines() {
        if let Some(rest) = line.strip_prefix("if sect ") {
            at = rest.split([' ', ';']).next().unwrap_or_default().to_string();
        }
        let text = all.entry(at.clone()).or_default();
        let code = source::shell_code(line);
        if !code.is_empty() {
            *text += code;
            text.push('\n');
        }
    }
    all
}

/// 两段代码里只有一边有的行
fn lines_changed(old: &str, new: &str) -> Names {
    let [a, b]: [Names; 2] = [old, new].map(|t| t.lines().map(|l| l.trim().to_string()).collect());
    &a ^ &b
}

/// 同上，这几行里的各个词
fn words_changed(old: &str, new: &str) -> HashSet<String> {
    lines_changed(old, new).iter().flat_map(|l| source::words(l)).collect()
}

/// 函数 name 只改了 case 里写在一行的几条（`名字) …;;`）：这几行里的各个词；不是就是 None
fn arms(old: &[Piece], new: &[Piece], name: &str) -> Option<HashSet<String>> {
    let of = |pieces: &[Piece]| pieces.iter().find(|p| p.kind == Kind::Function && p.name == name).map(|p| p.code.clone());
    let (old, new) = (of(old)?, of(new)?);
    let arm = Regex::new(r"^[\w*?|. -]+\)\s.*;;$").expect("写死的正则");
    let lines = lines_changed(&old, &new);
    (!lines.is_empty() && lines.iter().all(|l| arm.is_match(l))).then(|| words_changed(&old, &new))
}

#[cfg(test)]
mod tests {
    use super::super::plan;
    use super::super::times::Times;
    use super::*;
    use kit::fsx::TempDir;

    fn names(list: &[&str]) -> Names {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn small_helpers() {
        // 写着名字：前后不是路径里的字，也不是别的目录下同名的那个的后半截
        assert!(writes("见 README.md。", "README.md", &[]));
        assert!(!writes("见 server/README.md。", "README.md", &["server/README.md".to_string()]));
        assert!(!writes("NOTREADME.md", "README.md", &[]));
        assert!(!writes("什么都行", "", &[]));
        assert_eq!(subject("impl fmt::Display for Row {"), Some("Row".to_string()));
        assert_eq!(subject("impl<T: Into<String>> From<T> for a::Name<T> {"), Some("Name".to_string()));
        assert_eq!(subject("impl Picker<'_> {"), Some("Picker".to_string()));
        assert_eq!(subject("fn main() {"), None);
        assert_eq!(some(&names(&["a", "b", "c"]), 2), "a、b、c", "只多一个：都写出来");
        assert_eq!(some(&names(&["a", "b", "c", "d"]), 2), "a、b 等 4 个");
        let code =
            r#"("app.js", include_bytes!("../../../server/web/app.js")), include_str!( "./x.json" ), include_str!("../README.md")"#;
        assert_eq!(included("cli/src/server/web.rs", code), ["server/web/app.js", "cli/src/server/x.json", "cli/src/README.md"]);
        // 一段脚本切成各节：开头那一段的名字是空的，注释去掉
        let parts =
            sections("pre() { :; }\nif sect 1 after -; then\n# 说明\nrun cca foo   # 尾巴\nfi\nif sect 2; then\nrun cca bar\nfi\n");
        assert_eq!(parts.keys().map(String::as_str).collect::<Vec<&str>>(), ["", "1", "2"]);
        assert!(
            parts["1"].contains("run cca foo") && !parts["1"].contains("说明") && !parts["1"].contains("尾巴"),
            "{:?}",
            parts["1"]
        );
        // 分发命令的函数只改了 case 里的几行：只算那几行里写着的
        let main = |arm: &str, extra: &str| {
            source::bash(&format!("main() {{\n{extra}\tcase \"$1\" in\n\ta) foo ;;\n\tb) {arm} ;;\n\tesac\n}}\n"))
        };
        let words = arms(&main("bar", ""), &main("baz", ""), "main").expect("只改了一条");
        assert!(words.contains("bar") && words.contains("baz") && !words.contains("foo"), "{words:?}");
        assert_eq!(arms(&main("bar", ""), &main("bar", "\tlocal x\n"), "main"), None, "改了 case 外面的");
    }

    /// 一份小仓库：cca 里 foo、bar、never，regress.sh 里 1、2 两节和查约定的 11；regress.map 记着谁跑到了谁
    const CCA: &str = "#!/bin/bash\nX=1\nfoo() { echo \"$X\"; }\nbar() { foo; }\nnever() { :; }\npick() {\n\tcase \"$1\" in\n\ta) foo ;;\n\tb) bar ;;\n\t*) echo no ;;\n\tesac\n}\ncase \"$1\" in run) bar ;; esac\n";
    const SCRIPT: &str =
        "if sect 1 after -; then\nrun cca foo\nfi\nif sect 2; then\nrun cca bar; cat docs/notes.md\nfi\nif sect 11 after -; then\nok lint\nfi\n";

    #[test]
    fn changes_pick_what_reaches_them() {
        let dir = TempDir::new("cca-changed-unit-");
        fsx::write(dir.join("cca"), CCA);
        fsx::write(dir.join("tests/regress.sh"), SCRIPT);
        fsx::write(dir.join("docs/notes.md"), "说明\n");
        let all =
            All { sects: plan::parse(SCRIPT).unwrap(), cases: BTreeMap::new(), needs: BTreeMap::new(), times: Times::default() };
        let map = Map::parse("#\n1 2 11\n= cca\n0-1 foo pick\n1 bar\n- never\n= cli/src/cmd/hub/deploy.rs\n1 cmd_hub_installer\n")
            .unwrap();
        let change = |path: &str, old: &str, new: &str| Change {
            path: path.to_string(),
            old: Some(old.to_string()),
            new: Some(new.to_string()),
        };
        let pick = |changes: &[Change]| choose(&dir, &map, &all, changes);
        let cca = |from: &str, to: &str| pick(&[change("cca", CCA, &CCA.replace(from, to))]);
        // foo 两节都跑到：1、2，和每次都带上的 11；单元测试也跑（里面也有照着 cca 查的）
        let c = cca("echo \"$X\"", "echo \"x=$X\"");
        assert_eq!((c.units, c.full, c.cargo), (names(&["1", "11", "2"]), None, true));
        assert_eq!(cca("bar() { foo; }", "bar() { foo; foo; }").units, names(&["11", "2"]), "bar 只有 2 跑到");
        // 最外层的变量照用到它的函数
        assert_eq!(cca("X=1", "X=2").units, names(&["1", "11", "2"]));
        // 只改了 case 里的一条：跑到这个函数、也跑到那一条里的函数的；那一条里没有函数的照跑到这个函数的算
        assert_eq!(cca("b) bar ;;", "b) bar; bar ;;").units, names(&["11", "2"]));
        assert_eq!(cca("a) foo ;;", "a) foo; foo ;;").units, names(&["1", "11", "2"]));
        assert_eq!(cca("*) echo no ;;", "*) echo none ;;").units, names(&["1", "11", "2"]));
        // 哪一样都没跑到的函数：说出来
        let c = cca("never() { :; }", "never() { true; }");
        assert!(c.why.iter().any(|w| w.contains("哪一样都没跑到的：never")), "{:?}", c.why);
        assert!(cca("run) bar", "run) foo").full.is_some_and(|w| w.contains("最外层的代码")), "最外层的代码：全量");
        assert_eq!(cca("bar() { foo; }", "bar() { foo; }   # 说明").units, names(&["11"]), "注释不算改动");
        // 改了一节：它和接着它的
        assert_eq!(
            pick(&[change("tests/regress.sh", SCRIPT, &SCRIPT.replace("run cca foo", "run cca foo x"))]).units,
            names(&["1", "11", "2"])
        );
        assert!(pick(&[change("tests/setup.sh", "a\n", "b\n")]).full.is_some(), "各节的沙箱：全量");
        // 别的文件：谁写着它的名字
        assert_eq!(pick(&[change("docs/notes.md", "说明\n", "说明。\n")]).units, names(&["11", "2"]));
        let c = pick(&[change("CLAUDE.md", "a\n", "b\n")]);
        assert_eq!((c.units, c.cargo, c.full), (names(&["11"]), false, None), "给 Claude 看的规矩：只有查约定的那一节");
        // 测试机上跑 suite 的：全量
        assert!(pick(&[change("tests/box.sh", "a\n", "b\n")]).full.is_some());
        assert!(pick(&[change("tests/box/Dockerfile", "a\n", "b\n")]).full.is_some());
        // 辅助程序的子命令表：改一行，照那一行里写着的函数挑，函数在别的文件里也认得；一张表的表（各模块的 CMDS）改了是全量
        fsx::write(dir.join("cli/src/cmd/hub.rs"), HUB);
        fsx::write(dir.join("cli/src/cmd/hub/deploy.rs"), "pub fn cmd_hub_installer() {}\n");
        let c = pick(&[change("cli/src/cmd/hub.rs", HUB, &HUB.replace("\"hub-installer\"", "\"hub-install\""))]);
        assert_eq!((c.units, c.full, c.cargo), (names(&["11", "2"]), None, true));
        // regress.map 比它旧（记了以后才加的）：照调用它的函数算；只写在子命令表里、照名字调的找不到谁跑到它，全量
        let c = pick(&[change("cli/src/cmd/hub.rs", HUB, &HUB.replace("fn x() {}", "fn x() { y(); }"))]);
        assert!(c.full.as_deref().is_some_and(|w| w.contains("regress.map 比它旧：没有 x")), "{:?}", c.full);
        let deploy = "pub fn cmd_hub_installer() { step(); }\nfn step() {}\n";
        fsx::write(dir.join("cli/src/cmd/hub/deploy.rs"), deploy);
        let c = pick(&[change("cli/src/cmd/hub/deploy.rs", deploy, &deploy.replace("fn step() {}", "fn step() { more(); }"))]);
        assert_eq!((c.units, c.full), (names(&["11", "2"]), None), "step 是 cmd_hub_installer 调的");
        let late = format!("{CCA}later() {{ :; }}\n");
        let c = pick(&[change("cca", &late, &late.replace("later() { :; }", "later() { true; }"))]);
        assert!(c.full.as_deref().is_some_and(|w| w.contains("没有 later")), "{:?}", c.full);
        let (one, two) = ("const MODULES: &[&[Cmd]] = &[hub::CMDS];\n", "const MODULES: &[&[Cmd]] = &[hub::CMDS, x::CMDS];\n");
        fsx::write(dir.join("cli/src/cmd/mod.rs"), two);
        let c = pick(&[change("cli/src/cmd/mod.rs", one, two)]);
        assert!(c.full.is_some_and(|w| w.contains("子命令的总表")), "各模块的子命令表");
        // 记了以后才加的节：带上，多了说一声重新记
        let more = format!("{SCRIPT}if sect 3; then\n:\nfi\n");
        let all3 = All { sects: plan::parse(&more).unwrap(), ..all };
        let c = choose(&dir, &map, &all3, &[]);
        assert!(
            c.units.contains("3") && c.why.iter().any(|w| w.contains("还没记进 regress.map 的 → 3") && !w.contains("--record")),
            "{:?}",
            c.why
        );
        let c = choose(&dir, &Map::default(), &all3, &[]);
        assert!(c.full.is_some_and(|w| w.contains("--record")), "没有 regress.map：全量");
    }

    const HUB: &str = "pub const CMDS: &[Cmd] = &[\n    Cmd::all(\"hub-installer\", deploy::cmd_hub_installer),\n    Cmd::all(\"hub-x\", x),\n];\nfn x() {}\n";
}
