//! 账号浏览器的资料（`cca-core browser-data …`，docs/dev/browser.md）：本机的备份和恢复、换一台 Mac 的导出和导入（默认 `CCA-Chromium`
//! 走钥匙串主密钥离线 SQLite `v11` 重加密，零 CDP 进程；Intel Mac 回退 `Google Chrome` 走无界面管道）、旧 Chrome 资料首次切换自动迁移、
//! 内核升级清编译缓存与 `_gui state` 里的 `browser`。辅助程序当黑盒跑，HOME 是临时的，每个沙箱有独立的主密钥。

use kit::chromefake::{self, cookie};
use kit::harness::{self, Ctx, Module, Need};
use kit::json::{self, Obj, Style, Value};
use kit::sandbox::{ident, ran, Ran, Sandbox};
use kit::{case, fsx, obj, spec};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MODULE: Module = Module {
    name: "browser_data",
    src: include_str!("browser_data.rs"),
    default: true,
    tests: &[
        case!(backup_then_restore_brings_back_the_same_profile),
        case!(keeps_the_newest_five_but_never_the_one_being_restored),
        case!(nothing_happens_while_the_accounts_chrome_is_open),
        case!(nothing_to_back_up_restore_or_export_and_api_accounts),
        case!(an_interrupted_swap_is_put_back),
        case!(export_then_import_on_another_mac),
        case!(the_file_the_passphrase_and_the_account_are_checked),
        case!(import_stops_when_chrome_does_not_keep_the_cookies),
        case!(a_cookie_chrome_refuses_is_counted_not_fatal),
        case!(gui_state_shows_the_profile_without_writing),
        case!(codex_and_agy_accounts_have_their_own),
        case!(legacy_chrome_cookies_migrate_automatically_and_kernel_upgrade_reconciles_profile),
        case!(the_browser_follows_the_slot),
        case!(a_switch_that_fails_keeps_the_logins),
        case!(logins_under_the_browsers_own_key_come_back),
        case!(a_chrome_account_imports_what_a_dedicated_one_exported),
        case!(team_commercial_quotas_zero_knowledge_vault_and_presigned_kernel).needs(MAC),
    ],
};

/// 账号浏览器装在这台 Mac 上的那一半（安装引导、`_gui state` 里账号的 browser）只在 macOS 上有：Linux 上这几个用例看到的是空的
const MAC: &[Need] = &[Need::MacOs];

pub const ALICE: &str = "alice@example.com";
pub const BOB: &str = "bob@example.com";
const API: &str = "直连";
const PASS: &str = "correct horse battery";

