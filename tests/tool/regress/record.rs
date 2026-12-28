//! `--record`：记下各节、suite 的各个用例实际跑到哪些函数，写成 tests/regress.map（map.rs），`--changed` 照它挑要跑的。
//!
//! 在仓库的一份拷贝里全量跑一遍，两处带着记录的东西：
//! - 那一份 cca：每个函数开头加一句 `_cov 函数名 $?`（[`instrument`]）
//! - 辅助程序：另编一份，每个函数开头调一次 cov.c 里的回调（LLVM 的 SanitizerCoverage，稳定版的 rustc 就有）；不优化，不然小函数并进
//!   别的函数里，看不出跑过
//!
//! 记到哪：从 HOME 往上找有 `.cov` 的目录——各节的沙箱、suite 各份的临时目录里各有一个（[`mark`]、[`take`]）。
//! 这一遍有没过的不要紧：拷贝里的 cca 和仓库里的不是逐字一样，有几条就是查这个的

use super::map::Map;
use super::source::{self, Kind, Piece};
use kit::fsx;
use kit::proc::Cmd;
use regex::Regex;
use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 带着记录的那一份
pub struct Copy {
    pub repo: PathBuf,
    pub helper: PathBuf,
    /// 辅助程序的各格是哪个文件的哪个函数（标准库、依赖里的是 None）
    slots: Vec<Option<(String, String)>>,
    /// cca 和 cli/src 里现在有的函数：（文件，函数）
    functions: Vec<(String, String)>,
}

fn run(cmd: &mut Cmd, what: &str) -> Result<String, String> {
    let out = cmd.env_inherit().timeout(Duration::from_secs(900)).output().map_err(|e| format!("{what}：{e}"))?;
    if !out.status.success() {
        return Err(format!("{what}（{}）：\n{}{}", out.status, out.out(), out.err()));
    }
    Ok(out.out())
}

/// 拷一份仓库、编辅助程序，都带上记录；东西放在 work 里（编译的放在 cli/target/cov：下次接着用）
pub fn prepare(repo: &Path, work: &Path) -> Result<Copy, String> {
    let copy = work.join("repo");
    let list = run(Cmd::new("git").arg("-C").arg(repo).args(["ls-files", "-z", "-co", "--exclude-standard"]), "git ls-files")?;
    for name in list.split('\0').filter(|n| !n.is_empty()) {
        duplicate(&repo.join(name), &copy.join(name)).map_err(|e| format!("拷不了 {name}：{e}"))?;
    }
    // 有 .git 的是仓库里的 cca：不自动更新、认 CCA_HELPER
    std::fs::create_dir_all(copy.join(".git")).map_err(|e| format!("建不了 .git：{e}"))?;
    let cca = copy.join("cca");
    let text = fsx::read_text(&cca);
    fsx::write(&cca, instrument(&text));
    let mut functions = named("cca", source::bash(&text));
    for name in list.split('\0').filter(|n| n.starts_with("cli/src/") && n.ends_with(".rs")) {
        functions.extend(named(name, source::rust(&fsx::try_read_text(copy.join(name)).unwrap_or_default())));
    }

    let (source, object, target) = (work.join("cov.c"), work.join("cov.o"), repo.join("cli/target/cov"));
    fsx::write(&source, include_str!("cov.c"));
    run(Cmd::new("cc").args(["-c", "-O2", "-o"]).arg(&object).arg(&source), "编 cov.c")?;
    let mut cargo = Cmd::new("cargo");
    cargo.args(["rustc", "--locked", "--offline", "--profile", "kit", "-p", "cca-core", "--bin", "cca-core", "--"]);
    cargo.args(["-Copt-level=0", "-Cpasses=sancov-module", "-Cllvm-args=-sanitizer-coverage-level=1"]);
    cargo.args(["-Cllvm-args=-sanitizer-coverage-trace-pc-guard", "-Cllvm-args=-sanitizer-coverage-pc-table"]);
    cargo.arg(format!("-Clink-arg={}", object.display())).env("CARGO_TARGET_DIR", &target).cwd(repo.join("cli"));
    run(&mut cargo, "编带着记录的辅助程序")?;
    let built = target.join("kit/cca-core");
    let slots = slots(&built, repo, work)?;
    // 测试用去掉了符号的一份：原样的有六十多 MB，部署的那几样（hub/payload.rs 的 LIMIT）当它坏了，后面的都记不到。编出来的
    // 那份留着符号：下次没改代码时不重编，问各个函数在哪一行要用
    let helper = work.join("cca-core");
    run(Cmd::new("strip").args(["-S", "-x", "-o"]).arg(&helper).arg(&built), "去掉辅助程序的符号")?;
    Ok(Copy { repo: copy, helper, slots, functions })
}

