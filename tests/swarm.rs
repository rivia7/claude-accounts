//! 多账号协作（docs/dev/swarm.md）：领队的 MCP 服务（`swarm-mcp`）开队员、等结果、读回复、看改动、替队员提交，队员跟着领队走。
//! 真的辅助程序，都在临时 HOME 里，不经服务器：
//! - 「领队」是一个 sh（[`Lead`]）：等测试写下 `go`（协作的编号、封记）再起 `cca-core swarm-mcp 编号 封记`，自己不 exec——MCP 服务
//!   的祖先里有它，像领队的 cca。之后它的 stdin、stdout 就是 MCP（一行一个 JSON-RPC）
//! - 队员是真的会话宿主（无头的、分出去的）里跑着假的队员程序（`cca-test fake-agent`，见 tests/tool/fake_agent.rs）：领队的
//!   CCA_SELF 指着它，它照话里的指令改文件、写会话记录，照三种工具各自的路子说这一轮怎么样了
//! - 仓库是临时的 git 仓库（main 上一个提交）；账号：Claude 的领队、乙（登录了）、丙（没登录），ChatGPT 的丁、Gemini 的戊（登录了）

use kit::fsx::{self, wait_for};
use kit::harness::{self, Ctx, Module};
use kit::json::{self, Value};
use kit::proc::{Child, Cmd, Session, Stdio};
use kit::sandbox::{self, ident, Sandbox};
use kit::{case, crypto, list, obj};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

pub const MODULE: Module = Module {
    name: "swarm",
    src: include_str!("swarm.rs"),
    default: true,
    tests: &[
        case!(opening_a_swarm),
        case!(only_the_lead_gets_the_tools),
        case!(workers_do_the_work),
        case!(limits_and_asks_stop_the_turn),
        case!(codex_and_agy_workers),
        case!(the_lead_leaving_ends_the_workers),
    ],
};

const LEAD: &str = "领队(lead@example.com)";
const B: &str = "乙(b@example.com)";
const C: &str = "丙(c@example.com)";
const D: &str = "丁(d@example.com)";
const E: &str = "戊(e@example.com)";

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn text(p: &Path) -> String {
    p.to_str().expect("临时目录的路径是 UTF-8").to_string()
}

struct Fx {
    sb: Sandbox,
    /// 临时的 git 仓库（main 上一个提交）
    repo: PathBuf,
}

