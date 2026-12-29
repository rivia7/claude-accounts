//! 几样同时跑：各节、suite 的各个模块、单元测试。一样一个线程（复制沙箱、起进程、等它跑完、收尾），主线程排先后、报结果。
//!
//! 先后照“后面还压着多久”排：一样自己要的时间，加上等着它的那些里最长的一串。同时最多跑几样是 JOBS
//! （regress.sh 照 tests/jobs.sh 给的：macOS 上默认三分之一的核；没给是 CPU 的个数）

use super::copy;
use super::plan::Sect;
use super::record;
use kit::fsx::{self, TempDir};
use kit::harness::signalled;
use kit::proc::{Child, Cmd, Exit, Session, Stdio};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// 一节跑这么久还没完：卡住了，停掉。照它平常要多久（regress.times）定：平常的这么多倍，至少 SECT_FLOOR（机器忙的时候慢几倍也够；
/// 睡着的时候 Instant 不走，不算）
const SECT_TIMES: f64 = 4.0;
const SECT_FLOOR: Duration = Duration::from_secs(300);
/// suite 的模块自己管时限（kit::harness），这里只防它整个卡死
const UNIT_LIMIT: Duration = Duration::from_secs(1800);
/// 一节完了，它留在后台的进程（cca 放到后台的检查更新、同步……）自己收尾最多等这么久，过了就停掉
const SETTLE: Duration = Duration::from_secs(3);

/// 要跑的一样
pub enum Kind {
    /// 表里的第几节
    Sect(usize),
    /// suite 的一个模块；cases 不空时只跑这几个用例（长的模块拆成几份同时跑）
    Suite { module: String, cases: Vec<String> },
    /// 一条命令：输出在 `$RUN/unit/<名字>.log`，退出码在 `.rc`
    Plain { argv: Vec<String>, cwd: PathBuf },
    /// suite 的几份，交给测试机（tests/box.sh suite）：不占这台 Mac 的位置，结果照这里一份一个目录的样子拿回 `unit/parts/`
    Box { parts: Vec<Part> },
}

/// suite 的一份：一个模块，或者它的几个用例（cases 空着是整个模块）
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub module: String,
    pub cases: Vec<String>,
}

impl Job {
    /// 不在这台 Mac 上跑（不占位置）
    pub fn away(&self) -> bool {
        matches!(self.kind, Kind::Box { .. })
    }
}

pub struct Job {
    pub name: String,
    pub kind: Kind,
    /// 等哪几样跑完才能起（在表里的位置）
    pub needs: Vec<usize>,
    /// 大约要几秒
    pub secs: f64,
    /// 后备：needs 里那一样交给测试机的份（Kind::Box）没跑成才在这里跑；跑成了就当它跑完了（不跑、不报）
    pub standby: bool,
}

/// 这一次跑的公共的东西
pub struct World {
    pub script: PathBuf,
    pub repo: PathBuf,
    pub suite: PathBuf,
    pub helper: PathBuf,
    pub tool: PathBuf,
    /// 这一次的目录：各节的记录、计数、状态，suite 的结果，各节存下来给 App 的契约测试解码的（guifx）
    pub run: PathBuf,
    pub sects: Vec<Sect>,
    pub timing: bool,
    /// 记下各样跑到哪些函数（record.rs），在 `run/cov/` 下
    pub cov: bool,
    /// 各节跑完以后的沙箱：最后一个是刚建好的那一份。接着它跑的都复制走了就删（设了 KEEP 留着）
    pub boxes: Mutex<Vec<Option<TempDir>>>,
    /// 停下：收到信号了
    pub stop: AtomicBool,
}

impl World {
    fn boxes(&self) -> MutexGuard<'_, Vec<Option<TempDir>>> {
        self.boxes.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 一节的变量、函数存在哪（root：刚建好的沙箱那时的，空的）
    fn state(&self, at: Option<usize>) -> PathBuf {
        self.run.join("state").join(at.map_or("-", |i| &self.sects[i].name))
    }
}

