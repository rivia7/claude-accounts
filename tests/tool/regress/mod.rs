//! 跑回归（`cca-test regress regress.sh [选哪些]`）：regress.sh 编好要用的程序以后把余下的交给这里——排先后、起各节的进程、收结果。
//!
//! 回归有两半，排进一个队、几样同时跑（run.rs）：
//! - regress.sh 里的各节（`if sect 名字 …; then … fi`，plan.rs）。一节是自己的一个进程（还是那个脚本，环境里 `CCA_SECT` 说只跑哪一节），
//!   在自己的一份沙箱里跑：那一份是它接着的那一节跑完以后的沙箱，连同那时各节新设的变量、函数，复制出来的（copy.rs）。所以几节
//!   同时跑互不相干，一节看到什么只由它接着谁定，和这一次还跑了什么、谁先谁后没有关系
//! - suite 的各个模块（长的照用例拆成几份），两个包自己的单元测试，排版。过没过由 unit 一节一样一行报出来（它等这些都跑完）
//!
//! suite 里什么都不要的用例（`suite --list --needs` 不带一栏的：不要 macOS、不要另外的命令、环境变量）默认交给测试机（tests/box.sh：
//! Linux 的容器里编、跑，结果照这里一份一个目录的样子拿回来），不占这台 Mac 的位置；要什么的照旧在这里跑。`CCA_REGRESS_BOX=off`
//!（release.sh 就这样）、没设测试机、开头几秒内连不上时都在这里跑
//!
//! ```text
//! cca-test regress regress.sh                 全量
//! cca-test regress regress.sh 10f3 usage_view team::join
//!                                             只跑这几节、suite 的这几个模块、用例；它们接着的那一串自己带上。unit 是 suite 的全部和
//!                                             单元测试，cargo 只是单元测试和排版
//! cca-test regress regress.sh --changed [提交] [-n]
//!                                             和这个提交比（不写是和 main 分开的地方），只跑改动碰得到的（changed.rs）；-n 只说跑哪些、
//!                                             为什么，不跑
//! cca-test regress regress.sh --list          有哪些、接在谁后面、大约几秒
//! cca-test regress regress.sh --record        重新记下各样跑到哪些函数、要多久（regress.map、regress.times）
//! ```
//!
//! 环境：`CCA_HELPER`（要测的辅助程序）、`CCA_SUITE_BIN`（编好的 suite）必须给；`JOBS` 同时跑几样；`KEEP=1` 沙箱和这一次的目录都留着、
//! 说出在哪；`TIMING=文件` 各节每个用例一行（regress.sh 的 ok 写的）；`DEBUG_OUT` 由各节自己认。
//! 打出来的：一节跑完打它的整段记录，最后把没过的再列一遍；最后一行总是 `---- N passed, M failed`（release.sh 看它）。
//! 退出码：都过了 0，有没过的 1，写错了 2，被信号打断 128 + 信号

mod changed;
mod copy;
mod map;
pub mod names;
mod plan;
mod record;
mod run;
mod source;
mod times;
mod uses;

use changed::Chosen;
use kit::fsx::{self, TempDir};
use kit::harness::{catch_signals, signalled};
use kit::proc::{Cmd, Session, Stdio};
use kit::{crypto, proc};
use map::Map;
use plan::Sect;
pub use record::ran;
use run::{say, Done, Job, Kind, World};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use times::Times;

pub const CMDS: &[(&str, crate::Run)] = &[("regress", regress)];

fn regress(args: &[String]) -> i32 {
    match go(args) {
        Ok(code) => code,
        Err(why) => {
            eprintln!("regress：{why}");
            2
        }
    }
}

/// 有哪些可以跑
struct All {
    sects: Vec<Sect>,
    /// suite 的模块 → 它的用例
    cases: BTreeMap<String, Vec<String>>,
    /// `模块::用例` → 它要什么才跑得了（`suite --list --needs` 的那一栏；什么都不要的不在这里）
    needs: BTreeMap<String, String>,
    times: Times,
}

/// 测试机上同时跑几份（tests/box.sh 的 CCA_BOX_JOBS 默认的那个数）
const BOX_JOBS: usize = 32;
/// 一份在测试机上比在这台 Mac 上慢多少（单核慢一些）
const BOX_SLOWER: f64 = 1.3;
/// 测试机上同步源码、编（编过的接着编）、拿回结果大约几秒
const BOX_START: f64 = 25.0;

/// 交给测试机的几份大约多久：照这里的秒数放慢一点，最长的先排进 BOX_JOBS 个位置
fn box_secs(parts: impl Iterator<Item = f64>) -> f64 {
    let mut parts: Vec<f64> = parts.map(|s| s * BOX_SLOWER).collect();
    parts.sort_by(|a, b| b.total_cmp(a));
    let mut lanes = vec![0.0f64; BOX_JOBS];
    for secs in parts {
        let lane = lanes.iter_mut().min_by(|a, b| a.total_cmp(b)).expect("BOX_JOBS 不是 0");
        *lane += secs;
    }
    BOX_START + lanes.into_iter().fold(0.0, f64::max)
}

impl All {
    /// 这个用例要什么才跑得了（要 macOS、要某个命令、环境变量）：留在这台 Mac 上跑
    fn local_only(&self, module: &str, case: &str) -> bool {
        self.needs.contains_key(&format!("{module}::{case}"))
    }