/// 假的 curl：往授权网关送的，`~/misdirected`（还有几次、回什么状态码）里还有次数就照它回、减一次；别的、次数用完了都交给真的
const MISDIRECTED: &str = r#"read -r n code at < "$HOME/misdirected"
case "$*" in *"${at:-$CCA_COMMERCIAL_ENDPOINT/}"*) ;; *) n=0 ;; esac
[ "$n" -gt 0 ] || exec /usr/bin/curl "$@"
echo "$((n - 1)) $code $at" > "$HOME/misdirected"
out=
while [ $# -gt 0 ]; do [ "$1" != -o ] || out=$2; shift; done
if [ -n "$out" ]; then echo 'not the gateway' > "$out"; printf '%s' "$code"; else printf 'not the gateway\n\n%s' "$code"; fi
"#;

/// 一台「Mac」：临时的 HOME 和 ~/.cca（三种工具的账号表），装好了假的 `CCA Chromium.app`，有沙箱自己的主密钥。账号启用了独立浏览器（[`Mac::enable`]）
/// 才用它，没启用的用本机的 Google Chrome：也备了一份假的，[`Mac::with_chrome`] 以后才算装了
pub struct Mac {
    pub sb: Sandbox,
    pub master_key: String,
    pub legacy_key: Vec<u8>,
    legacy_app: PathBuf,
    /// 这台上 bob 的账号表的键（两台的别名不一样）
    pub bob: String,
}

impl Mac {
    pub fn new(t: &mut Ctx, name: &str, bob_alias: &str) -> Mac {
        let mut sb = Sandbox::new(t, &format!("cca-browser-{name}-"));
        std::fs::create_dir(&sb.cca).expect("建 ~/.cca");
        let bob = format!("{bob_alias}(bob@example.com)");
        let api = obj! { "id" => "zhilian1", "base_url" => "https://api.example.com" };
        let table = obj! { ALICE => "US-A", bob.as_str() => "US-B", API => api };
        fsx::write(sb.cca.join("accounts.json"), json::dumps(&table, &Style::pretty()));
        fsx::write(sb.cca.join("codex.json"), json::dumps(&obj! { ALICE => "US-A", bob.as_str() => "US-B" }, &Style::pretty()));
        fsx::write(sb.cca.join("agy.json"), json::dumps(&obj! { ALICE => "US-A" }, &Style::pretty()));
        fsx::write(sb.cca.join("config.json"), "{}");
        let chromium_app = chromefake::install_cca_chromium(&sb.home.join("Apps"), &harness::tool());
        let legacy_app = chromefake::install(&sb.home.join("LegacyApps"), &harness::tool());
        sb.set_env("PATH", "/usr/bin:/bin")
            .set_env("LANG", "en_US.UTF-8")
            .set_env("CCA_CHROMIUM_APP", &chromium_app)
            .set_env("CCA_SYSTEM_CHROME_APP", "");
        let master_key = chromefake::cca_master_key(&sb.home);
        let legacy_key = chromefake::keychain_key(&sb.home);
        Mac { sb, master_key, legacy_key, legacy_app, bob }
    }

    /// 当作一台 Intel 的 Mac：没有独立浏览器的安装包，装着本机的 Google Chrome
    pub fn intel(&mut self) -> &mut Mac {
        let app = self.legacy_app.clone();
        self.sb.set_env("CCA_BROWSER_ARCH", "x86_64").set_env("CCA_CHROMIUM_APP", "").set_env("CCA_SYSTEM_CHROME_APP", app);
        self
    }

    /// 这台上装着本机的 Google Chrome
    pub fn with_chrome(mut self) -> Mac {
        let app = self.legacy_app.clone();
        self.sb.set_env("CCA_SYSTEM_CHROME_APP", app);
        self
    }

    /// 给这几个账号（工具、邮箱）启用独立浏览器：放进新建的一个 Team，用离线的凭证激活，不用起授权网关。凭证是 `commercial-issue` 签的，
    /// 账号的编号照文档另算（`kit::spec`）。给出 Team 的编号
    pub fn enable(&mut self, accounts: &[(&str, &str)]) -> String {
        let seed = format!("{}\n", "22".repeat(32));
        let go = |m: &Mac, args: &[&str], input: &str| lines(&ran(m.sb.helper(args).input(input).timeout(Duration::from_secs(60))));
        let public = go(self, &["commercial-issue", "pubkey"], &seed).remove(0);
        self.sb.set_env("CCA_KEYSTORE", "file").set_env("CCA_COMMERCIAL_PUBKEY", public);
        let who: Vec<String> = accounts.iter().map(|(tool, email)| format!("{tool}:{email}")).collect();
        let team = go(self, &["team-new", "个人组", "--device", "mac", "--accounts", &who.join(",")], "");
        let salt = fsx::read_json(self.sb.cca.join("teams").join(&team[0]).join("admin.json"))["salt"].str().to_string();
        let pids: Vec<String> = accounts.iter().map(|(tool, email)| spec::browser_pid(&salt, tool, email)).collect();
        let (tid, root, pids) = (team[0].as_str(), team[1].as_str(), pids.join(","));
        let args = ["commercial-issue", "bundle", "--tid", tid, "--root", root, "--plan", "pro", "--pids", &pids];
        let bundle = go(self, &args, &seed).remove(0);
        go(self, &["team-activate", "bundle", tid], &bundle);
        tid.to_string()
    }

    /// 账号目录（tool：claude、codex、agy）
    pub fn acc(&self, tool: &str, email: &str) -> PathBuf {
        let root = if tool == "claude" { self.sb.cca.clone() } else { self.sb.cca.join(tool) };
        root.join("accounts").join(ident(email))
    }

    pub fn live(&self, email: &str) -> PathBuf {
        self.acc("claude", email).join("chrome")
    }

    fn backups(&self, email: &str) -> PathBuf {
        self.acc("claude", email).join("browser-backups")
    }

    /// 跑 `cca-core browser-data 参数…`（Claude 的账号），stdin 是 input（口令）
    pub fn run(&self, args: &[&str], input: &str) -> Ran {
        self.run_tool("claude", args, input)
    }

    fn run_tool(&self, tool: &str, args: &[&str], input: &str) -> Ran {
        ran(self.sb.helper(["browser-data"].iter().chain(args)).env("CCA_TOOL", tool).input(input).timeout(Duration::from_secs(90)))
    }

    /// 接下来往授权网关送的 n 次，它前面的反向代理都不收（421，请求没有到网关）；别的照常
    pub fn misdirect(&mut self, n: usize) {
        self.in_front(n, 421);
    }

    /// 接下来往授权网关送的 n 次，都是它前面的反向代理回的：状态码 code，正文不是网关的
    pub fn in_front(&mut self, n: usize, code: u16) {
        self.sb.fake("curl", MISDIRECTED);
        let path = format!("{}:/usr/bin:/bin", self.sb.bin().display());
        self.sb.set_env("PATH", path);
        fsx::write(self.sb.home.join("misdirected"), format!("{n} {code}\n"));
    }

    /// 同 [`Mac::in_front`]，挡的是地址里有 at 的请求（Team 的同步服务器的 `/v1/team_put` 这种）
    pub fn in_front_of(&mut self, n: usize, code: u16, at: &str) {
        self.in_front(n, code);
        fsx::write(self.sb.home.join("misdirected"), format!("{n} {code} {at}\n"));
    }

    /// 还有几次没碰上
    pub fn misdirected(&self) -> String {
        fsx::read_text(self.sb.home.join("misdirected")).split_whitespace().next().unwrap_or_default().to_string()
    }

    /// 这台的 fake-chrome.log：每次起来一行
    pub fn launches(&self) -> Vec<Value> {
        let p = self.sb.home.join("fake-chrome.log");
        fsx::try_read_text(&p).unwrap_or_default().lines().map(|l| json::parse(l).expect("fake-chrome.log 的一行")).collect()
    }
}

/// 资料目录里放一份像样的：Cookie（tag 是内容）、偏好（上次没正常退出、登录了 Chrome）、书签、Local Storage、缓存、
/// 正在用的标记（别的机器上的，早就不算数了），一个指到外面的链接
pub fn fill(live: &Path, tag: &str) {
    fsx::write(live.join("Local State"), format!("{{\"tag\": \"{tag}\"}}"));
    fsx::write(
        live.join("Default/Preferences"),
        r#"{"profile": {"exit_type": "Crashed", "exited_cleanly": false}, "signin": {"allowed": true}}"#,
    );
    fsx::write(live.join("Default/Cookies"), format!("cookies-{tag}"));
    fsx::write(live.join("Default/Bookmarks"), format!("{{\"roots\": {{\"tag\": \"{tag}\"}}}}"));
    fsx::write(live.join("Default/Local Storage/leveldb/000003.log"), format!("ls-{tag}"));
    fsx::write(live.join("Default/Local Storage/leveldb/LOCK"), "");
    fsx::write(live.join("Default/Cache/Cache_Data/data_0"), vec![7u8; 4096]);
    fsx::write(live.join("Default/Code Cache/js/index"), "x");
    fsx::write(live.join("GrShaderCache/data_1"), "x");
    fsx::write(live.join("BrowserMetrics-spare.pma"), "x");
    let _ = std::fs::remove_file(live.join("SingletonLock"));
    std::os::unix::fs::symlink("some-other-mac.local-4242", live.join("SingletonLock")).expect("SingletonLock");
    let _ = std::fs::remove_file(live.join("Default/outside"));
    std::os::unix::fs::symlink("/etc", live.join("Default/outside")).expect("链接");
}

/// 备份里该有的文件（缓存、标记、指标、链接都不带）
const KEPT: &[&str] = &[
    "Default/Bookmarks",
    "Default/Cookies",
    "Default/Local Storage/leveldb/000003.log",
    "Default/Local Storage/leveldb/LOCK",
    "Default/Preferences",
    "Local State",
];

/// 目录下的普通文件（相对路径，排好序；不跟着链接走）
fn files(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("读 {}：{e}", dir.display())) {
            let p = e.expect("目录项").path();
            let m = std::fs::symlink_metadata(&p).expect("看文件");
            if m.is_dir() {
                walk(root, &p, out);
            } else if m.is_file() {
                out.push(p.strip_prefix(root).expect("在里面").to_string_lossy().into_owned());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// 备份目录里的东西：编号（照时间排好）和别的（中转的 .work-*、换下来的 .old-*）
fn listing(dir: &Path) -> (Vec<String>, Vec<String>) {
    let mut names: Vec<String> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.map(|e| e.expect("目录项").file_name().to_string_lossy().into_owned()).collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    names.into_iter().partition(|n| stamp_like(n))
}

/// 抽到的是哪一款都行：目录里的 Apple 芯片（M 系列，MacBook Neo 的 A18 Pro）
fn apple_chip(s: &str) -> bool {
    s.starts_with("Apple M") || s.starts_with("Apple A")
}

fn stamp_like(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 15
        && b[8] == b'-'
        && b[..15].iter().enumerate().all(|(i, c)| i == 8 || c.is_ascii_digit())
        && (b.len() == 15 || (b[15] == b'-' && b.len() > 16 && b[16..].iter().all(u8::is_ascii_digit)))
}

pub fn lines(r: &Ran) -> Vec<String> {
    assert_eq!(r.code, 0, "{r:?}");
    r.out.lines().map(String::from).collect()
}

/// 没做成：退出码 1，stdout 是一行「原因码\t原因」；给出原因
pub fn refused(r: &Ran, code: &str) -> String {
    assert_eq!(r.code, 1, "{r:?}");
    let (c, msg) = r.out.trim_end().split_once('\t').unwrap_or_else(|| panic!("stdout 不是「原因码\\t原因」：{r:?}"));
    assert_eq!(c, code, "{r:?}");
    assert!(!r.out.trim_end().contains('\n'), "只有一行：{r:?}");
    msg.to_string()
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("时间").as_secs_f64()
}

/// 这台机器的主机名（全名：Chrome 写进 SingletonLock 的那个）
fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: buf 够长，最后一个字节留着是 0
    unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len() - 1) };
    let end = buf.iter().position(|b| *b == 0).unwrap_or(0);
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

fn short_host() -> String {
    let h = hostname();
    let s = h.split('.').next().unwrap_or("").trim().to_string();
    if s.is_empty() {
        "cca".into()
    } else {
        s.chars().take(48).collect()
    }
}

/// 一个命令行里带着资料目录的进程（扮演开着这份资料的 Chrome），用完结束它
pub struct Holder(std::process::Child);

impl Holder {
    fn new(live: &Path) -> Holder {
        Holder(std::process::Command::new("/bin/sh").args(["-c", "sleep 60; :"]).arg(live).spawn().expect("起 sh"))
    }

    /// 这份资料像正被一个 Chrome 开着：起一个，`SingletonLock` 指向它
    pub fn open(live: &Path) -> Holder {
        let h = Holder::new(live);
        lock_to(live, h.0.id());
        h
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn lock_to(live: &Path, pid: u32) {
    let _ = std::fs::remove_file(live.join("SingletonLock"));
    std::os::unix::fs::symlink(format!("{}-{pid}", hostname()), live.join("SingletonLock")).expect("SingletonLock");
}

fn backup_meta(dir: &Path, id: &str) -> Value {
    fsx::read_json(dir.join(id).join("backup.json"))
}

fn backup_then_restore_brings_back_the_same_profile(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    let live = m.live(ALICE);
    fill(&live, "one");
    let r = m.run(&["backup", ALICE], "");
    let got = lines(&r);
    assert_eq!(got.len(), 4, "{r:?}");
    let id1 = got[0].clone();
    assert!(stamp_like(&id1), "编号是时间：{id1}");
    assert!(got[1].ends_with(" B") || got[1].ends_with(" KB"), "大小：{}", got[1]);
    assert_eq!((got[2].as_str(), got[3].as_str()), ("6", "0"), "6 个文件（缓存、标记、指标、链接不算），没清掉旧的");
    let dir = m.backups(ALICE);
    assert_eq!(files(&dir.join(&id1).join("profile")), KEPT, "备份里只有登录状态、偏好、书签、Local Storage");
    let meta = backup_meta(&dir, &id1);
    assert_eq!((meta["v"].i64(), meta["id"].str(), meta["files"].i64(), meta["auto"].is_null()), (1, id1.as_str(), 6, true));
    assert!(meta["at"].f64() > now() - 60.0 && meta["size"].i64() > 0);
    assert_eq!((fsx::mode(&dir), fsx::mode(dir.join(&id1).join("backup.json"))), (0o700, 0o600), "只给自己读写");
    let rec = fsx::read_json(m.acc("claude", ALICE).join("browser.json"));
    let rid = rec["id"].str().to_string();
    assert!(rid.len() == 16 && rid.bytes().all(|b| b.is_ascii_hexdigit()), "资料的编号：{rec}");
    assert!(
        rec["fingerprint"]["seed"].i64() != 0 && apple_chip(rec["fingerprint"]["chip"].str()),
        "固定 Apple Silicon 硬件指纹：{rec}"
    );
    assert_eq!((rec["device"].str(), rec["from"].is_null(), meta["profile"].str()), (short_host().as_str(), true, rid.as_str()));
    assert_eq!(fsx::mode(m.acc("claude", ALICE).join("browser.json")), 0o600);

    // 资料变了：Cookie 换了、多了一个文件、书签没了
    fsx::write(live.join("Default/Cookies"), "cookies-two");
    fsx::write(live.join("Default/new-file"), "new");
    std::fs::remove_file(live.join("Default/Bookmarks")).expect("删书签");
    let pick = lines(&m.run(&["pick", ALICE], ""));
    assert_eq!((pick[0].as_str(), pick[3].as_str()), (id1.as_str(), "手动备份"), "{pick:?}");
    let back = lines(&m.run(&["restore", ALICE, "latest"], ""));
    assert_eq!(back.len(), 3, "{back:?}");
    let auto = back[2].clone();
    assert!(back[0] == id1 && stamp_like(&auto) && auto != id1, "恢复了哪份、先自动备份的编号：{back:?}");
    assert_eq!(fsx::read_text(live.join("Default/Cookies")), "cookies-one", "换回那时候的登录状态");
    assert!(
        live.join("Default/Bookmarks").exists() && !live.join("Default/new-file").exists() && !live.join("Default/Cache").exists()
    );
    let prefs = fsx::read_json(live.join("Default/Preferences"));
    assert_eq!(
        (prefs.path(&["profile", "exit_type"]).str(), prefs.path(&["profile", "exited_cleanly"]).bool()),
        ("Normal", true),
        "标成上次是正常退出的：{prefs}"
    );
    assert!(prefs.path(&["signin", "allowed"]).bool(), "已有的资料不改 Chrome 自己的登录（改了会被登出）：{prefs}");
    assert_eq!(prefs.path(&["webrtc", "ip_handling_policy"]).str(), "disable_non_proxied_udp", "照常写账号专属的偏好");
    assert_eq!(fsx::mode(&live), 0o700);
    let am = backup_meta(&dir, &auto);
    assert_eq!(am["auto"].str(), "restore", "{am}");
    assert_eq!(fsx::read_text(dir.join(&auto).join("profile/Default/Cookies")), "cookies-two", "恢复前的那一份留着");
    assert_eq!(fsx::read_json(m.acc("claude", ALICE).join("browser.json"))["id"].str(), rid, "编号跟着资料走，不变");
    // 换错了还能换回来：按编号恢复刚才自动备份的那一份
    let again = lines(&m.run(&["restore", ALICE, &auto], ""));
    assert_eq!(again[0], auto);
    assert_eq!(fsx::read_text(live.join("Default/Cookies")), "cookies-two");
    assert!(live.join("Default/new-file").exists());
    let (ids, other) = listing(&dir);
    assert_eq!((ids.len(), other), (3, Vec::<String>::new()), "三份备份，没有留下中转的目录：{ids:?}");
}

fn keeps_the_newest_five_but_never_the_one_being_restored(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    fill(&m.live(ALICE), "one");
    let mut made = Vec::new();
    for i in 0..6 {
        let got = lines(&m.run(&["backup", ALICE], ""));
        assert_eq!(got[3], if i < 5 { "0" } else { "1" }, "第 {} 份：{got:?}", i + 1);
        made.push(got[0].clone());
    }
    let dir = m.backups(ALICE);
    let (ids, _) = listing(&dir);
    assert_eq!(ids.len(), 5, "留最近的 5 份：{ids:?}");
    assert!(!ids.contains(&made[0]), "最早的那份清掉了");
    // 恢复最旧的那份（第 5 新的）：恢复前自动备份一份，要恢复的这份不清掉
    let back = lines(&m.run(&["restore", ALICE, "5"], ""));
    assert_eq!(back[0], made[1]);
    let (ids, _) = listing(&dir);
    assert!(ids.len() == 6 && ids.contains(&made[1]) && ids.contains(&back[2]), "{ids:?}");
    let got = lines(&m.run(&["backup", ALICE], ""));
    assert_eq!(got[3], "2", "下一次备份照常清到 5 份");
    assert_eq!(listing(&dir).0.len(), 5);
    let r = m.run(&["pick", ALICE, "6"], "");
    refused(&r, "browser_none");
    refused(&m.run(&["restore", ALICE, "20260101-000000"], ""), "browser_none");
    refused(&m.run(&["restore", ALICE, "../../x"], ""), "browser_none");
}

fn nothing_happens_while_the_accounts_chrome_is_open(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    let live = m.live(ALICE);
    fill(&live, "one");
    chromefake::write_sqlite_jar(&live, &m.master_key, &[cookie("sid", "v", ".example.com", -1.0)]);
    let id = lines(&m.run(&["backup", ALICE], ""))[0].clone();
    let chrome = Holder::open(&live);
    for args in [vec!["backup", ALICE], vec!["restore", ALICE, id.as_str()]] {
        let why = refused(&m.run(&args, ""), "browser_open");
        assert!(why.contains("alice@example.com 的 Chrome 还开着"), "{why}");
    }
    let file = m.sb.home.join("a.ccab");
    refused(&m.run(&["export", ALICE, &file.to_string_lossy()], PASS), "browser_open");
    assert!(!file.exists() && m.launches().is_empty(), "开着的时候不导出、不起 Chrome");
    assert_eq!(listing(&m.backups(ALICE)), (vec![id.clone()], Vec::new()), "没多出备份、没换资料");
    drop(chrome);
    // 那个进程已经没了（Chrome 被强制退出、留下的标记）：照常备份
    lines(&m.run(&["backup", ALICE], ""));
    // 进程号被别的程序拿去了（命令行里没有这份资料）：也不算开着
    lock_to(&live, std::process::id());
    lines(&m.run(&["backup", ALICE], ""));
}

fn nothing_to_back_up_restore_or_export_and_api_accounts(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    let why = refused(&m.run(&["backup", ALICE], ""), "browser_empty");
    assert!(why.contains("还没用过"), "{why}");
    refused(&m.run(&["restore", ALICE], ""), "browser_none");
    refused(&m.run(&["pick", ALICE, "latest"], ""), "browser_none");
    let file = m.sb.home.join("a.ccab").to_string_lossy().into_owned();
    refused(&m.run(&["export", ALICE, &file], PASS), "browser_empty");
    let st = lines(&m.run(&["status", ALICE], ""));
    assert_eq!(st[0], "Claude 账号「alice@example.com」的浏览器资料");
    assert!(st[1].contains("还没用过") && st.iter().any(|l| l.contains("备份") && l.contains("还没有")), "{st:?}");
    assert!(!m.acc("claude", ALICE).join("browser.json").exists(), "什么都没做的时候不建记录");
    let why = refused(&m.run(&["backup", API], ""), "api_account");
    assert!(why.contains("第三方 API 账号"), "{why}");
    refused(&m.run(&["frob", ALICE], ""), "browser_usage");
    refused(&m.run(&["export", ALICE], PASS), "browser_usage");
    refused(&m.run(&["export", ALICE, &file, "--forse"], PASS), "browser_usage");
    // 起过一次、有了东西以后
    fill(&m.live(ALICE), "one");
    lines(&m.run(&["backup", ALICE], ""));
    let st = lines(&m.run(&["status", ALICE], ""));
    assert!(
        st[1].contains("资料编号") && st.iter().any(|l| l.trim_start().starts_with("1  ") && l.ends_with("手动备份")),
        "{st:?}"
    );
}

fn an_interrupted_swap_is_put_back(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    let live = m.live(ALICE);
    fill(&live, "one");
    lines(&m.run(&["backup", ALICE], ""));
    // 换到一半进程没了：原来的资料在 .old-<号>，资料目录不在；中转的目录也留着
    let mut gone = std::process::Command::new("/usr/bin/true").spawn().expect("起 true");
    let dead = gone.id();
    gone.wait().expect("等 true");
    let dir = m.backups(ALICE);
    std::fs::rename(&live, dir.join(format!(".old-{dead}"))).expect("挪走");
    fsx::write(dir.join(format!(".work-{dead}-3/udd/Default/Cookies")), "x");
    // 另一个还在跑的（这个测试自己）：不动它的
    let mine = dir.join(format!(".work-{}-0", std::process::id()));
    fsx::write(mine.join("x"), "x");
    lines(&m.run(&["status", ALICE], ""));
    assert_eq!(fsx::read_text(live.join("Default/Cookies")), "cookies-one", "原来的资料换回来了");
    let (_, other) = listing(&dir);
    assert_eq!(other, vec![format!(".work-{}-0", std::process::id())], "没跑完的中转目录删掉，还在跑的不动");
}

/// 一份要导出的资料：四条 SQLite `v11` Cookie（会话的、一天后过期的、几秒后就过期的、分区的），书签、Local Storage、
/// IndexedDB、Session Storage（各带不该导出的 LOCK / LOG），还有不导出的历史
pub fn exported_profile(m: &Mac, soon: f64) -> Vec<Obj> {
    let live = m.live("bob@example.com");
    fill(&live, "a");
    let mut part = cookie("__Host-part", "p-1", "embed.example.com", now() + 86400.0);
    part.insert("partitionKey", obj! { "topLevelSite" => "https://top.example.com", "hasCrossSiteAncestor" => false });
    let jar = vec![
        cookie("sessionKey", "sk-secret-value-1", ".claude.example.com", now() + 86400.0),
        cookie("sid", "session-only-2", "chat.example.com", -1.0),
        cookie("soon", "soon-gone-3", ".example.com", soon),
        part,
    ];
    chromefake::write_sqlite_jar(&live, &m.master_key, &jar);
    fsx::write(live.join("Default/Local Storage/leveldb/MANIFEST-000001"), "manifest");
    fsx::write(live.join("Default/Local Storage/leveldb/CURRENT"), "MANIFEST-000001\n");
    fsx::write(live.join("Default/Local Storage/leveldb/LOG"), "log");
    fsx::write(live.join("Default/IndexedDB/https_claude.ai_0.indexeddb.leveldb/000004.ldb"), "idb-secret-4");
    fsx::write(live.join("Default/IndexedDB/https_claude.ai_0.indexeddb.leveldb/LOCK"), "");
    fsx::write(live.join("Default/Session Storage/000005.ldb"), "ss-secret-5");
    fsx::write(live.join("Default/Session Storage/LOG"), "ss-log");
    fsx::write(live.join("Default/History"), "history-secret");
    jar
}

/// 一条 Cookie 里的一项（字符串；没有是空的）
fn field<'a>(c: &'a Obj, k: &str) -> &'a str {
    c.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

/// 照这台的钥匙串主密钥读资料目录里的 SQLite `v11` Cookie：名字 → 值
pub fn jar_values(m: &Mac, live: &Path) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = chromefake::read_sqlite_jar(live, &m.master_key)
        .iter()
        .map(|c| (field(c, "name").to_string(), field(c, "value").to_string()))
        .collect();
    v.sort();
    v
}

/// 导出（口令在 stdin，另外给辅助程序一个没设 close-on-exec 的 9 号描述符：像 bash 拿着的启动锁）
fn export(m: &Mac, file: &Path, extra: &[&str]) -> Ran {
    let lock = std::fs::File::create(m.sb.home.join("launch.lock")).expect("建锁文件");
    let mut args = vec!["browser-data", "export", m.bob.as_str()];
    let f = file.to_string_lossy().into_owned();
    args.push(&f);
    args.extend_from_slice(extra);
    ran(m.sb.helper(&args).env("CCA_TOOL", "claude").input(PASS).fd(9, OwnedFd::from(lock)).timeout(Duration::from_secs(90)))
}

fn export_then_import_on_another_mac(t: &mut Ctx) {
    let mut a = Mac::new(t, "a", "工作");
    let mut b = Mac::new(t, "b", "办公");
    for m in [&mut a, &mut b] {
        m.enable(&[("claude", BOB)]);
    }
    let soon = now() + 2.5;
    let jar = exported_profile(&a, soon);
    let live_a = a.live("bob@example.com");
    let before = fsx::read(live_a.join("Default/Cookies"));
    let file = a.sb.home.join("导出/工作 浏览器资料.ccab");
    std::fs::create_dir_all(file.parent().unwrap()).expect("建目录");
    let r = export(&a, &file, &[]);
    let got = lines(&r);
    assert_eq!(got.len(), 4, "{r:?}");
    assert_eq!(
        (got[0].as_str(), got[1].as_str(), got[2].as_str()),
        (file.to_str().unwrap(), "4", "6"),
        "四条 Cookie、六个站点存储文件（含书签、Local Storage、IndexedDB、Session Storage）：{got:?}"
    );
    let bytes = fsx::read(&file);
    assert!(bytes.starts_with(b"CCAB") && fsx::mode(&file) == 0o600, "只给自己读写");
    for secret in ["sk-secret-value-1", "session-only-2", "manifest", "roots", "idb-secret-4", "ss-secret-5", "history-secret"] {
        assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()), "文件里没有明文：{secret}");
    }
    assert_eq!(fsx::read(live_a.join("Default/Cookies")), before, "账号自己的资料不动");
    assert!(a.launches().is_empty(), "CCA-Chromium 纯离线 SQLite 导出，不起任何无界面浏览器进程");
    let work = a.acc("claude", "bob@example.com").join("browser-backups");
    assert_eq!(listing(&work), (Vec::new(), Vec::new()), "没有留下中转目录");
    let rec_a = fsx::read_json(a.acc("claude", "bob@example.com").join("browser.json"));

    // 另一台：口令对才看得到是谁的
    let f = file.to_string_lossy().into_owned();
    let peek = lines(&b.run(&["peek", &f], PASS));
    assert_eq!(peek.len(), 6, "{peek:?}");
    assert_eq!(
        (peek[0].as_str(), peek[1].as_str(), peek[2].as_str(), peek[4].as_str(), peek[5].as_str()),
        ("claude", "bob@example.com", "工作", short_host().as_str(), "4")
    );
    let why = refused(&b.run(&["peek", &f], "wrong horse battery"), "browser_pass");
    assert!(why.contains("口令不对"), "{why}");
    // 那一台的 SQLite v11 Cookie 文件原样拷过来是解不开的（每台 Mac 的钥匙串主密钥不一样）
    assert!(chromefake::read_sqlite_jar(&live_a, &b.master_key).is_empty());
    let live_b = b.live("bob@example.com");
    fill(&live_b, "b");
    chromefake::write_sqlite_jar(&live_b, &b.master_key, &[cookie("old", "old-b", ".example.com", -1.0)]);
    while now() < soon + 0.3 {
        std::thread::sleep(Duration::from_millis(100));
    }
    let r = b.run(&["import", &b.bob, &f], PASS);
    let got = lines(&r);
    assert_eq!(got.len(), 4, "{r:?}");
    assert_eq!((got[0].as_str(), got[1].as_str(), got[2].as_str()), ("3", "1", "0"), "写进去三条，一条在路上过期了：{got:?}");
    let auto = got[3].clone();
    let mut want: Vec<(String, String)> =
        jar.iter().filter(|c| field(c, "name") != "soon").map(|c| (field(c, "name").into(), field(c, "value").into())).collect();
    want.sort();
    assert_eq!(jar_values(&b, &live_b), want, "这一台的 CCA-Chromium 钥匙串主密钥读得出来");
    assert!(chromefake::read_sqlite_jar(&live_b, &a.master_key).is_empty(), "是用这一台的主密钥重新加密成 v11 的");
    let part = chromefake::read_sqlite_jar(&live_b, &b.master_key)
        .into_iter()
        .find(|c| field(c, "name") == "__Host-part")
        .expect("分区的");
    assert_eq!(part.get("partitionKey").map(|p| p["topLevelSite"].str()), Some("https://top.example.com"), "分区 Cookie 带着分区");
    for f in [
        "Default/Bookmarks",
        "Default/Local Storage/leveldb/000003.log",
        "Default/Local Storage/leveldb/MANIFEST-000001",
        "Default/Local Storage/leveldb/CURRENT",
        "Default/IndexedDB/https_claude.ai_0.indexeddb.leveldb/000004.ldb",
        "Default/Session Storage/000005.ldb",
    ] {
        assert_eq!(fsx::read(live_b.join(f)), fsx::read(live_a.join(f)), "{f} 原样带过来");
    }
    for f in [
        "Default/Local Storage/leveldb/LOCK",
        "Default/Local Storage/leveldb/LOG",
        "Default/IndexedDB/https_claude.ai_0.indexeddb.leveldb/LOCK",
        "Default/Session Storage/LOG",
        "Default/History",
        "Local State",
        "Default/Cache",
    ] {
        assert!(!live_b.join(f).exists(), "{f} 不带");
    }
    let prefs = fsx::read_json(live_b.join("Default/Preferences"));
    assert!(
        !prefs.path(&["signin", "allowed"]).bool()
            && !prefs.path(&["signin", "allowed_on_next_startup"]).bool()
            && prefs.path(&["browser", "has_seen_welcome_page"]).bool()
            && prefs.path(&["webrtc", "ip_handling_policy"]).str() == "disable_non_proxied_udp",
        "新建的资料：关掉登录同步、照常写账号专属的偏好：{prefs}"
    );
    let rec = fsx::read_json(b.acc("claude", "bob@example.com").join("browser.json"));
    assert_eq!((rec["id"].str(), rec["device"].str()), (rec_a["id"].str(), rec_a["device"].str()), "编号跟着资料走");
    assert_eq!(rec["created"], rec_a["created"]);
    assert_eq!(
        (rec["fingerprint"]["seed"].i64(), rec["fingerprint"]["webgl_renderer"].str(), rec["fingerprint"]["chip"].str()),
        (rec_a["fingerprint"]["seed"].i64(), rec_a["fingerprint"]["webgl_renderer"].str(), rec_a["fingerprint"]["chip"].str()),
        "固定的 Apple Silicon 硬件指纹身份跟着跨机导入走：{rec}"
    );
    assert!(
        rec["from"]["device"].str() == short_host()
            && rec["from"]["at"].f64() > now() - 60.0
            && rec["from"]["made"].f64() < rec["from"]["at"].f64() + 1.0,
        "{rec}"
    );
    let dir_b = b.backups("bob@example.com");
    let am = backup_meta(&dir_b, &auto);
    assert_eq!(am["auto"].str(), "import");
    assert_eq!(chromefake::read_sqlite_jar(&dir_b.join(&auto).join("profile"), &b.master_key).len(), 1, "原来的先自动备份了一份");
    assert!(b.launches().is_empty(), "CCA-Chromium 纯离线 SQLite 导入与读回核对，不起任何无界面浏览器进程");
    assert_eq!(listing(&dir_b), (vec![auto.clone()], Vec::new()), "中转的目录删掉了");
    // 导入的那一份也能备份、恢复（换回导入以前的）
    let back = lines(&b.run(&["restore", &b.bob, &auto], ""));
    assert_eq!(back[0], auto);
    assert_eq!(jar_values(&b, &live_b), vec![("old".to_string(), "old-b".to_string())]);
}

