//! 折合金额（cost）：读会话记录（增量、去重、按账号身份认）、时段（本地日历日；额度窗口和日历周）、_gui state 的 cost、cost_total，
//! 密文的格式（照 server/README.md 独立实现的那一头核对：kit::spec）。临时 HOME、cca 的辅助程序（cca-core cost-sync / cost-worker，
//! 和只给测试用的 _cost-periods、_cost-view：给定“现在”、给定时区看时段和视图），不联网：设备统计的服务器是假的 curl。
//! （原来是 tests/cost_view.py）
//!
//! 只能在进程内测的几处在辅助程序自己的单元测试里（cargo test），下面各留了一行说它在哪。

use kit::check::assert_has;
use kit::fleet::noon_tz;
use kit::harness::{self, Ctx, Module, Need};
use kit::json::{self, Obj, Style, Value};
use kit::proc::{Cmd, Stdio};
use kit::py::{splitlines, truthy};
use kit::safeguard::{asked, refused};
use kit::sandbox::{email_of, ident, ran, utime, Ran};
use kit::{case, crypto, fsx, list, obj, plist, spec};
use std::ffi::{CStr, CString, OsStr, OsString};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const MODULE: Module = Module {
    name: "cost_view",
    src: include_str!("cost_view.rs"),
    default: true,
    tests: &[
        // Scan：读会话记录、统计、发布
        case!(scan_and_increments),
        case!(workflow_agents),
        case!(cost_state_gap),
        case!(cost_state_pending),
        case!(cost_state_skips),
        case!(iterations_usage),
        case!(cost_state_bad_time),
        case!(cost_state_rebuild),
        case!(codex_compressed),
        case!(new_model_versions),
        case!(review_model_setting),
        case!(run_and_publish),
        case!(rebuild_keeps_history),
        case!(session_start),
        case!(marks),
        case!(resume_other_account),
        case!(cross_account_sanitized_resume_fork),
        case!(api_accounts),
        case!(codex_api_marks),
        case!(desktop_marks),
        case!(sync_command),
        case!(safeguard_counts),
        // Hook：cca cost hook
        case!(on_off),
        case!(keeps_the_rest),
        case!(refuses),
        case!(command),
        // Periods：按天、按周切出来的时段
        case!(days_across_dst),
        case!(calendar_weeks),
        case!(quota_weeks),
        // View：_gui state 的 cost、cost_total
        case!(account),
        case!(by_device),
        case!(machine_id),
        case!(machine_across_accounts),
        case!(me_without_records),
        case!(diag),
        case!(models),
        case!(cache_hit_rate),
        case!(unattributed_sync),
        case!(removed_accounts),
        case!(removed_former),
        case!(removed_parts_average),
        case!(sync_states),
        case!(scan_state),
        case!(terminal_view),
        case!(sessions_index),
        case!(session_topics).needs(&[Need::Bin("sqlite3")]),
        case!(detection_sessions_skipped),
        // Crypto：密文的格式、和别的设备同步
        case!(old_key_later),
        case!(seal_open),
    ],
};

const U1: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const U2: &str = "aaaaaaaa-0000-4000-8000-000000000002";
const U3: &str = "user-cccccccccccccccccccccccc";
/// bob-mini 那台机器的 device_id（它传的 dv）
const BOB: &str = "b0b0b0b0b0b0b0b0";
const U4: &str = "user-dddddddddddddddddddddddd";
const U5: &str = "aaaaaaaa-0000-4000-8000-000000000005";
/// 一美元 = 这么多个百万分之一美元
const M: i64 = 1_000_000;
const WEEK: i64 = 7 * 86400;
// cli/src/cmd/cost.rs 的同名常量
const COST_PRICES_DATE: &str = "2026-12-22";
/// 传给别的设备的留这么久
const COST_PUBLISH: i64 = 14 * WEEK;
// 服务器（cli/src/server/mod.rs）的同名常量（服务器的上限；辅助程序里的 COST_BLOB_MAX、COST_BATCH 要和它们一样：seal_open 里核对）
/// 一份密文（base64）最长多少个字符
const MAX_COST_BLOB: usize = 98304;
/// 一次上报 / 查询最多几个账号
const MAX_ACCOUNTS: usize = 64;

/// 没另外写模型的回复用的模型
const OPUS: &str = "claude-opus-5-5";

/// 假的 Team 的同步服务器（curl）：请求（签过名的 JSON）一个一个记进 ~/sent/，照 ~/server/get、~/server/put 里准备好的回（没有就是连不上）
const CURL: &str = r#"mkdir -p "$HOME/sent"
f="$HOME/sent/$(ls "$HOME/sent" | wc -l | tr -d ' ').json"
cat > "$f"
if grep -q '"put":' "$f"; then reply="$HOME/server/put"; else reply="$HOME/server/get"; fi
[ -f "$reply" ] || exit 7
cat "$reply"
printf '\n200'
"#;
/// 假的 ssh-keygen：签名是固定的一段（假服务器不验）
const KEYGEN: &str = r#"cat > /dev/null
printf -- '-----BEGIN SSH SIGNATURE-----\nRkFLRQ==\n-----END SSH SIGNATURE-----\n'
"#;

/// 只会报错的替身：调到了就在 ~/unexpected-commands.log 里记一行、退出码 127
fn guard(name: &str) -> String {
    format!("echo \"测试没有给 {name} 准备假命令：$*\" >> \"$HOME/unexpected-commands.log\"\nexit 127\n")
}

// ---------------------------------------------------------------- 小东西

/// 现在（1970 年以来的秒，带小数：`time.time()`）
fn now_secs() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64()
}

/// `json.dumps(v)`：一行、", " 和 ": "、非 ASCII 转义
fn dumps(v: &Value) -> String {
    json::dumps(v, &Style::default())
}

/// `json.loads(text)`；不是 JSON 就 panic
fn loads(text: &str) -> Value {
    json::parse(text).unwrap_or_else(|e| panic!("不是 JSON：{e}：{text}"))
}

/// 一行一个紧凑的 JSON（`json.dumps(r, separators=(',', ':')) + '\n'`）
fn jl(rows: &[Value]) -> String {
    let style = Style { compact: true, ..Style::default() };
    rows.iter().map(|r| json::dumps(r, &style) + "\n").collect()
}

/// `time.strftime('%Y-%m-%dT%H:%M:%S', time.gmtime(ts)) + '.000Z'`
fn iso(ts: i64) -> String {
    let d = plist::date_from_unix(ts);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z", d.year, d.month, d.day, d.hour, d.minute, d.second)
}

/// 一把编出来的 ed25519 公钥（32 个连着的字节）：只用来算设备指纹、Team 的编号
fn fake_pub(seed: u8) -> String {
    let mut blob = b"\x00\x00\x00\x0bssh-ed25519\x00\x00\x00\x20".to_vec();
    blob.extend(seed..seed + 32);
    format!("ssh-ed25519 {} cca-team@test\n", crypto::b64(&blob))
}

/// 编出来的 Team 的根公钥
static ROOT_PUB: LazyLock<String> = LazyLock::new(|| spec::pub_line(&fake_pub(200)));
/// 那个 Team 的编号：它的服务器在设备上的状态文件是 cost/team.<编号>.remote.json 这些
static TID: LazyLock<String> = LazyLock::new(|| spec::team_id(&ROOT_PUB));
static LANE: LazyLock<String> = LazyLock::new(|| format!("team.{}.", *TID));

/// Claude Code 的会话记录里的一条回复（more：version、entrypoint 这些）；input_tokens 是 1000、output_tokens 是 100
fn reply(ts: i64, mid: &str, sid: &str, model: &str, more: &[(&str, &str)]) -> Value {
    let usage = obj! { "input_tokens" => 1000, "output_tokens" => 100 };
    let mut r = obj! {
        "type" => "assistant", "timestamp" => iso(ts), "requestId" => format!("req_{mid}"), "sessionId" => sid,
        "message" => obj! { "id" => mid, "model" => model, "role" => "assistant", "usage" => usage },
    };
    for (key, value) in more {
        put(&mut r, key, *value);
    }
    r
}

/// 会话 s1 里、默认的模型的一条回复
fn r(ts: i64, mid: &str) -> Value {
    reply(ts, mid, "s1", OPUS, &[])
}

fn owner(uuid: &str, sid: &str) -> Value {
    obj! { "type" => "session-owner", "accountUuid" => uuid, "organizationUuid" => "org-1", "sessionId" => sid }
}

/// 身份的写法：`'claude:' + uuid`
fn claude(uuid: &str) -> String {
    format!("claude:{uuid}")
}

/// Claude Code 退出时写在会话记录最后的合计（cost-state）：models 是 (模型, [输入, 输出, 缓存读, 5 分钟缓存写, 1 小时缓存写, 网页搜索])，
/// start 是合计从什么时候算起（秒；None：没写）
fn cost_state(sid: &str, start: Option<i64>, models: &[(&str, [i64; 6])]) -> Value {
    let mut usage = obj! {};
    for (m, [i, o, cr, w5, w1, web]) in models {
        let u = obj! {
            "inputTokens" => *i, "outputTokens" => *o, "thinkingTokens" => 0, "cacheReadInputTokens" => *cr,
            "cacheCreationInputTokens" => w5 + w1, "cacheCreationEphemeral5mInputTokens" => *w5,
            "cacheCreationEphemeral1hInputTokens" => *w1, "webSearchRequests" => *web, "costUSD" => 0.5,
        };
        put(&mut usage, m, u);
    }
    let mut v = obj! { "type" => "cost-state", "v" => 1, "sessionId" => sid, "totalCostUSD" => 1.25, "modelUsage" => usage };
    if let Some(s) = start {
        put(&mut v, "startTime", s * 1000);
    }
    v
}

/// 会话记录里说这个会话是从哪个会话来的（derived-from）
fn derived(sid: &str, from: &str, via: &str) -> Value {
    let from = obj! { "type" => "session", "id" => from, "via" => via };
    obj! { "type" => "derived-from", "v" => 1, "sessionId" => sid, "sessions" => list![from] }
}

/// 两份 7 个计数逐项加起来
fn plus(a: [i64; 7], b: [i64; 7]) -> Vec<i64> {
    a.iter().zip(b).map(|(x, y)| x + y).collect()
}

/// `'codex:' + id`
fn codex(id: &str) -> String {
    format!("codex:{id}")
}

/// 对象里放一项（`d[key] = value`：已经有的键位置不动）；不是对象就 panic
fn put(v: &mut Value, key: &str, value: impl Into<Value>) {
    v.as_obj_mut().unwrap_or_else(|| panic!("不是对象，放不了 {key:?}")).insert(key, value);
}

/// 一路往下取到那个对象，要往里写的（`j['h'][who]` 这样的写法）：中间哪一步没有、不是对象就 panic
fn obj_at<'a>(v: &'a mut Value, path: &[&str]) -> &'a mut Obj {
    let mut cur = v;
    for key in path {
        cur = match cur.as_obj_mut().and_then(|o| o.get_mut(key)) {
            Some(next) => next,
            None => panic!("{path:?}：没有键 {key:?}"),
        };
    }
    cur.as_obj_mut().unwrap_or_else(|| panic!("{path:?} 不是对象"))
}

/// `dict(base, **extra)`：base 的一份拷贝，extra 里的键换成新的值（已经有的键位置不变，没有的接在后面）
fn merged(base: &Value, extra: &Value) -> Value {
    let mut copy = base.obj().clone();
    for (key, value) in extra.obj().iter() {
        copy.insert(key, value);
    }
    Value::Obj(copy)
}

/// `{k: d[k] for k in keys}`（没有这个键就 panic）
fn pick(d: &Value, keys: &[&str]) -> Value {
    Value::Obj(Obj::from_pairs(keys.iter().map(|k| (k.to_string(), d[*k].clone())).collect()))
}

/// `list(x)` / `for p in x`：对象给的是键，数组给的是各项
fn iter_of(v: &Value) -> Vec<Value> {
    match v {
        Value::Obj(o) => o.keys().map(Value::from).collect(),
        other => other.list().to_vec(),
    }
}

/// 对象的各个键（照先后）
fn keys(v: &Value) -> Vec<&str> {
    v.obj().keys().collect()
}

/// `sum(r[i] for r in rows.values())`
fn col_sum(rows: &Value, i: usize) -> i64 {
    rows.obj().values().map(|r| r[i].i64()).sum()
}

/// 往文件末尾接着写（`open(path, 'a')`：没有就建）
fn append(path: &Path, text: &str) {
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap_or_else(|e| panic!("打不开 {}：{e}", path.display()));
    f.write_all(text.as_bytes()).unwrap_or_else(|e| panic!("写不了 {}：{e}", path.display()));
}

fn mkdirs(path: &Path) {
    std::fs::create_dir_all(path).unwrap_or_else(|e| panic!("建不了目录 {}：{e}", path.display()));
}

fn unlink(path: &Path) {
    std::fs::remove_file(path).unwrap_or_else(|e| panic!("删不了 {}：{e}", path.display()));
}

/// `oct(os.stat(path).st_mode & 0o777)` 里的那个数
fn mode(path: &Path) -> u32 {
    fsx::mode(path) & 0o777
}

/// `path.stat().st_mtime_ns`
fn mtime_ns(path: &Path) -> i128 {
    let meta = std::fs::metadata(path).unwrap_or_else(|e| panic!("看不了 {}：{e}", path.display()));
    i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec())
}

/// dir 下面所有的 *.jsonl（`dir.rglob('*.jsonl')`：不跟着链接进目录）
fn rglob_jsonl(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("读不了目录 {}：{e}", dir.display())) {
            let entry = entry.unwrap_or_else(|e| panic!("读不了目录 {}：{e}", dir.display()));
            let kind = entry.file_type().unwrap_or_else(|e| panic!("看不了 {}：{e}", entry.path().display()));
            if entry.file_name().to_string_lossy().ends_with(".jsonl") {
                found.push(entry.path());
            }
            if kind.is_dir() {
                todo.push(entry.path());
            }
        }
    }
    found
}

/// local.json（这台设备统计好的）里这个工具、登录的邮箱是 email 的那些身份加起来：({小时: [7 个计数]}, [没有标价的模型…])
fn content(local: &Value, tool: &str, email: &str) -> (Value, Vec<String>) {
    let mut h = Obj::new();
    let mut um = std::collections::BTreeSet::new();
    for (who, rows) in local["acc"].obj().iter() {
        if who.starts_with(&format!("{tool}:")) && local["who"].get(who) == Some(&Value::from(email)) {
            for (k, row) in rows.obj().iter() {
                let old: Vec<i64> = h.get(k).map_or(vec![0; 7], |x| x.list().iter().map(Value::i64).collect());
                let sum: Vec<i64> = old.iter().zip(row.list()).map(|(a, b)| a + b.i64()).collect();
                h.insert(k, sum);
            }
            if let Some(models) = local["um"].get(who) {
                um.extend(models.list().iter().map(|m| m.str().to_string()));
            }
        }
    }
    (Value::Obj(h), um.into_iter().collect())
}

// ---------------------------------------------------------------- 时区和本地时间
//
// 原来的测试在 setUp 里 `os.environ['TZ'] = …; time.tzset()`，自己算时间（mktime、localtime）也照被测的程序用的那个时区。
// 这里一样：模块的进程里用例是一个接一个跑的，夹具把这个进程的 TZ 换掉、用例完了换回去；算本地时间用 C 库（和 Python 一样）。

/// 这个进程的时区换成 tz（None：去掉 TZ）
fn set_tz(tz: Option<&OsStr>) {
    extern "C" {
        fn tzset();
    }
    match tz {
        Some(tz) => std::env::set_var("TZ", tz),
        None => std::env::remove_var("TZ"),
    }
    // SAFETY: tzset 只是照 TZ 重读时区；这时这个进程里没有别的线程在算本地时间（用例一个接一个跑，看着它的那条线只等）
    unsafe { tzset() };
}

/// `time.mktime((年, 月, 日, 时, 分, 秒, 0, 0, -1))`：这个进程的时区里的这个时刻（是不是夏令时让 C 库自己判断）
fn mktime(year: i32, month: i32, day: i32, hour: i32, minute: i32, second: i32) -> f64 {
    // SAFETY: tm 是只有整数和指针的普通结构，全零是合法的值
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    (tm.tm_year, tm.tm_mon, tm.tm_mday) = (year - 1900, month - 1, day);
    (tm.tm_hour, tm.tm_min, tm.tm_sec, tm.tm_isdst) = (hour, minute, second, -1);
    // SAFETY: mktime 只读写给它的那一份 tm
    let secs = unsafe { libc::mktime(&mut tm) };
    assert!(secs != -1, "mktime 算不出 {year}-{month}-{day} {hour}:{minute}:{second}");
    secs as f64
}

/// `time.localtime(secs)`（小数部分不要）
fn localtime(secs: f64) -> libc::tm {
    // time_t：musl 上 libc 把这个名字标成了过时的，让编译器自己推
    let when = secs.floor() as _;
    // SAFETY: tm 是只有整数和指针的普通结构，全零是合法的值
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: 两个指针都指着这里的变量，localtime_r 只写给它的那一份 tm
    assert!(!unsafe { libc::localtime_r(&when, &mut tm) }.is_null(), "localtime_r 失败");
    tm
}

/// `time.localtime(secs)[3:6]`：（时, 分, 秒）
fn local_hms(secs: f64) -> (i32, i32, i32) {
    let tm = localtime(secs);
    (tm.tm_hour, tm.tm_min, tm.tm_sec)
}

/// `time.localtime(secs).tm_wday`：周一是 0（C 库里周日是 0）
fn local_wday(secs: f64) -> i32 {
    (localtime(secs).tm_wday + 6) % 7
}

/// `time.strftime(format, time.localtime(secs))`（这个进程没设过语言环境：星期的缩写是英文的）
fn local_strftime(format: &CStr, secs: f64) -> String {
    let tm = localtime(secs);
    let mut buf = [0u8; 64];
    // SAFETY: buf 有 64 个字节，strftime 最多写这么多；format 以 NUL 结尾
    let n = unsafe { libc::strftime(buf.as_mut_ptr().cast(), buf.len(), format.as_ptr(), &tm) };
    assert!(n > 0, "strftime 什么都没写");
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

// ---------------------------------------------------------------- 夹具

/// `Home.write` 写的内容：文字原样写，JSON 照 `json.dumps` 默认的写法
enum Data<'a> {
    Text(&'a str),
    Json(&'a Value),
}

impl<'a> From<&'a str> for Data<'a> {
    fn from(text: &'a str) -> Data<'a> {
        Data::Text(text)
    }
}

impl<'a> From<&'a String> for Data<'a> {
    fn from(text: &'a String) -> Data<'a> {
        Data::Text(text)
    }
}

impl<'a> From<&'a Value> for Data<'a> {
    fn from(value: &'a Value) -> Data<'a> {
        Data::Json(value)
    }
}

/// 写一个文件（上面的目录没有就建），mode 给了就再改权限；给出它的路径（原来的 `Home.write`）
fn write<'a>(path: impl AsRef<Path>, data: impl Into<Data<'a>>, mode: Option<u32>) -> PathBuf {
    let path = path.as_ref().to_path_buf();
    match data.into() {
        Data::Text(text) => fsx::write(&path, text),
        Data::Json(value) => fsx::write(&path, dumps(value)),
    }
    if let Some(mode) = mode {
        fsx::chmod(&path, mode);
    }
    path
}

/// 一个临时的 HOME（一台设备）：往里放夹具、在里面跑辅助程序
struct Home {
    home: PathBuf,
    cca: PathBuf,
    /// 跑辅助程序时的环境（只有这几个）
    env: Vec<(String, String)>,
    /// 这台设备在 Team 里的那把密钥的指纹（Crypto 的夹具填的）
    fp: String,
}

impl Home {
    fn new(home: PathBuf, tz: &str) -> Home {
        let cca = home.join(".cca");
        mkdirs(&cca);
        std::fs::create_dir(home.join("bin")).unwrap();
        fsx::write(cca.join("config.json"), "{}");
        let env = [
            ("HOME", home.display().to_string()),
            ("CCA_HOME", cca.display().to_string()),
            ("CCA_TOOL", "claude".to_string()),
            ("TZ", tz.to_string()),
            ("PATH", format!("{}:/usr/bin:/bin", home.join("bin").display())),
            ("CCA_KEYSTORE", "file".to_string()),
        ];
        let dev = Home { home, cca, env: env.into_iter().map(|(k, v)| (k.to_string(), v)).collect(), fp: String::new() };
        // 真的钥匙串、网络碰不到：要用的由用例换成假的
        for name in ["security", "curl", "ssh", "ssh-keygen"] {
            dev.fake(name, &guard(name));
        }
        dev
    }

    fn fake(&self, name: &str, script: &str) {
        fsx::write_script(self.home.join("bin").join(name), &format!("#!/bin/sh\n{script}"));
    }

    /// 环境里设一个（已经有的换掉值）
    fn set_env(&mut self, key: &str, value: &str) {
        match self.env.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value.to_string(),
            None => self.env.push((key.to_string(), value.to_string())),
        }
    }

    /// 在这台设备的环境里起辅助程序的一条命令（env：这一次多设的），还没跑
    fn helper(&self, argv: &[&str], env: &[(&str, &str)]) -> Cmd {
        let mut cmd = Cmd::new(harness::helper());
        cmd.args(argv).envs(self.env.iter().map(|(k, v)| (k.as_str(), v.as_str()))).envs(env.iter().copied());
        cmd
    }

    fn run(&self, argv: &[&str], env: &[(&str, &str)]) -> Ran {
        ran(self.helper(argv, env).timeout(Duration::from_secs(120)))
    }

    /// 账号目录里 Claude Code 的配置目录
    fn cdir(&self, key: &str) -> PathBuf {
        self.cca.join("accounts").join(ident(email_of(key))).join("claude")
    }

    /// cca cost sync --json 该以 rc 退出、stderr 上什么都不说；给出它打印的
    fn sync_said(&self, flags: &[&str], rc: i32) -> String {
        let argv: Vec<&str> = ["cost-sync", "--json"].iter().chain(flags).copied().collect();
        let r = self.run(&argv, &[]);
        if (r.code, r.err.as_str()) != (rc, "") {
            panic!("cost-sync 的退出码是 {}（该是 {rc}）：{}{}", r.code, r.out, r.err);
        }
        r.out
    }

    /// cca cost sync --json：统计一次（读新增的会话记录、发布 local.json），到时候了再和别的设备同步。返回它打印的那份
    fn sync(&self, flags: &[&str]) -> Value {
        loads(&self.sync_said(flags, 0))
    }

    fn cost(&self, name: &str) -> Value {
        fsx::read_json(self.cca.join("cost").join(name))
    }
}

/// 各份夹具共用的：一个临时目录（root）、里面的一台设备（dev，HOME 是 root/home），这个进程的时区也换成 tz
struct Base {
    root: PathBuf,
    dev: Home,
}

impl Base {
    /// 没有另外说的夹具用的时区（原来的 `Base.TZ`）
    const TZ: &'static str = "Asia/Shanghai";

    fn new(t: &mut Ctx, tz: &str) -> Base {
        let root = t.tmp("cca-cost-");
        let dev = Home::new(root.join("home"), tz);
        let old_tz: Option<OsString> = std::env::var_os("TZ");
        set_tz(Some(OsStr::new(tz))); // 用例自己算时间（mktime、localtime）也照这个时区
        t.defer(move || set_tz(old_tz.as_deref()));
        let dir = root.clone();
        t.defer(move || {
            let mut stray = Vec::new();
            for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("读不了目录 {}：{e}", dir.display())).flatten() {
                let log = entry.path().join("unexpected-commands.log");
                if log.exists() {
                    stray.push(format!("{}：{}", log.display(), fsx::try_read_text(&log).unwrap_or_default()));
                }
            }
            assert!(stray.is_empty(), "调到了没准备假命令的：{stray:#?}");
        });
        Base { root, dev }
    }
}

// 价格表（Prices）只能在进程内测，在 cli/src/cmd/cost.rs 的单元测试里：
// 会话记录里的模型名 → 价格表里的写法：model_names_like_python_test
// Anthropic 的标价（缓存、快速模式、只在美国推理、长上下文、网页搜索、没有公开价格的）：claude_prices_like_python_test
// OpenAI 的标价（档位、长上下文、缓存写）：codex_prices_like_python_test

// ---------------------------------------------------------------- Scan

/// 读一遍会话记录的结果：看了几个文件、新算进来几条、读了多少字节
struct Stat {
    files: i64,
    records: i64,
    bytes: i64,
}

struct Scan {
    b: Base,
    t0: i64,
    /// ~/.claude/projects/-work
    proj: PathBuf,
    /// ~/.codex/sessions/2026/11/10
    rollouts: PathBuf,
    /// 上一次 scan() 读完以后记下的（scan.json）
    j: Value,
}

impl Scan {
    fn new(t: &mut Ctx) -> Scan {
        Scan::new_in(t, Base::TZ)
    }

    fn new_in(t: &mut Ctx, tz: &str) -> Scan {
        let b = Base::new(t, tz);
        let t0 = (now_secs() as i64 / 3600 - 48) * 3600;
        let proj = b.dev.home.join(".claude/projects/-work");
        mkdirs(&proj);
        let rollouts = b.dev.home.join(".codex/sessions/2026/11/10");
        mkdirs(&rollouts);
        Scan { b, t0, proj, rollouts, j: Value::Null }
    }

    fn dev(&self) -> &Home {
        &self.b.dev
    }

    fn codex(&self, ts: i64, kind: &str, payload: Value) -> Value {
        obj! { "timestamp" => iso(ts), "type" => kind, "payload" => payload }
    }

    fn tokens(&self, ts: i64, total: &Value, last: &Value) -> Value {
        let info = obj! { "total_token_usage" => total, "last_token_usage" => last };
        self.codex(ts, "event_msg", obj! { "type" => "token_count", "info" => info, "rate_limits" => obj! {} })
    }

    /// 统计一次（cca cost sync）：(统计的结果, 同步的结果)
    fn run_cost(&self) -> (Value, Value) {
        let doc = self.dev().sync(&[]);
        (doc["scan"].clone(), doc["sync"].clone())
    }

    /// 读一遍会话记录里新增的：看了几个文件、新算进来几条、读了多少字节；self.j 是读完以后记下的（scan.json）
    fn scan(&mut self) -> Stat {
        let s = self.run_cost().0;
        self.j = self.dev().cost("scan.json");
        Stat { files: s["files"].i64(), records: s["records"].i64(), bytes: s["read_bytes"].i64() }
    }

    /// 这个身份（None：认不出是谁的）各个小时加起来的 7 个计数
    fn total(&self, who: Option<&str>) -> Vec<i64> {
        let none = obj! {};
        let rows = match who {
            None => &self.j["orphan"],
            Some(who) => self.j["h"].get(who).unwrap_or(&none),
        };
        (0..7).map(|i| col_sum(rows, i)).collect()
    }

    fn write_all(&self) {
        let t0 = self.t0;
        let synthetic = obj! { "model" => "<synthetic>", "usage" => obj! { "input_tokens" => 9 } };
        let mention = obj! { "content" => "mentions \"usage\" and \"assistant\" and \"session-owner\"" };
        let s1 = [
            obj! { "type" => "permission-mode", "mode" => "default", "sessionId" => "s1" },
            owner(U1, "s1"),
            r(t0, "m1"),
            r(t0, "m1"), // 同一条回复的两块：只算一次
            obj! { "type" => "assistant", "timestamp" => iso(t0), "message" => synthetic },
            obj! { "type" => "user", "timestamp" => iso(t0), "message" => mention },
            reply(t0 + 3600, "m2", "s1", "claude-unknown-1", &[]),
            owner(U2, "s1"), // 换了账号续接：以后的回复是 U2 的
            r(t0 + 7200, "m3"),
        ];
        fsx::write(self.proj.join("s1.jsonl"), jl(&s1));
        let sub = self.proj.join("s1/subagents");
        mkdirs(&sub);
        fsx::write(sub.join("agent-a.jsonl"), jl(&[r(t0 + 1800, "m4"), r(t0 + 9000, "m5")]));
        // 没有 session-owner（旧版本）：认不出是谁的
        fsx::write(self.proj.join("s2.jsonl"), jl(&[reply(t0, "m6", "s2", OPUS, &[])]));
        let usage = |input: i64, cached: i64, output: i64, reasoning: i64, total: i64| {
            obj! {
                "input_tokens" => input, "cached_input_tokens" => cached, "output_tokens" => output,
                "reasoning_output_tokens" => reasoning, "total_tokens" => total,
            }
        };
        let last1 = usage(10000, 8000, 500, 100, 10500);
        let tot1 = last1.clone();
        let last2 = usage(2000, 0, 100, 0, 2100);
        let tot2 = usage(12000, 8000, 600, 100, 12600);
        let last3 = usage(1000, 0, 0, 0, 1000);
        let tot3 = usage(13000, 8000, 600, 100, 13600);
        let settings = obj! { "model" => "gpt-6-astra", "service_tier" => "priority", "model_provider_id" => "openai" };
        let rollout_a = [
            self.codex(t0, "session_meta", obj! { "id" => "th-1", "creator_user_id" => U3, "model_provider" => "openai" }),
            self.codex(t0, "event_msg", obj! { "type" => "thread_settings_applied", "thread_settings" => settings }),
            self.tokens(t0 + 10, &tot1, &last1),
            self.tokens(t0 + 11, &tot1, &last1), // 同一次请求又报了一遍（只是额度更新了）
            self.codex(t0 + 12, "event_msg", obj! { "type" => "token_count", "info" => Value::Null, "rate_limits" => obj! {} }),
            self.tokens(t0 + 20, &tot2, &last2),
            // 复制进来的历史
            self.codex(t0 + 21, "session_meta", obj! { "id" => "th-0", "creator_user_id" => U4, "model_provider" => "openai" }),
            self.codex(t0 + 22, "turn_context", obj! { "model" => "gpt-6-sol" }),
            self.tokens(t0 + 30, &tot3, &last3),
        ];
        fsx::write(self.rollouts.join("rollout-a.jsonl"), jl(&rollout_a));
        let rollout_b = [
            // 用户自己配的第三方接口：不算（cca 的第三方 API 账号的接口叫 cca，算：codex_api_marks）
            self.codex(t0, "session_meta", obj! { "id" => "th-2", "creator_user_id" => U3, "model_provider" => "gateway" }),
            self.codex(t0, "turn_context", obj! { "model" => "gpt-6-astra" }),
            self.tokens(t0 + 5, &tot1, &last1),
        ];
        fsx::write(self.rollouts.join("rollout-b.jsonl"), jl(&rollout_b));
    }

    /// cca _session-start 账号目录名（Claude Code 的 SessionStart hook）：data 经 stdin 给。什么都不说、总是成功
    fn hook(&self, name: &str, data: &str) {
        let r = ran(self.dev().helper(&["session-start", name], &[]).input(data).timeout(Duration::from_secs(30)));
        assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""), "hook 的 stdout 会进 Claude 的上下文：什么都不说");
    }

    /// 账号目录里会话开始的记录（sessions.jsonl）：rows 是 (会话 id, 时间)
    fn marks(&self, adir: &Path, rows: &[(&str, i64)]) {
        mkdirs(adir);
        let rows: Vec<Value> = rows.iter().map(|(s, at)| obj! { "sid" => *s, "at" => *at, "source" => "startup" }).collect();
        append(&adir.join("sessions.jsonl"), &jl(&rows));
    }

    /// Claude App 的会话开始的记录（cost/desktop-sessions.jsonl）：rows 是 (会话 id, 时间, App 登录的账号的 accountUuid)
    fn desktop(&self, rows: &[(&str, i64, &str)]) {
        let cost = self.dev().cca.join("cost");
        if !cost.is_dir() {
            std::fs::create_dir(&cost).unwrap_or_else(|e| panic!("建不了目录 {}：{e}", cost.display()));
        }
        let rows: Vec<Value> =
            rows.iter().map(|(s, at, u)| obj! { "sid" => *s, "at" => *at, "source" => "startup", "uuid" => *u }).collect();
        append(&cost.join("desktop-sessions.jsonl"), &jl(&rows));
    }

    /// cca _session-start --desktop（cca cost hook 加的 hook，Claude App 里的会话）：环境变量只有 env 和 HOME 这些
    fn desktop_hook(&self, data: &str, env: &[(&str, &str)]) {
        let r = ran(self.dev().helper(&["session-start", "--desktop"], env).input(data).timeout(Duration::from_secs(30)));
        assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""), "hook 的 stdout 会进 Claude 的上下文：什么都不说");
    }

    /// 账号表（官方账号 a、b，kimi 是 true 时再加一个第三方 API 账号）和两个账号目录里登录着的身份（a 是 U1，b 是 U2）
    fn two_accounts(&self, a: &str, b: &str, kimi: bool) {
        let mut table = obj! { a => "US-A", b => "US-B" };
        if kimi {
            put(&mut table, "kimi", obj! { "id" => "kimi1", "base_url" => "https://api.example.com/anthropic" });
        }
        write(self.dev().cca.join("accounts.json"), &table, None);
        for (key, u) in [(a, U1), (b, U2)] {
            let who = obj! { "oauthAccount" => obj! { "accountUuid" => u, "emailAddress" => email_of(key) } };
            write(self.dev().cdir(key).join(".claude.json"), &who, None);
        }
    }
}

/// 价格表里没有的版本（claude-opus-5-4：没出过的，收录了新模型也不用跟着改）：按同系列里不比它新、最新的（claude-opus-5）估算，算进金额、
/// 不记成没有标价的（um）；认不出系列的（claude-new-9）照旧只计请求数
fn new_model_versions(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    write(fx.dev().cca.join("accounts.json"), &obj! { "bob(bob@example.com)" => "US-A" }, None); // 有官方账号才统计
    let s9 = [
        owner(U1, "s9"),
        reply(t0, "n1", "s9", "claude-opus-5-4", &[]),
        reply(t0 + 60, "n2", "s9", OPUS, &[]),
        reply(t0 + 120, "n3", "s9", "claude-new-9", &[]),
    ];
    fsx::write(fx.proj.join("s9.jsonl"), jl(&s9));
    fx.scan();
    assert_eq!(
        fx.total(Some(&claude(U1))),
        [13500, 3, 3000, 300, 0, 0, 1],
        "按 opus 5 估算的 7500、opus 5.5 的 6000；认不出系列的只计请求数"
    );
    assert_eq!(iter_of(&fx.j["um"][claude(U1).as_str()]), [Value::from("claude-new-9")], "估算的不算没有标价");
    let model = |m: &str| -> Vec<i64> {
        let hm = &fx.j["hm"][claude(U1).as_str()];
        (0..7).map(|i| hm.obj().values().filter_map(|ms| ms.get(m)).map(|r| r[i].i64()).sum()).collect()
    };
    assert_eq!(model("claude-opus-5-4"), [7500, 1, 1000, 100, 0, 0, 0], "按模型分的：估算的那一项有金额、不算没有标价");
    assert_eq!(model("claude-new-9"), [0, 1, 1000, 100, 0, 0, 1]);
}