fn named(file: &str, pieces: Vec<Piece>) -> Vec<(String, String)> {
    pieces.into_iter().filter(|p| p.kind == Kind::Function).map(|p| (file.to_string(), p.name)).collect()
}

fn duplicate(from: &Path, to: &Path) -> std::io::Result<()> {
    let Ok(meta) = std::fs::symlink_metadata(from) else { return Ok(()) }; // 删了还没提交的
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if meta.is_symlink() {
        return std::os::unix::fs::symlink(std::fs::read_link(from)?, to);
    }
    std::fs::copy(from, to)?;
    std::fs::set_permissions(to, std::fs::Permissions::from_mode(meta.permissions().mode()))
}

/// cca 的每个函数开头加上 `_cov 函数名 $?`（`$?` 原样传回去：有的函数一开头就看它）；_cov 自己放在第一行后面
fn instrument(text: &str) -> String {
    let heads: BTreeMap<usize, String> =
        source::bash(text).into_iter().filter(|p| p.kind == Kind::Function).map(|p| (p.lines.start, p.name)).collect();
    let mut out = String::new();
    for (i, line) in text.lines().enumerate() {
        match (heads.get(&i), line.split_once('{')) {
            (Some(name), Some((head, rest))) => {
                let sep = if rest.trim().is_empty() { "" } else { ";" };
                out += &format!("{head}{{ ${{_COVF:-:}} {name} $?{sep}{rest}\n");
            }
            _ => out += &format!("{line}\n"),
        }
        if i == 0 {
            out += COV;
        }
    }
    out
}

