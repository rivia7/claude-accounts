//! 源码里谁用到谁（changed.rs 用）：一份源码里的各块，tests/ 里的各个模块。照名字看，同名的分不开：宁可多算

use super::source::{self, Kind, Piece};
use kit::fsx;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub type Names = BTreeSet<String>;

/// 有名字的各块
pub const ANY: &[Kind] = &[Kind::Function, Kind::Item];

/// 各块的名字（只要这几种的）
pub fn named(pieces: &[Piece], kinds: &[Kind]) -> Names {
    pieces.iter().filter(|p| kinds.contains(&p.kind)).map(|p| p.name.clone()).collect()
}

/// 用到 names 里随便哪个的各块的名字。through：经哪种转一手的也算（常量用在另一个常量里；测试里辅助函数用在辅助函数里）
pub fn users(pieces: &[Piece], names: &Names, through: &[Kind]) -> Names {
    let mut seen = names.clone();
    let mut found = Names::new();
    loop {
        let uses = |p: &Piece| seen.iter().any(|n| *n != p.name && p.words.contains(n));
        let more: Vec<&Piece> = pieces.iter().filter(|p| !p.name.is_empty() && !found.contains(&p.name) && uses(p)).collect();
        if more.is_empty() {
            return found;
        }
        for p in more {
            found.insert(p.name.clone());
            if through.contains(&p.kind) {
                seen.insert(p.name.clone());
            }
        }
    }
}

/// 一个目录下所有的 .rs（相对它的路径，内容）
pub fn rust_files(dir: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(at) = left.pop() {
        for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                left.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let name = path.strip_prefix(dir).unwrap_or(&path).display().to_string();
                files.push((name, fsx::try_read_text(&path).unwrap_or_default()));
            }
        }
    }
    files.sort();
    files
}

/// tests/ 里的一个模块
#[derive(Default)]
pub struct Module {
    pub pieces: Vec<Piece>,
    /// 去掉注释以后的全文
    pub code: String,
    /// 用到的模块（转了几手的、它自己都算）
    near: Names,
}

impl Module {
    fn read(text: &str) -> Module {
        Module { pieces: source::rust(text), code: source::rust_code(text), near: Names::new() }
    }

    /// 碰到了的里面，它用得到的名字
    fn within(&self, hit: &Hit) -> Names {
        self.near.iter().filter_map(|m| hit.get(m)).flatten().cloned().collect()
    }
}

/// 碰到了的：模块 → 里面的名字
pub type Hit = BTreeMap<String, Names>;

pub struct Tests {
    /// 支持库（tests/kit）和 suite 的各个模块
    pub modules: BTreeMap<String, Module>,
    /// cca-test 的各个文件（相对 tests/tool）
    pub tool: BTreeMap<String, Module>,
}

/// 支持库的哪个模块：harness/parent.rs 也是 harness
pub fn module_of(name: &str) -> &str {
    name.split(['/', '.']).next().unwrap_or_default()
}

impl Tests {
    pub fn read(tests: &Path, suite: &[&String]) -> Tests {
        let mut modules: BTreeMap<String, Module> = BTreeMap::new();
        for (name, text) in rust_files(&tests.join("kit")) {
            let (more, module) = (Module::read(&text), modules.entry(module_of(&name).to_string()).or_default());
            module.pieces.extend(more.pieces);
            module.code += &more.code;
        }
        for name in suite {
            let text = fsx::try_read_text(tests.join(format!("{name}.rs"))).unwrap_or_default();
            modules.insert(name.to_string(), Module::read(&text));
        }
        // 模块名、模块里的宏（写成 `kit::obj!`，不带模块名）→ 模块
        let mut exports: BTreeMap<String, String> = modules.keys().map(|m| (m.clone(), m.clone())).collect();
        for (name, module) in &modules {
            let macros = module.pieces.iter().filter(|p| p.code.contains("macro_rules! "));
            exports.extend(macros.map(|p| (p.name.clone(), name.clone())));
        }
        let uses = |code: &str, roots: &str| -> Names {
            source::modules(code, roots).iter().filter_map(|n| exports.get(n)).cloned().collect()
        };
        // 支持库互相用写 crate::、super::；suite 的模块用支持库写 kit::，互相用写 crate::
        let direct: BTreeMap<String, Names> = modules.iter().map(|(n, m)| (n.clone(), uses(&m.code, "kit|crate|super"))).collect();
        let near = |mut all: Names| loop {
            let more: Names = all.iter().filter_map(|m| direct.get(m)).flatten().filter(|m| !all.contains(*m)).cloned().collect();
            if more.is_empty() {
                return all;
            }
            all.extend(more);
        };
        for (name, module) in &mut modules {
            module.near = near(Names::from([name.clone()]));
        }
        let mut tool: BTreeMap<String, Module> =
            rust_files(&tests.join("tool")).into_iter().map(|(n, text)| (n, Module::read(&text))).collect();
        // 子目录里的也用得到它的 mod.rs 用的
        let own: BTreeMap<String, Names> = tool.iter().map(|(n, m)| (n.clone(), uses(&m.code, "kit"))).collect();
        for (file, module) in &mut tool {
            let up = file.split_once('/').and_then(|(dir, _)| own.get(&format!("{dir}/mod.rs"))).cloned().unwrap_or_default();
            module.near = near(&own[file] | &up);
        }
        Tests { modules, tool }
    }

    /// 一个模块里的 names 经各个模块碰得到的名字
    pub fn spread(&self, module: &str, names: &Names) -> Hit {
        let mut hit = Hit::from([(module.to_string(), names.clone())]);
        loop {
            let mut grown = false;
            for (name, at) in self.modules.iter().filter(|(_, m)| m.near.contains(module)) {
                let more = users(&at.pieces, &at.within(&hit), ANY);
                let own = hit.entry(name.clone()).or_default();
                let before = own.len();
                own.extend(more);
                grown |= own.len() > before;
            }
            if !grown {
                return hit;
            }
        }
    }

    /// cca-test 的哪些文件（跑回归的那几个不算）用到碰到了的：（文件，里面的名字）
    pub fn tool_files(&self, hit: &Hit) -> Vec<(&str, Names)> {
        let own = self.tool.iter().filter(|(file, _)| !file.starts_with("regress/"));
        own.map(|(file, m)| (file.as_str(), users(&m.pieces, &m.within(hit), ANY))).filter(|(_, names)| !names.is_empty()).collect()
    }
}