/// Codex 的自动审查（codex-auto-review，官方没有公开价格）：默认按 gpt-6-luna 估算（算进金额、不记成没有标价的）；cost-review-set 换成
/// 价格表里别的模型（config.json 的 cost_review_as），下一次统计从头重算（scan.json 的 ra 对不上），金额照新的算；本来就是它只说一句；
/// default 改回去（去掉这一项）；不认识的退出码 3、说能选哪些；_gui state 的 config.cost_review 跟着变
fn review_model_setting(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    write(fx.dev().cca.join("accounts.json"), &obj! { "bob(bob@example.com)" => "US-A" }, None); // 有官方账号才统计
    let used = obj! {
        "input_tokens" => 20000, "cached_input_tokens" => 8000, "output_tokens" => 900, "reasoning_output_tokens" => 0, "total_tokens" => 20900
    };
    // 各在各的时间：Codex 按时间 + 累计用量去重（一样的会当成复制进来的历史）
    for (i, (id, model)) in [("th-l", "gpt-6-luna"), ("th-a", "gpt-6-astra"), ("th-r", "codex-auto-review")].into_iter().enumerate()
    {
        let at = t0 + 100 * i as i64;
        let rows = [
            fx.codex(at, "session_meta", obj! { "id" => id, "creator_user_id" => U3, "model_provider" => "openai" }),
            fx.codex(at, "turn_context", obj! { "model" => model }),
            fx.tokens(at + 10, &used, &used),
        ];
        fsx::write(fx.rollouts.join(format!("rollout-{id}.jsonl")), jl(&rows));
    }
    // 一份早就有了的会话记录（修改时间在这几次请求以前）：从头重算时比它还早的小时沿用以前算好的（cost_keep_old），这几次请求所在的小时照新的算
    let old = fx.rollouts.join("rollout-th-0.jsonl");
    fsx::write(
        &old,
        jl(&[fx.codex(t0 - 86400, "session_meta", obj! { "id" => "th-0", "creator_user_id" => U3, "model_provider" => "openai" })]),
    );
    utime(&old, t0 - 86400, true);
    let model = |fx: &Scan, m: &str| -> Vec<i64> {
        let hm = &fx.j["hm"][codex(U3).as_str()];
        (0..7).map(|i| hm.obj().values().filter_map(|ms| ms.get(m)).map(|r| r[i].i64()).sum()).collect()
    };
    let set = |fx: &Scan, m: &str| fx.dev().run(&["cost-review-set", m], &[("CCA_COST", "off")]);
    let cfg = |fx: &Scan| fsx::read_json(fx.dev().cca.join("config.json"));
    assert_eq!(fx.scan().records, 3);
    assert_eq!(fx.j["ra"].str(), "gpt-6-luna", "scan.json 记着按哪个算的");
    let (luna, astra) = (model(&fx, "gpt-6-luna"), model(&fx, "gpt-6-astra"));
    assert!(luna[0] > 0 && astra[0] > luna[0] && luna[6] == 0, "{luna:?} {astra:?}");
    assert_eq!(model(&fx, "codex-auto-review"), luna, "默认按 GPT-6 Luna：算进金额，不算没有标价");
    assert!(fx.j["um"].get(codex(U3).as_str()).is_none(), "没有标价的里面没有它：{}", fx.j["um"]);
    assert_eq!(fx.scan().records, 0, "没换：接着上次读");
    let r = set(&fx, "gpt-6-astra");
    assert_eq!(
        (r.code, r.out.trim(), r.err.as_str()),
        (0, "已改成按 gpt-6-astra 的价格折算；正在后台从头重新统计一遍，统计完金额照新的算", ""),
        "{r:?}"
    );
    assert_eq!(cfg(&fx)["cost_review_as"].str(), "gpt-6-astra");
    assert_eq!(fx.scan().records, 3, "换了：从头重算");
    assert_eq!((fx.j["ra"].str(), model(&fx, "codex-auto-review")), ("gpt-6-astra", astra.clone()), "照新的模型算");
    // _gui state 的 config.cost_review：自动审查的模型名、现在按哪个、默认的、能选的（照价格表，名字是好读的）
    let ro = [("CCA_RO", "1"), ("CCA_TOOL", "claude"), ("CCA_COST", "off")];
    let st = loads(&fx.dev().run(&["gui-state"], &ro).out);
    let cr = &st["config"]["cost_review"];
    assert_eq!(
        (cr["model"].str(), cr["as"].str(), cr["default"].str()),
        ("codex-auto-review", "gpt-6-astra", "gpt-6-luna"),
        "{cr}"
    );
    assert!(cr["choices"].list().iter().any(|c| c["id"].str() == "gpt-6-luna" && c["name"].str() == "GPT-6 Luna"), "{cr}");
    let r = set(&fx, "gpt-6-astra");
    assert_eq!((r.code, r.out.trim()), (0, "本来就是按 gpt-6-astra 的价格折算"), "{r:?}");
    let r = set(&fx, "gpt-9-nova");
    assert!(
        r.code == 3
            && r.out.starts_with("不认识的模型：gpt-9-nova。可以选：gpt-6.3-astra、gpt-6.2-astra、")
            && r.out.contains("、gpt-6-luna、"),
        "{r:?}"
    );
    assert_eq!(cfg(&fx)["cost_review_as"].str(), "gpt-6-astra", "不认识的不改");
    let r = set(&fx, "default");
    assert_eq!(
        (r.code, r.out.trim()),
        (0, "已改回默认：按 gpt-6-luna 的价格折算；正在后台从头重新统计一遍，统计完金额照新的算"),
        "{r:?}"
    );
    assert!(cfg(&fx).get("cost_review_as").is_none(), "默认的不写");
    let r = set(&fx, "status");
    let head =
        "Codex 的自动审查（codex-auto-review）官方没有公开价格，现在按 gpt-6-luna 的价格折算（默认）\n可以换成：gpt-6.3-astra、gpt-6.2-astra、";
    assert!(r.code == 0 && r.out.starts_with(head), "{r:?}");
    assert_eq!((fx.scan().records, model(&fx, "codex-auto-review")), (3, luna), "改回去：再从头重算");
}

/// 账号目录（`cdir(key).parent`）
fn adir_of(dev: &Home, key: &str) -> PathBuf {
    dev.cdir(key).parent().expect("账号目录").to_path_buf()
}

fn scan_and_increments(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let (t0, s1, s2) = (fx.t0, fx.proj.join("s1.jsonl"), fx.proj.join("s2.jsonl"));
    write(fx.dev().cca.join("accounts.json"), &obj! { "bob(bob@example.com)" => "US-A" }, None); // 有官方账号才统计
    fx.write_all();
    let s = fx.scan();
    let astra = (2000 * 10 + 8000 + 500 * 50) * 2;
    assert_eq!(
        fx.total(Some(&claude(U1))),
        [12000, 3, 3000, 300, 0, 0, 1],
        "U1：m1、m2（没有标价）、子代理在换号以前的 m4；重复的、<synthetic>、只是提到这些字的行都不算"
    );
    assert_eq!(fx.total(Some(&claude(U2))), [12000, 2, 2000, 200, 0, 0, 0], "U2：换号以后的 m3，子代理按时间认的 m5");
    assert_eq!(fx.total(None), [6000, 1, 1000, 100, 0, 0, 0], "没有 session-owner 的：记成认不出是谁的");
    assert_eq!(
        fx.total(Some(&codex(U3)))[..2],
        [astra + (2000 * 10 + 100 * 50) * 2 + 1000 * 2 * 2, 3],
        "Codex：重复报的不算；后面的 session_meta 是复制进来的历史，不换人；换了模型照新的算，档位不变"
    );
    assert!(!fx.j["h"].obj().contains_key(&codex(U4)));
    assert_eq!(iter_of(&fx.j["um"][claude(U1).as_str()]), [Value::from("claude-unknown-1")]);
    assert_eq!((s.files, s.records), (5, 9));
    assert!(truthy(&fx.j["done"]));
    // 增量：没变的不重读；写到一半的行等写完才算；从头改写的文件重读，靠去重不重复计
    let s = fx.scan();
    assert_eq!((s.records, s.bytes), (0, 0));
    append(&s1, jl(&[r(t0 + 9600, "m7")]).trim_end_matches('\n'));
    assert_eq!(fx.scan().records, 0, "还没写完的一行（没有换行）不算");
    append(&s1, "\n");
    assert_eq!(fx.scan().records, 1);
    assert_eq!(fx.total(Some(&claude(U2)))[1], 3, "接着读的还是 U2 的（读到哪、是谁的都记着）");
    let rewritten =
        [obj! { "type" => "summary", "summary" => "x" }, reply(t0, "m6", "s2", OPUS, &[]), reply(t0 + 60, "m8", "s2", OPUS, &[])];
    fsx::write(&s2, jl(&rewritten));
    assert_eq!(fx.scan().records, 1, "改写过（开头变了）：从头读，读过的 m6 不重复计");
    let tmp = fx.proj.join("s2.tmp");
    fsx::write(&tmp, fsx::read_text(&s2));
    std::fs::rename(&tmp, &s2).unwrap();
    assert_eq!(fx.scan().records, 0, "换成了另一个文件（内容一样）：从头读，都去重了");
    assert_eq!(fx.total(None)[1], 2);
    let long_ago = (now_secs() - (40 * 86400) as f64).floor() as i64;
    append(&s2, &jl(&[reply(long_ago, "m9", "s2", OPUS, &[])]));
    assert_eq!(fx.scan().records, 0, "第一次全读以后，35 天以前的回复不算（去重的记录已经清掉了）");
    unlink(&fx.proj.join("s1/subagents/agent-a.jsonl"));
    fx.scan();
    let left: Vec<Value> = iter_of(&fx.j["files"]).into_iter().filter(|p| p.str().contains("agent-a")).collect();
    assert!(left.is_empty(), "删掉的文件不再记着：{left:?}");
    append(&s1, &format!("{{\"type\":\"assistant\",\"usage\":{{broken\n{}", jl(&[r(t0 + 9700, "m10")])));
    assert_eq!(fx.scan().records, 1, "坏的一行跳过，后面的照读");
}

/// workflow 的代理（Claude Code 2.1.332 实测）：会话记录在所在会话的 subagents/workflows/<runId>/agent-<id>.jsonl（sessionId 是
/// 所在的会话，没有 session-owner），和 Agent 工具起的子代理（subagents 下面一层）一样按所在会话的时间线认账号；和它们在一起的
/// journal.jsonl（workflow 的进度）、.meta.json 不读，链接进的目录不跟。以前只读 subagents 下面一层，workflow 的一条都没算
fn workflow_agents(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    write(fx.dev().cca.join("accounts.json"), &obj! { "bob(bob@example.com)" => "US-A" }, None); // 有官方账号才统计
    let sid = "s7";
    let rows = [
        owner(U1, sid),
        reply(t0, "w1", sid, OPUS, &[]),
        reply(t0 + 3600, "w2", sid, OPUS, &[]),
        owner(U2, sid), // 换了账号：从 w2 以后（子代理的记录按时间认）是 U2 的
        reply(t0 + 7200, "w3", sid, OPUS, &[]),
    ];
    fsx::write(fx.proj.join("s7.jsonl"), jl(&rows));
    let agent = |ts: i64, mid: &str, id: &str| {
        let mut v = reply(ts, mid, sid, OPUS, &[("agentId", id)]);
        put(&mut v, "isSidechain", true);
        v
    };
    let sub = fx.proj.join("s7/subagents");
    let run = sub.join("workflows/wf_0a1b2c3d-4e5");
    mkdirs(&run);
    fsx::write(sub.join("agent-aa.jsonl"), jl(&[agent(t0 + 600, "a1", "aa")]));
    fsx::write(run.join("agent-bb.jsonl"), jl(&[agent(t0 + 1800, "b1", "bb"), agent(t0 + 9000, "b2", "bb")]));
    fsx::write(run.join("agent-bb.meta.json"), "{\"agentType\":\"workflow\"}\n");
    let journal = [
        obj! { "type" => "launched", "runId" => "wf_0a1b2c3d-4e5" },
        obj! { "type" => "started", "agentId" => "bb" },
        obj! { "type" => "result", "agentId" => "bb", "result" => "done" },
    ];
    fsx::write(run.join("journal.jsonl"), jl(&journal));
    std::os::unix::fs::symlink("..", run.join("up")).expect("建不了链接");
    let s = fx.scan();
    let one = [6000, 1, 1000, 100, 0, 0, 0];
    assert_eq!(
        (fx.total(Some(&claude(U1))), fx.total(Some(&claude(U2)))),
        (one.map(|x| x * 4).to_vec(), one.map(|x| x * 2).to_vec()),
        "U1：w1、w2，子代理的 a1，workflow 的代理在换号以前的 b1；U2：换号以后的 w3、代理的 b2（按所在会话的时间线认）"
    );
    assert_eq!(fx.total(None), [0; 7], "没有记成认不出是谁的");
    let mut read: Vec<String> =
        iter_of(&fx.j["files"]).iter().filter_map(|p| p.str().rsplit_once("/-work/").map(|(_, rel)| rel.to_string())).collect();
    read.sort();
    assert_eq!(
        read,
        ["s7.jsonl", "s7/subagents/agent-aa.jsonl", "s7/subagents/workflows/wf_0a1b2c3d-4e5/agent-bb.jsonl"],
        "journal.jsonl、.meta.json 不读，链接进的目录不跟"
    );
    assert_eq!((s.files, s.records), (3, 6));
    // 以后又起了一个 workflow：新的目录、新的文件，接着读
    let run2 = sub.join("workflows/wf_9f8e7d6c-5b4");
    mkdirs(&run2);
    fsx::write(run2.join("agent-cc.jsonl"), jl(&[agent(t0 + 9600, "c1", "cc")]));
    assert_eq!(fx.scan().records, 1);
    assert_eq!(fx.total(Some(&claude(U2))), one.map(|x| x * 3));
}

/// 补缺口（cli/src/cmd/cost/gap.rs）：Claude Code 退出时记下的合计（cost-state）比会话记录里算出来的多（压缩时写摘要的请求、
/// Haiku 的小请求、网页搜索不进会话记录）：差的补进那次运行最后一条回复的小时、那时的账号下（请求数不动），按每次运行合计
/// 增加的多少分；再读一遍、换成另一个文件从头读都不重复补
fn cost_state_gap(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    write(fx.dev().cca.join("accounts.json"), &obj! { "bob(bob@example.com)" => "US-A" }, None); // 有官方账号才统计
    let (sid, haiku) = ("s8", "claude-haiku-5-5");
    let mut rows = vec![owner(U1, sid)];
    rows.extend((0..5).map(|i| reply(t0 + i * 60, &format!("g{i}"), sid, OPUS, &[])));
    // 第一次运行：会话记录里 5 条（输入 5000、输出 500）；合计里多 500 个输入、1 次网页搜索，还有 Haiku 的
    rows.push(cost_state(sid, Some(t0 - 5), &[(OPUS, [5500, 500, 0, 0, 0, 1]), (haiku, [3000, 300, 0, 0, 0, 0])]));
    let path = fx.proj.join("s8.jsonl");
    fsx::write(&path, jl(&rows));
    fx.scan();
    let counted = [30000, 5, 5000, 500, 0, 0, 0];
    // opus：500 × 4 + 搜索一次 10000；haiku：3000 × 0.1 + 300 × 0.5
    let gap = [2000 + 10000 + 450, 0, 500 + 3000, 300, 0, 0, 0];
    assert_eq!(fx.total(Some(&claude(U1))), plus(counted, gap));
    let hour = t0.to_string();
    assert_eq!(
        fx.j["hm"][claude(U1).as_str()][hour.as_str()][haiku],
        list![450, 0, 3000, 300, 0, 0, 0],
        "Haiku 那一项只有补的，记在那次运行最后一条回复的小时"
    );
    assert_eq!(fx.scan().records, 0);
    assert_eq!(fx.total(Some(&claude(U1))), plus(counted, gap), "再读一遍：不重复补");
    // 第二次运行（续接，换了账号）：会话记录里 2 条，合计里又多 300 个输入
    let more = [
        owner(U2, sid),
        reply(t0 + 7200, "g5", sid, OPUS, &[]),
        reply(t0 + 7260, "g6", sid, OPUS, &[]),
        cost_state(sid, Some(t0 - 5), &[(OPUS, [7800, 700, 0, 0, 0, 1]), (haiku, [3000, 300, 0, 0, 0, 0])]),
    ];
    append(&path, &jl(&more));
    fx.scan();
    // 一共少算 800 个输入：按两次运行的合计增加的 5500 : 2300 分（564、236）；网页搜索、Haiku 的都在第一次
    let u1 = plus(counted, [564 * 4 + 10000 + 450, 0, 564 + 3000, 300, 0, 0, 0]);
    let u2 = plus([12000, 2, 2000, 200, 0, 0, 0], [236 * 4, 0, 236, 0, 0, 0, 0]);
    assert_eq!((fx.total(Some(&claude(U1))), fx.total(Some(&claude(U2)))), (u1.clone(), u2.clone()));
    // 换成了另一个文件（内容一样）：从头读，回复都去重了，合计也都认过了
    let tmp = fx.proj.join("s8.tmp");
    fsx::write(&tmp, fsx::read_text(&path));
    std::fs::rename(&tmp, &path).unwrap();
    assert_eq!(fx.scan().records, 0);
    assert_eq!((fx.total(Some(&claude(U1))), fx.total(Some(&claude(U2)))), (u1.clone(), u2), "不重复补");
    let row = &fx.j["ss"]["claude:s8"];
    assert_eq!(row["b"].list().len(), 2, "认了两个合计（重读到的不再认）");
    assert!(!row.obj().contains_key("f"));
    let local = fx.dev().cost("local.json");
    assert_eq!(col_sum(&local["acc"][claude(U1).as_str()], 0), u1[0], "发布的（别的设备看到的）也带着补的");
    assert!(!local.obj().contains_key("ss"), "账本不发布");
    // 每个会话的用量（session-usage.json，只在本机）：补上的加进这个会话（按身份、按模型），g 是一共补了多少
    let u2 = plus([12000, 2, 2000, 200, 0, 0, 0], [236 * 4, 0, 236, 0, 0, 0, 0]);
    let doc = fx.dev().cost("session-usage.json");
    let row = &doc["rows"].list()[0];
    let ints = |v: &Value| -> Vec<i64> { v.list().iter().map(|x| x.i64()).collect() };
    assert_eq!(
        (row["id"].str(), ints(&row["w"][claude(U1).as_str()]), ints(&row["w"][claude(U2).as_str()]), row["g"].i64()),
        (sid, u1, u2, 564 * 4 + 10000 + 450 + 236 * 4)
    );
    assert_eq!(ints(&row["m"][haiku]), [450, 0, 3000, 300, 0, 0, 0], "只有补上的模型：0 次请求");
}

/// 续接以后正在运行的那一次（还没写合计）：它的回复（主会话的按位置、子代理的按时间）先放着，不和上一个合计比，补的不往回退；
/// 后来才读到的上一次的子代理回复照样算进上一次；下一个合计到了一起算
fn cost_state_pending(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    write(fx.dev().cca.join("accounts.json"), &obj! { "bob(bob@example.com)" => "US-A" }, None); // 有官方账号才统计
    let sid = "s9";
    let path = fx.proj.join("s9.jsonl");
    let rows = [
        owner(U1, sid),
        reply(t0, "p1", sid, OPUS, &[]),
        // 第一次运行：p1 和子代理的 a1、a3（a3 后来才读到），合计里多 400 个输入
        cost_state(sid, Some(t0 - 5), &[(OPUS, [3400, 300, 0, 0, 0, 0])]),
        // 第二次运行（续接）开始了：p2 和子代理的 a2
        reply(t0 + 3600, "p2", sid, OPUS, &[]),
    ];
    fsx::write(&path, jl(&rows));
    let sub = fx.proj.join("s9/subagents");
    mkdirs(&sub);
    fsx::write(sub.join("agent-a.jsonl"), jl(&[reply(t0 + 30, "a1", sid, OPUS, &[]), reply(t0 + 3700, "a2", sid, OPUS, &[])]));
    fx.scan();
    let counted = |n: i64| [6000 * n, n, 1000 * n, 100 * n, 0, 0, 0];
    assert_eq!(
        fx.total(Some(&claude(U1))),
        plus(counted(4), [1400 * 4 + 100 * 20, 0, 1400, 100, 0, 0, 0]),
        "第一次运行算进来的是 p1、a1（输入 2000、输出 200）：补 1400 个输入、100 个输出"
    );
    let row = &fx.j["ss"]["claude:s9"];
    assert_eq!(row["p"][OPUS], list![12000, 2000, 200, 0, 0, 0, 0], "第二次运行的 p2、a2 先放着");
    assert_eq!(row["n"].f64(), (t0 + 3600) as f64, "第二次运行的第一条回复：不早于它的子代理回复是这一次的");
    fsx::write(sub.join("agent-b.jsonl"), jl(&[reply(t0 + 40, "a3", sid, OPUS, &[])]));
    fx.scan();
    assert_eq!(
        fx.total(Some(&claude(U1))),
        plus(counted(5), [400 * 4, 0, 400, 0, 0, 0, 0]),
        "后来才读到的 a3 算进第一次运行：补的少了（退回去的不会小于 0）"
    );
    append(&path, &jl(&[cost_state(sid, Some(t0 - 5), &[(OPUS, [5500, 500, 0, 0, 0, 0])])]));
    fx.scan();
    assert_eq!(fx.total(Some(&claude(U1))), plus(counted(5), [500 * 4, 0, 500, 0, 0, 0, 0]));
    // 一共少算的 500 个输入按 3400 : 2100 分（309、191），各在那次运行最后一条回复的小时
    let h = &fx.j["h"][claude(U1).as_str()];
    assert_eq!(h[t0.to_string().as_str()], list![18000 + 309 * 4, 3, 3000 + 309, 300, 0, 0, 0]);
    assert_eq!(h[(t0 + 3600).to_string().as_str()], list![12000 + 191 * 4, 2, 2000 + 191, 200, 0, 0, 0]);
    assert!(!fx.j["ss"]["claude:s9"].obj().contains_key("p"));
}

/// 不补的会话（合计里带着别的会话的用量、不知道以前算了多少）：从别的会话分出来的（derived-from）、合计开始得比会话记录早的、
/// 没写合计从什么时候算起的、要补的比算进来的还多的、拷来的会话记录、读到不算了的老回复的新会话。续接到第三方 API 账号下的照样补：
/// 缺口按两次运行合计增加了多少分给两边（以前的 cca 不补、补过的退回去）
fn cost_state_skips(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let (t0, a, b) = (fx.t0, "alice(alice@example.com)", "bob(bob@example.com)");
    fx.two_accounts(a, b, true);
    let proj = fx.proj.clone();
    let five =
        |sid: &str, p: &str| -> Vec<Value> { (0..5).map(|i| reply(t0 + i * 60, &format!("{p}{i}"), sid, OPUS, &[])).collect() };
    let small = |sid: &str, start: Option<i64>| cost_state(sid, start, &[(OPUS, [5500, 500, 0, 0, 0, 0])]);
    let session = |sid: &str, head: Vec<Value>, body: Vec<Value>, tail: Value| {
        let rows: Vec<Value> = head.into_iter().chain([owner(U1, sid)]).chain(body).chain([tail]).collect();
        fsx::write(proj.join(format!("{sid}.jsonl")), jl(&rows));
    };
    session("sess-fork", vec![derived("sess-fork", "sess-base", "fork")], five("sess-fork", "f"), small("sess-fork", Some(t0 - 5)));
    session("sess-early", vec![], five("sess-early", "e"), small("sess-early", Some(t0 - 86400)));
    session("sess-nostart", vec![], five("sess-nostart", "n"), small("sess-nostart", None));
    let big = cost_state("sess-big0", Some(t0 - 5), &[(OPUS, [9000, 900, 0, 0, 0, 0])]);
    session("sess-big0", vec![], vec![reply(t0, "b0", "sess-big0", OPUS, &[])], big);
    session("sess-api1", vec![], five("sess-api1", "k"), small("sess-api1", Some(t0 - 5)));
    fx.scan();
    let counted = |n: i64| [6000 * n, n, 1000 * n, 100 * n, 0, 0, 0];
    assert_eq!(fx.total(Some(&claude(U1))), plus(counted(21), [2000, 0, 500, 0, 0, 0, 0]), "只补了 sess-api1 的");
    // sess-api1 续接到第三方 API 账号下：那以后的回复算 kimi 的（claude:api.<账号目录名>）
    let kimi = format!("claude:api.{}", ident("kimi1"));
    fx.marks(&fx.dev().cca.join("accounts").join(ident("kimi1")), &[("sess-api1", t0 + 3000)]);
    let api =
        [reply(t0 + 3600, "k5", "sess-api1", OPUS, &[]), cost_state("sess-api1", Some(t0 - 5), &[(OPUS, [9500, 900, 0, 0, 0, 0])])];
    append(&proj.join("sess-api1.jsonl"), &jl(&api));
    // 拷来的会话记录（e0 是 sess-early 里算过的）、读到 35 天以前的回复（不算了）的新会话：不知道以前算了多少
    let copy = [reply(t0, "e0", "sess-copy", OPUS, &[])].into_iter().chain(five("sess-copy", "c")).collect();
    session("sess-copy", vec![], copy, cost_state("sess-copy", Some(t0 - 5), &[(OPUS, [6500, 600, 0, 0, 0, 0])]));
    let long_ago = (now_secs() - (40 * 86400) as f64).floor() as i64;
    let old = [reply(long_ago, "o0", "sess-old0", OPUS, &[])].into_iter().chain(five("sess-old0", "q")).collect();
    session("sess-old0", vec![], old, cost_state("sess-old0", Some(long_ago - 5), &[(OPUS, [6500, 600, 0, 0, 0, 0])]));
    fx.scan();
    // sess-api1 的缺口：输入 9500 − 6000 = 3500，按两次运行合计增加的 5500 : 4000 分（2026、1474），输出 900 − 600 = 300
    // 按 500 : 400 分（166、134），各记在那一次的最后一条回复的小时、那时是谁的名下；别的会话都不补
    assert_eq!(
        fx.total(Some(&claude(U1))),
        plus(counted(31), [2026 * 4 + 166 * 20, 0, 2026, 166, 0, 0, 0]),
        "U1：会话记录里的 31 条，和 sess-api1 第一次运行的那一份"
    );
    assert_eq!(
        fx.total(Some(&kimi)),
        plus(counted(1), [1474 * 4 + 134 * 20, 0, 1474, 134, 0, 0, 0]),
        "kimi：k5 和第二次运行的那一份"
    );
    assert_eq!(fx.total(None), [0; 7]);
    let why: Vec<(&str, Value)> = ["sess-fork", "sess-early", "sess-nostart", "sess-big0", "sess-api1", "sess-copy", "sess-old0"]
        .into_iter()
        .map(|s| (s, fx.j["ss"][format!("claude:{s}").as_str()].get("f").cloned().unwrap_or(Value::Null)))
        .collect();
    let want: Vec<(&str, Value)> = [
        ("sess-fork", "fork"),
        ("sess-early", "unanchored"),
        ("sess-nostart", "unanchored"),
        ("sess-big0", ""),
        ("sess-api1", ""),
        ("sess-copy", "copied"),
        ("sess-old0", "partial"),
    ]
    .into_iter()
    .map(|(s, f)| (s, if f.is_empty() { Value::Null } else { Value::from(f) }))
    .collect();
    assert_eq!(why, want, "不补的原因（要补的比算进来的还多的不记，每一遍都看）");
    let mut filled: Vec<&str> = fx.j["ss"]["claude:sess-api1"]["g"].obj().values().flat_map(|by_who| by_who.obj().keys()).collect();
    filled.sort_unstable();
    let mut want = vec![claude(U1), kimi.clone()];
    want.sort_unstable();
    assert_eq!(filled, want, "账本里两边各一份");
}

/// 只在 iterations 里写了用量的回复（实测有的回复顶层的输入、输出、缓存读都是 0，只有缓存写）：照 iterations 加起来的算；
/// 顶层有数的照顶层
fn iterations_usage(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    write(fx.dev().cca.join("accounts.json"), &obj! { "bob(bob@example.com)" => "US-A" }, None); // 有官方账号才统计
    let it = obj! {
        "input_tokens" => 1000, "output_tokens" => 100, "cache_read_input_tokens" => 2000, "cache_creation_input_tokens" => 500,
        "cache_creation" => obj! { "ephemeral_5m_input_tokens" => 0, "ephemeral_1h_input_tokens" => 500 },
    };
    let mut only = reply(t0, "i1", "s10", OPUS, &[]);
    let usage = obj! {
        "input_tokens" => 0, "output_tokens" => 0, "cache_read_input_tokens" => 0, "cache_creation_input_tokens" => 500,
        "cache_creation" => obj! { "ephemeral_5m_input_tokens" => 0, "ephemeral_1h_input_tokens" => 500 },
        "iterations" => list![it.clone()],
    };
    obj_at(&mut only, &["message"]).insert("usage", usage);
    let mut top = reply(t0 + 60, "i2", "s10", OPUS, &[]);
    obj_at(&mut top, &["message", "usage"]).insert("iterations", list![it]);
    fsx::write(fx.proj.join("s10.jsonl"), jl(&[owner(U1, "s10"), only, top]));
    fx.scan();
    // i1：1000 × 4 + 100 × 20 + 2000 × 0.2 + 500 × 8（1 小时的缓存写）= 10400；i2 照顶层：6000
    assert_eq!(fx.total(Some(&claude(U1))), [16400, 2, 2000, 200, 2000, 500, 0]);
}

/// 合计前面那条回复的时间不像样（时钟错了：1970 年）：那条回复不算，这个合计也不认（不然补的记在「第 0 小时」，scan.json 下一遍
/// 核对不过、每次都从头重算）；下一个合计照常补，那条回复的用量也在里面
fn cost_state_bad_time(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    write(fx.dev().cca.join("accounts.json"), &obj! { "bob(bob@example.com)" => "US-A" }, None); // 有官方账号才统计
    let sid = "sess-time";
    let path = fx.proj.join(format!("{sid}.jsonl"));
    let mut rows = vec![owner(U1, sid)];
    rows.extend((0..5).map(|i| reply(t0 + i * 60, &format!("t{i}"), sid, OPUS, &[])));
    rows.push(reply(5, "t-bad", sid, OPUS, &[]));
    rows.push(cost_state(sid, Some(t0 - 5), &[(OPUS, [6500, 600, 0, 0, 0, 0])]));
    fsx::write(&path, jl(&rows));
    fx.scan();
    assert_eq!(fx.total(Some(&claude(U1))), [30000, 5, 5000, 500, 0, 0, 0], "时间不像样的回复不算，合计也不认");
    assert_eq!(fx.scan().records, 0, "scan.json 照常读得进来（不是从头重算）");
    let more = [reply(t0 + 600, "t5", sid, OPUS, &[]), cost_state(sid, Some(t0 - 5), &[(OPUS, [7000, 700, 0, 0, 0, 0])])];
    append(&path, &jl(&more));
    fx.scan();
    // 算进来 6 条（输入 6000、输出 600），合计 7 条的：补 1000 个输入、100 个输出
    assert_eq!(fx.total(Some(&claude(U1))), plus([36000, 6, 6000, 600, 0, 0, 0], [6000, 0, 1000, 100, 0, 0, 0]));
}

/// 从头重算（换了 COST_BUILD）、要留着以前的小时数据时：开始得比现在还在的最早的会话记录早的会话不补了（它的子代理的记录可能
/// 已经被 Claude Code 删掉了：算进来的少了它们、合计里却有，补的会和留着的以前的小时重复），别的照常补；主会话记录没了的会话，
/// 账本那一行去掉、补了的留着
fn cost_state_rebuild(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    let cca = fx.dev().cca.clone();
    write(cca.join("accounts.json"), &obj! { "bob(bob@example.com)" => "US-A" }, None); // 有官方账号才统计

    // 会话 A：第一次运行在 t0（主会话、子代理各一条），第二次在 t0+2h；会话 B 在 t0+3h
    let (a, b) = ("sess-old-a", "sess-new-b");
    let (pa, pb) = (fx.proj.join(format!("{a}.jsonl")), fx.proj.join(format!("{b}.jsonl")));
    let sub = fx.proj.join(a).join("subagents");
    mkdirs(&sub);
    let sa = sub.join("agent-a.jsonl");
    fsx::write(&sa, jl(&[reply(t0 + 60, "a-s0", a, OPUS, &[])]));
    let rows_a = [
        owner(U1, a),
        reply(t0, "a0", a, OPUS, &[]),
        cost_state(a, Some(t0 - 5), &[(OPUS, [2500, 200, 0, 0, 0, 0])]),
        reply(t0 + 7200, "a1", a, OPUS, &[]),
        cost_state(a, Some(t0 - 5), &[(OPUS, [3800, 300, 0, 0, 0, 0])]),
    ];
    fsx::write(&pa, jl(&rows_a));
    let rows_b = [
        owner(U1, b),
        reply(t0 + 10800, "b0", b, OPUS, &[]),
        reply(t0 + 10860, "b1", b, OPUS, &[]),
        cost_state(b, Some(t0 + 10795), &[(OPUS, [2400, 200, 0, 0, 0, 0])]),
    ];
    fsx::write(&pb, jl(&rows_b));
    fx.scan();
    let who = claude(U1);
    let hours = |j: &Value| -> Vec<Value> {
        [0, 7200, 10800].iter().map(|d| j["h"][who.as_str()][(t0 + d).to_string().as_str()].clone()).collect()
    };
    // A 少算 800 个输入：按两次运行合计增加的 2500 : 1300 分（526、274）；B 少算 400 个
    let b_hour = list![12000 + 400 * 4, 2, 2400, 200, 0, 0, 0];
    let a_first = list![12000 + 526 * 4, 2, 2526, 200, 0, 0, 0];
    assert_eq!(hours(&fx.j), [a_first.clone(), list![6000 + 274 * 4, 1, 1274, 100, 0, 0, 0], b_hour.clone()]);
    // Claude Code 删掉了 A 的子代理的记录（修改时间早）；还在的会话记录的修改时间都是 t0+1h
    unlink(&sa);
    for p in [&pa, &pb] {
        utime(p, t0 + 3600, true);
    }
    let scan = cca.join("cost/scan.json");
    let mut j = fsx::read_json(&scan);
    put(&mut j, "build", "old");
    fsx::write(&scan, dumps(&j));
    fx.scan();
    assert_eq!(
        hours(&fx.j),
        [a_first, list![6000, 1, 1000, 100, 0, 0, 0], b_hour.clone()],
        "t0 的那个小时照以前的（删掉了的子代理那条在里面）；A 不补了（不然那条又补一遍，记在第二次运行），B 照常"
    );
    assert_eq!(fx.j["ss"][format!("claude:{a}").as_str()]["f"], Value::from("partial"));
    assert!(!fx.j["ss"][format!("claude:{b}").as_str()].obj().contains_key("f"));
    // B 的主会话记录没了：账本那一行去掉，补了的留着
    unlink(&pb);
    fx.scan();
    assert!(!fx.j["ss"].obj().contains_key(&format!("claude:{b}")));
    assert_eq!(hours(&fx.j)[2], b_hour);
}

/// zstd 的一帧（RFC 8878），内容放在不压缩的块里（Raw_Block，一块最多 128 KB）：现造 .jsonl.zst 用，不靠 zstd 命令。真压缩过的块
/// （Huffman、FSE）解得对不对在辅助程序的单元测试里（拿 zstd 命令压的对照：cli/src/cmd/cost.rs 的 unzst_reads_what_zstd_wrote）
fn zst(text: &str) -> Vec<u8> {
    let data = text.as_bytes();
    assert!(!data.is_empty());
    // 魔数；帧头：内容的长度占 8 个字节、只有一段（不另写窗口）、不带校验和
    let mut out = vec![0x28, 0xB5, 0x2F, 0xFD, 0xE0];
    out.extend_from_slice(&(data.len() as u64).to_le_bytes());
    let blocks: Vec<&[u8]> = data.chunks(128 * 1024).collect();
    for (i, block) in blocks.iter().enumerate() {
        // 块头（3 个字节）：是不是最后一块、Raw_Block（0）、长度
        let head = u32::from(i + 1 == blocks.len()) | (block.len() as u32) << 3;
        out.extend_from_slice(&head.to_le_bytes()[..3]);
        out.extend_from_slice(block);
    }
    out
}

/// Codex 压缩过的会话记录（.jsonl.zst：Codex 把 7 天没动过的压成这样、删掉原来的）：第一次全读时照读；.jsonl 压成 .jsonl.zst
/// 以后不重复计、压之前没读到的补上；没变的不再解；坏的不出错、不再重读；不是第一次全读时修改时间早于 35 天的不解
fn codex_compressed(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    write(fx.dev().cca.join("accounts.json"), &obj! { "bob(bob@example.com)" => "US-A" }, None); // 有官方账号才统计

    // 一个会话的前 n 次请求（从 at 起每分钟一次，每次 100 个输入 token）
    let rollout = |fx: &Scan, id: &str, at: i64, n: i64| -> String {
        let used = |k: i64| {
            obj! { "input_tokens" => k, "cached_input_tokens" => 0, "output_tokens" => 0, "reasoning_output_tokens" => 0, "total_tokens" => k }
        };
        let mut rows =
            vec![fx.codex(at, "session_meta", obj! { "id" => id, "creator_user_id" => U3, "model_provider" => "openai" })];
        rows.extend((0..n).map(|i| fx.tokens(at + 60 * i, &used(100 * (i + 1)), &used(100))));
        jl(&rows)
    };
    let (z, y) = (rollout(&fx, "th-z", t0, 4), rollout(&fx, "th-y", t0 + 3600, 3));
    fsx::write(fx.rollouts.join("rollout-z.jsonl.zst"), zst(&z));
    fsx::write(fx.rollouts.join("rollout-y.jsonl"), &y);
    let s = fx.scan();
    assert_eq!(
        (s.files, s.records, s.bytes),
        (2, 7, (z.len() + y.len()) as i64),
        "第一次全读：压缩过的照读（读了多少按解开以后的算）"
    );
    assert_eq!(fx.total(Some(&codex(U3)))[1], 7);
    let s = fx.scan();
    assert_eq!((s.records, s.bytes), (0, 0), "没变的不再解");
    // Codex 把 rollout-y.jsonl 压了（压之前又有两次请求，还没读到）：两份都在的时候、删掉 .jsonl 以后都不重复计
    fsx::write(fx.rollouts.join("rollout-y.jsonl.zst"), zst(&rollout(&fx, "th-y", t0 + 3600, 5)));
    assert_eq!(fx.scan().records, 2, "压之前没读到的两次补上，读过的去重");
    unlink(&fx.rollouts.join("rollout-y.jsonl"));
    assert_eq!(fx.scan().records, 0);
    assert_eq!(fx.total(Some(&codex(U3)))[1], 9);
    // 坏的：不出错，记成读完了（文件再变了才重读）
    fsx::write(fx.rollouts.join("rollout-bad.jsonl.zst"), "not zstd at all");
    assert_eq!(fx.scan().records, 0);
    let bad = iter_of(&fx.j["files"]).into_iter().find(|p| p.str().ends_with("rollout-bad.jsonl.zst")).expect("记着坏的那一份");
    assert_eq!(fx.j["files"][bad.str()]["off"].i64(), 15);
    // 不是第一次全读时，修改时间早于 35 天的不解（里面的回复都不比修改时间晚，都不算）
    let old = fx.rollouts.join("rollout-old.jsonl.zst");
    fsx::write(&old, zst(&rollout(&fx, "th-old", t0 + 7200, 2)));
    utime(&old, now_secs() as i64 - 40 * 86400, true);
    let s = fx.scan();
    assert_eq!((s.records, s.bytes), (0, 0));
    assert_eq!(fx.total(Some(&codex(U3)))[1], 9);
}