fn the_file_the_passphrase_and_the_account_are_checked(t: &mut Ctx) {
    let mut a = Mac::new(t, "a", "工作");
    let mut b = Mac::new(t, "b", "工作");
    for m in [&mut a, &mut b] {
        m.enable(&[("claude", BOB)]);
    }
    exported_profile(&a, now() + 86400.0);
    let home = a.sb.home.clone();
    let file = home.join("x.ccab");
    let f = file.to_string_lossy().into_owned();
    let short =
        ran(a.sb.helper(["browser-data", "export", a.bob.as_str(), f.as_str()]).input("short").timeout(Duration::from_secs(60)));
    assert!(refused(&short, "browser_short").contains("至少 8 个字符"));
    lines(&export(&a, &file, &[]));
    let why = refused(&export(&a, &file, &[]), "browser_exists");
    assert!(why.contains("--force"), "已经有了不覆盖：{why}");
    lines(&export(&a, &file, &["--force"]));
    refused(&export(&a, &home, &["--force"]), "browser_exists");
    // 独立浏览器的登录状态离线读得出来：这会儿没装着它也导得出
    let r = ran(a
        .sb
        .helper(["browser-data", "export", a.bob.as_str(), &format!("{f}.2")])
        .env("CCA_CHROMIUM_APP", home.join("nowhere.app"))
        .input(PASS)
        .timeout(Duration::from_secs(60)));
    assert_eq!(lines(&r)[1], "4");
    // 钥匙串主密钥对不上（例如换了钥匙串且没有旧 Chrome 可兜底）：读不出 Cookie，不导出一份空的
    let live_a = a.live("bob@example.com");
    let saved_jar = fsx::read(live_a.join("Default/Cookies"));
    chromefake::write_sqlite_jar(&live_a, &"f".repeat(64), &[cookie("sid", "v", ".example.com", now() + 3600.0)]);
    fsx::write(live_a.join("cca-kernel-state.json"), r#"{"kernel_id": "cca-chromium"}"#);
    assert!(refused(&export(&a, &home.join("y.ccab"), &[]), "browser_empty").contains("钥匙串"));
    // Google Chrome 存的：要它自己才读得出来，这台上没装
    std::fs::remove_file(live_a.join("cca-kernel-state.json")).expect("删记号");
    assert!(refused(&export(&a, &home.join("y.ccab"), &[]), "no_chrome").contains("Google Chrome"));
    fsx::write_mode(live_a.join("Default/Cookies"), saved_jar, 0o600);

    // 导到别的账号、别的工具：不收
    let why = refused(&b.run(&["import", ALICE, &f], PASS), "browser_mismatch");
    assert!(why.contains("bob@example.com 的浏览器资料，不是 alice@example.com"), "{why}");
    let why = refused(&b.run_tool("codex", &["import", &b.bob, &f], PASS), "browser_mismatch");
    assert!(why.contains("claude") && why.contains("ChatGPT"), "{why}");
    refused(&b.run(&["import", &b.bob, &f], "wrong horse battery"), "browser_pass");
    let bytes = fsx::read(&file);
    let cut = home.join("cut.ccab");
    fsx::write(&cut, &bytes[..bytes.len() - 10]);
    refused(&b.run(&["import", &b.bob, &cut.to_string_lossy()], PASS), "browser_pass");
    let mut flipped = bytes.clone();
    let last = flipped.len() - 1;
    flipped[last] ^= 1;
    fsx::write(&cut, &flipped);
    refused(&b.run(&["import", &b.bob, &cut.to_string_lossy()], PASS), "browser_pass");
    let mut newer = bytes.clone();
    newer[4] = 2;
    fsx::write(&cut, &newer);
    refused(&b.run(&["import", &b.bob, &cut.to_string_lossy()], PASS), "browser_newer");
    fsx::write(&cut, "{\"cookies\": []}");
    refused(&b.run(&["import", &b.bob, &cut.to_string_lossy()], PASS), "browser_foreign");
    refused(&b.run(&["import", &b.bob, &home.join("missing.ccab").to_string_lossy()], PASS), "browser_foreign");
    assert!(b.launches().is_empty(), "都没起浏览器");
    assert!(!b.live("bob@example.com").exists() && !b.acc("claude", "bob@example.com").join("browser.json").exists());
    // 都对：还没用过浏览器的账号也能导入
    let got = lines(&b.run(&["import", &b.bob, &f], PASS));
    assert_eq!((got[0].as_str(), got[3].as_str()), ("4", ""), "原来没有资料：不用先备份：{got:?}");
    assert_eq!(jar_values(&b, &b.live("bob@example.com")).len(), 4);
}

fn import_stops_when_chrome_does_not_keep_the_cookies(t: &mut Ctx) {
    // Intel (x86_64) Mac 未装 CCA-Chromium 时回退 Google Chrome 的无界面 CDP 管道导出/导入，核验写盘失败时原资料不动
    let mut a = Mac::new(t, "a", "工作");
    let mut b = Mac::new(t, "b", "工作");
    for m in [&mut a, &mut b] {
        m.intel();
    }
    let live_a = a.live("bob@example.com");
    fill(&live_a, "a");
    let jar = vec![
        cookie("sessionKey", "sk-secret-value-1", ".claude.example.com", now() + 86400.0),
        cookie("sid", "session-only-2", "chat.example.com", -1.0),
        cookie("c3", "v3", ".example.com", now() + 86400.0),
        cookie("c4", "v4", "sub.example.com", now() + 86400.0),
        cookie("c5", "v5", "sub.example.com", now() + 86400.0),
    ];
    chromefake::write_jar(&live_a, &a.legacy_key, &jar);
    let file = a.sb.home.join("x.ccab");
    assert_eq!(lines(&export(&a, &file, &[]))[1], "4", "Chrome 一打开就丢掉没有到期日的");
    let launched = a.launches();
    assert_eq!(launched.len(), 1, "Intel 回退时起了一次无界面 Google Chrome：{launched:?}");
    let argv: Vec<&str> = launched[0]["argv"].list().iter().map(|v| v.str()).collect();
    for want in
        ["--headless=new", "--remote-debugging-pipe", "--proxy-server=http://127.0.0.1:9", "--no-first-run", "--disable-sync"]
    {
        assert!(argv.contains(&want), "{want}：{argv:?}");
    }
    assert!(!argv.iter().any(|x| x.starts_with("--remote-debugging-port") || x.contains("mock-keychain")), "{argv:?}");
    assert_eq!(launched[0]["fds"], Value::List(Vec::new()), "继承来的描述符（启动锁）没交给 Chrome");

    let f = file.to_string_lossy().into_owned();
    let live_b = b.live("bob@example.com");
    fill(&live_b, "b");
    chromefake::write_jar(&live_b, &b.legacy_key, &[cookie("old", "old-b", ".example.com", -1.0)]);
    let before = fsx::read(live_b.join("Default/Cookies"));
    for (mode, said) in [
        ("nowrite", "没把 Cookie 写进磁盘"),
        ("lose-one", "写进去 4 条 Cookie，核对时 Chrome 只读回 3 条：没换上"),
        ("crash", "不是正常退出的"),
    ] {
        fsx::write(b.sb.home.join("fake-chrome-mode"), format!("{mode}\n"));
        let r = b.run(&["import", &b.bob, &f], PASS);
        assert!(refused(&r, "browser_chrome").contains(said), "{mode}：{r:?}");
        assert_eq!(fsx::read(live_b.join("Default/Cookies")), before, "{mode}：没换上，原来的资料不动");
        assert_eq!(listing(&b.backups("bob@example.com")), (Vec::new(), Vec::new()), "{mode}：没备份、没留下中转的目录");
    }
}

fn a_cookie_chrome_refuses_is_counted_not_fatal(t: &mut Ctx) {
    let a = Mac::new(t, "a", "工作");
    let mut b = Mac::new(t, "b", "工作");
    b.enable(&[("claude", BOB)]);
    exported_profile(&a, now() + 86400.0);
    let live_a = a.live("bob@example.com");
    let mut jar = chromefake::read_sqlite_jar(&live_a, &a.master_key);
    let mut odd = cookie("odd", "v", "plain.example.com", -1.0);
    odd.insert("sameSite", "None"); // SameSite=None 却不是 Secure：离线注入照样不收
    jar.push(odd);
    chromefake::write_sqlite_jar(&live_a, &a.master_key, &jar);
    let file = a.sb.home.join("x.ccab");
    assert_eq!(lines(&export(&a, &file, &[]))[1], "5");
    let got = lines(&b.run(&["import", &b.bob, &file.to_string_lossy()], PASS));
    assert_eq!((got[0].as_str(), got[1].as_str(), got[2].as_str()), ("4", "0", "1"), "那一条不收、计数不停：{got:?}");
    assert!(!jar_values(&b, &b.live("bob@example.com")).iter().any(|(n, _)| n == "odd"));
}

fn gui_state_shows_the_profile_without_writing(t: &mut Ctx) {
    let a = Mac::new(t, "a", "工作");
    let mut b = Mac::new(t, "b", "工作");
    b.enable(&[("claude", BOB)]);
    exported_profile(&a, now() + 86400.0);
    let file = a.sb.home.join("x.ccab");
    lines(&export(&a, &file, &[]));
    fill(&b.live("bob@example.com"), "b");
    let auto = lines(&b.run(&["import", &b.bob, &file.to_string_lossy()], PASS))[3].clone();
    fill(&b.live(ALICE), "alice"); // 用过，还没定编号（cca 2026-12 以前打开过的）
    let snap = files(&b.sb.cca);
    let r = ran(b.sb.helper(["gui-state"]).env("CCA_RO", "1").input("").timeout(Duration::from_secs(60)));
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(files(&b.sb.cca), snap, "只读：一个文件都没多（没建记录）");
    let st = json::parse(&r.out).expect("gui-state 是 JSON");
    let acct = |key: &str| {
        st["tools"].list().iter().find(|t| t["id"].str() == "claude").expect("claude")["accounts"]
            .list()
            .iter()
            .find(|x| x["key"].str() == key)
            .unwrap_or_else(|| panic!("没有 {key}"))
            .clone()
    };
    let mac = cfg!(target_os = "macos");
    let bob = acct(&b.bob);
    let rec = fsx::read_json(b.acc("claude", "bob@example.com").join("browser.json"));
    let br = &bob["browser"];
    assert_eq!(bob["can"]["browser"].bool(), mac, "macOS 上的官方账号才有");
    if mac {
        assert_eq!(
            (br["id"].str(), br["device"].str(), br["used"].bool(), br["keep"].i64()),
            (rec["id"].str(), rec["device"].str(), true, 5),
            "{br}"
        );
        assert!(apple_chip(br["chip"].str()), "只读带出固定的 Apple Silicon 档位：{br}");
        assert_eq!(br["created_epoch"].i64(), rec["created"].f64().floor() as i64);
        assert_eq!(
            (br["from"]["device"].str(), br["from"]["at_epoch"].i64()),
            (short_host().as_str(), rec["from"]["at"].f64().floor() as i64),
            "{br}"
        );
        let bk = &br["backups"].list()[0];
        assert_eq!((bk["id"].str(), bk["auto"].str(), br["backups"].list().len()), (auto.as_str(), "import", 1), "{br}");
        assert!(bk["at_epoch"].i64() > 0 && bk["size"].i64() > 0 && bk["files"].i64() == 6, "{bk}");
        let al = acct(ALICE);
        assert_eq!(
            (al["browser"]["id"].is_null(), al["browser"]["used"].bool(), al["browser"]["backups"].list().len()),
            (true, true, 0),
            "{al}"
        );
    }
    if mac {
        // 启用了的用独立浏览器，已经好了；没启用的用 Google Chrome，这台上没装：差的是哪一步
        assert_eq!((br["kind"].str(), br["setup"]["ready"].bool(), br["offer"].is_null()), ("cca-chromium", true, true), "{br}");
        let al = acct(ALICE)["browser"].clone();
        assert!(al["kind"].is_null() && !al["setup"]["ready"].bool() && al["offer"].is_null(), "{al}");
        // 装着 Google Chrome 的：打得开，另外说怎么换成独立浏览器；机型、配置是独立浏览器才有的
        let b = b.with_chrome();
        let r = ran(b.sb.helper(["gui-state"]).env("CCA_RO", "1").input("").timeout(Duration::from_secs(60)));
        let st = json::parse(&lines(&r).join("\n")).expect("gui-state 是 JSON");
        let claude = st["tools"].list().iter().find(|t| t["id"].str() == "claude").expect("claude").clone();
        let al = claude["accounts"].list().iter().find(|x| x["key"].str() == ALICE).expect("alice")["browser"].clone();
        assert_eq!((al["kind"].str(), al["setup"]["ready"].bool()), ("system-chrome", true), "{al}");
        assert!(al["chip"].is_null() && al["config"].is_null() && !al["offer"]["ready"].bool(), "{al}");
        assert!(al["offer"]["action"].as_str().is_some() && al["offer"]["why"].as_str().is_some(), "{al}");
    }
    let api = acct(API);
    assert!(!api["can"]["browser"].bool() && api["browser"].is_null(), "第三方 API 账号没有账号专属的浏览器：{api}");
}

fn codex_and_agy_accounts_have_their_own(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    for (tool, label) in [("codex", "ChatGPT"), ("agy", "Gemini")] {
        let acc = m.acc(tool, ALICE);
        fill(&acc.join("chrome"), tool);
        let got = lines(&m.run_tool(tool, &["backup", ALICE], ""));
        assert_eq!(files(&acc.join("browser-backups").join(&got[0]).join("profile")), KEPT, "{tool}");
        let st = lines(&m.run_tool(tool, &["status", ALICE], ""));
        assert_eq!(st[0], format!("{label} 账号「alice@example.com」的浏览器资料"));
        fsx::write(acc.join("chrome/Default/Cookies"), "changed");
        lines(&m.run_tool(tool, &["restore", ALICE], ""));
        assert_eq!(fsx::read_text(acc.join("chrome/Default/Cookies")), format!("cookies-{tool}"), "{tool}");
        assert!(acc.join("browser.json").exists(), "{tool} 的账号有自己的记录");
    }
    assert!(!m.acc("claude", ALICE).exists(), "同一个邮箱的 Claude 账号不受影响");
}

fn legacy_chrome_cookies_migrate_automatically_and_kernel_upgrade_reconciles_profile(t: &mut Ctx) {
    let mut m = Mac::new(t, "m", "工作").with_chrome();
    m.enable(&[("claude", BOB)]);

    // 1. 旧版 Google Chrome 资料：Cookie 用旧 Chrome 的钥匙串加密，本机装有 Google Chrome.app
    let live = m.live("bob@example.com");
    fill(&live, "legacy");
    chromefake::write_jar(
        &live,
        &m.legacy_key,
        &[
            cookie("sessionKey", "sk-migrated-1", ".claude.example.com", now() + 86400.0),
            cookie("cf_clearance", "cf-migrated-2", ".claude.ai", now() + 3600.0),
        ],
    );
    let r = ran(m.sb.helper(["browser-profile", "prepare", &m.bob, "America/Los_Angeles"]).timeout(Duration::from_secs(60)));
    assert_eq!(r.code, 0, "{r:?}");
    assert!(r.out.contains("B_KIND=cca-chromium") && r.out.contains("B_IDENTITY=") && r.out.contains("B_OSCRYPT="), "{}", r.out);
    assert!(r.err.contains("工作 换成 CCA-Chromium 打开：登录状态搬过来了（2 条 Cookie）"), "{}", r.err);

    // 自动留下一份 auto=migrate 的备份，正式资料的 Cookie 换成了 cca 的主密钥加密的
    let bdir = m.backups("bob@example.com");
    let (ids, _) = listing(&bdir);
    assert_eq!(ids.len(), 1, "留了一份迁移前自动备份：{ids:?}");
    assert_eq!(backup_meta(&bdir, &ids[0])["auto"].str(), "migrate");
    assert_eq!(chromefake::read_jar(&bdir.join(&ids[0]).join("profile"), &m.legacy_key).len(), 2, "备份保留旧 Chrome 原始库");
    assert!(chromefake::read_jar(&live, &m.legacy_key).is_empty(), "不再是旧 Chrome 的密钥");
    assert_eq!(
        jar_values(&m, &live),
        vec![("cf_clearance".to_string(), "cf-migrated-2".to_string()), ("sessionKey".to_string(), "sk-migrated-1".to_string())]
    );
    assert_eq!(m.launches().len(), 1, "仅首次切换时起过一次无界面旧 Chrome 读取明文");

    // 冷启动写出 0600 的 cca-identity.json 与一次性 .oscrypt-*.key
    let id_path = live.join("cca-identity.json");
    assert_eq!(fsx::mode(&id_path), 0o600);
    let id_doc = fsx::read_json(&id_path);
    assert!(
        id_doc["enabled"].bool()
            && id_doc["seed"].i64() != 0
            && id_doc["timezone"].str() == "America/Los_Angeles"
            && id_doc["window_label"].str().contains("工作")
            && id_doc["webrtc_mode"].str() == "disable_non_proxied_udp"
            && id_doc["anti_tamper_mode"].bool()
            && !id_doc["canvas_noise"].bool()
            && !id_doc["audio_noise"].bool()
            && !id_doc["client_rects_noise"].bool()
            && !id_doc["fonts_noise"].bool(),
        "默认干净隔离配置不注入破坏标准 Web API 的噪声：{id_doc}"
    );
    let oscrypt_files: Vec<PathBuf> = std::fs::read_dir(&live)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy();
            n.starts_with(".oscrypt-") && n.ends_with(".key")
        })
        .collect();
    assert_eq!(oscrypt_files.len(), 1, "生成一次性 0600 的 OSCrypt 密钥文件：{oscrypt_files:?}");
    assert_eq!(fsx::mode(&oscrypt_files[0]), 0o600);
    std::fs::remove_file(&oscrypt_files[0]).unwrap();

    // 2. 内核跨大版本升级（159 -> 160）：清理编译好的着色器/V8 字节码缓存、保留登录状态与书签，并对齐 follow_kernel 的 brand_version
    let rec_path = m.acc("claude", "bob@example.com").join("browser.json");
    let mut rec = fsx::read_json(&rec_path);
    {
        let fp = rec.as_obj_mut().unwrap().get_mut("fingerprint").unwrap().as_obj_mut().unwrap();
        fp.insert("follow_kernel", true);
        fp.insert("brand_version", "158.0.7999.1");
    }
    fsx::write_mode(&rec_path, json::dumps(&rec, &Style::pretty()), 0o600);
    fsx::write(live.join("Default/GPUCache/data_0"), "gpu");
    fsx::write(live.join("Default/Code Cache/js/idx"), "v8");
    fsx::write(live.join("GrShaderCache/shader_0"), "gr");

    let app_160 = chromefake::install_cca_chromium_version(&m.sb.home.join("Apps160"), "160.0.8200.10", &harness::tool());
    m.sb.set_env("CCA_CHROMIUM_APP", &app_160);
    let r2 = ran(m.sb.helper(["browser-profile", "prepare", &m.bob]).timeout(Duration::from_secs(60)));
    assert_eq!(r2.code, 0, "{r2:?}");
    assert_eq!(m.launches().len(), 1, "已迁入 SQLite v11 的资料后续准备绝不再起旧 Chrome");
    assert!(
        !live.join("Default/GPUCache").exists()
            && !live.join("Default/Code Cache").exists()
            && !live.join("GrShaderCache").exists(),
        "跨内核版本升级自动清掉编译缓存"
    );
    assert!(live.join("Default/Bookmarks").exists() && jar_values(&m, &live).len() == 2, "Cookie 与书签完好保留");
    let id_doc_160 = fsx::read_json(&id_path);
    assert!(
        id_doc_160.get("brand_version").and_then(Value::as_str).is_none_or(|bv| bv.starts_with("160.")),
        "follow_kernel 自动清掉跨大版本的旧 brand_version：{id_doc_160}"
    );

    // 3. 旧版带噪声的 v1 记录自动升级为干净策略（保留 seed 与 chip）；「时区跟出口」关闭时不强制改写浏览器语言，开启时按出口国家对齐
    let bob_acc = m.acc("claude", "bob@example.com");
    fsx::write_mode(
        bob_acc.join("health.json"),
        json::dumps(&obj! { "ip" => "198.51.100.8", "country" => "JP" }, &Style::pretty()),
        0o600,
    );
    let mut legacy_rec = fsx::read_json(&rec_path);
    {
        legacy_rec.as_obj_mut().unwrap().insert("cfg", obj! { "src" => "own", "at" => 1 }); // 说过用这台自己的：不跟着 Team 换
        let fp = legacy_rec.as_obj_mut().unwrap().get_mut("fingerprint").unwrap().as_obj_mut().unwrap();
        fp.remove("fp_v");
        fp.insert("seed", 424_242_424);
        fp.insert("chip", "Apple M3 Pro");
        fp.insert("canvas_noise", true);
        fp.insert("audio_noise", true);
        fp.insert("client_rects_noise", true);
        fp.insert("fonts_noise", true);
        fp.insert("anti_tamper_mode", false);
    }
    fsx::write_mode(&rec_path, json::dumps(&legacy_rec, &Style::pretty()), 0o600);

    // 关闭「时区跟出口」（wanted_tz 为空）：不输出非空 B_LANG / B_ACCEPT_LANG，cca-identity.json 不写 languages，且旧记录原地升为 fp_v=3（改用这台的真实硬件：
    // 这里读不出来，网站看到的照留着的那一款）
    let r_tz_off = ran(m.sb.helper(["browser-profile", "prepare", &m.bob]).timeout(Duration::from_secs(60)));
    assert_eq!(r_tz_off.code, 0, "{r_tz_off:?}");
    assert!(
        r_tz_off.out.contains("B_LANG=''") && r_tz_off.out.contains("B_ACCEPT_LANG=''"),
        "关闭时区跟出口时不改写启动语言参数：{}",
        r_tz_off.out
    );
    let upgraded_rec = fsx::read_json(&rec_path);
    assert_eq!(
        (
            upgraded_rec["fingerprint"]["fp_v"].i64(),
            upgraded_rec["fingerprint"]["seed"].i64(),
            upgraded_rec["fingerprint"]["chip"].str(),
            upgraded_rec["fingerprint"]["anti_tamper_mode"].bool(),
            upgraded_rec["fingerprint"]["canvas_noise"].bool(),
            upgraded_rec["fingerprint"]["audio_noise"].bool(),
            upgraded_rec["fingerprint"]["client_rects_noise"].bool(),
            upgraded_rec["fingerprint"]["fonts_noise"].bool(),
            upgraded_rec["fingerprint"]["hardware_mode"].str(),
        ),
        (3, 424_242_424, "Apple M3 Pro", true, false, false, false, false, "host"),
        "旧版 v1 噪声记录自动升级为干净配置并保留固定硬件身份：{upgraded_rec}"
    );
    let id_tz_off = fsx::read_json(&id_path);
    assert!(
        id_tz_off.get("languages").is_none()
            && id_tz_off["webrtc_public_ip"].str() == "198.51.100.8"
            && id_tz_off["anti_tamper_mode"].bool()
            && !id_tz_off["canvas_noise"].bool()
            && !id_tz_off["fonts_noise"].bool(),
        "关闭时区跟出口时 cca-identity.json 不强制覆写 languages：{id_tz_off}"
    );
    for e in std::fs::read_dir(&live).unwrap() {
        let p = e.unwrap().path();
        if p.file_name().unwrap().to_string_lossy().starts_with(".oscrypt-") {
            let _ = std::fs::remove_file(p);
        }
    }

    // 开启「时区跟出口」（传入有效出口时区 Asia/Tokyo）：同步对齐出口时区与出口国家语言
    let r_tz_on = ran(m.sb.helper(["browser-profile", "prepare", &m.bob, "Asia/Tokyo"]).timeout(Duration::from_secs(60)));
    assert_eq!(r_tz_on.code, 0, "{r_tz_on:?}");
    assert!(
        r_tz_on.out.contains("B_LANG=ja-JP") && r_tz_on.out.contains("B_ACCEPT_LANG=ja-JP,ja,en-US,en"),
        "开启时区跟出口时同步对齐出口国家语言：{}",
        r_tz_on.out
    );
    let id_tz_on = fsx::read_json(&id_path);
    assert_eq!(id_tz_on["timezone"].str(), "Asia/Tokyo");
    assert_eq!(id_tz_on["languages"].as_list().unwrap()[0].str(), "ja-JP");
    for e in std::fs::read_dir(&live).unwrap() {
        let p = e.unwrap().path();
        if p.file_name().unwrap().to_string_lossy().starts_with(".oscrypt-") {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// 没启用独立浏览器的账号用本机的 Google Chrome，启用了换成 CCA-Chromium，移出来又换回去：登录状态两头都跟着走，换以前自动备份
fn the_browser_follows_the_slot(t: &mut Ctx) {
    let m = Mac::new(t, "m", "工作");
    let open =
        |m: &Mac| ran(m.sb.helper(["browser-profile", "prepare", &m.bob, "America/Los_Angeles"]).timeout(Duration::from_secs(60)));
    let app = |m: &Mac| -> String {
        let r = ran(m.sb.helper(["browser-kernel", "path", &m.bob]).timeout(Duration::from_secs(60)));
        r.out.split('\t').next().unwrap_or("").trim().to_string()
    };
    // 没装：停下，说清楚两条路，不退回系统默认的浏览器
    let why = refused(&open(&m), "no_chrome");
    assert!(why.contains("没有装 Google Chrome") && why.contains("cca browser setup"), "{why}");
    assert_eq!(app(&m), "");
    // 登录页给还没加到这台上的账号用（没写账号）：加上以后没有名额，也是用 Google Chrome
    let fresh = |m: &Mac| lines(&ran(m.sb.helper(["browser-setup", "-"]).timeout(Duration::from_secs(60))))[1].clone();
    assert_eq!(fresh(&m), "BS_OPENS=''");

    let mut m = m.with_chrome();
    assert_eq!((app(&m).as_str(), fresh(&m).as_str()), ("system-chrome", "BS_OPENS=system-chrome"));
    let live = m.live(BOB);
    fill(&live, "mine");
    let jar =
        [cookie("sessionKey", "sk-1", ".claude.example.com", now() + 86400.0), cookie("sid", "s-2", "chat.example.com", -1.0)];
    let want = vec![("sessionKey".to_string(), "sk-1".to_string())]; // 没有到期日的浏览器重开一次就丢，搬不搬都一样
    chromefake::write_jar(&live, &m.legacy_key, &jar);
    let before = fsx::read(live.join("Default/Cookies"));
    let r = open(&m);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""), "和正式版一样打开，没有另外要传的");
    assert!(!live.join("cca-identity.json").exists() && fsx::read(live.join("Default/Cookies")) == before);
    let prefs = fsx::read_json(live.join("Default/Preferences"));
    assert_eq!(prefs.path(&["webrtc", "ip_handling_policy"]).str(), "disable_non_proxied_udp", "{prefs}");

    // 启用了：换成独立浏览器，原来的登录状态搬过去
    let tid = m.enable(&[("claude", BOB)]);
    assert_eq!(app(&m), "cca-chromium");
    let r = open(&m);
    assert!(r.code == 0 && r.out.contains("B_KIND=cca-chromium") && r.err.contains("登录状态搬过来了（1 条 Cookie）"), "{r:?}");
    assert_eq!(jar_values(&m, &live), want);
    assert_eq!(open(&m).err, "", "搬好了，不再说");
    chromefake::write_sqlite_jar(&live, &m.master_key, &jar); // 在独立浏览器里又登录了一遍
    let bdir = m.backups(BOB);
    let first = listing(&bdir).0;
    assert_eq!(first.len(), 1);
    assert_eq!(chromefake::read_jar(&bdir.join(&first[0]).join("profile"), &m.legacy_key).len(), 2, "备份的是换以前的");

    // 名额拿走了：换回 Google Chrome，登录状态搬回来，只搬一次
    lines(&ran(m.sb.helper(["team-browser-profile", &tid, "rm", "claude:bob@example.com"]).timeout(Duration::from_secs(60))));
    assert_eq!(app(&m), "system-chrome");
    let r = open(&m);
    assert!(
        r.code == 0 && r.out.is_empty() && r.err.contains("工作 换成 Google Chrome 打开：登录状态搬过来了（1 条 Cookie）"),
        "{r:?}"
    );
    let got = chromefake::read_jar(&live, &m.legacy_key);
    assert_eq!(got.len(), 2, "没有到期日的也交给它，开不开得下去是它的事");
    assert!(got.iter().any(|c| field(c, "value") == "sk-1"), "Google Chrome 自己的钥匙串读得出来");
    let both = listing(&bdir).0;
    assert_eq!(both.len(), 2);
    let saved = both.iter().find(|id| !first.contains(id)).expect("又备份了一份");
    assert_eq!(backup_meta(&bdir, saved)["auto"].str(), "migrate");
    assert_eq!(chromefake::read_sqlite_jar(&bdir.join(saved).join("profile"), &m.master_key).len(), 2);
    assert!(live.join("Default/Bookmarks").exists(), "别的都留着");
    let again = open(&m);
    assert_eq!((again.code, again.err.as_str(), listing(&bdir).0.len()), (0, "", 2), "已经换回来了");
}