/// 一样跑完了
pub struct Done {
    pub took: Duration,
    /// 打在屏幕上的
    pub text: String,
    pub pass: usize,
    pub fail: usize,
    /// 交给测试机的没跑成：等着它的后备（Job::standby）接着在这台 Mac 上跑
    pub fallback: bool,
}

enum Msg {
    /// 这一节的沙箱复制好了
    Copied(usize),
    Done(usize, Done),
}

/// 照表跑完，一样完了交给 report（主线程里调）。停下来了（收到信号）给出 false
pub fn run(world: &Arc<World>, jobs: &[Arc<Job>], slots: usize, mut report: impl FnMut(&Job, &Done)) -> bool {
    let ranks = ranks(jobs);
    // 接着一节跑的还有几样没复制走
    let parent = |job: &Job| match job.kind {
        Kind::Sect(at) => Some(world.sects[at].after.unwrap_or(world.sects.len())),
        _ => None,
    };
    let mut left = vec![0usize; world.sects.len() + 1];
    jobs.iter().filter_map(|j| parent(j)).for_each(|at| left[at] += 1);
    let (tx, rx) = channel();
    let (mut started, mut done) = (vec![false; jobs.len()], vec![false; jobs.len()]);
    // 占着位置的、在测试机上的各有几样在跑
    let (mut running, mut away) = (0, 0);
    loop {
        if signalled() != 0 {
            world.stop.store(true, Ordering::SeqCst);
        }
        loop {
            if world.stop.load(Ordering::SeqCst) {
                break;
            }
            let ready = (0..jobs.len()).filter(|i| !started[*i] && jobs[*i].needs.iter().all(|n| done[*n]));
            let ready = ready.filter(|i| jobs[*i].away() || running < slots);
            let Some(next) = ready.max_by(|a, b| ranks[*a].total_cmp(&ranks[*b])) else { break };
            started[next] = true;
            match jobs[next].away() {
                true => away += 1,
                false => running += 1,
            }
            let (world, job, tx) = (world.clone(), jobs[next].clone(), tx.clone());
            std::thread::spawn(move || {
                let began = Instant::now();
                let (text, pass, fail) = match &job.kind {
                    Kind::Sect(at) => sect(&world, *at, next, &tx, sect_limit(job.secs)),
                    Kind::Suite { module, cases } => unit(&world, &job, suite_cmd(&world, &job, module, cases)),
                    Kind::Plain { argv, cwd } => {
                        let mut cmd = Cmd::new(&argv[0]);
                        cmd.args(&argv[1..]).cwd(cwd);
                        unit(&world, &job, cmd)
                    }
                    Kind::Box { parts } => far(&world, &job, parts),
                };
                // 测试机上跑完了才不用后备（退出码 0；编不出来的 3 也要在这里跑一遍）
                let fallback = job.away() && !ran_away(&world, &job);
                let _ = tx.send(Msg::Done(next, Done { took: began.elapsed(), text, pass, fail, fallback }));
            });
        }
        if running + away == 0 {
            return !world.stop.load(Ordering::SeqCst);
        }
        let mut freed = None;
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Msg::Copied(i)) => freed = parent(&jobs[i]),
            Ok(Msg::Done(i, got)) => {
                match jobs[i].away() {
                    true => away -= 1,
                    false => running -= 1,
                }
                done[i] = true;
                if jobs[i].away() && !got.fallback {
                    for j in standing_in(jobs, i) {
                        (started[j], done[j]) = (true, true);
                    }
                }
                report(&jobs[i], &got);
                // 没人接着它跑的，完了就删
                if let Kind::Sect(at) = jobs[i].kind {
                    if left[at] == 0 {
                        world.boxes()[at] = None;
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => unreachable!("这边还留着一头"),
        }
        if let Some(at) = freed {
            left[at] -= 1;
            if left[at] == 0 {
                world.boxes()[at] = None;
            }
        }
    }
}

/// 给第 i 样（交给测试机的）当后备的那几样
fn standing_in(jobs: &[Arc<Job>], i: usize) -> Vec<usize> {
    (0..jobs.len()).filter(|j| jobs[*j].standby && jobs[*j].needs.contains(&i)).collect()
}

/// 测试机上跑完了没有（tests/box.sh 的退出码是 0）
fn ran_away(world: &World, job: &Job) -> bool {
    let rc = fsx::try_read_text(world.run.join("unit").join(format!("{}.rc", job.name))).unwrap_or_default();
    rc.trim() == "0"
}

/// 各样后面还压着多久（连它自己）
fn ranks(jobs: &[Arc<Job>]) -> Vec<f64> {
    let mut ranks: Vec<f64> = jobs.iter().map(|j| j.secs).collect();
    // 等着别的的总排在它后面：从后往前一遍就够
    for (i, job) in jobs.iter().enumerate().rev() {
        for need in &job.needs {
            ranks[*need] = ranks[*need].max(jobs[*need].secs + ranks[i]);
        }
    }
    ranks
}

/// 照 [`run`] 的先后排一遍，大约几秒跑完
pub fn forecast(jobs: &[Arc<Job>], slots: usize) -> f64 {
    let ranks = ranks(jobs);
    let mut end: Vec<Option<f64>> = vec![None; jobs.len()];
    let mut now = 0.0;
    loop {
        let done = |i: usize| end[i].is_some_and(|e| e <= now);
        // 测试机上的不占位置；后备照测试机上跑成了算：不用跑
        let free = |i: usize| jobs[i].away() || jobs[i].standby;
        let busy = (0..jobs.len()).filter(|i| !free(*i) && end[*i].is_some_and(|e| e > now)).count();
        let ready = (0..jobs.len()).filter(|i| end[*i].is_none() && jobs[*i].needs.iter().all(|n| done(*n)));
        let (away, mut ready): (Vec<usize>, Vec<usize>) = ready.partition(|i| free(*i));
        ready.sort_by(|a, b| ranks[*b].total_cmp(&ranks[*a]));
        ready.truncate(slots.saturating_sub(busy));
        let instant = away.iter().any(|i| jobs[*i].standby);
        for i in away {
            end[i] = Some(now + if jobs[i].standby { 0.0 } else { jobs[i].secs });
        }
        for i in ready {
            end[i] = Some(now + jobs[i].secs);
        }
        if instant {
            continue;
        }
        // 到下一样跑完的时候
        match end.iter().flatten().filter(|e| **e > now).min_by(|a, b| a.total_cmp(b)) {
            Some(next) => now = *next,
            None => return now,
        }
    }
}

/// 等它跑完。到了时限、要停下时先 TERM（它自己收尾，等 grace），再杀；给出退出码和说明
fn wait(world: &World, child: &mut Child, limit: Duration, grace: Duration) -> (Option<Exit>, Option<&'static str>) {
    let end = Instant::now() + limit;
    loop {
        match child.wait_timeout(Duration::from_millis(100)) {
            Ok(Some(exit)) => return (Some(exit), None),
            Ok(None) => {}
            Err(_) => return (None, Some("等不到它的退出码")),
        }
        let stopping = world.stop.load(Ordering::SeqCst);
        if stopping || Instant::now() > end {
            let _ = child.signal_group(libc::SIGTERM);
            let _ = child.wait_timeout(grace);
            let exit = child.stop().ok();
            return (exit, Some(if stopping { "停下了" } else { "跑了太久，停掉了" }));
        }
    }
}

/// 跑一节：复制沙箱，起 regress.sh 只跑这一节，等它留在后台的进程收尾。给出（它打的、过了几条、没过几条）
/// 平常要 secs 秒的一节最多跑多久
fn sect_limit(secs: f64) -> Duration {
    SECT_FLOOR.max(Duration::from_secs_f64(secs.max(0.0) * SECT_TIMES))
}

fn sect(world: &World, at: usize, id: usize, tx: &Sender<Msg>, limit: Duration) -> (String, usize, usize) {
    let name = world.sects[at].name.as_str();
    match try_sect(world, at, id, tx, limit) {
        Ok(got) => got,
        Err(e) => (format!("FAIL  {name} 这一节没跑成：{e}\n"), 0, 1),
    }
}

fn try_sect(world: &World, at: usize, id: usize, tx: &Sender<Msg>, limit: Duration) -> io::Result<(String, usize, usize)> {
    let sect = &world.sects[at];
    let from = sect.after.unwrap_or(world.sects.len());
    let source = world.boxes()[from].as_ref().map(|b| b.path().to_path_buf());
    let copied = || drop(tx.send(Msg::Copied(id)));
    let (Some(source), true) = (source, world.state(sect.after).join("vars").exists()) else {
        copied();
        let up = sect.after.map_or("刚建好的沙箱", |i| world.sects[i].name.as_str());
        return Err(io::Error::other(format!("它接着的 {up} 没跑完")));
    };
    let dir = TempDir::new("cca-test.");
    let names = copy::Names::new(&source, &dir)?;
    let made = copy::tree(&source, &dir, &names).and_then(|()| {
        let (old, new) = (world.state(sect.after), world.state(Some(at)).join("in"));
        std::fs::create_dir_all(&new)?;
        ["vars", "fns"].iter().try_for_each(|f| copy::file(&old.join(f), &new.join(f), &names))
    });
    copied();
    made?;
    if world.cov {
        record::mark(&dir)?;
    }

    let log = world.run.join("logs").join(format!("{}.log", sect.name));
    let file = File::create(&log)?;
    let mut cmd = Cmd::new("/bin/bash");
    cmd.arg(&world.script).env_inherit().session(Session::New).stdout(file.try_clone()?).stderr(file);
    cmd.env("CCA_SECT", &sect.name).env("CCA_SECT_BOX", dir.path()).env("CCA_SECT_RUN", &world.run);
    cmd.env("CCA_HELPER", &world.helper).env("CCA_TEST_BIN", &world.tool).env("CCA_SUITE_BIN", &world.suite);
    if world.timing {
        cmd.env("TIMING", world.run.join("timing").join(&sect.name));
    }
    let mut child = cmd.spawn()?;
    let (exit, why) = wait(world, &mut child, limit, Duration::from_secs(5));
    // 还在它那个进程组里的（放到后台没收的 sleep 这些）：它一完就没人管了
    // SAFETY: 进程组号是刚退出的那个进程的；组里没有进程了就是 ESRCH
    unsafe { libc::kill(-child.pid(), libc::SIGTERM) };
    let left = sweep(&dir, if why.is_some() { Duration::ZERO } else { SETTLE });

    let mut text = String::from_utf8_lossy(&fsx::read(&log)).into_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let counts = fsx::try_read_text(world.run.join("sect").join(&sect.name)).unwrap_or_default();
    let mut counts = counts.split_whitespace().map(|n| n.parse::<usize>().ok());
    let (pass, mut fail) = match (counts.next().flatten(), counts.next().flatten()) {
        (Some(pass), Some(fail)) => (pass, fail),
        _ => {
            let exit = exit.map_or("没有退出码".to_string(), |e| e.to_string());
            text.push_str(&format!("FAIL  {} 这一节没跑完（{}）\n", sect.name, why.map_or(exit, str::to_string)));
            let seen = |word: &str| text.lines().filter(|l| l.starts_with(word)).count();
            (seen("PASS  "), seen("FAIL  "))
        }
    };
    fail += trapped(&dir, &mut text);
    for (pid, command) in left {
        text.push_str(&format!("      （留在后台、停掉了：{pid} {command}）\n"));
    }
    if fsx::keep() {
        text.push_str(&format!("      （沙箱留着：{}）\n", dir.display()));
    }
    if world.cov {
        record::take(&dir, &world.run, &sect.name)?;
    }
    world.boxes()[at] = Some(dir);
    Ok((text, pass, fail))
}

/// 哪一节都不该有的两样：断言里求值器不认识的写法（记在沙箱旁边的 .trap 里：取反的断言遇到它会悄悄通过），有人调了 Python。
/// 有就是没过，接在 text 后面；看完清掉（接着它跑的那几节不再报一遍）
fn trapped(dir: &Path, text: &mut String) -> usize {
    let trap = PathBuf::from(format!("{}.trap", dir.display()));
    let mut bad = 0;
    for (file, what) in [
        (&trap, "断言里有求值器不认识的写法（cca-test 的退出码 2）"),
        (&dir.join("python3.log"), "有人调了 Python（沙箱的 PATH 最前面是一个记账的假 python3）"),
    ] {
        let said = fsx::try_read_text(file).unwrap_or_default();
        if !said.trim().is_empty() {
            bad += 1;
            text.push_str(&format!("FAIL  {what}\n"));
            said.lines().for_each(|l| text.push_str(&format!("      | {l}\n")));
            let _ = File::create(file);
        }
    }
    let _ = std::fs::remove_file(&trap);
    if !dir.join("bin/python3").exists() {
        bad += 1;
        text.push_str("FAIL  沙箱里记账的假 python3 没了\n");
    }
    bad
}

/// 命令行或者环境里带着这个沙箱的路径的进程：（进程号，命令行）
fn strays(dir: &Path) -> Vec<(i32, String)> {
    let marker = dir.display().to_string();
    let list = |env: bool| {
        let mut ps = Cmd::new("/bin/ps");
        ps.args(if env { &["-axwwE"][..] } else { &["-axww"] }).args(["-o", "pid=,command="]).stderr(Stdio::Null);
        let out = ps.timeout(Duration::from_secs(20)).output().map(|o| o.out()).unwrap_or_default();
        out.lines()
            .filter_map(|l| l.trim_start().split_once(' ').map(|(pid, c)| (pid.parse().unwrap_or(0), c.trim().to_string())))
            .collect::<Vec<(i32, String)>>()
    };
    let found: Vec<i32> = list(true).into_iter().filter(|(pid, c)| *pid > 0 && c.contains(&marker)).map(|(pid, _)| pid).collect();
    if found.is_empty() {
        return Vec::new();
    }
    // 报的时候不带环境（里面什么都有）
    list(false).into_iter().filter(|(pid, _)| found.contains(pid)).collect()
}

/// 这一节留在后台的进程：等它们自己收尾（最多 patience），还在的停掉。给出停掉的那些
fn sweep(dir: &Path, patience: Duration) -> Vec<(i32, String)> {
    let end = Instant::now() + patience;
    let mut found = strays(dir);
    while !found.is_empty() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
        found = strays(dir);
    }
    let stopped: Vec<(i32, String)> = found.iter().map(|(pid, c)| (*pid, c.chars().take(200).collect())).collect();
    for signal in [libc::SIGTERM, libc::SIGKILL] {
        if found.is_empty() {
            break;
        }
        for (pid, _) in &found {
            // SAFETY: 发给刚才照路径找到的那个进程
            unsafe { libc::kill(*pid, signal) };
        }
        let end = Instant::now() + Duration::from_secs(2);
        while !found.is_empty() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
            found = strays(dir);
        }
    }
    stopped
}