/// 统计一次：读会话记录、认出各个身份是谁（cca 的账号目录、~/.claude.json、~/.codex/auth.json）、发布 local.json
fn run_and_publish(t: &mut Ctx) {
    let fx = Scan::new(t);
    let (home, cca) = (fx.dev().home.clone(), fx.dev().cca.clone());
    let local_json = cca.join("cost/local.json");
    let scan_json = cca.join("cost/scan.json");
    let local = || fsx::read_json(&local_json);
    fx.write_all();
    let alice = obj! { "oauthAccount" => obj! { "accountUuid" => U1, "emailAddress" => "Alice@Example.com" } };
    fsx::write(home.join(".claude.json"), dumps(&alice));
    let table = obj! { "bob(bob@example.com)" => "US-A", "kimi" => obj! { "base_url" => "https://api.example.com" } };
    fsx::write(cca.join("accounts.json"), dumps(&table));
    let cd = fx.dev().cdir("bob(bob@example.com)");
    mkdirs(&cd);
    let bob = obj! { "oauthAccount" => obj! { "accountUuid" => U2, "emailAddress" => "bob@example.com" } };
    fsx::write(cd.join(".claude.json"), dumps(&bob));
    let auth = obj! { "chatgpt_user_id" => U3, "chatgpt_plan_type" => "pro" };
    let claims =
        crypto::b64url_nopad(dumps(&obj! { "email" => "carol@example.com", "https://api.openai.com/auth" => auth }).as_bytes());
    fsx::write(home.join(".codex/auth.json"), dumps(&obj! { "tokens" => obj! { "id_token" => format!("e30.{claims}.sig") } }));
    let (scan, sync) = fx.run_cost();
    assert_eq!(list![&scan["state"], &scan["first"], &scan["records"], &sync["state"]], list!["ready", true, 9, "skipped"]);
    let l = local();
    assert_eq!(
        l["who"],
        obj! { claude(U1) => "alice@example.com", claude(U2) => "bob@example.com", codex(U3) => "carol@example.com" }
    );
    let mut ids = keys(&l["acc"]);
    ids.sort_unstable();
    assert_eq!(ids, [claude(U1), claude(U2), codex(U3)]);
    assert_eq!(l["um"], obj! { claude(U1) => list!["claude-unknown-1"] });
    assert_eq!(col_sum(&l["orphan"], 1), 1);
    assert_eq!(
        keys(&l["managed"]),
        ["claude:bob@example.com"],
        "记下 cca 管过的账号：账号表里的官方账号（第三方 API 的 kimi、不经 cca 登录的 alice、carol 不算）"
    );
    let managed = l["managed"].clone();
    let bob = content(&l, "claude", "bob@example.com").0;
    let mut hours: Vec<i64> = bob.obj().iter().filter(|(_, r)| r[1].i64() > 0).map(|(k, _)| k.parse().unwrap()).collect();
    hours.sort_unstable();
    let used = obj! { "claude:bob@example.com" => list![hours[0], hours[hours.len() - 1]] };
    assert_eq!(l["used"], used, "cca 管过的账号各从哪个小时用到哪个小时（Claude 墓碑的「用了多久」）");
    for name in ["local.json", "scan.json"] {
        assert_eq!(mode(&cca.join("cost").join(name)), 0o600, "{name}");
    }
    assert!(!cca.join("cost/worker.json").exists(), "跑完删掉 worker.json");
    // 这个账号在这台设备上的（辅助程序里取它的 cost_content：cli/src/cmd/cost.rs 的单元测试 content_like_python_test）
    let (h, um) = content(&l, "claude", "alice@example.com");
    assert_eq!((col_sum(&h, 0), um), (12000, vec!["claude-unknown-1".to_string()]));
    assert_eq!(content(&l, "codex", "alice@example.com"), (obj! {}, vec![]), "工具分开");
    let before = mtime_ns(&local_json);
    std::thread::sleep(Duration::from_millis(10)); // 隔一会儿：重写了的话修改时间看得出来
    let (scan, _) = fx.run_cost();
    assert_eq!(list![&scan["first"], &scan["records"]], list![false, 0]);
    assert_eq!(mtime_ns(&local_json), before, "内容没变不重写（App 看它变了才重读）");
    fsx::write(home.join(".claude.json"), "{}");
    fx.run_cost();
    assert_eq!(local()["who"].get(&claude(U1)), Some(&Value::from("alice@example.com")), "退出登录了：以前记下的身份照样认得");
    let mut j = fsx::read_json(&scan_json);
    put(&mut j, "build", "old");
    fsx::write(&scan_json, dumps(&j));
    assert_eq!(fx.run_cost().0["records"], Value::from(9), "价格表、规则变了：从头重算");
    let l = local();
    assert_eq!(
        l["who"].get(&claude(U1)),
        Some(&Value::from("alice@example.com")),
        "从头重算：退出登录了的 alice 照样认得（以前记下的留着）"
    );
    assert_eq!(l["managed"], managed, "从头重算：记下的 cca 管过的账号照样留着");
    assert_eq!(col_sum(&content(&l, "claude", "alice@example.com").0, 0), 12000);
    unlink(&scan_json);
    assert_eq!(fx.run_cost().0["records"], Value::from(9), "scan.json 没了（restore 的备份不带它）：从头重算");
    assert_eq!(local()["who"].get(&claude(U1)), Some(&Value::from("alice@example.com")), "身份照 local.json 里记下的");
    assert_eq!(local()["managed"], managed, "cca 管过的账号也照 local.json 里记下的");
    assert_eq!(local()["used"], used, "用了多久也是");
    // 删掉 bob、换成 dave（cca rm 连账号目录一起删了）：记下的 bob 留着（以前的用量靠它认出是 cca 管过的），dave 记上
    fsx::write(cca.join("accounts.json"), dumps(&obj! { "dave(dave@example.com)" => "US-B" }));
    fx.run_cost();
    let m = local()["managed"].clone();
    assert_eq!(keys(&m), ["claude:bob@example.com", "claude:dave@example.com"]);
    assert_eq!(m["claude:bob@example.com"], managed["claude:bob@example.com"], "记下的时间不变");
    assert_eq!(local()["used"], used, "删掉的 bob 用了多久还说得出，没用过的 dave 不写");
    unlink(&cca.join("config.json"));
    let said = fx.dev().sync_said(&[], 1); // cca restore 刚删掉 ~/.cca：不写回来（写文件的地方出错，没统计成）
    assert!(said.contains("统计折合金额没成"), "{said}");
    assert!(said.contains(&cca.join("config.json").display().to_string()), "{said}");
    assert!(!cca.join("config.json").exists());
}

/// 从头重算（价格表、规则变了）：早于现在还在的最早的会话记录（修改时间）的小时，会话记录可能删掉了一部分（Claude Code
/// 默认删掉 30 天以前的），以前算过的沿用以前的；以后的照会话记录重算。scan.json 没了（restore）就用 local.json 里的
fn rebuild_keeps_history(t: &mut Ctx) {
    let fx = Scan::new(t);
    let (home, cca) = (fx.dev().home.clone(), fx.dev().cca.clone());
    write(cca.join("accounts.json"), &obj! { "alice@example.com" => "US-A" }, None); // 有官方账号才统计
    fx.write_all();
    let alice = obj! { "oauthAccount" => obj! { "accountUuid" => U1, "emailAddress" => "alice@example.com" } };
    fsx::write(home.join(".claude.json"), dumps(&alice));
    fx.run_cost();
    let lo = fx.t0 - 86400; // 会话记录的修改时间都改成 t0 的前一天：从这时起会话记录是全的
    for p in rglob_jsonl(&home) {
        utime(&p, lo, true);
    }
    let scan = cca.join("cost/scan.json");
    let mut j = fsx::read_json(&scan);
    let who = claude(U1);
    let who = who.as_str();
    let (gone, late, real) = ((lo - 10 * 86400).to_string(), (fx.t0 + 5 * 3600).to_string(), fx.t0.to_string());
    let want = j["h"][who][real.as_str()].clone();
    let a = obj_at(&mut j, &["h", who]);
    a.insert(&gone, list![5000000, 1, 10, 1, 0, 0, 0]); // 早于它：那个会话记录删掉了，重算算不出来
    a.insert(&late, list![7000000, 1, 10, 1, 0, 0, 0]); // 晚于它、会话记录里没有：以前算错了（规则改了）
    a.insert(&real, list![99, 1, 0, 0, 0, 0, 0]); // 晚于它：照会话记录重算
    obj_at(&mut j, &["orphan"]).insert(&gone, list![1000, 1, 0, 0, 0, 0, 0]);
    obj_at(&mut j, &["managed"]).insert("claude:gone@example.com", 1000); // 早就删掉了的账号
    put(&mut j, "build", "old");
    fsx::write(&scan, dumps(&j));
    assert_eq!(fx.run_cost().0["records"], Value::from(9));
    let j = fsx::read_json(&scan);
    assert!(!j.obj().contains_key("old"), "挑完就不留了");
    let kept = list![5000000, 1, 10, 1, 0, 0, 0];
    assert_eq!(j["h"][who].get(&gone), Some(&kept), "会话记录可能删掉了的小时：沿用以前算好的");
    assert!(!j["h"][who].obj().contains_key(&late), "会话记录是全的小时：照重算的");
    assert_eq!(j["h"][who][real.as_str()], want);
    assert_eq!(j["orphan"].get(&gone), Some(&list![1000, 1, 0, 0, 0, 0, 0]), "认不出是谁的同样");
    let gone_mark = Some(Value::from(1000));
    assert_eq!(j["managed"].get("claude:gone@example.com").cloned(), gone_mark, "记下的 cca 管过的账号也留着");
    let local = fsx::read_json(cca.join("cost/local.json"));
    assert_eq!(local["acc"][who].get(&gone), Some(&kept));
    assert_eq!(local["managed"].get("claude:gone@example.com").cloned(), gone_mark);
    unlink(&scan); // restore 的备份不带 scan.json：从 local.json 里取
    fx.run_cost();
    assert_eq!(fsx::read_json(&scan)["h"][who].get(&gone), Some(&kept), "从 local.json 里取");
    assert_eq!(fsx::read_json(&scan)["managed"].get("claude:gone@example.com").cloned(), gone_mark, "cca 管过的账号也是");
    let mut j = fsx::read_json(&scan);
    put(&mut j, "build", "old");
    // 上一次重算没算完
    let unfinished = list![8000000, 2, 0, 0, 0, 0, 0];
    put(&mut j, "old", obj! { "h" => obj! { who => obj! { &gone => &unfinished } }, "orphan" => obj! {} });
    fsx::write(&scan, dumps(&j));
    fx.run_cost();
    assert_eq!(
        fsx::read_json(&scan)["h"][who].get(&gone),
        Some(&unfinished),
        "上一次重算没算完又要从头来：用那一次留着的（重算到一半的不算以前的）"
    );
    for p in rglob_jsonl(&home) {
        unlink(&p);
    }
    let mut j = fsx::read_json(&scan);
    put(&mut j, "build", "old");
    fsx::write(&scan, dumps(&j));
    fx.run_cost();
    assert_eq!(fsx::read_json(&scan)["h"][who].get(&real), Some(&want), "会话记录一个都没了：以前算的全留着");
}

/// 会话开始（cca 启动 Claude Code 时经 --settings 带的 hook）：会话 id 记进这个账号目录的 sessions.jsonl（600，追加）
fn session_start(t: &mut Ctx) {
    let fx = Scan::new(t);
    let adir = adir_of(fx.dev(), "bob(bob@example.com)");
    mkdirs(&adir);
    let name = adir.file_name().expect("账号目录的名字").to_str().expect("UTF-8").to_string();
    let log = adir.join("sessions.jsonl");
    let sid = "aaaa1111-2222-4333-8444-555566667777";
    let ev = |sid: &str, source: &str| {
        dumps(&obj! {
            "session_id" => sid, "transcript_path" => "/w/x.jsonl", "cwd" => "/w", "hook_event_name" => "SessionStart",
            "source" => source,
        })
    };
    let rows_of = |log: &Path| -> Vec<Value> { splitlines(&fsx::read_text(log)).into_iter().map(loads).collect() };
    let t0 = now_secs();
    fx.hook(&name, &ev(sid, "startup"));
    fx.hook(&name, &ev(sid, "resume"));
    let rows = rows_of(&log);
    let got: Vec<(&str, &str)> = rows.iter().map(|r| (r["sid"].str(), r["source"].str())).collect();
    assert_eq!(got, [(sid, "startup"), (sid, "resume")]);
    for r in &rows {
        let at = r["at"].f64();
        let mut fields = keys(r);
        fields.sort_unstable();
        assert!(t0 - 1.0 <= at && at <= now_secs() + 1.0 && fields == ["at", "sid", "source"], "{r}");
    }
    assert_eq!(mode(&log), 0o600);
    let before = fsx::read(&log);
    let up = format!("../{name}");
    let bad: [(&str, String); 9] = [
        (&name, "not json".to_string()),
        (&name, dumps(&obj! { "source" => "startup" })),
        (&name, ev("short", "startup")),
        (&name, ev("../../etc/passwd-0000", "startup")),
        (&name, dumps(&list![1])),
        (&up, ev(sid, "startup")),
        ("Bob", ev(sid, "startup")),
        ("nobody-000000", ev(sid, "startup")),
        ("", ev(sid, "startup")),
    ];
    for (name, data) in &bad {
        fx.hook(name, data);
    }
    assert_eq!(fsx::read(&log), before, "不是会话的、账号目录不对的、不存在的：不记");
    assert!(!fx.dev().cca.join("accounts/nobody-000000").exists(), "不建账号目录");
    let b36 = "b".repeat(36);
    let line = jl(&[obj! { "sid" => &b36, "at" => 1.5, "source" => "startup" }]);
    fsx::write(&log, line.repeat(1100 * 1024 / line.len())); // 超过 1 MB：先只留最后 512 KB（从整行开始），再接上
    fx.hook(&name, &ev(sid, "clear"));
    let text = fsx::read_text(&log);
    let rows = splitlines(&text);
    assert!(fsx::read(&log).len() <= 512 * 1024 + 200);
    let (last, kept) = rows.split_last().expect("一行都没有");
    let sids: Vec<Value> = kept.iter().map(|x| loads(x)["sid"].clone()).collect();
    assert_eq!(sids, vec![Value::from(&b36); rows.len() - 1], "留下的都是整行");
    let last = loads(last);
    assert_eq!((last["sid"].str(), last["source"].str()), (sid, "clear"));
}

/// 没有 session-owner 的回复（Claude Code 2.1.316 及以前）：按会话开始的记录认是哪个账号的。续接到别的账号下的以后算那个
/// 账号的；有 session-owner 的照它；第三方 API 账号下开始的算它的（claude:api.<账号目录名>）；还是认不出的记下为什么（诊断，不记条数）
fn marks(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let (t0, a, b) = (fx.t0, "alice(alice@example.com)", "bob(bob@example.com)");
    fx.two_accounts(a, b, true);
    let old = [("version", "2.1.300"), ("entrypoint", "cli")];
    let new = [("version", "2.1.330"), ("entrypoint", "cli")];
    let (adir_a, adir_b) = (adir_of(fx.dev(), a), adir_of(fx.dev(), b));
    fx.marks(&adir_a, &[("sess-aaa0", t0 - 60)]);
    fx.marks(&adir_b, &[("sess-own0", t0 - 60), ("sess-aaa0", t0 + 3000)]); // sess-aaa0 在 t0+3000 续接到 bob 下
    fx.marks(&fx.dev().cca.join("accounts").join(ident("kimi1")), &[("sess-api0", t0 - 60)]);
    append(&adir_a.join("sessions.jsonl"), "{\"broken\n[1]\n{\"sid\": \"x\", \"at\": 1}\n"); // 坏的行跳过
    let proj = fx.proj.clone();
    fsx::write(
        proj.join("sess-aaa0.jsonl"),
        jl(&[reply(t0, "a1", "sess-aaa0", OPUS, &old), reply(t0 + 3600, "a2", "sess-aaa0", OPUS, &old)]),
    );
    let sub = proj.join("sess-aaa0/subagents");
    mkdirs(&sub);
    fsx::write(sub.join("agent-1.jsonl"), jl(&[reply(t0 + 600, "a3", "sess-aaa0", OPUS, &[])]));
    fsx::write(proj.join("sess-own0.jsonl"), jl(&[owner(U1, "sess-own0"), reply(t0, "o1", "sess-own0", OPUS, &new)]));
    fsx::write(proj.join("sess-api0.jsonl"), jl(&[reply(t0, "k1", "sess-api0", "kimi-k2", &old)]));
    let app = [("version", "2.1.331"), ("entrypoint", "claude-desktop")];
    fsx::write(proj.join("sess-app0.jsonl"), jl(&[reply(t0 + 60, "p1", "sess-app0", OPUS, &app)]));
    let old316 = [("version", "2.1.316"), ("entrypoint", "cli")];
    fsx::write(proj.join("sess-old0.jsonl"), jl(&[reply(t0 + 120, "q1", "sess-old0", OPUS, &old316)]));
    fsx::write(proj.join("sess-new0.jsonl"), jl(&[reply(t0 + 180, "n1", "sess-new0", OPUS, &new)]));
    let s = fx.scan();
    let one = [6000, 1, 1000, 100, 0, 0, 0];
    let three = one.map(|x| x * 3);
    assert_eq!(
        fx.total(Some(&claude(U1))),
        three,
        "alice：sess-aaa0 续接以前的 a1、子代理的 a3（按会话认），有 session-owner 的 o1"
    );
    assert_eq!(fx.total(Some(&claude(U2))), one, "bob：sess-aaa0 续接到 bob 下以后的 a2");
    assert_eq!(fx.total(None), three, "认不出的：桌面 App 的、旧版和新版里没有记录的");
    assert_eq!(s.records, 8);
    let kimi = format!("claude:api.{}", ident("kimi1"));
    assert_eq!(
        fx.total(Some(&kimi)),
        [0, 1, 1000, 100, 0, 0, 1],
        "第三方 API 账号下开始的 k1 算 kimi 的（kimi-k2 没有公开价格：只计请求数和 token）"
    );
    assert_eq!(iter_of(&fx.j["um"][kimi.as_str()]), [Value::from("kimi-k2")]);
    assert!(fx.j["who"].get(&kimi).is_none(), "身份里写着是哪个账号，不记邮箱");
    let d = &fx.j["diag"];
    let mut rest = d.obj().clone();
    rest.remove("cc");
    assert_eq!(
        Value::Obj(rest),
        obj! {
            "claude_app" => list![t0 + 60, "2.1.331"], "old_claude_code" => list![t0 + 120, "2.1.316"],
            "unknown" => list![t0 + 180, "2.1.330"],
        }
    );
    assert_eq!(d["cc"], list![t0 + 3600, "2.1.300"], "命令行最近用的 Claude Code 版本（桌面 App 的不算）");
    let local = fx.dev().cost("local.json");
    let why = list![
        obj! { "code" => "claude_app", "last_epoch" => t0 + 60, "claude_code" => "2.1.331" },
        obj! { "code" => "old_claude_code", "last_epoch" => t0 + 120, "claude_code" => "2.1.316" },
        obj! { "code" => "unknown", "last_epoch" => t0 + 180, "claude_code" => "2.1.330" },
    ];
    assert_eq!(local["diag"], obj! { "claude_code" => "2.1.300", "why" => why }, "只有原因和最近一次，不记条数");
    append(&proj.join("sess-old0.jsonl"), &jl(&[reply(t0 + 7200, "q2", "sess-old0", OPUS, &old316)]));
    fx.marks(&adir_b, &[("sess-new0", t0 + 3600)]);
    append(&proj.join("sess-new0.jsonl"), &jl(&[reply(t0 + 3700, "n2", "sess-new0", OPUS, &new)]));
    assert_eq!(fx.scan().records, 2);
    assert_eq!(fx.total(Some(&claude(U2)))[1], 2, "后来才有记录的会话：以后的回复认得出（以前算过的不改）");
    assert_eq!(fx.j["diag"]["old_claude_code"], list![t0 + 7200, "2.1.316"]);
    assert_eq!(fx.j["diag"]["unknown"], list![t0 + 180, "2.1.330"]);
    let mut j = fx.dev().cost("scan.json");
    put(&mut j, "diag", obj! { "cc" => "x" });
    fsx::write(fx.dev().cca.join("cost/scan.json"), dumps(&j));
    assert_eq!(fx.scan().records, 0, "诊断不对：不要它，不为它从头重算");
    assert!(!fx.j.obj().contains_key("diag"));
}

/// 换了账号续接（Claude Code 2.1.330 实测）：会话里照旧写原来那个账号的 session-owner。cca 记的续接比它起作用的时候新：从续接起
/// 按 cca 记的认（子代理的也是）；以后 session-owner 真换了（比记录新）照它；又续接到第三方 API 账号下以后的算它的
fn resume_other_account(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let (t0, a, b) = (fx.t0, "alice(alice@example.com)", "bob(bob@example.com)");
    fx.two_accounts(a, b, true);
    let sid = "sess-res0";
    let r = |ts: i64, mid: &str| reply(ts, mid, sid, OPUS, &[("version", "2.1.330"), ("entrypoint", "cli")]);
    fx.marks(&adir_of(fx.dev(), a), &[(sid, t0 - 30)]);
    fx.marks(&adir_of(fx.dev(), b), &[(sid, t0 + 3000)]); // t0+3000 在 bob 下续接
    let own = |u: &str| owner(u, sid);
    let session = fx.proj.join(format!("{sid}.jsonl"));
    let rows = [own(U1), r(t0, "r1"), own(U1), r(t0 + 600, "r2"), own(U1), r(t0 + 3600, "r3"), own(U1), r(t0 + 4000, "r4")];
    fsx::write(&session, jl(&rows));
    let sub = fx.proj.join(sid).join("subagents");
    mkdirs(&sub);
    fsx::write(sub.join("agent-1.jsonl"), jl(&[r(t0 + 300, "s1"), r(t0 + 3700, "s2")]));
    assert_eq!(fx.scan().records, 6);
    let one = [6000, 1, 1000, 100, 0, 0, 0];
    let three = one.map(|x| x * 3);
    assert_eq!(
        (fx.total(Some(&claude(U1))), fx.total(Some(&claude(U2)))),
        (three.to_vec(), three.to_vec()),
        "alice：续接以前的 r1、r2 和子代理的 s1；bob：续接以后的 r3、r4（session-owner 还写着 alice）和子代理的 s2"
    );
    fx.marks(&fx.dev().cca.join("accounts").join(ident("kimi1")), &[(sid, t0 + 6000)]); // t0+6000 又在第三方 API 账号下续接
    append(&session, &jl(&[own(U5), r(t0 + 5000, "r5"), own(U5), r(t0 + 6100, "r6")]));
    assert_eq!(fx.scan().records, 2);
    let kimi = format!("claude:api.{}", ident("kimi1"));
    assert_eq!(fx.total(Some(&kimi)), one, "第三方 API 账号下续接以后的 r6 算 kimi 的（比 session-owner 换的时候新）");
    assert_eq!(fx.total(Some(&claude(U5))), one, "session-owner 换了（比 bob 的记录新）：r5 照它");
    assert_eq!(fx.total(Some(&claude(U2))), three);
}

/// 命令行跨官方账号续接（`cca-core claude-resume`）：
/// 1) 同官方账号与第三方 API 账号原样透传参数；
/// 2) 跨官方账号（bob 续接 alice 的会话）自动派生脱敏新会话 `<new_sid>.jsonl`（剥离 `session-owner`/`requestId`/`usage`/`cost-state`），
///    原 `<alice_sid>.jsonl` 保持不变，两侧回复与 `cost-state` 缺口补偿各自精确计入对应账号且零重复计算。
fn cross_account_sanitized_resume_fork(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let (t0, a, b) = (fx.t0, "alice(alice@example.com)", "bob(bob@example.com)");
    fx.two_accounts(a, b, true);
    let shared_projects = fx.dev().home.join(".claude/projects");
    for key in [a, b] {
        std::os::unix::fs::symlink(&shared_projects, fx.dev().cdir(key).join("projects")).unwrap();
    }

    let alice_sid = "7e48c8fb-84ff-4650-9c93-d0b9401e7f19";
    let user_row = obj! {
        "type" => "user", "timestamp" => iso(t0 - 5), "sessionId" => alice_sid,
        "message" => obj! { "role" => "user", "content" => "hello from alice" },
    };
    let rows = [
        owner(U1, alice_sid),
        user_row,
        reply(t0, "r1", alice_sid, OPUS, &[("version", "2.1.340"), ("entrypoint", "cli")]),
        reply(t0 + 60, "r2", alice_sid, OPUS, &[("version", "2.1.340"), ("entrypoint", "cli")]),
        cost_state(alice_sid, Some(t0 - 10), &[(OPUS, [3500, 300, 0, 0, 0, 0])]),
    ];
    fsx::write(fx.proj.join(format!("{alice_sid}.jsonl")), jl(&rows));
    let sub = fx.proj.join(alice_sid).join("subagents");
    mkdirs(&sub);
    fsx::write(sub.join("agent-1.jsonl"), jl(&[reply(t0 + 30, "s1", alice_sid, OPUS, &[])]));

    // 同官方账号与第三方 API 账号：不派生副本
    let same_r = ran(fx.dev().helper(&["claude-resume", a, "--", "-r", alice_sid], &[]).timeout(Duration::from_secs(15)));
    assert_eq!(same_r.code, 0, "{same_r:?}");
    assert!(same_r.out.contains(alice_sid) && same_r.out.contains("RESUME_NOTE=''"), "{}", same_r.out);

    let api_r = ran(fx.dev().helper(&["claude-resume", "kimi", "--", "-r", alice_sid], &[]).timeout(Duration::from_secs(15)));
    assert_eq!(api_r.code, 0, "{api_r:?}");
    assert!(api_r.out.contains(alice_sid) && api_r.out.contains("RESUME_NOTE=''"), "{}", api_r.out);

    // 跨官方账号（bob）：派生全新会话并改写为 `--resume <new_sid>`
    let cross_r = ran(fx.dev().helper(&["claude-resume", b, "--", "-r", alice_sid], &[]).timeout(Duration::from_secs(15)));
    assert_eq!(cross_r.code, 0, "{cross_r:?}");
    assert!(cross_r.out.contains("--resume") && !cross_r.out.contains("RESUME_NOTE=''"), "{}", cross_r.out);
    let arr_line = cross_r.out.lines().find(|l| l.starts_with("USER_ARGS=")).unwrap();
    let new_sid = arr_line
        .trim_start_matches("USER_ARGS=(")
        .trim_end_matches(')')
        .split_whitespace()
        .nth(1)
        .unwrap()
        .trim_matches('\'')
        .to_string();
    assert_ne!(new_sid, alice_sid);

    // bob 在新会话上继续一轮并退出写下 bob 自己的 cost-state（含 500 input tokens 缺口）
    append(
        &fx.proj.join(format!("{new_sid}.jsonl")),
        &jl(&[
            owner(U2, &new_sid),
            reply(t0 + 1800, "b1", &new_sid, OPUS, &[("version", "2.1.340"), ("entrypoint", "cli")]),
            cost_state(&new_sid, Some(t0 + 1795), &[(OPUS, [1500, 100, 0, 0, 0, 0])]),
        ]),
    );

    // 扫描统计：alice 只有原本 3 条回复（r1/r2/s1）+ 500 输入缺口；bob 只有新回复 b1 + 500 输入缺口，零重复计算
    assert_eq!(fx.scan().records, 4);
    assert_eq!(fx.total(Some(&claude(U1))), [20000, 3, 3500, 300, 0, 0, 0]);
    assert_eq!(fx.total(Some(&claude(U2))), [8000, 1, 1500, 100, 0, 0, 0]);
}

/// _gui state 的 tools[].accounts 里这个工具的这个账号
fn state_account<'a>(state: &'a Value, tool: &str, key: &str) -> &'a Value {
    let found = state["tools"]
        .list()
        .iter()
        .filter(|t| t["id"] == Value::from(tool))
        .flat_map(|t| t["accounts"].list())
        .find(|a| a["key"] == Value::from(key));
    found.unwrap_or_else(|| panic!("gui-state 里没有 {tool} 的 {key}"))
}