/// 换浏览器时没搬成、搬到一半断了：登录状态都还在。第一次先不打开、说清楚，再来一次接着搬；一直搬不成的才照样打开，原来的在备份里，换回它又能再搬
fn a_switch_that_fails_keeps_the_logins(t: &mut Ctx) {
    let mut m = Mac::new(t, "m", "工作").with_chrome();
    let tid = m.enable(&[("claude", BOB)]);
    let (live, bdir) = (m.live(BOB), m.backups(BOB));
    let store = live.join("Default/Cookies");
    let open =
        |m: &Mac| ran(m.sb.helper(["browser-profile", "prepare", &m.bob, "America/Los_Angeles"]).timeout(Duration::from_secs(60)));
    let slot = |m: &Mac, verb: &str| {
        lines(&ran(m.sb.helper(["team-browser-profile", &tid, verb, "claude:bob@example.com"]).timeout(Duration::from_secs(60))));
    };
    let chrome = |m: &Mac, mode: &str| fsx::write(m.sb.home.join("fake-chrome-mode"), mode);
    let in_chrome = |m: &Mac| {
        let mut v: Vec<String> = chromefake::read_jar(&live, &m.legacy_key).iter().map(|c| field(c, "value").to_string()).collect();
        v.sort();
        v
    };
    let jar = [
        cookie("sessionKey", "sk-1", ".claude.example.com", now() + 86400.0),
        cookie("device", "d-2", "chat.example.com", now() + 86400.0),
    ];
    let want = vec![("device".to_string(), "d-2".to_string()), ("sessionKey".to_string(), "sk-1".to_string())];
    assert_eq!(open(&m).code, 0);
    chromefake::write_sqlite_jar(&live, &m.master_key, &jar);

    // 名额拿走了，Chrome 起不来：先不打开，什么都没动
    slot(&m, "rm");
    chrome(&m, "dead");
    let before = fsx::read(&store);
    let why = refused(&open(&m), "browser_chrome");
    assert!(why.contains("工作 这次要换成 Google Chrome 打开，CCA-Chromium 里的登录状态没搬过来：Chrome 提前退出了"), "{why}");
    assert!(why.contains("先没有打开") && why.contains("再打开一次会重新搬"), "{why}");
    assert_eq!((fsx::read(&store) == before, listing(&bdir)), (true, (Vec::new(), Vec::new())));
    // Chrome 写不进去的一样不动；好了就搬过来
    chrome(&m, "nowrite");
    fsx::write(live.join("cca-kernel-state.json"), r#"{"kernel_id": "cca-chromium"}"#);
    assert!(refused(&open(&m), "browser_chrome").contains("Chrome 没把 Cookie 写进磁盘"));
    assert!(fsx::read(&store) == before);
    chrome(&m, "");
    let r = open(&m);
    assert!(r.code == 0 && r.err.contains("登录状态搬过来了（2 条 Cookie）"), "{r:?}");
    assert_eq!(in_chrome(&m), ["d-2", "sk-1"]);
    // 搬好了、没来得及记下就断了：再来一次，库里已经是 Chrome 自己的，不动它
    fsx::write(live.join("cca-kernel-state.json"), r#"{"kernel_id": "cca-chromium"}"#);
    let r = open(&m);
    assert_eq!((r.code, r.err.as_str(), listing(&bdir).0.len()), (0, "", 1));
    assert_eq!(in_chrome(&m), ["d-2", "sk-1"]);

    // 又启用了，可这台上没装 Chrome、读不出它存的：第一次不打开，第二次照样打开，说备份在哪
    slot(&m, "add");
    let app = m.legacy_app.clone();
    m.sb.set_env("CCA_SYSTEM_CHROME_APP", "");
    let why = refused(&open(&m), "browser_chrome");
    assert!(why.contains("Google Chrome 里的登录状态没搬过来：这台 Mac 上没有装 Google Chrome"), "{why}");
    let had = listing(&bdir).0;
    let r = open(&m);
    let now_have = listing(&bdir).0;
    let saved = now_have.iter().find(|id| !had.contains(id)).expect("照样打开以前备份了一份").clone();
    assert!(
        r.code == 0
            && r.out.contains("B_KIND=cca-chromium")
            && r.err.contains("照样打开了，要重新登录一次")
            && r.err.contains("browser restore")
            && r.err.contains(&saved),
        "{r:?}"
    );
    // 浏览器一打开就把读不懂的删光。装上 Chrome，换回那份备份，再打开就搬过来了
    chromefake::write_sqlite_jar(&live, &m.master_key, &[]);
    m.sb.set_env("CCA_SYSTEM_CHROME_APP", app);
    lines(&m.run(&["restore", &m.bob, &saved], ""));
    let r = open(&m);
    assert!(r.code == 0 && r.err.contains("工作 换成 CCA-Chromium 打开：登录状态搬过来了（2 条 Cookie）"), "{r:?}");
    assert_eq!(jar_values(&m, &live), want);

    // cca 在钥匙串里的那把密钥没了：没换浏览器也一样，先说清楚，第二次照样打开；以后新登录的照常
    let key = m.sb.cca.join("secrets/cca-browser-safe-storage");
    std::fs::remove_file(&key).expect("删掉密钥");
    let why = refused(&open(&m), "browser_chrome");
    assert!(why.contains("工作 的登录状态读不出来：钥匙串里 cca 的那把密钥换过了"), "{why}");
    assert!(open(&m).err.contains("照样打开了"));
    chromefake::write_sqlite_jar(&live, &chromefake::cca_master_key(&m.sb.home), &jar);
    assert_eq!((open(&m).code, open(&m).err), (0, String::new()));
    std::fs::remove_file(&key).expect("删掉密钥");
    slot(&m, "rm");
    let why = refused(&open(&m), "browser_chrome");
    assert!(why.contains("登录状态没搬过来：钥匙串里 cca 的那把密钥没有了"), "{why}");
    assert!(open(&m).err.contains("照样打开了"));
    assert_eq!((open(&m).code, open(&m).err), (0, String::new()), "换好了，不再说");
}

/// CCA-Chromium 没拿到 cca 给的密钥（4.1.13 及以前把密钥文件删得太早，常常这样）就用钥匙串里它自己的一把存，也不会说。请它自己读得出来：自己点的
/// 导出照样导得出；没换浏览器，再打开一次就换回 cca 的，一条不丢；移出了名额的照样搬到 Google Chrome
fn logins_under_the_browsers_own_key_come_back(t: &mut Ctx) {
    let mut m = Mac::new(t, "m", "工作");
    let mut other = Mac::new(t, "b", "工作");
    let tid = m.enable(&[("claude", BOB)]);
    other.enable(&[("claude", BOB)]);
    let (live, bdir) = (m.live(BOB), m.backups(BOB));
    let store = live.join("Default/Cookies");
    let open =
        |m: &Mac| ran(m.sb.helper(["browser-profile", "prepare", &m.bob, "America/Los_Angeles"]).timeout(Duration::from_secs(60)));
    let mode = |m: &Mac, mode: &str| fsx::write(m.sb.home.join("fake-chrome-mode"), mode);
    let jar = [
        cookie("sessionKey", "sk-1", ".claude.example.com", now() + 86400.0),
        cookie("device", "d-2", "chat.example.com", now() + 86400.0),
        cookie("sid", "s-3", "chat.example.com", -1.0),
    ];
    let want = vec![("device".to_string(), "d-2".to_string()), ("sessionKey".to_string(), "sk-1".to_string())];
    assert_eq!(open(&m).code, 0);
    let own = chromefake::chromium_key(&m.sb.home);
    chromefake::write_jar(&live, &own, &jar);
    let before = fsx::read(&store);

    // 自己点的导出：请它读一份拷贝（它一打开就删掉读不懂的，绝不拿真的给它），原来的不动
    let file = m.sb.home.join("x.ccab");
    assert_eq!(lines(&export(&m, &file, &[]))[1], "2");
    let ran_with = m.launches();
    let argv: Vec<&str> = ran_with[0]["argv"].list().iter().map(Value::str).collect();
    assert!(ran_with.len() == 1 && ran_with[0]["app"].str().ends_with("CCA Chromium.app/Contents/MacOS/Chromium"), "{ran_with:?}");
    assert!(!argv.iter().any(|a| a.contains(&*live.to_string_lossy())), "没碰账号自己的资料目录：{argv:?}");
    assert!(fsx::read(&store) == before);
    lines(&other.run(&["import", &other.bob, &file.to_string_lossy()], PASS));
    assert_eq!(jar_values(&other, &other.live(BOB)), want);

    // 打开以前：它起不来的先不打开，什么都不动；好了就接回来，原来的先备份
    mode(&m, "dead");
    let why = refused(&open(&m), "browser_chrome");
    assert!(why.contains("工作 的登录状态读不出来：Chrome 提前退出了") && why.contains("先没有打开"), "{why}");
    assert!(fsx::read(&store) == before && listing(&bdir).0.is_empty());
    mode(&m, "");
    let r = open(&m);
    assert!(r.out.contains("B_KIND=cca-chromium") && r.err.contains("工作 的登录状态接回来了（2 条 Cookie）"), "{r:?}");
    assert_eq!(jar_values(&m, &live), want);
    let saved = listing(&bdir).0.remove(0);
    assert_eq!(backup_meta(&bdir, &saved)["auto"].str(), "migrate");
    assert_eq!(chromefake::read_jar(&bdir.join(&saved).join("profile"), &own).len(), 3, "备份的是换以前的");
    assert_eq!((open(&m).code, open(&m).err.as_str()), (0, ""), "换好了，不再说");

    // 那次以后名额拿走了：换回 Google Chrome，登录状态一样跟着
    chromefake::write_jar(&live, &own, &jar);
    lines(&ran(m.sb.helper(["team-browser-profile", &tid, "rm", "claude:bob@example.com"]).timeout(Duration::from_secs(60))));
    let m = m.with_chrome();
    let r = open(&m);
    assert!(r.code == 0 && r.err.contains("工作 换成 Google Chrome 打开：登录状态搬过来了（2 条 Cookie）"), "{r:?}");
    let mut got: Vec<String> = chromefake::read_jar(&live, &m.legacy_key).iter().map(|c| field(c, "value").to_string()).collect();
    got.sort();
    assert_eq!(got, ["d-2", "sk-1"]);
}

/// 启用了独立浏览器的账号导出的，带着没有到期日的 Cookie：导进用 Google Chrome 的那一台也都在（给它们一个到期日，不然 Chrome 重开一次就丢）
fn a_chrome_account_imports_what_a_dedicated_one_exported(t: &mut Ctx) {
    let mut a = Mac::new(t, "a", "工作");
    let b = Mac::new(t, "b", "工作").with_chrome();
    a.enable(&[("claude", BOB)]);
    exported_profile(&a, now() + 86400.0);
    let file = a.sb.home.join("x.ccab");
    assert_eq!(lines(&export(&a, &file, &[]))[1], "4");
    let got = lines(&b.run(&["import", &b.bob, &file.to_string_lossy()], PASS));
    assert_eq!((got[0].as_str(), got[1].as_str(), got[2].as_str()), ("4", "0", "0"), "{got:?}");
    let jar = chromefake::read_jar(&b.live(BOB), &b.legacy_key);
    let sid = jar.iter().find(|c| field(c, "name") == "sid").expect("没有到期日的那一条");
    let left = sid.get("expires").and_then(|e| e.as_f64()).unwrap_or(0.0) - now();
    assert!(jar.len() == 4 && field(sid, "value") == "session-only-2" && (29.0 * 86400.0..=30.0 * 86400.0).contains(&left));
}

pub fn all_files_bytes(root: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd {
            let p = e.expect("目录项").path();
            let m = std::fs::symlink_metadata(&p).expect("metadata");
            if m.is_dir() {
                stack.push(p);
            } else if m.is_file() {
                out.extend_from_slice(&fsx::read(&p));
                out.push(b'\n');
            }
        }
    }
    out
}

/// 独立黑盒实现的本地 TLS Cloudflare R2 模拟服务：严格校验 AWS4-HMAC-SHA256（Header 签名 `GET`/`PUT`/`DELETE` 与 Query 预签名 `GET`）
struct FakeR2 {
    port: u16,
    objects: std::sync::Arc<std::sync::Mutex<std::collections::BTreeMap<String, Vec<u8>>>>,
    ops: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// 下一次取这个对象时只给这么多字节就断开（路径、字节数）：给接着下载的用例
    cut: std::sync::Arc<std::sync::Mutex<Option<(String, usize)>>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl FakeR2 {
    fn start(cert_dir: &Path, access_key: &str, secret_key: &str) -> Self {
        use std::io::{Read, Write};
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Arc, Mutex};

        let acceptor = kit::tlsd::Acceptor::from_pem_files(&cert_dir.join("cert.pem"), &cert_dir.join("key.pem"))
            .expect("加载 FakeR2 TLS 证书");
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("绑定 FakeR2 端口");
        let port = listener.local_addr().expect("FakeR2 地址").port();
        let objects = Arc::new(Mutex::new(std::collections::BTreeMap::<String, Vec<u8>>::new()));
        let ops = Arc::new(Mutex::new(Vec::<String>::new()));
        let cut = Arc::new(Mutex::new(None::<(String, usize)>));
        let stop = Arc::new(AtomicBool::new(false));

        let cut_bg = Arc::clone(&cut);
        let objs_bg = Arc::clone(&objects);
        let ops_bg = Arc::clone(&ops);
        let stop_bg = Arc::clone(&stop);
        let ak = access_key.to_string();
        let sk = secret_key.to_string();

        let signing_key_of = |secret: &str, date_short: &str| -> [u8; 32] {
            let k_date = kit::crypto::hmac_sha256(format!("AWS4{secret}").as_bytes(), date_short.as_bytes());
            let k_region = kit::crypto::hmac_sha256(&k_date, b"auto");
            let k_service = kit::crypto::hmac_sha256(&k_region, b"s3");
            kit::crypto::hmac_sha256(&k_service, b"aws4_request")
        };

        std::thread::spawn(move || {
            for sock in listener.incoming().flatten() {
                if stop_bg.load(Ordering::Relaxed) {
                    break;
                }
                let _ = sock.set_read_timeout(Some(Duration::from_secs(10)));
                let _ = sock.set_write_timeout(Some(Duration::from_secs(10)));
                let Ok(mut stream) = acceptor.accept(sock) else { continue };

                // 读取 HTTP 请求头（到 \r\n\r\n）与指定长度请求体
                let mut raw = Vec::new();
                let mut buf = [0u8; 8192];
                let mut head_end = None;
                while head_end.is_none() && raw.len() < 128 * 1024 {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            raw.extend_from_slice(&buf[..n]);
                            head_end = raw.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4);
                        }
                    }
                }
                let Some(hend) = head_end else { continue };
                let head_str = String::from_utf8_lossy(&raw[..hend]).into_owned();
                let mut head_lines = head_str.split("\r\n");
                let req_line = head_lines.next().unwrap_or("");
                let mut req_parts = req_line.split_whitespace();
                let method = req_parts.next().unwrap_or("");
                let target = req_parts.next().unwrap_or("");

                let mut headers = Vec::<(String, String)>::new();
                for l in head_lines {
                    if let Some((k, v)) = l.split_once(':') {
                        headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
                    }
                }
                let hdr =
                    |name: &str| -> String { headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or_default() };
                let content_len = hdr("content-length").parse::<usize>().unwrap_or(0);
                let mut body = raw[hend..].to_vec();
                while body.len() < content_len {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => body.extend_from_slice(&buf[..n]),
                    }
                }
                body.truncate(content_len);

                let (path_only, query_only) = match target.split_once('?') {
                    Some((p, q)) => (p, q),
                    None => (target, ""),
                };
                let host = hdr("host");
                let auth = hdr("authorization");

                let reply = |stream: &mut kit::tlsd::Stream, code: u16, reason: &str, ct: &str, payload: &[u8]| {
                    let head = format!(
                        "HTTP/1.1 {code} {reason}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    if !payload.is_empty() {
                        let _ = stream.write_all(payload);
                    }
                    let _ = stream.flush();
                };

                // 严格校验 AWS4-HMAC-SHA256 签名（支持 Header 签名与 URL Query 预签名）
                let mut is_presigned = false;
                let sig_ok = if !auth.is_empty() {
                    let amz_date = hdr("x-amz-date");
                    let content_sha = hdr("x-amz-content-sha256");
                    let date_short = amz_date.get(..8).unwrap_or("");
                    let want_cred = format!("Credential={ak}/{date_short}/auto/s3/aws4_request");
                    let given_sig = auth.split("Signature=").nth(1).unwrap_or("").trim();
                    if content_sha != kit::crypto::sha256_hex(&body) || !auth.contains(&want_cred) || date_short.len() != 8 {
                        false
                    } else {
                        let canonical_req = format!(
                            "{method}\n{path_only}\n\nhost:{host}\nx-amz-content-sha256:{content_sha}\nx-amz-date:{amz_date}\n\nhost;x-amz-content-sha256;x-amz-date\n{content_sha}"
                        );
                        let sts = format!(
                            "AWS4-HMAC-SHA256\n{amz_date}\n{date_short}/auto/s3/aws4_request\n{}",
                            kit::crypto::sha256_hex(canonical_req.as_bytes())
                        );
                        let k_sig = signing_key_of(&sk, date_short);
                        let want_sig = kit::crypto::hex(&kit::crypto::hmac_sha256(&k_sig, sts.as_bytes()));
                        kit::crypto::ct_eq(given_sig.as_bytes(), want_sig.as_bytes())
                    }
                } else if method == "GET" && query_only.contains("X-Amz-Algorithm=AWS4-HMAC-SHA256") {
                    is_presigned = true;
                    if let Some((canon_q, given_sig)) = query_only.split_once("&X-Amz-Signature=") {
                        let qparam = |k: &str| -> String {
                            canon_q.split('&').find_map(|kv| kv.strip_prefix(&format!("{k}="))).unwrap_or("").replace("%2F", "/")
                        };
                        let amz_date = qparam("X-Amz-Date");
                        let cred = qparam("X-Amz-Credential");
                        let date_short = amz_date.get(..8).unwrap_or("");
                        if cred != format!("{ak}/{date_short}/auto/s3/aws4_request") || date_short.len() != 8 {
                            false
                        } else {
                            let canonical_req = format!("GET\n{path_only}\n{canon_q}\nhost:{host}\n\nhost\nUNSIGNED-PAYLOAD");
                            let sts = format!(
                                "AWS4-HMAC-SHA256\n{amz_date}\n{date_short}/auto/s3/aws4_request\n{}",
                                kit::crypto::sha256_hex(canonical_req.as_bytes())
                            );
                            let k_sig = signing_key_of(&sk, date_short);
                            let want_sig = kit::crypto::hex(&kit::crypto::hmac_sha256(&k_sig, sts.as_bytes()));
                            kit::crypto::ct_eq(given_sig.as_bytes(), want_sig.as_bytes())
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };

                if !sig_ok {
                    ops_bg.lock().unwrap().push(format!("BAD-SIG {method} {path_only}"));
                    reply(&mut stream, 403, "Forbidden", "text/plain", b"SignatureDoesNotMatch");
                    continue;
                }

                let tag = if is_presigned { format!("PRESIGN-GET {path_only}") } else { format!("{method} {path_only}") };
                ops_bg.lock().unwrap().push(tag);

                match method {
                    "GET" => {
                        let found = objs_bg.lock().unwrap().get(path_only).cloned();
                        let from = hdr("range")
                            .strip_prefix("bytes=")
                            .and_then(|r| r.strip_suffix('-'))
                            .and_then(|n| n.parse::<usize>().ok());
                        if let Some(n) = from {
                            ops_bg.lock().unwrap().push(format!("RANGE {path_only} {n}-"));
                        }
                        let short = cut_bg.lock().unwrap().take_if(|(p, _)| p == path_only).map(|(_, n)| n);
                        match found {
                            Some(bytes) if short.is_some() => {
                                // 说好了一整份、只给了开头就断开
                                let head =
                                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len());
                                let _ = stream.write_all(head.as_bytes());
                                let _ = stream.write_all(&bytes[..short.unwrap_or(0).min(bytes.len())]);
                                let _ = stream.flush();
                            }
                            Some(bytes) if from.is_some_and(|n| n < bytes.len()) => {
                                let (n, all) = (from.unwrap_or(0), bytes.len());
                                let head = format!(
                                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {n}-{}/{all}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    all - 1,
                                    all - n
                                );
                                let _ = stream.write_all(head.as_bytes());
                                let _ = stream.write_all(&bytes[n..]);
                                let _ = stream.flush();
                            }
                            Some(bytes) => reply(&mut stream, 200, "OK", "application/octet-stream", &bytes),
                            None => reply(&mut stream, 404, "Not Found", "text/plain", b"NoSuchKey"),
                        }
                    }
                    "PUT" => {
                        objs_bg.lock().unwrap().insert(path_only.to_string(), body);
                        reply(&mut stream, 200, "OK", "text/plain", b"");
                    }
                    "DELETE" => {
                        objs_bg.lock().unwrap().remove(path_only);
                        reply(&mut stream, 204, "No Content", "text/plain", b"");
                    }
                    _ => reply(&mut stream, 405, "Method Not Allowed", "text/plain", b""),
                }
            }
        });

        Self { port, objects, ops, cut, stop }
    }

    fn put_seed(&self, bucket: &str, key: &str, data: &[u8]) {
        self.objects.lock().unwrap().insert(format!("/{bucket}/{}", key.trim_start_matches('/')), data.to_vec());
    }

    /// 下一次取它时只给开头的 n 个字节就断开
    fn cut_next(&self, bucket: &str, key: &str, n: usize) {
        *self.cut.lock().unwrap() = Some((format!("/{bucket}/{key}"), n));
    }

    fn keys(&self) -> Vec<String> {
        self.objects.lock().unwrap().keys().cloned().collect()
    }

    fn all_bytes(&self) -> Vec<u8> {
        let mut all = Vec::new();
        for (k, v) in self.objects.lock().unwrap().iter() {
            all.extend_from_slice(k.as_bytes());
            all.push(b'\n');
            all.extend_from_slice(v);
            all.push(b'\n');
        }
        all
    }

    fn ops_log(&self) -> Vec<String> {
        self.ops.lock().unwrap().clone()
    }

    fn stop(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(("127.0.0.1", self.port));
    }
}