/// suite 的一个模块（或者它的一部分）：结果、记录各写各的，unit 一节之前合起来（[`super::gather`]）
fn suite_cmd(world: &World, job: &Job, module: &str, cases: &[String]) -> Cmd {
    let dir = world.run.join("unit/parts").join(&job.name);
    let mut cmd = Cmd::new(&world.suite);
    cmd.args(["--jobs", "1", "--module", module]).args(cases.iter().map(|c| format!("{module}::{c}$")));
    cmd.arg("--results").arg(dir.join("results.tsv")).arg("--logs").arg(&dir).cwd(&world.repo);
    cmd
}

/// 交给测试机的几份：一行一份（名字<TAB>模块<TAB>用例 用例…）写进 `unit/<名字>.parts`，tests/box.sh 把结果放进 `unit/parts/`
fn box_cmd(world: &World, job: &Job, parts: &[Part]) -> Cmd {
    let unit = world.run.join("unit");
    let list = unit.join(format!("{}.parts", job.name));
    fsx::write(&list, parts.iter().map(|p| format!("{}\t{}\t{}\n", p.name, p.module, p.cases.join(" "))).collect::<String>());
    let mut cmd = Cmd::new("/bin/bash");
    cmd.arg(world.repo.join("tests/box.sh")).arg("suite").arg(unit.join("parts")).arg(list).cwd(&world.repo);
    cmd
}