/// 第三方 API 账号的用量也算（以前不算）：Claude Code 的会话按 cca 记的会话开始认，记在 claude:api.<账号目录名> 名下。_gui state 里
/// 它 can.cost、有 cost（不在 Team 里：只有这台设备的；经第一个 Team 同步的见 tests/presence.rs 的 cost_sync_api），合计算上它；
/// 会话用量里写它是哪个账号、没有邮箱；删掉以后是「不在列表里的账号」的一个（没有邮箱，只算在个数里），合计照旧算上
fn api_accounts(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    let (a, b) = ("alice(alice@example.com)", "bob(bob@example.com)");
    fx.two_accounts(a, b, true);
    let cli = [("version", "2.1.330"), ("entrypoint", "cli")];
    fx.marks(&fx.dev().cca.join("accounts").join(ident("kimi1")), &[("sess-kimi", t0 - 60)]);
    let k = [reply(t0, "k1", "sess-kimi", OPUS, &cli), reply(t0 + 60, "k2", "sess-kimi", OPUS, &cli)];
    fsx::write(fx.proj.join("sess-kimi.jsonl"), jl(&k));
    fsx::write(fx.proj.join("sess-alice.jsonl"), jl(&[owner(U1, "sess-alice"), reply(t0, "a1", "sess-alice", OPUS, &cli)]));
    fx.scan();
    let kimi = format!("claude:api.{}", ident("kimi1"));
    assert_eq!(fx.total(Some(&kimi)), [12000, 2, 2000, 200, 0, 0, 0]);
    let local = fx.dev().cost("local.json");
    assert!(local["acc"].get(&kimi).is_some() && local["who"].get(&kimi).is_none(), "local.json：有它的小时数据，不记邮箱");
    let state = || -> Value {
        let r = fx.dev().run(&["gui-state"], &[("CCA_RO", "1"), ("CCA_COST", "off")]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        loads(&r.out)
    };
    let s = state();
    let api = state_account(&s, "claude", "kimi");
    assert_eq!(list![&api["kind"], &api["can"]["cost"], &api["cost"]["summary"]["requests"]], list!["api", true, 2]);
    assert_eq!(api["cost"]["summary"]["weeks_usd"], Value::from(0.012));
    let devices: Vec<&Value> = api["cost"]["devices"].list().iter().map(|d| &d["me"]).collect();
    assert_eq!(devices, [&Value::from(true)], "只有这台设备的");
    let sync = &api["cost"]["sync"]["state"];
    assert!(*sync == Value::from("local_only") || *sync == Value::from("off"), "不在 Team 里，不经服务器同步：{sync:?}");
    assert_eq!(s["cost_total"]["by_tool"]["claude"]["weeks_usd"], Value::from(0.018), "合计算上它（alice 的 0.006）");
    let row =
        s["cost_sessions"].list().iter().find(|r| r["id"] == Value::from("sess-kimi")).expect("会话用量里有 sess-kimi").clone();
    assert_eq!(cols(&row["accounts"], &["account", "email", "requests"]), list![list!["kimi", Value::Null, 2]]);
    // 删掉 kimi：这台设备上它的用量成了「不在列表里的账号」的一个，合计照旧
    write(fx.dev().cca.join("accounts.json"), &obj! { a => "US-A", b => "US-B" }, None);
    let s = state();
    assert_eq!(cols(&s["cost_total"]["removed"], &["tool", "emails", "accounts"]), list![list!["claude", list![], 1]]);
    assert_eq!(s["cost_total"]["removed"][0]["cost"]["summary"]["weeks_usd"], Value::from(0.012));
    assert_eq!(s["cost_total"]["by_tool"]["claude"]["weeks_usd"], Value::from(0.018));
}

/// Codex 的第三方 API 账号（会话记录里只写着接口名 cca，几个账号都是它）：照 cca 记的认（notify 的 --mark：账号目录的 sessions.jsonl
/// 里 {"sid": 对话, "at": 这次运行开始的时候, "source": "codex"}）——这个对话（子代理的照所在的主对话）在请求以前最后一次是在哪个账号下
/// 运行的。还没记下的、6 小时以内的先不算，下次接着读；更早的：只有一个 Codex 第三方 API 账号时算它的，不然认不出。
/// remote-hook --codex --mark 记下（登记对得上才记，同一次运行的同一个对话只记一次，折合金额关着不记）
fn codex_api_marks(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    let now = now_secs() as i64;
    let entry = |id: &str| obj! { "id" => id, "base_url" => format!("https://{id}.example.com/v1"), "model" => "gpt-6-astra", "node" => "" };
    write(fx.dev().cca.join("accounts.json"), &obj! { "bob(bob@example.com)" => "US-A" }, None);
    write(fx.dev().cca.join("codex.json"), &obj! { "gw1" => entry("gw1"), "gw2" => entry("gw2") }, None);
    let accounts = fx.dev().cca.join("codex/accounts");
    let dir = |id: &str| accounts.join(ident(id));
    let who = |id: &str| format!("codex:api.{}", ident(id));
    let usage = obj! {
        "input_tokens" => 1000, "cached_input_tokens" => 0, "output_tokens" => 100, "reasoning_output_tokens" => 0, "total_tokens" => 1100,
    };
    let rollouts = fx.rollouts.clone();
    let rollout = |name: &str, meta: Value, ts: i64| {
        let line = |ts: i64, kind: &str, payload: Value| obj! { "timestamp" => iso(ts), "type" => kind, "payload" => payload };
        let info = obj! { "total_token_usage" => &usage, "last_token_usage" => &usage };
        let rows = [
            line(ts, "session_meta", meta),
            line(ts, "turn_context", obj! { "model" => "gpt-6-astra" }),
            line(ts + 5, "event_msg", obj! { "type" => "token_count", "info" => info, "rate_limits" => obj! {} }),
        ];
        fsx::write(rollouts.join(format!("rollout-{name}.jsonl")), jl(&rows));
    };
    let cca = |id: &str| obj! { "id" => id, "model_provider" => "cca" };
    fx.marks(&dir("gw1"), &[("thread-c1", t0 - 60)]);
    rollout("c1", cca("thread-c1"), t0);
    rollout("c2", obj! { "id" => "thread-c2", "session_id" => "thread-c1", "model_provider" => "cca" }, t0 + 60); // thread-c1 的子代理
    rollout("c3", cca("thread-c3"), t0 + 120); // 没记下，两个账号：认不出
    rollout("c4", cca("thread-c4"), now - 600); // 没记下，还不到 6 小时：先不算
    let s = fx.scan();
    assert_eq!(fx.total(Some(&who("gw1")))[1..3], [2, 1000 * 2], "gw1：thread-c1 和它的子代理 thread-c2");
    assert_eq!(fx.total(None)[1], 1, "thread-c3 认不出");
    assert_eq!(s.records, 3, "thread-c4 先不算");
    assert!(fx.j["h"].get(&who("gw2")).is_none());
    fx.marks(&dir("gw2"), &[("thread-c4", now - 900)]);
    assert_eq!(fx.scan().records, 1, "记下了：接着读");
    assert_eq!(fx.total(Some(&who("gw2")))[1], 1, "thread-c4 是 gw2 的");
    // 只剩一个 Codex 第三方 API 账号：没记下的老请求算它的
    write(fx.dev().cca.join("codex.json"), &obj! { "gw1" => entry("gw1") }, None);
    rollout("c5", cca("thread-c5"), t0 + 180);
    assert_eq!(fx.scan().records, 1);
    assert_eq!(fx.total(Some(&who("gw1")))[1], 3, "thread-c5 算 gw1 的");
    let r = fx.dev().run(&["gui-state"], &[("CCA_RO", "1"), ("CCA_COST", "off")]);
    let state = loads(&r.out);
    let gw1 = state_account(&state, "codex", "gw1");
    assert_eq!(list![&gw1["can"]["cost"], &gw1["cost"]["summary"]["requests"]], list![true, 3]);

    // notify 的 --mark：这次运行登记着（cli-<进程号>.json）才记，记的是运行开始的时候
    fx.dev().fake("osascript", "exit 0"); // 一轮做完了的通知：不弹真的
    let (pid, since) = (4242, now - 300);
    let reg = obj! { "v" => 1, "tool" => "codex", "id" => ident("gw1"), "pid" => pid, "started" => 1, "since" => since };
    write(dir("gw1").join(format!("cli-{pid}.json")), &reg, None);
    let note =
        |thread: &str| format!(r#"{{"type": "agent-turn-complete", "thread-id": "{thread}", "turn-id": "u-1", "cwd": "/x"}}"#);
    let hook = |id: &str, pid: i64, thread: &str| {
        let r = fx.dev().run(&["remote-hook", "--codex", "--mark", id, &pid.to_string(), &note(thread)], &[]);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", r.out);
    };
    let marks = || -> Vec<Value> {
        let text = fsx::read_text(dir("gw1").join("sessions.jsonl"));
        text.lines().map(loads).filter(|m| m["source"] == Value::from("codex")).collect()
    };
    hook(&ident("gw1"), pid, "thread-c9");
    hook(&ident("gw1"), pid, "thread-c9");
    hook(&ident("gw1"), pid + 1, "thread-c8"); // 没登记的运行
    hook(&ident("gw1"), pid, "../x"); // 对话编号不像样
    assert_eq!(marks(), [obj! { "sid" => "thread-c9", "at" => since, "source" => "codex" }], "同一次运行的同一个对话只记一次");
    write(fx.dev().cca.join("config.json"), &obj! { "cost" => false }, None);
    hook(&ident("gw1"), pid, "thread-c7");
    assert_eq!(marks().len(), 1, "折合金额关着：不记");
}

/// Claude App 里的 Code 会话（不写 session-owner）：开着 cca cost hook 时按记下的 App 登录的账号认，不是这台设备账号表里的
/// 官方账号的照旧认不出。cca _session-start --desktop 只在 App 的会话里、带着账号、开着折合金额时记
fn desktop_marks(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let (t0, a, b) = (fx.t0, "alice(alice@example.com)", "bob(bob@example.com)");
    fx.two_accounts(a, b, false);
    let log = fx.dev().cca.join("cost/desktop-sessions.jsonl");
    let ev = dumps(&obj! {
        "session_id" => "sess-app3", "transcript_path" => "/w/x.jsonl", "hook_event_name" => "SessionStart", "source" => "startup",
    });
    let app = [("CLAUDE_CODE_ENTRYPOINT", "claude-desktop"), ("CLAUDE_CODE_ACCOUNT_UUID", U1)];
    let not_app: [&[(&str, &str)]; 4] = [
        &[],
        &[("CLAUDE_CODE_ENTRYPOINT", "cli"), ("CLAUDE_CODE_ACCOUNT_UUID", U1)],
        &[("CLAUDE_CODE_ENTRYPOINT", "claude-desktop"), ("CLAUDE_CODE_ACCOUNT_UUID", "bad uuid!")],
        &[("CLAUDE_CODE_ENTRYPOINT", "claude-desktop")],
    ];
    for env in not_app {
        fx.desktop_hook(&ev, env);
    }
    fx.desktop_hook("not json", &app);
    assert!(!log.exists(), "不是 App 里的会话、没有账号、账号的样子不对、不是会话：不记");
    let before = now_secs();
    fx.desktop_hook(&ev, &app);
    let rows: Vec<Value> = splitlines(&fsx::read_text(&log)).into_iter().map(loads).collect();
    let rest: Vec<Value> = rows
        .iter()
        .map(|x| {
            let mut x = x.obj().clone();
            x.remove("at");
            Value::Obj(x)
        })
        .collect();
    assert_eq!(rest, [obj! { "sid" => "sess-app3", "source" => "startup", "uuid" => U1 }]);
    let at = rows[0]["at"].f64();
    assert!(before - 1.0 <= at && at <= now_secs() + 1.0);
    assert_eq!(mode(&log), 0o600);
    fx.desktop(&[("sess-app1", t0 - 30, U2), ("sess-app2", t0 - 30, U5)]);
    let app_reply = [("version", "2.1.330"), ("entrypoint", "claude-desktop")];
    fsx::write(fx.proj.join("sess-app1.jsonl"), jl(&[reply(t0, "p1", "sess-app1", OPUS, &app_reply)]));
    fsx::write(fx.proj.join("sess-app2.jsonl"), jl(&[reply(t0, "p2", "sess-app2", OPUS, &app_reply)]));
    fx.scan();
    let one = [6000, 1, 1000, 100, 0, 0, 0];
    assert_eq!(
        (fx.total(Some(&claude(U2))), fx.total(None)),
        (one.to_vec(), one.to_vec()),
        "bob 登录的 App 里的 p1 算 bob 的；登录的不是账号表里的账号的 p2 照旧认不出"
    );
    assert!(!fx.j["h"].obj().contains_key(&claude(U5)));
    assert_eq!(keys(&fx.j["diag"]), ["claude_app"], "认不出的 p2 照旧记下原因");
    fsx::write(fx.dev().cca.join("config.json"), "{\"cost\": false}");
    fx.desktop_hook(&ev, &app);
    assert_eq!(splitlines(&fsx::read_text(&log)).len(), 3, "关了折合金额：不记");
}

/// 每个 Claude 账号触发 SafeGuard 的次数（docs/dev/risk.md「SafeGuard」）：主会话、子代理、第三方 API 账号的都数，分叉出来的那一份不重复数，对话里
/// 说到的不算，认不出是谁的单独算。_gui state 里的次数、建议停到什么时候；状态栏不等下一轮统计；命令行的表。会话记录删掉了、从头重算、
/// 恢复了备份，数过的都还在
fn safeguard_counts(t: &mut Ctx) {
    let fx = Scan::new_in(t, &noon_tz());
    let (a, b) = ("alice(alice@example.com)", "bob(bob@example.com)");
    fx.two_accounts(a, b, true);
    let dev = fx.dev();
    dev.fake("cca", "exit 0\n"); // 后台起统计的那一下
    let me = dev.home.join("bin/cca").display().to_string();
    let now = now_secs() as i64;
    let ago = |secs: i64| (now - secs) * 1000;
    let file = |name: &str, rows: &[Vec<Value>]| fsx::write(fx.proj.join(name), jl(&rows.concat()));
    // 接着往下走了：正常的一条回复
    let after = |sid: &str, secs: i64| {
        let mut r = reply(now - secs, &format!("m-{sid}-{secs}"), sid, OPUS, &[]);
        obj_at(&mut r, &["message"]).insert("stop_reason", "end_turn");
        vec![r]
    };

    // alice：十分钟前一次（写了类别），四分钟前重试就过了的一次，同时它的子代理也被拦；四十天前还有一次
    let (hit, burst) = (ago(240), ago(240) + 300);
    let main = |sid: &str| [vec![owner(U1, sid)], refused(sid, ago(600), Some("cyber")), after(sid, 590), refused(sid, hit, None)];
    file("s-a.jsonl", &[&main("s-a")[..], &[after("s-a", 230)]].concat());
    mkdirs(&fx.proj.join("s-a/subagents"));
    file("s-a/subagents/agent-x.jsonl", &[refused("s-a", burst, Some("cyber")), after("s-a", 229)]);
    let old = now - 40 * 86400;
    file("s-old.jsonl", &[vec![owner(U1, "s-old")], refused("s-old", old * 1000, Some("bio")), after("s-old", 40 * 86400 - 9)]);
    utime(&fx.proj.join("s-old.jsonl"), old, true);
    // 从 s-a 分叉出来的：前面几行是抄来的
    file("s-fork.jsonl", &main("s-fork"));
    // kimi（第三方 API 账号）、认不出是谁的，各两小时前一次
    fx.marks(&dev.cca.join("accounts").join(ident("kimi1")), &[("sess-kimi", now - 7300)]);
    file("sess-kimi.jsonl", &[refused("sess-kimi", ago(7200), Some("general_harms")), after("sess-kimi", 7100)]);
    file("s-none.jsonl", &[refused("s-none", ago(7201), Some("new_kind")), after("s-none", 7100)]);
    // 对话里说到这几行的
    let quoted = jl(&refused("s-a", ago(100), Some("cyber")));
    file("s-talk.jsonl", &[vec![owner(U1, "s-talk"), asked("s-talk", ago(100), &quoted)], after("s-talk", 90)]);

    let state = || -> Value {
        let r = dev.run(&["gui-state"], &[("CCA_RO", "1"), ("CCA_COST", "off")]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        loads(&r.out)
    };
    let of = |s: &Value, key: &str| state_account(s, "claude", key)["safeguard"].clone();
    let kind = |code: &str, text: &str, count: i64| obj! { "code" => code, "text" => text, "count" => count };
    let none = obj! { "today" => 0, "week" => 0, "month" => 0, "total" => 0, "last_epoch" => Value::Null, "pause" => Value::Null };
    let s = state();
    assert_has(&of(&s, a), none.clone(), "还没统计过");
    assert!(s["safeguard"]["on"].bool() && s["safeguard"]["since_epoch"].is_null(), "{}", s["safeguard"]);

    fx.run_cost();
    let book = dev.cca.join("cost/safeguard.json");
    assert_eq!(mode(&book), 0o600);
    assert!(!fsx::read_text(&book).contains(U1), "按邮箱记，不写登录身份");
    let s = state();
    let sec = |ms: i64| ms as f64 / 1000.0;
    assert_has(
        &of(&s, a),
        obj! {
            "today" => 3, "week" => 3, "month" => 3, "total" => 4, "last_epoch" => sec(burst),
            "kinds" => list![kind("cyber", "网络安全", 2), kind("bio", "生物", 1), kind("", "没写类别", 1)], "level" => 2,
            "pause" => obj! { "minutes" => 30, "until_epoch" => sec(burst) + 1800.0 }, "next_minutes" => 60, "alert_epoch" => sec(hit),
        },
        "一起派出去的子代理前后脚被拦的只升一级",
    );
    assert_has(&of(&s, b), none, "bob 没触发过");
    let kimi =
        obj! { "today" => 1, "total" => 1, "kinds" => list![kind("general_harms", "其他有害内容", 1)], "pause" => Value::Null };
    assert_has(&of(&s, "kimi"), kimi, "第三方 API 账号也算；过了建议停的时候");
    let nobody = obj! { "today" => 1, "week" => 1, "month" => 1, "total" => 1 };
    let top = obj! { "on" => true, "warn" => true, "since_epoch" => old as f64, "unattributed" => nobody };
    assert_has(&s["safeguard"], top, "认不出是谁的；数的是从最早的那份会话记录起");
    let ends = ["day_ends_epoch", "week_ends_epoch", "month_ends_epoch"].map(|k| s["safeguard"][k].f64());
    assert!(ends[0] > now as f64 && ends[0] <= ends[1] && ends[0] <= ends[2], "{ends:?}");
    let before = mtime_ns(&book);
    fx.run_cost();
    assert_eq!(mtime_ns(&book), before, "没有新的不改写（App 看它变了才重读）");

    // 刚刚又被拦了一次：状态栏不等下一轮统计就说，在后台起一次统计；四十天前那个会话的记录删掉了、恢复了备份（不带 scan.json），数过的都在
    let tr = fx.proj.join("s-a.jsonl");
    append(&tr, &jl(&refused("s-a", ago(5), Some("cyber"))));
    let status = |env: &[(&str, &str)]| {
        let seen = obj! { "session_id" => "s-a", "transcript_path" => tr.display().to_string(), "cwd" => "/" };
        let env = [&[("CCA_SELF", me.as_str()), ("NO_COLOR", "1")][..], env].concat();
        let r = ran(dev.helper(&["claude-status", &ident("alice@example.com"), "99999"], &env).input(dumps(&seen)));
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        r.out.trim_end().to_string()
    };
    let until = |ms: i64, mins: i64| local_strftime(c"%H:%M", sec(ms) + (mins * 60) as f64);
    let last = dev.cca.join("cost/last"); // 在后台起统计以前记一下
    assert!(!last.exists());
    assert_eq!(status(&[]), format!("触发 SafeGuard，今天第 4 次，建议停到 {}", until(ago(5), 60)));
    assert!(last.exists(), "起了一次统计");
    assert_eq!(status(&[("CCA_RISK", "safeguard=0")]), "", "关着提醒的不说");
    unlink(&fx.proj.join("s-old.jsonl"));
    unlink(&dev.cca.join("cost/scan.json"));
    fx.run_cost();
    let s = state();
    let more = obj! { "today" => 4, "total" => 5, "level" => 3, "next_minutes" => 120, "alert_epoch" => sec(hit) };
    assert_has(&of(&s, a), more, "第三级不弹通知");
    assert_eq!(s["safeguard"]["since_epoch"].f64(), old as f64);
    assert_eq!(status(&[]), format!("触发 SafeGuard，今天第 4 次，建议停到 {}", until(ago(5), 60)), "数进去了：不重复算");

    // 命令行的表、--json；点了名的只看它
    let show = |argv: &[&str], tool: &str| dev.run(&[&["risk", "safeguard"], argv].concat(), &[("CCA_TOOL", tool)]);
    let r = show(&[], "claude");
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let cells = |name: &str| -> Vec<String> {
        let line = r.out.lines().find(|l| l.trim_start().starts_with(name)).unwrap_or_else(|| panic!("没有 {name}：{}", r.out));
        line.split_whitespace().map(str::to_string).collect()
    };
    assert_eq!(cells("alice")[1..5], ["4", "4", "4", "5"].map(String::from), "{}", r.out);
    assert_eq!(cells("bob"), ["bob", "0", "0", "0", "0", "—"]);
    assert_eq!(cells("kimi")[1..5], ["1", "1", "1", "1"].map(String::from));
    for part in [
        "网络安全 3、生物 1、没写类别 1",
        "另有 1 次认不出是哪个账号的",
        &format!("「alice」建议停到 {}（停 1 小时）；再触发一次建议停 2 小时", until(ago(5), 60)),
        "触发以后的提醒：开",
    ] {
        assert!(r.out.contains(part), "没有「{part}」：{}", r.out);
    }
    let r = show(&["bob"], "claude");
    assert!(r.code == 0 && !r.out.contains("alice") && !r.out.contains("建议停到") && !r.out.contains("认不出"), "{}", r.out);
    let doc = loads(&show(&["--json", "alice"], "claude").out);
    let [row] = doc["accounts"].list() else { panic!("只该有 alice：{doc}") };
    assert_eq!((doc["kind"].str(), row["key"].str(), row["name"].str(), row["total"].i64()), ("safeguard", a, "alice", 5));
    let r = show(&[], "codex");
    assert!(r.code == 1 && r.err.contains("SafeGuard 是 Claude 的"), "{r:?}");
    assert_eq!(show(&["--jsno"], "claude").code, 1);
}

fn sync_command(t: &mut Ctx) {
    let fx = Scan::new(t);
    let cca = fx.dev().cca.clone();
    let r = fx.dev().run(&["cost-sync", "--json"], &[]);
    assert_eq!(r.code, 2, "没有官方账号：用不了");
    fsx::write(cca.join("accounts.json"), dumps(&obj! { "bob(bob@example.com)" => "US-A" }));
    fsx::write(cca.join("config.json"), "{\"cost\": false}");
    let r = fx.dev().run(&["cost-sync", "--json"], &[]);
    assert_eq!(r.code, 2);
    assert!(r.out.contains("\"cost\": false"), "{}", r.out);
    fsx::write(cca.join("config.json"), "{}");
    fx.write_all();
    let doc = fx.dev().sync(&["--now"]);
    assert_eq!(
        list![&doc["version"], &doc["kind"], &doc["scan"]["state"], &doc["scan"]["records"], &doc["sync"]["state"]],
        list![1, "cost_sync", "ready", 9, "skipped"],
        "不在哪个 Team 里（bob 是这台设备自己的账号）：不同步"
    );
    // 另一个统计正在跑（拿着 cost.lock）：后台的那种（cost-worker）马上走，cca cost sync 等它跑完再统计。
    // 等满了还没结束是退出码 1（要等 4 分钟）：cli/src/cmd/cost.rs 的单元测试 lock_waits_then_gives_up、sync_failures_exit_1
    append(&fx.proj.join("s1.jsonl"), &jl(&[self::r(fx.t0 + 9600, "m7")]));
    let before = fsx::read(cca.join("cost/scan.json"));
    let lock = std::fs::OpenOptions::new().append(true).create(true).open(cca.join("cost/cost.lock")).unwrap();
    // SAFETY: flock 只是给这个打开着的文件上锁；文件关上（lock 离开作用域、下面的 drop）锁就放了
    assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) }, 0, "{}", std::io::Error::last_os_error());
    let started = Instant::now();
    let r = fx.dev().run(&["cost-worker"], &[]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    // 等的话要等到放锁（这里一直不放：cca cost sync 的那种等满 4 分钟）
    assert!(started.elapsed() < Duration::from_secs(30));
    assert_eq!(fsx::read(cca.join("cost/scan.json")), before, "没统计");
    // 它说的两路各收进一个文件（原来是管道：等它退出以后再读，一样）
    let (out, err) = (fx.b.root.join("waiting.out"), fx.b.root.join("waiting.err"));
    let mut cmd = fx.dev().helper(&["cost-sync", "--json"], &[]);
    cmd.stdout(Stdio::from(std::fs::File::create(&out).unwrap())).stderr(Stdio::from(std::fs::File::create(&err).unwrap()));
    // 不管下面等没等到都不留下它：waiting 离开作用域就停掉（只停这里起的这一个进程）
    let mut waiting = cmd.spawn().unwrap_or_else(|e| panic!("{e}"));
    let still = waiting.wait_timeout(Duration::from_millis(1200)).unwrap();
    drop(lock);
    assert_eq!(still, None, "还在等");
    let exit = waiting.wait_timeout(Duration::from_secs(60)).unwrap().expect("放了锁 60 秒还没统计完");
    let said = fsx::read_text(&out);
    assert_eq!(
        (exit.py(), fsx::read_text(&err).as_str(), &loads(&said)["scan"]["records"]),
        (0, "", &Value::from(1)),
        "放了锁以后照常统计"
    );
}

// ---------------------------------------------------------------- Hook

/// cca cost hook（py cost-hook status | on | off）：在共享的 ~/.claude/settings.json 里加上、去掉 Claude App 里的会话开始时回调
/// cca 的 SessionStart hook。别的设置原样；读不了、不是 JSON、样子不对的不改；关了折合金额时去掉
struct Hook {
    b: Base,
    /// ~/.claude/settings.json
    settings: PathBuf,
    /// CCA_SELF：hook 的命令里写的 cca（路径里有空格：命令里要加引号）
    cca_bin: PathBuf,
}

impl Hook {
    fn new(t: &mut Ctx) -> Hook {
        let mut b = Base::new(t, Base::TZ);
        let settings = b.dev.home.join(".claude/settings.json");
        let cca_bin = b.root.join("cca bin/cca");
        b.dev.set_env("CCA_SELF", &cca_bin.display().to_string());
        Hook { b, settings, cca_bin }
    }

    fn dev(&self) -> &Home {
        &self.b.dev
    }

    /// cca cost hook 的一条子命令：退出码要是 rc、stderr 是空的；给出它说的（去掉两头的空白）
    fn hook(&self, action: &str, rc: i32) -> String {
        let r = self.dev().run(&["cost-hook", action], &[]);
        assert_eq!((r.code, r.err.as_str()), (rc, ""), "{}", r.out);
        r.out.trim().to_string()
    }

    /// 设置里 cca 加的那几条 hook（命令里带着 _session-start --desktop 的）
    fn mine(doc: &Value) -> Vec<Value> {
        let groups = doc.get("hooks").and_then(|h| h.get("SessionStart")).map_or(&[][..], Value::list);
        groups
            .iter()
            .flat_map(|g| g.get("hooks").map_or(&[][..], Value::list))
            .filter(|h| h.get("command").map_or("", Value::str).contains("_session-start --desktop"))
            .cloned()
            .collect()
    }

    /// 现在这个 cca 加的 hook 的命令
    fn command(&self) -> String {
        let q = shlex_quote(&self.cca_bin.display().to_string());
        format!("[ \"$CLAUDE_CODE_ENTRYPOINT\" = claude-desktop ] && [ -x {q} ] && exec {q} _session-start --desktop >/dev/null 2>&1; exit 0")
    }

    /// 现在这个 cca 加的那一组（带时限）
    fn group(&self) -> Value {
        obj! { "hooks" => list![obj! { "type" => "command", "command" => self.command(), "timeout" => 10 }] }
    }
}

/// `shlex.quote`：只有字母、数字和 `_@%+=:,./-` 的原样，别的用单引号包起来（里面的单引号写成 `'"'"'`）
fn shlex_quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c)) {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

fn on_off(t: &mut Ctx) {
    let fx = Hook::new(t);
    let bob = "bob(bob@example.com)";
    write(fx.dev().cca.join("accounts.json"), &obj! { bob => "US-A" }, None);
    mkdirs(&fx.dev().cdir(bob));
    let (status, off) = (fx.hook("status", 0), fx.hook("off", 0));
    assert_eq!((status.as_str(), off.as_str()), ("off", "same"));
    assert!(!fx.settings.exists(), "没有设置文件：去掉时不建");
    assert_eq!(fx.hook("on", 0), "changed");
    assert_eq!(fsx::read_json(&fx.settings), obj! { "hooks" => obj! { "SessionStart" => list![fx.group()] } });
    assert_eq!(mode(&fx.settings), 0o600);
    let link = std::fs::read_link(fx.dev().cdir(bob).join("settings.json")).unwrap();
    assert_eq!(link, fx.settings, "新建的：账号目录里也链上");
    let (status, on) = (fx.hook("status", 0), fx.hook("on", 0));
    assert_eq!((status.as_str(), on.as_str()), ("on", "same"));
    assert_eq!(fx.hook("off", 0), "changed");
    let (doc, status) = (fsx::read_json(&fx.settings), fx.hook("status", 0));
    assert_eq!((doc, status.as_str()), (obj! {}, "off"));
}

fn keeps_the_rest(t: &mut Ctx) {
    let fx = Hook::new(t);
    let other = obj! { "type" => "command", "command" => "~/.claude/hooks/notify.sh" };
    let old =
        obj! { "type" => "command", "command" => "[ x ] && exec /old/place/cca _session-start --desktop; exit 0", "timeout" => 10 };
    let session_start = list![
        obj! { "matcher" => "startup", "hooks" => list![&other] },
        obj! { "hooks" => list![&old] },
        obj! { "hooks" => list![&other, &old] },
        obj! { "hooks" => list![] },
    ];
    let hooks = obj! { "Stop" => list![obj! { "hooks" => list![&other] }], "SessionStart" => session_start };
    let doc = obj! { "model" => "opus", "env" => obj! { "FOO" => "中文" }, "hooks" => hooks, "zeta" => 1.5 };
    write(&fx.settings, &json::dumps(&doc, &Style::default().indent(4)), Some(0o644));
    assert_eq!(fx.hook("status", 0), "on", "以前的 cca（在别的地方）加的也算");
    assert_eq!(fx.hook("on", 0), "changed", "换成现在这个 cca，只留一条");
    let text = fsx::read_text(&fx.settings);
    let new = loads(&text);
    assert_eq!(text, new.pretty() + "\n", "缩进两格（和 Claude Code 自己写的一样），中文原样");
    assert_eq!(keys(&new), ["model", "env", "hooks", "zeta"], "别的设置原样，先后不变");
    let rest =
        [obj! { "matcher" => "startup", "hooks" => list![&other] }, obj! { "hooks" => list![&other] }, obj! { "hooks" => list![] }];
    let mut want = rest.to_vec();
    want.push(fx.group());
    assert_eq!(new["hooks"]["SessionStart"], Value::List(want), "只有它的那一组去掉，和别的在一组的只去掉它；本来就空着的组不动");
    assert_eq!(mode(&fx.settings), 0o644, "权限照旧");
    assert_eq!(fx.hook("off", 0), "changed");
    let hooks = obj! { "Stop" => list![obj! { "hooks" => list![&other] }], "SessionStart" => rest.to_vec() };
    assert_eq!(fsx::read_json(&fx.settings), merged(&doc, &obj! { "hooks" => hooks }));
    assert_eq!(fx.hook("off", 0), "same");
}

fn refuses(t: &mut Ctx) {
    let fx = Hook::new(t);
    let (root, cca) = (fx.b.root.clone(), fx.dev().cca.clone());
    let texts: [&[u8]; 5] = [b"{\"hooks\": ", b"[1]", b"{\"hooks\": []}", b"{\"hooks\": {\"SessionStart\": {}}}", b"\xff"];
    for text in texts {
        fsx::write(&fx.settings, text);
        for action in ["on", "off"] {
            let said = fx.hook(action, 4);
            assert!(said.contains("cca 不改它"), "{said}");
        }
        assert_eq!(fx.hook("status", 0), "off");
        assert_eq!(fsx::read(&fx.settings), text, "原样没动");
    }
    unlink(&fx.settings);
    std::os::unix::fs::symlink(root.join("nowhere/settings.json"), &fx.settings).unwrap();
    let said = fx.hook("on", 4);
    assert!(said.contains("链接"), "{said}");
    assert!(!root.join("nowhere").exists());
    let real = write(root.join("dotfiles/claude-settings.json"), "{\"model\": \"opus\"}", None);
    unlink(&fx.settings);
    std::os::unix::fs::symlink(&real, &fx.settings).unwrap();
    assert_eq!(fx.hook("on", 0), "changed");
    assert!(fx.settings.is_symlink(), "是链接的：写到它指向的文件，链接还在");
    assert_eq!(Hook::mine(&fsx::read_json(&real)).len(), 1);
    fsx::write(cca.join("config.json"), "{\"cost\": false}");
    let said = fx.hook("on", 2);
    assert!(said.contains("\"cost\": false"), "{said}");
    assert_eq!(fx.dev().run(&["cost-sync", "--json"], &[]).code, 2);
    let (status, mine) = (fx.hook("status", 0), Hook::mine(&fsx::read_json(&real)));
    assert_eq!((status.as_str(), mine), ("off", vec![]), "关了折合金额：统计时去掉");
    // doc.setdefault('hooks', {}).setdefault('SessionStart', []).append(…)：没有时限的一条（手工加的样子）
    let mut doc = fsx::read_json(&real);
    let top = doc.as_obj_mut().expect("设置是对象");
    if !top.contains_key("hooks") {
        top.insert("hooks", obj! {});
    }
    let hooks = obj_at(&mut doc, &["hooks"]);
    if !hooks.contains_key("SessionStart") {
        hooks.insert("SessionStart", list![]);
    }
    match hooks.get_mut("SessionStart") {
        Some(Value::List(groups)) => {
            groups.push(obj! { "hooks" => list![obj! { "type" => "command", "command" => fx.command() }] })
        }
        other => panic!("SessionStart 不是数组：{other:?}"),
    }
    fsx::write(&real, dumps(&doc));
    assert_eq!(fx.hook("status", 0), "on");
    let r = fx.dev().run(&["cost-worker"], &[]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    let (status, mine) = (fx.hook("status", 0), Hook::mine(&fsx::read_json(&real)));
    assert_eq!(
        (status.as_str(), mine),
        ("off", vec![]),
        "后台的统计（cost_kick 在会话结束时起的）也去掉：关了以后 App 不再跑 cost sync"
    );
}

/// hook 的命令：只在 App 里的会话回调 cca（stdin 原样给它），不出声；命令行里的会话、cca 已经不在了都什么也不做
fn command(t: &mut Ctx) {
    let fx = Hook::new(t);
    fx.hook("on", 0);
    let cmd = Hook::mine(&fsx::read_json(&fx.settings))[0]["command"].str().to_string();
    let log = fx.b.root.join("called");
    let run = |entry: &str| {
        let mut sh = Cmd::new("/bin/sh");
        sh.args(["-c", cmd.as_str()]).env("PATH", "/usr/bin:/bin").env("CLAUDE_CODE_ENTRYPOINT", entry);
        ran(sh.input("{\"session_id\": \"x\"}").timeout(Duration::from_secs(30)))
    };
    let r = run("claude-desktop");
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""), "cca 不在了：什么也不做");
    let script = format!("#!/bin/sh\necho \"$@\" > \"{0}\"\ncat >> \"{0}\"\necho noise; echo noise >&2\n", log.display());
    write(&fx.cca_bin, &script, Some(0o755));
    let r = run("cli");
    assert_eq!((r.code, r.out.as_str(), r.err.as_str(), log.exists()), (0, "", "", false), "命令行里的会话：不回调");
    let r = run("claude-desktop");
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (0, "", ""),
        "cca 说什么都丢掉（SessionStart hook 的 stdout 会进 Claude 的上下文）"
    );
    assert_eq!(fsx::read_text(&log), "_session-start --desktop\n{\"session_id\": \"x\"}");
}

// ---------------------------------------------------------------- Periods

struct Periods {
    b: Base,
}

impl Periods {
    fn new(t: &mut Ctx) -> Periods {
        Periods { b: Base::new(t, "America/New_York") }
    }

    /// 按天、按周切出来的时段（辅助程序只给测试用的 _cost-periods）：{'days': [[开始, 结束, 日期]…], 'weeks': [[开始, 结束, 按什么切的]…]}
    fn periods(&self, now: f64, quota: Option<&Value>) -> Value {
        let (now, quota) = (json::float_repr(now), quota.map(dumps));
        let mut argv = vec!["_cost-periods", now.as_str()];
        argv.extend(quota.as_deref());
        let r = self.b.dev.run(&argv, &[]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        loads(&r.out)
    }
}

/// 一串时段：(开始, 结束, 日期或者按什么切的)
fn spans(rows: &Value) -> Vec<(f64, f64, String)> {
    rows.list().iter().map(|p| (p[0].f64(), p[1].f64(), p[2].str().to_string())).collect()
}

/// 首尾相接：`all(a[1] == b[0] for a, b in zip(rows, rows[1:]))`
fn joined(rows: &[(f64, f64, String)]) -> bool {
    rows.windows(2).all(|w| w[0].1 == w[1].0)
}

fn days_across_dst(t: &mut Ctx) {
    let fx = Periods::new(t);
    let now = mktime(2026, 11, 13, 12, 0, 0);
    let days = spans(&fx.periods(now, None)["days"]);
    assert_eq!(days.len(), 30);
    let last = days.last().expect("一天都没有");
    assert!(last.0 <= now && now < last.1, "最后一项是今天");
    assert!(joined(&days), "首尾相接");
    assert_eq!(days[0].2, "2026-10-15");
    let long = days.iter().filter(|(s, e, _)| e - s == (25 * 3600) as f64).count();
    assert_eq!(long, 1, "夏令时结束的那天（11 月 1 日）25 个小时");
    let odd: Vec<&str> = days.iter().filter(|(s, e, _)| e - s != 86400.0).map(|(_, _, d)| d.as_str()).collect();
    assert_eq!(odd, ["2026-11-01"]);
    assert!(days.iter().all(|(s, _, _)| local_hms(*s) == (0, 0, 0)), "本地时间零点");
}

fn calendar_weeks(t: &mut Ctx) {
    let fx = Periods::new(t);
    let now = mktime(2026, 11, 13, 12, 0, 0);
    let weeks = spans(&fx.periods(now, None)["weeks"]);
    assert_eq!(weeks.len(), 13, "最近 12 周和这一周");
    assert!(joined(&weeks));
    assert!(
        weeks.iter().all(|(s, _, b)| b == "calendar" && local_wday(*s) == 0 && local_hms(*s) == (0, 0, 0)),
        "周一零点（本地时间）开始"
    );
    let last = weeks.last().expect("一周都没有");
    assert!(last.0 <= now && now < last.1);
    assert_eq!(local_strftime(c"%Y-%m-%d", last.1), "2026-11-16", "这一周到下周一零点");
    let dst: Vec<f64> = weeks.iter().map(|(s, e, _)| e - s).filter(|d| *d != (7 * 86400) as f64).collect();
    assert_eq!(dst, [(7 * 86400 + 3600) as f64], "跨夏令时结束的那一周多一个小时");
}

/// 有额度窗口的地方用它，前后空着的按日历周补；不到一天的零头并进前一项
fn quota_weeks(t: &mut Ctx) {
    let fx = Periods::new(t);
    let day = 86400.0;
    let now = mktime(2026, 11, 13, 12, 0, 0);
    let r1 = mktime(2026, 10, 28, 10, 30, 0); // 周三 10:30 重置
    let quota = list![
        obj! { "start_epoch" => r1 - 7.0 * day, "end_epoch" => r1 },
        obj! { "start_epoch" => r1, "end_epoch" => r1 + 7.0 * day },
        obj! { "start_epoch" => r1 + 7.0 * day + 3.0 * day, "end_epoch" => r1 + 17.0 * day },
    ]; // 中间断了 3 天；最后一项包含 now
    let weeks = spans(&fx.periods(now, Some(&quota))["weeks"]);
    assert!(joined(&weeks), "{weeks:?}");
    let last = weeks.last().expect("一周都没有");
    assert!(last.0 <= now && now < last.1);
    let basis: Vec<&str> = weeks.iter().map(|(_, _, b)| b.as_str()).collect();
    assert_eq!(basis[basis.len() - 5..], ["calendar", "quota", "quota", "calendar", "quota"]);
    let gap = &weeks[weeks.len() - 2];
    assert_eq!((gap.0, gap.1), (r1 + 7.0 * day, r1 + 10.0 * day), "断开的 3 天：日历周补上（不到下个周一就截住）");
    assert_eq!(last.1, r1 + 17.0 * day, "这一周到额度窗口结束");
    let before = &weeks[weeks.len() - 5];
    assert_eq!(before.1, r1 - 7.0 * day);
    assert_eq!(local_strftime(c"%a %H:%M", before.0), "Mon 00:00", "额度窗口前面一周的零头（周一到周三 10:30）比一天长：单独一项");
    let s5 = mktime(2026, 10, 19, 5, 0, 0); // 周一 05:00 开始的额度窗口：前面只有 5 个小时
    let w2 = spans(&fx.periods(now, Some(&list![obj! { "start_epoch" => s5, "end_epoch" => s5 + 7.0 * day }]))["weeks"]);
    let idx = w2.iter().position(|p| p.2 == "quota").expect("没有按额度窗口切的");
    assert_eq!((w2[idx - 1].0, w2[idx - 1].1), (mktime(2026, 10, 12, 0, 0, 0), s5), "不到一天的零头并进前一项");
    let last2 = w2.last().expect("一周都没有");
    assert!(joined(&w2) && last2.0 <= now && now < last2.1);
    assert!(w2.len() <= 13 && weeks.len() <= 13);
}

// 小时数据按时段加起来（跨过边界的小时按中点算）：cli/src/cmd/cost.rs 的单元测试 bin_by_midpoint_like_python_test

// ---------------------------------------------------------------- View

/// 谁给的账号（`CostView.account` 的 given）
#[derive(Clone, Copy)]
enum Given<'a> {
    /// True：这一份的那个 Team
    Team,
    /// False：这台设备自己的
    Own,
    /// 直接写 Team 的编号
    Id(&'a str),
}

/// 显示宽度（中日韩的字、全角标点两格），照辅助程序的 uni::width 粗算：只用来查表格放不放得下
fn shown_width(s: &str) -> usize {
    let wide = |c: u32| {
        [
            (0x1100, 0x115f),
            (0x2e80, 0xa4cf),
            (0xac00, 0xd7a3),
            (0xf900, 0xfaff),
            (0xfe30, 0xfe4f),
            (0xff00, 0xff60),
            (0xffe0, 0xffe6),
        ]
        .iter()
        .any(|(lo, hi)| (*lo..=*hi).contains(&c))
    };
    s.chars().map(|c| if wide(c as u32) { 2 } else { 1 }).sum()
}

/// 金额的写法（辅助程序的 cost/fmt.rs 的 money，只到 $100：用例的金额都很小）
fn small_money(v: f64) -> String {
    assert!(v < 99.0, "{v}");
    match v {
        v if v <= 0.0 => "$0".to_string(),
        v if v < 0.01 => "<$0.01".to_string(),
        v => format!("${v:.2}"),
    }
}

/// cca [codex|agy] cost（辅助程序的 cost-show）：照 _gui state 的那一份画，--json 给的就是 _gui state 里这几个账号的 cost 和 cost_total。
/// 不带账号时各账号一行（金额、请求数、token、命中率）、合计、按模型的；带账号时各周（各天）一行、按模型的、从什么时候开始有记录；
/// 第三方 API 账号也列（只写别名，没有邮箱那一格）；窄终端里每行都放得下；Codex、Antigravity 一样；折合金额关掉了退出码是 2、
/// stdout 是原因（同 cost-sync）
fn terminal_view(t: &mut Ctx) {
    let fx = Scan::new(t);
    let (home, cca) = (fx.dev().home.clone(), fx.dev().cca.clone());
    fx.write_all();
    // 第三方 API 账号 kimi 下开始的会话（cca 记下的会话开始）
    fx.marks(&cca.join("accounts").join(ident("kimi1")), &[("sess-kimi", fx.t0 - 60)]);
    fsx::write(fx.proj.join("sess-kimi.jsonl"), jl(&[reply(fx.t0 + 300, "km1", "sess-kimi", OPUS, &[])]));
    let login = |dir: &Path, uuid: &str, email: &str| {
        mkdirs(dir);
        let who = obj! { "oauthAccount" => obj! { "accountUuid" => uuid, "emailAddress" => email } };
        fsx::write(dir.join(".claude.json"), dumps(&who));
    };
    let (alice, bob) = ("alice(alice@example.com)", "bob(bob@example.com)");
    login(&home, U1, "alice@example.com");
    login(&fx.dev().cdir(alice), U1, "alice@example.com");
    login(&fx.dev().cdir(bob), U2, "bob@example.com");
    let kimi = obj! { "id" => "kimi1", "base_url" => "https://api.example.com" };
    let table = obj! { alice => "US-A", bob => "US-A", "kimi" => &kimi };
    fsx::write(cca.join("accounts.json"), dumps(&table));
    let auth = obj! { "chatgpt_user_id" => U3, "chatgpt_plan_type" => "pro" };
    let claims =
        crypto::b64url_nopad(dumps(&obj! { "email" => "carol@example.com", "https://api.openai.com/auth" => auth }).as_bytes());
    fsx::write(home.join(".codex/auth.json"), dumps(&obj! { "tokens" => obj! { "id_token" => format!("e30.{claims}.sig") } }));
    fsx::write(cca.join("codex.json"), dumps(&obj! { "carol@example.com" => "US-A" }));
    fsx::write(cca.join("agy.json"), dumps(&obj! { "dave@example.com" => "US-A" }));
    fx.run_cost();
    // bash 带着 CCA_RO=1 调（同 _gui state）；CCA_COST=off：不在后台统计
    let ro = |tool: &'static str| [("CCA_RO", "1"), ("CCA_TOOL", tool), ("CCA_COST", "off")];
    let said = |tool: &'static str, args: &[&str]| -> String {
        let argv: Vec<&str> = ["cost-show"].iter().chain(args).copied().collect();
        let r = fx.dev().run(&argv, &ro(tool));
        assert_eq!((r.code, r.err.as_str()), (0, ""), "cost-show {args:?}：{}", r.out);
        r.out
    };
    let show = |tool: &'static str, args: &[&str]| -> Vec<String> { said(tool, args).lines().map(String::from).collect() };
    let state = {
        let r = fx.dev().run(&["gui-state"], &ro("claude"));
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        loads(&r.out)
    };
    let account = |key: &str| -> Value {
        let found = state["tools"]
            .list()
            .iter()
            .filter(|t| t["id"] == Value::from("claude"))
            .flat_map(|t| t["accounts"].list())
            .find(|a| a["key"] == Value::from(key));
        found.unwrap_or_else(|| panic!("gui-state 里没有 {key}")).clone()
    };

    // --json：就是 _gui state 里的那几份
    let doc = loads(&said("claude", &["json", "120", "week"]));
    assert_eq!(list![&doc["version"], &doc["kind"], &doc["tool"]], list![1, "cost", "claude"]);
    let listed = doc["accounts"].list();
    assert_eq!(listed.len(), 3, "第三方 API 账号也列：{listed:?}");
    for (got, key) in listed.iter().zip([alice, bob, "kimi"]) {
        let a = account(key);
        assert_eq!(list![&got["alias"], &got["email"], &got["cost"]], list![&a["alias"], &a["email"], &a["cost"]], "{key}");
        assert!(got["cost"]["weeks"].list().len() > 1, "{key} 有记录");
    }
    assert_eq!(account("kimi")["cost"]["summary"]["requests"].i64(), 1, "kimi：sess-kimi 的那一条");
    assert_eq!(doc["cost_total"], state["cost_total"]);