/// 用 Team 密钥签名并经 TLS 直连 `commercial-server` 发送黑盒 JSON POST（用于模拟抓包重放、跨 Team 移花接木与伪造凭证攻击）。
/// payload 里写着 `ts` 的照它（那台电脑的时间不准）
pub fn raw_commercial_post(port: u16, pin: &str, target_path: &str, signer_key: &Path, mut payload: Value) -> (u16, Value) {
    use std::io::{Read, Write};
    let ts = payload.get("ts").and_then(Value::as_i64).unwrap_or(now() as i64);
    let obj_mut = payload.as_obj_mut().expect("payload obj");
    obj_mut.insert("v", 1);
    obj_mut.insert("ts", ts);
    obj_mut.insert("nonce", kit::crypto::token_hex(16));
    let body_str = json::dumps(&payload, &Style::compact());
    let req_msg = format!("cca-commercial-req-v1\0POST\0{target_path}\0{}", kit::crypto::sha256_hex(body_str.as_bytes()));
    let armored = kit::pki::sign(signer_key, "cca-commercial-req-v1", req_msg.as_bytes());
    let sig_b64 = kit::crypto::b64(&armored);

    let mut stream = kit::tls::Client::insecure()
        .pin(&[pin])
        .expect("pin")
        .connect("127.0.0.1", port, Duration::from_secs(10))
        .expect("连 commercial-server");
    let req = format!(
        "POST {target_path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nX-Cca-Sig: {sig_b64}\r\nConnection: close\r\n\r\n{body_str}",
        body_str.len()
    );
    stream.write_all(req.as_bytes()).expect("写请求");
    stream.flush().expect("flush");
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).expect("读响应");
    let resp_str = String::from_utf8_lossy(&resp);
    let (head, body) = resp_str.split_once("\r\n\r\n").expect("HTTP 头");
    let status: u16 = head.lines().next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
    let parsed = json::parse(body).unwrap_or_else(|_| panic!("非 JSON 响应：{resp_str}"));
    (status, parsed)
}