/// 交给测试机的那一样：编不出来（Linux 的那一份）算一条没过（各份照样在这里跑一遍，见 Job::standby）
fn far(world: &World, job: &Job, parts: &[Part]) -> (String, usize, usize) {
    let (text, pass, _) = unit(world, job, box_cmd(world, job, parts));
    let rc = fsx::try_read_text(world.run.join("unit").join(format!("{}.rc", job.name))).unwrap_or_default();
    let fail = usize::from(rc.trim() == "3");
    (text, pass, fail)
}

/// 单元测试、suite 的一份：不是一节，没有沙箱。没过的由 unit 一节报，这里只说一句过没过
fn unit(world: &World, job: &Job, cmd: Cmd) -> (String, usize, usize) {
    (try_unit(world, job, cmd).unwrap_or_else(|e| format!("没跑成：{e}")), 0, 0)
}

fn try_unit(world: &World, job: &Job, mut cmd: Cmd) -> io::Result<String> {
    let dir = world.run.join("unit");
    if let Kind::Suite { .. } = job.kind {
        std::fs::create_dir_all(dir.join("parts").join(&job.name))?;
    }
    let file = File::create(dir.join(format!("{}.log", job.name)))?;
    // Homebrew 放在前面（和 regress.sh 的 run 一样）：PATH 里 /usr/bin 在前的终端会先找到 macOS 自带的 LibreSSL，
    // acme 的 x509 -ext、-req -inform DER 它都不认，ios_kit 也过不了
    let path = std::env::var("PATH").unwrap_or_default();
    cmd.env_inherit().env("PATH", format!("/opt/homebrew/bin:{path}")).session(Session::New);
    cmd.env("CCA_HELPER", &world.helper).env("CCA_TEST_BIN", &world.tool).env("CCA_REPO", &world.repo);
    // 记录的时候它的临时目录单独一个（名字短：里面的套接字路径不能太长）
    let own = world.cov.then(|| TempDir::new("c"));
    if let Some(own) = &own {
        record::mark(own)?;
        cmd.env("CCA_SUITE_TMP", own.path());
    }
    let mut child = cmd.stdout(file.try_clone()?).stderr(file).spawn()?;
    let (exit, why) = wait(world, &mut child, UNIT_LIMIT, Duration::from_secs(45));
    if let Some(own) = &own {
        record::take(own, &world.run, &job.name)?;
    }
    let code = exit.map_or(255, |e| e.shell());
    fsx::write(dir.join(format!("{}.rc", job.name)), format!("{code}\n"));
    Ok(match (code, why, job.away()) {
        (_, Some(why), _) => why.to_string(),
        (0, None, true) => "测试机上跑完了（过没过由 unit 一节一个模块一行报）".to_string(),
        (3, None, true) => format!("FAIL  测试机上编不出来（Linux 的那一份）：交给它的改在这里跑{}", said(world, job, 20)),
        (n, None, true) => format!("测试机上没跑成（退出码 {n}）：交给它的改在这里跑{}", said(world, job, 8)),
        (0, None, false) => "过了".to_string(),
        (n, None, false) => format!("没过（退出码 {n}）"),
    })
}