    // 不带账号：各账号一行、合计、按模型的
    let ymd: Vec<u32> = COST_PRICES_DATE.split('-').map(|n| n.parse().unwrap()).collect();
    let date = format!("{} 年 {} 月 {} 日", ymd[0], ymd[1], ymd[2]);
    let foot = format!("按 Anthropic 官方 API 的价格折算（价格表 {date}），不是实际花费：订阅并不按此收费。");
    let sum = show("claude", &["table", "120", "week"]);
    assert!(sum[0].starts_with("Claude 账号的折合金额（按周）· ") && sum[0].ends_with("统计"), "{sum:#?}");
    let line = |lines: &[String], head: &str| -> String {
        let found = lines.iter().find(|l| l.starts_with(head));
        found.unwrap_or_else(|| panic!("没有以 {head} 开头的那一行：{lines:#?}")).clone()
    };
    let cells = |l: &str| -> Vec<String> { l.split("  ").map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect() };
    let head = cells(&line(&sum, "账号"));
    assert_eq!(head, ["账号", "本周", "近 12 周", "请求", "输入", "输出", "缓存读", "缓存写", "命中率"]);
    for key in [alice, bob] {
        let a = account(key);
        let c = &a["cost"];
        let row = cells(&line(&sum, a["alias"].str()));
        let requests: i64 = c["weeks"].list().iter().map(|w| w["requests"].i64()).sum();
        let want = [
            a["alias"].str().to_string(),
            a["email"].str().to_string(),
            small_money(c["summary"]["current_usd"].f64()),
            small_money(c["summary"]["weeks_usd"].f64()),
            requests.to_string(),
        ];
        assert_eq!(row[..5], want, "{key}：{row:?}");
        assert_eq!(row.len(), 10, "四种 token 和命中率：{row:?}");
        assert!(row[9].ends_with('%'), "{row:?}");
    }
    let k = cells(&line(&sum, "kimi "));
    let kc = account("kimi")["cost"]["summary"].clone();
    let want = ["kimi".to_string(), small_money(kc["current_usd"].f64()), small_money(kc["weeks_usd"].f64()), "1".to_string()];
    assert_eq!(k[..4], want, "第三方 API 账号：只写别名：{k:?}");
    assert_eq!(k.len(), 9, "没有邮箱那一格：{k:?}");
    assert_eq!(cells(&line(&sum, "合计")).len(), 9, "三个账号：有合计（没有邮箱那一格）");
    assert!(sum.contains(&"按模型 · 近 12 周".to_string()), "{sum:#?}");
    assert!(cells(&line(&sum, OPUS))[1].starts_with('$'));
    assert_eq!(cells(&line(&sum, "claude-unknown-1"))[1], "没有公开价格");
    assert_eq!(sum.last(), Some(&foot));
    let orphan = state["cost_total"]["unattributed"]["cost"]["summary"]["weeks_usd"].f64();
    assert!(orphan > 0.0, "s2 没有 session-owner：认不出是谁的");
    let want = format!("近 12 周另有 {} 无法识别属于哪个账号（不分工具），未计入。", small_money(orphan));
    assert!(sum.contains(&want), "认不出的不在这张表里（不分工具），也不算进合计（3.9.13 起）：{want}：{sum:#?}");

    // 带账号：各周一行（第一条记录以前的不列）、按模型的、从什么时候开始有记录
    let one = show("claude", &["table", "120", "week", alice]);
    assert!(one[0].starts_with("alice（alice@example.com）的折合金额（按周）· "), "{one:#?}");
    assert!(one[1].starts_with("本周 ") && one[1].contains(" · 近 12 周合计 "), "{one:#?}");
    assert_eq!(cells(&line(&one, "周 "))[..3], ["周", "金额", "请求"]);
    // 本周那一项（记录是两天前开始的：可能在上一周）：照 _gui state 的数字，有请求时才有请求数那几格
    let weeks = account(alice)["cost"]["weeks"].list().to_vec();
    let this_week = weeks.last().unwrap();
    let first = cells(&line(&one, "本周至今"));
    assert_eq!(first[1], small_money(this_week["usd"].f64()), "{first:?}");
    assert_eq!(first.len() > 2, this_week["requests"].i64() > 0, "{first:?}");
    let rows =
        one.iter().skip_while(|l| !l.starts_with("周 ")).skip(1).take_while(|l| !l.is_empty() && !l.starts_with('*')).count();
    assert!((1..=2).contains(&rows), "记录是两天前开始的：只列一两周（{rows}）：{one:#?}");
    assert!(one.contains(&"按模型 · 近 12 周".to_string()));
    assert!(one.iter().any(|l| l.starts_with("从 ") && l.ends_with("开始有记录。")), "{one:#?}");
    assert!(one.iter().any(|l| l.starts_with("这些模型没有公开价格，只统计了请求数：claude-unknown-1")), "{one:#?}");
    assert!(one.iter().any(|l| l.starts_with("只统计了这台设备")), "不在 Team 里：{one:#?}");
    assert_eq!(one.last(), Some(&foot));

    // 按天
    let days = show("claude", &["table", "120", "day"]);
    assert!(days[0].starts_with("Claude 账号的折合金额（按天）"), "{days:#?}");
    assert_eq!(cells(&line(&days, "账号"))[..3], ["账号", "今天", "近 30 天"]);
    let one = show("claude", &["table", "120", "day", bob]);
    assert!(one[1].starts_with("今天 ") && one[1].contains(" · 近 30 天合计 "), "{one:#?}");
    assert_eq!(cells(&line(&one, "日 "))[..2], ["日", "金额"]);
    assert!(one.iter().any(|l| l.starts_with("今天  ") || l.starts_with("今天 *")), "{one:#?}");

    // 窄终端：一行都不超出（先去掉几列，说明文字折行）
    for args in [&["table", "40", "week"][..], &["table", "40", "day", alice], &["table", "52", "week", bob]] {
        let room = args[1].parse::<usize>().unwrap() - 2;
        let lines = show("claude", args);
        assert!(lines.iter().all(|l| shown_width(l) <= room), "{args:?}：{lines:#?}");
        assert!(lines.iter().any(|l| l.starts_with("按 Anthropic")), "{args:?}：说明折了行，还在");
    }

    // Codex：没有别名的写邮箱，一个账号没有合计；Antigravity 还没有记录
    let cx = show("codex", &["table", "120", "week"]);
    assert!(cx[0].starts_with("ChatGPT 账号的折合金额（按周）"), "{cx:#?}");
    assert_eq!(cells(&line(&cx, "carol@example.com")).len(), 9, "{cx:#?}");
    assert!(!cx.iter().any(|l| l.starts_with("合计")), "一个账号：没有合计");
    assert!(cx.iter().any(|l| l.starts_with("gpt-6-astra")), "{cx:#?}");
    assert!(cx.last().is_some_and(|l| l.starts_with("按 OpenAI 官方 API 的价格折算")), "{cx:#?}");
    let ag = show("agy", &["table", "120", "week"]);
    assert_eq!(
        ag[1..],
        [
            "还没有记录：用 Antigravity 工作后会显示在这里。",
            &format!("按 Google 官方 API 的价格折算（价格表 {date}），不是实际花费：订阅并不按此收费。")
        ]
    );

    // 删掉 bob：它在这台设备上的用量成了「不在列表里的账号」那一行（数字和删掉以前它那一行一样），和 alice 两行，有合计（算进了它：
    // 统计时 bob 在账号表里，local.json 的 managed 记着它是 cca 管过的）；表下面说是谁的。--json 的 cost_total 里有它
    let gone_cost = account(bob)["cost"].clone();
    let table = obj! { alice => "US-A", "kimi" => &kimi };
    fsx::write(cca.join("accounts.json"), dumps(&table));
    let gone = show("claude", &["table", "120", "week"]);
    let requests: i64 = gone_cost["weeks"].list().iter().map(|w| w["requests"].i64()).sum();
    assert_eq!(
        cells(&line(&gone, "不在列表里的账号"))[..4],
        [
            "不在列表里的账号".to_string(),
            small_money(gone_cost["summary"]["current_usd"].f64()),
            small_money(gone_cost["summary"]["weeks_usd"].f64()),
            requests.to_string(),
        ],
        "{gone:#?}"
    );
    // 表下面那一句比可用的宽度（120 列留 2 格）长，折成了几行：从它开头那一行拼到最后那一行再比
    let note = "不在列表里的账号：删掉的、Team 不再分配而移出的账号的用量也计入合计（经 Team 同步过的账号含别的设备上的）：bob@example.com。别的设备上有、这台设备没有的第三方 API 账号也算在这里。不经 cca 登录的账号不计入。";
    let at = gone.iter().position(|l| l.starts_with("不在列表里的账号：")).unwrap_or_else(|| panic!("{gone:#?}"));
    let end = at + gone[at..].iter().position(|l| l.ends_with("不计入。")).unwrap_or_else(|| panic!("{gone:#?}"));
    // 折在空格处时那个空格不留：去掉空格再比
    assert_eq!(gone[at..=end].concat().replace(' ', ""), note.replace(' ', ""), "{gone:#?}");
    assert!(gone.iter().all(|l| shown_width(l) <= 118), "{gone:#?}");
    let state = {
        let r = fx.dev().run(&["gui-state"], &ro("claude"));
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        loads(&r.out)
    };
    let claude_total = &state["cost_total"]["by_tool"]["claude"];
    assert_eq!(
        cells(&line(&gone, "合计"))[1..3],
        [small_money(claude_total["current_usd"].f64()), small_money(claude_total["weeks_usd"].f64())],
        "合计就是 cost_total 里 Claude 的（含不在列表里的）：{gone:#?}"
    );
    let doc = loads(&said("claude", &["json", "120", "week"]));
    assert_eq!(
        cols(&doc["cost_total"]["removed"], &["tool", "emails", "accounts"]),
        list![list!["claude", list!["bob@example.com"], 1]]
    );
    assert_eq!(doc["cost_total"]["removed"][0]["cost"]["summary"]["weeks_usd"], gone_cost["summary"]["weeks_usd"]);

    // 折合金额关掉了：退出码 2，stdout 是原因
    fsx::write(cca.join("config.json"), dumps(&obj! { "cost" => false }));
    let r = fx.dev().run(&["cost-show", "table", "120", "week"], &ro("claude"));
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (2, "折合金额关掉了（config.json 里写着 \"cost\": false）\n", ""));
}

/// 模型检测的会话不算（fingerprint/clean.rs：问完就删；这里是删之前统计碰巧读到的、3.9.17 留下的）：共享的 projects 里检测的工作目录
/// （~/.cca/fingerprint/work，照真实路径起的名字）那个目录不读；Codex 的 session_meta 的工作目录是它的不算（后面的 thread_settings_applied
/// 再说一遍接口、接口是 cca 的也不算）；删掉了的（purged.json 里的
/// `工具:会话 id`）下次统计时从「会话用量」里去掉
fn detection_sessions_skipped(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    fx.two_accounts("alice(alice@example.com)", "bob(bob@example.com)", false);
    let work = fx.dev().cca.join("fingerprint/work");
    mkdirs(&work);
    let real = std::fs::canonicalize(&work).expect("工作目录").to_string_lossy().to_string();
    let slug: String = real.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let dproj = fx.dev().home.join(".claude/projects").join(&slug);
    mkdirs(&dproj);
    let sid = "11111111-2222-4333-8444-555555555555";
    fsx::write(
        dproj.join(format!("{sid}.jsonl")),
        jl(&[owner(U1, sid), reply(t0 + 60, "fp1", sid, OPUS, &[("cwd", real.as_str())])]),
    );
    // 一模一样的回复在平常的目录里：照算（不然上面那条不算也说明不了什么）
    fsx::write(fx.proj.join("n1.jsonl"), jl(&[owner(U1, "n1"), reply(t0 + 60, "nn1", "n1", OPUS, &[("cwd", "/work")])]));
    let usage = obj! {
        "input_tokens" => 100, "cached_input_tokens" => 0, "output_tokens" => 10, "reasoning_output_tokens" => 0, "total_tokens" => 110,
    };
    // applied：后面还有一行 thread_settings_applied 说接口是它（续接、换设置时 Codex 写的）。请求的时间各不一样：不靠去重
    let rollout = |id: &str, cwd: &str, provider: &str, applied: bool, at: i64| {
        let meta = obj! { "id" => id, "creator_user_id" => U3, "model_provider" => provider, "cwd" => cwd };
        let mut rows = vec![fx.codex(t0 + 40, "session_meta", meta)];
        if applied {
            let settings = obj! { "model" => "gpt-6-astra", "model_provider_id" => provider };
            rows.push(fx.codex(t0 + 45, "event_msg", obj! { "type" => "thread_settings_applied", "thread_settings" => settings }));
        }
        rows.push(fx.tokens(at, &usage, &usage));
        jl(&rows)
    };
    fsx::write(fx.rollouts.join("rollout-fp.jsonl"), rollout("th-fp", &real, "openai", false, t0 + 50));
    // 有 thread_settings_applied 的检测会话（官方账号的；Codex 第三方 API 账号的，接口是 cca）：照旧不算
    fsx::write(fx.rollouts.join("rollout-fp2.jsonl"), rollout("th-fp2", &real, "openai", true, t0 + 51));
    fsx::write(fx.rollouts.join("rollout-fp3.jsonl"), rollout("th-fp3", &real, "cca", true, t0 + 52));
    fsx::write(fx.rollouts.join("rollout-n.jsonl"), rollout("th-n", "/work/codex", "openai", true, t0 + 53));
    let s = fx.scan();
    assert_eq!(s.records, 2, "只算平常目录里的那两条（Claude、Codex 各一条）");
    let mut ids = keys(&fx.j["si"]);
    ids.sort();
    assert_eq!(ids, ["claude:n1", "codex:th-n"]);
    // 删掉了的：下次统计时不再列（小时数据里照旧有）
    let gone = format!(r#"{{"v": 1, "keys": {{"claude:n1": {}}}}}"#, now_secs());
    fsx::write(fx.dev().cca.join("fingerprint/purged.json"), gone);
    fx.scan();
    assert_eq!(keys(&fx.j["si"]), ["codex:th-n"]);
}

/// 每个会话的用量（cost/sessions.rs）：scan.json 的 si 一个会话一行（子代理的回复记在所在的会话下面：Codex 按 session_meta 的
/// session_id，子代理的记录里是主对话的，没有这一项的按 id；第三方接口的不算），工作目录记第一条算进来的回复的；发布的 session-usage.json 只要近 30 天的、最后一条回复新的在前（600）；
/// cost-sessions 照账号表认出账号，--json、账号、--limit、按金额排（近 30 天全部里金额最多的在前）、表格（窄的终端从左边截目录）；
/// local.json 里没有会话 id、目录（只在本机）
fn sessions_index(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    fx.write_all();
    let (alice, bob) = ("alice(alice@example.com)", "bob(bob@example.com)");
    fx.two_accounts(alice, bob, false);
    let deep = "/work/a-rather-long-project-directory/sub";
    let s3 = [
        owner(U1, "s3"),
        reply(t0 + 60, "w1", "s3", OPUS, &[("cwd", deep)]),
        reply(t0 + 120, "w2", "s3", OPUS, &[("cwd", "/elsewhere")]),
    ];
    fsx::write(fx.proj.join("s3.jsonl"), jl(&s3));
    // 40 天以前的：留着、不发布；100 天以前的（早于 90 天）：不留（小时数据里照旧有）
    let now = now_secs() as i64;
    fsx::write(fx.proj.join("s4.jsonl"), jl(&[owner(U1, "s4"), reply(now - 40 * 86400, "o1", "s4", OPUS, &[])]));
    fsx::write(fx.proj.join("s5.jsonl"), jl(&[owner(U1, "s5"), reply(now - 100 * 86400, "o2", "s5", OPUS, &[])]));
    // 20 天以前的、比别的都贵的（6 条回复）：按时间排在最后，按金额排在最前
    let mut s6 = vec![owner(U1, "s6")];
    s6.extend((0..6).map(|k| reply(now - 20 * 86400 + k * 60, &format!("x{k}"), "s6", OPUS, &[])));
    fsx::write(fx.proj.join("s6.jsonl"), jl(&s6));
    let usage = |input: i64, output: i64| {
        obj! {
            "input_tokens" => input, "cached_input_tokens" => 0, "output_tokens" => output, "reasoning_output_tokens" => 0,
            "total_tokens" => input + output,
        }
    };
    let meta = obj! { "id" => "th-9", "creator_user_id" => U3, "model_provider" => "openai", "cwd" => "/work/codex" };
    let settings = obj! { "model" => "gpt-6-astra", "model_provider_id" => "openai" };
    let rollout = [
        fx.codex(t0 + 40, "session_meta", meta),
        fx.codex(t0 + 40, "event_msg", obj! { "type" => "thread_settings_applied", "thread_settings" => settings }),
        fx.tokens(t0 + 50, &usage(100, 10), &usage(100, 10)),
    ];
    fsx::write(fx.rollouts.join("rollout-c.jsonl"), jl(&rollout));
    // 子代理的会话记录（自动审查的、派出去的，和它再派出去的）：session_id 是最上面那个主对话的，算进 th-9
    for (n, (id, parent)) in [("th-9-r", "th-9"), ("th-9-s1", "th-9"), ("th-9-s2", "th-9-s1")].into_iter().enumerate() {
        let at = t0 + 60 + 10 * n as i64;
        let meta = obj! {
            "id" => id, "session_id" => "th-9", "parent_thread_id" => parent, "creator_user_id" => U3, "model_provider" => "openai",
            "cwd" => "/work/codex",
        };
        let applied = obj! { "model" => "gpt-6-astra", "model_provider_id" => "openai" };
        let sub = [
            fx.codex(at, "session_meta", meta),
            fx.codex(at, "event_msg", obj! { "type" => "thread_settings_applied", "thread_settings" => applied }),
            fx.tokens(at + 5, &usage(30, 3), &usage(30, 3)),
        ];
        fsx::write(fx.rollouts.join(format!("rollout-sub-{n}.jsonl")), jl(&sub));
    }
    fx.scan();
    let si = fx.j["si"].clone();
    let mut ids = keys(&si);
    ids.sort();
    assert_eq!(
        ids,
        ["claude:s1", "claude:s2", "claude:s3", "claude:s4", "claude:s6", "codex:th-1", "codex:th-9"],
        "第三方接口的（th-2）不算；子代理没有自己的一行"
    );
    let requests = |row: &Value, table: &str| -> i64 { row[table].obj().iter().map(|(_, c)| c.list()[1].i64()).sum() };
    let s1 = &si["claude:s1"];
    assert_eq!((s1["a"].i64(), s1["z"].i64()), (t0, t0 + 9000), "主会话和子代理的回复都记在 s1");
    assert_eq!((requests(s1, "m"), requests(s1, "w")), (5, 5));
    let by = |who: &str| s1["w"][who].list()[1].i64();
    assert_eq!((by(&claude(U1)), by(&claude(U2))), (3, 2), "子代理的回复按会话的账号认；换了账号续接以后的是 U2 的");
    assert!(!s1.obj().contains_key("c"), "回复里没写 cwd");
    assert_eq!(keys(&si["claude:s2"]["w"]), [""], "认不出是谁的");
    assert_eq!(si["claude:s3"]["c"].str(), deep, "第一条算进来的回复里的");
    let th1 = &si["codex:th-1"];
    assert_eq!((requests(th1, "m"), th1["z"].i64()), (3, t0 + 30), "同一次请求报了两遍的只算一次；后面的 session_meta 不换会话");
    assert_eq!(si["codex:th-9"]["c"].str(), "/work/codex", "session_meta 的 cwd");
    let th9 = &si["codex:th-9"];
    assert_eq!((requests(th9, "m"), th9["z"].i64()), (4, t0 + 85), "三个子代理的回复都记在主对话下");

    // 发布的：近 30 天的，最后一条回复新的在前；带着用到的身份 → 邮箱
    let path = fx.dev().cca.join("cost/session-usage.json");
    let doc = fx.dev().cost("session-usage.json");
    let order: Vec<String> = doc["rows"].list().iter().map(|r| format!("{}:{}", r["t"].str(), r["id"].str())).collect();
    assert_eq!(order, ["claude:s1", "claude:s3", "codex:th-9", "codex:th-1", "claude:s2", "claude:s6"]);
    assert_eq!(doc["who"][claude(U2).as_str()].str(), "bob@example.com");
    assert_eq!(mode(&path), 0o600);
    // 续接用的：用过几个账号的记下最后是谁在用；会话记录没有了的记下来（th-9 的那一份不叫这个名字，找不到能接着的）
    let row = |id: &str| {
        let found = doc["rows"].list().iter().find(|r| r["id"].str() == id);
        found.unwrap_or_else(|| panic!("没有 {id}：{doc}")).clone()
    };
    assert_eq!(row("s1")["l"].str(), claude(U2), "先是 U1 的，换了账号续接以后是 U2 的");
    assert!(row("s3").get("l").is_none() && row("s1").get("x").is_none(), "只有一个账号的不另外记；记录还在");
    assert_eq!(row("th-9")["x"].as_bool(), Some(true));
    // 只在本机：经 Team 同步的 local.json 里没有会话 id、目录
    let local = fsx::read_text(fx.dev().cca.join("cost/local.json"));
    for secret in ["\"s1\"", "th-9", "/work/codex", deep] {
        assert!(!local.contains(secret), "local.json 里有 {secret}");
    }

    // cost-sessions（bash 带着 CCA_RO=1 调；CCA_COST=off：不在后台统计）
    let run = |tool: &'static str, args: &[&str]| -> String {
        let argv: Vec<&str> = ["cost-sessions"].iter().chain(args).copied().collect();
        let r = fx.dev().run(&argv, &[("CCA_RO", "1"), ("CCA_TOOL", tool), ("CCA_COST", "off")]);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "cost-sessions {args:?}：{}", r.out);
        r.out
    };
    let ids_of = |doc: &Value| -> Vec<String> { doc["sessions"].list().iter().map(|s| s["id"].str().to_string()).collect() };
    let doc = loads(&run("claude", &["json", "100", "20", "time"]));
    assert_eq!(
        list![&doc["version"], &doc["kind"], &doc["tool"], &doc["sort"], &doc["more"]],
        list![1, "cost_sessions", "claude", "time", 0]
    );
    assert_eq!(ids_of(&doc), ["s1", "s3", "s2", "s6"], "只要 Claude 的、近 30 天的，最后使用的在前");
    let s1 = &doc["sessions"].list()[0];
    let pick = |a: &Value| list![&a["account"], &a["email"], &a["requests"]];
    let accts: Vec<Value> = s1["accounts"].list().iter().map(pick).collect();
    assert_eq!(accts, [list![alice, "alice@example.com", 3], list![bob, "bob@example.com", 2]], "金额一样多：请求多的在前");
    assert_eq!(
        list![&s1["requests"], &s1["unpriced_requests"], &s1["first_epoch"], &s1["last_epoch"], &s1["cwd"], &s1["gap_usd"]],
        list![5, 1, t0, t0 + 9000, Value::Null, 0.0]
    );
    let models: Vec<&str> = s1["models"].list().iter().map(|m| m["model"].str()).collect();
    assert_eq!(models, [OPUS, "claude-unknown-1"]);
    assert_eq!(s1["tokens"]["input"].i64(), 5000);
    let s2 = &doc["sessions"].list()[2];
    assert_eq!(
        s2["accounts"].list().iter().map(pick).collect::<Vec<Value>>(),
        [list![Value::Null, Value::Null, 1]],
        "认不出是谁的"
    );
    let how = |account: Value, why: Value| obj! { "account" => account, "why" => why, "was" => Value::Null, "running" => false };
    assert_eq!(s1["resume"], how(bob.into(), Value::Null), "续接用最后用它的那个，不是列在最前面的");
    assert_eq!(s2["resume"], how(Value::Null, "unknown".into()), "认不出是谁的：要先选一个");
    let cx = loads(&run("codex", &["json", "100", "20", "time"]));
    assert_eq!(ids_of(&cx), ["th-9", "th-1"]);
    assert!(cx["sessions"].list()[0]["resume"].is_null(), "会话记录没有了：续接不了");
    assert_eq!(cx["sessions"].list()[0]["cwd"].str(), "/work/codex");
    assert_eq!(ids_of(&loads(&run("claude", &["json", "100", "20", "time", bob]))), ["s1"], "只要用过 bob 的");
    let one = loads(&run("claude", &["json", "100", "1", "time"]));
    assert_eq!((ids_of(&one), one["more"].i64()), (vec!["s1".to_string()], 3));
    // 按金额排（--sort usd）：同样这几个，金额多的在前；--limit 1 是金额最多的那个（20 天以前的 s6），不是最后使用的
    let usd = loads(&run("claude", &["json", "100", "20", "usd"]));
    let amounts: Vec<f64> = usd["sessions"].list().iter().map(|s| s["usd"].f64()).collect();
    assert_eq!((usd["sort"].str(), ids_of(&usd)), ("usd", vec!["s6", "s1", "s3", "s2"].into_iter().map(String::from).collect()));
    assert!(amounts.windows(2).all(|w| w[0] > w[1]), "{amounts:?}");
    let top = loads(&run("claude", &["json", "100", "1", "usd"]));
    assert_eq!((ids_of(&top), top["more"].i64()), (vec!["s6".to_string()], 3));
    let r = fx
        .dev()
        .run(&["cost-sessions", "json", "100", "20", "cost"], &[("CCA_RO", "1"), ("CCA_TOOL", "claude"), ("CCA_COST", "off")]);
    assert!(r.code != 0 && r.err.contains("不认识的排序: cost"), "{} {}", r.code, r.err);

    // 表格：一个会话一行；窄的终端去掉几列、目录从左边截
    let wide: Vec<String> = run("claude", &["table", "200", "20", "time"]).lines().map(String::from).collect();
    assert!(wide[0].starts_with("Claude 账号的会话用量（这台设备，近 30 天）· "), "{wide:#?}");
    let head: Vec<&str> = wide[1].split("  ").map(str::trim).filter(|s| !s.is_empty()).collect();
    assert_eq!(head, ["最后使用", "账号", "目录", "金额", "请求", "输入", "输出", "缓存读", "缓存写", "命中率", "模型"]);
    let row = |lines: &[String], has: &str| -> String {
        let found = lines.iter().find(|l| l.contains(has));
        found.unwrap_or_else(|| panic!("没有带 {has} 的那一行：{lines:#?}")).clone()
    };
    assert!(row(&wide, "alice 等 2 个").ends_with(OPUS), "用过两个账号；金额最多的模型");
    assert!(row(&wide, deep).contains("alice"));
    assert!(row(&wide, "无法识别账号").contains('$'));
    assert!(wide.last().is_some_and(|l| l.starts_with("按 Anthropic 官方 API 的价格折算")), "{wide:#?}");
    let room = 58;
    let narrow: Vec<String> = run("claude", &["table", "60", "20", "time"]).lines().map(String::from).collect();
    assert!(narrow.iter().all(|l| shown_width(l) <= room), "{narrow:#?}");
    assert!(row(&narrow, "/sub").contains('…'), "目录留后面的：{narrow:#?}");
    let less = run("claude", &["table", "200", "1", "time"]);
    assert!(less.contains("还有 3 个会话没列出（--limit 4 列出全部）。"), "{less}");
    let costly: Vec<String> = run("claude", &["table", "200", "20", "usd"]).lines().map(String::from).collect();
    assert!(costly[0].starts_with("Claude 账号的会话用量（这台设备，近 30 天，金额多的在前）· "), "{costly:#?}");
    assert!(costly[2].contains("alice") && !costly[2].contains("等 2 个"), "第一行是 s6（只用过 alice）：{costly:#?}");

    // 接着读：最后一条的时间跟着变，目录还是第一条的
    append(&fx.proj.join("s3.jsonl"), &jl(&[reply(t0 + 300, "w3", "s3", OPUS, &[("cwd", "/elsewhere")])]));
    fx.scan();
    let s3 = &fx.j["si"]["claude:s3"];
    assert_eq!((requests(s3, "m"), s3["z"].i64(), s3["c"].str()), (3, t0 + 300, deep));
}

/// 会话的内容简介（cmd/topic.rs）：Claude Code 的是会话记录里它起的标题，改过名字的是改的，都没有时是最后一次说的话；Codex 的是会话库里的
/// 名字，没有时是第一次说的话。记录删掉了的留着以前的。评审过的会话（~/.cca/review/log）带着评了几次、最后的结果，评审自己的对话说的是它评的
/// 哪个会话。都只在本机
fn session_topics(t: &mut Ctx) {
    let mut fx = Scan::new(t);
    let t0 = fx.t0;
    fx.two_accounts("alice(alice@example.com)", "bob(bob@example.com)", false);
    let line = |kind: &str, key: &str, said: &str| obj! { "type" => kind, key => said, "sessionId" => "x" };
    let (ai, prompt) = (|s: &str| line("ai-title", "aiTitle", s), |s: &str| line("last-prompt", "lastPrompt", s));
    let sids: Vec<String> = (1..=4).map(|n| format!("0a0a0a0a-{n}")).collect();
    let titles = [
        vec![prompt("把登录修好"), ai("修复登录")],
        vec![ai("整理日志"), line("custom-title", "customTitle", "日志那一个")],
        vec![prompt("先看看\n为什么慢")],
        vec![],
    ];
    for (n, (sid, titles)) in sids.iter().zip(titles).enumerate() {
        let mut rows = vec![owner(U1, sid), reply(t0 + 100 * n as i64, &format!("tt{n}"), sid, OPUS, &[])];
        rows.extend(titles);
        fsx::write(fx.proj.join(format!("{sid}.jsonl")), jl(&rows));
    }
    let usage = obj! {
        "input_tokens" => 100, "cached_input_tokens" => 0, "output_tokens" => 10, "reasoning_output_tokens" => 0, "total_tokens" => 110,
    };
    for (n, id) in ["th-named", "th-new", "th-review"].into_iter().enumerate() {
        let at = t0 + 100 * n as i64;
        let meta = obj! { "id" => id, "creator_user_id" => U3, "model_provider" => "openai", "cwd" => "/work" };
        let settings = obj! { "model" => "gpt-6-astra", "model_provider_id" => "openai" };
        let rows = [
            fx.codex(at, "session_meta", meta),
            fx.codex(at, "event_msg", obj! { "type" => "thread_settings_applied", "thread_settings" => settings }),
            fx.tokens(at + 5 + n as i64, &usage, &usage),
        ];
        fsx::write(fx.rollouts.join(format!("rollout-{id}.jsonl")), jl(&rows));
    }
    let sql = "CREATE TABLE threads (id TEXT, name TEXT, first_user_message TEXT);
        INSERT INTO threads VALUES ('th-named', '看一下构建', '为什么编不过'), ('th-new', NULL, '加一个\n开关'), ('th-review', '', '你是评审');";
    let made = std::process::Command::new("sqlite3").arg(fx.dev().home.join(".codex/state_5.sqlite")).arg(sql).status();
    assert!(made.is_ok_and(|s| s.success()), "建会话库");
    let by = obj! {
        "tool" => "codex", "id" => "dave@example.com", "name" => "dave", "thread" => "th-review", "model" => "gpt-6.3-astra", "effort" => "xhigh",
        "fast" => true, "count" => 2, "found" => 1, "rounds" => list![list![t0, 61, "found", 1, 0], list![t0 + 300, 30, "ok", 0, 0]],
    };
    let log = obj! {
        "v" => 1, "topic" => "修复登录", "cwd" => "/work", "account" => "alice@example.com", "name" => "alice", "at" => t0 + 300, "by" => list![by],
    };
    let logs = fx.dev().cca.join("review/log");
    mkdirs(&logs);
    write(logs.join(format!("{}.json", sids[0])), &log, None);
    fx.scan();

    let run = |fx: &Scan, tool: &'static str, args: &[&str]| -> String {
        let argv: Vec<&str> = ["cost-sessions"].iter().chain(args).copied().collect();
        let r = fx.dev().run(&argv, &[("CCA_RO", "1"), ("CCA_TOOL", tool), ("CCA_COST", "off")]);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "cost-sessions {args:?}：{}", r.out);
        r.out
    };
    let rows = |fx: &Scan, tool: &'static str| loads(&run(fx, tool, &["json", "100", "20", "time"]))["sessions"].clone();
    let claudes = rows(&fx, "claude");
    assert_eq!(col(&claudes, "topic"), list![Value::Null, "先看看 为什么慢", "日志那一个", "修复登录"]);
    let (reviewed, others) = claudes.list().split_last().expect("四个会话");
    assert_eq!(reviewed["reviewed"], obj! { "count" => 2, "found" => 1, "last" => "ok", "at_epoch" => (t0 + 300) as f64 });
    assert!(others.iter().all(|r| !r.obj().contains_key("reviewed") && !r.obj().contains_key("review_of")));
    let codexes = rows(&fx, "codex");
    assert_eq!(col(&codexes, "topic"), list![Value::Null, "加一个 开关", "看一下构建"], "评审自己的对话没有自己的标题");
    // 评的是哪种工具的会话（tool）：记录里没写的是旧版记下的 Claude Code 的会话
    let of = obj! { "session" => sids[0].as_str(), "tool" => "claude", "topic" => "修复登录" };
    assert_has(&codexes.list()[0]["review_of"], of, "评审自己的对话说评的是哪个会话");

    let table = run(&fx, "claude", &["table", "200", "20", "time"]);
    let head: Vec<&str> = table.lines().nth(1).expect("表头").split("  ").map(str::trim).filter(|s| !s.is_empty()).collect();
    assert_eq!(&head[..4], ["最后使用", "账号", "内容", "金额"], "没写目录的没有目录那一列");
    assert!(table.contains("  日志那一个  ") && table.contains("  先看看 为什么慢  "), "{table}");
    assert!(run(&fx, "codex", &["table", "200", "20", "time"]).contains("  评审：修复登录  "));

    // 会话记录删掉了：会话还列着，简介留着上次的。经 Team 同步的里没有这些字
    std::fs::remove_file(fx.proj.join(format!("{}.jsonl", sids[2]))).unwrap();
    append(&fx.proj.join(format!("{}.jsonl", sids[3])), &jl(&[ai("后来有了")]));
    fx.scan();
    assert_eq!(col(&rows(&fx, "claude"), "topic"), list!["后来有了", "先看看 为什么慢", "日志那一个", "修复登录"]);
    let local = fsx::read_text(fx.dev().cca.join("cost/local.json"));
    assert!(!["修复登录", "为什么慢", "看一下构建"].iter().any(|s| local.contains(s)), "{local}");
}

/// 辅助程序里的 CostView（_gui state 的 cost、cost_total 靠它），经只给测试用的 _cost-view 看：“现在”是给定的。
/// c 是 config.json 里它看的那两项，team 是同步经的那个 Team 的编号（null：这台设备不在 Team 里）。每问一次都照 cost/ 里现在的文件现算
struct CostView<'a> {
    dev: &'a Home,
    now: f64,
    spec: Value,
}

impl<'a> CostView<'a> {
    fn new(dev: &'a Home, c: Value, now: f64, team: Value) -> CostView<'a> {
        let spec = obj! { "config" => c, "team" => team, "accounts" => list![], "sync" => list![], "tools" => list![] };
        CostView { dev, now, spec }
    }

    /// 问一次；more 里的键换掉这一份里的（`dict(self.spec, **more)`）
    fn ask(&self, more: &Value) -> Value {
        let (now, spec) = (json::float_repr(self.now), dumps(&merged(&self.spec, more)));
        let r = self.dev.run(&["_cost-view", &now, &spec], &[]);
        if (r.code, r.err.as_str()) != (0, "") {
            panic!("_cost-view 没成：退出码 {}，{}", r.code, r.err);
        }
        loads(&r.out)
    }

    /// 加一个账号（quota：它的额度窗口，没有是 null），给出视图里它的那一项
    fn account(&mut self, tool: &str, key: &str, quota: Value, given: Given) -> Value {
        let team = match given {
            Given::Team => self.spec["team"].clone(),
            Given::Own => Value::Bool(false),
            Given::Id(id) => Value::from(id),
        };
        match obj_at(&mut self.spec, &[]).get_mut("accounts") {
            Some(Value::List(accounts)) => accounts.push(list![tool, key, quota, team]),
            other => panic!("accounts 不是数组：{other:?}"),
        }
        last(&self.ask(&obj! {})["accounts"]).clone()
    }

    fn total(&self, tools: &[&str]) -> Value {
        self.ask(&obj! { "tools" => tools.to_vec() })["total"].clone()
    }

    fn scan_state(&self) -> Value {
        self.ask(&obj! {})["scan"].clone()
    }
}

/// 2026-11-13（周五）12:00 UTC
const NOW: f64 = 1794571200.0;
/// 这台机器的 device_id（config.json）
const DV: &str = "abcdef0123456789";
/// View 的夹具里那个账号在 remote.json、sync.json 里的键
const ALICE: &str = "claude:alice@example.com";
const DAY: f64 = 86400.0;

/// 那个小时开始的时刻（1970 年以来的秒，写成字符串）：`str(int(time.mktime((y, mo, d, hh, 0, 0, 0, 0, -1))))`
fn at(year: i32, month: i32, day: i32, hour: i32) -> String {
    (mktime(year, month, day, hour, 0, 0) as i64).to_string()
}

/// `float(self.at(…))`
fn at_f(year: i32, month: i32, day: i32, hour: i32) -> f64 {
    at(year, month, day, hour).parse().expect("at() 给的是整数")
}

/// 一个小时的 7 个计数：金额（美元）、请求数、没有标价的请求数
fn row(usd: f64, req: i64, unpriced: i64) -> Value {
    list![(usd * M as f64) as i64, req, 1000 * req, 100 * req, 0, 0, unpriced]
}

/// 一次请求、都有标价的一个小时
fn row1(usd: f64) -> Value {
    row(usd, 1, 0)
}

/// 一次请求、带缓存的一个小时：金额（美元）、输入（不含缓存）、缓存读、缓存写
fn rowc(usd: f64, input: i64, read: i64, write: i64) -> Value {
    list![(usd * M as f64) as i64, 1, input, 10, read, write, 0]
}

/// 任何能当 JSON 值的东西（比较时写起来短一点）
fn v(x: impl Into<Value>) -> Value {
    x.into()
}

/// 数组的最后一项（`x[-1]`）
fn last(list: &Value) -> &Value {
    back(list, 1)
}

/// 数组倒数第 n 项（`x[-n]`）
fn back(list: &Value, n: usize) -> &Value {
    let items = list.list();
    assert!(items.len() >= n, "只有 {} 项，没有倒数第 {n} 项", items.len());
    &items[items.len() - n]
}

/// `[d[name] for d in rows]`
fn col(rows: &Value, name: &str) -> Value {
    Value::List(rows.list().iter().map(|d| d[name].clone()).collect())
}

/// `[(d[a], d[b], …) for d in rows]`（每一项写成一个数组）
fn cols(rows: &Value, names: &[&str]) -> Value {
    Value::List(rows.list().iter().map(|d| Value::List(names.iter().map(|n| d[*n].clone()).collect())).collect())
}

/// `sum(x)`：照先后一个个加
fn fsum(list: &Value) -> f64 {
    list.list().iter().map(Value::f64).sum()
}

/// 名字是 name 的那台设备（`{d['name']: d for d in devices}[name]`）
fn named<'a>(devices: &'a Value, name: &str) -> &'a Value {
    devices.list().iter().rfind(|d| d["name"] == v(name)).unwrap_or_else(|| panic!("没有叫 {name} 的设备"))
}

