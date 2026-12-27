//! 客户端更新的单元测试。
//!
//! 黑盒测试（经子命令走）够不着的路在这里：检查、下载、暂存、安装要经 `/usr/bin/curl`（真的会联网）、`codesign` /
//! `spctl`（假的 App 过不了），原来的 Python 单元测试（tests/client_updates.py）是把 `cu_run`、`cu_host`、`cu_download` 换成假的
//! 来走这些路的。这里照样：这三个函数（还有改名、删目录、睡眠）在测试里先问一声这条线程上装的钩子（`Hooks`），HOME、CCA_HOME、
//! 环境变量也换成这条线程自己的一套（`World`），整条路就能在一个进程里、各在各的临时目录里走。
//!
//! 期望值不是照着代码推的：移植时拿原来的 Python（cca 里的 PY_SRC）把同一批输入、同一批场景跑了一遍，
//! 结果记在 tests/vectors/src_clients.json 里（生成它的脚本已经删了，有意改了行为就直接改这份数据）——
//! - 一个个函数：地址规则、版本号比大小、版本列表、解压、进程列表……（`check_functions`、`check_extract`）；
//! - 整条路的场景（`check_scenarios`）：每一步的输出、退出码、起了哪些命令、跑完以后的文件。那份单元测试
//!   的每一项检查在生成时对 Python 的结果先核对过一遍，这里逐个场景重放，要求每一步都和记下来的一样。
//!
//! 这几组都在 `like_python` 一个测试里按顺序做，不是各占一个测试：`cargo test` 同时跑的测试数是有上限的（CPU 的核数），几个
//! 要跑一两秒的测试各占一个名额时，排在后面的测试要等名额——`cmd::login::sys::tests::socket_waits_like_settimeout` 就会时好时坏
//! （它的 socketpair 没设 FD_CLOEXEC，等名额等晚了的别的测试这时起的子进程把另一头带走了，对方“关了”却等不到 EOF；不带这个模块、
//! `--test-threads=8` 时它每次都坏）。那边修了以后可以拆回各自一个测试。

use super::pyv::*;
use super::*;
use crate::core::model::acct_id;
use crate::core::tool::{claude, codex, Tool};
use crate::py::obj::{Dict, List, V};
use crate::py::proc::Done;
use crate::py::xml::test_blob;
use crate::py::{json, num, R};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::os::unix::fs::PermissionsExt;
use std::rc::Rc;

// --- 钩子：换掉起命令、下载这几样（原来的测试里是把模块里的函数换掉） -----------------------------------------------------

/// 这条线程上的假 HOME、假环境变量
#[derive(Clone, Default)]
pub struct World {
    pub home: String,
    pub cca_home: String,
    pub env: HashMap<String, String>,
}

type RunHook = Rc<dyn Fn(&[String], &str, f64, Option<&[(String, String)]>) -> R<Done>>;
type DownloadHook = Rc<dyn Fn(&str, &str, &str, bool) -> R<Option<String>>>;
type RenameHook = Rc<dyn Fn(&str, &str) -> R<()>>;
type RmtreeHook = Rc<dyn Fn(&str) -> Option<std::io::Result<()>>>;
/// (地址, 写好了请求的文件, 回应写到哪)
type PostHook = Rc<dyn Fn(&str, &str, &str) -> R<()>>;

#[derive(Default)]
struct Hooks {
    run: Option<RunHook>,
    download: Option<DownloadHook>,
    post: Option<PostHook>,
    host: Option<(String, String)>,
    rename: Option<RenameHook>,
    rmtree: Option<RmtreeHook>,
    /// 不许算摘要 / 不许解压（调到就是测试失败）
    forbid_hash: bool,
    forbid_extract: bool,
    /// 睡眠不真的睡，记下睡了几秒
    slept: Option<Vec<f64>>,
    /// 这几个进程号是这台 Mac 上别的用户的
    others: Vec<String>,
}

thread_local! {
    static WORLD: RefCell<Option<World>> = const { RefCell::new(None) };
    static HOOKS: RefCell<Hooks> = RefCell::new(Hooks::default());
    /// 改名的钩子正在跑（它里面做真的改名时不再问钩子）
    static RENAMING: RefCell<bool> = const { RefCell::new(false) };
}

thread_local! {
    /// 重放冻结的场景时只有原来那四种客户端（见 cu_clients）
    static LEGACY_FOUR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn legacy_four() -> bool {
    LEGACY_FOUR.with(|c| c.get())
}

pub fn world() -> Option<World> {
    WORLD.with(|w| w.borrow().clone())
}

/// `with Lock():` 在测试的世界里：这条线程自己的 CCA_HOME 下的 sync.lock
pub fn world_lock(w: &World) -> R<std::fs::File> {
    use std::os::fd::AsRawFd;
    crate::py::fs::makedirs(&w.cca_home)?;
    let file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(path::join(&w.cca_home, "sync.lock"))?;
    // SAFETY: file 开着，fd 有效
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(file)
}

pub fn on_run(args: &[String], folder: &str, timeout: f64, env: Option<&[(String, String)]>) -> Option<R<Done>> {
    let hook = HOOKS.with(|h| h.borrow().run.clone())?;
    Some(hook(args, folder, timeout, env))
}

pub fn on_download(
    url: &str,
    destination: &str,
    folder: &str,
    package: bool,
    _expected_size: Option<&V>,
    _empty: &[&str],
) -> Option<R<Option<String>>> {
    let hook = HOOKS.with(|h| h.borrow().download.clone())?;
    Some(hook(url, destination, folder, package))
}

pub fn on_post(url: &str, request: &str, destination: &str, _folder: &str) -> Option<R<()>> {
    let hook = HOOKS.with(|h| h.borrow().post.clone())?;
    Some(hook(url, request, destination))
}

pub fn on_host() -> Option<(String, String)> {
    HOOKS.with(|h| h.borrow().host.clone())
}

pub fn on_rename(source: &str, destination: &str) -> Option<R<()>> {
    if RENAMING.with(|r| *r.borrow()) {
        return None;
    }
    let hook = HOOKS.with(|h| h.borrow().rename.clone())?;
    RENAMING.with(|r| *r.borrow_mut() = true);
    let out = hook(source, destination);
    RENAMING.with(|r| *r.borrow_mut() = false);
    Some(out)
}

pub fn on_rmtree(work: &str) -> Option<std::io::Result<()>> {
    let hook = HOOKS.with(|h| h.borrow().rmtree.clone())?;
    hook(work)
}

pub fn on_hash(path: &str) {
    if HOOKS.with(|h| h.borrow().forbid_hash) {
        panic!("这里不该算摘要：{path}");
    }
}

pub fn on_extract(archive: &str) {
    if HOOKS.with(|h| h.borrow().forbid_extract) {
        panic!("这里不该解压：{archive}");
    }
}

/// 进程号是假的，总是照这里的说（不去问真的系统）
pub fn on_other_user(pid: &str) -> Option<bool> {
    Some(HOOKS.with(|h| h.borrow().others.iter().any(|p| p == pid)))
}

pub fn on_sleep(secs: f64) -> bool {
    HOOKS.with(|h| match h.borrow_mut().slept.as_mut() {
        Some(slept) => {
            slept.push(secs);
            true
        }
        None => false,
    })
}

/// 测试结束（哪怕是 panic）把这条线程上的钩子、假世界收掉
struct Reset;

impl Drop for Reset {
    fn drop(&mut self) {
        WORLD.with(|w| *w.borrow_mut() = None);
        HOOKS.with(|h| *h.borrow_mut() = Hooks::default());
        set_cu(&CU_CODEX);
        CU_BUDGET.with(|b| b.set(None));
    }
}

// --- 对照数据 ------------------------------------------------------------------------------------------------------------

fn vectors() -> Dict {
    json::loads(include_str!("../../../tests/vectors/src_clients.json")).expect("对照数据是 JSON").as_dict().expect("是个对象")
}

fn stdlib_vectors() -> Dict {
    json::loads(include_str!("../../../tests/vectors/clients.json")).expect("对照数据是 JSON").as_dict().expect("是个对象")
}

fn client(id: &str) -> &'static Client {
    CU_CLIENTS.iter().copied().find(|c| c.id == id).unwrap_or_else(|| panic!("没有这种客户端：{id}"))
}

/// 一次调用的结果写成对照数据里的样子：`{"ok": …}`、`{"cu": [status, message]}`、`{"err": 异常类}`
fn outcome(r: R<V>) -> Dict {
    match r {
        Ok(v) => dict! { "ok" => v },
        Err(e) => match cu_parts(&e) {
            Some((status, message)) => dict! { "cu" => crate::list![status, message] },
            None => dict! { "err" => class_of(&e) },
        },
    }
}

/// 出的错是 Python 的哪一类异常（`type(e).__name__`）
fn class_of(e: &Fail) -> String {
    match e {
        Fail::Os(_) => "OSError".into(),
        Fail::Value(_) => "ValueError".into(),
        Fail::Other("zlib.error", _) => "error".into(), // 那个类在 zlib 模块里就叫 error
        Fail::Other(class, _) => class.to_string(),
        Fail::Die(_) | Fail::Exit(_) => "SystemExit".into(),
    }
}

/// 两边的结果一样吗：`ok` 的值照 JSON 写出来逐字比（连键的先后）；出错的比类别，OSError 的各个子类算一类
fn same_outcome(got: &Dict, want: &Dict) -> bool {
    let os = ["OSError", "FileNotFoundError", "FileExistsError", "NotADirectoryError", "IsADirectoryError", "PermissionError"];
    match (got.get("err"), want.get("err")) {
        (Some(g), Some(w)) => {
            let (g, w) = (g.py_str(), w.py_str());
            g == w
                || (os.contains(&g.as_str()) && os.contains(&w.as_str()))
                || (g == "ValueError" && matches!(w.as_str(), "UnicodeDecodeError" | "JSONDecodeError"))
        }
        (None, None) => {
            let show = |d: &Dict| json::dumps(&V::Dict(dict! { "ok" => d.get("ok"), "cu" => d.get("cu") }), json::LINE);
            show(got) == show(want)
        }
        _ => false,
    }
}

fn show(d: &Dict) -> String {
    json::dumps(&V::Dict(d.clone()), json::LINE)
}

fn versions(v: Vec<PyInt>) -> V {
    V::List(List::from_vec(v.iter().map(|n| V::from(n.to_decimal())).collect()))
}

/// 一个临时目录（realpath 过的），用完删掉
struct Temp(String);

impl Temp {
    fn new(tag: &str) -> Temp {
        let base = path::realpath(&crate::py::fs::gettempdir());
        let dir = TemporaryDirectory::new(&format!("cca-clients-{tag}-"), &base).expect("建临时目录");
        let name = dir.name.clone();
        std::mem::forget(dir);
        Temp(name)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = crate::py::shutil::rmtree(&self.0);
    }
}