impl Fx {
    fn new(t: &mut Ctx) -> Fx {
        let mut sb = Sandbox::new(t, "cca-swarm-");
        std::fs::create_dir(&sb.cca).unwrap();
        std::fs::create_dir(sb.bin()).unwrap();
        fsx::write(sb.cca.join("config.json"), "{}");
        let table = |pairs: &[(&str, &str)]| {
            let mut o = json::Obj::new();
            for (k, v) in pairs {
                o.insert(*k, *v);
            }
            Value::Obj(o)
        };
        fsx::write_json(sb.cca.join("accounts.json"), &table(&[(LEAD, "US-A"), (B, "US-B"), (C, "US-C")]));
        fsx::write_json(sb.cca.join("codex.json"), &table(&[(D, "US-A")]));
        fsx::write_json(sb.cca.join("agy.json"), &table(&[(E, "US-A")]));
        // 登录了的样子：Claude 的 .claude.json、Codex 的 auth.json（id_token 的声明里有邮箱）、agy 的 token 文件
        for key in [LEAD, B] {
            let d = sb.cca.join("accounts").join(ident(sandbox::email_of(key))).join("claude");
            std::fs::create_dir_all(&d).unwrap();
            fsx::write_json(d.join(".claude.json"), &obj! { "oauthAccount" => obj! { "emailAddress" => sandbox::email_of(key) } });
        }
        std::fs::create_dir_all(sb.cca.join("accounts").join(ident(sandbox::email_of(C))).join("claude")).unwrap();
        let d = sb.cca.join("codex").join("accounts").join(ident(sandbox::email_of(D))).join("codex");
        std::fs::create_dir_all(&d).unwrap();
        let claims = json::dumps(&obj! { "email" => sandbox::email_of(D) }, &json::Style::default());
        let token = format!("e30.{}.sig", crypto::b64url_nopad(claims.as_bytes()));
        fsx::write_json(d.join("auth.json"), &obj! { "tokens" => obj! { "id_token" => token } });
        let d = sb.cca.join("agy").join("accounts").join(ident(sandbox::email_of(E))).join("gemini").join("antigravity-cli");
        std::fs::create_dir_all(&d).unwrap();
        fsx::write_json(d.join("antigravity-oauth-token"), &obj! { "id_token_email" => sandbox::email_of(E) });
        // 假的 claude（只认 --version：MCP 服务照它定 Claude Code 的队员要不要 StopFailure）、osascript（这台 Mac 上弹的到不了真的）
        sb.fake("claude", "[ \"$1\" = --version ] && echo '2.1.339 (Claude Code)' && exit 0\nexit 2\n");
        sb.fake("osascript", "printf '%s\\n' \"$*\" >> \"$HOME/osascript.log\"\n");
        let agent = sb.bin().join("agent");
        let tool = harness::tool();
        fsx::write_script(&agent, &format!("#!/bin/sh\nexec '{}' fake-agent \"$0\" \"$@\"\n", text(&tool)));
        let (cca, path) = (sb.cca.clone(), format!("{}:/usr/bin:/bin", sb.bin().display()));
        sb.set_env("CCA_HOME", &cca).set_env("CCA_TOOL", "claude").set_env("PATH", path);
        sb.set_env("CCA_SELF", &agent).set_env("CCA_HELPER", harness::helper());
        sb.set_env("CCA_KEYSTORE", "file").set_env("CCA_REMOTE_LAN", "");
        sb.set_env("CCA_SWARM_CHECK", "1").set_env("CCA_SWARM_LINGER", "2").set_env("LANG", "en_US.UTF-8");
        sb.set_env("LEAD_ONLY", "领队的环境里才有");
        // 收尾（用例没过、超时了也做）：队员的宿主是分出去的、运行器不管：结束全部协作的队员，等它们收场
        let (home, cca) = (sb.home.clone(), sb.cca.clone());
        t.defer(move || {
            for e in std::fs::read_dir(cca.join("swarm")).into_iter().flatten().flatten() {
                let mut cmd = Cmd::new(harness::helper());
                cmd.arg("swarm-end").arg(e.file_name()).env("HOME", &home).env("CCA_HOME", &cca).env("PATH", "/usr/bin:/bin");
                let _ = cmd.timeout(secs(30)).output();
            }
            let end = Instant::now() + secs(20);
            while Instant::now() < end && hosts_in(&cca) > 0 {
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        // 仓库
        let repo = sb.home.join("项目");
        std::fs::create_dir(&repo).unwrap();
        let fx = Fx { sb, repo };
        fx.git(&["init", "-q", "-b", "main"]);
        fx.git(&["config", "user.name", "测试"]);
        fx.git(&["config", "user.email", "test@example.com"]);
        fsx::write(fx.repo.join("README.md"), "一个仓库\n");
        fx.git(&["add", "README.md"]);
        fx.git(&["commit", "-q", "-m", "起头"]);
        fx
    }

    fn git(&self, args: &[&str]) -> String {
        let mut cmd = Cmd::new("/usr/bin/git");
        cmd.args(args).cwd(&self.repo).env("HOME", &self.sb.home).env("PATH", "/usr/bin:/bin").env("GIT_CONFIG_NOSYSTEM", "1");
        let r = sandbox::ran(cmd.timeout(secs(30)));
        assert_eq!(r.code, 0, "git {args:?}：{}", r.err);
        r.out
    }

    /// 在仓库里跑辅助程序的一条命令
    fn run(&self, args: &[&str]) -> sandbox::Ran {
        let mut cmd = self.sb.helper(args);
        cmd.cwd(&self.repo).timeout(secs(60));
        sandbox::ran(&mut cmd)
    }

    fn ok(&self, args: &[&str]) -> String {
        let r = self.run(args);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{args:?}：{}", r.out);
        r.out
    }

    /// 开一次协作（领队是 lead 这个进程，圈定 allow，上限 max）：给出编号、封记
    fn open(&self, lead: i32, max: &str, allow: &[&str]) -> (String, String) {
        let (pid, repo) = (lead.to_string(), text(&self.repo));
        let mut args = vec!["swarm-new", LEAD, &pid, &repo, max];
        args.extend(allow);
        let v = vars(&self.ok(&args));
        (v["SWARM_ID"][0].clone(), v["SWARM_SEAL"][0].clone())
    }

    fn record(&self, id: &str) -> Value {
        fsx::read_json(self.sb.cca.join("swarm").join(id).join("swarm.json"))
    }

    /// 假的队员程序一启动记下的那几行（tool、key、args、cwd、env）
    fn agents(&self) -> Vec<Value> {
        let log = fsx::try_read_text(self.sb.home.join("agent.log")).unwrap_or_default();
        log.lines().map(|l| json::parse(l).unwrap()).collect()
    }

    /// 这台机器上还开着的会话宿主（~/.cca/remote 下的会话说明）
    fn hosts(&self) -> usize {
        hosts_in(&self.sb.cca)
    }

    /// 队员都收场了（会话说明都没了）
    fn no_hosts(&self) {
        wait_for("队员的会话都收场了", secs(20), || self.hosts() == 0);
    }

    fn listed(&self) -> Value {
        json::parse(&self.ok(&["swarm-list", "--json"])).unwrap()
    }
}

/// 领队：一个 sh，等 go 文件写好了（`编号 封记`）再起 MCP 服务；它的 stdin、stdout 接着这里
struct Lead {
    child: Child,
    stdin: std::fs::File,
    lines: Receiver<String>,
    next: i64,
    go: PathBuf,
}

impl Lead {
    fn spawn(fx: &Fx) -> Lead {
        Lead::spawn_with(fx, "")
    }

    /// extra：sh 里起 MCP 服务以前多做的（测冒充的：`exec` 掉自己，MCP 服务的祖先里就没有领队了）。sh 是一个新会话：停它的时候
    /// 连 MCP 服务一起停（运行器收尾时也是）
    fn spawn_with(fx: &Fx, extra: &str) -> Lead {
        let go = fx.sb.home.join(format!("go-{}", crypto::token_hex(4)));
        let script = format!(
            "while [ ! -s \"$1\" ]; do sleep 0.05; done; read -r id seal < \"$1\"; {extra}\"$0\" swarm-mcp \"$id\" \"$seal\"; exit $?"
        );
        let mut cmd = Cmd::new("/bin/sh");
        cmd.arg("-c").arg(script).arg(harness::helper()).arg(&go).cwd(&fx.repo).session(Session::New);
        for k in ["HOME", "CCA_HOME", "CCA_TOOL", "PATH", "CCA_SELF", "CCA_HELPER", "CCA_KEYSTORE", "CCA_REMOTE_LAN"] {
            if let Some(v) = fx.sb.env(k) {
                cmd.env(k, v);
            }
        }
        for k in ["CCA_SWARM_CHECK", "CCA_SWARM_LINGER", "LANG", "LEAD_ONLY"] {
            cmd.env(k, fx.sb.env(k).unwrap_or_default());
        }
        let mut child = cmd.stdin(Stdio::Piped).stdout(Stdio::Piped).stderr(Stdio::Null).spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Lead { child, stdin, lines: rx, next: 0, go }
    }

    fn pid(&self) -> i32 {
        self.child.pid()
    }

    /// 写下 go：起 MCP 服务，握手
    fn begin(&mut self, id: &str, seal: &str) -> Value {
        fsx::write(&self.go, format!("{id} {seal}\n"));
        let r = self.call(
            "initialize",
            obj! { "protocolVersion" => "2025-06-18", "capabilities" => obj! {}, "clientInfo" => obj! { "name" => "test" } },
        );
        self.send(&obj! { "jsonrpc" => "2.0", "method" => "notifications/initialized" });
        r
    }

    fn send(&mut self, v: &Value) {
        writeln!(self.stdin, "{}", v.compact()).unwrap();
        self.stdin.flush().unwrap();
    }

    /// 发一个请求，不等：给出它的编号
    fn ask(&mut self, method: &str, params: Value) -> i64 {
        self.next += 1;
        let id = self.next;
        self.send(&obj! { "jsonrpc" => "2.0", "id" => id, "method" => method, "params" => params });
        id
    }

    /// 等编号是 id 的回话（别的回话不该有：有就 panic）
    fn answer(&mut self, id: i64, limit: Duration) -> Value {
        let line = self.lines.recv_timeout(limit).unwrap_or_else(|_| panic!("请求 {id} 没回"));
        let v = json::parse(&line).unwrap_or_else(|e| panic!("回的不是 JSON：{line:?}：{e}"));
        assert_eq!(v["id"], Value::from(id), "回的不是这一个：{line}");
        v
    }

    /// 什么都没回
    fn quiet(&mut self, limit: Duration) {
        if let Ok(line) = self.lines.recv_timeout(limit) {
            panic!("不该回的回了：{line}");
        }
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.ask(method, params);
        self.answer(id, secs(30))["result"].clone()
    }

    /// 调一个工具：成了给出结果（JSON），出错了给出那句话（Err）
    fn tool(&mut self, name: &str, args: Value) -> Result<Value, String> {
        let r = self.call("tools/call", obj! { "name" => name, "arguments" => args });
        tool_out(&r)
    }

    fn ok(&mut self, name: &str, args: Value) -> Value {
        self.tool(name, args.clone()).unwrap_or_else(|e| panic!("{name} {}：{e}", args.compact()))
    }

    fn refused(&mut self, name: &str, args: Value) -> String {
        match self.tool(name, args.clone()) {
            Ok(v) => panic!("{name} {} 该拒绝的成了：{}", args.compact(), v.compact()),
            Err(e) => e,
        }
    }

    /// swarm_wait（最多等 limit 秒）
    fn wait(&mut self, args: Value) -> Value {
        let id = self.ask("tools/call", obj! { "name" => "swarm_wait", "arguments" => args });
        let r = self.answer(id, secs(60));
        tool_out(&r["result"]).unwrap_or_else(|e| panic!("swarm_wait：{e}"))
    }

    /// 等到 name 停下来（swarm_wait 报了它）：给出报的那一项
    fn wait_for(&mut self, name: &str) -> Value {
        let end = Instant::now() + secs(60);
        loop {
            let got = self.wait(obj! { "workers" => list![name], "timeout_s" => 30 });
            if let Some(w) = got["workers"].list().iter().find(|w| w["name"].str() == name) {
                return w.clone();
            }
            assert!(Instant::now() < end, "{name} 一直没停下来：{}", got.compact());
        }
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Lead {
    fn drop(&mut self) {
        self.kill();
    }
}

/// 这个 ~/.cca 下还开着的会话宿主（remote/ 下的会话说明）有几个
fn hosts_in(cca: &Path) -> usize {
    let Ok(dir) = std::fs::read_dir(cca.join("remote")) else { return 0 };
    dir.filter_map(Result::ok).filter(|e| e.file_name().to_string_lossy().ends_with(".json")).count()
}

/// `swarm-new` 输出的 bash 变量：一行一个 `名字=值`（值照 shell 的写法加了引号；数组是 `名字=(值 值…)`），每个名字给出它的几个值
fn vars(out: &str) -> BTreeMap<String, Vec<String>> {
    out.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_string(), sandbox::shell_split(v.strip_prefix('(').and_then(|v| v.strip_suffix(')')).unwrap_or(v))))
        .collect()
}

/// tools/call 的结果：isError 的是 Err（那句话），不然是里面那段 JSON
fn tool_out(r: &Value) -> Result<Value, String> {
    let text = r["content"].list().first().map(|c| c["text"].str().to_string()).unwrap_or_default();
    if r.get("isError").and_then(Value::as_bool) == Some(true) {
        return Err(text);
    }
    Ok(json::parse(&text).unwrap_or_else(|e| panic!("工具的结果不是 JSON：{text:?}：{e}")))
}

/// 收场：结束这次协作的队员（领队退出时 run_account 做的），等它们都收场
fn finish(fx: &Fx, id: &str) {
    fx.run(&["swarm-end", id]);
    fx.no_hosts();
}

fn opening_a_swarm(t: &mut Ctx) {
    let fx = Fx::new(t);
    let lead = Lead::spawn(&fx);
    let pid = lead.pid().to_string();
    let repo = text(&std::fs::canonicalize(&fx.repo).unwrap());
    // 先看看（--check）：圈定的账号一个一行，同意的范围，仓库的顶层；还没记下什么
    let v = vars(&fx.ok(&["swarm-new", "--check", LEAD, &pid, &repo, "3", "claude:乙", "codex:d@example.com,agy:戊"]));
    assert_eq!(v["SWARM_ROWS"], ["Claude 乙", "ChatGPT 丁", "Gemini 戊"]);
    assert_eq!(v["SWARM_REPO"], [repo.as_str()]);
    assert!(!v.contains_key("SWARM_ID"), "--check 不开协作：{v:?}");
    assert!(!fx.sb.cca.join("swarm").exists());
    // 范围照圈定的账号、上限算：先后、写法不同也一样；上限不同就不一样
    let scope = |args: &[&str]| {
        let mut a = vec!["swarm-new", "--check", LEAD, &pid, &repo];
        a.extend(args);
        vars(&fx.ok(&a))["SWARM_SCOPE"][0].clone()
    };
    assert_eq!(scope(&["3", "agy:戊", "claude:b@example.com", "codex:丁"]), scope(&["3", "claude:乙,codex:丁,agy:戊"]));
    assert_ne!(scope(&["3", "claude:乙"]), scope(&["4", "claude:乙"]));
    // 不行的：领队自己的账号、没有的账号、没写工具、上限不对、一个都没圈
    for (args, said) in [
        (vec!["3", "claude:领队"], "领队自己的账号不能当队员"),
        (vec!["3", "claude:没有这个"], "没有"),
        (vec!["3", "乙"], "工具:账号"),
        (vec!["9", "claude:乙"], "1 到 8"),
        (vec!["3", ","], "至少一个"),
    ] {
        let mut a = vec!["swarm-new", LEAD, &pid, &repo];
        a.extend(&args);
        let r = fx.run(&a);
        assert!(r.code != 0 && r.err.contains(said), "{args:?}：{}", r.err);
    }
    assert!(!fx.sb.cca.join("swarm").exists());
    // 开：记下圈定的账号、上限、领队（进程号、启动时间），环境只留起会话要的那几个
    let (id, seal) = fx.open(lead.pid(), "", &["claude:乙", "codex:丁"]);
    assert!(id.len() == 16 && seal.len() == 16, "{id} {seal}");
    let rec = fx.record(&id);
    assert_eq!(rec["max"], Value::from(4), "没写上限是 4");
    assert_eq!(rec["lead"]["pid"], Value::from(lead.pid()));
    assert!(rec["lead"]["start"].i64() > 0);
    assert_eq!(rec["repo"].str(), repo);
    let allow: Vec<String> = rec["allow"].list().iter().map(|a| format!("{}:{}", a["tool"].str(), a["key"].str())).collect();
    assert_eq!(allow, [format!("claude:{B}"), format!("codex:{D}")]);
    let env = rec["env"].obj();
    assert!(env.contains_key("CCA_HOME") && env.contains_key("CCA_SWARM_CHECK") && env.contains_key("PATH"), "{}", rec.compact());
    assert!(!env.contains_key("LEAD_ONLY") && !env.contains_key("CCA_SELF"), "别的不带：{}", rec.compact());
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: PathBuf| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(fx.sb.cca.join("swarm").join(&id)), 0o700);
    assert_eq!(mode(fx.sb.cca.join("swarm").join(&id).join("swarm.json")), 0o600);
    // 列出来：进行中（领队还在）；给用户圈的那一页：三种工具的账号，领队自己的不列
    let l = fx.listed();
    let s = &l["swarms"].list()[0];
    assert_eq!((s["id"].str(), s["active"].as_bool()), (id.as_str(), Some(true)));
    let picks = fx.ok(&["swarm-pick", LEAD]);
    let firsts: Vec<&str> = picks.lines().map(|l| l.split('\t').nth(2).unwrap_or("")).collect();
    assert_eq!(firsts, ["乙", "丙", "丁", "戊"], "{picks}");
    assert!(picks.lines().nth(1).is_some_and(|l| l.ends_with("没登录")), "{picks}");
    // 领队走了：不算进行中了；收场说一句（还没有队员：什么都不说）
    drop(lead);
    wait_for("领队走了", secs(10), || fx.listed()["swarms"].list()[0]["active"].as_bool() == Some(false));
    assert_eq!(fx.ok(&["swarm-end", &id]), "");
    assert_eq!(fx.record(&id)["ended"].as_bool(), Some(true));
}

fn only_the_lead_gets_the_tools(t: &mut Ctx) {
    let fx = Fx::new(t);
    let mut lead = Lead::spawn(&fx);
    let (id, seal) = fx.open(lead.pid(), "2", &["claude:乙"]);
    // 握手：带着说明；十个工具
    let init = lead.begin(&id, &seal);
    assert!(init["instructions"].str().contains("领队"), "{}", init.compact());
    assert_eq!(init["capabilities"]["tools"], obj! {});
    let tools = lead.call("tools/list", obj! {});
    let names: Vec<&str> = tools["tools"].list().iter().map(|x| x["name"].str()).collect();
    assert_eq!(
        names,
        [
            "swarm_accounts",
            "swarm_start",
            "swarm_send",
            "swarm_wait",
            "swarm_read",
            "swarm_status",
            "swarm_peek",
            "swarm_diff",
            "swarm_commit",
            "swarm_stop"
        ]
    );
    // 领队用得了；ping、不认识的方法
    let acc = lead.ok("swarm_accounts", obj! {});
    assert_eq!(acc["max_workers"], Value::from(2));
    let names: Vec<&str> = acc["accounts"].list().iter().map(|a| a["account"].str()).collect();
    assert_eq!(names, ["乙"]);
    assert_eq!(acc["accounts"].list()[0]["login"].str(), "logged_in");
    assert_eq!(lead.call("ping", obj! {}), obj! {});
    let id_ = lead.ask("no/such", obj! {});
    assert_eq!(lead.answer(id_, secs(10))["error"]["code"], Value::from(-32601));
    assert!(lead.refused("swarm_nope", obj! {}).contains("没有 swarm_nope"));
    lead.kill();
    // 冒充的：MCP 服务的祖先里没有领队（sh 把自己 exec 掉了）
    let mut other = Lead::spawn_with(&fx, "exec ");
    let (id2, seal2) = fx.open(other.pid(), "2", &["claude:乙"]);
    // 记录里是 sh 的进程号；exec 以后这个进程是 MCP 服务自己，它的祖先里没有它
    other.begin(&id2, &seal2);
    assert!(other.refused("swarm_accounts", obj! {}).contains("不是这次协作的领队"));
    other.kill();
    // 记录被改过（上限调大了）：封记对不上，用不了
    let mut third = Lead::spawn(&fx);
    let (id3, seal3) = fx.open(third.pid(), "2", &["claude:乙"]);
    let f = fx.sb.cca.join("swarm").join(&id3).join("swarm.json");
    let mut rec = fsx::read_json(&f);
    rec.as_obj_mut().unwrap().insert("max", 8);
    fsx::write_json(&f, &rec);
    third.begin(&id3, &seal3);
    assert!(third.refused("swarm_accounts", obj! {}).contains("对不上"));
    assert!(third.refused("swarm_start", obj! { "tool" => "claude", "account" => "乙", "task" => "x" }).contains("对不上"));
    assert_eq!(fx.hosts(), 0);
}

fn workers_do_the_work(t: &mut Ctx) {
    let fx = Fx::new(t);
    let mut lead = Lead::spawn(&fx);
    let (id, seal) = fx.open(lead.pid(), "2", &["claude:乙", "claude:丙", "codex:丁", "agy:戊"]);
    lead.begin(&id, &seal);
    let id8 = &id[..8];
    // 开不了的：不在圈定的里、没登录、工具不对、话太长、名字不对
    assert!(lead
        .refused("swarm_start", obj! { "tool" => "claude", "account" => "领队", "task" => "x" })
        .contains("不在这次协作圈定的"));
    assert!(lead.refused("swarm_start", obj! { "tool" => "claude", "account" => "丙", "task" => "x" }).contains("还没登录"));
    assert!(lead.refused("swarm_start", obj! { "tool" => "gpt", "account" => "乙", "task" => "x" }).contains("没有 gpt"));
    assert!(lead
        .refused("swarm_start", obj! { "tool" => "claude", "account" => "乙", "task" => "长".repeat(12000) })
        .contains("太长"));
    assert!(lead
        .refused("swarm_start", obj! { "tool" => "claude", "account" => "乙", "task" => "x", "name" => "Bad Name" })
        .contains("名字"));
    assert_eq!(fx.hosts(), 0);
    // 开一个 Claude Code 的队员：自己的 worktree、分支，参数照第 7 条（只放行改 worktree 里的文件），环境只有起会话的那几个
    let task = "把笔记写好\n@write notes/a.txt 甲乙丙\n@reply 写好了 notes/a.txt";
    let w = lead.ok("swarm_start", obj! { "tool" => "claude", "account" => "b@example.com", "task" => task });
    let dir = format!("{}/.cca-swarm/{id8}-w1", text(&std::fs::canonicalize(&fx.repo).unwrap()));
    assert_eq!((w["name"].str(), w["branch"].str(), w["dir"].str()), ("w1", format!("swarm/{id8}/w1").as_str(), dir.as_str()));
    let a = wait_for("队员起来了", secs(10), || fx.agents().into_iter().next());
    assert_eq!((a["tool"].str(), a["key"].str(), a["cwd"].str()), ("claude", B, dir.as_str()));
    let args: Vec<&str> = a["args"].list().iter().map(Value::str).collect();
    assert_eq!(&args[..1], ["--session-id"]);
    assert_eq!(&args[2..5], ["--permission-mode", "default", &format!("--allowedTools=Edit(/{dir}/**)")]);
    assert_eq!(args[5], "--");
    assert!(args[6].starts_with(&format!("（cca 协作 {id8} · 队员 w1）")) && args[6].ends_with(task), "{}", args[6]);
    let env = a["env"].obj();
    assert_eq!(env.get("CCA_SWARM_WORKER").map(Value::str), Some(format!("{id}:w1:sf").as_str()), "认 StopFailure 的版本");
    assert_eq!(env.get("CCA_REMOTE").map(Value::str), Some("1"));
    assert!(!env.contains_key("LEAD_ONLY") && env.contains_key("CCA_HOME"), "{}", a["env"].compact());
    assert_eq!(fx.git(&["worktree", "list", "--porcelain"]).matches("worktree ").count(), 2);
    assert!(fsx::read_text(fx.repo.join(".git").join("info").join("exclude")).contains("/.cca-swarm/"));
    // 等：做完了，带着回复的开头；读全文；看改动
    let got = lead.wait_for("w1");
    assert_eq!((got["state"].str(), got["reply_head"].str()), ("done", "写好了 notes/a.txt"), "{}", got.compact());
    let r = lead.ok("swarm_read", obj! { "worker" => "w1" });
    assert_eq!((r["text"].str(), r["turn_open"].as_bool()), ("写好了 notes/a.txt", Some(false)));
    let d = lead.ok("swarm_diff", obj! { "worker" => "w1" });
    assert!(d["text"].str().contains("notes/a.txt") && d["text"].str().contains("+甲乙丙"), "{}", d.compact());
    // 报过的不再报：都停着，马上回「没有在干活的队员」
    let again = lead.wait(obj! {});
    assert_eq!((again["workers"].list().len(), again["note"].str()), (0, "没有在干活的队员"), "{}", again.compact());
    // 再说一句：接着干；做完了再报一次
    let said =
        lead.ok("swarm_send", obj! { "worker" => "w1", "text" => "还有一件\n@write notes/b.txt 第二件\n@reply 第二件也好了" });
    assert_eq!(said["state"].str(), "working");
    let got = lead.wait_for("w1");
    assert_eq!((got["state"].str(), got["reply_head"].str()), ("done", "第二件也好了"));
    // 打不进去的：/、! 开头的；空的
    assert!(lead.refused("swarm_send", obj! { "worker" => "w1", "text" => "/model" }).contains("/ 或 !"));
    assert!(lead.refused("swarm_send", obj! { "worker" => "w1", "text" => "  " }).contains("空的"));
    // 提交到它的分支：main 不动
    let c = lead.ok("swarm_commit", obj! { "worker" => "w1", "message" => "队员一的活" });
    assert_eq!(c["branch"].str(), format!("swarm/{id8}/w1"));
    let files = fx.git(&["show", "--name-only", "--format=%s", &format!("swarm/{id8}/w1")]);
    assert_eq!(files.lines().filter(|l| !l.is_empty()).collect::<Vec<_>>(), ["队员一的活", "notes/a.txt", "notes/b.txt"]);
    assert_eq!(fx.git(&["log", "--format=%s", "main"]).trim(), "起头");
    // 一直不完的一轮：在干活的不收话、不提交；等到时间说到时间了
    lead.ok("swarm_send", obj! { "worker" => "w1", "text" => "@hang" });
    assert!(lead.refused("swarm_send", obj! { "worker" => "w1", "text" => "插一句" }).contains("还在干活"));
    assert!(lead.refused("swarm_commit", obj! { "worker" => "w1", "message" => "x" }).contains("还在干活"));
    let t0 = Instant::now();
    let late = lead.wait(obj! { "timeout_s" => 1 });
    assert!(late["note"].str().contains("到时间了") && t0.elapsed() < secs(10), "{}", late.compact());
    // 等着的时候领队按了 Esc（取消）：不再回它；别的请求照回
    let waiting = lead.ask("tools/call", obj! { "name" => "swarm_wait", "arguments" => obj! {} });
    lead.send(&obj! { "jsonrpc" => "2.0", "method" => "notifications/cancelled", "params" => obj! { "requestId" => waiting } });
    assert_eq!(lead.call("ping", obj! {}), obj! {});
    lead.quiet(Duration::from_millis(1500));
    // 状态、屏幕
    let st = lead.ok("swarm_status", obj! {});
    let w1 = &st["workers"].list()[0];
    assert_eq!((w1["state"].str(), w1["uncommitted_files"].i64(), w1["commits"].i64()), ("working", 0, 1), "{}", st.compact());
    let p = lead.ok("swarm_peek", obj! { "worker" => "w1", "lines" => 5 });
    assert!(p["screen"].str().contains("<hang 3>"), "{}", p.compact());
    // 一个账号只开一个队员；上限
    assert!(lead.refused("swarm_start", obj! { "tool" => "claude", "account" => "乙", "task" => "x" }).contains("已经有一个队员"));
    lead.ok("swarm_start", obj! { "tool" => "codex", "account" => "丁", "task" => "@hang", "name" => "cx" });
    assert!(lead.refused("swarm_start", obj! { "tool" => "agy", "account" => "戊", "task" => "x" }).contains("已经有 2 个队员"));
    // 结束一个：名额空出来，它的宿主收场；worktree、分支留着
    let s = lead.ok("swarm_stop", obj! { "worker" => "w1" });
    assert_eq!(s["state"].str(), "stopped");
    wait_for("w1 收场", secs(15), || fx.hosts() == 1);
    assert!(Path::new(&dir).is_dir());
    let l = fx.listed();
    let states: Vec<(&str, &str)> =
        l["swarms"].list()[0]["workers"].list().iter().map(|w| (w["name"].str(), w["state"].str())).collect();
    assert_eq!(states, [("w1", "stopped"), ("cx", "working")]);
    finish(&fx, &id);
}

fn limits_and_asks_stop_the_turn(t: &mut Ctx) {
    let fx = Fx::new(t);
    let mut lead = Lead::spawn(&fx);
    let (id, seal) = fx.open(lead.pid(), "", &["claude:乙", "codex:丁"]);
    lead.begin(&id, &seal);
    // 额度用完：停下，交给领队（failed、limit），回复里是 API 的那一句
    lead.ok("swarm_start", obj! { "tool" => "claude", "account" => "乙", "task" => "@limit", "name" => "lim" });
    let got = lead.wait_for("lim");
    assert_eq!((got["state"].str(), got["limit"].as_bool()), ("failed", Some(true)), "{}", got.compact());
    assert!(got["note"].str().contains("额度用完了") && got["hint"].str().contains("别自己换号"), "{}", got.compact());
    let r = lead.ok("swarm_read", obj! { "worker" => "lim" });
    assert!(r["error"].str().contains("usage limit") && r["limit"].as_bool() == Some(true), "{}", r.compact());
    // 宿主也照会话记录认出来（界面 App、手机照 turn 的 limit 显示「额度用完」）：remote list --json 的队员、swarm list --json 都说
    let worker_doc = || {
        let l = json::parse(&fx.ok(&["remote-list", "--json", "--local"])).unwrap();
        l["sessions"]
            .list()
            .iter()
            .find(|s| s.get("swarm").and_then(|w| w.get("name")).and_then(Value::as_str) == Some("lim"))
            .cloned()
    };
    wait_for("宿主记下额度用完", secs(10), || worker_doc().is_some_and(|s| s["turn"]["limit"].as_bool() == Some(true)));
    let s = worker_doc().unwrap();
    assert_eq!((s["swarm"]["id"].str(), s["swarm"]["role"].str(), s["turn"]["state"].str()), (id.as_str(), "worker", "failed"));
    assert!(s["turn"]["at_epoch"].as_f64().is_some() && s["turn"]["code"].is_null(), "{}", s.compact());
    // 结束之前问的那一行（cca remote end 的 --show）说它是协作的队员，结束了改动都留着
    let show = fx.ok(&["remote-end", "--show", s["short"].str()]);
    assert!(show.contains("多账号协作的队员 lim：它的 worktree、分支和对话都留着"), "{show}");
    let l = fx.listed();
    let w = l["swarms"].list()[0]["workers"].list().iter().find(|w| w["name"].str() == "lim").cloned().unwrap();
    assert_eq!((w["state"].str(), w["limit"].as_bool()), ("failed", Some(true)), "{}", l.compact());
    // 停下来的可以再说一句（换个账号是领队的事）
    lead.ok("swarm_send", obj! { "worker" => "lim", "text" => "@reply 好了" });
    assert_eq!(lead.wait_for("lim")["state"].str(), "done");
    // 确认框：在等你，不收话；屏幕上看得到
    lead.ok("swarm_start", obj! { "tool" => "codex", "account" => "丁", "task" => "@ask", "name" => "q" });
    let got = lead.wait_for("q");
    assert_eq!(got["state"].str(), "ask", "{}", got.compact());
    assert!(got["hint"].str().contains("远程会话"), "{}", got.compact());
    assert!(lead.refused("swarm_send", obj! { "worker" => "q", "text" => "y" }).contains("在等用户确认"));
    assert!(lead.ok("swarm_peek", obj! { "worker" => "q" })["screen"].str().contains("<ask 1>"));
    finish(&fx, &id);
    // 结束了以后：都报过了的不再报，收场了的说 gone
    let all = lead.wait(obj! {});
    let states: Vec<&str> = all["workers"].list().iter().map(|w| w["state"].str()).collect();
    assert!(states.iter().all(|s| *s == "gone" || *s == "ended"), "{}", all.compact());
}

fn codex_and_agy_workers(t: &mut Ctx) {
    let fx = Fx::new(t);
    let mut lead = Lead::spawn(&fx);
    let (id, seal) = fx.open(lead.pid(), "", &["codex:丁", "agy:戊"]);
    lead.begin(&id, &seal);
    // Codex：模型、思考强度照模板的写法；做完了照它往终端里报的状态，回复从它的会话记录里找（记号、工作目录）
    let w = lead.ok(
        "swarm_start",
        obj! { "tool" => "codex", "account" => "丁", "task" => "@write src/x.rs fn x() {}\n@reply 加了 x", "model" => "gpt-5.5", "effort" => "high" },
    );
    let got = lead.wait_for(w["name"].str());
    assert_eq!((got["state"].str(), got["reply_head"].str()), ("done", "加了 x"), "{}", got.compact());
    let a = &fx.agents()[0];
    let args: Vec<&str> = a["args"].list().iter().map(Value::str).collect();
    // worktree 经 -c 预先信任（没信任过的仓库里 Codex 先问「Trust this folder?」）：整张 [projects] 写在值里，路径里的点不碍事
    let trust = format!("projects={{\"{}\"={{trust_level=\"trusted\"}}}}", w["dir"].str());
    assert!(w["dir"].str().contains("/.cca-swarm/"), "{}", w.compact());
    assert_eq!(&args[..7], ["-c", trust.as_str(), "-m", "gpt-5.5", "-c", "model_reasoning_effort=\"high\"", "--"]);
    assert!(lead
        .refused("swarm_start", obj! { "tool" => "codex", "account" => "丁", "task" => "x", "effort" => "ultra" })
        .contains("思考强度"));
    // agy：accept-edits，开场白经 --prompt-interactive=；做完了经状态栏的命令（排上的通知交给宿主，带着对话的编号），回复从对话记录里读
    let g = lead.ok("swarm_start", obj! { "tool" => "agy", "account" => "戊", "task" => "@reply 看完了" });
    let got = lead.wait_for(g["name"].str());
    assert_eq!((got["state"].str(), got["reply_head"].str()), ("done", "看完了"), "{}", got.compact());
    let a = &fx.agents()[1];
    let args: Vec<&str> = a["args"].list().iter().map(Value::str).collect();
    assert_eq!(&args[..2], ["--mode", "accept-edits"]);
    assert!(args[2].starts_with("--prompt-interactive=（cca 协作 ") && args[2].ends_with("@reply 看完了"), "{args:?}");
    // agy 额度用完：error
    lead.ok("swarm_send", obj! { "worker" => g["name"].str(), "text" => "@limit" });
    let got = lead.wait_for(g["name"].str());
    assert_eq!((got["state"].str(), got["limit"].as_bool()), ("failed", Some(true)), "{}", got.compact());
    finish(&fx, &id);
}

fn the_lead_leaving_ends_the_workers(t: &mut Ctx) {
    let fx = Fx::new(t);
    let mut lead = Lead::spawn(&fx);
    let (id, seal) = fx.open(lead.pid(), "", &["claude:乙", "codex:丁"]);
    lead.begin(&id, &seal);
    let id8 = id[..8].to_string();
    lead.ok("swarm_start", obj! { "tool" => "claude", "account" => "乙", "task" => "@write a.txt 一\n@reply 好" });
    assert_eq!(lead.wait_for("w1")["state"].str(), "done");
    lead.ok("swarm_commit", obj! { "worker" => "w1", "message" => "一" });
    lead.ok("swarm_start", obj! { "tool" => "codex", "account" => "丁", "task" => "@write b.txt 二\n@hang" });
    wait_for("两个队员", secs(10), || fx.hosts() == 2);
    // 领队被杀了（没来得及收场）：队员自己发现、结束（CCA_SWARM_CHECK 是 1 秒）
    lead.kill();
    fx.no_hosts();
    let l = fx.listed();
    let s = &l["swarms"].list()[0];
    assert_eq!(s["active"].as_bool(), Some(false));
    assert!(s["workers"].list().iter().all(|w| w["state"].str() == "gone"), "{}", l.compact());
    // worktree、分支、提交都留着；收场的那一句说怎么清
    let wt = fx.repo.join(".cca-swarm");
    assert!(wt.join(format!("{id8}-w1")).is_dir() && wt.join(format!("{id8}-w2")).is_dir());
    let said = fx.ok(&["swarm-end", &id]);
    assert!(said.contains("2 个队员都结束了") && said.contains(&format!("cca swarm clean {id8}")), "{said}");
    // 清：w1 的 worktree 没有没提交的改动，删掉，分支有提交留着；w2 有没提交的 b.txt，整个留着
    let show = fx.ok(&["swarm-stop", "--show", &id8]);
    assert!(show.starts_with(&format!("{id}\t协作 {id8}（已结束")), "{show}");
    let out = fx.ok(&["swarm-clean", &id8]);
    assert!(out.contains("留着 w2") && out.contains(&format!("分支 swarm/{id8}/w1 上有提交")), "{out}");
    assert!(!wt.join(format!("{id8}-w1")).exists() && wt.join(format!("{id8}-w2")).is_dir());
    assert!(fx.git(&["branch", "--list", "swarm/*"]).contains(&format!("swarm/{id8}/w1")));
    assert!(fx.sb.cca.join("swarm").join(&id).is_dir(), "没清干净：记录留着");
    // 进行中的不清：另开一次，领队还在
    let mut lead2 = Lead::spawn(&fx);
    let (id2, _) = fx.open(lead2.pid(), "", &["claude:乙"]);
    let r = fx.run(&["swarm-clean", &id2]);
    assert!(r.code != 0 && r.err.contains("还在进行"), "{}", r.err);
    lead2.kill();
    // 编号的开头对不上、不止一个
    let r = fx.run(&["swarm-stop", "zzzz"]);
    assert!(r.code != 0 && r.err.contains("没有编号以 zzzz 开头的协作"), "{}", r.err);
}