/// `assertAlmostEqual(a, b, places=places)`：相等，或者差四舍五入到小数点后 places 位是 0
fn assert_almost(a: f64, b: f64, places: usize, what: &str) {
    let diff = format!("{:.*}", places, (a - b).abs()).parse::<f64>().expect("数字");
    assert!(a == b || diff == 0.0, "{what}：{a} 和 {b} 差得太多");
}

/// `t // 86400 * 86400`：那一天开始的时刻（UTC）
fn day_of(t: f64) -> f64 {
    (t / DAY).floor() * DAY
}

struct View {
    b: Base,
    /// cost/local.json
    local: Value,
    /// cost/team.<编号>.remote.json
    remote: Value,
    /// cost/team.<编号>.sync.json
    sync: Value,
}

impl View {
    const TZ: &'static str = "UTC";

    fn new(t: &mut Ctx) -> View {
        let b = Base::new(t, View::TZ);
        let cost = b.dev.cca.join("cost");
        std::fs::create_dir(&cost).unwrap();
        let mine = obj! {
            at(2026, 10, 1, 10) => row1(1.0), at(2026, 11, 3, 10) => row(7.0, 3, 1), at(2026, 11, 10, 10) => row1(3.0),
            at(2026, 11, 13, 9) => row(5.0, 2, 0),
        };
        let local = obj! {
            "v" => 1, "build" => "x",
            "who" => obj! { claude(U1) => "alice@example.com", codex(U3) => "alice@example.com" },
            "acc" => obj! { claude(U1) => mine, codex(U3) => obj! { at(2026, 11, 12, 8) => row1(4.0) } },
            "um" => obj! { claude(U1) => list!["claude-unknown-1"] },
            "orphan" => obj! { at(2026, 11, 12, 1) => row1(0.5), at(2026, 9, 1, 1) => row1(100.0) },
        };
        let now = NOW;
        // bob-mini 换过密钥：同一台机器（dv 一样）的两份；gone-mini 从 Team 里移除了（3.6.5 及以前的服务器还回来、标着 revoked）：哪儿都不算
        let slot = obj! {
            "SHA256:bob" => obj! {
                "h" => obj! { at(2026, 11, 12, 10) => row1(2.0) }, "um" => list!["claude-other"], "at" => now - 600.0,
                "name" => "bob-mini", "tag" => "t1", "dv" => BOB,
            },
            "SHA256:bob-old" => obj! {
                "h" => obj! { at(2026, 10, 20, 10) => row1(1.0), at(2026, 11, 12, 11) => row1(9.0) }, "um" => list![],
                "at" => now - 30.0 * DAY, "name" => "bob-mini", "tag" => "t2", "dv" => BOB,
            },
            "SHA256:carol" => obj! {
                "h" => obj! { at(2026, 11, 11, 10) => row1(1.0) }, "um" => list![], "at" => now - 2.0 * DAY,
                "name" => "carol-air", "tag" => "t3",
            },
            "SHA256:gone" => obj! {
                "h" => obj! { at(2026, 10, 25, 10) => row1(6.0), at(2026, 11, 13, 8) => row1(8.0) }, "um" => list!["claude-gone"],
                "at" => now - 3600.0, "name" => "gone-mini", "revoked" => true, "tag" => "t5", "dv" => "d0d0d0d0d0d0d0d0",
                "dg" => obj! { "why" => list![obj! { "code" => "claude_app", "last_epoch" => now - DAY }] },
            },
            "SHA256:junk" => obj! { "h" => obj! { "x" => list![1] }, "at" => now, "name" => "junk", "tag" => "t4" },
        };
        let remote = obj! { "v" => 1, "acc" => obj! { ALICE => slot } };
        let missing = list![
            obj! { "name" => "dan-air", "used_epoch" => now - 3600.0 },
            obj! { "name" => "old-air", "used_epoch" => now - 60.0 * DAY },
        ];
        let sync = obj! {
            "v" => 1, "state" => "ok", "at" => now - 100.0, "ok_at" => now - 100.0, "me" => "alice-mbp",
            "acc" => obj! { ALICE => obj! { "checked" => now - 100.0, "missing" => missing } },
        };
        let fx = View { b, local, remote, sync };
        fx.write();
        fsx::write(cost.join("scanned"), "");
        fx
    }

    fn dev(&self) -> &Home {
        &self.b.dev
    }

    /// 把三份（local、remote、sync）照现在的样子写进 cost/
    fn write(&self) {
        for (name, doc) in [
            ("local.json".to_string(), &self.local),
            (format!("{}remote.json", *LANE), &self.remote),
            (format!("{}sync.json", *LANE), &self.sync),
        ] {
            fsx::write(self.dev().cca.join("cost").join(name), dumps(doc));
        }
    }

    /// 默认的视图：config.json 里只有这台机器的 device_id，同步经夹具里的那个 Team
    fn view(&self) -> CostView<'_> {
        self.view_with(obj! { "device_id" => DV }, v(TID.as_str()))
    }

    /// c：config.json 里它看的；team：同步经的那个 Team 的编号（null：不在 Team 里；也可以是几个）
    fn view_with(&self, c: Value, team: Value) -> CostView<'_> {
        CostView::new(self.dev(), c, NOW, team)
    }

    /// remote.json 里 alice 那个账号的各台设备（往里写的）
    fn slot(&mut self) -> &mut Obj {
        obj_at(&mut self.remote, &["acc", ALICE])
    }

    /// 其中指纹是 fp 的那一份
    fn entry(&mut self, fp: &str) -> &mut Value {
        self.slot().get_mut(fp).unwrap_or_else(|| panic!("remote.json 里没有 {fp}"))
    }
}

fn account(t: &mut Ctx) {
    let fx = View::new(t);
    let mut cv = fx.view();
    let a = cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    assert_eq!(
        list![&a["currency"], &a["prices_date"], a["weeks"].list().len(), a["days"].list().len()],
        list!["USD", COST_PRICES_DATE, 13, 30]
    );
    let s = &a["summary"];
    assert_eq!(
        list![&s["weeks_usd"], &s["current_usd"], &s["days_usd"], &s["today_usd"]],
        list![20.0, 11.0, 19.0, 5.0],
        "三台设备加起来；bob-mini 以前那把 key 的只算现在的 key 有数据以前的小时；移除了的、坏的不算"
    );
    assert_eq!(list![&s["average_usd"], &s["average_weeks"]], list![1.6, 5], "平均：从有数据的那一周以后、过完的整周");
    assert_eq!(
        list![&s["average_day_usd"], &s["average_days"]],
        list![0.4828, 29],
        "按天的平均：从有数据的那天以后、过完的整天（10 月 15 日到 11 月 12 日，今天不算）：14 美元 / 29 天"
    );
    assert_eq!(list![&s["requests"], &s["unpriced_requests"]], list![10, 1]);
    assert_eq!(a["since_epoch"], v(at_f(2026, 10, 1, 10)));
    let mut want = vec![v(true); 7];
    want.push(v(false));
    assert_eq!(col(&a["weeks"], "partial").list()[..8], want, "有数据以前的周：数据不全");
    let weeks = a["weeks"].list();
    assert!(truthy(&last(&a["weeks"])["current"]) && !weeks[..weeks.len() - 1].iter().any(|w| truthy(&w["current"])));
    assert_eq!(last(&a["days"])["date"], v("2026-11-13"));
    assert_has(
        &last(&a["days"])["tokens"],
        obj! { "input" => 2000, "output" => 200, "cache_read" => 0, "cache_write" => 0 },
        "按天的那一项也带 token",
    );
    assert_eq!(a["unpriced_models"], list!["claude-other", "claude-unknown-1"], "移除了的设备的不算");
    let devs = &a["devices"];
    assert_eq!(
        cols(devs, &["name", "me", "revoked", "stale"]),
        list![
            list!["alice-mbp", true, false, false],
            list!["bob-mini", false, false, false],
            list!["carol-air", false, false, true],
        ],
        "这台设备在最前，别的按最近 30 天的多少排；两天没同步的标出来"
    );
    assert_eq!(devs[0]["id"], v(DV), "这台设备的 id 是这台机器的 device_id（不是哪台服务器上的指纹）");
    assert_eq!(
        pick(&devs[0]["summary"], &["average_usd", "average_weeks", "average_day_usd", "average_days"]),
        obj! { "average_usd" => 1.4, "average_weeks" => 5, "average_day_usd" => 0.3448, "average_days" => 29 },
        "一台设备的平均按整个账号的那几周、那几天算（各台设备的平均加起来是整个账号的）"
    );
    assert_eq!(devs[1]["summary"]["weeks_usd"], v(3.0), "bob-mini：现在的 2 + 以前那把 key 的 1（之后的 9 不重复计）");
    assert_eq!(fsum(&devs[0]["days_usd"]), 15.0);
    assert_eq!(devs[0]["weeks_usd"].list().len(), 13);
    assert_has(
        &a["sync"],
        obj! {
            "state" => "ok", "message" => Value::Null, "checked_epoch" => NOW - 100.0, "hub" => "team",
            "missing" => list![obj! { "name" => "dan-air", "used_epoch" => NOW - 3600.0 }],
        },
        "30 天以前用过的不提；经 Team 的服务器",
    );
    let x = cv.account("codex", "alice@example.com", Value::Null, Given::Team);
    assert_eq!(list![&x["summary"]["weeks_usd"], col(&x["devices"], "name")], list![4.0, list!["alice-mbp"]], "工具分开");
    assert!(cv.account("claude", "bob@example.com", Value::Null, Given::Team).is_null(), "没有记录：None");
    let t = cv.total(&["claude", "codex"]);
    assert_eq!(
        list![&t["current_usd"], &t["weeks_usd"], &t["average_usd"], &t["days_usd"], &t["today_usd"]],
        list![15.0, 24.0, 1.6, 23.0, 5.0],
        "两个账号的；认不出是哪个账号的（11 月 12 日的 0.5、9 月 1 日的 100）不算进合计（3.9.13 起）"
    );
    assert_eq!(t["average_day_usd"], v(0.4828), "按天的平均：有平均的账号加起来（Codex 只有一天、还没过完的整天）");
    assert_has(
        &t["by_tool"]["codex"],
        obj! {
            "current_usd" => 4.0, "weeks_usd" => 4.0, "average_usd" => Value::Null, "average_day_usd" => Value::Null,
            "days_usd" => 4.0, "today_usd" => 0.0, "weeks_cache_hit" => 0.0, "days_cache_hit" => 0.0,
        },
        "by_tool 里 Codex 的那一份",
    );
    assert_eq!(t["by_tool"]["claude"]["weeks_usd"], v(20.0), "认不出的不分工具，不在 by_tool 里");
    assert_eq!(
        list![t["days"].list().len(), &back(&t["days"], 2)["usd"], &last(&t["days"])["current"]],
        list![30, 6.0, true],
        "11 月 12 日：bob-mini 的 2 + Codex 的 4（认不出的 0.5 不算）"
    );
    let me = &t["me"];
    assert_eq!(
        pick(me, &["current_usd", "weeks_usd", "average_usd", "average_day_usd", "days_usd", "today_usd"]),
        obj! {
            "current_usd" => 12.0, "weeks_usd" => 20.0, "average_usd" => 1.4, "average_day_usd" => 0.3448, "days_usd" => 19.0,
            "today_usd" => 5.0,
        },
        "me：各账号里这台设备的那一份加起来（Claude 的 alice-mbp，Codex 只有这台）；这台设备认不出账号的不算"
    );
    assert_has(
        &me["by_tool"]["claude"],
        obj! {
            "current_usd" => 8.0, "weeks_usd" => 16.0, "average_usd" => 1.4, "average_day_usd" => 0.3448, "days_usd" => 15.0,
            "today_usd" => 5.0, "weeks_cache_hit" => 0.0, "days_cache_hit" => 0.0,
        },
        "me.by_tool 里 Claude 的那一份",
    );
    assert_eq!(
        list![me["days"].list().len(), &back(&me["days"], 2)["usd"], &last(&me["days"])["usd"], &last(&me["days"])["date"]],
        list![30, 4.0, 5.0, "2026-11-13"],
        "11 月 12 日只有 Codex 的 4（bob-mini 的、认不出的 0.5 不算）"
    );
    assert_eq!(col(&me["days"], "start_epoch"), col(&t["days"], "start_epoch"));
    let u = &t["unattributed"];
    assert_eq!(
        pick(u, &["days_usd", "requests", "why", "claude_code", "claude_code_old"]),
        obj! { "days_usd" => 0.5, "requests" => 1, "why" => list![], "claude_code" => Value::Null, "claude_code_old" => false },
        "认不出是谁的：这台设备最近 30 天的"
    );
    let o = &u["cost"];
    assert_eq!(
        list![
            &o["summary"]["weeks_usd"],
            &o["summary"]["days_usd"],
            &o["since_epoch"],
            col(&o["devices"], "name"),
            o["weeks"].list().len(),
        ],
        list![100.5, 0.5, at_f(2026, 9, 1, 1), list!["alice-mbp"], 13],
        "所有设备的（这里只有这台设备的）：按日历周、按天，和账号的一样的样子"
    );
    assert!(o["weeks"].list().iter().all(|w| w["basis"] == v("calendar")), "没有额度窗口：按日历周");
    assert_eq!(
        u["unsynced"],
        list![obj! { "id" => BOB, "name" => "bob-mini" }, obj! { "id" => "SHA256:carol", "name" => "carol-air" }],
        "设备菜单里的别的设备都还没传认不出是哪个账号的那一份"
    );
    assert_eq!(
        list![&u["counted"], &t["removed"]],
        list![false, list![]],
        "认不出的不算进合计（3.9.8～3.9.12 算了）；这台设备记下的身份都是账号表里的账号的：没有不在账号表里的"
    );
    assert_has(
        &devs[0]["diag"],
        obj! { "cca" => Value::Null, "claude_code" => Value::Null, "claude_code_old" => false, "why" => list![] },
        "这台设备总有诊断（没有 local.json 的 diag 时是空的）",
    );
    assert_eq!(devs[1]["diag"], Value::Null, "旧版 cca 的设备没有诊断");
    assert_eq!(t["scan"]["state"], v("ready"));
    let quota = obj! { "weeks" => list![obj! { "start_epoch" => NOW - 2.0 * DAY, "end_epoch" => NOW + 5.0 * DAY }] };
    let q = fx.view().account("claude", "alice@example.com", quota, Given::Team);
    assert_eq!(
        list![&last(&q["weeks"])["basis"], &last(&q["weeks"])["start_epoch"], &q["summary"]["current_usd"]],
        list!["quota", NOW - 2.0 * DAY, 7.0],
        "有额度窗口时，这一周按额度窗口算（周三 12:00 起：carol-air 周三 10 点的不算）"
    );
}

/// cost_total.devices：按设备分开加起来（App 的设备菜单）。这台设备在最前，别的设备按 id 归到一起、在哪个账号里用过才算，
/// 按最近 30 天的多少排；每台的几项和 me 一样（30 天每天、按工具分开），各台加起来是顶层的
fn by_device(t: &mut Ctx) {
    let mut fx = View::new(t);
    let mut cv = fx.view();
    let a = cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    assert_eq!(
        cols(&a["devices"], &["name", "used"]),
        list![list!["alice-mbp", true], list!["bob-mini", true], list!["carol-air", true]],
        "账号里的设备：用过这个账号"
    );
    cv.account("codex", "alice@example.com", Value::Null, Given::Team);
    let t = cv.total(&["claude", "codex"]);
    let devs = &t["devices"];
    assert_eq!(
        cols(devs, &["id", "name", "me", "revoked", "stale"]),
        list![
            list![DV, "alice-mbp", true, false, false],
            list![BOB, "bob-mini", false, false, false],
            list!["SHA256:carol", "carol-air", false, false, true],
        ],
        "这台设备在最前，别的按 30 天的多少排；两天没同步的标出来"
    );
    let set = |d: &Value, skip: &[&str]| -> std::collections::BTreeSet<String> {
        keys(d).into_iter().filter(|k| !skip.contains(k)).map(str::to_string).collect()
    };
    assert_eq!(set(&devs[0], &["id", "name", "me", "revoked", "stale"]), set(&t["me"], &[]), "每台多的就是这几项，别的和 me 一样");
    let same = ["current_usd", "weeks_usd", "average_usd", "average_day_usd", "days_usd", "today_usd", "days", "by_tool"];
    assert_eq!(pick(&devs[0], &same), pick(&t["me"], &same), "这台设备的就是 me");
    let b = &devs[1];
    assert_eq!(
        list![&b["weeks_usd"], &b["days_usd"], &b["current_usd"], &b["average_usd"], &b["by_tool"]["claude"]["days_usd"]],
        list![3.0, 3.0, 2.0, 0.2, 3.0],
        "bob-mini：现在的 key 的 2 + 以前那把 key 的 1（之后的 9 不重复计）；平均按账号的那 5 周"
    );
    assert_has(
        &b["by_tool"]["codex"],
        obj! {
            "current_usd" => 0.0, "weeks_usd" => 0.0, "average_usd" => Value::Null, "average_day_usd" => Value::Null,
            "days_usd" => 0.0, "today_usd" => 0.0, "weeks_cache_hit" => Value::Null, "days_cache_hit" => Value::Null,
        },
        "没用过 Codex：都是 0、没有平均，没有输入也就没有缓存命中率",
    );
    assert_eq!(
        list![b["days"].list().len(), &back(&b["days"], 2)["usd"], col(&b["days"], "start_epoch")],
        list![30, 2.0, col(&t["days"], "start_epoch")]
    );
    for k in ["weeks_usd", "days_usd", "current_usd", "today_usd", "average_usd"] {
        // d[k] or 0：没有平均的（null）当 0
        let sum: f64 = devs.list().iter().map(|d| if truthy(&d[k]) { d[k].f64() } else { 0.0 }).sum();
        assert_almost(sum, t[k].f64(), 4, &format!("各台设备的 {k} 加起来是顶层的"));
    }
    for n in 0..30 {
        let sum: f64 = devs.list().iter().map(|d| d["days"][n]["usd"].f64()).sum();
        assert_almost(sum, t["days"][n]["usd"].f64(), 4, &format!("第 {n} 天"));
    }
    // 移除了的、又没有别的设备是同一台机器、同一个名字（只剩移除前同步来的）：3.6.5 及以前单独列一台、标着撤销了，现在不列、不算
    let dave = obj! {
        "h" => obj! { at(2026, 11, 2, 10) => row1(6.0) }, "um" => list![], "at" => NOW - 20.0 * DAY, "name" => "dave-mini",
        "revoked" => true, "tag" => "t9",
    };
    fx.slot().insert("SHA256:dave-old", dave);
    fx.write();
    let mut cv = fx.view();
    cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    let t = cv.total(&["claude"]);
    assert_eq!(
        cols(&t["devices"], &["name", "revoked", "stale", "days_usd"]),
        list![list!["alice-mbp", false, false, 15.0], list!["bob-mini", false, false, 3.0], list!["carol-air", false, true, 1.0],],
        "这台设备的不含它认不出账号的 0.5（3.9.13 起）"
    );
    assert_eq!(t["days_usd"], v(19.0), "合计里也没有移除了的");
    // 不在 Team 里：只有这台设备；没有 device_id（还没同步过路由器、也没别处生成过）时 id 是 local
    let mut lo = fx.view_with(obj! { "cost" => true }, Value::Null);
    lo.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    assert_eq!(cols(&lo.total(&["claude"])["devices"], &["id", "me", "days_usd"]), list![list!["local", true, 15.0]]);
}

/// 别的设备传来的 dv（那台机器的 device_id）：id 用它，同一台机器的几份（换过 key、改过名字）按它并成一台；这台机器自己以前传的
/// （换过 key：服务器还留着以前那份的）并进这台，只用这台有数据以前的小时；dv 不对的不认（id 照旧是指纹）
fn machine_id(t: &mut Ctx) {
    let mut fx = View::new(t);
    put(fx.entry("SHA256:bob-old"), "name", "bob-renamed"); // 名字改过：按机器认，不靠名字
    let me_old = obj! {
        "h" => obj! { at(2026, 9, 20, 10) => row1(4.0), at(2026, 11, 13, 9) => row(5.0, 2, 0) }, "um" => list![],
        "at" => NOW - 50.0 * DAY, "name" => "old-name", "tag" => "t6", "dv" => DV,
    };
    fx.slot().insert("SHA256:me-old", me_old);
    put(fx.entry("SHA256:carol"), "dv", "NOT-HEX");
    fx.write();
    let a = fx.view().account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    let devs = &a["devices"];
    assert_eq!(
        cols(devs, &["id", "name", "revoked"]),
        list![list![DV, "alice-mbp", false], list![BOB, "bob-mini", false], list!["SHA256:carol", "carol-air", false]]
    );
    assert_eq!(
        list![&devs[0]["summary"]["weeks_usd"], &devs[1]["summary"]["weeks_usd"], &a["summary"]["weeks_usd"]],
        list![20.0, 3.0, 24.0],
        "这台机器以前传的：只用这台有数据（10 月 1 日）以前的 4（11 月 13 日的 5 不重复计）；bob-mini 照旧是 2 + 以前那把 key 的 1"
    );
    put(fx.entry("SHA256:me-old"), "revoked", true);
    fx.write();
    let a = fx.view().account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    assert_eq!(
        list![&a["devices"][0]["summary"]["weeks_usd"], &a["summary"]["weeks_usd"]],
        list![16.0, 20.0],
        "移除了的那份（标着 revoked）不并进来"
    );
}

/// 同一台机器在两个账号里的指纹不一样（换过密钥；在两个 Team 里也是各用各的密钥）、dv 一样：设备菜单里是一台，两个账号的加在一起。
/// （_cost-view 一次只看一个 Team：两个 Team 的各算各的、按 dv 并成一台，走的是同一段）
fn machine_across_accounts(t: &mut Ctx) {
    let mut fx = View::new(t);
    let bob_new = obj! {
        "h" => obj! { at(2026, 11, 12, 12) => row1(6.0) }, "um" => list![], "at" => NOW - 600.0, "name" => "bob-mini",
        "tag" => "t9", "dv" => BOB,
    };
    obj_at(&mut fx.remote, &["acc"]).insert("claude:bob@example.com", obj! { "SHA256:bob-new" => bob_new });
    fx.write();
    let mut cv = fx.view();
    let mine = cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    let theirs = cv.account("claude", "bob(bob@example.com)", Value::Null, Given::Id(&TID));
    let usd = |a: &Value, dv: &str| -> Vec<Value> {
        a["devices"].list().iter().filter(|d| d["id"] == v(dv)).map(|d| d["summary"]["days_usd"].clone()).collect()
    };
    assert_eq!(
        (usd(&mine, BOB), usd(&theirs, BOB)),
        (vec![v(3.0)], vec![v(6.0)]),
        "各账号里是那台机器各自传的（alice 的还带着它以前那把 key 的 1）"
    );
    let t = cv.total(&["claude"]);
    assert_eq!(
        cols(&t["devices"], &["id", "name"]),
        list![list![DV, "alice-mbp"], list![BOB, "bob-mini"], list!["SHA256:carol", "carol-air"]],
        "按机器归成一台"
    );
    assert_eq!(t["devices"][1]["days_usd"], v(9.0), "两个账号加起来");
}

fn me_without_records(t: &mut Ctx) {
    let mut fx = View::new(t);
    obj_at(&mut fx.local, &["acc"]).insert(claude(U1), obj! {});
    fx.write();
    let mut cv = fx.view();
    let a = cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    assert_eq!(
        cols(&a["devices"], &["name", "me"]),
        list![list!["bob-mini", false], list!["carol-air", false]],
        "这台设备没有这个账号的记录：不列这台设备，别的设备的照样有"
    );
    cv.account("codex", "alice@example.com", Value::Null, Given::Team);
    let t = cv.total(&["claude", "codex"]);
    let mine = &t["me"]["by_tool"]["claude"];
    assert_eq!(
        list![&t["days_usd"], &t["me"]["days_usd"], &mine["days_usd"], &mine["average_usd"]],
        list![8.0, 4.0, 0.0, Value::Null],
        "me 里没有这个账号（金额是 0、没有平均），只有 Codex 的 4"
    );
    let rows: Vec<Value> =
        t["devices"].list().iter().map(|d| list![&d["name"], &d["days_usd"], &d["by_tool"]["claude"]["days_usd"]]).collect();
    assert_eq!(
        rows,
        [list!["alice-mbp", 4.0, 0.0], list!["bob-mini", 3.0, 3.0], list!["carol-air", 1.0, 1.0]],
        "设备菜单：这台设备只在 Codex 里用过"
    );
    obj_at(&mut fx.local, &["acc"]).insert(codex(U3), obj! {});
    fx.write();
    let mut cv = fx.view();
    cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    cv.account("codex", "alice@example.com", Value::Null, Given::Team);
    let me = cv.total(&["claude", "codex"])["devices"][0].clone();
    assert_eq!(
        list![&me["name"], &me["me"], &me["days_usd"], &me["average_usd"], me["days"].list().len()],
        list!["alice-mbp", true, 0.0, Value::Null, 30],
        "这台设备哪个账号都没用过：照样列在最前（数字是 0）"
    );
}

/// `list({d['name']: d for d in devices})`：各台设备的名字（重名的只算一次，位置是头一次出现的地方）
fn names(devices: &Value) -> Value {
    let mut out: Vec<Value> = Vec::new();
    for d in devices.list() {
        if !out.contains(&d["name"]) {
            out.push(d["name"].clone());
        }
    }
    Value::List(out)
}

/// `[(m['model'], m[part]['usd'], m[part]['requests'], m[part]['unpriced_requests']) for m in ms]`
fn by_model(ms: &Value, part: &str) -> Value {
    let one = |m: &Value| list![&m["model"], &m[part]["usd"], &m[part]["requests"], &m[part]["unpriced_requests"]];
    Value::List(ms.list().iter().map(one).collect())
}

/// `sum(m[part]['usd'] for m in ms)`
fn model_usd(ms: &Value, part: &str) -> f64 {
    ms.list().iter().map(|m| m[part]["usd"].f64()).sum()
}

/// `os.uname().nodename.split('.')[0]`：这台机器的名字（第一个点以前的）
fn nodename() -> String {
    // SAFETY: utsname 里全是定长的字节数组，全 0 是合法的值；uname 只往给它的这一个里写
    let mut u: libc::utsname = unsafe { std::mem::zeroed() };
    // SAFETY: 同上；u 在这次调用里一直有效
    assert_eq!(unsafe { libc::uname(&mut u) }, 0, "uname：{}", std::io::Error::last_os_error());
    // SAFETY: uname 成功以后 nodename 是以 NUL 结尾的串，在 u 里面
    let name = unsafe { CStr::from_ptr(u.nodename.as_ptr()) }.to_string_lossy().into_owned();
    name.split('.').next().unwrap_or_default().to_string()
}

/// `int(time.mktime(time.strptime(text, format)))`：照 format 读出本地时间（整串都要读完），换成 1970 年以来的秒
fn strptime_secs(text: &str, format: &CStr) -> i64 {
    let text = CString::new(text).expect("时间里没有 NUL");
    // SAFETY: tm 全 0 是合法的值
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: 两个串都以 NUL 结尾、这次调用里一直有效；strptime 只往 tm 里写，返回的指针指在 text 里面
    let end = unsafe { libc::strptime(text.as_ptr(), format.as_ptr(), &mut tm) };
    // SAFETY: end 不是空的时候指着 text 里没读的头一个字节（最远是结尾的 NUL）
    assert!(!end.is_null() && unsafe { *end } == 0, "照 {format:?} 读不出时间：{text:?}");
    tm.tm_isdst = -1; // 夏令时由 mktime 自己定（time.strptime 给的也是 -1）
                      // SAFETY: mktime 只读写这一个 tm
    unsafe { libc::mktime(&mut tm) as i64 }
}

/// 诊断：这台设备的（local.json 的 diag、cca 的版本）、别的设备传来的（dg）。只列有这个账号的数据的设备：最近有回复认不出账号、
/// 这个账号却没有数据的设备不列（3.7.5 起；以前金额是 0 也列出来）
fn diag(t: &mut Ctx) {
    let mut fx = View::new(t);
    let recent = obj! { "code" => "old_claude_code", "last_epoch" => NOW - DAY, "claude_code" => "2.1.316" };
    let local_why = list![&recent, obj! { "code" => "claude_app", "last_epoch" => NOW - 40.0 * DAY }];
    put(&mut fx.local, "diag", obj! { "claude_code" => "2.1.330", "why" => local_why });
    let why = |age: f64, code: &str| obj! { "code" => code, "last_epoch" => day_of(NOW - age), "claude_code" => "2.1.316" };
    let old = "old_claude_code";
    put(fx.entry("SHA256:bob"), "dg", obj! { "cca" => "3.6.0", "claude_code" => "2.1.316", "why" => list![why(2.0 * DAY, old)] });
    let erin = obj! {
        "h" => obj! {}, "um" => list![], "at" => NOW - 600.0, "name" => "erin-mini", "tag" => "t5",
        "dg" => obj! { "cca" => "3.6.0", "why" => list![why(DAY, "claude_app")] },
    };
    fx.slot().insert("SHA256:erin", erin);
    let fred = obj! {
        "h" => obj! {}, "um" => list![], "at" => NOW - 600.0, "name" => "fred-mini", "tag" => "t6",
        "dg" => obj! { "why" => list![why(40.0 * DAY, old)] },
    }; // 30 天以前的：不提
    fx.slot().insert("SHA256:fred", fred);
    let gus = obj! { "h" => obj! {}, "um" => list![], "at" => NOW - 600.0, "name" => "gus-mini", "tag" => "t7" };
    fx.slot().insert("SHA256:gus", gus);
    let bad_why = list![obj! { "code" => "Bad Code", "last_epoch" => NOW }, obj! { "code" => "x", "last_epoch" => "y" }];
    let hal = obj! {
        "h" => obj! {}, "um" => list![], "at" => NOW - 600.0, "name" => "hal-mini", "tag" => "t8",
        "dg" => obj! { "cca" => "bad version!", "why" => bad_why },
    };
    fx.slot().insert("SHA256:hal", hal);
    fx.write();
    fx.b.dev.set_env("CCA_VERSION", "3.6.0");
    let mut cv = fx.view();
    let a = cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    let devs = &a["devices"];
    assert_eq!(names(devs), list!["alice-mbp", "bob-mini", "carol-air"], "没有这个账号的数据的不列，最近有回复认不出账号的也不列");
    assert_has(
        &named(devs, "alice-mbp")["diag"],
        obj! { "cca" => "3.6.0", "claude_code" => "2.1.330", "claude_code_old" => false, "why" => list![&recent] },
        "30 天以前的不提",
    );
    assert_has(
        &named(devs, "bob-mini")["diag"],
        obj! { "cca" => "3.6.0", "claude_code" => "2.1.316", "claude_code_old" => true, "why" => list![why(2.0 * DAY, old)] },
        "命令行里还在用旧版的 Claude Code：cca 照旧标出来（App 不显示）",
    );
    assert_eq!(named(devs, "carol-air")["diag"], Value::Null);
    assert_eq!(col(devs, "used"), list![true, true, true], "列出来的都用过这个账号");
    assert_eq!(list![&a["summary"]["days_usd"], &a["since_epoch"]], list![19.0, at_f(2026, 10, 1, 10)], "合计、从哪天有数据照旧");
    let t = cv.total(&["claude"]);
    assert_eq!(col(&t["devices"], "name"), list!["alice-mbp", "bob-mini", "carol-air"], "设备菜单里只有用过这个账号的");
    let u = &t["unattributed"];
    assert_eq!(
        pick(u, &["days_usd", "requests", "why", "claude_code", "claude_code_old"]),
        obj! {
            "days_usd" => 0.5, "requests" => 1, "claude_code" => "2.1.330", "claude_code_old" => false, "why" => list![&recent],
        }
    );
    assert_eq!(u["cost"]["devices"][0]["diag"]["why"], u["why"], "认不出是哪个账号的那一份里，这台设备带着同样的诊断");
    assert!(cv.account("claude", "bob@example.com", Value::Null, Given::Team).is_null(), "整个账号都没有数据：照旧是 None");
    obj_at(&mut fx.local, &["acc"]).insert(claude(U1), obj! {});
    fx.write();
    let a = fx.view().account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    assert!(!col(&a["devices"], "name").list().contains(&v("alice-mbp")), "这台设备没有这个账号的数据：有诊断也不列");
    put(&mut fx.local, "diag", obj! { "why" => "x" });
    fx.write();
    let mut cv = fx.view();
    cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    assert_eq!(cv.total(&["claude"])["unattributed"]["why"], list![], "diag 不对：当没有");
    // sys.platform == 'darwin'：Linux 上没有 Claude App
    let on_mac = |state: &str| if cfg!(target_os = "macos") { v(state) } else { Value::Null };
    assert_eq!(
        cv.total(&["claude"])["unattributed"]["app_hook"],
        on_mac("off"),
        "没开 cca cost hook（Linux 上没有 Claude App：null）"
    );
    let hook = obj! { "type" => "command", "command" => "cca _session-start --desktop; exit 0" };
    let settings = obj! { "hooks" => obj! { "SessionStart" => list![obj! { "hooks" => list![hook] }] } };
    write(fx.dev().home.join(".claude/settings.json"), &settings, None);
    assert_eq!(cv.total(&["claude"])["unattributed"]["app_hook"], on_mac("on"));
}

/// 按模型分的（models）：local.json 的 hm、别的设备传来的 hm；合计减去各个模型的是没有按模型记下的（model 是 null：旧版 cca 的设备、
/// 以前的版本算的）。每一段都带 tokens（账号的、设备的、cost_total 的）；cost_total（所有设备、me、每台设备）按账号加起来
fn models(t: &mut Ctx) {
    let mut fx = View::new(t);
    let hm = obj! {
        at(2026, 11, 3, 10) => obj! { "claude-opus-5-5" => row(7.0, 2, 0), "claude-unknown-1" => row(0.0, 1, 1) },
        at(2026, 11, 10, 10) => obj! { "claude-opus-5-5" => row1(3.0) },
        at(2026, 11, 13, 9) => obj! { "claude-opus-5-5" => row1(4.0), "claude-haiku-5-6" => row1(1.0) },
    };
    put(&mut fx.local, "hm", obj! { claude(U1) => hm });
    put(fx.entry("SHA256:bob"), "hm", obj! { at(2026, 11, 12, 10) => obj! { "claude-opus-5-5" => row1(2.0) } });
    put(fx.entry("SHA256:carol"), "hm", obj! { "x" => obj! {} }); // 坏的：当它没传
    fx.write();
    let mut cv = fx.view();
    let a = cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    let (opus, haiku, unknown) =
        (list!["claude-opus-5-5", 16.0, 5, 0], list!["claude-haiku-5-6", 1.0, 1, 0], list!["claude-unknown-1", 0.0, 1, 1]);
    assert_eq!(
        by_model(&a["models"], "weeks"),
        list![&opus, &haiku, &unknown, list![Value::Null, 3.0, 3, 0]],
        "近 12 周：按金额排；没有按模型记下的（这台设备 10 月 1 日的、bob-mini 以前那把 key 的、carol-air 的）在最后"
    );
    assert_eq!(
        by_model(&a["models"], "days"),
        list![&opus, &haiku, &unknown, list![Value::Null, 2.0, 2, 0]],
        "近 30 天（10 月 1 日的不在里面）"
    );
    assert_almost(model_usd(&a["models"], "weeks"), a["summary"]["weeks_usd"].f64(), 7, "各个模型的近 12 周加起来是合计");
    assert_almost(model_usd(&a["models"], "days"), a["summary"]["days_usd"].f64(), 7, "各个模型的近 30 天加起来是合计");
    assert_has(
        &a["models"][0]["weeks"]["tokens"],
        obj! { "input" => 5000, "output" => 500, "cache_read" => 0, "cache_write" => 0 },
        "账号的带 token",
    );
    let devs = &a["devices"];
    let mine = &named(devs, "alice-mbp")["models"];
    assert_eq!(
        by_model(mine, "weeks"),
        list![
            list!["claude-opus-5-5", 14.0, 4, 0],
            list!["claude-haiku-5-6", 1.0, 1, 0],
            list!["claude-unknown-1", 0.0, 1, 1],
            list![Value::Null, 1.0, 1, 0],
        ]
    );
    assert_eq!(last(&by_model(mine, "days")), &list![Value::Null, 0.0, 0, 0], "近 30 天这台设备的都按模型记下了");
    assert_has(
        &mine[0]["weeks"]["tokens"],
        obj! { "input" => 4000, "output" => 400, "cache_read" => 0, "cache_write" => 0 },
        "设备的也带 token：这台设备的那一份（bob-mini 的 1000 / 100 不在里面）",
    );
    assert_eq!(
        by_model(&named(devs, "bob-mini")["models"], "weeks"),
        list![list!["claude-opus-5-5", 2.0, 1, 0], list![Value::Null, 1.0, 1, 0]],
        "bob-mini：现在的 key 传了按模型分的；以前那把 key 的没有"
    );
    assert_eq!(by_model(&named(devs, "carol-air")["models"], "weeks"), list![list![Value::Null, 1.0, 1, 0]], "hm 不对：当它没传");
    cv.account("codex", "alice@example.com", Value::Null, Given::Team);
    let t = cv.total(&["claude", "codex"]);
    assert_eq!(
        by_model(&t["models"], "weeks"),
        list![&opus, &haiku, &unknown, list![Value::Null, 7.0, 4, 0]],
        "所有账号加起来（Codex 的 4 没有按模型记下；认不出的不算）"
    );
    assert_eq!(
        by_model(&t["me"]["models"], "days"),
        list![
            list!["claude-opus-5-5", 14.0, 4, 0],
            list!["claude-haiku-5-6", 1.0, 1, 0],
            list!["claude-unknown-1", 0.0, 1, 1],
            list![Value::Null, 4.0, 1, 0],
        ],
        "这台设备近 30 天没按模型记下的：Codex 的 4（认不出的 0.5 不算）"
    );
    assert_eq!(t["devices"][0]["models"], t["me"]["models"], "这台设备的就是 me 的");
    assert_eq!(
        by_model(&t["devices"][1]["models"], "weeks"),
        list![list!["claude-opus-5-5", 2.0, 1, 0], list![Value::Null, 1.0, 1, 0]]
    );
    assert_has(
        &t["models"][0]["weeks"]["tokens"],
        obj! { "input" => 5000, "output" => 500, "cache_read" => 0, "cache_write" => 0 },
        "cost_total 的也带 token：各账号加起来（折合金额页按模型列输入、输出）",
    );
    assert_has(
        &t["me"]["models"][0]["days"]["tokens"],
        obj! { "input" => 4000, "output" => 400, "cache_read" => 0, "cache_write" => 0 },
        "me 的是各账号里这台设备的那一份",
    );
    assert_eq!(t["devices"][1]["models"][0]["weeks"]["tokens"]["input"].i64(), 1000, "设备菜单里别的设备的也带");
    // 价格表里还没有的新版本（claude-haiku-5-6）：那一行带 priced_as（按哪个模型的标价估算的）；有自己的标价的、没有公开价格的、
    // 没有按模型记下的没有这一项
    let priced =
        |ms: &Value| -> Vec<Value> { ms.list().iter().map(|m| m.get("priced_as").cloned().unwrap_or(Value::Null)).collect() };
    let want = [Value::Null, Value::from("claude-haiku-5-5"), Value::Null, Value::Null];
    assert_eq!(priced(&a["models"]), want, "账号的");
    assert_eq!(priced(mine), want, "设备的");
    assert_eq!(priced(&t["models"]), want, "cost_total 的");
}