/// 一个个函数：同样的输入，结果和 Python 的一样
fn check_functions(v: &Dict, wrong: &mut Vec<String>) {
    let _reset = Reset;
    let mut check = |what: String, got: &Dict, want: &Dict| {
        if !same_outcome(got, want) {
            wrong.push(format!("{what}\n   python: {}\n   rust:   {}", show(want), show(got)));
        }
    };
    let rows = |k: &str| -> Vec<List> {
        v.list(k)
            .unwrap_or_else(|| panic!("对照数据里没有 {k}"))
            .items()
            .iter()
            .map(|r| r.as_list().expect("一行是个列表"))
            .collect()
    };

    // 地址规则：四种客户端各自认哪些地址
    for row in rows("url") {
        let (id, url, package) = (row.at(0).py_str(), row.at(1), row.at(2).truthy());
        set_cu(client(&id));
        check(
            format!("cu_url {id} package={package} {}", url.py_repr()),
            &outcome(cu_url_v(&url, package).map(V::from)),
            &row.at(3).as_dict().unwrap(),
        );
    }
    // 版本号、构建号
    for row in rows("version") {
        check(
            format!("cu_version {}", row.at(0).py_repr()),
            &outcome(cu_version(&row.at(0)).map(versions)),
            &row.at(1).as_dict().unwrap(),
        );
    }
    for row in rows("build") {
        check(
            format!("cu_build {}", row.at(0).py_repr()),
            &outcome(cu_build(&row.at(0)).map(versions)),
            &row.at(1).as_dict().unwrap(),
        );
    }
    for row in rows("build_order") {
        let (a, b) = (row.at(0), row.at(1));
        let got = (|| -> R<V> {
            let (x, y) = (cu_build(&a)?, cu_build(&b)?);
            Ok(V::List(crate::list![x <= y, x < y, x > y]))
        })();
        check(format!("cu_build {} <=> {}", a.py_repr(), b.py_repr()), &outcome(got), &row.at(2).as_dict().unwrap());
    }
    // 版本列表
    set_cu(&CU_CODEX);
    for row in rows("feed") {
        let (name, data, arch, system) = (row.at(0).py_str(), test_blob(&row.at(1)), row.at(2).py_str(), row.at(3).py_str());
        let got = outcome(cu_parse_feed_for_test(&data, &arch, &system));
        if name == "utf16-with-doctype" {
            // 有意不一样（见 py/xml.rs）：UTF-16 写的版本列表里的 DOCTYPE，原来的检查看不出来、expat 也收；这里的解析器不收
            assert_eq!(show(&got), r#"{"cu": ["error", "无法读取官方版本列表"]}"#);
            continue;
        }
        check(format!("cu_parse_feed {name} {arch} {system}"), &got, &row.at(4).as_dict().unwrap());
    }
    set_cu(&CU_CLAUDE);
    for row in rows("squirrel") {
        let (name, data, arch) = (row.at(0).py_str(), test_blob(&row.at(1)), row.at(2).py_str());
        check(
            format!("cu_parse_squirrel {name} {arch}"),
            &outcome(feed::cu_parse_squirrel(&data, &arch).map(V::Dict)),
            &row.at(3).as_dict().unwrap(),
        );
    }
    set_cu(&CU_CLAUDE_CLI);
    for row in rows("cli_latest") {
        let data = test_blob(&row.at(0));
        check(
            format!("cu_cli_latest {:?}", String::from_utf8_lossy(&data)),
            &outcome(feed::cu_cli_latest(&data).map(V::from)),
            &row.at(1).as_dict().unwrap(),
        );
    }
    // 三个手写的判断（原来是带前瞻、后顾或者拼出来的正则）
    for row in rows("version_search") {
        let text = row.at(0).py_str();
        assert_eq!(V::from(cli::version_in(&text)).py_repr(), row.at(1).py_repr(), "version_in {text:?}");
    }
    for row in rows("ps_line") {
        let line = row.at(0).py_str();
        let got = install::ps_line(&line).map(|(pid, rest)| crate::list![pid, rest]);
        assert_eq!(V::from(got).py_repr(), row.at(1).py_repr(), "ps_line {line:?}");
    }
    for row in rows("path_in_command") {
        let (p, command) = (row.at(0).py_str(), row.at(1).py_str());
        assert_eq!(install::path_in_command(&p, &command), row.at(2).truthy(), "path_in_command {p:?} {command:?}");
    }
    for row in rows("environment") {
        let got =
            List::from_vec(cu_environment(&row.at(0).py_str()).into_iter().map(|(k, v)| V::List(crate::list![k, v])).collect());
        assert_eq!(V::List(got).py_repr(), row.at(1).py_repr());
    }
    // 进程列表：两次 ps 的输出是对照数据里给的
    for row in rows("processes") {
        let (name, id, command, comm) =
            (row.at(0).py_str(), row.at(1).py_str(), test_blob(&row.at(2)), (!row.at(3).is_none()).then(|| test_blob(&row.at(3))));
        let (paths, want) = (row.at(4).as_list().unwrap().items(), row.at(5).as_dict().unwrap());
        set_cu(client(&id));
        let calls = Rc::new(RefCell::new(Vec::new()));
        let seen = calls.clone();
        HOOKS.with(|h| {
            h.borrow_mut().run =
                Some(Rc::new(move |args: &[String], folder: &str, timeout: f64, _env: Option<&[(String, String)]>| {
                    seen.borrow_mut().push(V::List(crate::list![crate::py::obj::str_list(args), folder, timeout]));
                    let stdout = match (&comm, args.last().map(String::as_str)) {
                        (Some(comm), Some("pid=,comm=")) => comm.clone(),
                        _ => command.clone(),
                    };
                    Ok(Done { rc: 0, stdout, stderr: Vec::new() })
                }))
        });
        let got = outcome(install::cu_no_processes(&paths).map(|()| V::None));
        check(format!("cu_no_processes {name}"), &got, &want);
        assert!(
            V::List(List::from_vec(calls.borrow().clone())).py_eq(&want.at("calls")),
            "cu_no_processes {name} 起的命令：{:?}",
            calls.borrow()
        );
    }
    set_cu(&CU_CODEX);
    for row in rows("processes_rc") {
        let rcs: Vec<i64> = row.at(0).as_list().unwrap().items().iter().map(|n| n.as_int().unwrap()).collect();
        let left = Rc::new(RefCell::new(rcs.clone()));
        HOOKS.with(|h| {
            h.borrow_mut().run = Some(Rc::new(move |_: &[String], _: &str, _: f64, _: Option<&[(String, String)]>| {
                Ok(Done { rc: left.borrow_mut().remove(0) as i32, stdout: b"1 x\n".to_vec(), stderr: Vec::new() })
            }))
        });
        check(
            format!("cu_no_processes rc={rcs:?}"),
            &outcome(install::cu_no_processes(&[V::from("/Applications/ChatGPT.app")]).map(|()| V::None)),
            &row.at(1).as_dict().unwrap(),
        );
    }
    HOOKS.with(|h| h.borrow_mut().run = None);
}

fn cu_parse_feed_for_test(data: &[u8], arch: &str, system: &str) -> R<V> {
    feed::cu_parse_feed(data, arch, system).map(V::Dict)
}

/// 目录里现在的样子：{相对路径: `dir 权限` / `link -> 指向` / `file 权限 摘要`}
fn listing(folder: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut stack = vec![folder.to_string()];
    while let Some(dir) = stack.pop() {
        for name in crate::py::shutil::listdir(&dir).expect("列目录") {
            let p = path::join(&dir, &name);
            let st = std::fs::symlink_metadata(&p).expect("lstat");
            let rel = p[folder.len() + 1..].to_string();
            if st.file_type().is_symlink() {
                out.insert(rel, format!("link -> {}", std::fs::read_link(&p).unwrap().to_string_lossy()));
            } else if st.is_dir() {
                out.insert(rel, format!("dir {:o}", st.permissions().mode() & 0o777));
                stack.push(p);
            } else {
                out.insert(
                    rel,
                    format!(
                        "file {:o} {}",
                        st.permissions().mode() & 0o7777,
                        crate::py::hash::sha256_hex(std::fs::read(&p).unwrap())
                    ),
                );
            }
        }
    }
    out
}

/// 解压：同一批压缩包，收不收、解出来什么（名字、权限、链接）和 Python 的一样
fn check_extract(v: &Dict, wrong: &mut Vec<String>) {
    let _reset = Reset;
    // 建目录的权限要过 umask：对照数据是在 022 下生成的。别的 umask 下目录的权限不比
    let temp = Temp::new("extract");
    let probe = path::join(&temp.0, "probe");
    std::fs::create_dir(&probe).unwrap();
    let umask_022 = std::fs::metadata(&probe).unwrap().permissions().mode() & 0o777 == 0o755;
    let rows = v.list("extract").unwrap().items();
    assert!(rows.len() >= 60);
    for (i, row) in rows.iter().enumerate() {
        let row = row.as_list().unwrap();
        let (name, id, want) = (row.at(0).py_str(), row.at(1).py_str(), row.at(3).as_dict().unwrap());
        let data = if row.at(2).is_none() { too_many_entries() } else { test_blob(&row.at(2)) };
        let (archive, folder) = (path::join(&temp.0, &format!("{i}.zip")), path::join(&temp.0, &format!("out-{i}")));
        std::fs::write(&archive, data).unwrap();
        std::fs::create_dir(&folder).unwrap();
        set_cu(client(&id));
        let got = outcome(extract::cu_extract(&archive, &folder).map(|app| V::from(&app[folder.len() + 1..])));
        if !same_outcome(&got, &want) {
            wrong.push(format!("cu_extract {name}\n   python: {}\n   rust:   {}", show(&want), show(&got)));
            continue;
        }
        if let V::Dict(tree) = row.at(4) {
            let want_tree: BTreeMap<String, String> = tree.items().into_iter().map(|(k, v)| (k.to_string(), v.py_str())).collect();
            let mut got_tree = listing(&folder);
            if !umask_022 {
                got_tree.retain(|_, v| !v.starts_with("dir "));
            }
            let want_tree: BTreeMap<String, String> =
                want_tree.into_iter().filter(|(_, v)| umask_022 || !v.starts_with("dir ")).collect();
            if got_tree != want_tree {
                wrong.push(format!("cu_extract {name} 解出来的东西\n   python: {want_tree:?}\n   rust:   {got_tree:?}"));
            }
        }
    }
}

/// 100001 个条目的压缩包（对照数据里不存：太大。和生成脚本造的是同一个东西，只是这里手拼）
fn too_many_entries() -> Vec<u8> {
    let (mut locals, mut central) = (Vec::new(), Vec::new());
    let n = 100001u32;
    for i in 0..n {
        let name = format!("ChatGPT.app/f{i}");
        let offset = locals.len() as u32;
        locals.extend_from_slice(b"PK\x03\x04");
        locals.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
        locals.extend_from_slice(&[0; 12]);
        locals.extend_from_slice(&(name.len() as u16).to_le_bytes());
        locals.extend_from_slice(&[0, 0]);
        locals.extend_from_slice(name.as_bytes());
        central.extend_from_slice(b"PK\x01\x02");
        central.extend_from_slice(&[20, 3, 20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
        central.extend_from_slice(&[0; 12]);
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&[0; 8]);
        central.extend_from_slice(&(0o100644u32 << 16).to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    // 条目数放不进 16 位：结束记录里写 0xFFFF，前面加 zip64 的两条记录
    let (cd_offset, cd_size) = (locals.len() as u64, central.len() as u64);
    let mut out = locals;
    out.extend_from_slice(&central);
    let zip64_at = out.len() as u64;
    out.extend_from_slice(b"PK\x06\x06");
    out.extend_from_slice(&44u64.to_le_bytes());
    out.extend_from_slice(&[45, 0, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    out.extend_from_slice(&(n as u64).to_le_bytes());
    out.extend_from_slice(&(n as u64).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(b"PK\x06\x07");
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&zip64_at.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&[0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]);
    out.extend_from_slice(&(cd_size as u32).to_le_bytes());
    out.extend_from_slice(&(cd_offset as u32).to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

/// `urljoin`：对照数据是真的 CPython 3.14 的 urllib.parse.urljoin 给的（名字查重用的 NFD + casefold 的测试在 casefold.rs 里）
fn check_urljoin(wrong: &mut Vec<String>) {
    let rows = stdlib_vectors().list("urljoin").unwrap().items();
    assert!(rows.len() > 60);
    for row in rows {
        let row = row.as_list().unwrap();
        let (base, url) = (row.at(0).py_str(), row.at(1).py_str());
        let got = outcome(urljoin::urljoin(&base, &url).map(V::from));
        if !same_outcome(&got, &row.at(2).as_dict().unwrap()) {
            wrong.push(format!("urljoin({base:?}, {url:?})\n   python: {}\n   rust:   {}", row.at(2).py_repr(), show(&got)));
        }
    }
}

#[test]
fn time_budget_stops_new_downloads() {
    // 这次检查的时限：剩下的不够 20 秒就说时间用完了、不再开新的，够的话一次最多等剩下的那么久；没设时限照要的给
    let _reset = Reset;
    set_cu(&CU_CLAUDE);
    CU_BUDGET.with(|b| b.set(Some(time() + 5.0)));
    assert_eq!(cu_parts(&cu_time(300).unwrap_err()), Some(("error", "这次检查的时间用完了，稍后会重新检查")));
    CU_BUDGET.with(|b| b.set(Some(time() + 100.0)));
    assert!((98..=100).contains(&cu_time(300).unwrap()));
    assert_eq!(cu_time(30).unwrap(), 30);
    CU_BUDGET.with(|b| b.set(Some(time() + 20.9)));
    assert_eq!(cu_time(300).unwrap(), 20);
    CU_BUDGET.with(|b| b.set(Some(time() + 19.9)));
    assert!(cu_time(300).is_err());
    CU_BUDGET.with(|b| b.set(None));
    assert_eq!(cu_time(300).unwrap(), 300);
}

#[test]
fn agy_cli_feed_and_method() {
    // agy：最新版本从安装脚本用的那份清单查，只认它的几个平台；装在 ~/.local/bin 的算官方安装器装的（agy update 自己换）
    let _reset = Reset;
    let temp = Temp::new("agy-cli");
    set_cu(&CU_AGY_CLI);
    let latest = CU_AGY_CLI.latest();
    assert!(latest.starts_with(&format!("https://{AGY_FEED_HOST}/manifests/")) && latest.ends_with(".json"), "{latest}");
    let ok = |u: &str| CU_AGY_CLI.url_ok(&urlsplit(u).unwrap(), false);
    assert!(ok(&latest) && ok(&format!("https://{AGY_FEED_HOST}/manifests/linux_amd64.json")));
    assert!(
        !ok(&format!("https://{AGY_FEED_HOST}/manifests/windows_amd64.json")) && !ok(&format!("https://{AGY_FEED_HOST}/download"))
    );
    assert!(!CU_AGY_CLI.url_ok(&urlsplit(&latest).unwrap(), true)); // 只查版本，不下载软件包
    let manifest = br#"{"version": "1.5.16", "url": "https://storage.googleapis.com/x/cli_mac_arm64.tar.gz", "sha512": "33f5"}"#;
    assert_eq!(feed::cu_cli_latest(manifest).unwrap(), "1.5.16");
    let home = path::join(&temp.0, "home");
    WORLD.with(|w| *w.borrow_mut() = Some(World { home: home.clone(), cca_home: path::join(&home, ".cca"), env: HashMap::new() }));
    let put = |rel: &str| {
        let p = path::join(&temp.0, rel);
        std::fs::create_dir_all(path::dirname(&p)).unwrap();
        std::fs::write(&p, b"#!/bin/sh\n").unwrap();
        p
    };
    assert_eq!(cli::cu_cli_method(&put("home/.local/bin/agy")), ("self", String::new()));
    assert_eq!(cli::cu_cli_method(&put("elsewhere/bin/agy")), ("other", String::new()));
    // 没有 npm 包：装在 node_modules 里也只说 agy update
    assert_eq!(CU_AGY_CLI.advice("npm", ""), "agy update");
    assert_eq!(CU_CODEX_CLI.advice("npm", ""), "npm install -g @openai/codex@latest");
    // 状态里在 codex-cli 后面；桌面 App 照三种工具的顺序在前面
    assert_eq!(
        cu_clients().iter().map(|c| c.id).collect::<Vec<_>>(),
        ["claude", "codex", "gemini", "cca-chromium", "claude-cli", "codex-cli", "agy-cli"]
    );
}

#[test]
fn target_is_found_by_bundle_id() {
    // cu_target 没被环境变量指定时翻 /Applications、~/Applications：黑盒测试不能走这条路（会翻到这台机器上真的 App），在临时目录里测
    let _reset = Reset;
    let temp = Temp::new("target");
    let plist = |bundle: &str| crate::py::plist::dumps_xml(&P::dict([("CFBundleIdentifier", P::from(bundle))])).unwrap();
    let put = |rel: &str, data: &[u8]| {
        let p = path::join(&temp.0, rel);
        std::fs::create_dir_all(path::dirname(&p)).unwrap();
        std::fs::write(p, data).unwrap();
    };
    let bases = [path::join(&temp.0, "sys"), path::join(&temp.0, "user")];
    set_cu(&CU_CODEX);
    assert_eq!(cu_target_in(&bases).unwrap(), "");
    put("user/Codex.app/Contents/Info.plist", &plist("com.openai.codex"));
    assert_eq!(cu_target_in(&bases).unwrap(), path::join(&bases[1], "Codex.app"));
    put("user/ChatGPT.app/Contents/Info.plist", &plist("com.openai.chat")); // 同名的别的 App：不认
    assert_eq!(cu_target_in(&bases).unwrap(), path::join(&bases[1], "Codex.app"));
    put("sys/ChatGPT.app/Contents/Info.plist", b"not a plist"); // 读不出来的跳过
    put("sys/Codex.app/Contents/Info.plist", &crate::py::plist::dumps_xml(&P::from(vec![P::from("x")])).unwrap()); // 最外面不是字典：跳过
    assert_eq!(cu_target_in(&bases).unwrap(), path::join(&bases[1], "Codex.app"));
    put("sys/ChatGPT.app/Contents/Info.plist", &plist("com.openai.codex")); // 系统的那个目录先看，ChatGPT.app 先于 Codex.app
    assert_eq!(cu_target_in(&bases).unwrap(), path::join(&bases[0], "ChatGPT.app"));
    set_cu(&CU_CLAUDE);
    assert_eq!(cu_target_in(&bases).unwrap(), "");
    put("user/Claude.app/Contents/Info.plist", &plist("com.anthropic.claudefordesktop"));
    assert_eq!(cu_target_in(&bases).unwrap(), path::join(&bases[1], "Claude.app"));
    // XML 写坏了的属性列表：原来是没人接的 ExpatError
    put("sys/Claude.app/Contents/Info.plist", b"<?xml version=\"1.0\"?><plist><dict><key>x</plist>");
    assert!(cu_target_in(&bases).unwrap_err().is("ExpatError"));
    set_cu(&CU_GEMINI);
    assert_eq!(cu_target_in(&bases).unwrap(), "");
    put("user/Gemini.app/Contents/Info.plist", &plist("com.google.GeminiMacOS.launcher")); // 菜单栏启动器的标识：不认
    assert_eq!(cu_target_in(&bases).unwrap(), "");
    put("user/Gemini.app/Contents/Info.plist", &plist("com.google.GeminiMacOS"));
    assert_eq!(cu_target_in(&bases).unwrap(), path::join(&bases[1], "Gemini.app"));
    // 终端工具没有名字可翻
    set_cu(&CU_CLAUDE_CLI);
    assert_eq!(cu_target_in(&bases).unwrap(), "");

    // 环境变量：CCA_CLIENT_… 设了就照它（空的就是没装），没设再看 CCA_…_APP（空的不算）
    let with_env = |pairs: &[(&str, &str)]| {
        let env = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        WORLD.with(|w| {
            *w.borrow_mut() = Some(World { home: path::join(&temp.0, "home"), cca_home: path::join(&temp.0, "home/.cca"), env })
        });
    };
    set_cu(&CU_CODEX);
    with_env(&[("CCA_CLIENT_CODEX_APP", "/a/ChatGPT.app"), ("CCA_CODEX_APP", "/b/ChatGPT.app")]);
    assert_eq!(cu_target().unwrap(), "/a/ChatGPT.app");
    with_env(&[("CCA_CLIENT_CODEX_APP", ""), ("CCA_CODEX_APP", "/b/ChatGPT.app")]);
    assert_eq!(cu_target().unwrap(), "");
    with_env(&[("CCA_CODEX_APP", "/b/ChatGPT.app")]);
    assert_eq!(cu_target().unwrap(), "/b/ChatGPT.app");
    set_cu(&CU_GEMINI);
    with_env(&[("CCA_CLIENT_GEMINI_APP", "/a/Gemini.app"), ("CCA_GEMINI_APP", "/b/Gemini.app")]);
    assert_eq!(cu_target().unwrap(), "/a/Gemini.app");
    with_env(&[("CCA_GEMINI_APP", "/b/Gemini.app")]);
    assert_eq!(cu_target().unwrap(), "/b/Gemini.app");
    set_cu(&CU_CODEX_CLI);
    with_env(&[("CCA_CLI_CODEX", "/x/codex"), ("CCA_CLI_CLAUDE", "/x/claude")]);
    assert_eq!(cu_target().unwrap(), "/x/codex");
    with_env(&[]);
    assert_eq!(cu_target().unwrap(), "");
}

#[test]
fn host_is_this_mac() {
    // cu_host 问的是真的 sysctl、读的是真的 SystemVersion.plist（都是只读的）。系统版本要和 sw_vers 说的一样：原来的
    // platform.mac_ver() 在这台机器上给的也是它（3.14 和系统自带的 3.9.6 都实跑过）
    let _reset = Reset;
    let host = cu_host();
    assert_eq!(host.is_ok(), cfg!(target_os = "macos"), "{:?}", host.as_ref().err());
    match host {
        Ok((arch, system)) => {
            assert!(matches!(arch.as_str(), "arm64" | "x64") && dotted(&system, 0, 5), "{arch} {system}");
            let said = std::process::Command::new("/usr/bin/sw_vers").arg("-productVersion").output().expect("sw_vers");
            assert_eq!(system, String::from_utf8_lossy(&said.stdout).trim());
        }
        Err(e) => assert_eq!(cu_parts(&e), Some(("blocked", "仅支持 macOS 上经过识别的处理器架构"))),
    }
}

// --- Gemini（Omaha、CRX3） ---------------------------------------------------------------------------------------------

/// 2026-12-02 从 update.googleapis.com 拿到的一份真的回应（拿旧版本 1.0.0.0 去问的），原样
const OMAHA_OK: &str = r#")]}'
{"response":{"server":"prod","protocol":"3.1","daystart":{"elapsed_seconds":2162,"elapsed_days":7275},"app":[{"appid":"com.google.GeminiMacOS","cohort":"1:3j3x:","status":"ok","cohortname":"Prod","updatecheck":{"status":"ok","urls":{"url":[{"codebase":"http://edgedl.me.gvt1.com/edgedl/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/"},{"codebase":"https://edgedl.me.gvt1.com/edgedl/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/"},{"codebase":"http://dl.google.com/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/"},{"codebase":"https://dl.google.com/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/"},{"codebase":"http://www.google.com/dl/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/"},{"codebase":"https://www.google.com/dl/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/"}]},"manifest":{"run":".","version":"1.150.3.1601","packages":{"package":[{"hash_sha256":"cc46f04e9d21b4daf8572978d74c9c4da8f18e1aaa80d106364e6372dc6627fd","size":679847038,"name":"com-google-geminimacos_1.150.3.1601_all_pck2rbbi6ppbk3kd72567byrwm.crx3","fp":"1.cc46f04e9d21b4daf8572978d74c9c4da8f18e1aaa80d106364e6372dc6627fd","required":true,"hash":"1GVO5p1PAxSAov0Ry5qjfNi2YrY\u003d"}]}}}}]}}"#;

/// 照着真的那份回应，换成别的版本、安装包的校验值和大小
fn omaha_ok(version: &str, digest: &str, size: usize) -> Vec<u8> {
    OMAHA_OK
        .replace("1.150.3.1601", version)
        .replace("cc46f04e9d21b4daf8572978d74c9c4da8f18e1aaa80d106364e6372dc6627fd", digest)
        .replace("679847038", &size.to_string())
        .into_bytes()
}

/// 只有 updatecheck 的回应
fn omaha_check(app_status: &str, check: &str) -> Vec<u8> {
    format!(")]}}'\n{{\"response\":{{\"protocol\":\"3.1\",\"app\":[{{\"appid\":\"com.google.GeminiMacOS\",\"status\":\"{app_status}\",\"updatecheck\":{check}}}]}}}}")
        .into_bytes()
}

/// 只存不压的 zip：条目是（名字、权限（external_attr 的高 16 位，可以不带文件类型）、内容），目录的名字以 / 结尾
fn stored_zip(entries: &[(&str, u32, Vec<u8>)]) -> Vec<u8> {
    let (mut locals, mut central) = (Vec::new(), Vec::new());
    for (name, mode, data) in entries {
        let crc = crate::py::zip::crc32(data, 0);
        let offset = locals.len() as u32;
        locals.extend_from_slice(b"PK\x03\x04");
        locals.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
        locals.extend_from_slice(&crc.to_le_bytes());
        locals.extend_from_slice(&(data.len() as u32).to_le_bytes());
        locals.extend_from_slice(&(data.len() as u32).to_le_bytes());
        locals.extend_from_slice(&(name.len() as u16).to_le_bytes());
        locals.extend_from_slice(&[0, 0]);
        locals.extend_from_slice(name.as_bytes());
        locals.extend_from_slice(data);
        central.extend_from_slice(b"PK\x01\x02");
        central.extend_from_slice(&[20, 3, 20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&[0; 8]);
        central.extend_from_slice(&(mode << 16).to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let (cd_offset, cd_size) = (locals.len() as u32, central.len() as u32);
    let mut out = locals;
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

/// CRX3：`Cr24`、格式的版本、头的长度、头（这里是随便的字节：cca 不验里面的签名），后面接着 zip
fn crx3(version: u32, header: &[u8], zip: &[u8]) -> Vec<u8> {
    let mut out = b"Cr24".to_vec();
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&(header.len() as u32).to_le_bytes());
    out.extend_from_slice(header);
    out.extend_from_slice(zip);
    out
}

fn gemini_info(version: &str, channel: Option<&str>) -> Vec<u8> {
    let mut info = P::dict([
        ("CFBundleIdentifier", P::from("com.google.GeminiMacOS")),
        ("CFBundleExecutable", P::from("Gemini")),
        ("CFBundleShortVersionString", P::from(version)),
        ("CFBundleVersion", P::from(version)),
        ("LSMinimumSystemVersion", P::from("15.0")),
    ]);
    if let Some(channel) = channel {
        info.set("KSChannelID", P::from(channel));
    }
    crate::py::plist::dumps_xml(&info).unwrap()
}

/// 安装包里的条目：和真的一样，权限不带文件类型（zipinfo 里是 ?rwxr-xr-x）、没有链接，根目录还有 manifest.json、_metadata/
fn gemini_entries(version: &str) -> Vec<(&'static str, u32, Vec<u8>)> {
    vec![
        ("Gemini.app/", 0o755, Vec::new()),
        ("Gemini.app/Contents/", 0o755, Vec::new()),
        ("Gemini.app/Contents/Info.plist", 0o755, gemini_info(version, Some("m1-prod"))),
        ("Gemini.app/Contents/MacOS/", 0o755, Vec::new()),
        ("Gemini.app/Contents/MacOS/Gemini", 0o755, format!("binary {version}").into_bytes()),
        ("Gemini.app/Contents/_CodeSignature/CodeResources", 0o644, format!("seal {version}").into_bytes()),
        ("Gemini.app/Contents/Helpers/GeminiAppLauncher.app/Contents/MacOS/GeminiAppLauncher", 0o755, b"launcher".to_vec()),
        (
            "manifest.json",
            0o644,
            format!(r#"{{"manifest_version":2,"name":"com.google.geminimacos","version":"{version}"}}"#).into_bytes(),
        ),
        ("_metadata/", 0, Vec::new()),
        ("_metadata/verified_contents.json", 0, b"[]".to_vec()),
    ]
}

/// 装在这台“Mac”上的 Gemini.app（只有快照要看的几个文件）
fn put_gemini(app: &str, version: &str) {
    for (rel, data, mode) in [
        ("Contents/Info.plist", gemini_info(version, Some("m1-prod")), 0o644),
        ("Contents/MacOS/Gemini", format!("binary {version}").into_bytes(), 0o755),
        ("Contents/_CodeSignature/CodeResources", format!("seal {version}").into_bytes(), 0o644),
        ("Contents/Helpers/GeminiAppLauncher.app/Contents/MacOS/GeminiAppLauncher", b"launcher".to_vec(), 0o755),
    ] {
        write_file(&path::join(app, rel), &data, Some(mode), Some(0o755));
    }
}

#[test]
fn gemini_feed_and_urls() {
    // 地址：查更新只认 Omaha 的那一个；安装包只认 dl.google.com 上 https 的那一份，目录和名字里的版本要对得上
    let _reset = Reset;
    set_cu(&CU_GEMINI);
    let real = "https://dl.google.com/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/com-google-geminimacos_1.150.3.1601_all_pck2rbbi6ppbk3kd72567byrwm.crx3";
    assert_eq!(cu_url(CU_OMAHA, false).unwrap(), CU_OMAHA);
    assert_eq!(cu_url(real, true).unwrap(), real);
    for (url, package) in [
        (CU_OMAHA, true),
        (real, false),
        ("http://update.googleapis.com/service/update2/json", false),
        ("https://update.googleapis.com/service/update2/json?cup2key=1", false),
        ("https://update.googleapis.com/service/update2", false),
        ("http://dl.google.com/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/com-google-geminimacos_1.150.3.1601_all_x.crx3", true),
        ("https://edgedl.me.gvt1.com/edgedl/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/com-google-geminimacos_1.150.3.1601_all_x.crx3", true),
        ("https://www.google.com/dl/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/com-google-geminimacos_1.150.3.1601_all_x.crx3", true),
        ("https://dl.google.com/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/com-google-geminimacos_1.150.3.1602_all_x.crx3", true),
        ("https://dl.google.com/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/com-google-geminimacos_1.150.3.1601_all_x.zip", true),
        ("https://dl.google.com/release2/gemini/d5pc-abc_1.150.3.1601/com-google-geminimacos_1.150.3.1601_all_x.crx3", true),
        ("https://dl.google.com/release2/gemini/x/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/com-google-geminimacos_1.150.3.1601_all_x.crx3", true),
        ("https://dl.google.com/release2/chrome/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/com-google-geminimacos_1.150.3.1601_all_x.crx3", true),
        ("https://dl.google.com/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.150.3.1601/com-google-geminimacos_1.150.3.1601_all_x.crx3?x=1", true),
    ] {
        assert!(cu_url(url, package).is_err(), "{url} {package}");
    }

    // 真的回应：取 https 的 dl.google.com 那个地址（前面 http 的、别的域名的不用），大小、校验值照它
    let got = feed::cu_parse_omaha(OMAHA_OK.as_bytes(), "arm64", false).unwrap();
    let want = dict! {
        "version" => "1.150.3.1601", "build" => "1.150.3.1601", "minimum_system" => "", "arch" => "arm64", "url" => real,
        "length" => 679847038, "sha256" => "cc46f04e9d21b4daf8572978d74c9c4da8f18e1aaa80d106364e6372dc6627fd",
    };
    match got {
        feed::Answer::Release(d) => assert_eq!(show(&d), show(&want)),
        other => panic!("{other:?}"),
    }
    // 没有前面那一行也认
    assert!(
        matches!(feed::cu_parse_omaha(&OMAHA_OK.as_bytes()[5..], "x64", false).unwrap(), feed::Answer::Release(d) if d.at("arch").py_str() == "x64")
    );
    // 没有新版本；有新版本、这次不给（限流：后台来问的说怎么现在就下，用户在等的说过几个小时）；这个地区不提供
    let answer = |data: &[u8]| feed::cu_parse_omaha(data, "arm64", false);
    let held = omaha_check("ok", r#"{"status":"noupdate","info":"bandwidth limit"}"#);
    for (asked, status, message) in [(false, "available", CU_THROTTLED), (true, "unsupported", CU_WITHHELD)] {
        let said = |data: &[u8]| feed::cu_parse_omaha(data, "arm64", asked).unwrap();
        assert!(matches!(said(&omaha_check("ok", r#"{"status":"noupdate"}"#)), feed::Answer::Current));
        assert!(matches!(said(&held), feed::Answer::Later(s, m) if (s, m) == (status, message)), "{asked}");
        assert!(matches!(said(&omaha_check("restricted", "{}")), feed::Answer::Later("unsupported", m) if m == CU_RESTRICTED));
    }
    let failed = |data: &[u8]| cu_parts(&answer(data).unwrap_err()).map(|(s, m)| (s.to_string(), m.to_string())).unwrap();
    let said = |status: &str, message: &str| (status.to_string(), message.to_string());
    assert_eq!(
        failed(&omaha_check("error-unknownApplication", "{}")),
        said("error", "官方更新服务没有给出 Gemini 的更新信息，稍后会重新检查")
    );
    assert_eq!(
        failed(&omaha_check("ok", r#"{"status":"error-osnotsupported"}"#)),
        said("unsupported", "官方列表没有适合此 Mac 的完整安装包")
    );
    assert_eq!(
        failed(&omaha_check("ok", r#"{"status":"error-internal"}"#)),
        said("error", "官方更新服务返回了错误，稍后会重新检查")
    );
    let unknown = said("blocked", "官方版本列表格式无法识别");
    assert_eq!(failed(b"not json"), said("error", "无法读取官方版本列表"));
    assert_eq!(failed(b")]}'\n[]"), unknown);
    assert_eq!(failed(&vec![b' '; 2 * 1024 * 1024 + 1]), said("blocked", "官方版本列表格式不安全"));
    assert_eq!(failed(&OMAHA_OK.replace("com.google.GeminiMacOS", "com.google.Chrome").into_bytes()), unknown);
    let twice = OMAHA_OK.replace(r#""app":[{"#, r#""app":[{"appid":"com.google.GeminiMacOS","status":"ok"},{"#);
    assert_eq!(failed(twice.as_bytes()), unknown);
    assert_eq!(failed(&omaha_check("ok", r#"{"status":"ok"}"#)), unknown);
    let two = OMAHA_OK.replace(r#""package":[{"#, r#""package":[{"name":"delta.puff"},{"#);
    assert_eq!(failed(two.as_bytes()), unknown);
    let bad_size = said("blocked", "官方包缺少有效长度或校验值");
    let upper = OMAHA_OK.replace(r#""hash_sha256":"cc46f04e"#, r#""hash_sha256":"CC46F04E"#);
    assert_eq!(failed(upper.as_bytes()), bad_size);
    for size in ["0", "true", r#""679847038""#, "2147483649"] {
        assert_eq!(failed(&OMAHA_OK.replace("679847038", size).into_bytes()), bad_size, "{size}");
    }
    let only_mirrors = OMAHA_OK.replace("https://dl.google.com", "https://dl.google.com.example.com");
    assert_eq!(failed(only_mirrors.as_bytes()), said("blocked", "更新地址不符合官方来源规则"));
    let slash = OMAHA_OK.replace(r#""name":"com-google"#, r#""name":"x/com-google"#);
    assert_eq!(failed(slash.as_bytes()), said("blocked", "更新地址不符合官方来源规则"));
    let other_version = OMAHA_OK.replace(r#""version":"1.150.3.1601""#, r#""version":"1.150.3.1602""#);
    assert_eq!(failed(other_version.as_bytes()), said("blocked", "官方包地址和版本元数据不一致"));
}

#[test]
fn gemini_request_has_no_ids() {
    // 查更新的请求：App、现在的版本、它自己的更新通道、系统和架构。不带设备标识（userid、cohort、ping 这些 App 自己会带的）
    let _reset = Reset;
    let temp = Temp::new("omaha");
    let app = path::join(&temp.0, "Gemini.app");
    let request = |channel: Option<&str>, arch: &str, asked: bool| {
        write_file(&path::join(&app, "Contents/Info.plist"), &gemini_info("1.150.3.1601", channel), Some(0o644), Some(0o755));
        feed::cu_omaha_request(&dict! { "path" => app.as_str(), "version" => "1.150.3.1601" }, arch, "27.2.1", asked).unwrap()
    };
    let got = request(Some("m1-prod"), "arm64", false).unwrap();
    assert_eq!(
        got,
        r#"{"request":{"protocol":"3.1","ismachine":false,"acceptformat":"crx3","os":{"platform":"Mac","version":"27.2.1","arch":"arm64"},"arch":"arm64","app":[{"appid":"com.google.GeminiMacOS","version":"1.150.3.1601","ap":"m1-prod","updatecheck":{}}]}}"#
    );
    // 用户点了「立即检查」：只多说一句是用户在等
    let asked = request(Some("m1-prod"), "arm64", true).unwrap();
    assert_eq!(asked, got.replace(r#""ap":"m1-prod","#, r#""ap":"m1-prod","installsource":"ondemand","#));
    for word in ["userid", "cohort", "ping", "requestid", "sessionid", "installdate", "brand"] {
        assert!(!asked.contains(word), "{word}");
    }
    assert!(request(Some("m1-prod"), "x64", false)
        .unwrap()
        .contains(r#""os":{"platform":"Mac","version":"27.2.1","arch":"x86_64"},"arch":"x64""#));
    // 更新渠道没有、认不出来：不问（不带渠道 Omaha 一律说没有更新，会说成已是最新）
    let long = "x".repeat(65);
    for channel in [None, Some(""), Some("m1 prod"), Some(r#"m1-prod"}"#), Some(long.as_str())] {
        assert_eq!(request(channel, "arm64", true), None, "{channel:?}");
    }
}

#[test]
fn gemini_crx3_extract() {
    // CRX3：签名头后面接着 zip；只解出 Gemini.app，根目录的 manifest.json、_metadata/ 检查名字、不解出来。头不对的不解
    let _reset = Reset;
    let temp = Temp::new("crx3");
    let mut n = 0;
    let mut run = |id: &str, data: &[u8]| {
        n += 1;
        let (archive, folder) = (path::join(&temp.0, &format!("{n}.crx3")), path::join(&temp.0, &format!("out-{n}")));
        std::fs::write(&archive, data).unwrap();
        std::fs::create_dir(&folder).unwrap();
        set_cu(client(id));
        let got = extract::cu_extract(&archive, &folder);
        (got.map(|app| app[folder.len() + 1..].to_string()), listing(&folder))
    };
    let zip = stored_zip(&gemini_entries("1.151.0.1"));
    let (got, tree) = run("gemini", &crx3(3, &[7; 1309], &zip));
    assert_eq!(got.unwrap(), "Gemini.app");
    assert!(tree.keys().all(|k| k.starts_with("Gemini.app")), "{tree:?}");
    assert!(tree["Gemini.app/Contents/MacOS/Gemini"].starts_with("file 755 "), "{tree:?}");
    assert!(tree["Gemini.app/Contents/_CodeSignature/CodeResources"].starts_with("file 644 "), "{tree:?}");
    assert!(tree["Gemini.app/Contents/Helpers/GeminiAppLauncher.app/Contents/MacOS/GeminiAppLauncher"].starts_with("file 755 "));

    let refused = |r: R<String>| cu_parts(&r.unwrap_err()).map(|(s, m)| format!("{s} {m}")).unwrap();
    let not_crx = "blocked 官方安装包格式无法识别";
    let mut bad_magic = crx3(3, &[7; 1309], &zip);
    bad_magic[..4].copy_from_slice(b"Cr25");
    assert_eq!(refused(run("gemini", &bad_magic).0), not_crx);
    assert_eq!(refused(run("gemini", &crx3(2, &[7; 1309], &zip)).0), not_crx);
    assert_eq!(refused(run("gemini", &zip).0), not_crx); // 光是 zip：不是官方的格式
    assert_eq!(refused(run("gemini", &crx3(3, &vec![7; 1024 * 1024 + 1], &zip)).0), not_crx);
    let mut off_by_one = crx3(3, &[7; 1309], &zip);
    off_by_one[8..12].copy_from_slice(&1308u32.to_le_bytes());
    assert_eq!(refused(run("gemini", &off_by_one).0), not_crx);
    assert_eq!(refused(run("gemini", b"Cr24").0), not_crx);

    let bad_entry = "blocked 官方安装包包含不支持的路径或重复条目";
    let with = |extra: (&'static str, u32, Vec<u8>)| {
        let mut entries = gemini_entries("1.151.0.1");
        entries.push(extra);
        crx3(3, &[7; 64], &stored_zip(&entries))
    };
    assert_eq!(refused(run("gemini", &with(("other.txt", 0o644, b"x".to_vec()))).0), bad_entry);
    assert_eq!(refused(run("gemini", &with(("_metadata/../x", 0o644, b"x".to_vec()))).0), bad_entry);
    assert_eq!(refused(run("gemini", &with(("manifest.json/x", 0o644, b"x".to_vec()))).0), bad_entry);
    let mut linked = gemini_entries("1.151.0.1");
    linked.retain(|e| !e.0.starts_with("_metadata"));
    linked.push(("_metadata", 0o120777, b"Gemini.app".to_vec()));
    assert_eq!(refused(run("gemini", &crx3(3, &[7; 64], &stored_zip(&linked))).0), bad_entry);
    // 别的客户端照旧只认单根的 zip：根目录多一个 manifest.json 不行
    let claude = stored_zip(&[("Claude.app/", 0o755, Vec::new()), ("manifest.json", 0o644, b"{}".to_vec())]);
    assert_eq!(refused(run("claude", &claude).0), bad_entry);
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "桌面 App 的更新只在 macOS 上：装的那一步要不覆盖的改名（renameatx_np）")]
fn gemini_check_stage_install() {
    // 整条路：Omaha 说没有新版本、后台来问的这次不给 → 用户点「立即检查」就给：下载、比对校验值、解出来验签名、暂存 → 后台再问
    // 又不给时下载好的还留着 → App 开着时不装 → 允许自动更新后等它退出 → 退出了自动装上：菜单栏里的启动器这些还在跑也装
    let _reset = Reset;
    let temp = Temp::new("gemini");
    let app = path::join(&temp.0, "Applications/Gemini.app");
    put_gemini(&app, "1.150.3.1601");
    let env = HashMap::from([
        ("CCA_CLIENT_GEMINI_APP".to_string(), app.clone()),
        ("CCA_CLIENT_CLAUDE_APP".to_string(), String::new()),
        ("CCA_CLIENT_CODEX_APP".to_string(), String::new()),
    ]);
    WORLD.with(|w| *w.borrow_mut() = Some(World { home: temp.0.clone(), cca_home: path::join(&temp.0, ".cca"), env }));
    let package = crx3(3, &[7; 1309], &stored_zip(&gemini_entries("1.151.0.1")));
    let digest = crate::py::hash::sha256_hex(&package);
    // App 退出以后还在跑的：菜单栏里的启动器、它的崩溃上报、系统起的 Finder 扩展
    let left = format!(
        "1 /sbin/launchd\n77 {app}/Contents/Helpers/GeminiAppLauncher.app/Contents/MacOS/GeminiAppLauncher\n\
         78 {app}/Contents/Helpers/crashpad_handler --database=/x\n\
         79 {app}/Contents/PlugIns/FinderSyncExtension.appex/Contents/MacOS/FinderSyncExtension\n"
    );
    let processes = Rc::new(RefCell::new(format!("{left}88 {app}/Contents/MacOS/Gemini\n")));
    let response = Rc::new(RefCell::new(Vec::new()));
    let requests: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let downloads: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let (ps, resp, rq, dl, pkg) = (processes.clone(), response.clone(), requests.clone(), downloads.clone(), package.clone());
        HOOKS.with(|h| {
            let mut h = h.borrow_mut();
            h.run = Some(Rc::new(move |args: &[String], _folder: &str, _timeout: f64, _env: Option<&[(String, String)]>| {
                let out = |s: &str| Ok(Done { rc: 0, stdout: s.as_bytes().to_vec(), stderr: Vec::new() });
                match args[0].as_str() {
                    "/usr/bin/codesign" if args.iter().any(|a| a == "--display") => {
                        out("Executable=x\nTeamIdentifier=EQHXZ8M8AV\nIdentifier=com.google.GeminiMacOS\n")
                    }
                    "/usr/bin/codesign" | "/usr/sbin/spctl" => out(""),
                    "/usr/bin/lipo" => out("arm64\n"),
                    "/bin/ps" => out(&ps.borrow()),
                    other => panic!("没想到会起这个命令：{other} {args:?}"),
                }
            }));
            h.post = Some(Rc::new(move |url: &str, request: &str, destination: &str| {
                assert_eq!(url, CU_OMAHA);
                rq.borrow_mut().push(std::fs::read_to_string(request).unwrap());
                std::fs::write(destination, &*resp.borrow()).unwrap();
                Ok(())
            }));
            h.download = Some(Rc::new(move |url: &str, destination: &str, _folder: &str, package: bool| {
                cu_url(url, package)?;
                dl.borrow_mut().push(url.to_string());
                std::fs::write(destination, &pkg).unwrap();
                crate::py::fs::chmod(destination, 0o600).unwrap();
                Ok(None)
            }));
            h.host = Some(("arm64".into(), "27.2.1".into()));
            h.slept = Some(Vec::new());
        });
    }
    let act = |action: &str, arg: &str| -> (Result<(), String>, Dict) {
        let mut printed = String::new();
        let result = match client_updates(action, arg, &mut printed) {
            Ok(()) => Ok(()),
            Err(Fail::Die(msg)) => Err(msg),
            Err(e) => panic!("{action} 出了没人接的错：{e:?}"),
        };
        let doc = json::loads(&printed).unwrap().as_dict().unwrap();
        let rows = doc.list("clients").unwrap().items();
        let row = rows.into_iter().map(|c| c.as_dict().unwrap()).find(|c| c.at("id").py_str() == "gemini");
        (result, row.expect("有 gemini 这一行"))
    };
    let shown = |row: &Dict, k: &str| row.at(k).py_str();
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    // 过了 6 小时：后台的检查又会去问
    let hours_later = || {
        set_cu(&CU_GEMINI);
        let state = cu_read_state().unwrap();
        state.set("checked_epoch", 0);
        cu_save_state(&state).unwrap();
    };
    let held = omaha_check("ok", r#"{"status":"noupdate","info":"bandwidth limit"}"#);

    // 读不到更新渠道：不去问，也不说已是最新、不算检查失败
    let plist = path::join(&app, "Contents/Info.plist");
    let with_channel = std::fs::read(&plist).unwrap();
    std::fs::write(&plist, gemini_info("1.150.3.1601", None)).unwrap();
    let (result, row) = act("check", "force");
    assert_eq!(result, Ok(()));
    assert_eq!((shown(&row, "status"), shown(&row, "message")), pair("unsupported", CU_NO_CHANNEL));
    assert!(requests.borrow().is_empty());
    std::fs::write(&plist, with_channel).unwrap();

    *response.borrow_mut() = omaha_check("ok", r#"{"status":"noupdate"}"#);
    let (result, row) = act("check", "force");
    assert_eq!((result, shown(&row, "status")), (Ok(()), "current".to_string()));
    // 有新版本、后台来问的这次不给：不说已是最新，也不算检查失败，说怎么现在就下
    hours_later();
    *response.borrow_mut() = held.clone();
    let (result, row) = act("check", "");
    assert_eq!(result, Ok(()));
    assert_eq!((shown(&row, "status"), shown(&row, "message")), pair("available", CU_THROTTLED));
    assert!(!row.truthy("can_install"));
    assert_eq!((shown(&row, "kind"), shown(&row, "label")), pair("desktop", "Gemini"));
    assert_eq!(shown(&row, "installed_version"), "1.150.3.1601");
    assert!(downloads.borrow().is_empty());
    assert_eq!(
        requests.borrow()[1],
        r#"{"request":{"protocol":"3.1","ismachine":false,"acceptformat":"crx3","os":{"platform":"Mac","version":"27.2.1","arch":"arm64"},"arch":"arm64","app":[{"appid":"com.google.GeminiMacOS","version":"1.150.3.1601","ap":"m1-prod","updatecheck":{}}]}}"#
    );

    // 用户点「立即检查」：说了是用户在等，给了 → 下载、暂存
    *response.borrow_mut() = omaha_ok("1.151.0.1", &digest, package.len());
    let (result, row) = act("check", "force");
    assert!(requests.borrow()[2].contains(r#""installsource":"ondemand""#), "{}", requests.borrow()[2]);
    assert_eq!((result, shown(&row, "status")), (Ok(()), "staged".to_string()), "{}", show(&row));
    assert_eq!((shown(&row, "available_version"), shown(&row, "staged_version")), pair("1.151.0.1", "1.151.0.1"));
    assert!(row.truthy("can_install") && hex64(&shown(&row, "install_token")), "{}", show(&row));
    assert_eq!(downloads.borrow().len(), 1);
    assert!(downloads.borrow()[0].starts_with("https://dl.google.com/release2/gemini/d5pcabchru4hxonayuqvucmxli_1.151.0.1/"));
    let token = shown(&row, "install_token");

    // 还没装，过了 6 小时后台再问又不给：下载好的留着，照样能装，不重新下载
    hours_later();
    *response.borrow_mut() = held;
    let (result, row) = act("check", "");
    assert_eq!((result, shown(&row, "status")), (Ok(()), "staged".to_string()), "{}", show(&row));
    assert_eq!((shown(&row, "staged_version"), shown(&row, "install_token")), ("1.151.0.1".to_string(), token.clone()));
    assert_eq!((requests.borrow().len(), downloads.borrow().len()), (4, 1));
    // 它已经自己更新到一样新的了：那一份用不着，不留
    set_cu(&CU_GEMINI);
    let staged = cu_read_state().unwrap();
    assert!(cu_staged_newer(&staged, &dict! { "build" => "1.150.3.1601" }).unwrap().is_some());
    assert!(cu_staged_newer(&staged, &dict! { "build" => "1.151.0.1" }).unwrap().is_none());

    // 征求同意的那句话在 bash 里（三个桌面 App 说的一样）
    let mut plan = String::new();
    assert!(client_updates("plan", &token, &mut plan).is_ok(), "{plan}");
    assert!(plan.contains("CU_NOTE=''\n"), "{plan}");
    assert!(plan.contains("CU_LABEL=Gemini\n") && plan.contains("CU_VERSION=1.151.0.1\n"), "{plan}");

    // App 还开着：不装。下载好的照样能装：退出以后再点一次就行，不用重新检查
    let (result, row) = act("install", &token);
    let running = "Gemini 还开着，退出后才能安装（按 ⌘Q，只关窗口不算退出）";
    assert_eq!(result, Err(running.to_string()));
    assert_eq!((shown(&row, "status"), shown(&row, "message")), pair("running", running));
    assert!(row.truthy("can_install") && shown(&row, "install_token") == token, "{}", show(&row));
    assert_eq!(std::fs::read_to_string(path::join(&app, "Contents/MacOS/Gemini")).unwrap(), "binary 1.150.3.1601");

    // 允许自动更新：开着的时候等它退出
    assert_eq!(act("auto-install", "on").0, Ok(()));
    let (result, row) = act("check", "");
    assert_eq!(result, Ok(()));
    assert!(row.truthy("auto_install_pending"), "{}", show(&row));
    assert_eq!(shown(&row, "message"), format!("已下载好 1.151.0.1，等着自动安装。{running}"));
    // 4.1.26 及以前只记了在等，没记为什么
    set_cu(&CU_GEMINI);
    let older = cu_read_state().unwrap();
    older.set("auto_wait", true);
    cu_save_state(&older).unwrap();
    assert_eq!(shown(&act("status", "").1, "message"), "已下载好 1.151.0.1，等着自动安装。Gemini 还开着，退出后才能安装");

    // 退出了、启动器这些还在跑：自动装上，程序换成新的，解压、安装用的临时目录和安装包都不留。等着的时候它自己换过一个中间的版本，
    // 不说「要安装的版本变了」：马上重新核对（这一次又去问了官方），接着装
    put_gemini(&app, "1.150.9.1");
    *processes.borrow_mut() = left;
    let (result, row) = act("check", "");
    assert_eq!(result, Ok(()));
    assert_eq!((shown(&row, "status"), shown(&row, "installed_version")), pair("updated", "1.151.0.1"), "{}", show(&row));
    assert_eq!(std::fs::read_to_string(path::join(&app, "Contents/MacOS/Gemini")).unwrap(), "binary 1.151.0.1");
    assert_eq!(crate::py::shutil::listdir(&path::dirname(&app)).unwrap(), ["Gemini.app"]);
    assert!(!path::lexists(&path::join(&app, "manifest.json")) && !path::lexists(&path::join(&app, "_metadata")));
    assert!(!path::lexists(&path::join_all(&[&temp.0, ".cca", "client-updates", "gemini", "package.zip"])));
    assert_eq!(requests.borrow().len(), 5); // 别的几次没到 6 小时，不去问
}

#[test]
fn only_the_app_and_its_own_updater_are_in_the_way() {
    // 2026-12-27 在真的 Mac 上看到的几种：App 退出以后还在跑的辅助进程不算开着；开着的说是哪一份；它自己的更新程序在换的时候等它
    let _reset = Reset;
    let key = "工作(work@example.com)";
    let table = dict! { "个人(me@example.com)" => "US-A", key => "US-B" };
    let desk = |tool: &Tool| path::join_all(&[&tool.sroot, "accounts", &acct_id(key, tool), "desktop"]);
    let (claude_desk, codex_desk) = (desk(claude()), desk(codex()));
    let _tabs = Tabs(claude().tab(), codex().tab());
    claude().set_tab(Some(table.clone()));
    codex().set_tab(Some(table));
    // 一行一个进程：程序 | 参数。进程号从 70 起；others 是别的用户的那几个
    let ask = |id: &str, app: &str, lines: &[String], others: &[&str]| -> String {
        set_cu(client(id));
        let list = |args: bool| {
            let line = |(i, line): (usize, &String)| match line.split_once(" | ") {
                Some((program, rest)) if args => format!("{} {program} {rest}\n", 70 + i),
                Some((program, _)) => format!("{} {program}\n", 70 + i),
                None => format!("{} {line}\n", 70 + i),
            };
            format!("1 /sbin/launchd\n{}", lines.iter().enumerate().map(line).collect::<String>())
        };
        let (programs, commands) = (list(false), list(true));
        HOOKS.with(|h| {
            let mut h = h.borrow_mut();
            h.others = others.iter().map(|p| p.to_string()).collect();
            h.run = Some(Rc::new(move |args: &[String], _: &str, _: f64, _: Option<&[(String, String)]>| {
                let programs_only = args.last().is_some_and(|a| a == "pid=,comm=");
                let stdout = if programs_only { &programs } else { &commands }.clone().into_bytes();
                Ok(Done { rc: 0, stdout, stderr: Vec::new() })
            }));
        });
        match install::cu_no_processes(&[V::from(app)]) {
            Ok(()) => "可以换".to_string(),
            Err(e) => cu_parts(&e).map(|(status, message)| format!("{status} {message}")).unwrap(),
        }
    };
    const CLAUDE: &str = "/Applications/Claude.app";
    const CHATGPT: &str = "/Applications/ChatGPT.app";
    const GEMINI: &str = "/Applications/Gemini.app";
    let quit = "退出后才能安装（按 ⌘Q，只关窗口不算退出）";

    // 都退出了，还在跑的只有这些
    let helpers = [
        ("claude", CLAUDE, "Contents/Helpers/chrome-native-host | chrome-extension://x/"), // 浏览器扩展起的，浏览器开着就一直在
        ("claude", CLAUDE, "Contents/Helpers/disclaimer | node /x/server.js"),
        ("claude", CLAUDE, "Contents/Frameworks/Claude Helper.app/Contents/MacOS/Claude Helper | --type=gpu-process"),
        ("claude", CLAUDE, "Contents/Frameworks/Electron Framework.framework/Helpers/chrome_crashpad_handler"),
        ("codex", CHATGPT, "Contents/Resources/node_repl | --mcp"), // 终端里的 Codex 起的 MCP 服务
        ("codex", CHATGPT, "Contents/Helpers/SkydiveHelper.app/Contents/MacOS/SkydiveHelper"),
        ("gemini", GEMINI, "Contents/Helpers/GeminiAppLauncher.app/Contents/MacOS/GeminiAppLauncher"),
        ("gemini", GEMINI, "Contents/Helpers/crashpad_handler | --database=/x"),
        ("gemini", GEMINI, "Contents/PlugIns/GeminiWidgetExtension.appex/Contents/MacOS/GeminiWidgetExtension | -NSExtension"),
    ];
    for (id, app, helper) in helpers {
        assert_eq!(ask(id, app, &[format!("{app}/{helper}")], &[]), "可以换", "{helper}");
    }
    // 只是提到这个路径的、别处的另一份、名字像的
    for other in [
        format!("/usr/bin/tail | -f {CLAUDE}/Contents/MacOS/Claude"),
        format!("/bin/sh | -c {CLAUDE}/Contents/MacOS/Claude"),
        format!("/Users/x{CLAUDE}/Contents/MacOS/Claude"),
        format!("{CLAUDE}.old/Contents/MacOS/Claude"),
    ] {
        assert_eq!(ask("claude", CLAUDE, std::slice::from_ref(&other), &[]), "可以换", "{other}");
    }

    // 开着：说是哪一份
    let plain = format!("{CLAUDE}/Contents/MacOS/Claude");
    let of = |desk: &str| format!("{plain} | --user-data-dir={desk} --x");
    let native = format!("{CLAUDE}/Contents/Helpers/chrome-native-host | chrome-extension://x/");
    assert_eq!(ask("claude", CLAUDE, &[native, plain.clone()], &[]), format!("running Claude 还开着，{quit}"));
    assert_eq!(ask("claude", CLAUDE, &[of(&claude_desk)], &[]), format!("running 账号「工作」的 Claude 还开着，{quit}"));
    assert_eq!(ask("claude", CLAUDE, &[of("/x/desktop")], &[]), format!("running Claude 还开着，{quit}"), "不是哪个账号的资料目录");
    assert_eq!(
        ask("claude", CLAUDE, &[plain.clone(), of(&claude_desk)], &[]),
        format!("running 2 个 Claude（直接打开的、账号「工作」的）还开着，都{quit}")
    );
    assert_eq!(
        ask("claude", CLAUDE, &[plain.clone(), plain.clone(), of(&claude_desk)], &["71"]),
        format!("running 3 个 Claude（直接打开的、这台 Mac 上别的用户打开的、账号「工作」的）还开着，都{quit}")
    );
    assert_eq!(
        ask("claude", CLAUDE, &[plain.clone(), plain.clone()], &["70", "71"]),
        format!("running 2 个 Claude（这台 Mac 上别的用户打开的）还开着，都{quit}")
    );
    let chatgpt = format!("{CHATGPT}/Contents/MacOS/ChatGPT | --user-data-dir={codex_desk}");
    assert_eq!(ask("codex", CHATGPT, &[chatgpt], &[]), format!("running 账号「工作」的 ChatGPT 还开着，{quit}"));
    assert_eq!(ask("gemini", GEMINI, &[format!("{GEMINI}/Contents/MacOS/Gemini")], &[]), format!("running Gemini 还开着，{quit}"));

    // 它自己的更新程序：App 退出以后正在换；App 还开着时它也在等，说的是 App 开着。别的 App 的不算
    let shipit =
        format!("{CLAUDE}/Contents/Frameworks/Squirrel.framework/Resources/ShipIt | com.anthropic.claudefordesktop.ShipIt /x");
    let autoupdate =
        |app: &str, id: &str| format!("{app}/Contents/Frameworks/Sparkle.framework/Versions/B/Autoupdate | {id} /Users/x x 0");
    let updater =
        |app: &str| format!("{app}/Contents/Frameworks/Sparkle.framework/Versions/B/Updater.app/Contents/MacOS/Updater | {app} 0");
    let busy = |label: &str| format!("busy {label} 正在安装它自己下载的更新，等它装完再检查一次");
    assert_eq!(ask("claude", CLAUDE, std::slice::from_ref(&shipit), &[]), busy("Claude"));
    assert_eq!(ask("claude", CLAUDE, &[shipit, plain], &[]), format!("running Claude 还开着，{quit}"));
    assert_eq!(ask("codex", CHATGPT, &[autoupdate(CHATGPT, "com.openai.codex")], &[]), busy("ChatGPT"));
    assert_eq!(ask("codex", CHATGPT, &[updater(CHATGPT)], &[]), busy("ChatGPT"));
    let another = "/Applications/Another.app";
    assert_eq!(ask("codex", CHATGPT, &[autoupdate(another, "com.example.another"), updater(another)], &[]), "可以换");

    // 路径里有中文、重音字母：`ps` 把它们的字节写成 M-…（LANG=C），两种 Unicode 写法都认
    assert_eq!(install::ps_text("/x/应用 à.app"), r"/x/M-eM-:M^TM-gM^TM-( M-C\240.app");
    for (app, shown) in [("/x/应用/ChatGPT.app", "/x/应用/ChatGPT.app"), ("/x/\u{e9}/ChatGPT.app", "/x/e\u{301}/ChatGPT.app")] {
        let shown = install::ps_text(shown);
        assert_eq!(ask("codex", app, &[format!("{shown}/Contents/MacOS/ChatGPT")], &[]), format!("running ChatGPT 还开着，{quit}"));
        assert_eq!(ask("codex", app, &[format!("{shown}/Contents/Resources/node_repl")], &[]), "可以换");
        assert_eq!(ask("codex", app, &[format!("/tmp/Updater.app/Contents/MacOS/Updater | {shown}")], &[]), busy("ChatGPT"));
    }
}

/// 换过账号表的测试结束时放回去
struct Tabs(Option<Dict>, Option<Dict>);

impl Drop for Tabs {
    fn drop(&mut self) {
        claude().set_tab(self.0.take());
        codex().set_tab(self.1.take());
    }
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "「App管理」、装桌面 App 都只在 macOS 上：装的那一步要不覆盖的改名（renameatx_np）")]
fn app_management_refusal_keeps_the_download() {
    // macOS 的「App管理」挡住了替换（改名给 EPERM）：那一行说怎么允许（needs），原来的程序不动、下载好的照样能装；记下来，允许了
    // 自动更新时后台也不一次次再试；允许了以后点一下就装上，needs 跟着没了
    let _reset = Reset;
    let temp = Temp::new("appmgmt");
    let app = path::join(&temp.0, "Applications/Gemini.app");
    put_gemini(&app, "1.150.3.1601");
    let env = HashMap::from([
        ("CCA_CLIENT_GEMINI_APP".to_string(), app.clone()),
        ("CCA_CLIENT_CLAUDE_APP".to_string(), String::new()),
        ("CCA_CLIENT_CODEX_APP".to_string(), String::new()),
        ("CCA_GUI".to_string(), "1".to_string()),
    ]);
    WORLD.with(|w| *w.borrow_mut() = Some(World { home: temp.0.clone(), cca_home: path::join(&temp.0, ".cca"), env }));
    let package = crx3(3, &[7; 1309], &stored_zip(&gemini_entries("1.151.0.1")));
    let answer = omaha_ok("1.151.0.1", &crate::py::hash::sha256_hex(&package), package.len());
    let refused = Rc::new(RefCell::new(true));
    let renames = Rc::new(RefCell::new(0));
    {
        let (pkg, refused, renames) = (package.clone(), refused.clone(), renames.clone());
        HOOKS.with(|h| {
            let mut h = h.borrow_mut();
            h.run = Some(Rc::new(|args: &[String], _folder: &str, _timeout: f64, _env: Option<&[(String, String)]>| {
                let out = |s: &str| Ok(Done { rc: 0, stdout: s.as_bytes().to_vec(), stderr: Vec::new() });
                match args[0].as_str() {
                    "/usr/bin/codesign" if args.iter().any(|a| a == "--display") => {
                        out("Executable=x\nTeamIdentifier=EQHXZ8M8AV\nIdentifier=com.google.GeminiMacOS\n")
                    }
                    "/usr/bin/codesign" | "/usr/sbin/spctl" => out(""),
                    "/usr/bin/lipo" => out("arm64\n"),
                    "/bin/ps" => out("1 /sbin/launchd\n"),
                    other => panic!("没想到会起这个命令：{other} {args:?}"),
                }
            }));
            h.post = Some(Rc::new(move |_url: &str, _request: &str, destination: &str| {
                std::fs::write(destination, &answer).unwrap();
                Ok(())
            }));
            h.download = Some(Rc::new(move |url: &str, destination: &str, _folder: &str, package: bool| {
                cu_url(url, package)?;
                std::fs::write(destination, &pkg).unwrap();
                crate::py::fs::chmod(destination, 0o600).unwrap();
                Ok(None)
            }));
            h.rename = Some(Rc::new(move |source: &str, destination: &str| {
                *renames.borrow_mut() += 1;
                if *refused.borrow() {
                    return install::rename_refused(Some(libc::EPERM));
                }
                install::rename_exclusive(source, destination)
            }));
            h.host = Some(("arm64".into(), "27.2.1".into()));
            h.slept = Some(Vec::new());
        });
    }
    let act = |action: &str, arg: &str| -> (Result<(), String>, Dict) {
        let mut printed = String::new();
        let result = match client_updates(action, arg, &mut printed) {
            Ok(()) => Ok(()),
            Err(Fail::Die(msg)) => Err(msg),
            Err(e) => panic!("{action} 出了没人接的错：{e:?}"),
        };
        let doc = json::loads(&printed).unwrap().as_dict().unwrap();
        let rows = doc.list("clients").unwrap().items();
        let row = rows.into_iter().map(|c| c.as_dict().unwrap()).find(|c| c.at("id").py_str() == "gemini");
        (result, row.expect("有 gemini 这一行"))
    };
    let shown = |row: &Dict, k: &str| row.get(k).map_or(String::new(), |v| v.py_str());
    let hint = "macOS 的「App管理」没让 cca 替换 Gemini：在「系统设置 › 隐私与安全性 › App管理」里允许 cca，系统问时选「退出并重新打开」，回来再点「安装更新…」";
    let looks = |row: &Dict| (shown(row, "status"), shown(row, "message"), shown(row, "needs"), row.truthy("can_install"));
    let waiting = ("staged".to_string(), hint.to_string(), CU_APP_MANAGEMENT.to_string(), true);

    let (result, row) = act("check", "force");
    assert_eq!(
        (result, shown(&row, "status"), shown(&row, "needs")),
        (Ok(()), "staged".to_string(), String::new()),
        "{}",
        show(&row)
    );
    let token = shown(&row, "install_token");

    // 挡住了：退出码 1、说怎么允许；原来的程序没动，旁边不留东西；那一份照样能装（还是这个凭据）
    let (result, row) = act("install", &token);
    assert_eq!(result, Err(hint.to_string()));
    assert_eq!(looks(&row), waiting, "{}", show(&row));
    assert_eq!(shown(&row, "install_token"), token);
    assert_eq!(std::fs::read_to_string(path::join(&app, "Contents/MacOS/Gemini")).unwrap(), "binary 1.150.3.1601");
    assert_eq!(crate::py::shutil::listdir(&path::dirname(&app)).unwrap(), ["Gemini.app"]);
    assert_eq!(*renames.borrow(), 1);
    // 记下来了：App 重新打开以后（status）还这么说
    let (result, row) = act("status", "");
    assert_eq!((result, looks(&row)), (Ok(()), waiting.clone()));
    // 允许了自动更新：后台的检查不去装（不解压、不改名，系统也就不再弹通知）
    assert_eq!(act("auto-install", "on").0, Ok(()));
    let (result, row) = act("check", "");
    assert_eq!((result, looks(&row)), (Ok(()), waiting.clone()));
    assert_eq!(*renames.borrow(), 1);
    // 终端里看：要允许的是运行 cca 的终端
    WORLD.with(|w| w.borrow_mut().as_mut().unwrap().env.remove("CCA_GUI"));
    let said = shown(&act("status", "").1, "message");
    assert!(said.starts_with("macOS 的「App管理」没让") && said.ends_with("里允许它，退出它、重新打开以后再运行一次"), "{said}");
    WORLD.with(|w| w.borrow_mut().as_mut().unwrap().env.insert("CCA_GUI".into(), "1".into()));
    // 文件的权限不够（EACCES）照旧
    let plain = install::rename_refused(Some(libc::EACCES)).unwrap_err();
    assert_eq!(cu_parts(&plain), Some(("blocked", "没有替换此客户端的权限；未请求管理员权限")));

    // 允许了：点一下就装上，needs 没了
    *refused.borrow_mut() = false;
    let (result, row) = act("install", &token);
    assert_eq!(result, Ok(()));
    assert_eq!(
        (shown(&row, "status"), shown(&row, "installed_version"), shown(&row, "needs")),
        ("updated".to_string(), "1.151.0.1".to_string(), String::new())
    );
    set_cu(&CU_GEMINI);
    assert!(cu_read_state().unwrap().get("needs").is_none());
}

// --- 场景重放 ------------------------------------------------------------------------------------------------------------

/// 装着的一个钩子（场景里 `hook` 那一步）
struct Hook {
    on: String,
    when: Dict,
    once: bool,
    before: Vec<V>,
    after: Vec<V>,
    overwrite: bool,
    raises: Option<String>,
    fired: u32,
    seen: u32,
}

/// 一个场景重放时的状态：假世界的根目录、假命令照着回话的那几项（fake）、装着的钩子、这一步里记下的命令和下载
struct State {
    root: String,
    tmp: String,
    tmp_real: String,
    fake: Dict,
    hooks: Vec<Hook>,
    tokens: Vec<String>,
    calls: Vec<V>,
    downloads: Vec<String>,
    rmtree_saw: Vec<bool>,
}

impl State {
    /// 每次运行不一样的东西换掉。和生成脚本的 `Scn.norm` 是同一套规矩、同一个先后
    fn norm(&mut self, text: &str) -> String {
        use regex::{Captures, Regex};
        use std::sync::LazyLock;
        macro_rules! rx {
            ($p:expr) => {{
                static R: LazyLock<Regex> = LazyLock::new(|| Regex::new($p).expect("正则"));
                &*R
            }};
        }
        let mut text = text.replace(&self.root, "<ROOT>").replace(&self.tmp_real, "<TMP>").replace(&self.tmp, "<TMP>");
        text = rx!(r#""(install_token|token)": "([0-9a-f]{64})""#)
            .replace_all(&text, |m: &Captures| {
                let n = match self.tokens.iter().position(|t| t == &m[2]) {
                    Some(i) => i + 1,
                    None => {
                        self.tokens.push(m[2].to_string());
                        self.tokens.len()
                    }
                };
                format!("\"{}\": \"<TOKEN {}>\"", &m[1], n)
            })
            .into_owned();
        if let Some(generated) = rx!(r#""generated_epoch": (\d{9,}\.\d+)"#).captures(&text).map(|m| m[1].parse::<f64>().unwrap()) {
            text = rx!(r#""next_check_epoch": (\d{9,}\.\d+)"#)
                .replace_all(&text, |m: &Captures| {
                    format!("\"next_check_epoch\": \"<T+{}>\"", num::round((m[1].parse::<f64>().unwrap() - generated) / 60.0) * 60)
                })
                .into_owned();
        }
        text = rx!(r#""(generated_epoch|checked_epoch)": \d{9,}\.\d+"#).replace_all(&text, "\"$1\": \"<T>\"").into_owned();
        text = rx!(r"\[\s*\d+,\s*\d+,\s*\d+,\s*\d+,\s*\d+\s*\]").replace_all(&text, "[<ID>]").into_owned();
        text = rx!(r#""(device|inode|modified_ns|changed_ns)": \d+"#).replace_all(&text, "\"$1\": \"<N>\"").into_owned();
        text = rx!(r"\b(check|update|cca-cli)-[a-z0-9_]{8}").replace_all(&text, "$1-<R>").into_owned();
        text = rx!(r"\.cca-client-install-[a-z0-9_]{8}").replace_all(&text, ".cca-client-install-<R>").into_owned();
        rx!(r"device_id=[0-9a-f-]{36}").replace_all(&text, "device_id=<UUID>").into_owned()
    }

    fn path(&self, rel: &str) -> String {
        path::join(&self.root, rel)
    }

    fn blob(&self, key: &str) -> Option<Vec<u8>> {
        self.fake.get(key).filter(|v| !v.is_none()).map(|v| test_blob(&v))
    }

    fn text(&self, key: &str) -> String {
        self.fake.at(key).py_str()
    }

    /// 钩子里要做的几步（写文件、改 JSON、改假数据）
    fn run_sub(&mut self, steps: &[V]) {
        for s in steps {
            let s = s.as_dict().unwrap();
            match s.at("op").py_str().as_str() {
                "write" => write_file(&self.path(&s.at("path").py_str()), &test_blob(&s.at("b64")), None, None),
                "json_edit" => json_edit(&self.path(&s.at("path").py_str()), &s),
                "fake" => self.fake.set(s.at("key").py_str(), s.at("value")),
                other => panic!("钩子里不认识的步骤：{other}"),
            }
        }
    }

    /// 装着的钩子里对得上的：做它 before / after 里的几步；after 的还可能要抛异常
    fn fire(&mut self, on: &str, before: bool, matches: &dyn Fn(&Dict, &mut u32) -> bool) -> R<()> {
        let mut boom = None;
        for i in 0..self.hooks.len() {
            let (when, mut seen) = (self.hooks[i].when.clone(), self.hooks[i].seen);
            let hit = self.hooks[i].on == on && matches(&when, &mut seen);
            self.hooks[i].seen = seen;
            if !hit {
                continue;
            }
            if before {
                if self.hooks[i].once && self.hooks[i].fired > 0 {
                    continue;
                }
                self.hooks[i].fired += 1;
                let steps = self.hooks[i].before.clone();
                self.run_sub(&steps);
            } else {
                let steps = self.hooks[i].after.clone();
                self.run_sub(&steps);
                boom = boom.or(self.hooks[i].raises.clone());
            }
        }
        match boom.as_deref() {
            Some("PowerLoss") => Err(Fail::Other("PowerLoss", Vec::new())),
            Some("KeyboardInterrupt") => Err(Fail::Other("KeyboardInterrupt", Vec::new())),
            Some(other) => panic!("不认识的异常：{other}"),
            None => Ok(()),
        }
    }
}

fn write_file(p: &str, data: &[u8], mode: Option<u32>, dirmode: Option<u32>) {
    match dirmode {
        Some(m) => crate::py::fs::makedirs_mode(&path::dirname(p), m).unwrap(),
        None => crate::py::fs::makedirs(&path::dirname(p)).unwrap(),
    }
    // 和 Python 的 open(p, 'wb') 一样：已有的文件截断了重写，还是同一个 inode
    std::fs::write(p, data).unwrap();
    if let Some(mode) = mode {
        crate::py::fs::chmod(p, mode).unwrap();
    }
}

/// 读进 JSON、改几个键、照 json.dumps 默认的写法写回去
fn json_edit(p: &str, step: &Dict) {
    let d = json::loads(&std::fs::read_to_string(p).unwrap()).unwrap().as_dict().unwrap();
    if let Some(set) = step.dict("set") {
        d.update(&set);
    }
    for k in step.list("pop").map_or(Vec::new(), |l| l.items()) {
        d.pop(&k.py_str()).expect("要去掉的键得在");
    }
    std::fs::write(p, json::dumps(&V::Dict(d), json::Fmt::new())).unwrap();
}

/// 假的 cu_run：照 fake 里的几项回话（生成脚本的 `Scn.fake_run`）
fn fake_run(state: &Rc<RefCell<State>>, args: &[String], folder: &str, timeout: f64, env: Option<&[(String, String)]>) -> R<Done> {
    let mut st = state.borrow_mut();
    let record = dict! {
        "args" => List::from_vec(args.iter().map(|a| V::from(st.norm(a))).collect()), "folder" => st.norm(folder), "timeout" => timeout,
        "env" => env.map(|env| List::from_vec(env.iter().map(|(k, v)| V::List(crate::list![k.as_str(), st.norm(v)])).collect())),
    };
    st.calls.push(V::Dict(record.clone()));
    let done = |rc: i32, out: Vec<u8>, err: &[u8]| Ok(Done { rc, stdout: out, stderr: err.to_vec() });
    let last = args.last().cloned().unwrap_or_default();
    st.fire("run", true, &|when, seen| {
        if when.get("last_arg").map(|a| a.py_str()).as_deref() != Some(last.as_str()) {
            return false;
        }
        *seen += 1;
        when.get("nth").and_then(|n| n.as_int()).is_none_or(|n| n == *seen as i64)
    })?;
    let flag = |name: &str| args.iter().any(|a| a == name);
    let after = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    if args[0] == "/usr/bin/curl" {
        let script = st.fake.list("curl").unwrap();
        if script.is_empty() {
            // 剧本用完了：那边是 [].pop(0) 的 IndexError（生成时已经核对过每个剧本正好用完，走到这里就是两边不一样）
            return Err(Fail::Other("IndexError", Vec::new()));
        }
        let r = script.remove(0).as_dict().unwrap();
        if let Some(header) = r.get("header_b64").filter(|v| !v.is_none()) {
            std::fs::write(after("--dump-header").unwrap(), test_blob(&header)).unwrap();
        }
        if let Some(body) = r.get("body_b64").filter(|v| !v.is_none()) {
            std::fs::write(after("--output").unwrap(), test_blob(&body)).unwrap();
        }
        if r.truthy("fail") {
            return cu_error("error", "更新校验命令失败或超时");
        }
        return done(
            r.get("rc").and_then(|n| n.as_int()).unwrap_or(0) as i32,
            r.get("stdout_b64").map_or(Vec::new(), |b| test_blob(&b)),
            b"",
        );
    }
    if let Some(rc) = st.fake.get("cli_run_rc").and_then(|n| n.as_int()) {
        return done(rc as i32, Vec::new(), b"");
    }
    if last == "--version" {
        return done(0, format!("{}{}", st.text("cli_installed"), st.text("cli_suffix")).into_bytes(), b"");
    }
    if last == "update" {
        let conf =
            env.and_then(|env| env.iter().find(|(k, _)| k == "CLAUDE_CONFIG_DIR")).map(|(_, v)| path::join(v, "settings.json"));
        if let Some(settings) = conf.and_then(|p| std::fs::read_to_string(p).ok()) {
            record.set("settings", settings);
        }
        if st.fake.truthy("cli_update_works") {
            let latest = st.fake.at("cli_latest");
            st.fake.set("cli_installed", latest);
            return done(0, b"done".to_vec(), b"");
        }
        return done(1, Vec::new(), b"first line\nnetwork is down");
    }
    let failed = st.fake.list("failed").unwrap();
    if failed.has_str(&args[0]) || (flag("--verify-client-update") && failed.has_str("verifier")) {
        return done(1, Vec::new(), b"failed");
    }
    let mut out = Vec::new();
    if flag("--verify-client-update") && st.hooks.iter().any(|h| h.on == "verify" && h.overwrite) {
        let size = std::fs::metadata(&args[2]).unwrap().len() as usize;
        // 原地改写（inode 不变、大小不变）
        use std::io::Write;
        std::fs::OpenOptions::new().write(true).open(&args[2]).unwrap().write_all(&vec![b'Z'; size]).unwrap();
    }
    if flag("--display") {
        out = match st.fake.get("display").filter(|d| !d.is_none()) {
            Some(display) => display.py_str().into_bytes(),
            None if args.join(" ").contains("ChatGPT.app") => b"TeamIdentifier=2DC432GLL2\nIdentifier=com.openai.codex\n".to_vec(),
            None => b"TeamIdentifier=Q6L2SF6YDW\nIdentifier=com.anthropic.claudefordesktop\n".to_vec(),
        };
    }
    if flag("-archs") {
        out = st.blob("archs_b64").unwrap();
    }
    if args[0] == "/bin/ps" {
        let listed = match (st.blob("comm_b64"), last.as_str()) {
            (Some(comm), "pid=,comm=") => comm,
            _ => st.blob("processes_b64").unwrap(),
        };
        // 进程列表里的 <ROOT> 是这个假世界的根目录
        out = String::from_utf8(listed).unwrap().replace("<ROOT>", &st.root).into_bytes();
    }
    done(0, out, b"")
}

/// 假的 cu_download（生成脚本的 `Scn.fake_download`）
fn fake_download(state: &Rc<RefCell<State>>, url: &str, destination: &str, package: bool) -> R<Option<String>> {
    cu_url(url, package)?; // 真规则：地址不合规就报错
    let mut st = state.borrow_mut();
    let shown = st.norm(url);
    st.downloads.push(shown);
    if st.fake.get("download_raises").is_some_and(|v| !v.is_none()) {
        return Err(Fail::Other("KeyboardInterrupt", Vec::new()));
    }
    let data = if package {
        st.blob(if url.contains("oaistatic") { "pkg_codex_b64" } else { "pkg_claude_b64" }).unwrap()
    } else if url.contains("oaistatic") {
        st.blob("feed_codex_b64").unwrap()
    } else if url.contains("squirrel/update") {
        let codes = st.fake.list("feed_codes").unwrap();
        if !codes.is_empty() {
            let code = codes.remove(0);
            if code.truthy() {
                return Ok(Some(code.py_str()));
            }
        } else if let Some(code) = st.fake.get("feed_code").filter(|c| c.truthy()) {
            return Ok(Some(code.py_str()));
        }
        st.blob("feed_claude_b64").unwrap()
    } else {
        st.blob("cli_body_b64").unwrap_or_else(|| format!("{}\n", st.text("cli_latest")).into_bytes())
    };
    std::fs::write(destination, data).unwrap();
    crate::py::fs::chmod(destination, 0o600).unwrap();
    st.fire("download", false, &|when, _| when.get("package").is_some_and(|p| p.truthy() == package))?;
    Ok(None)
}

/// 假的改名：先做钩子里 before 的几步，真的改名，再看要不要“断电”
fn fake_rename(state: &Rc<RefCell<State>>, source: &str, destination: &str) -> R<()> {
    let root = state.borrow().root.clone();
    let matches = |when: &Dict, _: &mut u32| {
        let is = |k: &str, actual: &str| when.get(k).is_none_or(|w| w.py_str().replace("<ROOT>", &root) == actual);
        is("source", source)
            && is("destination", destination)
            && source.ends_with(&when.get("source_endswith").map_or(String::new(), |s| s.py_str()))
    };
    state.borrow_mut().fire("rename", true, &matches)?;
    install::rename_exclusive(source, destination)?;
    state.borrow_mut().fire("rename", false, &matches)
}

/// 假世界里现在的样子（生成脚本的 `Scn.tree`）：先后也要一样，安装凭据是照头一次出现的先后编号的
fn tree(state: &Rc<RefCell<State>>) -> BTreeMap<String, String> {
    let root = state.borrow().root.clone();
    let mut out = BTreeMap::new();
    let mut walk = vec![root.clone()];
    // os.walk：先把这一层的条目（按名字排）都看一遍，再按名字一个个进子目录
    while let Some(dir) = walk.pop() {
        let mut names = crate::py::shutil::listdir(&dir).unwrap();
        names.sort();
        let mut dirs = Vec::new();
        for n in &names {
            let p = path::join(&dir, n);
            let st = std::fs::symlink_metadata(&p).unwrap();
            let rel = state.borrow_mut().norm(&p[root.len() + 1..]);
            let value = if st.file_type().is_symlink() {
                format!("link -> {}", state.borrow_mut().norm(&std::fs::read_link(&p).unwrap().to_string_lossy()))
            } else if st.is_dir() {
                dirs.push(p.clone());
                format!("dir {:o}", st.permissions().mode() & 0o777)
            } else {
                let data = std::fs::read(&p).unwrap();
                let shown = match std::str::from_utf8(&data) {
                    Ok(text) if data.len() <= 4000 => state.borrow_mut().norm(text),
                    _ => format!("sha256:{}", crate::py::hash::sha256_hex(&data)),
                };
                format!("file {:o} {}", st.permissions().mode() & 0o777, shown)
            };
            out.insert(rel, value);
        }
        // 栈是后进先出：倒着放，名字靠前的子目录先走；它的子目录又先于它后面的兄弟（和 os.walk 的先后一样）
        walk.extend(dirs.into_iter().rev());
    }
    out
}

/// 重放一个场景，返回哪些步骤和记下来的不一样
fn replay(scenario: &Dict) -> Vec<String> {
    let _reset = Reset;
    let name = scenario.at("name").py_str();
    let temp = Temp::new("scn");
    let tmp = crate::py::fs::gettempdir();
    let state = Rc::new(RefCell::new(State {
        root: temp.0.clone(),
        tmp_real: path::realpath(&tmp),
        tmp,
        fake: dict! {
            "processes_b64" => "MSAvc2Jpbi9sYXVuY2hkCg==", "comm_b64" => V::None, "failed" => List::new(), "display" => V::None, "archs_b64" => "YXJtNjQK",
            "host" => crate::list!["arm64", "26.0"], "feed_codex_b64" => V::None, "feed_claude_b64" => V::None, "feed_codes" => List::new(), "feed_code" => V::None,
            "pkg_codex_b64" => V::None, "pkg_claude_b64" => V::None, "cli_installed" => "2.0.0", "cli_latest" => "2.1.0", "cli_suffix" => " (Claude Code)",
            "cli_update_works" => true, "cli_body_b64" => V::None, "cli_run_rc" => V::None, "download_raises" => V::None, "rmtree_fails" => V::None, "curl" => List::new(),
        },
        hooks: Vec::new(),
        tokens: Vec::new(),
        calls: Vec::new(),
        downloads: Vec::new(),
        rmtree_saw: Vec::new(),
    }));
    let root = temp.0.clone();
    {
        let (s1, s2, s3, s4) = (state.clone(), state.clone(), state.clone(), state.clone());
        HOOKS.with(|h| {
            let mut h = h.borrow_mut();
            h.run = Some(Rc::new(move |args: &[String], folder: &str, timeout: f64, env: Option<&[(String, String)]>| {
                fake_run(&s1, args, folder, timeout, env)
            }));
            h.download = Some(Rc::new(move |url: &str, destination: &str, _folder: &str, package: bool| {
                fake_download(&s2, url, destination, package)
            }));
            h.rename = Some(Rc::new(move |source: &str, destination: &str| fake_rename(&s3, source, destination)));
            h.rmtree = Some(Rc::new(move |work: &str| {
                let fails = s4.borrow().fake.get("rmtree_fails").filter(|f| !f.is_none())?.py_str();
                if !path::basename(work).starts_with(&fails) {
                    return None;
                }
                let journal = path::join(&cu_root(false).unwrap(), "transaction.json");
                s4.borrow_mut().rmtree_saw.push(path::exists(&journal));
                Some(Err(std::io::Error::other("simulated cleanup failure")))
            }));
            h.host = Some(("arm64".into(), "26.0".into()));
            h.slept = Some(Vec::new());
        });
    }
    let mut wrong = Vec::new();
    let mut last_tree: BTreeMap<String, String> = BTreeMap::new();
    let mut want_tree: BTreeMap<String, String> = BTreeMap::new();
    let mut docs: HashMap<usize, V> = HashMap::new();
    let steps = scenario.list("steps").unwrap().items();
    for (index, step) in steps.iter().enumerate() {
        let step = step.as_dict().unwrap();
        let text = |k: &str| step.at(k).py_str();
        let here = |rel: &str| path::join(&root, rel);
        let mut differs = |what: &str, got: String, want: String| {
            if got != want {
                wrong.push(format!("{name} 第 {index} 步（{}）{what}\n   python: {want}\n   rust:   {got}", show(&dict! { "op" => step.at("op"), "action" => step.get("action"), "fn" => step.get("fn"), "label" => step.get("label") })));
            }
        };
        // 记下来的树是和上一步比的变化：攒成完整的一棵再比
        let mut check_tree = |want: &Dict, differs: &mut dyn FnMut(&str, String, String)| {
            for (k, v) in want.dict("tree").unwrap().items() {
                match v {
                    V::None => want_tree.remove(&*k),
                    v => want_tree.insert(k.to_string(), v.py_str()),
                };
            }
            let now = tree(&state);
            if now != want_tree {
                let changed: Vec<String> = now
                    .keys()
                    .chain(want_tree.keys())
                    .filter(|k| now.get(*k) != want_tree.get(*k))
                    .cloned()
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect();
                for k in changed {
                    differs(&format!("以后的文件 {k}"), format!("{:?}", now.get(&k)), format!("{:?}", want_tree.get(&k)));
                }
            }
            last_tree = now;
        };
        match text("op").as_str() {
            "world" => {
                let mut env = HashMap::new();
                env.insert("HOME".to_string(), root.clone());
                env.insert("CCA_HOME".to_string(), here(".cca"));
                for (k, v) in step.dict("env").unwrap().items() {
                    env.insert(k.to_string(), v.py_str().replace("<ROOT>", &root));
                }
                WORLD.with(|w| *w.borrow_mut() = Some(World { home: root.clone(), cca_home: here(".cca"), env }));
            }
            "env" => WORLD.with(|w| {
                let mut w = w.borrow_mut();
                let env = &mut w.as_mut().unwrap().env;
                match step.at("value") {
                    V::None => env.remove(&text("key")),
                    v => env.insert(text("key"), v.py_str().replace("<ROOT>", &root)),
                };
            }),
            "write" => write_file(
                &here(&text("path")),
                &test_blob(&step.at("b64")),
                step.get("mode").and_then(|m| m.as_int()).map(|m| m as u32),
                step.get("dirmode").and_then(|m| m.as_int()).map(|m| m as u32),
            ),
            "mkdir" => {
                let (p, mode) = (here(&text("path")), step.at("mode").as_int().unwrap() as u32);
                crate::py::fs::makedirs_mode(&p, mode).unwrap();
                crate::py::fs::chmod(&p, mode).unwrap();
            }
            "symlink" => crate::py::shutil::symlink(text("target").replace("<ROOT>", &root), &here(&text("path"))).unwrap(),
            "json_edit" => json_edit(&here(&text("path")), &step),
            "fake" => {
                state.borrow().fake.set(text("key"), step.at("value"));
                if text("key") == "host" {
                    let host = step.at("value").as_list().unwrap();
                    HOOKS.with(|h| h.borrow_mut().host = Some((host.at(0).py_str(), host.at(1).py_str())));
                }
            }
            "hook" => state.borrow_mut().hooks.push(Hook {
                on: text("on"),
                when: step.dict("when").unwrap(),
                once: step.truthy("once"),
                before: step.list("before").unwrap().items(),
                after: step.list("after").unwrap().items(),
                overwrite: step.truthy("overwrite"),
                raises: step.get("raise").filter(|r| !r.is_none()).map(|r| r.py_str()),
                fired: 0,
                seen: 0,
            }),
            "unhook" => state.borrow_mut().hooks.clear(),
            "forbid" => HOOKS.with(|h| {
                let mut h = h.borrow_mut();
                match text("what").as_str() {
                    "hash" => h.forbid_hash = step.truthy("on"),
                    _ => h.forbid_extract = step.truthy("on"),
                }
            }),
            "cu" => set_cu(client(&text("client"))),
            "cmd" => {
                let want = step.dict("want").unwrap();
                // 参数：原样的文字，或者前面某一步打出来的某个客户端的安装凭据
                let arg = match step.get("token").filter(|t| !t.is_none()) {
                    Some(reference) => {
                        let reference = reference.as_list().unwrap();
                        let doc = docs
                            .get(&(reference.at(0).as_int().unwrap() as usize))
                            .expect("那一步打出过状态文档")
                            .as_dict()
                            .unwrap();
                        let row = doc
                            .list("clients")
                            .unwrap()
                            .items()
                            .into_iter()
                            .map(|c| c.as_dict().unwrap())
                            .find(|c| c.at("id").py_str() == reference.at(1).py_str())
                            .unwrap();
                        row.at("install_token").py_str()
                    }
                    None => text("arg"),
                };
                {
                    let mut st = state.borrow_mut();
                    st.calls.clear();
                    st.downloads.clear();
                    st.rmtree_saw.clear();
                }
                HOOKS.with(|h| h.borrow_mut().slept = Some(Vec::new()));
                let mut printed = String::new();
                let result = client_updates(&text("action"), &arg, &mut printed);
                CU_BUDGET.with(|b| b.set(None));
                let (rc, stderr, raised) = match result {
                    Ok(()) => (0, String::new(), V::None),
                    Err(Fail::Die(msg)) => (1, format!("{msg}\n"), V::None),
                    Err(Fail::Exit(n)) => (n, String::new(), V::None),
                    Err(e) if e.is("PowerLoss") || e.is("KeyboardInterrupt") => (0, String::new(), V::from(class_of(&e))),
                    Err(e) => panic!("{name} 第 {index} 步出了没人接的错：{e:?}"),
                };
                if printed.starts_with('{') {
                    docs.insert(index, json::loads(&printed).unwrap());
                }
                let (stdout, stderr) = {
                    let mut st = state.borrow_mut();
                    (st.norm(&printed), st.norm(&stderr))
                };
                differs("退出码", rc.to_string(), want.at("rc").py_str());
                differs("抛出的异常", raised.py_repr(), want.at("raised").py_repr());
                differs("stdout", stdout, want.at("stdout").py_str());
                differs("stderr", stderr, want.at("stderr").py_str());
                check_tree(&want, &mut differs);
                let st = state.borrow();
                let (got_calls, want_calls) = (st.calls.clone(), want.list("calls").unwrap().items());
                for i in 0..got_calls.len().max(want_calls.len()) {
                    let one = |calls: &[V]| calls.get(i).map_or("（没有）".to_string(), |c| json::dumps(c, json::LINE));
                    if !got_calls.get(i).zip(want_calls.get(i)).is_some_and(|(a, b)| a.py_eq(b)) {
                        differs(&format!("起的第 {} 条命令", i + 1), one(&got_calls), one(&want_calls));
                    }
                }
                differs(
                    "下载过的地址",
                    format!("{:?}", st.downloads),
                    format!("{:?}", want.list("downloads").unwrap().items().iter().map(|u| u.py_str()).collect::<Vec<_>>()),
                );
                differs(
                    "删目录时事务记录还在不在",
                    format!("{:?}", st.rmtree_saw),
                    format!("{:?}", want.list("rmtree_saw").unwrap().items().iter().map(|b| b.truthy()).collect::<Vec<_>>()),
                );
                let slept = HOOKS.with(|h| h.borrow().slept.clone().unwrap_or_default());
                differs(
                    "睡了几秒",
                    format!("{slept:?}"),
                    format!("{:?}", want.list("slept").unwrap().items().iter().map(|n| n.as_pynum().unwrap()).collect::<Vec<_>>()),
                );
            }
            "call" => {
                let want = step.dict("want").unwrap();
                state.borrow_mut().calls.clear();
                HOOKS.with(|h| h.borrow_mut().slept = Some(Vec::new()));
                let extra = Dict::new();
                let got = outcome(match text("fn").as_str() {
                    "cu_download" => {
                        // 真的 cu_download：只有底下的 curl 是照剧本回的
                        let hook = HOOKS.with(|h| h.borrow_mut().download.take());
                        let dest = here(&text("dest"));
                        // 上一次留下的响应头：不清掉的话，这一次 curl 没写响应头时读到的是上一次的（stale 就是测这个）
                        if !step.truthy("stale") {
                            let _ = std::fs::remove_file(here("response.headers"));
                        }
                        let empty: Vec<String> = step.list("empty").unwrap().items().iter().map(|e| e.py_str()).collect();
                        let empty: Vec<&str> = empty.iter().map(String::as_str).collect();
                        let expected = step.at("expected_size");
                        let r = match step.at("url") {
                            V::Str(url) => cu_download(&url, &dest, &root, step.truthy("package"), Some(&expected), &empty),
                            other => cu_url_v(&other, step.truthy("package")).map(|_| None),
                        };
                        HOOKS.with(|h| h.borrow_mut().download = hook);
                        if let Ok(data) = std::fs::read(&dest) {
                            let mode = format!("{:o}", std::fs::metadata(&dest).unwrap().permissions().mode() & 0o777);
                            extra.set("dest", crate::list![V::from(crate::py::hash::sha256_hex(&data)), mode]);
                        }
                        r.map(V::from)
                    }
                    "cu_next_check" => {
                        let rows: Vec<Dict> = step.list("rows").unwrap().items().iter().map(|r| r.as_dict().unwrap()).collect();
                        cu_next_check(&rows).map(|v| match v {
                            // 有等着自动安装的：最多 15 分钟以后，记成和现在差多少
                            V::Float(f) if f >= 1e9 => V::from(format!("<T+{}>", num::round((f - time()) / 60.0) * 60)),
                            other => other,
                        })
                    }
                    "lock_twice" => (|| {
                        let p = here(&text("path"));
                        let _first = ClientUpdateLock::acquire(&p)?;
                        let _second = ClientUpdateLock::acquire(&p)?;
                        Ok(V::from("both"))
                    })(),
                    other => panic!("不认识的函数：{other}"),
                });
                // 下载下来的东西：对照数据里记的是内容，这里比摘要
                let want_dest = want.get("dest").map(|d| {
                    let d = d.as_list().unwrap();
                    V::List(crate::list![V::from(crate::py::hash::sha256_hex(test_blob(&d.at(0)))), d.at(1)])
                });
                if !same_outcome(&got, &want) {
                    differs(
                        "结果",
                        show(&got),
                        show(&Dict::from_pairs(want.items().into_iter().filter(|(k, _)| matches!(&**k, "ok" | "cu" | "err")))),
                    );
                }
                differs("下载下来的文件", V::from(extra.get("dest")).py_repr(), V::from(want_dest).py_repr());
                let st = state.borrow();
                let (got_calls, want_calls) = (st.calls.clone(), want.list("calls").unwrap().items());
                for i in 0..got_calls.len().max(want_calls.len()) {
                    let one = |calls: &[V]| calls.get(i).map_or("（没有）".to_string(), |c| json::dumps(c, json::LINE));
                    if !got_calls.get(i).zip(want_calls.get(i)).is_some_and(|(a, b)| a.py_eq(b)) {
                        differs(&format!("起的第 {} 条命令", i + 1), one(&got_calls), one(&want_calls));
                    }
                }
                drop(st);
                let slept = HOOKS.with(|h| h.borrow().slept.clone().unwrap_or_default());
                differs(
                    "睡了几秒",
                    format!("{slept:?}"),
                    format!("{:?}", want.list("slept").unwrap().items().iter().map(|n| n.as_pynum().unwrap()).collect::<Vec<_>>()),
                );
                check_tree(&want, &mut differs);
            }
            other => panic!("不认识的步骤：{other}"),
        }
    }
    let _ = last_tree;
    wrong
}

/// 整条路的场景：一个个重放。`CCA_CLIENTS_SCENARIO=名字里的一段` 只放名字对得上的
fn check_scenarios(v: &Dict, wrong: &mut Vec<String>) {
    let scenarios = v.list("scenarios").unwrap().items();
    assert!(scenarios.len() > 80);
    let only = std::env::var("CCA_CLIENTS_SCENARIO").ok();
    for s in &scenarios {
        let s = s.as_dict().unwrap();
        if only.as_ref().is_some_and(|o| !s.at("name").py_str().contains(o.as_str())) {
            continue;
        }
        LEGACY_FOUR.with(|c| c.set(true));
        wrong.extend(replay(&s));
        LEGACY_FOUR.with(|c| c.set(false));
    }
}

/// 对照数据的几组检查（为什么放在一个测试里见这个文件开头）。解压、整条路的场景只在 macOS 上比：数据是 Mac 上录的
/// （APFS 不分大小写、`/private/tmp`、装桌面 App 时不覆盖的改名 `renameatx_np`），桌面 App 的更新也只有 macOS 上有
/// （别的系统上 `cu_host` 就不行）；函数、网址的两组哪里都比
#[test]
fn like_python() {
    let v = vectors();
    let mut wrong = Vec::new();
    check_functions(&v, &mut wrong);
    if cfg!(target_os = "macos") {
        check_extract(&v, &mut wrong);
    }
    check_urljoin(&mut wrong);
    if cfg!(target_os = "macos") {
        check_scenarios(&v, &mut wrong);
    }
    assert!(wrong.is_empty(), "{} 处和 Python 不一样：\n{}", wrong.len(), wrong[..wrong.len().min(30)].join("\n"));
}

#[test]
fn update_lock_is_free_right_after_drop_while_a_forked_child_holds_a_copy() {
    // flock 的锁跟着打开的文件走：别的线程这时 fork 出来、还没 exec 的子进程手里有同一份描述符（close-on-exec 到 exec 才关）。
    // 放手只关描述符的话，锁要等那个子进程 exec 了才放开，这一阵同一个进程马上再拿就成了「另一项客户端更新正在进行」
    // （2026-12-02 发 3.9.3 时回归里 gemini_check_stage_install 撞上过：别的用例在并行起子进程）
    use std::os::fd::AsRawFd;
    let temp = Temp::new("lock");
    let p = path::join(&temp.0, "manager.lock");
    let held = ClientUpdateLock::acquire(&p).unwrap();
    let (mut forked, told) = std::io::pipe().unwrap();
    let spawner = std::thread::spawn(move || {
        let w = told.as_raw_fd();
        let mut cmd = std::process::Command::new("/usr/bin/true");
        // SAFETY: 子进程里只调 write、usleep（异步信号安全）：说一声分出来了，在 exec 以前拿着那份描述符一秒
        unsafe {
            std::os::unix::process::CommandExt::pre_exec(&mut cmd, move || {
                libc::write(w, b"x".as_ptr().cast(), 1);
                libc::usleep(1_000_000);
                Ok(())
            })
        };
        let status = cmd.status();
        drop(told);
        status.map(|s| s.success())
    });
    let mut b = [0u8; 1];
    std::io::Read::read_exact(&mut forked, &mut b).unwrap();
    drop(held);
    let again = ClientUpdateLock::acquire(&p).map(|_| ()).map_err(|e| format!("{e:?}"));
    assert_eq!(spawner.join().unwrap().ok(), Some(true));
    assert_eq!(again, Ok(()), "放手以后马上再拿");
}

#[test]
fn cca_chromium_check_stage_hot_upgrade_and_auto_install() {
    let _reset = Reset;
    let temp = Temp::new("cca-chromium");
    let cca_dir = path::join(&temp.0, ".cca");
    let env = HashMap::from([
        ("CCA_CLIENT_CLAUDE_APP".to_string(), String::new()),
        ("CCA_CLIENT_CODEX_APP".to_string(), String::new()),
        ("CCA_CLIENT_GEMINI_APP".to_string(), String::new()),
        ("PATH".to_string(), "/nonexistent".to_string()),
    ]);
    WORLD.with(|w| *w.borrow_mut() = Some(World { home: temp.0.clone(), cca_home: cca_dir.clone(), env }));

    let write_fake_chromium = |app_dir: &str, short_ver: &str| {
        let macos_dir = path::join_all(&[app_dir, "Contents", "MacOS"]);
        std::fs::create_dir_all(&macos_dir).unwrap();
        let plist = crate::py::plist::dumps_xml(&P::dict([
            ("CFBundleIdentifier", P::from(crate::cmd::browser::kernel::CCA_CHROMIUM_BUNDLE_ID)),
            ("CFBundleExecutable", P::from("Chromium")),
            ("CFBundleShortVersionString", P::from(short_ver)),
        ]))
        .unwrap();
        std::fs::write(path::join_all(&[app_dir, "Contents", "Info.plist"]), plist).unwrap();
        let bin = path::join(&macos_dir, "Chromium");
        std::fs::write(&bin, format!("chromium-{short_ver}").as_bytes()).unwrap();
        crate::py::fs::chmod(&bin, 0o755).unwrap();
    };

    let act = |action: &str, arg: &str| -> (Result<(), String>, Dict) {
        let mut printed = String::new();
        let result = match client_updates(action, arg, &mut printed) {
            Ok(()) => Ok(()),
            Err(Fail::Die(msg)) => Err(msg),
            Err(e) => panic!("{action} 出了没人接的错：{e:?}"),
        };
        let doc = json::loads(&printed).unwrap().as_dict().unwrap();
        let row = doc
            .list("clients")
            .unwrap()
            .items()
            .into_iter()
            .map(|c| c.as_dict().unwrap())
            .find(|c| c.at("id").py_str() == "cca-chromium")
            .expect("有 cca-chromium 这一行");
        (result, row)
    };
    let shown = |row: &Dict, k: &str| row.at(k).py_str();

    // 1. 未安装时只报 missing，不打扰用户
    let (res, row) = act("status", "");
    assert_eq!((res, shown(&row, "status")), (Ok(()), "missing".to_string()));

    // 2. 装上 159.0.8154.108-cca.1
    let kdir = crate::cmd::browser::kernel::kernel_dir_at(&cca_dir);
    let v1 = "159.0.8154.108-cca.1";
    let v1_app = path::join_all(&[&kdir, "versions", v1, "CCA Chromium.app"]);
    write_fake_chromium(&v1_app, "159.0.8154.108");
    crate::cmd::browser::kernel::write_pointer(
        &kdir,
        &dict! {
            "version" => v1,
            "chromium_version" => "159.0.8154.108",
            "bundle_rel_path" => format!("versions/{v1}/CCA Chromium.app"),
            "previous_version" => "",
        },
    )
    .unwrap();

    let dmg_v2 = b"fake-dmg-payload-159.0.8154.108-cca.2".to_vec();
    let sha_v2 = crate::py::hash::sha256_hex(&dmg_v2);
    let dmg_v3 = b"fake-dmg-payload-160.0.8200.10-cca.1".to_vec();
    let sha_v3 = crate::py::hash::sha256_hex(&dmg_v3);
    let active_tag = Rc::new(RefCell::new(v1.to_string()));
    let active_cr = Rc::new(RefCell::new("159.0.8154.108".to_string()));
    let active_dmg = Rc::new(RefCell::new(dmg_v2.clone()));
    let active_sha = Rc::new(RefCell::new(sha_v2.clone()));
    let (sig, downloads) = (Rc::new(RefCell::new("2".repeat(64))), Rc::new(Cell::new(0)));

    {
        let (tag_rc, cr_rc, dmg_rc, sha_rc) = (active_tag.clone(), active_cr.clone(), active_dmg.clone(), active_sha.clone());
        let cr_for_run = active_cr.clone();
        let (sig, downloads) = (sig.clone(), downloads.clone());
        let running_v1 = format!("1 /sbin/launchd\n88 {v1_app}/Contents/MacOS/Chromium --user-data-dir=/tmp/u\n");
        HOOKS.with(|h| {
            let mut h = h.borrow_mut();
            h.host = Some(("arm64".into(), "26.4".into()));
            h.slept = Some(Vec::new());
            h.download = Some(Rc::new(move |url: &str, dest: &str, _folder: &str, package: bool| {
                cu_url(url, package)?;
                let ver = tag_rc.borrow().clone();
                let cr = cr_rc.borrow().clone();
                let dmg = dmg_rc.borrow().clone();
                let sha = sha_rc.borrow().clone();
                let sig = sig.borrow().clone();
                if url.contains("/kernels/release.json?") {
                    let body = format!(
                        r#"{{"version":"{ver}","chromium_version":"{cr}","size":{},"sha256":"{sha}","url":"https://cca.r2.cloudflarestorage.com/cca-prod/kernels/CCA-Chromium-{ver}-macos-arm64.dmg?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Signature={sig}","catalog_url":"https://cca.r2.cloudflarestorage.com/cca-prod/kernels/fingerprint_catalog.json?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Signature={sig}"}}"#,
                        dmg.len()
                    );
                    std::fs::write(dest, body).unwrap();
                } else if url.contains("/kernels/fingerprint_catalog.json?") {
                    std::fs::write(dest, br#"{"os_versions":{"26":["26.4","26.5"]}}"#).unwrap();
                } else if url.contains(".dmg?") {
                    downloads.set(downloads.get() + 1);
                    std::fs::write(dest, &dmg).unwrap();
                    crate::py::fs::chmod(dest, 0o644).unwrap(); // 真的安装包是 curl 照 umask 建的
                    return Ok(None);
                } else {
                    panic!("unexpected url: {url}");
                }
                crate::py::fs::chmod(dest, 0o600).unwrap();
                Ok(None)
            }));
            h.run = Some(Rc::new(move |args: &[String], _folder: &str, _timeout: f64, _env: Option<&[(String, String)]>| {
                let ok = |s: &str| Ok(Done { rc: 0, stdout: s.as_bytes().to_vec(), stderr: Vec::new() });
                match args[0].as_str() {
                    "/usr/bin/hdiutil" if args.get(1).map(String::as_str) == Some("attach") => {
                        let mnt = &args[5];
                        write_fake_chromium(&path::join(mnt, "CCA Chromium.app"), &cr_for_run.borrow());
                        ok("")
                    }
                    "/usr/bin/hdiutil" if args.get(1).map(String::as_str) == Some("detach") => ok(""),
                    "/usr/bin/ditto" => {
                        let (src, dst) = (&args[1], &args[2]);
                        let ver = crate::cmd::browser::kernel::resolve_app_bundle(src).unwrap().3;
                        write_fake_chromium(dst, &ver);
                        ok("")
                    }
                    "/usr/bin/xattr" | "/usr/bin/codesign" => ok(""),
                    "/usr/bin/lipo" => ok("arm64\n"),
                    "/bin/ps" => ok(&running_v1),
                    other => panic!("unexpected command: {other} {args:?}"),
                }
            }));
        });
    }

    // 3. 远端还是 v1 -> current
    let (res, row) = act("check", "force");
    assert_eq!((res, shown(&row, "status")), (Ok(()), "current".to_string()));

    // 4. 远端发了 v2 -> staged
    let v2 = "159.0.8154.108-cca.2";
    *active_tag.borrow_mut() = v2.to_string();
    let (res, row) = act("check", "force");
    assert_eq!((res, shown(&row, "status")), (Ok(()), "staged".to_string()), "{}", show(&row));
    assert!(row.truthy("can_install"));
    let token = shown(&row, "install_token");
    assert!(hex64(&token));

    // 5. plan 给出热升级提示
    let mut plan = String::new();
    client_updates("plan", &token, &mut plan).unwrap();
    assert!(plan.contains("CU_LABEL=CCA-Chromium\n") && plan.contains(&format!("CU_VERSION={v2}\n")), "{plan}");
    assert!(plan.contains("已打开的浏览器窗口不受影响"), "{plan}");

    // 6. 旧窗口还在跑时也能直接热升级安装，并保留 previous_version 供回滚
    let (res, row) = act("install", &token);
    assert_eq!((res, shown(&row, "status")), (Ok(()), "updated".to_string()), "{}", show(&row));
    assert_eq!(shown(&row, "installed_version"), v2);
    let ptr = crate::cmd::browser::kernel::read_pointer(&kdir);
    assert_eq!(ptr.str("version").as_deref(), Some(v2));
    assert_eq!(ptr.str("previous_version").as_deref(), Some(v1));
    assert!(path::isdir(&path::join_all(&[&kdir, "versions", v2, "CCA Chromium.app"])));
    assert!(path::isdir(&v1_app), "上一版留着供回滚且正在跑的旧窗口不中断");
    assert!(path::isfile(&path::join(&kdir, "fingerprint_catalog.json")), "附带的指纹目录热更新落盘");

    // 7. 打开允许自动更新后发了 v3 -> check 直接自动热升级到 v3
    let (res, _) = act("auto-install", "on");
    assert_eq!(res, Ok(()));
    let v3 = "160.0.8200.10-cca.1";
    *active_tag.borrow_mut() = v3.to_string();
    *active_cr.borrow_mut() = "160.0.8200.10".to_string();
    *active_dmg.borrow_mut() = dmg_v3;
    *active_sha.borrow_mut() = sha_v3;
    let (res, row) = act("check", "force");
    assert_eq!((res, shown(&row, "status")), (Ok(()), "updated".to_string()), "{}", show(&row));
    assert_eq!(shown(&row, "installed_version"), v3);
    let ptr = crate::cmd::browser::kernel::read_pointer(&kdir);
    assert_eq!(ptr.str("version").as_deref(), Some(v3));
    assert_eq!(ptr.str("previous_version").as_deref(), Some(v2));

    // 8. 不看「允许自动更新」：有账号跟着自动更新内核就装
    let follow = |how: &str| {
        WORLD.with(|w| {
            w.borrow_mut().as_mut().unwrap().env.insert("CCA_TEST_KERNEL_FOLLOW".to_string(), how.to_string());
        });
    };
    let publish = |ver: &str| {
        let dmg = format!("fake-dmg-payload-{ver}").into_bytes();
        *active_tag.borrow_mut() = ver.to_string();
        *active_cr.borrow_mut() = crate::cmd::browser::kernel::extract_chromium_version(ver);
        *active_sha.borrow_mut() = crate::py::hash::sha256_hex(&dmg);
        *active_dmg.borrow_mut() = dmg;
    };
    let installed = |v: &str| path::isdir(&path::join_all(&[&kdir, "versions", v, "CCA Chromium.app"]));
    let (res, _) = act("auto-install", "off");
    assert_eq!(res, Ok(()));
    follow("yes");
    // 有一个账号停在 v2：清理旧版本时给它留着
    let held = path::join_all(&[&cca_dir, "codex", "accounts", "bob-example-com-000000"]);
    std::fs::create_dir_all(&held).unwrap();
    let rec = dict! { "id" => "0123456789abcdef", "kernel" => dict! { "auto" => false, "version" => v2 } };
    crate::py::fs::save_json(&path::join(&held, "browser.json"), &V::Dict(rec), Some(0o600), false).unwrap();
    let v4 = "160.0.8200.10-cca.2";
    publish(v4);
    // 后台的那一次只查内核，什么都不打印
    WORLD.with(|w| {
        let w = w.borrow();
        let state = path::join_all(&[&w.as_ref().unwrap().cca_home, "client-updates", "cca-chromium", "state.json"]);
        let d = crate::py::fs::load_quiet(&state).unwrap().as_dict().unwrap();
        d.set("checked_epoch", 0); // 上次检查是很久以前
        crate::py::fs::save_json(&state, &V::Dict(d), Some(0o600), false).unwrap();
    });
    let mut said = String::new();
    client_updates("check", "kernel", &mut said).unwrap();
    assert_eq!(said, "");
    let (_, row) = act("status", "");
    assert_eq!(
        (shown(&row, "status"), shown(&row, "installed_version")),
        ("updated".to_string(), v4.to_string()),
        "{}",
        show(&row)
    );
    assert!(installed(v4) && installed(v3) && installed(v2), "现在的、上一版、有账号停着的都留着");
    assert!(!installed(v1), "没人用的清掉");

    // 9. 账号都关了自动更新：只下载好，等确认。再查一次（下载地址换了签名）不重新下
    follow("off");
    let v5 = "160.0.8200.10-cca.3";
    publish(v5);
    let (res, row) = act("check", "force");
    assert_eq!((res, shown(&row, "status"), shown(&row, "installed_version")), (Ok(()), "staged".to_string(), v4.to_string()));
    assert!(shown(&row, "message").contains("都关了自动更新"), "{}", show(&row));
    let (token, got) = (shown(&row, "install_token"), downloads.get());
    // 4.1.0-beta.5 及以前下好的是 644、装不上：下次检查时收好、接着用，不重新下
    let package =
        WORLD.with(|w| path::join_all(&[&w.borrow().as_ref().unwrap().cca_home, "client-updates", "cca-chromium", "package.dmg"]));
    crate::py::fs::chmod(&package, 0o644).unwrap();
    assert!(!act("status", "").1.truthy("can_install"));
    *sig.borrow_mut() = "3".repeat(64);
    let (_, row) = act("check", "force");
    assert_eq!((shown(&row, "install_token"), downloads.get()), (token, got), "同一份安装包不重新下，凭据也不变");

    // 10. 有账号跟着了：装上；退回以后不再自动装退回过的那一版，也不说成有新版本
    follow("yes");
    let (_, row) = act("check", "force");
    assert_eq!((shown(&row, "installed_version"), downloads.get()), (v5.to_string(), got), "装的就是下载好的那一份");
    // 退回（rollback_at 最后写下的那一份；它还会真的验一遍签名，假的安装包过不了）
    let pointer = dict! {
        "version" => v4, "previous_version" => v5, "source" => "rollback",
        "bundle_rel_path" => path::join_all(&["versions", v4, "CCA Chromium.app"]),
    };
    crate::cmd::browser::kernel::write_pointer(&kdir, &pointer).unwrap();
    let (res, row) = act("check", "force");
    assert_eq!((res, shown(&row, "status"), shown(&row, "installed_version")), (Ok(()), "current".to_string(), v4.to_string()));
    assert!(shown(&row, "message").contains(v5) && row.at("available_version").py_str() == "None", "{}", show(&row));
    assert_eq!(downloads.get(), got);
    // 出了更新的就照常装
    let v6 = "161.0.8300.1-cca.1";
    publish(v6);
    let (_, row) = act("check", "force");
    assert_eq!((shown(&row, "installed_version"), shown(&row, "status")), (v6.to_string(), "updated".to_string()));

    // 11. GitHub 域名或缺少 AWS4-HMAC-SHA256 签名的地址对 CCA-Chromium 一律拒绝
    set_cu(&CU_CCA_CHROMIUM);
    assert!(cu_url("https://api.github.com/repos/rivia7/cca-chromium/releases?per_page=10", false).is_err());
    assert!(cu_url("https://github.com/rivia7/cca-chromium/releases/download/v1/CCA-Chromium.dmg", true).is_err());
    assert!(cu_url("https://cca.r2.cloudflarestorage.com/cca-prod/kernels/CCA-Chromium.dmg", true).is_err());
}