/// 一个进程里一个函数只记一次。函数被单独取出去跑的（回归里把 cca 的几个函数取出来 eval）没有这一段：`${_COVF:-:}` 是 `:`，
/// 不报找不到 _cov
const COV: &str = r#"_COV=" "; _COVF=_cov; _COVD=${HOME:-}
while [ -n "$_COVD" ] && [ ! -d "$_COVD/.cov" ]; do case "$_COVD" in /*) _COVD=${_COVD%/*} ;; *) _COVD="" ;; esac; done
_cov() { case "$_COV" in *" $1 "*) ;; *) _COV="$_COV$1 "; [ -z "$_COVD" ] || printf '%s\n' "$1" 2>/dev/null >> "$_COVD/.cov/sh" ;; esac; return "$2"; }
"#;

/// 各格的函数：地址（cov.c 写出来）→ 源码的哪一行（atos）→ 哪个函数
fn slots(helper: &Path, repo: &Path, work: &Path) -> Result<Vec<Option<(String, String)>>, String> {
    let (list, src) = (work.join("pcs"), repo.join("cli/src"));
    // 随便哪个子命令：开头就写出来了
    run(Cmd::new(helper).args(["sh-re-escape", "x"]).env("CCA_COV_PCS", &list), "问辅助程序各个函数的地址")?;
    let mut atos = Cmd::new("atos");
    atos.args(["-fullPath", "-arch", std::env::consts::ARCH.replace("aarch64", "arm64").as_str(), "-o"])
        .arg(helper)
        .arg("-f")
        .arg(&list);
    let said = run(&mut atos, "atos")?;
    let place = Regex::new(r"\((/[^()]+):(\d+)\)$").expect("写死的正则");
    let mut files: BTreeMap<PathBuf, Vec<Piece>> = BTreeMap::new();
    let mut slot = |line: &str| {
        let c = place.captures(line)?;
        let (path, line) = (PathBuf::from(&c[1]), c[2].parse::<usize>().ok()?);
        let name = path.strip_prefix(&src).ok()?.display().to_string();
        let pieces = files.entry(path.clone()).or_insert_with(|| source::rust(&fsx::read_text(&path)));
        let piece = pieces.iter().find(|p| p.kind == Kind::Function && p.lines.contains(&(line - 1)))?;
        Some((format!("cli/src/{name}"), piece.name.clone()))
    };
    Ok(said.lines().map(&mut slot).collect())
}

/// map 里 cca-test 的子命令算在这个「文件」下面
pub const TOOL: &str = "cca-test";

/// 沙箱里的假命令用了 cca-test 的哪个子命令：也记一笔（不在记的时候，往上找不到 `.cov`，什么都不做）
pub fn ran(command: &str) {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    if let Some(dir) = home.ancestors().map(|d| d.join(".cov")).find(|d| d.is_dir()) {
        let file = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("tool"));
        let _ = file.and_then(|mut f| f.write_all(format!("{command}\n").as_bytes()));
    }
}

/// 这一节（这一份）从这里开始记
pub fn mark(dir: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_dir_all(dir.join(".cov"));
    std::fs::create_dir(dir.join(".cov"))
}

/// 跑完了：收到这一次的目录里
pub fn take(dir: &Path, run: &Path, name: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(run.join("cov"))?;
    std::fs::rename(dir.join(".cov"), run.join("cov").join(name))
}

impl Copy {
    /// 照收来的记录写成一份：units 是各样的名字和它在 `run/cov/` 下的目录名
    pub fn map(&self, run: &Path, units: Vec<(String, String)>) -> Map {
        let (names, jobs): (Vec<String>, Vec<String>) = units.into_iter().unzip();
        let mut map = Map::new(names);
        // 现在有的函数都记上：哪一样都没跑到的也看得出来，和以后新加的分得开
        for (file, name) in &self.functions {
            map.add(file, name, None);
        }
        crate::TABLES.iter().flat_map(|t| t.iter()).for_each(|(command, _)| map.add(TOOL, command, None));
        for (i, job) in jobs.iter().enumerate() {
            let dir = run.join("cov").join(job);
            for (file, list) in [("cca", "sh"), (TOOL, "tool")] {
                let seen = fsx::try_read_text(dir.join(list)).unwrap_or_default();
                seen.lines().for_each(|name| map.add(file, name, Some(i)));
            }
            let seen = std::fs::read(dir.join("rs")).unwrap_or_default();
            for (file, name) in seen.iter().zip(&self.slots).filter(|(n, _)| **n != 0).filter_map(|(_, slot)| slot.as_ref()) {
                map.add(file, name, Some(i));
            }
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kit::fsx::TempDir;

    #[test]
    fn a_marked_script_still_works() {
        let dir = TempDir::new("cca-record-unit-");
        let text =
            "#!/bin/bash\nshort() { return 3; }\nlong() {   # 说明\n\techo \"long $?\"\n}\nnever() {\n\t:\n}\nshort; long; long\n";
        let script = dir.join("x.sh");
        fsx::write(&script, instrument(text));
        std::fs::create_dir_all(dir.join("home/deep")).unwrap();
        let say = |home: &Path| run(Cmd::new("/bin/bash").arg(&script).env("HOME", home), "x.sh").unwrap();
        assert_eq!(say(&dir.join("home/deep")), "long 3\nlong 0\n", "没有 .cov：不记，照样跑");
        mark(&dir).unwrap();
        assert_eq!(say(&dir.join("home/deep")), "long 3\nlong 0\n");
        take(&dir, &dir, "1").unwrap();
        assert_eq!(fsx::read_text(dir.join("cov/1/sh")), "short\nlong\n");
        // 单独取出一个函数来跑（没有开头记的那一段）：照样跑、不报错
        let long: String =
            instrument(text).lines().skip_while(|l| !l.starts_with("long()")).take(3).map(|l| format!("{l}\n")).collect();
        fsx::write(dir.join("y.sh"), format!("{long}long\n"));
        let got = Cmd::new("/bin/bash").arg(dir.join("y.sh")).output().unwrap();
        assert_eq!((got.out(), got.err()), ("long 0\n".to_string(), String::new()));
    }
}