/// 缓存命中率（3.7.6 起，PROTOCOL 2.2 的 weeks_cache_hit、days_cache_hit、models[] 两段的 cache_hit）：缓存读 ÷（没走缓存的输入 + 缓存读 +
/// 缓存写），先把 token 加起来再除（不是把各段、各台设备的比率平均），四位小数；没有输入是 null。账号的、设备的、按模型的、
/// cost_total 的（顶层、按工具、me、设备菜单）、认不出是哪个账号的都有
fn cache_hit_rate(t: &mut Ctx) {
    let mut fx = View::new(t);
    // 这台设备的 alice（Claude）：11 月 13 日输入 100、缓存读 800、缓存写 100（0.8）；10 月 1 日（30 天以前）输入 2700、缓存读 300（0.1）
    let (recent, older) = (rowc(1.0, 100, 800, 100), rowc(1.0, 2700, 300, 0));
    let acc = obj! {
        claude(U1) => obj! { at(2026, 11, 13, 9) => recent.clone(), at(2026, 10, 1, 10) => older.clone() },
        codex(U3) => obj! { at(2026, 11, 12, 8) => row1(4.0) },
    };
    put(&mut fx.local, "acc", acc);
    let hm = obj! { at(2026, 11, 13, 9) => obj! { OPUS => recent }, at(2026, 10, 1, 10) => obj! { OPUS => older } };
    put(&mut fx.local, "hm", obj! { claude(U1) => hm });
    // 别的设备只留 bob-mini：11 月 12 日一次请求，输入全是缓存读（1.0），没有按模型分的
    let bob = obj! {
        "h" => obj! { at(2026, 11, 12, 10) => rowc(2.0, 0, 1000, 0) }, "um" => list![], "at" => NOW - 600.0,
        "name" => "bob-mini", "tag" => "t1", "dv" => BOB,
    };
    obj_at(&mut fx.remote, &["acc"]).insert(ALICE, obj! { "SHA256:bob" => bob });
    fx.write();
    let mut cv = fx.view();
    let a = cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    let hits = |s: &Value| list![&s["weeks_cache_hit"], &s["days_cache_hit"]];
    assert_eq!(
        hits(&a["summary"]),
        list![0.42, 0.9],
        "近 12 周 (1100 + 1000) / 5000，不是两台设备的比率平均；近 30 天 (800 + 1000) / 2000"
    );
    assert_eq!(hits(&named(&a["devices"], "alice-mbp")["summary"]), list![0.275, 0.8], "这台设备：1100 / 4000；800 / 1000");
    assert_eq!(hits(&named(&a["devices"], "bob-mini")["summary"]), list![1.0, 1.0]);
    let mhit = |ms: &Value, part: &str| -> Value {
        Value::List(ms.list().iter().map(|m| list![&m["model"], &m[part]["cache_hit"]]).collect())
    };
    assert_eq!(
        mhit(&a["models"], "weeks"),
        list![list![OPUS, 0.275], list![Value::Null, 1.0]],
        "按模型的也有（bob-mini 的没有按模型记下）"
    );
    assert_eq!(mhit(&a["models"], "days"), list![list![OPUS, 0.8], list![Value::Null, 1.0]]);
    assert_has(
        &a["models"][0]["weeks"]["tokens"],
        obj! { "input" => 2800, "output" => 20, "cache_read" => 1100, "cache_write" => 100 },
        "和同一段的 tokens 对得上",
    );
    assert_eq!(mhit(&named(&a["devices"], "alice-mbp")["models"], "days"), list![list![OPUS, 0.8]], "设备的按模型的也有");
    cv.account("codex", "alice@example.com", Value::Null, Given::Team);
    let t = cv.total(&["claude", "codex"]);
    assert_eq!(
        hits(&t),
        list![0.35, 0.6],
        "所有账号的 token 先加起来：2100 / 6000（Codex 的 1000 输入没走缓存；认不出的不算）；1800 / 3000"
    );
    assert_eq!(list![hits(&t["by_tool"]["claude"]), hits(&t["by_tool"]["codex"])], list![list![0.42, 0.9], list![0.0, 0.0]]);
    assert_eq!(hits(&t["me"]), list![0.22, 0.4], "这台设备在各账号里的那一份：1100 / 5000；800 / 2000");
    assert_eq!(hits(&t["devices"][0]), hits(&t["me"]));
    assert_eq!(
        list![&t["devices"][1]["name"], hits(&t["devices"][1]), hits(&t["devices"][1]["by_tool"]["codex"])],
        list!["bob-mini", list![1.0, 1.0], list![Value::Null, Value::Null]],
        "bob-mini 没用过 Codex：没有输入，是 null"
    );
    assert_eq!(
        mhit(&t["models"], "weeks"),
        list![list![OPUS, 0.275], list![Value::Null, 0.5]],
        "没按模型记下的：bob-mini 的 1000 缓存读和 Codex 的 1000 输入并在一起"
    );
    assert_eq!(hits(&t["unattributed"]["cost"]["summary"]), list![0.0, 0.0], "认不出是哪个账号的也有（这台设备的没有缓存）");
}

/// 认不出是哪个账号的（unattributed.cost）：这台设备的，和别的设备经各个 Team 的服务器传来的（remote.json 的 orphan）。同一台机器
/// 经两个 Team 传的按机器认成一台（新的那份以前的小时才用旧的）；只有认不出的用量的设备也进设备菜单（账号的几项都是 0）；
/// 菜单里没传过这一份的设备在 unsynced；合计（cost_total 的几项、me、设备菜单）不含认不出的（3.9.13 起；3.9.8～3.9.12 含过）
fn unattributed_sync(t: &mut Ctx) {
    let mut fx = View::new(t);
    let tid2 = "cd".repeat(16);
    put(&mut fx.local, "om", obj! { at(2026, 11, 12, 1) => obj! { "claude-opus-5-5" => row1(0.5) } });
    let orphan = obj! {
        "SHA256:bob" => obj! {
            "h" => obj! { at(2026, 11, 12, 3) => row1(2.0) },
            "hm" => obj! { at(2026, 11, 12, 3) => obj! { "claude-opus-5-5" => row1(2.0) } }, "um" => list![],
            "at" => NOW - 600.0, "name" => "bob-mini", "tag" => "o1", "dv" => BOB,
            "dg" => obj! { "why" => list![obj! { "code" => "claude_app", "last_epoch" => day_of(NOW - DAY) }] },
        },
        "SHA256:erin" => obj! {
            "h" => obj! { at(2026, 11, 13, 2) => row1(6.0) }, "um" => list!["claude-zzz"], "at" => NOW - 600.0,
            "name" => "erin-mini", "tag" => "o2", "dv" => "e0e0e0e0e0e0e0e0",
        },
        "SHA256:fay" => obj! { "h" => obj! {}, "hm" => obj! {}, "um" => list![], "at" => NOW - 600.0, "name" => "fay-mini", "tag" => "o3" },
    };
    obj_at(&mut fx.remote, &["acc"]).insert("orphan", orphan);
    fx.write();
    // bob-mini 也在另一个 Team 里：经那台服务器传的是同一台机器（dv 一样），旧一些，多一个更早的小时
    let bob2 = obj! {
        "h" => obj! { at(2026, 10, 20, 3) => row1(1.0), at(2026, 11, 12, 3) => row1(2.0) }, "um" => list![], "at" => NOW - 7200.0,
        "name" => "bob-mini", "tag" => "o9", "dv" => BOB,
    };
    let other = obj! { "v" => 1, "acc" => obj! { "orphan" => obj! { "SHA256:bob2" => bob2 } } };
    fsx::write(fx.dev().cca.join("cost").join(format!("team.{tid2}.remote.json")), dumps(&other));
    // c：config.json 里它看的（None：只有这台机器的 device_id）
    let total = |fx: &View, c: Option<Value>| -> Value {
        let teams = list![TID.as_str(), tid2.as_str()];
        let mut cv = fx.view_with(c.unwrap_or_else(|| obj! { "device_id" => DV }), teams);
        cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Id(&TID));
        cv.total(&["claude"])
    };
    let t = total(&fx, None);
    let u = &t["unattributed"];
    let o = &u["cost"];
    let rows: Vec<Value> = o["devices"].list().iter().map(|d| list![&d["name"], &d["summary"]["days_usd"], &d["used"]]).collect();
    assert_eq!(
        rows,
        [list!["alice-mbp", 0.5, true], list!["erin-mini", 6.0, true], list!["bob-mini", 3.0, true]],
        "这台设备在最前，别的按 30 天的多少；bob-mini 两个 Team 的并成一台（10 月 20 日的只在旧的那份里）；没有数据的 fay-mini 不列"
    );
    assert_eq!(
        list![&o["summary"]["days_usd"], &o["summary"]["weeks_usd"], &o["unpriced_models"]],
        list![9.5, 109.5, list!["claude-zzz"]]
    );
    let by: Vec<Value> = o["models"].list().iter().map(|m| list![&m["model"], &m["weeks"]["usd"], &m["days"]["usd"]]).collect();
    assert_eq!(
        by,
        [list!["claude-opus-5-5", 2.5, 2.5], list![Value::Null, 107.0, 7.0]],
        "按模型：这台设备、bob-mini 记下了；9 月 1 日的、erin-mini 的、bob-mini 旧的那份没有"
    );
    assert_eq!(o["devices"][2]["diag"]["why"][0]["code"], v("claude_app"));
    assert_eq!(o["sync"]["state"], v("pending"), "这台设备还没同步过这一份");
    assert_eq!(
        list![&t["days_usd"], &t["by_tool"]["claude"]["days_usd"], &u["counted"]],
        list![19.0, 19.0, false],
        "合计不含认不出的 9.5"
    );
    assert_eq!(
        cols(&t["devices"], &["name", "days_usd"]),
        list![list!["alice-mbp", 15.0], list!["bob-mini", 3.0], list!["carol-air", 1.0], list!["erin-mini", 0.0]],
        "各台设备的不含认不出账号的；只有认不出的用量的 erin-mini 也列出来（几项都是 0，排在后面）：看得到它用了多少"
    );
    let erin = named(&t["devices"], "erin-mini");
    assert_eq!(
        list![&erin["id"], &erin["by_tool"]["claude"]["days_usd"]],
        list!["e0e0e0e0e0e0e0e0", 0.0],
        "erin-mini 没用过账号表里的账号"
    );
    let sum: f64 = t["devices"].list().iter().map(|d| d["days_usd"].f64()).sum();
    assert_almost(sum, t["days_usd"].f64(), 4, "各台设备加起来是合计");
    assert_eq!(u["unsynced"], list![obj! { "id" => "SHA256:carol", "name" => "carol-air" }], "carol-air 还没传这一份（cca 太旧）");
    obj_at(&mut fx.sync, &["acc"]).insert("orphan", obj! { "checked" => NOW - 100.0 });
    let carol =
        obj! { "h" => obj! {}, "hm" => obj! {}, "um" => list![], "at" => NOW - 600.0, "name" => "carol-air", "tag" => "o4" };
    obj_at(&mut fx.remote, &["acc", "orphan"]).insert("SHA256:carol", carol);
    fx.write();
    let t = total(&fx, None);
    assert_eq!(t["unattributed"]["cost"]["sync"]["state"], v("ok"));
    assert_eq!(
        list![&t["unattributed"]["unsynced"], col(&t["unattributed"]["cost"]["devices"], "name")],
        list![list![], list!["alice-mbp", "erin-mini", "bob-mini"]],
        "carol-air 传了空的：算传过；没有认不出的用量，不列"
    );
    let t = total(&fx, Some(obj! { "device_id" => DV, "presence" => false }));
    let o = &t["unattributed"]["cost"];
    assert_eq!(
        list![col(&o["devices"], "name"), &o["sync"]["state"]],
        list![list!["alice-mbp"], "off"],
        "关掉了设备统计：只有这台设备的"
    );
}

/// 不在账号表里的账号（cost_total.removed，3.9.8 起）：这台设备记下的身份里，邮箱不是账号表里这个工具的哪个账号的、是 cca 管过的
/// （local.json 的 managed：统计时在账号表里的；还有收起来的、这台机器上删掉的 Team 给的、经 Team 同步过的；Antigravity 的身份只从
/// cca 记下的运行认出，都算），一个工具并成一份（照 TOOLS 的先后），算进合计（顶层、按工具、me、设备菜单里这台设备的那一项）。不经
/// cca 登录的（managed 里没有）、记不出邮箱的不算（3.9.13 起；3.9.8～3.9.12 算了）。只算启用了的工具；最近 12 周没有用量的不列；
/// 只有这台设备的（按日历周）
fn removed_accounts(t: &mut Ctx) {
    let mut fx = View::new(t);
    let (unknown, direct) = (claude("aaaaaaaa-0000-4000-8000-000000000009"), claude("aaaaaaaa-0000-4000-8000-000000000006"));
    let who = obj! {
        claude(U1) => "alice@example.com", codex(U3) => "alice@example.com",
        // 删掉的 old：两个身份（换过组织）是一个账号，邮箱大小写不一样也是它
        claude(U2) => "Old@Example.com", claude(U5) => "old@example.com",
        // 不经 cca 直接登录的（只在 ~/.claude.json 里登录过）：cca 没管过
        direct.as_str() => "direct@example.com",
        "agy:gone@example.com" => "gone@example.com",
    };
    put(&mut fx.local, "who", who);
    // cost_run 记下的 cca 管过的账号（统计时在账号表里的）：old、Codex 的 alice
    let managed = obj! { "claude:old@example.com" => NOW - 40.0 * DAY, "codex:alice@example.com" => NOW - 40.0 * DAY };
    put(&mut fx.local, "managed", managed);
    let acc = obj_at(&mut fx.local, &["acc"]);
    acc.insert(claude(U2), obj! { at(2026, 11, 12, 6) => row1(2.0) });
    acc.insert(claude(U5), obj! { at(2026, 11, 13, 7) => row1(1.0), at(2026, 10, 1, 10) => row1(4.0) });
    acc.insert(unknown.as_str(), obj! { at(2026, 11, 10, 6) => row1(0.25) }); // 记不出邮箱的（who 里没有）
    acc.insert(direct.as_str(), obj! { at(2026, 11, 12, 9) => row1(50.0) });
    acc.insert(codex(U4), obj! { at(2026, 6, 1, 6) => row1(9.0) }); // 只有 12 周以前的：不算（不列、不算账号数）
    acc.insert("agy:gone@example.com", obj! { at(2026, 11, 12, 6) => row1(3.0) });
    put(&mut fx.local, "hm", obj! { claude(U2) => obj! { at(2026, 11, 12, 6) => obj! { OPUS => row1(2.0) } } });
    let um = obj! { claude(U1) => list!["claude-unknown-1"], claude(U5) => list!["claude-old-1"], direct.as_str() => list!["claude-zzz-1"] };
    put(&mut fx.local, "um", um);
    fx.write();
    let mut cv = fx.view();
    cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    cv.account("codex", "alice@example.com", Value::Null, Given::Team);
    let t = cv.total(&["claude", "codex"]);
    let r = &t["removed"];
    assert_eq!(
        cols(r, &["tool", "emails", "accounts"]),
        list![list!["claude", list!["old@example.com"], 1]],
        "Claude：old 的两个身份算一个账号；不经 cca 登录的 direct、记不出邮箱的不算；Codex 的只有 12 周以前的；Antigravity 没启用"
    );
    let c = &r[0]["cost"];
    let s = &c["summary"];
    assert_eq!(
        list![&s["weeks_usd"], &s["days_usd"], &s["current_usd"], &s["today_usd"], &s["requests"]],
        list![7.0, 3.0, 3.0, 1.0, 3],
        "近 12 周 2 + 1 + 4；近 30 天、本周不含 10 月 1 日的 4"
    );
    assert_eq!(
        list![&c["since_epoch"], col(&c["devices"], "name"), &c["sync"]["state"], &c["unpriced_models"]],
        list![at_f(2026, 10, 1, 10), list!["alice-mbp"], "local_only", list!["claude-old-1"]],
        "只有这台设备的（别的设备不传这一种）；没有标价的模型只有 old 的（direct 的不算）"
    );
    assert!(c["weeks"].list().iter().all(|w| w["basis"] == v("calendar")), "没有额度窗口：按日历周");
    assert_eq!(by_model(&c["models"], "weeks"), list![list![OPUS, 2.0, 1, 0], list![Value::Null, 5.0, 2, 0]]);
    // 没有它时（account 那个用例）是 15、24、23、5；Claude 的 20、19；me 的 12、20、19
    assert_eq!(
        list![&t["current_usd"], &t["weeks_usd"], &t["days_usd"], &t["today_usd"]],
        list![18.0, 31.0, 26.0, 6.0],
        "合计含不在账号表里、cca 管过的（direct 的 50、记不出邮箱的 0.25 不算）"
    );
    assert_eq!(
        list![&t["by_tool"]["claude"]["weeks_usd"], &t["by_tool"]["claude"]["days_usd"], &t["by_tool"]["codex"]["weeks_usd"]],
        list![27.0, 22.0, 4.0],
        "算在 Claude 里"
    );
    assert_eq!(
        list![&t["me"]["current_usd"], &t["me"]["weeks_usd"], &t["me"]["days_usd"], &t["me"]["by_tool"]["claude"]["days_usd"]],
        list![15.0, 27.0, 22.0, 18.0],
        "这台设备的"
    );
    let same = ["current_usd", "weeks_usd", "days_usd", "today_usd", "days", "by_tool", "models"];
    assert_eq!(pick(&t["devices"][0], &same), pick(&t["me"], &same), "设备菜单里这台设备的就是 me");
    let sum: f64 = t["devices"].list().iter().map(|d| d["weeks_usd"].f64()).sum();
    assert_almost(sum, t["weeks_usd"].f64(), 4, "各台设备加起来是合计");
    assert_eq!(
        by_model(&t["models"], "weeks"),
        list![list![OPUS, 2.0, 1, 0], list![Value::Null, 29.0, 13, 1]],
        "按模型的也含它（账号的都没按模型记下：alice 的 10 次、Codex 的 1 次、old 没按模型记下的 2 次）"
    );
    // 账号表里只有 Claude 的 alice、三种工具都启用了：Codex 的 alice 不在账号表里（各工具分开认）、cca 管过；照 TOOLS 的先后
    let mut cv = fx.view();
    cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    let t = cv.total(&["claude", "codex", "agy"]);
    assert_eq!(
        cols(&t["removed"], &["tool", "emails", "accounts"]),
        list![
            list!["claude", list!["old@example.com"], 1],
            list!["codex", list!["alice@example.com"], 1],
            list!["agy", list!["gone@example.com"], 1],
        ],
        "Antigravity 的身份只从 cca 记下的运行认出：managed 里没有也算"
    );
    assert_eq!(
        list![&t["by_tool"]["codex"]["weeks_usd"], &t["by_tool"]["agy"]["weeks_usd"], &t["weeks_usd"]],
        list![4.0, 3.0, 34.0],
        "Claude 的 alice 20 + 不在账号表里的 7 + 4 + 3"
    );
    // 没记下 Codex 的 alice（只在 ~/.codex 里直接登录过）：不算。收起来的（config.json 里这个工具的 parked）、这台机器上删掉的
    // Team 给的（policy_skip）：没记下也算
    put(&mut fx.local, "managed", obj! { "claude:old@example.com" => NOW - 40.0 * DAY });
    fx.write();
    let tools = |c: Value| -> Value {
        let mut cv = fx.view_with(c, v(TID.as_str()));
        cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
        col(&cv.total(&["claude", "codex", "agy"])["removed"], "tool")
    };
    assert_eq!(tools(obj! { "device_id" => DV }), list!["claude", "agy"], "不经 cca 登录的不算");
    let parked = obj! { "key" => "a(Alice@Example.com)", "node" => "US-A" };
    let parked = obj! { "device_id" => DV, "codex" => obj! { "parked" => obj! { "a-alice" => parked } } };
    assert_eq!(tools(parked), list!["claude", "codex", "agy"], "收起来的");
    let skipped = obj! { "device_id" => DV, "codex" => obj! { "policy_skip" => list!["alice@example.com"] } };
    assert_eq!(tools(skipped), list!["claude", "codex", "agy"], "这台机器上删掉的 Team 给的");
    // 关掉了折合金额、账号表里一个官方账号都没有：照旧没有 cost_total
    assert!(fx.view().total(&["claude", "codex", "agy"]).is_null(), "没有账号：null");
}

/// 以前经 Team 同步过、现在不在账号表里的账号（cca 接入过的：cost_former 一直在取；sync.json、remote.json 里有它就算 cca 管过的，
/// local.json 的 managed 里没有也算）：别的设备经服务器传来的（remote.json 里还有它）也算进不在账号表里的账号，和这台设备的同一个邮箱的
/// 身份算一个账号；算进合计、按工具、设备菜单里那几台设备；这台设备的 me 只多它自己的那一份。账号表里列着的（alice）、最近 12 周哪台
/// 设备都没有请求的不算；关掉了设备统计时只有这台设备的。给手机的那一份（each）：这台设备的、别的设备的各一份，经哪个 Team 同步过（hub：
/// 手机照那个 Team 的盐算账号摘要）
fn removed_former(t: &mut Ctx) {
    let mut fx = View::new(t);
    let base = {
        fx.write();
        let mut cv = fx.view();
        cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
        cv.account("codex", "alice@example.com", Value::Null, Given::Team);
        cv.total(&["claude", "codex"])
    };
    put(
        &mut fx.local,
        "who",
        obj! { claude(U1) => "alice@example.com", codex(U3) => "alice@example.com", claude(U2) => "old@example.com" },
    );
    obj_at(&mut fx.local, &["acc"]).insert(claude(U2), obj! { at(2026, 11, 12, 6) => row1(2.0) });
    let old = obj! {
        // bob-mini 换过密钥：同一台机器的两份照账号的规矩并成一台（旧的只算新的有数据以前的小时）
        "SHA256:bob" => obj! {
            "h" => obj! { at(2026, 11, 12, 10) => row1(4.0) },
            "hm" => obj! { at(2026, 11, 12, 10) => obj! { OPUS => row1(4.0) } }, "um" => list![],
            "at" => NOW - 600.0, "name" => "bob-mini", "tag" => "f1", "dv" => BOB,
        },
        "SHA256:bob-old" => obj! {
            "h" => obj! { at(2026, 10, 20, 10) => row1(0.5), at(2026, 11, 12, 11) => row1(9.0) }, "um" => list![],
            "at" => NOW - 30.0 * DAY, "name" => "bob-mini", "tag" => "f2", "dv" => BOB,
        },
        "SHA256:carol" => obj! {
            "h" => obj! { at(2026, 11, 11, 10) => row1(1.5), at(2026, 6, 1, 10) => row1(50.0) }, "um" => list![],
            "at" => NOW - 3.0 * DAY, "name" => "carol-air", "tag" => "f3",
        },
        "SHA256:gone" => obj! {
            "h" => obj! { at(2026, 11, 13, 8) => row1(8.0) }, "um" => list![], "at" => NOW - 3600.0, "name" => "gone-mini",
            "revoked" => true, "tag" => "f4", "dv" => "d0d0d0d0d0d0d0d0",
        },
    };
    // quiet：只有 12 周以前的；codex 的 dan：这台设备没用过、Codex 没启用以外照样算（启用了的工具）
    let quiet = obj! {
        "SHA256:carol" => obj! { "h" => obj! { at(2026, 6, 1, 10) => row1(7.0) }, "um" => list![], "at" => NOW - DAY, "name" => "carol-air", "tag" => "q1" },
    };
    let dan = obj! {
        "SHA256:carol" => obj! { "h" => obj! { at(2026, 11, 13, 9) => row1(0.75) }, "um" => list![], "at" => NOW - DAY, "name" => "carol-air", "tag" => "d1" },
    };
    let acc = obj_at(&mut fx.remote, &["acc"]);
    acc.insert("claude:old@example.com", old);
    acc.insert("claude:quiet@example.com", quiet);
    acc.insert("codex:dan@example.com", dan);
    fx.write();
    let view = |fx: &View, c: Value, each: bool| -> Value {
        let mut cv = fx.view_with(c, v(TID.as_str()));
        cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
        cv.account("codex", "alice@example.com", Value::Null, Given::Team);
        cv.ask(&obj! { "tools" => list!["claude", "codex"], "each" => each })["total"].clone()
    };
    let t = view(&fx, obj! { "device_id" => DV }, false);
    let r = &t["removed"];
    assert_eq!(
        cols(r, &["tool", "emails", "accounts"]),
        list![list!["claude", list!["old@example.com"], 1], list!["codex", list!["dan@example.com"], 1]],
        "old：这台设备的身份和别的设备传来的算一个账号；alice 列着、quiet 只有 12 周以前的：不算；dan 只有别的设备用过"
    );
    let c = &r[0]["cost"];
    assert_eq!(
        cols(&c["devices"], &["name", "me"]),
        list![list!["alice-mbp", true], list!["bob-mini", false], list!["carol-air", false]],
        "这台设备在最前，别的按 30 天的多少；从 Team 里移除了的 gone-mini 不算"
    );
    assert_eq!(
        list![&c["summary"]["weeks_usd"], &c["summary"]["days_usd"], &c["summary"]["requests"]],
        list![8.0, 8.0, 4],
        "2 + 4 + 1.5 + bob-mini 旧的那份 10 月 20 日的 0.5；6 月 1 日的、11 月 12 日 11 点（新的那份有数据以后）的不算"
    );
    assert_eq!(by_model(&c["models"], "weeks"), list![list![OPUS, 4.0, 1, 0], list![Value::Null, 4.0, 3, 0]]);
    assert_almost(t["weeks_usd"].f64() - base["weeks_usd"].f64(), 8.75, 4, "合计多了 old 的 8 和 dan 的 0.75");
    assert_almost(t["me"]["weeks_usd"].f64() - base["me"]["weeks_usd"].f64(), 2.0, 4, "这台设备的只多它自己用 old 的那一份");
    let tool = |t: &Value, name: &str| t["by_tool"][name]["weeks_usd"].f64();
    assert_almost(tool(&t, "claude") - tool(&base, "claude"), 8.0, 4, "算在 Claude 里");
    assert_almost(tool(&t, "codex") - tool(&base, "codex"), 0.75, 4, "dan 算在 Codex 里");
    let dev = |t: &Value, name: &str| named(&t["devices"], name)["weeks_usd"].f64();
    assert_almost(dev(&t, "bob-mini") - dev(&base, "bob-mini"), 4.5, 4, "设备菜单里 bob-mini 多了它用 old 的那一份");
    assert_almost(dev(&t, "carol-air") - dev(&base, "carol-air"), 2.25, 4, "carol-air 多了 old 的 1.5 和 dan 的 0.75");
    let sum: f64 = t["devices"].list().iter().map(|d| d["weeks_usd"].f64()).sum();
    assert_almost(sum, t["weeks_usd"].f64(), 4, "各台设备加起来是合计");
    // 给手机的那一份：这台设备的（mine）、按账号分开的（each：这台设备的 cost、别的设备的 others）
    let t = view(&fx, obj! { "device_id" => DV }, true);
    let r = &t["removed"][0];
    assert_eq!(r["mine"]["summary"]["weeks_usd"], v(2.0), "只有这台设备的");
    let each = &r["each"][0];
    assert_eq!(
        list![&each["email"], &each["accounts"], &each["hub"], &each["cost"]["summary"]["weeks_usd"]],
        list!["old@example.com", 1, TID.as_str(), 2.0],
        "经哪个 Team 同步过：Team 的编号"
    );
    let others: Vec<Value> = each["others"]
        .list()
        .iter()
        .map(|o| list![&o["id"], &o["name"], &o["stale"], &o["cost"]["summary"]["weeks_usd"]])
        .collect();
    assert_eq!(
        others,
        [list![BOB, "bob-mini", false, 4.5], list!["SHA256:carol", "carol-air", true, 1.5]],
        "别的设备各一份（设备的 id 照 cost_total.devices；carol-air 很久没同步了）"
    );
    let dan = &t["removed"][1]["each"][0];
    assert_eq!(
        list![&t["removed"][1]["mine"], &dan["cost"], col(&dan["others"], "name"), &dan["hub"]],
        list![Value::Null, Value::Null, list!["carol-air"], TID.as_str()],
        "dan 这台设备没用过：没有它的那一份"
    );
    // 关掉了设备统计：只有这台设备的
    let t = view(&fx, obj! { "device_id" => DV, "presence" => false }, false);
    assert_eq!(
        list![cols(&t["removed"], &["tool", "accounts"]), col(&t["removed"][0]["cost"]["devices"], "name")],
        list![list![list!["claude", 1]], list!["alice-mbp"]]
    );
}

/// 给手机拆开的那几份（each：每个账号这台设备的、别的设备的各一份；mine：只有这台设备的那一份）照整组的起点算平均（3.9.14 起）：
/// 各份的平均每周、平均每天加起来就是整组的（cost_total 加的是整组的）、这台设备的几份加起来是整组里这台设备的那一份。以前各份从
/// 自己第一次有记录算起，除的周数、天数各不一样，手机上加起来和电脑上的对不上（这里会是 0.67 + 6 = 6.67，不是 4.17）
fn removed_parts_average(t: &mut Ctx) {
    let mut fx = View::new(t);
    let who = obj! {
        claude(U1) => "alice@example.com", codex(U3) => "alice@example.com", claude(U2) => "old@example.com", claude(U5) => "new@example.com",
    };
    put(&mut fx.local, "who", who);
    put(
        &mut fx.local,
        "managed",
        obj! { "claude:old@example.com" => NOW - 60.0 * DAY, "claude:new@example.com" => NOW - 30.0 * DAY },
    );
    let acc = obj_at(&mut fx.local, &["acc"]);
    // old 从 10 月 15 日起（整组最早的），new 从 10 月 27 日起：各自起算的话 old 平均三周，new 只平均 11 月 2 日那一周
    acc.insert(claude(U2), obj! { at(2026, 10, 15, 10) => row1(4.0), at(2026, 11, 3, 10) => row1(2.0) });
    acc.insert(claude(U5), obj! { at(2026, 10, 27, 10) => row1(3.0), at(2026, 11, 2, 10) => row1(6.0) });
    // bob-mini 用 new 的那一份 11 月 5 日才开始：自己起算的话一周都没过完、没有平均
    let bob = obj! {
        "h" => obj! { at(2026, 11, 5, 10) => row1(1.5) }, "um" => list![], "at" => NOW - 600.0, "name" => "bob-mini", "tag" => "n1", "dv" => BOB,
    };
    obj_at(&mut fx.remote, &["acc"]).insert("claude:new@example.com", obj! { "SHA256:bob" => bob });
    fx.write();
    let mut cv = fx.view();
    cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    let t = cv.ask(&obj! { "tools" => list!["claude"], "each" => true })["total"].clone();
    let r = &t["removed"][0];
    assert_eq!(cols(&t["removed"], &["tool", "emails"]), list![list!["claude", list!["new@example.com", "old@example.com"]]]);
    let (whole, s) = (&r["cost"], &r["cost"]["summary"]);
    // 10 月 15 日那一周开始以后才有记录：不算。10 月 19 日、26 日、11 月 2 日那三周：0、3、2 + 6 + 1.5；那 28 天里 12.5
    assert_eq!(list![&whole["since_epoch"], &s["average_weeks"], &s["average_days"]], list![at_f(2026, 10, 15, 10), 3, 28]);
    assert_almost(s["average_usd"].f64(), 12.5 / 3.0, 4, "整组的平均每周");
    assert_almost(s["average_day_usd"].f64(), 12.5 / 28.0, 4, "整组的平均每天");
    let avg = |c: &Value, k: &str| if c.is_null() { 0.0 } else { c["summary"][k].as_f64().unwrap_or(0.0) };
    let each = r["each"].list();
    let parts: Vec<&Value> = each
        .iter()
        .flat_map(|p| std::iter::once(&p["cost"]).chain(p["others"].list().iter().map(|o| &o["cost"])))
        .filter(|c| !c.is_null())
        .collect();
    assert_eq!(parts.len(), 3, "old、new 在这台设备上的各一份，new 在 bob-mini 上的一份");
    for c in &parts {
        assert_eq!(
            list![&c["since_epoch"], &c["summary"]["average_weeks"], &c["summary"]["average_days"]],
            list![&whole["since_epoch"], 3, 28],
            "各份照整组的起点算"
        );
    }
    for k in ["average_usd", "average_day_usd"] {
        let sum: f64 = parts.iter().map(|c| avg(c, k)).sum();
        assert_almost(sum, s[k].f64(), 3, &format!("各份的 {k} 加起来是整组的"));
        let me = named(&whole["devices"], "alice-mbp")["summary"][k].f64();
        let mine: f64 = each.iter().map(|p| avg(&p["cost"], k)).sum();
        assert_almost(mine, me, 3, &format!("这台设备的几份的 {k} 加起来是整组里这台设备的"));
        assert_almost(avg(&r["mine"], k), me, 3, &format!("只有这台设备的那一份的 {k}"));
    }
    assert_almost(avg(&each[0]["cost"], "average_usd"), 3.0, 4, "new 在这台设备上的：（0 + 3 + 6）÷ 3，不是只除 11 月 2 日那一周");
    assert_almost(avg(&each[0]["others"][0]["cost"], "average_usd"), 0.5, 4, "new 在 bob-mini 上的：1.5 ÷ 3");
    // _gui state 的那一份（不带 each）照旧：整组的
    let mut cv = fx.view();
    cv.account("claude", "alice(alice@example.com)", Value::Null, Given::Team);
    let plain = cv.total(&["claude"]);
    assert_eq!(plain["removed"][0]["cost"], r["cost"], "整组的不变");
    assert!(plain["removed"][0].get("each").is_none(), "不带给手机的那几份");
}

fn sync_states(t: &mut Ctx) {
    let mut fx = View::new(t);
    let (c, k) = ("claude", "alice(alice@example.com)");
    let st = |mut cv: CostView<'_>, given: Given<'_>| -> Value { cv.account(c, k, Value::Null, given)["sync"].clone() };
    let tid = || v(TID.as_str());
    assert_eq!(st(fx.view_with(obj! { "presence" => false }, tid()), Given::Team)["state"], v("off"));
    let mut lo = fx.view_with(obj! { "device_id" => DV }, Value::Null);
    let a = lo.account(c, k, Value::Null, Given::Team);
    assert_eq!(
        list![&a["sync"]["state"], &a["sync"]["hub"], col(&a["devices"], "name"), &a["devices"][0]["id"]],
        list!["local_only", Value::Null, list![nodename()], DV],
        "不在 Team 里：只有这台设备的（不经哪台服务器）"
    );
    assert_eq!(st(fx.view(), Given::Own)["state"], v("local_only"), "这台设备自己的账号（Team 没给的）");
    assert_eq!(st(fx.view(), Given::Id(&"cd".repeat(16)))["state"], v("local_only"), "别的 Team 给的（这台设备用不了它的服务器）");
    // self.sync.update(state='error', error='连不上', at=NOW - 50)
    put(&mut fx.sync, "state", "error");
    put(&mut fx.sync, "error", "连不上");
    put(&mut fx.sync, "at", NOW - 50.0);
    fx.write();
    assert_eq!(
        list![&st(fx.view(), Given::Team)["state"], &st(fx.view(), Given::Team)["message"]],
        list!["error", "连不上"],
        "这个账号上次同步好了以后又出错了"
    );
    put(&mut fx.sync, "at", NOW - 200.0);
    fx.write();
    assert_eq!(st(fx.view(), Given::Team)["state"], v("ok"), "出错是这个账号同步好以前的事");
    let gone = obj_at(&mut fx.sync, &["acc", ALICE]).remove("checked");
    assert!(gone.is_some(), "夹具里本来有 checked"); // del：没有的话是 KeyError
    put(&mut fx.sync, "state", "ok");
    fx.write();
    assert_eq!(st(fx.view(), Given::Team)["state"], v("pending"), "还没同步过");
    assert!(fx.view_with(obj! { "cost" => false }, tid()).total(&["claude"]).is_null(), "关掉了");
    assert!(fx.view().total(&["claude"]).is_null(), "没有官方账号（account 一次都没调）");
}