    /// 有没有这一样：一节、suite 的一个模块、`模块::用例`
    fn has(&self, unit: &str) -> bool {
        let case = |(module, case): (&str, &str)| self.cases.get(module).is_some_and(|cases| cases.iter().any(|c| c == case));
        self.sects.iter().any(|s| s.name == unit) || self.cases.contains_key(unit) || unit.split_once("::").is_some_and(case)
    }
}

/// 这一次跑什么
#[derive(Debug, Default)]
struct Pick {
    sects: BTreeSet<usize>,
    /// suite 的模块 → 只跑它的哪几个用例（空的是全部）
    modules: BTreeMap<String, BTreeSet<String>>,
    /// 两个包自己的单元测试、排版
    cargo: bool,
    /// 界面 App 自己的测试（macos/test.sh）：全量也不带，发布时 release.sh 另外跑；改了 macos/ 的 --changed 才带
    app: bool,
    /// 全都跑
    all: bool,
}

impl Pick {
    fn everything(all: &All) -> Pick {
        let modules = all.cases.keys().map(|m| (m.clone(), BTreeSet::new())).collect();
        Pick { sects: (0..all.sects.len()).collect(), modules, cargo: true, app: false, all: true }
    }

    /// 照名字挑（一节连它拆出来的各份）；一个都没写是全都跑
    fn named(names: &[String], all: &All) -> Result<Pick, String> {
        if names.is_empty() {
            return Ok(Pick::everything(all));
        }
        let mut pick = Pick::default();
        for name in names {
            let parts = plan::named(&all.sects, name);
            if parts.iter().any(|i| all.sects[*i].suite) {
                (pick.cargo, pick.modules) = (true, Pick::everything(all).modules);
            } else if !parts.is_empty() {
                pick.sects.extend(parts);
            } else if name == "cargo" {
                pick.cargo = true;
            } else if !pick.one(name, all) {
                return Err(format!("没有 {name}：不是哪一节，也不是 suite 的模块、用例（--list 看有哪些）"));
            }
        }
        pick.report(all);
        Ok(pick)
    }

    /// 照改动挑出来的
    fn chosen(chosen: &Chosen, all: &All) -> Pick {
        let mut pick = if chosen.full.is_some() { Pick::everything(all) } else { Pick::default() };
        (pick.cargo, pick.app) = (pick.cargo || chosen.cargo, chosen.app);
        for unit in &chosen.units {
            pick.one(unit, all);
        }
        pick.report(all);
        pick
    }

    /// 加上这一样：就这一节、suite 的这个模块、`模块::用例`。没有它就是 false
    fn one(&mut self, name: &str, all: &All) -> bool {
        if !all.has(name) {
            return false;
        }
        if let Some(at) = all.sects.iter().position(|s| s.name == name) {
            self.sects.insert(at);
        } else if let Some((module, case)) = name.split_once("::") {
            // 整个模块已经选中了的（空的）就不用再加
            match self.modules.get_mut(module) {
                Some(some) if some.is_empty() => {}
                Some(some) => drop(some.insert(case.to_string())),
                None => drop(self.modules.insert(module.to_string(), BTreeSet::from([case.to_string()]))),
            }
        } else {
            self.modules.insert(name.to_string(), BTreeSet::new());
        }
        true
    }

    /// suite、单元测试的结果由 unit 一节报：有它们就带上它
    fn report(&mut self, all: &All) {
        if self.cargo || self.app || !self.modules.is_empty() {
            self.sects.extend(all.sects.iter().position(|s| s.suite));
        }
    }
}

/// 超过这么久的模块，`--record` 一个用例一个用例地记（短的整个算一样）
const LONG: f64 = 20.0;