fn team_commercial_quotas_zero_knowledge_vault_and_presigned_kernel(t: &mut Ctx) {
    let d = t.tmp("cca-comm-e2e-");

    // 1. 拉起真实验签 AWS4-HMAC-SHA256 的本地 TLS FakeR2 对象存储，以及接入 FakeR2 与维护者公钥的 `cca-core commercial-server`
    let r2_dir = d.join("fake-r2");
    std::fs::create_dir_all(&r2_dir).expect("建 fake-r2");
    kit::pki::make_ca_cert(&r2_dir);
    // 将 leaf 证书放在首位、CA 证书接在后面：服务端 rustls 经 CA 严格核验 SAN=127.0.0.1，且 `url_pins` 取出首位 leaf SPKI 指纹供客户端 curl 钉住
    let mut r2_trust_pem = fsx::read(r2_dir.join("cert.pem"));
    r2_trust_pem.push(b'\n');
    r2_trust_pem.extend_from_slice(&fsx::read(r2_dir.join("ca.pem")));
    let r2_trust_file = r2_dir.join("trust.pem");
    fsx::write(&r2_trust_file, &r2_trust_pem);

    let r2_ak = "R2ACCESSKEYTEST001";
    let r2_sk = "r2-secret-key-for-sigv4-verification-test-998877";
    let fake_r2 = FakeR2::start(&r2_dir, r2_ak, r2_sk);

    let fake_dmg_bytes = b"FAKE-CCA-CHROMIUM-DMG-PAYLOAD-160.0.8200.99".repeat(32);
    let fake_dmg_sha = kit::crypto::sha256_hex(&fake_dmg_bytes);
    let rel_tag = "v160.0.8200.99-cca.1";
    let dmg_fname = "cca-chromium_160.0.8200.99-cca.1_macos_arm64.dmg";
    let dmg_r2_key = format!("releases/{rel_tag}/{dmg_fname}");
    let cat_r2_key = format!("releases/{rel_tag}/fingerprint_catalog.json");
    fake_r2.put_seed("cca-prod", &dmg_r2_key, &fake_dmg_bytes);
    fake_r2.put_seed("cca-prod", &cat_r2_key, br#"{"catalog_version":"2026.12-r2","os_versions":{"26":["26.4","26.5"]}}"#);
    fake_r2.put_seed(
        "cca-prod",
        "latest/release-manifest.json",
        json::dumps(
            &obj! {
                "tag" => rel_tag,
                "version" => "160.0.8200.99-cca.1",
                "chromium_version" => "160.0.8200.99",
                "arch" => "arm64",
                "dmg_name" => dmg_fname,
                "catalog_name" => "fingerprint_catalog.json",
                "size_bytes" => fake_dmg_bytes.len() as i64,
                "sha256" => fake_dmg_sha.as_str(),
            },
            &Style::pretty(),
        )
        .as_bytes(),
    );

    let comm_dir = d.join("commercial");
    std::fs::create_dir_all(&comm_dir).expect("建 commercial 目录");
    kit::pki::make_cert(&comm_dir);
    let comm_pin = kit::pki::openssl_pin(comm_dir.join("cert.pem"));
    let comm_seed = kit::crypto::token_hex(32);
    let signing_key = comm_dir.join("signing.key");
    fsx::write_mode(&signing_key, format!("{comm_seed}\n"), 0o600);

    // 维护者个人离线私钥（仅存于维护者本机，绝不放在服务端目录）与攻击者伪造私钥
    let keys_dir = d.join("maintainer-mac-only");
    std::fs::create_dir_all(&keys_dir).expect("建 maintainer-mac-only");
    let owner_sk = keys_dir.join("cca_release_ed25519");
    let owner_pub = kit::pki::keygen_as(&owner_sk, "cca-owner");
    let attacker_sk = keys_dir.join("attacker_ed25519");
    let _attacker_pub = kit::pki::keygen_as(&attacker_sk, "cca-attacker");
    let insecure_sk = keys_dir.join("world_readable_ed25519");
    fsx::write_mode(&insecure_sk, fsx::read(&owner_sk), 0o644);

    let r2_ak_file = comm_dir.join("r2.ak");
    let r2_sk_file = comm_dir.join("r2.sk");
    fsx::write_mode(&r2_ak_file, format!("{r2_ak}\n"), 0o600);
    fsx::write_mode(&r2_sk_file, format!("{r2_sk}\n"), 0o600);

    let probe = Mac::new(t, "probe", "工作");
    let pub_ran =
        ran(probe.sb.helper(["commercial-issue", "pubkey"]).input(format!("{comm_seed}\n")).timeout(Duration::from_secs(30)));
    assert_eq!(pub_ran.code, 0, "{pub_ran:?}");
    let comm_pub = pub_ran.out.trim().to_string();
    assert!(comm_pub.starts_with("ssh-ed25519 "), "{comm_pub}");

    let codes_file = comm_dir.join("codes.json");
    fsx::write_mode(
        &codes_file,
        json::dumps(
            &obj! {
                "PRO-2026-UNLIMITED" => obj! {
                    "plan" => "pro",
                    "max_profiles" => 10,
                    "max_seats" => 8, // 以前的码表里有它：设备不限以后不看
                    "vault_versions" => 2,
                    "ttl" => 365 * 86400
                }
            },
            &Style::pretty(),
        ),
        0o600,
    );

    let comm_data = comm_dir.join("data");
    std::fs::create_dir_all(&comm_data).expect("建 data 目录");
    let port_file = comm_dir.join("port");
    let comm_head = vec![harness::helper().to_string_lossy().into_owned(), "commercial-server".to_string()];
    // 注意：不传 `--kernel-dir`，强制内核清单读取、预签名下载与云端零知识 Vault 100% 走 TLS SigV4 FakeR2！
    let comm_args = [
        "--cert".to_string(),
        comm_dir.join("cert.pem").to_string_lossy().into_owned(),
        "--key".to_string(),
        comm_dir.join("key.pem").to_string_lossy().into_owned(),
        "--signing-key".to_string(),
        signing_key.to_string_lossy().into_owned(),
        "--owner-pubkey".to_string(),
        owner_pub.clone(),
        "--data-dir".to_string(),
        comm_data.to_string_lossy().into_owned(),
        "--r2-endpoint".to_string(),
        format!("127.0.0.1:{}", fake_r2.port),
        "--r2-bucket".to_string(),
        "cca-prod".to_string(),
        "--vault-bucket".to_string(),
        "cca-vault".to_string(),
        "--r2-access-key-file".to_string(),
        r2_ak_file.to_string_lossy().into_owned(),
        "--r2-secret-key-file".to_string(),
        r2_sk_file.to_string_lossy().into_owned(),
        "--r2-ca-cert".to_string(),
        r2_trust_file.to_string_lossy().into_owned(),
        "--codes-file".to_string(),
        codes_file.to_string_lossy().into_owned(),
        "--swap-cooldown".to_string(),
        "30".to_string(),
        "--listen".to_string(),
        "127.0.0.1:0".to_string(),
        "--port-file".to_string(),
        port_file.to_string_lossy().into_owned(),
    ];
    let mut comm_srv = kit::fleet::ServerProc::spawn_with(comm_head, &comm_args, &[]);
    let comm_port: u16 =
        comm_srv.wait_file(&port_file, "commercial-server 端口文件", kit::fleet::STARTUP).trim().parse().expect("端口号");
    let comm_url = format!("https://127.0.0.1:{comm_port}");

    // 构造带商业网关公钥与文件密钥串隔离的沙箱 Mac 辅助闭包
    let make_mac = |t: &mut Ctx, name: &str, alias: &str, extra_claude: &[(&str, &str)]| -> Mac {
        let mut m = Mac::new(t, name, alias);
        if !extra_claude.is_empty() {
            let mut tbl = fsx::read_json(m.sb.cca.join("accounts.json"));
            let o = tbl.as_obj_mut().expect("accounts.json obj");
            for (k, v) in extra_claude {
                o.insert(*k, *v);
            }
            fsx::write(m.sb.cca.join("accounts.json"), json::dumps(&tbl, &Style::pretty()));
        }
        m.sb.set_env("CCA_KEYSTORE", "file")
            .set_env("CCA_COMMERCIAL_PUBKEY", &comm_pub)
            .set_env("CCA_COMMERCIAL_ENDPOINT", &comm_url);
        m
    };
    let helper_run =
        |m: &Mac, argv: &[&str], stdin: &str| -> Ran { ran(m.sb.helper(argv).input(stdin).timeout(Duration::from_secs(60))) };
    // 开免费版：不用注册，什么都不填
    let free =
        |m: &Mac, tid: &str| helper_run(m, &["team-activate", "free", tid, "--endpoint", &comm_url, "--pins", &comm_pin], "");

    let mut admin_a = make_mac(t, "admin-a", "工作", &[("dave@example.com", "US-D")]);
    let admin_b = make_mac(t, "admin-b", "研发", &[]);

    // 2. 在 admin_a 上建 Team 1「研发一组」（接真实 `team-server`，含 4 个跨工具账号：claude:alice、codex:alice、claude:bob、claude:dave）
    let t1_new = lines(&helper_run(
        &admin_a,
        &[
            "team-new",
            "研发一组",
            "--device",
            "admin-mac",
            "--accounts",
            "claude:alice@example.com,codex:alice@example.com,claude:bob@example.com,claude:dave@example.com",
        ],
        "",
    ));
    let (tid1, root1) = (t1_new[0].clone(), t1_new[1].clone());
    let srv1_dir = d.join("team-srv-1");
    std::fs::create_dir_all(&srv1_dir).expect("建 team-srv-1");
    kit::pki::make_cert(&srv1_dir);
    let srv1_pin = kit::pki::openssl_pin(srv1_dir.join("cert.pem"));
    let _team_srv1 = kit::fleet::Server::start_with(&srv1_dir, &root1, &kit::fleet::ServerOpts::new());
    let srv1_url = format!("https://127.0.0.1:{}", _team_srv1.port);
    lines(&helper_run(&admin_a, &["team-attach", &tid1, &srv1_url, &srv1_pin], ""));

    // 第 1 个免费 Team（同邮箱跨 claude/codex 计为 2 个物理独立 Profile，加上 bob 正好占满前 3 个槽位；第 4 个 dave 留作纯 CLI）
    let act1 = lines(&free(&admin_a, &tid1));
    assert_eq!((act1[2].as_str(), act1[3].as_str(), act1[4].as_str()), ("free", "3", "3"), "{act1:?}");

    // 核验商业网关磁盘零知识：commercial-data 目录下绝无任何真实邮箱明文
    let disk_after_act = all_files_bytes(&comm_data);
    for plain_email in ["alice@example.com", "bob@example.com", "dave@example.com"] {
        assert!(
            !disk_after_act.windows(plain_email.len()).any(|w| w == plain_email.as_bytes()),
            "商业网关落盘状态不得含任何明文邮箱：{plain_email}"
        );
    }

    // 在 admin_a 上建第 2 个单机本地免 VPS Team「个人二组」并激活免费配额（2/2 成功）
    let t2_new =
        lines(&helper_run(&admin_a, &["team-new", "个人二组", "--device", "admin-mac", "--accounts", "agy:alice@example.com"], ""));
    let tid2 = t2_new[0].clone();
    let act2 = lines(&free(&admin_a, &tid2));
    assert_eq!((act2[2].as_str(), act2[3].as_str(), act2[4].as_str()), ("free", "1", "3"), "{act2:?}");

    // 同一台 Mac 上的第 3 个免费 Team：`free_team_limit`
    let t3_local = lines(&helper_run(&admin_a, &["team-new", "本地三组", "--device", "admin-mac"], ""))[0].clone();
    let why_local3 = refused(&free(&admin_a, &t3_local), "free_team_limit");
    assert!(why_local3.contains("2 个免费 Team"), "{why_local3}");

    // 另一台 Mac（admin_b）上的 Team 各算各的
    let t3_remote_new =
        lines(&helper_run(&admin_b, &["team-new", "远端三组", "--device", "b-mac", "--accounts", "claude:alice@example.com"], ""));
    let (tid3_remote, root3_remote) = (t3_remote_new[0].clone(), t3_remote_new[1].clone());
    assert_eq!(lines(&free(&admin_b, &tid3_remote))[2], "free");

    // 3. 单 Team 3 个独立 Profile 槽位边界、cca-identity.json 离线许可证注入、72h 解绑冷却与商业版激活码升级
    // 默认选入前 3 个槽位的是 claude:alice、claude:bob、claude:dave；准备启动 claude:alice 成功，且 cca-identity.json 内注入完整签名 license
    let prep_alice = helper_run(&admin_a, &["browser-profile", "prepare", ALICE, "America/Los_Angeles"], "");
    assert_eq!(prep_alice.code, 0, "{prep_alice:?}");
    assert!(prep_alice.out.contains("B_KIND=cca-chromium"), "启用了的用独立浏览器：{prep_alice:?}");

    // 同邮箱跨工具的 codex:alice@example.com 是第 4 个物理独立 Profile（未进 3 个免费槽位）：用本机的 Google Chrome，不拦
    let codex_alice =
        |m: &Mac| ran(m.sb.helper(["browser-profile", "prepare", ALICE]).env("CCA_TOOL", "codex").timeout(Duration::from_secs(60)));
    let why_codex = refused(&codex_alice(&admin_a), "no_chrome");
    assert!(why_codex.contains("Google Chrome") && why_codex.contains("cca browser setup"), "没装时说清楚：{why_codex}");
    admin_a = admin_a.with_chrome();
    let plain = codex_alice(&admin_a);
    assert_eq!((plain.code, plain.out.as_str()), (0, ""), "没有另外要传给它的：{plain:?}");
    assert!(!admin_a.acc("codex", ALICE).join("chrome/cca-identity.json").exists(), "Google Chrome 不认配置，不写");

    // 满 3/3 时直接 add 第 4 个 Profile（codex:alice@example.com）被拒 `profile_limit`
    refused(&helper_run(&admin_a, &["team-browser-profile", &tid1, "add", "codex:alice@example.com"], ""), "profile_limit");

    // 解绑 claude:bob 后立刻换绑 codex:alice：触发网关 `--swap-cooldown` 冷却期防脚本高频轮换（`402 swap_cooldown`）
    lines(&helper_run(&admin_a, &["team-browser-profile", &tid1, "rm", "claude:bob@example.com"], ""));
    let why_cd =
        refused(&helper_run(&admin_a, &["team-browser-profile", &tid1, "add", "codex:alice@example.com"], ""), "swap_cooldown");
    assert!(why_cd.contains("72 小时"), "{why_cd}");
    // 把刚移除的 claude:bob 重新绑回它自己的槽位不受冷却阻碍
    lines(&helper_run(&admin_a, &["team-browser-profile", &tid1, "add", "claude:bob@example.com"], ""));

    // 使用订阅激活码将 `tid1` 升级为商业 `pro` 版：立即解除 3 Profile 上限与冷却限制
    let red = lines(&helper_run(
        &admin_a,
        &["team-activate", "redeem", &tid1, "--endpoint", &comm_url, "--pins", &comm_pin],
        "PRO-2026-UNLIMITED\n",
    ));
    assert_eq!((red[2].as_str(), red[4].as_str()), ("pro", "10"), "{red:?}");
    let added4 = lines(&helper_run(&admin_a, &["team-browser-profile", &tid1, "add", "codex:alice@example.com"], ""));
    assert_eq!((added4[3].as_str(), added4[4].as_str()), ("4", "10"), "升级商业版后第 4 个独立 Profile 添加成功：{added4:?}");
    let after = codex_alice(&admin_a);
    assert!(after.code == 0 && after.out.contains("B_KIND=cca-chromium"), "升级商业版后第 4 个换成独立浏览器：{after:?}");

    // 4. 多设备最小权限密钥分发、免口令 `.ccab` 导出/导入，以及零知识云端 Cookie + 指纹 Vault `push` / `pull`
    let mut member_bob = make_mac(t, "member-bob", "办公", &[]);
    let member_eve = make_mac(t, "member-eve", "访客", &[]);

    let inv_bob = lines(&helper_run(&admin_a, &["team-invite", &tid1, "bob-mbp", "--accounts", "claude:bob@example.com"], ""));
    lines(&helper_run(&member_bob, &["team-join", "--name", "bob-mbp"], &format!("{}\n", inv_bob[0])));
    let inv_eve = lines(&helper_run(&admin_a, &["team-invite", &tid1, "eve-mbp", "--accounts", "claude:alice@example.com"], ""));
    lines(&helper_run(&member_eve, &["team-join", "--name", "eve-mbp"], &format!("{}\n", inv_eve[0])));
    // 管理员对一遍新加入设备的公钥，为各成员签发 `seat` 与各自最小权限 `browser_keys`
    lines(&helper_run(&admin_a, &["team-devices", &tid1], ""));
    lines(&helper_run(&member_bob, &["team-sync", &tid1], ""));
    lines(&helper_run(&member_eve, &["team-sync", &tid1], ""));

    // 验证最小权限隔离：member_bob 的 doc.json 只有 bob 的 browser_keys，绝无 alice 或 dave 的密钥
    let bob_doc = fsx::read_json(member_bob.sb.cca.join("teams").join(&tid1).join("doc.json"))["doc"].clone();
    let bob_claude_keys = &bob_doc["browser_keys"]["claude"];
    assert!(
        bob_claude_keys.get("bob@example.com").is_some()
            && bob_claude_keys.get(ALICE).is_none()
            && bob_claude_keys.get("dave@example.com").is_none()
            && bob_doc["browser_keys"].get("codex").is_none(),
        "成员设备只收到被授权账号的浏览器备份密钥：{bob_doc}"
    );

    // 在 admin_a 为 bob 写入完整 SQLite v11 Cookie（含 CHIPS 分区 Cookie）、Local Storage 与固定硬件指纹
    let _jar = exported_profile(&admin_a, now() + 86400.0);
    let rec_admin_bob = {
        lines(&admin_a.run(&["backup", &admin_a.bob], ""));
        fsx::read_json(admin_a.acc("claude", "bob@example.com").join("browser.json"))
    };
    assert_eq!(lines(&admin_a.run(&["mode", &admin_a.bob], ""))[0], "team\t研发一组");

    // 免口令导出 `.ccab`：未获授 bob 账号的同 Team 成员 member_eve 打不开（`browser_team_key`），获授成员 member_bob 零口令直接导入
    let team_pack = d.join("team-bob.ccab");
    let team_pack_str = team_pack.to_string_lossy().into_owned();
    let exp_team = lines(&admin_a.run(&["team-export", &admin_a.bob, &team_pack_str], ""));
    assert_eq!((exp_team[1].as_str(), exp_team[2].as_str(), exp_team[4].as_str()), ("4", "6", "研发一组"), "{exp_team:?}");
    assert_eq!(lines(&member_bob.run(&["kind", &team_pack_str], ""))[0], "team");
    refused(&member_eve.run(&["peek", &team_pack_str], ""), "browser_team_key");
    refused(&member_eve.run(&["import", &member_eve.bob, &team_pack_str], ""), "browser_team_key");

    let acct_key = |m: &Mac, email: &str| -> String {
        let suffix = format!("({email})");
        fsx::read_json(m.sb.cca.join("accounts.json"))
            .obj()
            .keys()
            .find(|k| *k == email || k.ends_with(&suffix))
            .unwrap_or_else(|| panic!("accounts.json 里没找到 {email}"))
            .to_string()
    };
    let bob_on_member = acct_key(&member_bob, "bob@example.com");

    let peek_bob = lines(&member_bob.run(&["peek", &team_pack_str], ""));
    assert_eq!((peek_bob[0].as_str(), peek_bob[1].as_str(), peek_bob[5].as_str()), ("claude", "bob@example.com", "4"));
    let imp_bob = lines(&member_bob.run(&["import", &bob_on_member, &team_pack_str], ""));
    assert_eq!(imp_bob[0], "4", "{imp_bob:?}");
    assert_eq!(jar_values(&member_bob, &member_bob.live("bob@example.com")).len(), 4);

    // 云端零知识 Vault：`admin_a` 更新 Cookie 后 `push` 上云 -> 核验服务端落盘零明文 -> `member_bob` 免口令 `pull` 恢复并留 `auto=pull` 备份
    let mut updated_jar = chromefake::read_sqlite_jar(&admin_a.live("bob@example.com"), &admin_a.master_key);
    updated_jar.push(cookie("cloud_sync", "vault-secret-cookie-v2", ".claude.ai", now() + 86400.0));
    chromefake::write_sqlite_jar(&admin_a.live("bob@example.com"), &admin_a.master_key, &updated_jar);

    // 网关前面的反向代理有时不收（421）：自己再送，存的、取的都不用人再来一次
    admin_a.misdirect(2);
    let pushed = lines(&admin_a.run(&["push", &admin_a.bob], ""));
    assert_eq!((pushed[0].as_str(), pushed[2].as_str(), pushed[3].as_str()), ("研发一组", "5", "6"), "{pushed:?}");
    assert_eq!(admin_a.misdirected(), "0");
    let vault_disk = all_files_bytes(&comm_data);
    for secret in ["vault-secret-cookie-v2", "sk-secret-value-1", "idb-secret-4", "bob@example.com"] {
        assert!(
            !vault_disk.windows(secret.len()).any(|w| w == secret.as_bytes()),
            "云端 Vault 磁盘中绝不得出现任何明文 Cookie、站点存储或邮箱：{secret}"
        );
    }

    let cloud_list = lines(&member_bob.run(&["cloud", &bob_on_member], ""));
    assert!(cloud_list[0] == "研发一组" && cloud_list[1].len() == 32 && cloud_list.len() == 3, "{cloud_list:?}");

    member_bob.misdirect(2);
    let pulled = lines(&member_bob.run(&["pull", &bob_on_member], ""));
    assert_eq!(member_bob.misdirected(), "0");
    assert_eq!((pulled[0].as_str(), pulled[3].as_str()), ("研发一组", "5"), "{pulled:?}");
    let pull_auto_id = pulled[6].clone();
    assert!(!pull_auto_id.is_empty(), "覆盖前自动留下一份本地快照：{pulled:?}");
    assert_eq!(backup_meta(&member_bob.backups("bob@example.com"), &pull_auto_id)["auto"].str(), "pull");
    assert!(
        jar_values(&member_bob, &member_bob.live("bob@example.com"))
            .contains(&("cloud_sync".to_string(), "vault-secret-cookie-v2".to_string())),
        "member_bob 已用本机钥匙串主密钥解出云端同步的新 Cookie"
    );
    let rec_member_bob = fsx::read_json(member_bob.acc("claude", "bob@example.com").join("browser.json"));
    assert_eq!(
        (rec_member_bob["id"].str(), rec_member_bob["fingerprint"]["seed"].i64(), rec_member_bob["fingerprint"]["chip"].str(),),
        (rec_admin_bob["id"].str(), rec_admin_bob["fingerprint"]["seed"].i64(), rec_admin_bob["fingerprint"]["chip"].str()),
        "固定的 Apple Silicon 硬件指纹身份随云端零知识备份完整同步：{rec_member_bob}"
    );

    // 验证只读 `_gui state`（CCA_RO=1）准确呈现 `team_profile = true` 与 `cloud_synced_epoch`，且不写任何文件
    let snap_bob = files(&member_bob.sb.cca);
    let ro_state = ran(member_bob.sb.helper(["gui-state"]).env("CCA_RO", "1").input("").timeout(Duration::from_secs(60)));
    assert_eq!(ro_state.code, 0, "{ro_state:?}");
    assert_eq!(files(&member_bob.sb.cca), snap_bob, "CCA_RO=1 零落盘");
    let st_json = json::parse(&ro_state.out).expect("gui-state JSON");
    let bob_view = st_json["tools"].list().iter().find(|x| x["id"].str() == "claude").unwrap()["accounts"]
        .list()
        .iter()
        .find(|a| a["email"].str() == "bob@example.com")
        .expect("bob in gui-state");
    assert!(bob_view["browser"]["team_profile"].bool() && bob_view["browser"]["cloud_synced_epoch"].i64() > 0, "{bob_view}");

    // 5. 成员加入配额守卫：本机已有 2 个免费浏览器 Team 的设备，拒绝加入第 3 个免费浏览器 Team，但允许自由加入商业付费版 Team！
    let srv3_dir = d.join("team-srv-3");
    std::fs::create_dir_all(&srv3_dir).expect("建 team-srv-3");
    kit::pki::make_cert(&srv3_dir);
    let srv3_pin = kit::pki::openssl_pin(srv3_dir.join("cert.pem"));
    let _team_srv3 = kit::fleet::Server::start_with(&srv3_dir, &root3_remote, &kit::fleet::ServerOpts::new());
    let srv3_url = format!("https://127.0.0.1:{}", _team_srv3.port);
    lines(&helper_run(&admin_b, &["team-attach", &tid3_remote, &srv3_url, &srv3_pin], ""));
    let inv_free3 = lines(&helper_run(&admin_b, &["team-invite", &tid3_remote, "joiner-free3"], ""));

    let joiner = make_mac(t, "joiner", "成员", &[]);
    for idx in [1, 2] {
        let j_new = lines(&helper_run(
            &joiner,
            &["team-new", &format!("自用免费{idx}"), "--device", "joiner-mac", "--accounts", "claude:alice@example.com"],
            "",
        ));
        assert_eq!(lines(&free(&joiner, &j_new[0]))[2], "free");
    }
    // joiner 已满 2 个免费 Team：加入第 3 个免费浏览器 Team（tid3_remote）被拒 `free_team_limit`
    let why_join_free3 =
        refused(&helper_run(&joiner, &["team-join", "--name", "joiner-mac"], &format!("{}\n", inv_free3[0])), "free_team_limit");
    assert!(why_join_free3.contains("2 个"), "{why_join_free3}");
    // 但加入商业付费版 Team（tid1，pro）畅通无阻！
    let inv_pro = lines(&helper_run(&admin_a, &["team-invite", &tid1, "joiner-pro"], ""));
    let joined_pro = lines(&helper_run(&joiner, &["team-join", "--name", "joiner-mac"], &format!("{}\n", inv_pro[0])));
    assert_eq!(
        (joined_pro[0].as_str(), joined_pro[4].as_str()),
        ("研发一组", tid1.as_str()),
        "已有 2 个免费 Team 的设备仍可顺利加入别人的商业付费版 Team：{joined_pro:?}"
    );

    // 6. 维护者 `--owner` 防破解双签名挑战-应答 `Pro` 授权与 4 类攻击拦截验证
    let t2_root = t2_new[1].clone();
    let t2_root_key = admin_a.sb.cca.join("teams").join(&tid2).join("root_ed25519");
    let t3_local_new = lines(&helper_run(&admin_a, &["team-new", "攻防测试组", "--device", "admin-mac"], ""));
    let (tid_atk, root_atk) = (t3_local_new[0].clone(), t3_local_new[1].clone());
    let atk_root_key = admin_a.sb.cca.join("teams").join(&tid_atk).join("root_ed25519");

    // 攻击 1：拿别人的 Team 登记（签名的不是它的管理员）、拿自己伪造的付费凭证登记：前一个不认，后一个还是免费版
    let activate_as = |tid: &str, root: &str, extra: Value| {
        let mut body = obj! { "tid" => tid, "root" => root };
        for (k, v) in extra.obj().iter() {
            body.as_obj_mut().expect("对象").insert(k, v.clone());
        }
        raw_commercial_post(comm_port, &comm_pin, "/v1/team/activate", &atk_root_key, body)
    };
    let (code, resp) = activate_as(&tid2, &t2_root, obj! {});
    assert_eq!((code, resp["error"].str()), (403, "denied"), "{resp}");
    let forged_seed = kit::crypto::token_hex(32);
    let forged_bundle_ran = ran(probe
        .sb
        .helper(["commercial-issue", "bundle", "--tid", &tid_atk, "--root", &root_atk, "--plan", "pro"])
        .input(format!("{forged_seed}\n"))
        .timeout(Duration::from_secs(30)));
    assert_eq!(forged_bundle_ran.code, 0);
    let forged_grant = json::parse(&forged_bundle_ran.out).unwrap()["grant"].clone();
    let (code, resp) = activate_as(&tid_atk, &root_atk, obj! { "grant" => forged_grant.clone() });
    assert_eq!((code, resp["grant"]["plan"].str(), resp["grant"]["max_profiles"].i64()), (200, "free", 3), "{resp}");
    // 以前的 cca 用的邮箱验证：没有了，说清楚要更新
    let gone = raw_commercial_post(comm_port, &comm_pin, "/v1/auth/start", &atk_root_key, obj! { "kind" => "email" });
    assert!(gone.0 == 410 && gone.1["error"].str() == "gone" && gone.1["message"].str().contains("更新"), "{gone:?}");

    // 攻击 2：本机私钥权限不安全（0644）或非维护者私钥（attacker_sk）签名一律拒绝
    refused(
        &helper_run(
            &admin_a,
            &[
                "team-activate",
                "owner",
                &tid_atk,
                "--owner-key",
                &insecure_sk.to_string_lossy(),
                "--endpoint",
                &comm_url,
                "--pins",
                &comm_pin,
            ],
            "",
        ),
        "bad_owner_key",
    );
    refused(
        &helper_run(
            &admin_a,
            &[
                "team-activate",
                "owner",
                &tid_atk,
                "--owner-key",
                &attacker_sk.to_string_lossy(),
                "--endpoint",
                &comm_url,
                "--pins",
                &comm_pin,
            ],
            "",
        ),
        "denied",
    );

    // 攻击 3：跨 Team 移花接木与抓包重放攻击（一次性 256-bit 随机挑战首次查找即原子销毁！）
    let (ch1_code, ch1) = raw_commercial_post(
        comm_port,
        &comm_pin,
        "/v1/billing/owner-challenge",
        &t2_root_key,
        obj! { "tid" => tid2.as_str(), "root" => t2_root.as_str() },
    );
    assert_eq!(ch1_code, 200, "{ch1}");
    let (cid_a, chal_a) = (ch1["challenge_id"].str().to_string(), ch1["challenge"].str().to_string());
    let valid_owner_msg = format!("cca-commercial-owner-v1\0owner-grant\0{cid_a}\0{chal_a}\0{tid2}\0{t2_root}\0pro");
    let valid_owner_sig = kit::crypto::b64(&kit::pki::sign(&owner_sk, "cca-commercial-owner-v1", valid_owner_msg.as_bytes()));

    // 攻击者截获合法的 `(cid_a, valid_owner_sig)` 试图套用到自己的 Team `tid_atk`：被拒 401 且 `cid_a` 当场原子销毁！
    let (steal_code, steal_resp) = raw_commercial_post(
        comm_port,
        &comm_pin,
        "/v1/billing/owner-grant",
        &atk_root_key,
        obj! {
            "tid" => tid_atk.as_str(),
            "root" => root_atk.as_str(),
            "challenge_id" => cid_a.as_str(),
            "plan" => "pro",
            "owner_sig" => valid_owner_sig.as_str(),
        },
    );
    assert_eq!((steal_code, steal_resp["error"].str()), (401, "expired_challenge"), "{steal_resp}");
    // 随后即使原 Team `tid2` 再拿刚才已被消费/销毁的 `cid_a` 提交也被拒 401！
    let (burned_code, _) = raw_commercial_post(
        comm_port,
        &comm_pin,
        "/v1/billing/owner-grant",
        &t2_root_key,
        obj! {
            "tid" => tid2.as_str(),
            "root" => t2_root.as_str(),
            "challenge_id" => cid_a.as_str(),
            "plan" => "pro",
            "owner_sig" => valid_owner_sig.as_str(),
        },
    );
    assert_eq!(burned_code, 401, "挑战首次查找即原子销毁，绝不可二次使用");

    // 攻击 4：拿那份伪造的 `Pro` `Grant` 交名册：直接 403 `bad_grant`
    let (forged_code, forged_resp) = raw_commercial_post(
        comm_port,
        &comm_pin,
        "/v1/team/roster",
        &atk_root_key,
        obj! { "tid" => tid_atk.as_str(), "grant" => forged_grant, "pids" => Vec::<Value>::new() },
    );
    assert_eq!((forged_code, forged_resp["error"].str()), (403, "bad_grant"), "{forged_resp}");

    // 正规维护者一键直签：`team-activate owner` 使用本机离线 `owner_sk` 将 `tid2` 升级为正式 `pro`（表上的十倍：200 个独立 Profile）
    let owner_act = lines(&helper_run(
        &admin_a,
        &[
            "team-activate",
            "owner",
            &tid2,
            "--owner-key",
            &owner_sk.to_string_lossy(),
            "--endpoint",
            &comm_url,
            "--pins",
            &comm_pin,
        ],
        "",
    ));
    assert_eq!((owner_act[2].as_str(), owner_act[4].as_str()), ("pro", "200"), "维护者直签升级 Pro 成功：{owner_act:?}");

    // 7. 核验云端零知识 Vault 与 `CCA-Chromium` 内核预签名下载 100% 落在 Cloudflare R2（FakeR2 SigV4 审计）
    // 再 push 两次触发 `vault_versions = 2` 的 R2 `DELETE` 旧快照自动清理
    for v_idx in [3, 4] {
        let mut next_jar = chromefake::read_sqlite_jar(&admin_a.live("bob@example.com"), &admin_a.master_key);
        next_jar.push(cookie(&format!("rot_{v_idx}"), &format!("r2-secret-{v_idx}"), ".claude.ai", now() + 86400.0));
        chromefake::write_sqlite_jar(&admin_a.live("bob@example.com"), &admin_a.master_key, &next_jar);
        lines(&admin_a.run(&["push", &admin_a.bob], ""));
    }
    let r2_keys = fake_r2.keys();
    let r2_ccab_keys: Vec<&String> =
        r2_keys.iter().filter(|k| k.starts_with(&format!("/cca-vault/vault/{tid1}/")) && k.ends_with(".ccab")).collect();
    assert_eq!(r2_ccab_keys.len(), 2, "R2 桶内严格按套餐 vault_versions=2 保留最新 2 份快照并经 DELETE 清理旧对象：{r2_keys:?}");
    assert!(
        r2_keys.iter().any(|k| k.starts_with(&format!("/cca-vault/vault/{tid1}/")) && k.ends_with("/index.json")),
        "R2 桶内存有加密 Vault 索引：{r2_keys:?}"
    );
    assert!(!r2_keys.iter().any(|k| k.starts_with("/cca-prod/vault/")), "云端备份不和公开的安装包放在一个桶里：{r2_keys:?}");
    let r2_all = fake_r2.all_bytes();
    for secret in ["vault-secret-cookie-v2", "r2-secret-3", "r2-secret-4", "sk-secret-value-1", "bob@example.com"] {
        assert!(
            !r2_all.windows(secret.len()).any(|w| w == secret.as_bytes()),
            "Cloudflare R2 对象存储中绝不得出现半字节明文 Cookie 或邮箱：{secret}"
        );
    }

    // 客户端经 Team 网关获取 R2 5 分钟 SigV4 预签名直链，直连 FakeR2 完成 `CCA-Chromium` DMG + 热更新指纹目录下载与安装！
    let fake_bin = d.join("fake-kernel-tools");
    std::fs::create_dir_all(&fake_bin).expect("建 fake-kernel-tools");
    let src_fake_app = admin_a.sb.home.join("Apps/CCA Chromium.app");
    fsx::write_mode(
        fake_bin.join("hdiutil"),
        format!(
            "#!/bin/sh\nif [ \"$1\" = attach ]; then\n  cp -R '{}' \"$5/CCA Chromium.app\"\nfi\nexit 0\n",
            src_fake_app.display()
        ),
        0o755,
    );
    fsx::write_mode(fake_bin.join("codesign"), "#!/bin/sh\nexit 0\n", 0o755);
    fsx::write_mode(fake_bin.join("lipo"), "#!/bin/sh\necho 'arm64 x86_64'\n", 0o755);

    admin_a.sb.set_env("CCA_CHROMIUM_APP", "");
    let kcheck = lines(&helper_run(&admin_a, &["browser-kernel", "check"], ""));
    let kparts: Vec<&str> = kcheck[0].split('\t').collect();
    assert_eq!(
        (kparts[0], kparts[2], kparts[3]),
        ("missing", "160.0.8200.99-cca.1", format!("r2:{}", &tid1[..8]).as_str()),
        "经已激活 Team 的商业网关查到 R2 预签名通道最新 CCA-Chromium 版本：{kcheck:?}"
    );

    // 下到一半断了：留着下好的那一半，重新要一个地址接着下，不从头来
    let half = fake_dmg_bytes.len() / 2;
    fake_r2.cut_next("cca-prod", &dmg_r2_key, half);
    let kinst = ran(admin_a
        .sb
        .helper(["browser-kernel", "install"])
        .env("PATH", format!("{}:/usr/bin:/bin", fake_bin.display()))
        .input("")
        .timeout(Duration::from_secs(60)));
    assert_eq!(kinst.code, 0, "经 FakeR2 5 分钟 SigV4 预签名 HTTPS 直连下载并安装内核：{kinst:?}");
    assert!(kinst.err.contains("下载断了") && kinst.err.contains("接着下"), "断了要说一声：{}", kinst.err);
    assert!(
        fake_r2.ops_log().contains(&format!("RANGE /cca-prod/{dmg_r2_key} {half}-")),
        "第二次只要剩下的那一半：{:?}",
        fake_r2.ops_log()
    );
    let left: Vec<String> = files(&admin_a.sb.cca.join("kernels/cca-chromium/.download"));
    assert!(!left.iter().any(|f| f.ends_with(".dmg")), "装好以后不留安装包：{left:?}");
    assert!(
        admin_a.sb.cca.join("kernels/cca-chromium/versions/160.0.8200.99-cca.1/CCA Chromium.app").is_dir()
            && admin_a.sb.cca.join("kernels/cca-chromium/fingerprint_catalog.json").is_file(),
        "内核包与热更新指纹目录均经 FakeR2 预签名直链落盘"
    );

    let r2_ops = fake_r2.ops_log();
    assert!(!r2_ops.iter().any(|op| op.starts_with("BAD-SIG")), "全部 R2 请求均通过 AWS4-HMAC-SHA256 严格验签：{r2_ops:?}");
    assert!(r2_ops.contains(&"GET /cca-prod/latest/release-manifest.json".to_string()), "{r2_ops:?}");
    assert!(r2_ops.contains(&format!("PRESIGN-GET /cca-prod/{dmg_r2_key}")), "{r2_ops:?}");
    assert!(r2_ops.contains(&format!("PRESIGN-GET /cca-prod/{cat_r2_key}")), "{r2_ops:?}");
    assert!(r2_ops.iter().any(|op| op.starts_with("DELETE /cca-vault/vault/")), "{r2_ops:?}");

    assert!(!comm_srv.stop().contains("同一个桶"), "两个桶分开了就不用提醒");
    fake_r2.stop();
}