fn scan_state(t: &mut Ctx) {
    let fx = View::new(t);
    let cost = fx.dev().cca.join("cost");
    unlink(&cost.join("scanned"));
    assert_eq!(fx.view().scan_state(), v("never"));
    let me = i64::from(std::process::id()); // 一个真的进程和它的启动时间（辅助程序也是问 ps，照 C 的写法、按它的时区读）
    let mut ps = Cmd::new("/bin/ps");
    ps.args(["-o", "lstart=", "-p", me.to_string().as_str()]).env("LC_ALL", "C").env("LANG", "C").env("TZ", View::TZ);
    let said = ran(ps.timeout(Duration::from_secs(30)));
    assert_eq!(said.code, 0, "ps 没成：{}", said.err);
    let words: Vec<&str> = said.out.split_whitespace().collect();
    let started = strptime_secs(&words.join(" "), c"%a %b %d %H:%M:%S %Y");
    fsx::write(cost.join("worker.json"), dumps(&obj! { "v" => 1, "pid" => me, "started" => started }));
    assert_eq!(fx.view().scan_state(), v("scanning"));
    fsx::write(cost.join("worker.json"), dumps(&obj! { "v" => 1, "pid" => me, "started" => 1 }));
    assert_eq!(fx.view().scan_state(), v("never"), "进程号被重用了");
}

// ---------------------------------------------------------------- Crypto

/// Crypto 的夹具里那个 Team 的盐（`'ab' * 16`）
static SALT: LazyLock<String> = LazyLock::new(|| "ab".repeat(16));
/// 账号表里邮箱的大小写随人写：账号摘要、密钥都按小写的算
const KEY: &str = "alice(Alice@Example.com)";

/// 这个小时开始的时刻：`int(time.time() // 3600 * 3600)`
fn hour_now() -> i64 {
    (now_secs() / 3600.0).floor() as i64 * 3600
}

/// 照名字编的设备指纹：`'SHA256:' + base64.b64encode(hashlib.sha256(label.encode()).digest()).decode().rstrip('=')`
fn fp_label(label: &str) -> String {
    format!("SHA256:{}", crypto::b64_nopad(&crypto::sha256(label.as_bytes())))
}

/// `[x] * n`
fn times(n: usize, x: i64) -> Value {
    Value::from(vec![x; n])
}

/// 现造一个对象：`{k: v for k, v in pairs}`
fn dict(pairs: impl Iterator<Item = (String, Value)>) -> Value {
    Value::Obj(Obj::from_pairs(pairs.collect()))
}

/// `sorted(d, key=int)`：对象的键照数值从小到大
fn sorted_by_int(d: &Value) -> Vec<String> {
    let mut ks: Vec<String> = keys(d).into_iter().map(str::to_string).collect();
    ks.sort_by_key(|k| k.parse::<i64>().unwrap_or_else(|e| panic!("键 {k:?} 不是整数：{e}")));
    ks
}

/// `random.Random(seed)` 的那一个随机数发生器（MT19937，照 CPython 的 _randommodule.c 和 random.py）：只有 randrange 用到的那几步。
/// 原来的测试用 random.Random(7) 造压缩不了的数字；这里照样算，夹具里的数字和原来是同一串
struct PyRandom {
    mt: [u32; 624],
    index: usize,
}

impl PyRandom {
    /// `random.Random(seed)`，seed 是放得进 32 位的非负整数（init_by_array([seed])）
    fn new(seed: u32) -> PyRandom {
        const N: usize = 624;
        let mut mt = [0u32; N];
        mt[0] = 19650218;
        for i in 1..N {
            mt[i] = 1812433253u32.wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_add(i as u32);
        }
        let key = [seed];
        let (mut i, mut j) = (1, 0);
        for _ in 0..N.max(key.len()) {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1664525)).wrapping_add(key[j]).wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
        }
        for _ in 0..N - 1 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1566083941)).wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
            }
        }
        mt[0] = 0x8000_0000;
        PyRandom { mt, index: N }
    }

    /// 下一个 32 位的字（genrand_uint32）
    fn next_u32(&mut self) -> u32 {
        const N: usize = 624;
        const M: usize = 397;
        if self.index >= N {
            for k in 0..N {
                let y = (self.mt[k] & 0x8000_0000) | (self.mt[(k + 1) % N] & 0x7fff_ffff);
                self.mt[k] = self.mt[(k + M) % N] ^ (y >> 1) ^ if y & 1 == 1 { 0x9908_b0df } else { 0 };
            }
            self.index = 0;
        }
        let mut y = self.mt[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    /// `getrandbits(k)`，32 < k <= 64：先出的那个字是低 32 位，后出的那个去掉低位、放在高处
    fn getrandbits(&mut self, k: u32) -> u64 {
        assert!((33..=64).contains(&k), "只做了 33 到 64 位的");
        let low = u64::from(self.next_u32());
        let high = u64::from(self.next_u32() >> (64 - k));
        low | (high << 32)
    }

    /// `randrange(n)`：取 n 的位数那么多位，不小于 n 的重来
    fn randrange(&mut self, n: u64) -> i64 {
        let k = 64 - n.leading_zeros();
        loop {
            let r = self.getrandbits(k);
            if r < n {
                return r as i64;
            }
        }
    }
}

struct Crypto {
    b: Base,
    /// 这个账号的摘要（原来各个用例开头算的 self.aid：两个用例是同一个）
    aid: String,
    /// 上一次 upload 传上去的认不出是哪个账号的那一份密文
    orphan_blob: Value,
}

impl Crypto {
    fn new(t: &mut Ctx) -> Crypto {
        let b = Base::new(t, Base::TZ);
        Crypto { b, aid: spec::aid_of(&SALT, "claude", "alice@example.com"), orphan_blob: Value::Null }
    }

    /// 在 Team 里（它给 alice 的 Claude 账号）、登录着 alice（身份 U1）的一台设备：直接写好加入了、同步到了配置的样子
    /// （~/.cca/teams/<编号>/，见 cli/src/core/team.rs）；它在 Team 里的密钥是编的（seed 不同指纹就不同），服务器是假的 curl
    fn device(&self, name: &str, seed: u8) -> Home {
        let mut d = Home::new(self.b.root.join(name), Base::TZ);
        write(d.cca.join("accounts.json"), &obj! { KEY => "US-A" }, None);
        let (url, pins) = ("https://192.0.2.10:18443", list![format!("sha256//{}=", "A".repeat(43))]);
        let td = d.cca.join("teams").join(TID.as_str());
        write(d.cca.join("teams/index.json"), &obj! { "v" => 1, "order" => list![TID.as_str()] }, None);
        let team = obj! {
            "v" => 1, "id" => TID.as_str(), "name" => "测试组", "url" => url, "pins" => &pins, "root" => ROOT_PUB.as_str(),
            "role" => "member", "dev" => format!("{seed:016x}"), "device" => name,
        };
        write(td.join("team.json"), &team, None);
        let at = now_secs();
        let doc = obj! {
            "v" => 1, "at" => now_secs(), "name" => "测试组", "salt" => SALT.as_str(), "server" => obj! { "u" => url, "p" => &pins },
            "accounts" => obj! { "claude" => obj! { "alice@example.com" => "US-A" } }, "aliases" => obj! {}, "install_node" => "",
            "nodes" => Value::Null,
        };
        write(td.join("doc.json"), &obj! { "v" => 1, "seq" => 1, "at" => at, "doc" => doc }, None);
        write(td.join("id_ed25519.pub"), &fake_pub(seed), None);
        write(td.join("id_ed25519"), "测试用的占位：签名的是假的 ssh-keygen\n", None);
        let login = obj! { "oauthAccount" => obj! { "accountUuid" => U1, "emailAddress" => "Alice@Example.com" } };
        write(d.cdir(KEY).join(".claude.json"), &login, None);
        d.fake("ssh-keygen", KEYGEN);
        d.fake("curl", CURL);
        d.fp = spec::fp_of(td.join("id_ed25519.pub"));
        self.serve(&d, &[]);
        d
    }

    /// 假服务器手里这个账号各台设备的（rows）；传上来的照收
    fn serve(&self, d: &Home, rows: &[Value]) {
        let get = obj! { "cost" => obj! { self.aid.as_str() => rows.to_vec() }, "missing" => obj! {}, "me_name" => "alice-mbp" };
        write(d.home.join("server/get"), &get, None);
        write(d.home.join("server/put"), &obj! { "cost" => obj! {} }, None);
    }

    /// 这台设备发给服务器的请求（按先后）：假的 curl 一个请求存一个 sent/<第几个>.json
    fn sent(d: &Home) -> Vec<Value> {
        let mut files: Vec<(i64, PathBuf)> = Vec::new();
        // 一个请求都还没发过：目录还没有
        for entry in std::fs::read_dir(d.home.join("sent")).into_iter().flatten() {
            let path = entry.unwrap_or_else(|e| panic!("读不了 sent/：{e}")).path();
            if path.extension().is_some_and(|x| x == "json") {
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
                let n = stem.parse().unwrap_or_else(|e| panic!("sent/ 里的 {} 不是照先后编号的：{e}", path.display()));
                files.push((n, path));
            }
        }
        files.sort_by_key(|(n, _)| *n);
        files.into_iter().map(|(_, path)| fsx::read_json(path)).collect()
    }

    /// 同步一次，返回这次传上去的这个账号的那一份密文（认不出是哪个账号的那一份在 self.orphan_blob）
    fn upload(&mut self, d: &Home) -> Value {
        let before = Crypto::sent(d).len();
        assert_eq!(d.sync(&["--now"])["sync"]["state"], v("ok"));
        let new = Crypto::sent(d).split_off(before);
        let [ask, put] = new.as_slice() else { panic!("这一次该是两个请求（先问、再传）：{new:?}") };
        let orphan = spec::orphan_aid(&SALT);
        let both = list![self.aid.as_str(), orphan.as_str()];
        // 问的最后还有第三方 API 账号的清单（4.0.25 起：没有第三方 API 账号的设备也问，才知道别的设备有哪几个；自己从来没有过就不传）
        let index = spec::index_aid(&SALT);
        let asked = list![self.aid.as_str(), orphan.as_str(), index.as_str()];
        assert_eq!(
            list![&ask["op"], &ask["key"], &ask["get"], &put["key"], iter_of(&put["put"])],
            list!["ledger", d.fp.as_str(), &asked, d.fp.as_str(), &both],
            "先问、再传；设备指纹、账号摘要和文档写的一样；认不出是哪个账号的那一份跟在后面，问的最后是第三方 API 账号的清单"
        );
        self.orphan_blob = put["put"][orphan.as_str()].clone();
        put["put"][self.aid.as_str()].clone()
    }

    /// 这台设备以前统计好的（cost/local.json）：身份 U1 的小时数据（hm：按模型分的）。没有会话记录、没有 scan.json 时统计照它接上
    fn local_rows(d: &Home, rows: &Value, hm: Option<&Value>) {
        let who = claude(U1);
        let doc = obj! {
            "v" => 1, "build" => "x", "who" => obj! { who.as_str() => "alice@example.com" }, "acc" => obj! { who.as_str() => rows },
            "um" => obj! {}, "orphan" => obj! {}, "hm" => obj! { who.as_str() => hm.cloned().unwrap_or_else(|| obj! {}) },
        };
        write(d.cca.join("cost/local.json"), &doc, None);
    }

    /// 3.6.5 及以前的密钥：还带着登录身份
    fn v1(ident: &str) -> spec::Keys {
        spec::derive(spec::COST_V1, &SALT, "claude", "alice@example.com", ident)
    }
}

/// 没登录这个账号的设备：还没升级的设备用以前的密钥封的解不开，记下认证码和 no_v1（问的时候带着认证码：没变就不再取），
/// 自己没用过这个账号也不传自己的那一份。登录以后不带那个认证码（服务器重发），用以前的密钥解开，登录着就传自己的那一份。
/// 解开过的、后来这一轮又没有以前的密钥了（登出了，或者 .claude.json 正写到一半）：先留着，有了以前的密钥再取新的。
/// 没登录、用过（有记录）的照样传自己的那一份
fn old_key_later(t: &mut Ctx) {
    let fx = Crypto::new(t);
    let aid = fx.aid.clone();
    let old = format!("SHA256:{}", "O".repeat(43));
    let hour = (hour_now() - 3600).to_string();
    // 那个小时的一行：金额是 usd（百万分之一美元）、一次请求
    let hours = |usd: i64| obj! { hour.as_str() => list![usd, 1, 0, 0, 0, 0, 0] };
    // 还没升级的那台设备（old-air）的那一行：usd 是 None 时不带密文（服务器看认证码没变）
    let row = |tag: &str, usd: Option<i64>| -> Value {
        let mut r = obj! { "fp" => old.as_str(), "tag" => tag, "name" => "old-air" };
        if let Some(usd) = usd {
            let doc = obj! { "v" => 1, "at" => now_secs(), "h" => hours(usd), "um" => list![] };
            put(&mut r, "blob", spec::cost_seal(&Crypto::v1(U1), &aid, &old, &doc, spec::COST_V1));
        }
        r
    };
    let bob = fx.device("bob-mini", 32);
    let login = |on: bool| {
        let account = obj! { "oauthAccount" => obj! { "accountUuid" => U1, "emailAddress" => "Alice@Example.com" } };
        write(
            bob.cdir(KEY).join(".claude.json"),
            &if on {
                account
            } else {
                obj! {}
            },
            None,
        );
    };
    // 服务器回 rows，同步一次：(这一轮问的时候带着的认证码, 传没传自己的那一份, remote.json 里 old-air 的那一项——没有是 null)
    let sync = |rows: &[Value]| -> (Value, bool, Value) {
        fx.serve(&bob, rows);
        let before = Crypto::sent(&bob).len();
        assert_eq!(bob.sync(&["--now"])["sync"]["state"], v("ok"));
        let sent = Crypto::sent(&bob).split_off(before);
        let have = sent[0]["have"].obj().get(&aid).cloned().unwrap_or_else(|| obj! {});
        let put = sent.iter().any(|r| r.obj().get("put").is_some_and(|p| p.obj().contains_key(&aid)));
        let remote = bob.cost(&format!("{}remote.json", *LANE));
        (have, put, Value::from(remote["acc"][ALICE].obj().get(&old)))
    };
    let stuck = obj! { "tag" => "t1", "name" => "old-air", "no_v1" => true };

    login(false);
    let (_, put, e) = sync(&[row("t1", Some(1000000))]);
    assert_eq!((put, &e), (false, &stuck), "没登录、没用过：只取不传；解不开的记下 no_v1");
    let (have, _, e) = sync(&[row("t1", None)]);
    assert_eq!((have.obj().get(&old), &e), (Some(&v("t1")), &stuck), "还是没有以前的密钥：带着认证码，不再取");
    login(true);
    let (have, put, e) = sync(&[row("t1", Some(1000000))]);
    assert_eq!(
        (have.obj().contains_key(&old), put, &e["h"], e.obj().contains_key("no_v1")),
        (false, true, &hours(1000000), false),
        "登录以后：不带那个认证码，服务器重发，用以前的密钥解开；登录着就传自己的那一份"
    );
    login(false);
    let (have, _, e) = sync(&[row("t2", Some(2000000))]);
    assert_eq!(
        list![have.obj().get(&old), &e["h"], &e["tag"], &e["no_v1"]],
        list!["t1", hours(1000000), "t2", true],
        "这一轮又没有以前的密钥：解开过的先留着"
    );
    let (have, _, e) = sync(&[row("t2", None)]);
    assert_eq!(list![have.obj().get(&old), &e["h"], &e["no_v1"]], list!["t2", hours(1000000), true], "没变就不再取");
    login(true);
    let (have, _, e) = sync(&[row("t2", Some(2000000))]);
    assert_eq!(
        (have.obj().contains_key(&old), &e["h"], e.obj().contains_key("no_v1")),
        (false, &hours(2000000), false),
        "有了以前的密钥再取新的"
    );
    let carol = fx.device("carol-air", 64);
    write(carol.cdir(KEY).join(".claude.json"), &obj! {}, None);
    Crypto::local_rows(&carol, &hours(3000000), None);
    let before = Crypto::sent(&carol).len();
    assert_eq!(carol.sync(&["--now"])["sync"]["state"], v("ok"));
    // sorted(r.get('put', {}))：这个请求传了哪几个账号的
    let put_keys = |r: &Value| -> Vec<String> {
        let mut ks: Vec<String> = r.obj().get("put").map_or(vec![], |p| keys(p).into_iter().map(str::to_string).collect());
        ks.sort();
        ks
    };
    let puts: Vec<Vec<String>> = Crypto::sent(&carol)[before..].iter().map(put_keys).collect();
    let mut both = vec![aid.clone(), spec::orphan_aid(&SALT)];
    both.sort();
    assert_eq!(puts, [vec![], both], "没登录、用过（有记录）：照样传自己的那一份；认不出是哪个账号的那一份（空的）也传");
}

/// 假服务器要回给 bob-mini 的各行（rows），和其中 cca 该认的（want：指纹 → remote.json 里它的那一项）
struct Served {
    rows: Vec<Value>,
    want: Obj,
}

impl Served {
    /// 加一行：名字是 label 的设备传的 blob（fp：不写就是照名字编的指纹）；accept：cca 该从里面认出来的（None：不该认）
    fn row(&mut self, label: &str, blob: Value, fp: Option<&str>, accept: Option<Value>) {
        let f = fp.map_or_else(|| fp_label(label), str::to_string);
        let tag = format!("t-{label}");
        self.rows.push(obj! { "fp" => f.as_str(), "tag" => tag.as_str(), "name" => label, "blob" => blob });
        if let Some(accept) = accept {
            self.want.insert(f, merged(&accept, &obj! { "tag" => tag.as_str(), "name" => label }));
        }
    }
}

fn seal_open(t: &mut Ctx) {
    let mut fx = Crypto::new(t);
    let salt = SALT.as_str();
    let aid = fx.aid.clone();
    let k = spec::team_keys(salt, spec::COST); // 3.6.6 起整个 Team 一把：只由盐派生
    let a = fx.device("alice-mbp", 0);
    let hour = hour_now() - 3600;
    let session = jl(&[owner(U1, "s1"), r(hour + 60, "m1"), reply(hour + 120, "m2", "s1", "claude-x", &[])]);
    write(a.home.join(".claude/projects/-work/s1.jsonl"), &session, None);
    let b = fx.upload(&a);
    let now = now_secs();
    // 和文档写的一样的密钥、认证里带的东西：照文档能解开
    let doc = spec::cost_open(&k, &aid, &a.fp, &b, spec::COST).expect("传上去的这一份照文档解不开");
    let hs = hour.to_string();
    let by_model = obj! { "claude-opus-5-5" => list![6000, 1, 1000, 100, 0, 0, 0], "claude-x" => list![0, 1, 1000, 100, 0, 0, 1] };
    assert_eq!(
        doc,
        obj! {
            "v" => 1, "at" => &doc["at"], "h" => obj! { hs.as_str() => list![6000, 2, 2000, 200, 0, 0, 1] }, "um" => list!["claude-x"],
            "dg" => obj! { "why" => list![] }, "hm" => obj! { hs.as_str() => by_model },
        },
        "按模型分的（hm）加起来就是 h"
    );
    let at = doc["at"].f64();
    assert!(now - 600.0 < at && at <= now, "传的时候的时间：{at}");
    let local = a.cost("local.json");
    let (h, um) = content(&local, "claude", "alice@example.com");
    assert_eq!((&doc["h"], &doc["um"]), (&h, &Value::from(um)), "传的是这台设备统计好的那一份");
    assert_eq!(doc["hm"], local["hm"][claude(U1).as_str()]);
    let oaid = spec::orphan_aid(salt);
    let orphan = spec::cost_open(&k, &oaid, &a.fp, &fx.orphan_blob, spec::COST).expect("认不出是哪个账号的那一份照文档解不开");
    assert_eq!(
        orphan,
        obj! { "v" => 1, "at" => &orphan["at"], "h" => obj! {}, "hm" => obj! {}, "um" => list![], "dg" => obj! { "why" => list![] } },
        "认不出是哪个账号的那一份：同一把密钥、它自己的账号摘要；这台设备没有认不出的，传空的"
    );
    assert!(spec::cost_open(&k, &aid, &a.fp, &fx.orphan_blob, spec::COST).is_none(), "挪不到账号的那一份上");
    let share = spec::derive(spec::KEYSHARE, salt, "claude", "alice@example.com", U1);
    assert!(spec::unseal(spec::COST, &share, &[aid.as_str(), a.fp.as_str()], &b).is_none(), "和共享 API key 的密钥不通");
    assert!(spec::cost_open(&Crypto::v1(U1), &aid, &a.fp, &b, spec::COST_V1).is_none(), "传的是新的：以前的密钥解不开");
    // 原来这里还有一条「服务器收这个形状」：直接调服务器的函数（parse_blob(b, MAX_COST_BLOB) 原样返回 b）。
    // 这一份把辅助程序当黑盒，不调服务器里的函数：那一条不在这里
    assert_eq!(crypto::b64_decode(b["c"].str()).expect("c 不是 base64").len() % 1024, 0);
    let again = fx.upload(&a);
    assert_ne!((&again["n"], &again["c"]), (&b["n"], &b["c"]), "每次的 nonce 不同");
    assert_ne!(again["n"], b["n"]);

    // 另一台设备（bob-mini）从服务器取回来的：alice-mbp 传的、照文档封的都认；认证不过的、内容不对的不认
    let mut s = Served { rows: Vec::new(), want: Obj::new() };
    let mine = obj! {
        "at" => &doc["at"], "h" => &doc["h"], "um" => list!["claude-x"], "dg" => obj! { "why" => list![] }, "hm" => &doc["hm"],
    };
    s.row("alice-mbp", b.clone(), Some(&a.fp), Some(mine));
    // 照文档封一份：密钥、账号摘要、标签都可以换；设备指纹是照名字编的
    let seal_as =
        |name: &str, d: &Value, keys: &spec::Keys, aid: &str, label: &str| spec::cost_seal(keys, aid, &fp_label(name), d, label);
    let seal = |name: &str, d: &Value| seal_as(name, d, &k, &aid, spec::COST);
    let spec_doc =
        obj! { "v" => 1, "at" => now, "h" => obj! { "1794567600" => list![1, 2, 3, 4, 5, 6, 0] }, "um" => list!["claude-x"] };
    // 认出来的样子：这一份里的 at、h、um
    let plain = obj! { "at" => now, "h" => &spec_doc["h"], "um" => list!["claude-x"] };
    s.row("spec", seal("spec", &spec_doc), None, Some(plain.clone())); // 照文档封的 cca 也认
    let (v1_mine, v1_other) = (Crypto::v1(U1), Crypto::v1(U2));
    // 还没升级的设备封的：登录着这个账号就认
    s.row("old", seal_as("old", &spec_doc, &v1_mine, &aid, spec::COST_V1), None, Some(plain.clone()));
    // 以前的密钥、登录身份不对
    s.row("old-other-ident", seal_as("old-other-ident", &spec_doc, &v1_other, &aid, spec::COST_V1), None, None);
    s.row("old-key-new-label", seal_as("old-key-new-label", &spec_doc, &v1_mine, &aid, spec::COST), None, None);
    s.row("new-key-old-label", seal_as("new-key-old-label", &spec_doc, &k, &aid, spec::COST_V1), None, None);
    let other_team = spec::team_keys(&"cd".repeat(16), spec::COST);
    s.row("other-salt", seal_as("other-salt", &spec_doc, &other_team, &aid, spec::COST), None, None); // 别的 Team 的
    let codex_aid = spec::aid_of(salt, "codex", "alice@example.com");
    s.row("other-tool", seal_as("other-tool", &spec_doc, &k, &codex_aid, spec::COST), None, None); // 同一个邮箱的 Codex 账号的
    s.row("other-account", seal_as("other-account", &spec_doc, &k, &"b".repeat(32), spec::COST), None, None); // 挪到别的账号上
    let elsewhere = format!("SHA256:{}", "G".repeat(43));
    s.row("other-device", spec::cost_seal(&k, &aid, &elsewhere, &spec_doc, spec::COST), None, None); // 挪到别的设备上
    let ok = seal("tampered", &spec_doc);
    let mut c = crypto::b64_decode(ok["c"].str()).expect("c 不是 base64");
    c[7] ^= 1;
    s.row("tampered", merged(&ok, &obj! { "c" => crypto::b64(&c) }), None, None); // 改过的
    let ok = seal("junk", &spec_doc);
    let junk = [
        Value::Null,
        obj! {},
        v("x"),
        obj! { "n" => "x", "c" => "y", "t" => "z" },
        merged(&ok, &obj! { "n" => 12 }),
        merged(&ok, &obj! { "n" => &ok["t"] }),
    ];
    for (i, junk) in junk.into_iter().enumerate() {
        s.rows.push(obj! { "fp" => fp_label("junk"), "tag" => format!("t-junk-{i}"), "name" => "junk", "blob" => junk });
    }
    let bad_docs = [
        obj! { "v" => 2, "at" => now, "h" => obj! {}, "um" => list![] },
        obj! { "v" => 1, "at" => now + 3.0 * DAY, "h" => obj! {}, "um" => list![] },
        obj! { "v" => 1, "at" => "x", "h" => obj! {}, "um" => list![] },
        obj! { "v" => 1, "at" => now, "h" => obj! { "x" => times(7, 1) }, "um" => list![] },
        obj! { "v" => 1, "at" => now, "h" => obj! { "1794567600" => times(6, 1) }, "um" => list![] },
        obj! { "v" => 1, "at" => now, "h" => obj! { "1794567600" => times(7, -1) }, "um" => list![] },
        obj! { "v" => 1, "at" => now, "h" => obj! {}, "um" => "x" },
        list![1],
    ];
    for (i, d) in bad_docs.iter().enumerate() {
        // 认证过、内容不对的也不认
        let name = format!("bad-doc-{i}");
        s.row(&name, seal(&name, d), None, None);
    }
    let many = dict((0..24 * 7 * 20 + 1).map(|i| ((1794567600i64 - 3600 * i).to_string(), times(7, 0))));
    let too_many = obj! { "v" => 1, "at" => now, "h" => many, "um" => list![] };
    s.row("too-many-hours", seal("too-many-hours", &too_many), None, None); // 太多小时
    let numbered = |n: usize| (0..n).map(|i| v(format!("m{i}")));
    let mut um = vec![v("ok-model"), v(5), v("x".repeat(65)), v("bad\nname")];
    um.extend(numbered(40));
    let mut shown = vec![v("ok-model")];
    shown.extend(numbered(31));
    // 没有标价的模型名：只收能显示的、最多 32 个
    let models = obj! { "v" => 1, "at" => now, "h" => obj! {}, "um" => um };
    s.row("models", seal("models", &models), None, Some(obj! { "at" => now, "h" => obj! {}, "um" => shown }));
    let old_cc = obj! { "code" => "old_claude_code", "last_epoch" => 1794528000, "claude_code" => "2.1.316" };
    let unknown = obj! { "code" => "unknown", "last_epoch" => 1794528000 };
    let mut why =
        vec![old_cc.clone(), obj! { "code" => "claude_app", "last_epoch" => now + 3.0 * DAY }, obj! { "code" => "Bad" }, v("x")];
    why.extend(vec![unknown.clone(); 10]);
    let dg = obj! { "cca" => "3.6.0", "claude_code" => "x".repeat(33), "more" => 1, "why" => why };
    let mut kept_why = vec![old_cc];
    kept_why.extend(vec![unknown; 4]);
    let kept_dg = obj! { "cca" => "3.6.0", "why" => kept_why };
    s.row("diag", seal("diag", &merged(&spec_doc, &obj! { "dg" => dg })), None, Some(merged(&plain, &obj! { "dg" => kept_dg })));
    // 诊断不对：只是不要它
    s.row("bad-diag", seal("bad-diag", &merged(&spec_doc, &obj! { "dg" => "x" })), None, Some(plain.clone()));
    let hm = obj! { "1794567600" => obj! { "claude-x" => list![1, 2, 3, 4, 5, 6, 0] } };
    let with_hm = merged(&spec_doc, &obj! { "hm" => &hm });
    s.row("models-hm", seal("models-hm", &with_hm), None, Some(merged(&plain, &obj! { "hm" => &hm })));
    let crowd = dict((0..65).map(|n| (format!("m{n}"), times(7, 0))));
    let bad_hm = [
        obj! { "x" => obj! {} },
        obj! { "1794567600" => obj! { "m" => times(6, 1) } },
        obj! { "1794567600" => obj! { "bad\nname" => times(7, 1) } },
        obj! { "1794567600" => crowd },
        list![],
    ];
    for (i, bad) in bad_hm.iter().enumerate() {
        // 按模型分的不对（一个小时 65 个模型也算）：只是不要它
        let name = format!("bad-hm-{i}");
        s.row(&name, seal(&name, &merged(&spec_doc, &obj! { "hm" => bad })), None, Some(plain.clone()));
    }
    let mut big = b"{\"v\":1,\"um\":[\"".to_vec();
    big.resize(big.len() + (5 << 20), b'x');
    big.extend_from_slice(b"\"]}");
    let bomb = miniz_oxide::deflate::compress_to_vec_zlib(&big, 6); // zlib.compress(…) 默认的那一档
    s.row("bomb", spec::cost_seal_raw(&k, &aid, &fp_label("bomb"), &bomb, spec::COST), None, None); // 解压出来太大的不要
    let mut lie = 5000u32.to_be_bytes().to_vec();
    lie.resize(4 + 1020, 0);
    s.row("lie", spec::seal(spec::COST, &k, &[aid.as_str(), fp_label("lie").as_str()], &lie), None, None); // 长度比内容长
    let bob = fx.device("bob-mini", 32);
    fx.serve(&bob, &s.rows);
    assert_eq!(bob.sync(&["--now"])["sync"]["state"], v("ok"));
    let got = bob.cost(&format!("{}remote.json", *LANE))["acc"][ALICE].clone();
    // 读出了内容的（有 h）、没读出来的
    let part = |with_h: bool| -> Obj {
        let some = got.obj().iter().filter(|(_, e)| e.obj().contains_key("h") == with_h);
        Obj::from_pairs(some.map(|(f, e)| (f.to_string(), e.clone())).collect())
    };
    let (read, unread) = (part(true), part(false));
    let mut read_names: Vec<&str> = read.iter().map(|(_, e)| e["name"].str()).collect();
    read_names.sort_unstable();
    assert_eq!(
        read_names,
        [
            "alice-mbp",
            "bad-diag",
            "bad-hm-0",
            "bad-hm-1",
            "bad-hm-2",
            "bad-hm-3",
            "bad-hm-4",
            "diag",
            "models",
            "models-hm",
            "old",
            "spec"
        ],
        "别的都不认"
    );
    assert_eq!(Value::Obj(read.clone()), Value::Obj(s.want.clone()));
    assert_eq!(
        unread.get(&fp_label("other-salt")),
        Some(&obj! { "tag" => "t-other-salt", "name" => "other-salt" }),
        "解不开的只记下认证码和名字（视图里没有它）"
    );
    let only_tag_and_name = |e: &Value| {
        let mut fields = keys(e);
        fields.sort_unstable();
        fields == ["name", "tag"]
    };
    assert!(unread.iter().all(|(_, e)| only_tag_and_name(e)));
    let before = Crypto::sent(&bob).len();
    assert_eq!(bob.sync(&["--now"])["sync"]["state"], v("ok"));
    let have = Crypto::sent(&bob)[before]["have"][aid.as_str()].clone();
    // {f: have.get(f) for f in d} 和 {f: e['tag'] for f, e in d.items()}
    let asked = |d: &Obj| dict(d.iter().map(|(f, _)| (f.to_string(), Value::from(have.obj().get(f)))));
    let tags = |d: &Obj| dict(d.iter().map(|(f, e)| (f.to_string(), e["tag"].clone())));
    assert_eq!(asked(&unread), tags(&unread), "解不开的没变就不再取：问的时候带着它的认证码");
    assert_eq!(asked(&read), tags(&read));

    // 小时很多的：14 周每个小时都有记录也放得下；压缩不了的放不下，去掉最早的直到放得下
    let source = fsx::read_text(harness::repo().join("cli/src/cmd/cost.rs"));
    let constant = |pattern: &str| -> usize {
        let found = regex::Regex::new(pattern).expect("正则写错了").captures(&source);
        found.unwrap_or_else(|| panic!("cli/src/cmd/cost.rs 里没有 {pattern}"))[1].parse().expect("不是整数")
    };
    let limit = constant(r"pub const COST_BLOB_MAX: usize = (\d+);");
    assert_eq!(limit, MAX_COST_BLOB, "客户端和服务器的上限一样");
    let batch = constant(r"pub const COST_BATCH: usize = (\d+);");
    assert_eq!(batch, MAX_ACCOUNTS, "一个请求最多几个账号：客户端分批和服务器的上限一样");
    let hour0 = hour_now();
    let hours: Vec<String> = (0..14 * 7 * 24).map(|i| (hour0 - 3600 * i).to_string()).collect();
    // 只传最近 14 周的（正好落在界线上的那个小时可能不在）
    let published = |rows: &Value, at: f64| -> Value {
        let recent = |k: &str| k.parse::<i64>().expect("小时是整数") as f64 >= at - COST_PUBLISH as f64;
        dict(rows.obj().iter().filter(|(k, _)| recent(k)).map(|(k, x)| (k.to_string(), x.clone())))
    };
    let full = fx.device("carol-air", 64);
    let every_hour = |x: Value| dict(hours.iter().map(|hour| (hour.clone(), x.clone())));
    let h = every_hour(list![123456789, 50, 5000000, 300000, 90000000, 2000000, 1]);
    let hm = every_hour(obj! {
        "claude-opus-5-5" => list![123456789, 49, 4900000, 290000, 90000000, 2000000, 0],
        "claude-x" => list![0, 1, 100000, 10000, 0, 0, 1],
    });
    Crypto::local_rows(&full, &h, Some(&hm));
    let big = fx.upload(&full);
    assert!(big["c"].str().len() <= limit, "14 周每个小时都有记录也放得下（连同按模型分的）");
    let opened = spec::cost_open(&k, &aid, &full.fp, &big, spec::COST).expect("小时很多的那一份照文档解不开");
    assert_eq!(opened["h"], published(&h, opened["at"].f64()));
    assert_eq!(opened["hm"], published(&hm, opened["at"].f64()));
    assert!(opened["h"].obj().len() >= hours.len() - 1);
    let mut rnd = PyRandom::new(7); // 压缩不了的数字，小时又多：放不下，去掉最早的直到放得下
    let mut seven = || Value::from((0..7).map(|_| rnd.randrange(10u64.pow(12))).collect::<Vec<i64>>());
    let huge_h = dict(hours.iter().map(|x| (x.clone(), seven())));
    let huge = obj! { "h" => &huge_h, "um" => list![] };
    let as_is = spec::cost_seal(&k, &aid, &full.fp, &merged(&huge, &obj! { "v" => 1, "at" => now }), spec::COST);
    assert!(as_is["c"].str().len() > limit, "这份原样封放不下");
    let dan = fx.device("dan-air", 96);
    let huge_hm = dict(hours.iter().map(|x| (x.clone(), obj! { "m" => seven() })));
    Crypto::local_rows(&dan, &huge_h, Some(&huge_hm));
    let fit = fx.upload(&dan);
    let opened = spec::cost_open(&k, &aid, &dan.fp, &fit, spec::COST).expect("去掉了一部分的那一份照文档解不开");
    assert_eq!(opened["hm"], obj! {}, "先去掉按模型分的（只是明细），还放不下再去掉 h 里最早的");
    let kept = &opened["h"];
    let whole = published(&huge_h, opened["at"].f64());
    let (all, n) = (sorted_by_int(&whole), kept.obj().len());
    // sorted(whole, key=int)[-len(kept):]（一个都没留的话 -0 就是 0：整个）
    let newest = &all[if n == 0 { 0 } else { all.len().saturating_sub(n) }..];
    assert!(fit["c"].str().len() <= limit, "去掉一部分以后放得下");
    assert!(0 < n && n < all.len() && sorted_by_int(kept) == newest, "留下的是最近的那些小时");
    // {x: huge['h'][x] for x in xs}
    let of = |xs: &[String]| dict(xs.iter().map(|x| (x.clone(), huge_h[x.as_str()].clone())));
    assert_eq!(*kept, of(newest));
    // 统计比传早一点：正好落在界线上的那个小时可能还在
    let mine = content(&dan.cost("local.json"), "claude", "alice@example.com").0;
    let mine_hours: Vec<String> = keys(&mine).into_iter().map(str::to_string).collect();
    assert!(all.iter().all(|x| mine.obj().contains_key(x)) && mine == of(&mine_hours), "这台设备统计好的那份不改");
    assert!(all.len() >= 14 * 7 * 24 - 1);
}