/// 要跑的都排成一张表：单元测试、suite 在前，各节照脚本里的先后（等着谁的都在它后面）
fn table(repo: &Path, cov: bool, away: bool, pick: &Pick, all: &All) -> Vec<Arc<Job>> {
    let mut jobs: Vec<Job> = Vec::new();
    let plain = |name: &str, argv: &[&str], cwd: PathBuf| {
        let kind = Kind::Plain { argv: argv.iter().map(|a| a.to_string()).collect(), cwd };
        Job { name: name.to_string(), kind, needs: Vec::new(), secs: all.times.of(name), standby: false }
    };
    let sects = plan::closure(&all.sects, &pick.sects);
    // App 的契约测试程序：一开始就编，用它的就不用等（没有 swiftc 时那几节自己跳过）
    let swift = (pick.app || sects.iter().any(|at| all.sects[*at].swift)).then(|| {
        let build = "command -v swiftc >/dev/null 2>&1 || exit 0; exec bash macos/test.sh --build";
        jobs.push(plain("swift", &["/bin/bash", "-c", build], repo.to_path_buf()));
        0
    });
    if pick.cargo {
        let cli = || repo.join("cli");
        let test = |rest: &[&'static str]| [&["cargo", "test", "--profile", "kit", "--locked", "--offline"], rest].concat();
        jobs.push(plain("cargo-test", &test(&["-p", "cca-core", "--", "--test-threads", "4"]), cli()));
        jobs.push(plain("cargo-test-kit", &test(&["-p", "cca-tests", "--lib", "--bins", "--", "--test-threads", "4"]), cli()));
        jobs.push(plain("cargo-fmt", &["cargo", "fmt", "--all", "--check"], cli()));
    }
    if pick.app {
        let test = plain("macos-test", &["/bin/bash", "macos/test.sh"], repo.to_path_buf());
        jobs.push(Job { needs: swift.into_iter().collect(), ..test });
    }
    let mut there: Vec<(run::Part, f64)> = Vec::new();
    for (module, some) in &pick.modules {
        let has = all.cases.get(module).cloned().unwrap_or_default();
        let cases: Vec<String> = has.iter().filter(|c| some.is_empty() || some.contains(*c)).cloned().collect();
        let mut parts = all.times.split(module, &cases);
        if cov && parts.iter().map(|(_, secs)| secs).sum::<f64>() > LONG {
            parts = cases.iter().map(|c| (vec![c.clone()], all.times.case(module, c))).collect();
        }
        let whole = parts.len() == 1 && some.is_empty();
        for (i, (cases, secs)) in parts.iter().enumerate() {
            let name = if parts.len() == 1 { module.clone() } else { format!("{module}.{}", i + 1) };
            let mut here = |name: String, cases: Vec<String>, secs: f64| {
                let kind = Kind::Suite { module: module.clone(), cases };
                jobs.push(Job { name, kind, needs: Vec::new(), secs, standby: false });
            };
            if !away {
                here(name, if whole { Vec::new() } else { cases.clone() }, *secs);
                continue;
            }
            // 要什么的留在这里，别的交给测试机（一份里两样都有就拆成两份）
            let (mine, far): (Vec<String>, Vec<String>) = cases.iter().cloned().partition(|c| all.local_only(module, c));
            let of = |list: &[String]| list.iter().map(|c| all.times.case(module, c)).sum::<f64>();
            if !far.is_empty() {
                let cases = if whole && mine.is_empty() { Vec::new() } else { far.clone() };
                there.push((run::Part { name: name.clone(), module: module.clone(), cases }, of(&far)));
            }
            if !mine.is_empty() {
                let name = if far.is_empty() { name } else { format!("{name}.mac") };
                here(name, mine.clone(), of(&mine));
            }
        }
    }
    if !there.is_empty() {
        let secs = box_secs(there.iter().map(|(_, secs)| *secs));
        let parts = there.iter().map(|(part, _)| part.clone()).collect();
        let at = jobs.len();
        jobs.push(Job { name: "box".to_string(), kind: Kind::Box { parts }, needs: Vec::new(), secs, standby: false });
        // 测试机上没跑成（连不上了、编不出来）的话，这几份在这里跑：名字一样，结果放在同一个目录里
        for (part, secs) in there {
            let kind = Kind::Suite { module: part.module, cases: part.cases };
            jobs.push(Job { name: part.name, kind, needs: vec![at], secs, standby: true });
        }
    }
    let units = jobs.len();
    let mut place: BTreeMap<usize, usize> = BTreeMap::new();
    for at in sects {
        let sect = &all.sects[at];
        let mut needs: Vec<usize> = sect.after.iter().chain(&sect.with).filter_map(|n| place.get(n).copied()).collect();
        if sect.suite {
            needs.extend(0..units);
        }
        if sect.swift {
            needs.extend(swift);
        }
        place.insert(at, jobs.len());
        jobs.push(Job { name: sect.name.clone(), kind: Kind::Sect(at), needs, secs: all.times.of(&sect.name), standby: false });
    }
    jobs.into_iter().map(Arc::new).collect()
}

/// suite 各模块各有哪些用例（平时跑的那些），和要什么才跑得了的那几个要什么
type Cases = (BTreeMap<String, Vec<String>>, BTreeMap<String, String>);

fn suite_cases(suite: &Path) -> Result<Cases, String> {
    let out = Cmd::new(suite).args(["--list", "--needs"]).env_inherit().output();
    let out = out.map_err(|e| format!("问不到 suite 有哪些用例：{e}"))?;
    let listed = parse_cases(&out.out());
    if listed.0.is_empty() {
        return Err(format!("{} 没有列出用例", suite.display()));
    }
    Ok(listed)
}

/// `suite --list --needs` 的输出：一行 `模块::用例`，要什么的后面跟 TAB 和它要的
fn parse_cases(text: &str) -> Cases {
    let (mut cases, mut needs): Cases = Default::default();
    for line in text.lines() {
        let (name, need) = line.split_once('\t').unwrap_or((line, ""));
        if let Some((module, case)) = name.split_once("::") {
            cases.entry(module.to_string()).or_default().push(case.to_string());
            if !need.trim().is_empty() {
                needs.insert(name.to_string(), need.trim().to_string());
            }
        }
    }
    (cases, needs)
}

/// suite 的几份结果、记录合成一个模块一份（unit 一节读的：`unit/results.tsv`、`unit/logs/<模块>.log`）
fn gather(run: &Path, jobs: &[Arc<Job>]) {
    let unit = run.join("unit");
    let mut sums: BTreeMap<&str, (bool, [usize; 3], f64, String)> = BTreeMap::new();
    // 测试机上的那一份和它在这里的后备是同一个目录：只算一次
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for job in jobs {
        // 一份一个目录；测试机上的几份拿回来也是这样放的。哪一份没有记录（没跑成），附上跑它的那一样的输出
        let parts: Vec<(&str, &str)> = match &job.kind {
            Kind::Suite { module, .. } => vec![(&job.name, module)],
            Kind::Box { parts } => parts.iter().map(|p| (p.name.as_str(), p.module.as_str())).collect(),
            _ => continue,
        };
        for (name, module) in parts.into_iter().filter(|(name, _)| seen.insert(name)) {
            let dir = unit.join("parts").join(name);
            let line = fsx::try_read_text(dir.join("results.tsv")).unwrap_or_default();
            let cols: Vec<&str> = line.trim_end().split('\t').collect();
            let sum = sums.entry(module).or_insert((true, [0; 3], 0.0, String::new()));
            sum.0 &= cols.get(1) == Some(&"pass");
            for (n, col) in sum.1.iter_mut().zip(cols.iter().skip(2)) {
                *n += col.parse::<usize>().unwrap_or(0);
            }
            sum.2 += cols.get(5).and_then(|c| c.parse::<f64>().ok()).unwrap_or(0.0);
            sum.3 += &fsx::try_read_text(dir.join(format!("{module}.log")))
                .or_else(|| fsx::try_read_text(unit.join(format!("{}.log", job.name))))
                .unwrap_or_default();
        }
    }
    let row = |(module, (pass, n, secs, _)): (&&str, &(bool, [usize; 3], f64, String))| {
        format!("{module}\t{}\t{}\t{}\t{}\t{secs:.2}\n", if *pass { "pass" } else { "fail" }, n[0], n[1], n[2])
    };
    fsx::write(unit.join("results.tsv"), sums.iter().map(row).collect::<String>());
    for (module, (.., log)) in &sums {
        fsx::write(unit.join("logs").join(format!("{module}.log")), log);
    }
}

/// 测的是哪一份：仓库、regress.sh、几个编好的程序
#[derive(Clone)]
struct Target {
    repo: PathBuf,
    script: PathBuf,
    helper: PathBuf,
    suite: PathBuf,
    tool: PathBuf,
}

/// 刚建好的沙箱：还是 regress.sh（`CCA_SECT=-`：setup.sh、几个假的 App，一节都不跑）
fn fresh(world: &World) -> Result<TempDir, String> {
    let dir = TempDir::new("cca-test.");
    let mut cmd = Cmd::new("/bin/bash");
    cmd.arg(&world.script).env_inherit().session(Session::New).stdin(Stdio::Null);
    cmd.env("CCA_SECT", "-").env("CCA_SECT_BOX", dir.path()).env("CCA_SECT_RUN", &world.run);
    cmd.env("CCA_HELPER", &world.helper).env("CCA_TEST_BIN", &world.tool).env("CCA_SUITE_BIN", &world.suite);
    let out = cmd.timeout(Duration::from_secs(120)).output().map_err(|e| format!("建不了沙箱：{e}"))?;
    if !out.status.success() {
        return Err(format!("建不了沙箱（{}）：\n{}{}", out.status, out.out(), out.err()));
    }
    let _ = std::fs::remove_file(format!("{}.trap", dir.display()));
    Ok(dir)
}

/// 装着发布版的那几节（run 不带 TMPDIR）把辅助程序解在了这个用户真的临时目录里（文件名是它的 SHA-256）：跑完删掉这一份
fn drop_cached_helper(helper: &Path) {
    let dir = Cmd::new("/usr/bin/getconf").arg("DARWIN_USER_TEMP_DIR").output().map(|o| o.out()).unwrap_or_default();
    if let (Ok(data), true) = (std::fs::read(helper), dir.trim().starts_with('/')) {
        let _ = std::fs::remove_file(Path::new(dir.trim()).join("cca-helper").join(crypto::sha256_hex(&data)));
    }
}

fn list(all: &All) {
    let mut text = String::from("各节（接在谁后面；大约几秒）：\n");
    for sect in &all.sects {
        let after = sect.after.map_or("-", |i| all.sects[i].name.as_str());
        text.push_str(&format!("  {:<11} {after:<11} {:>4.0}\n", sect.name, all.times.of(&sect.name)));
    }
    text.push_str("suite 的模块（用例数；大约几秒）：\n");
    for (module, cases) in &all.cases {
        let secs: f64 = cases.iter().map(|c| all.times.case(module, c)).sum();
        text.push_str(&format!("  {module:<22} {:>3} {secs:>4.0}\n", cases.len()));
    }
    say(&text);
}

/// 同时跑几样：regress.sh 照 tests/jobs.sh 给 JOBS（macOS 上默认三分之一的核）；直接起、没给时是 CPU 的个数
fn slots() -> usize {
    let cpus = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::env::var("JOBS").ok().and_then(|n| n.parse().ok()).unwrap_or(cpus).max(1)
}

/// 跑完了
struct Outcome {
    pass: usize,
    fail: usize,
    jobs: Vec<Arc<Job>>,
    /// 各样用了几秒
    took: Times,
    /// 这一次的目录（用完删，KEEP 时留着）
    run: TempDir,
}

/// 照 pick 跑一遍，一样完了就打出来。cov：各样跑到哪些函数记在 `run/cov/`（record.rs）
fn execute(target: &Target, pick: &Pick, all: &All, cov: bool, away: bool) -> Result<Outcome, String> {
    let began = Instant::now();
    let run = TempDir::new("cca-regress.");
    for dir in ["logs", "sect", "timing", "unit/parts", "unit/logs", "guifx"] {
        std::fs::create_dir_all(run.join(dir)).map_err(|e| format!("建不了 {dir}：{e}"))?;
    }
    let mut picked: Vec<&str> = pick.modules.keys().map(String::as_str).collect();
    picked.extend(pick.cargo.then_some("cargo"));
    picked.extend(pick.app.then_some("macos-test"));
    picked.extend(pick.all.then_some("all"));
    fsx::write(run.join("unit/picked"), picked.join("\n") + "\n");
    let timing = std::env::var_os("TIMING").filter(|f| !f.is_empty()).map(PathBuf::from);
    let Target { repo, script, helper, suite, tool } = target.clone();
    let world = World {
        repo,
        script,
        helper,
        suite,
        tool,
        run: run.path().to_path_buf(),
        sects: all.sects.clone(),
        boxes: Mutex::new((0..=all.sects.len()).map(|_| None).collect()),
        timing: timing.is_some(),
        cov,
        stop: AtomicBool::new(false),
    };
    let root = fresh(&world)?;
    *world.boxes.lock().expect("还没有别的线程").last_mut().expect("最后一个是刚建好的") = Some(root);
    let world = Arc::new(world);
    let (jobs, slots) = (table(&world.repo, cov, away, pick, all), slots());
    say(&format!("• {} 样，同时跑 {slots} 样", jobs.iter().filter(|j| !j.standby).count()));
    if let Some(Kind::Box { parts }) = jobs.iter().map(|j| &j.kind).find(|k| matches!(k, Kind::Box { .. })) {
        let here = jobs.iter().filter(|j| matches!(j.kind, Kind::Suite { .. }) && !j.standby).count();
        say(&format!("• suite 的 {} 份交给测试机（tests/box.sh），要 macOS 这些的 {here} 份在这里", parts.len()));
    }

    let (mut pass, mut fail, mut work, mut count) = (0, 0, 0.0, 0);
    let mut failed: Vec<String> = Vec::new();
    let mut took = Times::default();
    // 一共几样：后备不算，测试机上没跑成、它们接着跑了再加上
    let spare = jobs.iter().filter(|j| j.standby).count();
    let mut total = jobs.len() - spare;
    let finished = run::run(&world, &jobs, slots, |job: &Job, done: &Done| {
        let secs = done.took.as_secs_f64();
        (pass, fail, count, work) = (pass + done.pass, fail + done.fail, count + 1, work + secs);
        let head = format!("== {}  {secs:.0} 秒（{count}/{total}，{:.0} 秒了）", job.name, began.elapsed().as_secs_f64());
        match job.kind {
            Kind::Sect(_) => {
                say(&format!("{head}\n{}", done.text));
                let lines = done.text.lines().filter(|l| l.starts_with("FAIL  "));
                failed.extend(lines.map(|l| format!("  [{}] {l}", job.name)));
            }
            _ => {
                say(&format!("{head}：{}", done.text));
                if done.fail > 0 {
                    failed.push(format!("  [{}] {}", job.name, done.text));
                }
                if done.fallback {
                    total += spare;
                    say(&format!("• 交给测试机的 {spare} 份改在这台 Mac 上跑"));
                }
                gather(&world.run, &jobs);
            }
        }
        // suite 的照它自己的记录、一个用例一笔
        if !matches!(job.kind, Kind::Suite { .. }) {
            took.note(&job.name, secs);
        }
    });
    for module in pick.modules.keys() {
        took.note_cases(module, &fsx::try_read_text(run.join("unit/logs").join(format!("{module}.log"))).unwrap_or_default());
    }
    // 各节每个用例一行的那份合在一起（照脚本里的先后）
    if let Some(file) = &timing {
        let of = |s: &Sect| fsx::try_read_text(run.join("timing").join(&s.name)).unwrap_or_default();
        fsx::write(file, all.sects.iter().map(of).collect::<String>());
    }
    drop_cached_helper(&target.helper);
    world.boxes.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().for_each(|b| drop(b.take()));
    if !failed.is_empty() {
        say(&format!("没过的 {} 条：\n{}", failed.len(), failed.join("\n")));
    }
    if fsx::keep() {
        say(&format!("这一次的目录留着：{}", run.display()));
    }
    say(&format!("{count} 样一共 {work:.0} 秒，跑了 {:.0} 秒", began.elapsed().as_secs_f64()));
    if !finished {
        fail += 1;
        say("FAIL  没跑完就被打断了");
    }
    Ok(Outcome { pass, fail, jobs, took, run })
}

/// `--record`：各样跑到哪些函数、要多久，写回仓库
fn record(target: &Target, all: &All) -> Result<i32, String> {
    let work = TempDir::new("cca-record.");
    say("• 拷一份仓库、编带着记录的辅助程序…");
    let copy = record::prepare(&target.repo, &work)?;
    let marked = Target {
        repo: copy.repo.clone(),
        script: copy.repo.join("tests/regress.sh"),
        helper: copy.helper.clone(),
        ..target.clone()
    };
    let pick = Pick { cargo: false, ..Pick::everything(all) };
    let out = execute(&marked, &pick, all, true, false)?;
    if signalled() != 0 {
        return Ok(128 + signalled());
    }
    // 各节在前（照脚本里的先后），suite 的在后
    let sects = out.jobs.iter().filter(|j| matches!(j.kind, Kind::Sect(_))).map(|j| (j.name.clone(), j.name.clone()));
    let suites = out.jobs.iter().filter_map(|j| match &j.kind {
        Kind::Suite { module, cases } => Some((cases.first().map_or(module.clone(), |c| format!("{module}::{c}")), j.name.clone())),
        _ => None,
    });
    let units: Vec<(String, String)> = sects.chain(suites).collect();
    let map = copy.map(&out.run, units);
    fsx::write(target.repo.join("tests/regress.map"), map.text());
    // 要多久也照这一次的（记录着跑的，都慢一些；排先后、拆模块看的是谁长谁短）：没跑的（单元测试、App 的测试）留着原来的
    let file = target.repo.join("tests/regress.times");
    let mut times = Times::read(&file);
    let plain = ["swift", "cargo-test", "cargo-test-kit", "cargo-fmt", "macos-test"];
    times.merge(&out.took, |name| all.has(name) || plain.contains(&name));
    fsx::write(&file, times.text());
    say(&format!(
        "• 记下了 {} 样各跑到哪些函数（{} 个）；{} 条过了，{} 条没过",
        map.units.len(),
        map.functions(),
        out.pass,
        out.fail
    ));
    Ok(0)
}

/// 要不要把 suite 交给测试机：`CCA_REGRESS_BOX=off` 不要（release.sh 就这样设）
fn box_wanted() -> bool {
    !matches!(std::env::var("CCA_REGRESS_BOX").as_deref(), Ok("off" | "0" | "no" | "false"))
}

/// 测试机用得了吗（tests/box.sh check：连得上、能用 docker）。用不了就说一句为什么，suite 也在这台 Mac 上跑
fn boxed(repo: &Path) -> bool {
    let mut cmd = Cmd::new("/bin/bash");
    cmd.arg(repo.join("tests/box.sh")).arg("check").env_inherit().stdin(Stdio::Null);
    let why = match cmd.timeout(Duration::from_secs(10)).output() {
        Ok(out) if out.status.success() => return true,
        Ok(out) => {
            let err = out.err();
            let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
            match last.trim_start_matches("box.sh：") {
                "" => format!("tests/box.sh check：{}", out.status),
                why => why.to_string(),
            }
        }
        Err(e) => format!("问不了：{e}"),
    };
    say(&format!("• suite 也在这台 Mac 上跑：测试机用不了（{why}）"));
    false
}

/// `--changed`：照改动挑，说出挑了哪些、为什么
fn changed(target: &Target, all: &All, base: Option<&str>) -> Result<Pick, String> {
    let (from, changes) = changed::changes(&target.repo, base)?;
    let map = Map::parse(&fsx::try_read_text(target.repo.join("tests/regress.map")).unwrap_or_default())?;
    let chosen = changed::choose(&target.repo, &map, all, &changes);
    say(&match changes.len() {
        0 => format!("• 和 {from} 比没有改动"),
        n => format!("• 和 {from} 比改了 {n} 个文件："),
    });
    chosen.why.iter().for_each(|line| say(&format!("  {line}")));
    let pick = Pick::chosen(&chosen, all);
    let forecast = |pick: &Pick| run::forecast(&table(&target.repo, false, box_wanted(), pick, all), slots());
    let whole = forecast(&Pick::everything(all));
    say(&match &chosen.full {
        Some(why) => format!("• 全量，大约 {whole:.0} 秒：{why}"),
        None => format!("• 大约 {:.0} 秒（全量大约 {whole:.0} 秒）", forecast(&pick)),
    });
    chosen.also.iter().for_each(|what| say(&format!("• 还要另外跑：{what}")));
    Ok(pick)
}

fn go(args: &[String]) -> Result<i32, String> {
    let usage = "用法：cca-test regress regress.sh [节名 | suite 的模块、用例]… | --changed [提交] [-n] | --list | --record";
    let (script, rest) = args.split_first().ok_or(usage)?;
    let script = std::fs::canonicalize(script).map_err(|e| format!("{script}：{e}"))?;
    let tests = script.parent().ok_or("regress.sh 不在哪个目录里")?.to_path_buf();
    let path = |name: &str| match std::env::var_os(name) {
        Some(p) if !p.is_empty() => std::fs::canonicalize(&p).map_err(|e| format!("{}：{e}", p.display())),
        _ => Err(format!("没有 {name}（回归从 bash tests/regress.sh 跑，它编好、指好）")),
    };
    let tool = std::env::current_exe().map_err(|e| format!("不知道自己在哪：{e}"))?;
    proc::set_tool(tool.clone());
    let (helper, suite) = (path("CCA_HELPER")?, path("CCA_SUITE_BIN")?);
    let (cases, needs) = suite_cases(&suite)?;
    let all = All { sects: plan::parse(&fsx::read_text(&script))?, cases, needs, times: Times::read(&tests.join("regress.times")) };
    let target = Target { repo: tests.parent().unwrap_or(Path::new("/")).to_path_buf(), script, helper, suite, tool };
    catch_signals();
    let words: Vec<&str> = rest.iter().map(String::as_str).collect();
    let pick = match words[..] {
        ["--list"] => {
            list(&all);
            return Ok(0);
        }
        ["--record"] => return record(&target, &all),
        ["--changed", ref more @ ..] => {
            let base: Vec<&str> = more.iter().filter(|w| **w != "-n").copied().collect();
            if base.len() > 1 || base.iter().any(|b| b.starts_with('-')) {
                return Err("写法是 --changed [提交] [-n]".to_string());
            }
            let pick = changed(&target, &all, base.first().copied())?;
            if more.contains(&"-n") {
                return Ok(0);
            }
            pick
        }
        _ => match words.iter().find(|w| w.starts_with('-')) {
            Some(bad) => return Err(format!("不认识 {bad}")),
            None => Pick::named(rest, &all)?,
        },
    };
    let away = box_wanted() && boxed(&target.repo);
    let out = execute(&target, &pick, &all, false, away)?;
    fsx::write(out.run.join("times"), out.took.text());
    say(&format!("---- {} passed, {} failed", out.pass, out.fail));
    Ok(match signalled() {
        0 => i32::from(out.fail > 0),
        sig => 128 + sig,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "if sect 1 after -; then\nif sect 2; then\nif sect 2.more; then\nif sect unit after - with suite; then\n";

    fn all() -> All {
        let cases = [("team", vec!["join", "leave"]), ("usage_view", vec!["table"])];
        let cases = cases.map(|(m, c)| (m.to_string(), c.into_iter().map(String::from).collect())).into();
        All { sects: plan::parse(SCRIPT).unwrap(), cases, needs: BTreeMap::new(), times: Times::default() }
    }

    #[test]
    fn names_pick_sections_and_modules() {
        let all = all();
        let pick = |names: &[&str]| Pick::named(&names.iter().map(|s| s.to_string()).collect::<Vec<_>>(), &all);
        let set = |names: &[&str]| names.iter().map(|s| s.to_string()).collect::<BTreeSet<String>>();
        let p = pick(&[]).unwrap();
        assert!(p.all && p.cargo && p.sects.len() == 4 && p.modules.len() == 2);
        // 一节连它拆出来的各份；也能只点一份
        let p = pick(&["2"]).unwrap();
        assert!(!p.all && !p.cargo && p.modules.is_empty() && p.sects == BTreeSet::from([1, 2]), "{p:?}");
        assert_eq!(pick(&["2.more"]).unwrap().sects, BTreeSet::from([2]));
        // 点了 suite 的模块、用例、单元测试：结果由 unit 一节报
        let p = pick(&["team"]).unwrap();
        assert!(
            !p.cargo && p.modules == BTreeMap::from([("team".to_string(), set(&[]))]) && p.sects == BTreeSet::from([3]),
            "{p:?}"
        );
        let p = pick(&["team::join", "team::leave"]).unwrap();
        assert_eq!(p.modules["team"], set(&["join", "leave"]));
        for names in [["team", "team::join"], ["team::join", "team"]] {
            assert_eq!(pick(&names).unwrap().modules["team"], set(&[]), "整个模块都跑");
        }
        let p = pick(&["cargo", "1"]).unwrap();
        assert!(p.cargo && p.modules.is_empty() && p.sects == BTreeSet::from([0, 3]), "{p:?}");
        let p = pick(&["unit"]).unwrap();
        assert!(p.cargo && p.modules.len() == 2 && p.sects == BTreeSet::from([3]) && !p.all, "{p:?}");
        for name in ["nope", "team::nope", "nope::join"] {
            assert!(pick(&[name]).unwrap_err().contains(&format!("没有 {name}")));
        }
    }

    #[test]
    fn parts_add_up_to_one_row() {
        let run = TempDir::new("cca-regress-unit-");
        let job = |name: &str, module: &str| {
            let kind = Kind::Suite { module: module.to_string(), cases: Vec::new() };
            Arc::new(Job { name: name.to_string(), kind, needs: Vec::new(), secs: 1.0, standby: false })
        };
        let jobs = [job("team.1", "team"), job("team.2", "team"), job("acme", "acme"), job("gone", "gone")];
        let part = |name: &str, line: &str, module: &str, log: &str| {
            fsx::write(run.join("unit/parts").join(name).join("results.tsv"), line);
            fsx::write(run.join("unit/parts").join(name).join(format!("{module}.log")), log);
        };
        part("team.1", "team\tpass\t3\t0\t1\t10.50\n", "team", "ok a 1.00\n");
        part("team.2", "team\tfail\t2\t1\t0\t4.00\n", "team", "FAIL b 1.00\n");
        part("acme", "acme\tpass\t5\t0\t0\t2.00\n", "acme", "");
        gather(&run, &jobs);
        // gone 没写出结果：不算过
        assert_eq!(
            fsx::read_text(run.join("unit/results.tsv")),
            "acme\tpass\t5\t0\t0\t2.00\ngone\tfail\t0\t0\t0\t0.00\nteam\tfail\t5\t1\t1\t14.50\n"
        );
        assert_eq!(fsx::read_text(run.join("unit/logs/team.log")), "ok a 1.00\nFAIL b 1.00\n");
        // 测试机上的几份也放在 parts/ 下；整个没跑成的那几份附上跑它的那一样的输出
        let far = |parts: &[(&str, &str)]| {
            let parts = parts.iter().map(|(n, m)| run::Part { name: n.to_string(), module: m.to_string(), cases: Vec::new() });
            let kind = Kind::Box { parts: parts.collect() };
            Arc::new(Job { name: "box".to_string(), kind, needs: Vec::new(), secs: 1.0, standby: false })
        };
        part("usage_view", "usage_view\tpass\t4\t0\t0\t3.00\n", "usage_view", "ok c 1.00\n");
        part("team.mac", "team\tpass\t1\t0\t0\t1.00\n", "team", "ok d 1.00\n");
        fsx::write(run.join("unit/box.log"), "测试机上没跑成\n");
        // 后备和测试机上的那一份同名：同一个目录，只算一次
        let spare = Arc::new(Job { standby: true, ..Arc::into_inner(job("team.1", "team")).expect("只有这一份") });
        gather(&run, &[job("team.mac", "team"), far(&[("team.1", "team"), ("usage_view", "usage_view"), ("hub", "hub")]), spare]);
        let rows = fsx::read_text(run.join("unit/results.tsv"));
        assert_eq!(rows, "hub\tfail\t0\t0\t0\t0.00\nteam\tpass\t4\t0\t1\t11.50\nusage_view\tpass\t4\t0\t0\t3.00\n");
        assert_eq!(fsx::read_text(run.join("unit/logs/team.log")), "ok d 1.00\nok a 1.00\n");
        assert_eq!(fsx::read_text(run.join("unit/logs/hub.log")), "测试机上没跑成\n");
    }

    #[test]
    fn listed_cases_and_what_they_need() {
        let (cases, needs) = parse_cases("team::join\nteam::leave\tmacos bin:node\nusage_view::table\n不是用例\n");
        assert_eq!(cases["team"], ["join", "leave"]);
        assert_eq!(cases["usage_view"], ["table"]);
        assert_eq!(needs, BTreeMap::from([("team::leave".to_string(), "macos bin:node".to_string())]));
    }

    #[test]
    fn cases_that_need_something_stay_here() {
        let mut all = all();
        all.needs.insert("team::leave".to_string(), "macos".to_string());
        let pick = Pick::everything(&all);
        let jobs = table(Path::new("/r"), false, true, &pick, &all);
        let far: Vec<run::Part> = jobs
            .iter()
            .find_map(|j| match &j.kind {
                Kind::Box { parts } => Some(parts.clone()),
                _ => None,
            })
            .expect("有交给测试机的");
        let part = |n: &str, m: &str, c: &[&str]| run::Part {
            name: n.into(),
            module: m.into(),
            cases: c.iter().map(|c| c.to_string()).collect(),
        };
        assert_eq!(far, [part("team", "team", &["join"]), part("usage_view", "usage_view", &[])]);
        let here: Vec<(&str, &[String])> = jobs
            .iter()
            .filter_map(|j| match &j.kind {
                Kind::Suite { cases, .. } => Some((j.name.as_str(), cases.as_slice())),
                _ => None,
            })
            .collect();
        assert_eq!(here[0], ("team.mac", &["leave".to_string()][..]));
        // 测试机上的每一份在这里都有一个同名的后备，等着测试机上的那一样；unit 一节都等
        let at = jobs.iter().position(|j| j.away()).unwrap();
        let spares: Vec<(&str, &[String], &[usize])> = jobs
            .iter()
            .filter(|j| j.standby)
            .map(|j| match &j.kind {
                Kind::Suite { cases, .. } => (j.name.as_str(), cases.as_slice(), j.needs.as_slice()),
                _ => panic!("后备是 suite 的一份"),
            })
            .collect();
        assert_eq!(spares, [("team", &["join".to_string()][..], &[at][..]), ("usage_view", &[][..], &[at][..])]);
        assert_eq!(here.len(), 1 + spares.len());
        let unit = jobs.iter().find(|j| matches!(j.kind, Kind::Sect(3))).unwrap();
        assert!((0..jobs.len()).filter(|i| jobs[*i].away() || jobs[*i].standby).all(|i| unit.needs.contains(&i)));
        // 不交给测试机：照旧一个模块一份，都在这里
        let jobs = table(Path::new("/r"), false, false, &pick, &all);
        assert!(jobs.iter().all(|j| !j.away()) && jobs.iter().filter(|j| matches!(j.kind, Kind::Suite { .. })).count() == 2);
    }

    #[test]
    fn the_box_takes_its_longest_lane() {
        assert_eq!(box_secs([10.0, 10.0].into_iter()), BOX_START + 10.0 * BOX_SLOWER);
        let many = std::iter::repeat_n(1.0, BOX_JOBS * 2);
        assert!((box_secs(many) - (BOX_START + 2.0 * BOX_SLOWER)).abs() < 1e-9);
        assert_eq!(box_secs(std::iter::empty()), BOX_START);
    }
}