/// 一样最后说的几行（缩进，接在一句话后面；这一次的目录用完就删，所以照抄出来）
fn said(world: &World, job: &Job, n: usize) -> String {
    let log = fsx::try_read_text(world.run.join("unit").join(format!("{}.log", job.name))).unwrap_or_default();
    let lines: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].iter().map(|l| format!("\n    {l}")).collect()
}

/// 屏幕上一段：写不进去（对面关了）不算错
pub fn say(text: &str) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    if !text.ends_with('\n') {
        let _ = out.write_all(b"\n");
    }
    let _ = out.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(name: &str, needs: &[usize], secs: f64) -> Arc<Job> {
        let kind = Kind::Plain { argv: Vec::new(), cwd: PathBuf::new() };
        Arc::new(Job { name: name.to_string(), kind, needs: needs.to_vec(), secs, standby: false })
    }

    #[test]
    fn a_section_gets_a_few_times_its_usual_time() {
        assert_eq!(sect_limit(10.0), SECT_FLOOR, "短的：至少这么久");
        assert_eq!(sect_limit(108.0), Duration::from_secs(432));
        assert_eq!(sect_limit(f64::NAN), SECT_FLOOR);
    }

    #[test]
    fn the_longest_string_comes_first() {
        let jobs = [job("a", &[], 1.0), job("b", &[0], 2.0), job("c", &[0], 10.0), job("d", &[1, 2], 3.0), job("e", &[], 9.0)];
        assert_eq!(ranks(&jobs), [14.0, 5.0, 13.0, 3.0, 9.0]);
        // 一次一样：都加起来；两样以上：a、c、d 一串最长，别的陪着它跑完
        assert_eq!([1, 2, 9].map(|slots| forecast(&jobs, slots)), [25.0, 14.0, 14.0]);
        assert_eq!(forecast(&[], 2), 0.0);
        // 测试机上的不占位置：一个位置时它和这里的同时跑
        let far = Arc::new(Job {
            name: "box".to_string(),
            kind: Kind::Box { parts: Vec::new() },
            needs: Vec::new(),
            secs: 30.0,
            standby: false,
        });
        assert_eq!(forecast(&[job("a", &[], 10.0), job("b", &[], 10.0), far.clone()], 1), 30.0);
        assert_eq!(forecast(&[job("a", &[], 20.0), far.clone(), job("c", &[0, 1], 5.0)], 1), 35.0);
        // 后备照测试机上跑成了算：不占时间、不占位置，等着它们的照样排得上
        let spare =
            |name: &str| Arc::new(Job { standby: true, ..Arc::into_inner(job(name, &[1], 50.0)).expect("只有这一份") });
        let jobs = [job("a", &[], 10.0), far, spare("s1"), spare("s2"), job("unit", &[0, 1, 2, 3], 1.0)];
        assert_eq!(forecast(&jobs, 1), 31.0);
        assert_eq!(standing_in(&jobs, 1), [2, 3]);
        assert!(standing_in(&jobs, 0).is_empty());
    }

    #[test]
    fn processes_of_a_sandbox_are_found_by_path() {
        let dir = TempDir::new("cca-regress-unit-");
        assert!(strays(&dir).is_empty());
        let mut named = Cmd::new("/bin/sh").args(["-c", "sleep 30; :", dir.to_str().unwrap()]).spawn().unwrap();
        let found = strays(&dir);
        assert!(found.iter().any(|(pid, _)| *pid == named.pid()), "{found:?}");
        let stopped = sweep(&dir, Duration::ZERO);
        assert!(stopped.iter().any(|(pid, _)| *pid == named.pid()), "{stopped:?}");
        assert!(named.wait_timeout(Duration::from_secs(5)).unwrap().is_some() && strays(&dir).is_empty());
    }
}
