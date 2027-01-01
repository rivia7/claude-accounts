//! 定时任务（docs/dev/schedule.md）：到点了后台的启动器自己挑账号、照模板起会话、把定好的那句话交给它，做完了记下来、说一声。
//! 真的辅助程序，都在临时 HOME 里，不联网：
//! - 账号：Claude 的甲（Max 20x）、乙（Max 5x）、丙（Pro）、丁（没登录），ChatGPT 的戊、庚（Pro），Gemini 的己（Ultra）；额度是用例写进缓存的
//! - 会话是真的会话宿主（无头的）里跑着假的工具程序（`cca-test fake-agent`，见 tests/tool/fake_agent.rs）：CCA_SELF 指着它，它照话里的指令
//!   改文件、写会话记录，照三种工具各自的路子说这一轮怎么样了
//! - 启动器是前台跑的 `remote-launcher serve`（刚起来不等那 60 秒：CCA_SCHEDULE_SETTLE）。任务定在现在这一分钟，把「上次处理到哪」改成两天
//!   以前（[`Fx::missed`]）就是到点了、还没跑
//! - 仓库是临时的 git 仓库（main 上一个提交）；时区是 UTC

use kit::fsx::{self, wait_for};
use kit::harness::{self, Ctx, Module};
use kit::json::{self, Value};
use kit::proc::{Child, Cmd, Stdio};
use kit::relay::Near;
use kit::sandbox::{self, ident, Sandbox};
use kit::term::Term;
use kit::{case, crypto, list, obj, plist};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const MODULE: Module = Module {
    name: "schedule",
    src: include_str!("schedule.rs"),
    default: true,
    tests: &[
        case!(tasks_are_kept),
        case!(what_is_refused),
        case!(without_a_template),
        case!(which_account_does_it),
        case!(a_task_starts_on_time),
        case!(running_it_by_hand),
        case!(only_new_commits),
        case!(changes_that_wait),
        case!(what_stops_a_run),
        case!(stops_nobody_reports),
        case!(a_lead_and_its_workers),
        case!(workers_that_wait_for_you),
        case!(a_lead_that_ends),
        case!(going_on_after_it_is_done),
        case!(a_host_that_was_killed),
        case!(codex_and_agy_runs),
        case!(accounts_that_do_not_start),
        case!(the_next_try_goes_on),
        case!(accounts_it_cannot_use),
        case!(going_on_after_you_merged),
        case!(changes_after_the_session),
        case!(what_a_branch_cannot_do),
        case!(stopping_while_it_merges),
        case!(a_run_does_not_plan_more),
    ],
};

const A: &str = "甲(a@example.com)";
const B: &str = "乙(b@example.com)";
const P: &str = "丙(c@example.com)";
const N: &str = "丁(d@example.com)";
const X: &str = "戊(e@example.com)";
const Y: &str = "庚(g@example.com)";
const G: &str = "己(f@example.com)";

const HOUR: f64 = 3600.0;
const DAY: f64 = 24.0 * HOUR;

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn text(p: &Path) -> String {
    p.to_str().expect("临时目录的路径是 UTF-8").to_string()
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64()
}

fn iso(t: f64) -> String {
    let d = plist::date_from_unix(t as i64);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", d.year, d.month, d.day, d.hour, d.minute, d.second)
}

/// `03:00` 那样的几点几分（UTC）
fn clock(t: f64) -> String {
    iso(t)[11..16].to_string()
}

/// 账号的目录（usage.json 在里面）、工具自己的那一份
fn dirs(cca: &Path, tool: &str, key: &str) -> (PathBuf, PathBuf) {
    let id = ident(sandbox::email_of(key));
    let (base, conf) = match tool {
        "codex" => (cca.join("codex"), "codex"),
        "agy" => (cca.join("agy"), "gemini"),
        _ => (cca.to_path_buf(), "claude"),
    };
    let d = base.join("accounts").join(id);
    (d.clone(), d.join(conf))
}

/// 这个 ~/.cca 下还开着的会话（remote/ 下的会话说明：编号的前 12 位）
fn hosts_in(cca: &Path) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(cca.join("remote")) else { return Vec::new() };
    let hex = |s: &str| s.len() == 12 && s.bytes().all(|b| b.is_ascii_hexdigit());
    let stem = |e: std::fs::DirEntry| e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).map(str::to_string);
    dir.filter_map(Result::ok).filter_map(stem).filter(|n| hex(n)).collect()
}

struct Fx {
    sb: Sandbox,
    /// 临时的 git 仓库（main 上一个提交）
    repo: PathBuf,
}

impl Fx {
    fn new(t: &mut Ctx) -> Fx {
        let mut sb = Sandbox::new(t, "cca-schedule-");
        std::fs::create_dir(&sb.cca).unwrap();
        std::fs::create_dir(sb.bin()).unwrap();
        fsx::write(sb.cca.join("config.json"), "{}");
        let table = |file: &str, keys: &[&str]| {
            let mut o = json::Obj::new();
            for k in keys {
                o.insert(*k, "US-A");
            }
            fsx::write_json(sb.cca.join(file), &Value::Obj(o));
        };
        table("accounts.json", &[A, B, P, N]);
        table("codex.json", &[X, Y]);
        table("agy.json", &[G]);
        // 登录了的样子：Claude 的 .claude.json（套餐也在里面）、Codex 的 auth.json、agy 的 token 文件
        let plans =
            [(A, "claude_max", "default_claude_max_20x"), (B, "claude_max", "default_claude_max_5x"), (P, "claude_pro", "")];
        for (key, kind, tier) in plans {
            let d = dirs(&sb.cca, "claude", key).1;
            std::fs::create_dir_all(&d).unwrap();
            let who = obj! {
                "emailAddress" => sandbox::email_of(key), "accountUuid" => sandbox::email_of(key), "organizationType" => kind,
                "organizationRateLimitTier" => tier
            };
            fsx::write_json(d.join(".claude.json"), &obj! { "oauthAccount" => who });
        }
        std::fs::create_dir_all(dirs(&sb.cca, "claude", N).1).unwrap();
        for key in [X, Y] {
            let d = dirs(&sb.cca, "codex", key).1;
            std::fs::create_dir_all(&d).unwrap();
            // 庚的订阅这一期三天后到期（登录里写着的）
            let mut auth = obj! { "chatgpt_plan_type" => "pro" };
            if key == Y {
                auth.as_obj_mut().unwrap().insert("chatgpt_subscription_active_until", iso(now() + 3.0 * DAY));
            }
            let claims = obj! { "email" => sandbox::email_of(key), "https://api.openai.com/auth" => auth };
            let claims = json::dumps(&claims, &json::Style::default());
            let token = format!("e30.{}.sig", crypto::b64url_nopad(claims.as_bytes()));
            fsx::write_json(d.join("auth.json"), &obj! { "tokens" => obj! { "id_token" => token } });
        }
        let d = dirs(&sb.cca, "agy", G).1.join("antigravity-cli");
        std::fs::create_dir_all(&d).unwrap();
        let token = obj! { "id_token_email" => sandbox::email_of(G), "user_tier" => "g1-ultra-tier" };
        fsx::write_json(d.join("antigravity-oauth-token"), &token);
        // 假的 claude（只认 --version：照它定要不要 StopFailure）、osascript（这台 Mac 上弹的到不了真的）；cca 和工具：`usage 账号 --json`
        // 记一笔、把 fresh.json 放进它说的那个地方（重新查额度），usage-bad 里有这个账号的（`账号|原因码`）说没查成；别的是假的工具程序
        sb.fake("claude", "[ \"$1\" = --version ] && echo '2.1.339 (Claude Code)' && exit 0\nexit 2\n");
        sb.fake("osascript", "shift\nprintf '%s\\n' \"$(printf '%s|' \"$@\")\" >> \"$HOME/osascript.log\"\n");
        let agent = sb.bin().join("agent");
        let usage = r#"case " $* " in *' usage '*' --json ')
	echo "$*" >> "$HOME/usage.log"
	[ ! -f "$HOME/fresh.json" ] || cp "$HOME/fresh.json" "$(cat "$HOME/fresh.to")"
	key=""; last=""; for a in "$@"; do key=$last; last=$a; done
	code=$(awk -F '|' -v k="$key" '$1 == k { print "\"" $2 "\"" }' "$HOME/usage-bad" 2>/dev/null)
	echo "{\"accounts\":[{\"error_code\":${code:-null}}]}"
	exit 0 ;;
esac
"#;
        fsx::write_script(&agent, &format!("#!/bin/sh\n{usage}exec '{}' fake-agent \"$0\" \"$@\"\n", text(&harness::tool())));
        let (cca, path) = (sb.cca.clone(), format!("{}:/usr/bin:/bin", sb.bin().display()));
        sb.set_env("CCA_HOME", &cca).set_env("CCA_TOOL", "claude").set_env("PATH", path).set_env("TZ", "UTC");
        sb.set_env("CCA_SELF", &agent).set_env("CCA_HELPER", harness::helper()).set_env("LANG", "en_US.UTF-8");
        sb.set_env("CCA_KEYSTORE", "file")
            .set_env("CCA_REMOTE_LAN", "")
            .set_env("CCA_SESSION_LIMIT", "off")
            .set_env("CCA_RISK", "off");
        sb.set_env("CCA_SCHEDULE_SETTLE", "0").set_env("CCA_JOB_AFTER", "1").set_env("LAUNCHER_ONLY", "启动器的环境里才有");
        sb.set_env("CCA_SWARM_CHECK", "1").set_env("CCA_SWARM_LINGER", "1");
        // 收尾（用例没过、超时了也做）：会话的宿主是分出去的、运行器不管：一个个结束，等它们收场
        let (home, cca) = (sb.home.clone(), sb.cca.clone());
        t.defer(move || {
            let end = Instant::now() + secs(20);
            while Instant::now() < end {
                let open = hosts_in(&cca);
                if open.is_empty() {
                    break;
                }
                for sid in open {
                    let mut cmd = Cmd::new(harness::helper());
                    cmd.args(["remote-end", &sid]).env("HOME", &home).env("CCA_HOME", &cca).env("PATH", "/usr/bin:/bin");
                    let _ = cmd.timeout(secs(30)).output();
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let repo = sb.home.join("项目");
        std::fs::create_dir(&repo).unwrap();
        let fx = Fx { sb, repo };
        fx.git(&["init", "-q", "-b", "main"]);
        fx.git(&["config", "user.name", "测试"]);
        fx.git(&["config", "user.email", "test@example.com"]);
        fsx::write(fx.repo.join("README.md"), "一个仓库\n");
        fx.git(&["add", "README.md"]);
        fx.git(&["commit", "-q", "-m", "起头"]);
        // 都查过额度、都够用
        for (tool, key) in [("claude", A), ("claude", B), ("claude", P), ("codex", X), ("codex", Y), ("agy", G)] {
            fx.quota(tool, key, 80, 80, 5.0 * DAY);
        }
        fx
    }

    fn git(&self, args: &[&str]) -> String {
        let mut cmd = Cmd::new("/usr/bin/git");
        cmd.args(args).cwd(&self.repo).env("HOME", &self.sb.home).env("PATH", "/usr/bin:/bin").env("GIT_CONFIG_NOSYSTEM", "1");
        let r = sandbox::ran(cmd.timeout(secs(30)));
        assert_eq!(r.code, 0, "git {args:?}：{}", r.err);
        r.out
    }

    /// 记下这个账号刚查到的额度：5 小时、本周各还剩百分之几，本周的过多久重置（秒）
    fn quota(&self, tool: &str, key: &str, five: i64, week: i64, resets: f64) {
        fsx::write_json(dirs(&self.sb.cca, tool, key).0.join("usage.json"), &quota_doc(tool, key, five, week, resets, now()));
    }

    fn run(&self, args: &[&str]) -> sandbox::Ran {
        let mut cmd = self.sb.helper(args);
        cmd.cwd(&self.repo).timeout(secs(120));
        sandbox::ran(&mut cmd)
    }

    /// `remote-schedule …`（bash 的 `cca schedule` 就是它）：要成的
    fn ok(&self, args: &[&str]) -> String {
        let all: Vec<&str> = ["remote-schedule"].iter().chain(args).copied().collect();
        let r = self.run(&all);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{args:?}：{}", r.out);
        r.out
    }

    /// 要不成的：说的话
    fn no(&self, args: &[&str]) -> String {
        let all: Vec<&str> = ["remote-schedule"].iter().chain(args).copied().collect();
        let r = self.run(&all);
        assert!(r.code != 0 && r.out.is_empty() && !r.err.is_empty(), "{args:?} 该不成：{r:?}");
        r.err
    }

    fn json(&self, args: &[&str]) -> Value {
        json::parse(&self.ok(args)).unwrap()
    }

    /// 建一个会话模板（dir 空的：启动时选）
    fn template(&self, name: &str, tool: &str, dir: &str, args: &[&str]) {
        let all: Vec<&str> = ["remote-template", "add", name, tool, dir, "--"].iter().chain(args).copied().collect();
        let r = self.run(&all);
        assert_eq!(r.code, 0, "{r:?}");
    }

    /// 加一个任务：定在现在这一分钟（从下一次算起，不会马上就跑）
    fn task(&self, name: &str, template: &str, prompt: &str, more: &[&str]) {
        let at = clock(now());
        let args: Vec<&str> =
            ["add", "--template", template, "--name", name, "--prompt", prompt, "--at", &at].iter().chain(more).copied().collect();
        self.ok(&args);
    }

    fn doc(&self, name: &str) -> Value {
        let d = self.json(&["list", "--json"]);
        d["tasks"].list().iter().find(|t| t["name"].str() == name).cloned().unwrap_or_else(|| panic!("没有「{name}」：{d}"))
    }

    /// 这个任务的几次运行，新的在前
    fn runs(&self, name: &str) -> Vec<Value> {
        let d = self.json(&["list", "--json"]);
        d["runs"].list().iter().filter(|r| r["name"].str() == name).cloned().collect()
    }

    /// 等这个任务最近的那一次符合 f；等不到说出它现在的样子
    fn until(&self, name: &str, what: &str, mut f: impl FnMut(&Value) -> bool) -> Value {
        let end = Instant::now() + secs(60);
        loop {
            let r = self.runs(name).into_iter().next();
            if r.as_ref().is_some_and(&mut f) {
                return r.unwrap();
            }
            if Instant::now() > end {
                let agents = fsx::try_read_text(self.sb.home.join("agent.log")).unwrap_or_default();
                panic!("「{name}」没等到{what}：{r:?}\n任务：{}\n起过的：{agents}", self.doc(name));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// 现在跑一次，等它收场
    fn once(&self, name: &str) -> Value {
        let run = self.json(&["run", name, "--json"])["run"].str().to_string();
        self.until(name, "这一次收场", |r| r["id"].str() == run && !r["live"].bool())
    }

    /// 存着的那一份记录，原样
    fn stored(&self, id: &str) -> Value {
        fsx::read_json(self.sb.cca.join("remote").join("schedule").join("runs").join(format!("{id}.json")))
    }

    fn state(&self, name: &str, state: &str) -> Value {
        self.until(name, state, |r| r["state"].str() == state)
    }

    /// 它的会话收场了
    fn over(&self, name: &str) -> Value {
        self.until(name, "收场", |r| !r["live"].bool())
    }

    /// 当成两天没处理过了：现在这一分钟该跑的那一次还没跑
    fn missed(&self, name: &str) {
        let f = self.sb.cca.join("remote").join("schedule").join("tasks.json");
        let mut d = fsx::read_json(&f);
        let Some(Value::List(all)) = d.as_obj_mut().and_then(|o| o.get_mut("tasks")) else { panic!("{d}") };
        let t = all.iter_mut().find(|t| t["name"].str() == name).unwrap();
        t.as_obj_mut().unwrap().insert("done", now() - 2.0 * DAY);
        t.as_obj_mut().unwrap().insert("retry", Value::Null);
        fsx::write_json(&f, &d);
    }

    /// 后台的启动器（前台跑）
    fn launcher(&self) -> Child {
        let mut cmd = self.sb.helper(["remote-launcher", "serve"]);
        cmd.stdin(Stdio::Null).stdout(Stdio::Null).stderr(Stdio::Null);
        cmd.spawn().unwrap()
    }

    /// 假的工具程序一启动记下的那几行（tool、key、args、cwd、env）
    fn agents(&self) -> Vec<Value> {
        let log = fsx::try_read_text(self.sb.home.join("agent.log")).unwrap_or_default();
        log.lines().map(|l| json::parse(l).unwrap()).collect()
    }

    /// 在这台 Mac 上弹过的（标题、副标题、正文、声音）；别的系统上不弹
    fn popups(&self) -> Vec<Vec<String>> {
        let log = fsx::try_read_text(self.sb.home.join("osascript.log")).unwrap_or_default();
        log.lines().map(|l| l.trim_end_matches('|').split('|').map(str::to_string).collect()).collect()
    }

    /// 「拆活」：带着协作的模板，会话是领队，最多两个队员（乙、戊）
    fn lead_template(&self) {
        let dir = text(&self.repo);
        let add =
            ["remote-template", "add", "拆活", "claude", &dir, "--swarm-allow", "claude:乙,codex:戊", "--swarm-max", "2", "--"];
        assert_eq!(self.run(&add).code, 0);
    }

    /// 这一次当领队的那次协作：编号
    fn swarm_of(&self, r: &Value) -> String {
        self.stored(r["id"].str())["swarm"].str().to_string()
    }

    fn swarm_file(&self, id: &str) -> PathBuf {
        self.sb.cca.join("swarm").join(id).join("swarm.json")
    }

    /// 它的第 n 个队员的会话
    fn worker(&self, r: &Value, n: usize) -> String {
        fsx::read_json(self.swarm_file(&self.swarm_of(r)))["workers"].list()[n]["sid"].str().to_string()
    }

    /// 接进这个会话：等到 seen，说几句（空的只看看），等到 then 再离开
    fn attach(&self, sid: &str, seen: &str, said: &str, then: &str) {
        let mut v = Term::start(&mut self.sb.helper(["remote-attach", sid]), 30, 100);
        v.expect(seen);
        if !said.is_empty() {
            v.send(format!("\x1b[200~{said}\x1b[201~\r"));
            v.expect(then);
        }
    }

    /// 停在 `@until 名字` 上的接着做
    fn go(&self, name: &str) {
        fsx::write(self.sb.home.join(name), "");
    }

    /// 说的是它的（副标题里有 who）弹过的
    fn told_of(&self, who: &str) -> Vec<Vec<String>> {
        self.popups().into_iter().filter(|p| p[1].contains(who)).collect()
    }

    /// 弹过这样一条（只在 macOS 上弹）
    fn told(&self, want: [&str; 4]) {
        if cfg!(target_os = "macos") {
            wait_for(&format!("弹出 {want:?}（弹过的：{:?}）", self.popups()), secs(10), || {
                self.popups().iter().any(|p| *p == want)
            });
        }
    }
}

fn quota_doc(tool: &str, key: &str, five: i64, week: i64, resets: f64, at: f64) -> Value {
    let (soon, reset) = (iso(at + 3.0 * HOUR), iso(at + resets));
    let window = |left: i64, at: &str| obj! { "utilization" => 100 - left, "resets_at" => at };
    let usage = match tool {
        "agy" => {
            let one = |w: &str, left: i64, at: &str| {
                obj! { "id" => w, "name" => w, "window" => w, "remaining_fraction" => left as f64 / 100.0, "reset_time" => at }
            };
            let group = obj! { "name" => "Gemini Models", "buckets" => list![one("5h", five, &soon), one("weekly", week, &reset)] };
            obj! { "plan" => "g1-ultra-tier", "groups" => list![group] }
        }
        "codex" => obj! { "plan" => "pro", "five_hour" => window(five, &soon), "seven_day" => window(week, &reset) },
        _ => obj! { "five_hour" => window(five, &soon), "seven_day" => window(week, &reset) },
    };
    let mut d = obj! { "fetchedAtMs" => (at * 1000.0) as i64, "utilization" => usage };
    if tool == "claude" {
        d.as_obj_mut().unwrap().insert("accountUuid", sandbox::email_of(key));
    }
    d
}

fn strs(v: &Value) -> Vec<&str> {
    v.list().iter().map(Value::str).collect()
}

fn tasks_are_kept(t: &mut Ctx) {
    let fx = Fx::new(t);
    assert!(fx.ok(&["list"]).contains("还没有定时任务"));
    let empty = fx.json(&["list", "--json"]);
    assert_eq!((empty["kind"].str(), empty["tasks"].list().len(), empty["running"].as_bool()), ("schedule", 0, Some(false)));
    fx.template("改代码", "claude", &text(&fx.repo), &["--permission-mode", "acceptEdits"]);
    fx.template("哪都行", "codex", "", &[]);
    // 现成的任务：名字、时间、要说的话都有了；是 git 仓库就在单独的分支里做
    let said = fx.ok(&["add", "--template", "改代码", "--preset", "simplify"]);
    assert!(said.starts_with("加好了：「简化新代码」，工作日 03:10\n"), "{said}");
    assert!(said.contains("在单独的分支里做") && said.contains("自动挑") && said.contains("不再问信不信任这个文件夹"), "{said}");
    let d = fx.doc("简化新代码");
    assert_eq!((d["preset"].str(), d["when"].str(), d["branch"].bool(), d["on"].bool()), ("simplify", "工作日 03:10", true, true));
    assert_eq!((d["template_name"].str(), d["tool"].str(), d["dir"].str()), ("改代码", "claude", text(&fx.repo).as_str()));
    assert!(d["prompt"].str().starts_with("/simplify ") && d["account"].is_null() && d["problem"].is_null(), "{d}");
    assert!(d["next_epoch"].f64() > now() && d["next_epoch"].f64() < now() + 3.0 * DAY + 60.0, "{d}");
    // 隔几周一次的：现成的写着两周一次，也能自己说
    assert!(fx.ok(&["add", "--template", "改代码", "--preset", "prompt-audit"]).contains("每两周的周日 03:30"));
    let d = fx.doc("检查提示词");
    assert_eq!((d["weeks"].i64(), d["prompt"].str(), d["branch"].bool()), (2, "/doctor prompt-audit", true), "{d}");
    assert!(d["next_epoch"].f64() < now() + 7.0 * DAY + 60.0, "刚加的从最早的那一次算起：{d}");
    fx.ok(&["edit", "检查提示词", "--at", "4:00"]);
    assert_eq!(fx.doc("检查提示词")["when"].str(), "每两周的周日 04:00");
    fx.ok(&["edit", "检查提示词", "--days", "每四周的周六"]);
    assert_eq!(fx.doc("检查提示词")["when"].str(), "每四周的周六 04:00");
    fx.ok(&["edit", "检查提示词", "--weeks", "1"]);
    assert_eq!(fx.doc("检查提示词")["when"].str(), "每周六 04:00");
    fx.ok(&["rm", "检查提示词"]);
    // 自己写的：好几行从标准输入来；给 App 的只说编号、名字
    let mut cmd =
        fx.sb.helper(["remote-schedule", "add", "--template", "哪都行", "--name", "看看", "--prompt", "-", "--at", "9:00,18:30"]);
    cmd.args(["--days", "一三五", "--dir", "~/项目", "--account", "戊", "--branch", "off", "--json"])
        .cwd("/")
        .input("第一行\n第二行\n");
    let r = sandbox::ran(cmd.timeout(secs(30)));
    let saved = json::parse(&r.out).unwrap_or_else(|e| panic!("{r:?}：{e}"));
    assert_eq!((r.code, saved["kind"].str(), saved["name"].str()), (0, "schedule_saved", "看看"));
    let d = fx.doc("看看");
    assert_eq!(
        (d["id"].str(), d["prompt"].str(), d["when"].str()),
        (saved["id"].str(), "第一行\n第二行", "每周一、三、五 09:00、18:30")
    );
    assert_eq!((d["account_name"].str(), d["branch"].bool(), d["dir"].str()), ("戊", false, text(&fx.repo).as_str()));
    // 改：只改说到的；改了时间从现在重新算
    fx.ok(&["edit", "看看", "--name", "看一看", "--at", "8:00", "--account", "auto"]);
    let d = fx.doc("看一看");
    assert_eq!((d["when"].str(), d["account"].is_null(), d["prompt"].str()), ("每周一、三、五 08:00", true, "第一行\n第二行"));
    // 换成写好了文件夹的模板：任务自己的那个不要了
    fx.ok(&["edit", "看一看", "--template", "改代码"]);
    assert_eq!((fx.doc("看一看")["tool"].str(), fx.doc("看一看")["dir"].str()), ("claude", text(&fx.repo).as_str()));
    // 关、开、列出来、删
    assert!(fx.ok(&["off", "看一看"]).contains("关掉了"));
    let list = fx.ok(&["list"]);
    assert!(list.contains("每周一、三、五 08:00（关着）") && list.contains("下一次："), "{list}");
    assert!(list.contains("后台进程没在运行，到点不会开始"), "{list}");
    assert!(fx.doc("看一看")["next_epoch"].is_null());
    assert!(fx.ok(&["on", "看一看"]).contains("打开了：「看一看」，下一次 "));
    assert!(fx.ok(&["rm", "看一看"]).contains("删掉了"));
    assert_eq!(fx.json(&["list", "--json"])["tasks"].list().len(), 1);
    // 只有自己看得到
    let dir = fx.sb.cca.join("remote").join("schedule");
    assert_eq!((fsx::mode(&dir), fsx::mode(dir.join("tasks.json"))), (0o700, 0o600));
    // 现成的任务：都有名字、说明、时间；只有 Claude Code 能做的没有另外两种的话
    let all = fx.json(&["presets", "--json"]);
    let ids: Vec<&str> = all["presets"].list().iter().map(|p| p["id"].str()).collect();
    assert!(ids.starts_with(&["prompt-audit", "simplify", "docs", "review"]) && ids.len() >= 12, "{ids:?}");
    for p in all["presets"].list() {
        assert!(!p["name"].str().is_empty() && !p["about"].str().is_empty() && !p["days"].list().is_empty(), "{p}");
        assert!(!p["prompts"]["claude"].str().is_empty() && (1..=4).contains(&p["weeks"].i64()), "{p}");
    }
    let only = all["presets"].list().iter().find(|p| p["id"].str() == "permissions").unwrap();
    assert!(only["prompts"].get("codex").is_none(), "{only}");
}

fn what_is_refused(t: &mut Ctx) {
    let fx = Fx::new(t);
    assert!(fx.no(&["add", "--preset", "simplify"]).contains("还没有会话模板"));
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.template("哪都行", "codex", "", &[]);
    fx.template("带着话", "claude", &text(&fx.repo), &["说一句"]);
    let add = |more: &[&str]| {
        let args: Vec<&str> = ["add", "--name", "看看", "--prompt", "x", "--at", "3:00"].iter().chain(more).copied().collect();
        fx.no(&args)
    };
    assert!(add(&[]).contains("要说用哪个会话模板"));
    assert!(add(&["--template", "没有的"]).contains("没有叫「没有的」的会话模板"));
    assert!(add(&["--template", "带着话"]).contains("已经有一句话了"));
    assert!(add(&["--template", "改代码", "--days", "哪天"]).contains("看不懂是哪几天"));
    assert!(add(&["--template", "改代码", "--weeks", "9"]).contains("看不懂是几周一次"));
    assert!(add(&["--template", "改代码", "--dir", "/"]).contains("写好了在"));
    assert!(add(&["--template", "改代码", "--account", "没有的"]).contains("没有的"));
    assert!(add(&["--template", "改代码", "--what", "x"]).contains("不认识的选项"));
    assert!(add(&["--template", "哪都行"]).contains("加上 --dir"));
    assert!(add(&["--template", "哪都行", "--dir", "/没有"]).contains("没有这个文件夹"));
    assert!(add(&["--template", "哪都行", "--dir", "/", "--branch", "on"]).contains("不在 git 仓库里"));
    // 手机上建的：只能在授权目录里
    assert!(add(&["--template", "哪都行", "--dir", &text(&fx.repo), "--by", "手机"]).contains("授权目录"));
    assert!(fx.no(&["add", "--template", "改代码", "--name", "看看", "--prompt", "x"]).contains("要说几点开始"));
    assert!(fx.no(&["add", "--template", "改代码", "--name", "看看", "--prompt", "x", "--at", "25:00"]).contains("看不懂这个时间"));
    assert!(fx.no(&["add", "--template", "改代码", "--at", "3:00"]).contains("要说做什么"));
    assert!(fx.no(&["add", "--template", "改代码", "--preset", "没有的"]).contains("没有叫「没有的」的现成任务"));
    let codex = ["add", "--template", "哪都行", "--dir", "/", "--preset", "permissions"];
    assert!(fx.no(&codex).contains("只有 Claude Code 能做"));
    let commits = ["add", "--template", "哪都行", "--dir", "/", "--preset", "simplify"];
    assert!(fx.no(&commits).contains("没有 {新提交} 可看"));
    assert!(fx.no(&["edit", "没有的", "--at", "3:00"]).contains("没有叫「没有的」的定时任务"));
    assert!(fx.no(&["run", "没有的"]).contains("没有叫「没有的」的定时任务"));
    assert!(fx.no(&["log", "没有的"]).contains("没有叫「没有的」的定时任务"));
    assert!(fx.no(&["open", "没有的"]).contains("没有这一次运行"));
    assert!(fx.no(&["merge", "没有的"]).contains("没有这一次运行"));
    assert!(fx.no(&["drop", "没有的"]).contains("没有这一次运行"));
    assert!(fx.no(&["什么"]).contains("用法"));
    fx.task("看看", "改代码", "x", &[]);
    let again = ["add", "--template", "改代码", "--name", "看看", "--prompt", "x", "--at", "3:00"];
    assert!(fx.no(&again).contains("已经有叫「看看」的定时任务了"));
    assert!(fx.no(&["edit", "看看", "--preset", "simplify"]).contains("不能换现成的任务"));
    // 模板没了：说出来，不能现在跑
    assert_eq!(fx.run(&["remote-template", "rm", "改代码"]).code, 0);
    let d = fx.doc("看看");
    assert_eq!((d["problem"].str(), d["template_name"].is_null(), d["tool"].is_null()), ("no_template", true, true));
    assert!(fx.ok(&["list"]).contains("跑不了：它的会话模板没有了"));
    assert!(fx.no(&["run", "看看"]).contains("它的会话模板没有了"));
    assert!(fx.ok(&["log"]).contains("还没跑过"));
}

/// 还没有会话模板：说用哪个工具就行，照它自己的设置建一个，后面加的接着用它
fn without_a_template(t: &mut Ctx) {
    let fx = Fx::new(t);
    let dir = text(&fx.repo);
    let names = || {
        let d = json::parse(&fx.run(&["remote-template", "list", "--json"]).out).unwrap();
        d["templates"].list().iter().map(|t| format!("{}:{}", t["tool"].str(), t["name"].str())).collect::<Vec<_>>()
    };
    // 没加成的不留下模板
    assert!(fx.no(&["add", "--tool", "agy", "--dir", "/", "--preset", "simplify"]).contains("没有 {新提交} 可看"));
    assert!(fx
        .no(&["add", "--tool", "什么", "--dir", &dir, "--preset", "simplify"])
        .contains("--tool 后面是 claude、codex 或者 agy"));
    assert!(names().is_empty());
    let said = fx.ok(&["add", "--tool", "codex", "--dir", &dir, "--preset", "simplify"]);
    assert!(said.contains("会话：照模板「定时任务 Codex」启动 Codex（刚建的"), "{said}");
    let said = fx.ok(&["add", "--tool", "codex", "--dir", &dir, "--preset", "docs"]);
    assert!(said.contains("会话：照模板「定时任务 Codex」启动 Codex\n"), "{said}");
    assert_eq!(names(), ["codex:定时任务 Codex"]);
    let d = fx.doc("文档和代码对一遍");
    assert_eq!((d["tool"].str(), d["template_name"].str(), d["dir"].str()), ("codex", "定时任务 Codex", dir.as_str()));
    // 这个名字让别的占了（写好了文件夹的不能给任务用）：后面编个号
    fx.template("定时任务 Claude Code", "claude", &dir, &[]);
    fx.ok(&["add", "--tool", "claude", "--dir", &dir, "--preset", "simplify", "--name", "又一个"]);
    fx.ok(&["add", "--tool", "claude", "--dir", &dir, "--preset", "simplify", "--name", "再一个"]);
    assert_eq!(names(), ["codex:定时任务 Codex", "claude:定时任务 Claude Code", "claude:定时任务 Claude Code 2"]);
    let both = ["add", "--tool", "claude", "--template", "定时任务 Codex", "--dir", &dir, "--preset", "docs"];
    assert!(fx.no(&both).contains("--template 和 --tool 只写一个"));
    assert!(fx.no(&["edit", "又一个", "--tool", "codex"]).contains("用 --template 换模板"));
}

fn which_account_does_it(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.template("聊天", "codex", &text(&fx.repo), &[]);
    let order = |tpl: &str| {
        let d = fx.json(&["pick", tpl, "--json"]);
        let all: Vec<(String, bool, String, String)> = d["accounts"]
            .list()
            .iter()
            .map(|a| (a["account"].str().to_string(), a["usable"].bool(), a["code"].str().to_string(), a["why"].str().to_string()))
            .collect();
        (all, d["none"].as_str().map(str::to_string))
    };
    let names = |all: &[(String, bool, String, String)]| all.iter().filter(|a| a.1).map(|a| a.0.clone()).collect::<Vec<_>>();
    // 列表里也说现在会用哪个（只看记着的额度，不查）；指定了账号的没有这一项
    fx.task("自动的", "改代码", "x", &[]);
    fx.task("指定的", "改代码", "x", &["--account", "乙"]);
    let d = fx.doc("自动的");
    assert_eq!((d["pick"]["account"].str(), d["pick"]["why"].str()), ("甲", "本周还剩 80%"), "{d}");
    // 本周剩得多的在前；基础套餐、没登录的不用
    fx.quota("claude", A, 80, 90, 5.0 * DAY);
    fx.quota("claude", B, 80, 45, 5.0 * DAY);
    let (all, none) = order("改代码");
    assert_eq!((names(&all), none), (vec!["甲".to_string(), "乙".to_string()], None), "{all:?}");
    assert_eq!(all[0].3, "本周还剩 90%");
    let pick = fx.doc("自动的")["pick"].clone();
    assert_eq!((pick["account"].str(), pick["why"].str(), pick["none"].is_null()), ("甲", "本周还剩 90%", true), "{pick}");
    assert!(pick["plan"].str() == "Ultra" && fx.doc("指定的")["pick"].is_null(), "{pick}");
    // 还没有模板的也问得了：照这个工具自己的设置
    let d = fx.json(&["pick", "--tool", "claude", "--json"]);
    assert_eq!((d["accounts"].list()[0]["account"].str(), d["none"].is_null()), ("甲", true), "{d}");
    let why =
        |all: &[(String, bool, String, String)], who: &str| all.iter().find(|a| a.0 == who).map(|a| (a.2.clone(), a.3.clone()));
    assert_eq!(why(&all, "丙").unwrap().0, "basic");
    assert!(why(&all, "丙").unwrap().1.starts_with("基础套餐（"), "{all:?}");
    assert_eq!(why(&all, "丁").unwrap(), ("login".to_string(), "没登录".to_string()));
    // 本周的额度 24 小时内就重置的先用：不用就作废了
    fx.quota("claude", B, 80, 45, 10.0 * HOUR);
    let (all, _) = order("改代码");
    assert_eq!(names(&all), ["乙", "甲"]);
    assert!(all[0].3.starts_with("本周的额度") && all[0].3.ends_with("后重置，还剩 45%"), "{all:?}");
    // 剩得不够做完一件事的不用
    fx.quota("claude", B, 20, 45, 10.0 * HOUR);
    fx.quota("claude", A, 80, 10, 5.0 * DAY);
    let (all, none) = order("改代码");
    assert!(names(&all).is_empty(), "{all:?}");
    assert_eq!(why(&all, "乙").unwrap(), ("quota".to_string(), "5 小时的额度只剩 20%".to_string()));
    assert_eq!(why(&all, "甲").unwrap(), ("quota".to_string(), "本周的额度只剩 10%".to_string()));
    assert!(none.unwrap().starts_with("额度都不够了（「"));
    let said = fx.ok(&["pick", "改代码"]);
    assert!(said.contains("现在没有能用的：") && said.contains("不用："), "{said}");
    // 指定了账号的不看套餐，只看还有没有
    let d = fx.json(&["pick", "改代码", "--account", "丙", "--json"]);
    let one = &d["accounts"].list()[0];
    assert_eq!((one["account"].str(), one["usable"].bool(), one["why"].str()), ("丙", true, "指定的账号"));
    fx.quota("claude", P, 80, 1, 5.0 * DAY);
    let d = fx.json(&["pick", "改代码", "--account", "丙", "--json"]);
    assert_eq!((d["accounts"].list()[0]["usable"].bool(), d["accounts"].list()[0]["code"].str()), (false, "quota"));
    // ChatGPT 的登录里写着订阅这一期到哪天：快到期的先用，别看它剩得少
    fx.quota("codex", X, 80, 95, 5.0 * DAY);
    fx.quota("codex", Y, 80, 50, 5.0 * DAY);
    let (all, _) = order("聊天");
    assert_eq!(names(&all), ["庚", "戊"]);
    assert!(all[0].3.starts_with("订阅这一期 ") && all[0].3.ends_with(" 到期，本周还剩 50%"), "{all:?}");
    // 头一个的额度是很久以前查的：先重新查一次再排
    let old = quota_doc("claude", A, 80, 95, 5.0 * DAY, now() - 2.0 * HOUR);
    let file = dirs(&fx.sb.cca, "claude", A).0.join("usage.json");
    fsx::write_json(&file, &old);
    fx.quota("claude", B, 80, 60, 5.0 * DAY);
    fsx::write_json(fx.sb.home.join("fresh.json"), &quota_doc("claude", A, 80, 30, 5.0 * DAY, now()));
    fsx::write(fx.sb.home.join("fresh.to"), text(&file));
    let (all, _) = order("改代码");
    assert_eq!(names(&all), ["乙", "甲"], "{all:?}");
    assert_eq!(fsx::read_text(fx.sb.home.join("usage.log")).trim(), format!("usage {A} --json"), "只重新查头一个");
}

fn a_task_starts_on_time(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.quota("claude", A, 80, 90, 5.0 * DAY);
    fx.quota("claude", B, 80, 40, 10.0 * HOUR);
    fx.template("改代码", "claude", &text(&fx.repo), &["--permission-mode", "acceptEdits"]);
    let prompt = "@write notes/a.txt 甲乙\n@reply 整理好了：多了一份笔记";
    fx.task("整理", "改代码", prompt, &[]);
    let mut l = fx.launcher();
    wait_for("启动器在跑", secs(10), || fx.json(&["list", "--json"])["running"].bool());
    // 刚加的：现在这一分钟的不补
    std::thread::sleep(secs(3));
    assert!(fx.runs("整理").is_empty());
    // 两天没跑了（电脑关着）：只补最近的那一次。用快重置的那个账号，在单独的分支里做
    fx.missed("整理");
    let due = (now() / 60.0).floor() * 60.0;
    let r = fx.state("整理", "done");
    assert!(!r["manual"].bool() && (r["due_epoch"].f64() - due).abs() <= 60.0, "{r}");
    assert_eq!((r["account"].str(), r["account_key"].str(), r["files"].i64()), ("乙", B, 1), "{r}");
    assert!(r["why"].str().contains("重置") && r["plan"].str().contains("Max"), "{r}");
    assert_eq!(r["said"].str(), "整理好了：多了一份笔记");
    let (branch, dir) = (r["branch"].str().to_string(), PathBuf::from(r["dir"].str()));
    assert!(
        branch.starts_with("cca-schedule/") && dir.starts_with(fx.repo.join(".cca-schedule")) || dir.ends_with(r["id"].str()),
        "{r}"
    );
    // 提交在它的分支里；main、正在改的文件都没动
    let show = fx.git(&["show", "--name-only", "--format=%s", &branch]);
    assert_eq!(
        show.lines().filter(|l| !l.is_empty()).collect::<Vec<_>>(),
        ["定时任务 整理：整理好了：多了一份笔记", "notes/a.txt"]
    );
    assert!(fx.git(&["rev-parse", &branch]).starts_with(r["commit"].str()), "{r}");
    assert_eq!((fx.git(&["log", "--format=%s", "main"]).trim(), fx.git(&["status", "--porcelain"]).as_str()), ("起头", ""));
    // 起的是什么：这一次的会话编号、没有人看着的规矩、模板的参数、那句话；环境只带该带的
    let a = &fx.agents()[0];
    assert_eq!(
        (a["tool"].str(), a["key"].str(), a["cwd"].str()),
        ("claude", B, text(&std::fs::canonicalize(&dir).unwrap()).as_str())
    );
    let args = strs(&a["args"]);
    assert_eq!((args[0], args[1], args[2]), ("--session-id", r["session"].str(), "--append-system-prompt"));
    assert!(args[3].contains("没有人看着") && args[3].contains(&format!("在分支 {branch} 上")), "{args:?}");
    assert_eq!(args[4..], ["--permission-mode", "acceptEdits", "--", prompt]);
    let env = a["env"].obj();
    let var = |k: &str| env.get(k).map(Value::str);
    assert_eq!(var("CCA_SCHEDULED"), Some(format!("{}:sf", r["id"].str()).as_str()), "认 StopFailure 的版本");
    assert_eq!((var("CCA_REMOTE"), var("LAUNCHER_ONLY")), (Some("1"), None));
    // 说一声：头一句、改了几个文件
    fx.told(["Claude Code 做完了", "定时任务 整理 · 乙", "整理好了：多了一份笔记（改了 1 个文件）", "Glass"]);
    // 没人接着：过一会儿自己收场，之后还能续接
    let r = fx.over("整理");
    assert_eq!((r["state"].str(), r["open"].str()), ("done", "resume"), "{r}");
    assert!(r["over_epoch"].f64() >= r["began_epoch"].f64(), "{r}");
    assert_eq!(fx.runs("整理").len(), 1, "同一次不跑第二遍");
    // 什么都没改：分支、worktree 不留下
    fx.ok(&["edit", "整理", "--prompt", "@reply 没有要改的"]);
    fx.missed("整理");
    let r =
        fx.until("整理", "第二次做完", |r| r["said"].str() == "没有要改的" && !r["live"].bool() && r["branch"].is_null());
    assert_eq!((r["state"].str(), r["files"].i64(), r["branch"].is_null()), ("done", 0, true), "{r}");
    assert_eq!(fx.git(&["branch", "--list", "cca-schedule/*"]).lines().count(), 1, "只有头一次的");
    assert_eq!(fx.git(&["worktree", "list"]).lines().count(), 1, "上一次的 worktree 在下一次开始时收走");
    // 都关掉了，也没有配对的手机：启动器自己退出
    fx.ok(&["off", "整理"]);
    let end = l.wait_timeout(secs(30)).unwrap();
    assert!(end.is_some_and(|e| e.success()), "启动器该自己退出");
}

fn running_it_by_hand(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.task("看看", "改代码", "@sleep 4\n@reply 看了 {上次} 以来的", &["--branch", "off"]);
    let r = fx.run(&["remote-schedule", "run", "看看", "--wait"]);
    assert_eq!(r.code, 0, "{r:?}");
    assert!(r.out.starts_with("在做。看着它做：cca schedule open "), "{r:?}");
    assert!(r.err.contains("在挑账号") && r.err.contains("启动（本周还剩 "), "{r:?}");
    let first = fx.state("看看", "working");
    assert!(first["manual"].bool() && first["due_epoch"].is_null() && first["open"].str() == "attach", "{first}");
    assert_eq!(
        (first["dir"].str(), first["branch"].is_null()),
        (text(&fx.repo).as_str(), true),
        "没开单独的分支：就在那个文件夹里"
    );
    let (id, sid) = (first["id"].str().to_string(), first["sid"].str().to_string());
    assert_eq!(fx.ok(&["open", &id[..6]]).trim(), format!("attach {sid}"));
    // 还在做的时候：不再起第二个，也不让删
    let run = fx.json(&["run", "看看", "--json"]);
    let second = fx.until("看看", "第二次", |r| r["id"].str() == run["run"].str() && r["state"].str() == "skipped");
    assert_eq!((second["code"].str(), second["text"].str(), second["live"].bool()), ("busy", "上一次还在做", false));
    assert!(fx.no(&["rm", "看看"]).contains("正在跑"));
    let done = |id: &str| {
        let r = json::parse(&fx.ok(&["log", id, "--json"])).unwrap();
        (r["state"].str() == "done" && !r["live"].bool()).then_some(r)
    };
    let one = wait_for("头一次做完、收场", secs(40), || done(&id));
    // 头一次没有「上次」：照它隔多久一次往前算（每天一次）
    let want = |t: f64| iso(t)[..16].replace('T', " ");
    let at = one["at_epoch"].f64();
    let said = [want(at - DAY), want(at - DAY - 60.0)].map(|d| format!("看了 {d} 以来的"));
    assert!(said.iter().any(|s| s == one["said"].str()), "{one}");
    assert_eq!(fx.ok(&["open", &id]).trim(), format!("resume claude {}", one["session"].str()));
    let log = fx.ok(&["log", "看看"]);
    assert!(log.contains(&id[..6]) && log.contains("做完了") && log.contains("没开始：上一次还在做"), "{log}");
    let whole = fx.ok(&["log", &id]);
    assert!(whole.contains("账号：") && whole.contains("文件夹：") && whole.contains("说的话："), "{whole}");
    // 第二次：「上次」是头一次开始的时候
    fx.ok(&["edit", "看看", "--prompt", "@reply 接着 {上次} 的"]);
    let run = fx.json(&["run", "看看", "--json"])["run"].str().to_string();
    let two = wait_for("第二次做完", secs(40), || done(&run));
    assert_eq!(two["said"].str(), format!("接着 {} 的", want(at)));
    assert!(fx.ok(&["rm", "看看"]).contains("删掉了"));
    assert!(fx.json(&["list", "--json"])["runs"].list().is_empty());
}

/// 做的是新提交的事：没有新提交不起会话，有了只看上一次开始以后的
fn only_new_commits(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.task("看提交", "改代码", "@reply 看了 {新提交}", &[]);
    let head = || fx.git(&["rev-parse", "--short", "HEAD"]).trim().to_string();
    let commit = |name: &str| {
        fsx::write(fx.repo.join(name), "x\n");
        fx.git(&["add", name]);
        fx.git(&["commit", "-q", "-m", name]);
        head()
    };
    let first = head();
    // 有人点的：没有也当场说
    let r = fx.once("看提交");
    assert_eq!((r["state"].str(), r["code"].str(), r["text"].str()), ("skipped", "nothing_new", "没有新提交，不用跑"), "{r}");
    fx.told(["定时任务没开始", "看提交", "没有新提交，不用跑", "Ping"]);
    let a = commit("a.txt");
    let r = fx.once("看提交");
    assert_eq!((r["state"].str(), r["said"].str()), ("done", format!("看了 {first}..{a}").as_str()), "{r}");
    // 到点的：不起会话、不说，记一笔；接连几次只留最近的一笔
    let mut l = fx.launcher();
    let (told, before) = (fx.popups().len(), fx.agents().len());
    fx.missed("看提交");
    let r = fx.state("看提交", "skipped");
    assert_eq!((r["code"].str(), r["manual"].bool()), ("nothing_new", false), "{r}");
    fx.missed("看提交");
    fx.until("看提交", "又一次", |x| x["id"].str() != r["id"].str() && x["state"].str() == "skipped");
    assert!(!fx.runs("看提交").iter().any(|x| x["id"].str() == r["id"].str()), "只留最近的一笔");
    assert_eq!((fx.popups().len(), fx.agents().len()), (told, before));
    // 有了：只看上一次以后的
    commit("b.txt");
    let c = commit("c.txt");
    fx.missed("看提交");
    let r = fx.until("看提交", "看新的", |r| r["state"].str() == "done" && !r["live"].bool() && !r["manual"].bool());
    assert_eq!(r["said"].str(), format!("看了 {a}..{c}"));
    let _ = l.kill();
    // 有人点的、没有新的：把上一轮的再看一遍
    assert_eq!(fx.once("看提交")["said"].str(), format!("看了 {first}..{c}"));
}

/// 单独的分支里改的：攒了三次没处理就先不跑，合并、不要了以后接着来
fn changes_that_wait(t: &mut Ctx) {
    let mut fx = Fx::new(t);
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.task("整理", "改代码", "x", &[]);
    let write = |fx: &Fx, n: &str| {
        fx.ok(&["edit", "整理", "--prompt", &format!("@write {n}.txt {n}\n@reply 加了 {n}")]);
    };
    let made: Vec<Value> = ["1", "2", "3"]
        .iter()
        .map(|n| {
            write(&fx, n);
            let r = fx.once("整理");
            assert_eq!((r["state"].str(), r["files"].i64(), r["decide"].bool()), ("done", 1, true), "{r}");
            assert_eq!((r["onto"].str(), r["fate"].is_null()), ("main", true), "{r}");
            r
        })
        .collect();
    let id = |n: usize| made[n]["id"].str();
    assert!(fx.ok(&["list"]).contains("做完了，改了 1 个文件（还没合并）"));
    assert!(fx.ok(&["log", id(0)]).contains(&format!("cca schedule merge {}", &id(0)[..6])));
    // 到点了也先不跑，说一声；接连几次只说头一次
    let mut l = fx.launcher();
    let before = fx.agents().len();
    fx.missed("整理");
    let r = fx.state("整理", "skipped");
    assert!(r["code"].str() == "pending" && r["text"].str().starts_with("前 3 次的改动还没处理（最近的是 cca-schedule/"), "{r}");
    if cfg!(target_os = "macos") {
        wait_for("说一声", secs(10), || fx.popups().iter().any(|p| p[0] == "定时任务没开始" && p[1] == "整理"));
    }
    let told = fx.popups().len();
    fx.missed("整理");
    fx.until("整理", "又一次", |x| x["id"].str() != r["id"].str() && x["state"].str() == "skipped");
    assert_eq!((fx.popups().len(), fx.agents().len()), (told, before));
    let _ = l.kill();
    // 合并一个、不要一个、自己用 git 合一个
    // 两边一起点的：合了一次，另一边说已经合并了
    let both = std::thread::scope(|s| {
        let go = || fx.run(&["remote-schedule", "merge", &id(0)[..6]]);
        [s.spawn(go), s.spawn(go)].map(|t| t.join().unwrap())
    });
    let (did, late): (Vec<_>, Vec<_>) = both.iter().partition(|r| r.code == 0);
    assert!(did.len() == 1 && late.len() == 1 && late[0].err.contains("已经合并了"), "{both:?}");
    assert!(did[0].out.starts_with("合并进 main 了：「整理」") && did[0].out.contains("没有推送"), "{both:?}");
    assert!(fx.repo.join("1.txt").exists());
    let show = fx.ok(&["drop", "--show", id(1)]);
    assert!(show.starts_with(&format!("{}\t「整理」", id(1))) && show.contains("那一次改的 1 个文件"), "{show}");
    assert!(fx.ok(&["drop", id(1)]).starts_with("删掉了："));
    assert!(fx.no(&["drop", id(1)]).contains("已经不要了") && !fx.repo.join("2.txt").exists());
    fx.git(&["merge", "-q", "--no-edit", made[2]["branch"].str()]);
    // 又能跑了；自己合的那个认了出来，分支都收掉了
    fx.sb.set_env("CCA_JOB_AFTER", "600");
    write(&fx, "4");
    fx.json(&["run", "整理", "--json"]);
    let r = fx.until("整理", "做完", |r| r["said"].str() == "加了 4" && r["state"].str() == "done");
    let fate = |n: usize| fx.runs("整理").iter().find(|r| r["id"].str() == id(n)).map(|r| r["fate"].str().to_string());
    assert_eq!([fate(0), fate(1), fate(2)].map(Option::unwrap), ["merged", "dropped", "merged"]);
    assert_eq!(fx.git(&["branch", "--list", "cca-schedule/*"]).lines().count(), 1, "只剩刚跑的这一次的");
    // 做完了、会话还开着：先结束它再合并，之后还能续接
    assert!(r["live"].bool() && r["decide"].bool() && r["open"].str() == "attach", "{r}");
    assert!(fx.ok(&["merge", "整理"]).starts_with("合并进 main 了"), "写任务的名字是它最近的一次");
    let r = fx.runs("整理").remove(0);
    assert_eq!((r["live"].bool(), r["state"].str(), r["fate"].str(), r["open"].str()), (false, "done", "merged", "resume"), "{r}");
    assert_eq!(fx.git(&["worktree", "list"]).lines().count(), 1);
    assert_eq!(fx.git(&["status", "--porcelain"]), "");
    // 没有发现、没有改动：不说
    fx.sb.set_env("CCA_JOB_AFTER", "1");
    fx.ok(&["edit", "整理", "--prompt", "@reply 没有发现"]);
    let told = fx.popups().len();
    let r = fx.once("整理");
    assert_eq!((r["state"].str(), r["said"].str(), r["decide"].bool()), ("done", "没有发现", false), "{r}");
    std::thread::sleep(secs(1));
    assert_eq!(fx.popups().len(), told, "{:?}", fx.popups());
    // 删任务：还没处理的分支留着，说在哪
    write(&fx, "5");
    let left = fx.once("整理")["branch"].str().to_string();
    let said = fx.ok(&["rm", "整理"]);
    assert!(said.contains(&format!("还没合并的分支还在：{left}（在 ")), "{said}");
    assert_eq!(fx.git(&["branch", "--list", "cca-schedule/*"]).trim(), left);
    assert_eq!(fx.git(&["worktree", "list"]).lines().count(), 1);
}

fn what_stops_a_run(t: &mut Ctx) {
    let mut fx = Fx::new(t);
    fx.sb.set_env("CCA_JOB_ASK", "3");
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    // 要确认：停下来等你，说一声；一直没人来就收场，它在的分支没改过，不留
    fx.task("要问", "改代码", "@ask", &[]);
    fx.json(&["run", "要问", "--json"]);
    let r = fx.state("要问", "ask");
    assert!(r["live"].bool() && r["open"].str() == "attach", "{r}");
    if cfg!(target_os = "macos") {
        let p = wait_for("说一声", secs(10), || fx.popups().into_iter().next());
        assert!(p[0].starts_with("Claude Code ") && p[1].starts_with("定时任务 要问 · "), "{p:?}");
    }
    let r = fx.over("要问");
    assert_eq!((r["state"].str(), r["code"].str()), ("failed", "unanswered"), "{r}");
    assert!(!r["text"].is_null(), "{r}");
    // 额度用完了
    fx.task("用完", "改代码", "@limit", &[]);
    fx.json(&["run", "用完", "--json"]);
    let r = fx.over("用完");
    assert_eq!((r["state"].str(), r["code"].str()), ("failed", "quota"), "{r}");
    if cfg!(target_os = "macos") {
        let one = wait_for("说一声", secs(10), || fx.popups().into_iter().find(|p| p[1].starts_with("定时任务 用完")));
        assert!(!one[0].ends_with("做完了"), "{one:?}");
    }
    // 做到一半程序没了：改过的照样提交，说一声
    fx.task("没了", "改代码", "@write half.txt 一半\n@sleep 1\n@quit 3", &[]);
    fx.json(&["run", "没了", "--json"]);
    let r = fx.over("没了");
    assert_eq!((r["state"].str(), r["code"].str(), r["files"].i64()), ("failed", "exited", 1), "{r}");
    assert!(!r["branch"].is_null() && !r["commit"].is_null() && r["text"].str().contains("退出码 3"), "{r}");
    fx.told(["定时任务没做完", &format!("定时任务 没了 · {}", r["account"].str()), r["text"].str(), "Ping"]);
    // 做到一半有人结束了它：一样留着改动；不换账号再起，也不用告诉他
    fx.task("结束", "改代码", "@write stop.txt 一半\n@hang", &[]);
    fx.json(&["run", "结束", "--json"]);
    let r = fx.state("结束", "working");
    wait_for("文件写好了", secs(10), || Path::new(r["dir"].str()).join("stop.txt").exists());
    let (told, before) = (fx.popups().len(), fx.agents().len());
    assert_eq!(fx.run(&["remote-end", &r["sid"].str()[..12]]).code, 0);
    let r = fx.over("结束");
    assert_eq!((r["state"].str(), r["code"].str(), r["files"].i64()), ("failed", "ended", 1), "{r}");
    std::thread::sleep(secs(1));
    assert_eq!((fx.popups().len(), fx.agents().len()), (told, before));
}

/// 停下来了、没有钩子来说的：启动时问的哪一样上、你关了钩子的确认框上，都算在等你，说一声；你打断了的（在确认框上选了「不许」、做到一半按 Esc）照
/// 会话记录认，收场，改了的留着，不用再告诉你
fn stops_nobody_reports(t: &mut Ctx) {
    let mut fx = Fx::new(t);
    fx.sb.set_env("CCA_JOB_STUCK", "2").set_env("CCA_JOB_QUIET", "4");
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.template("写代码", "codex", &text(&fx.repo), &[]);
    let waits = |name: &str, head: &str, last: &str| {
        let r = fx.state(name, "ask");
        assert!(r["text"].str().starts_with(head) && r["text"].str().contains(last), "{r}");
        if cfg!(target_os = "macos") {
            wait_for("说一声", secs(10), || fx.told_of(name).len() == 1); // 弹的是另一个进程：不等它，后面那一条可能先到
        }
        r["sid"].str().to_string()
    };
    fx.task("开头问", "改代码", "@dialog 要不要信任这个文件夹\n@reply 好了", &[]);
    fx.json(&["run", "开头问", "--json"]);
    let sid = waits("开头问", "打开了，但一直没开始做，停在：\n", "要不要信任这个文件夹");
    fx.attach(&sid, "要不要信任这个文件夹", "1", "<done 1>");
    let r = fx.over("开头问");
    assert_eq!((r["state"].str(), r["said"].str()), ("done", "好了"), "{r}");
    fx.task("悄悄问", "改代码", "@write 一.txt 一\n@ask quiet", &[]);
    fx.json(&["run", "悄悄问", "--json"]);
    let sid = waits("悄悄问", "停在确认上：\n", "<ask 1>");
    fx.attach(&sid, "<ask 1>", "@no", "<no 1>");
    let cut = |r: Value| {
        let got = (r["state"].str(), r["code"].str(), r["text"].str(), r["files"].i64());
        assert!(got == ("failed", "failed", "这一轮被打断了", 1) && !r["commit"].is_null(), "{r}");
    };
    cut(fx.over("悄悄问"));
    fx.task("打断", "写代码", "@write 二.txt 二\n@esc", &[]);
    cut(fx.once("打断"));
    if cfg!(target_os = "macos") {
        let told = ["开头问", "悄悄问", "打断"].map(|n| fx.told_of(n).iter().map(|p| p[0].clone()).collect::<Vec<_>>());
        assert_eq!(told, [vec!["定时任务在等你", "Claude Code 做完了"], vec!["定时任务在等你"], vec![]], "{:?}", fx.popups());
    }
}

/// 模板带着协作的，会话当领队：它派完活就停下了，队员还在做的不算做完（关了它，队员也跟着没了）；队员停下来等人就是在等你。队员的改动没合进来的
/// 说一声，留着，领队要了的（`swarm_commit`）cca 合进这一次的分支；收拾干净了，那次协作的记录也不留
fn a_lead_and_its_workers(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.lead_template();
    let prompt = "@start codex 戊 @sleep 5；@write 队员.txt 队员写的；@reply 写好了\n@start claude 乙 @write 二.txt 要的\n@take w2\n@reply 派出去了";
    fx.task("拆开做", "拆活", prompt, &["--account", "甲"]);
    let r = fx.once("拆开做");
    assert_eq!((r["state"].str(), r["said"].str(), r["files"].i64()), ("done", "派出去了", 1), "{r}");
    assert_eq!(fx.git(&["show", &format!("{}:二.txt", r["branch"].str())]).trim(), "要的");
    let loose = r["text"].str();
    assert!(loose.starts_with("队员 w1 的改动没合进来，在 ") && loose.ends_with("（没提交）"), "{r}");
    let (lead, worker) = (fx.agents()[0].clone(), fx.agents()[1].clone());
    assert!(strs(&lead["args"]).concat().contains("它们那里也没有人看着"), "{lead}");
    assert!(Path::new(worker["cwd"].str()).join("队员.txt").exists() && worker["key"].str() == X, "{worker}");
    // 它做完了（看板上有它的结果）才收场的；它做完了不弹，领队的那一条说了
    let kept = fx.swarm_of(&r);
    let board = json::parse(&fx.run(&["swarm-board", &kept, "--json"]).out).unwrap();
    assert!(board["entries"].list().iter().any(|e| e["by"].str() == "w1" && e.to_string().contains("写好了")), "{board}");
    fx.told(["Claude Code 做完了", "定时任务 拆开做 · 甲", "派出去了（改了 1 个文件，没收好，看这一次的记录）", "Glass"]);
    assert!(fx.told_of("队员").is_empty(), "{:?}", fx.popups());
    // 队员停在确认上：领队还在做的时候不叫你（它会去管），它也停下了才说；从队员的宿主推（手机上点开就是那个会话），说清楚要接进谁的会话
    let prompt = "@start claude 乙 @sleep 1；@ask\n@until 领队停\n@reply 在等队员";
    fx.task("要确认的", "拆活", prompt, &["--account", "甲"]);
    fx.json(&["run", "要确认的", "--json"]);
    let id = fx.swarm_of(&fx.state("要确认的", "working"));
    let sid = wait_for("派出去了", secs(20), || {
        fsx::read_json(fx.swarm_file(&id))["workers"].list().first().map(|w| w["sid"].str().to_string())
    });
    let mut near = Near::new(t, &fx.sb.cca, &sid);
    wait_for("队员停下来了", secs(20), || {
        let d = json::parse(&fx.run(&["swarm-list", "--json"]).out).unwrap();
        d["swarms"].list().iter().any(|s| s["id"].str() == id && s["workers"].list()[0]["state"].str() == "ask")
    });
    std::thread::sleep(secs(2)); // 一秒问一圈：问到过了
    assert_eq!((fx.runs("要确认的")[0]["state"].str(), fx.told_of("要确认的").len()), ("working", 0), "领队还在做");
    fx.go("领队停");
    let r = fx.state("要确认的", "ask");
    let n = near.note();
    assert_eq!((n["title"].str(), n["subtitle"].str()), ("Claude Code 在等你", "定时任务 要确认的 · 队员 w1"), "{n}");
    assert_eq!(r["text"].str(), format!("接进队员 w1 的会话去答：{}", n["body"].str()));
    assert!(!n["body"].str().is_empty() && r["live"].bool(), "{r}");
    assert_eq!(fx.stored(r["id"].str())["who"].str(), format!("claude:{B}"));
    drop(near);
    // 接进去答了：队员接着做，这一次就又在做了；它做完了，这一次也就做完了
    fx.attach(&sid, "<ask 1>", "@until 队员做\n@reply 答了", "<turn 2>");
    fx.state("要确认的", "working");
    fx.go("队员做");
    let r = fx.over("要确认的");
    assert_eq!((r["state"].str(), r["said"].str(), r["text"].is_null()), ("done", "在等队员", true), "{r}");
    // 直接在你的文件夹里做的：没有单独的分支要合，队员的改动在哪照样说清楚
    let prompt = "@start codex 戊 @write 三.txt 三；@reply 好了\n@reply 交出去了";
    fx.task("直接做", "拆活", prompt, &["--account", "甲", "--branch", "off"]);
    let r = fx.once("直接做");
    assert_eq!((r["state"].str(), r["said"].str(), r["branch"].is_null()), ("done", "交出去了", true), "{r}");
    let at = fsx::read_json(fx.swarm_file(&fx.swarm_of(&r)))["workers"].list()[0]["dir"].str().to_string();
    assert!(r["text"].str().starts_with("队员 w1 的改动在 ") && r["text"].str().ends_with("（没提交）"), "{r}");
    assert!(Path::new(&at).join("三.txt").exists() && !fx.repo.join("三.txt").exists(), "{at}");
    fx.told(["Claude Code 做完了", "定时任务 直接做 · 甲", "交出去了（改动在队员的分支上，看这一次的记录）", "Glass"]);
    // 一共弹了四条：三次的「做完了」、队员的「在等你」。队员的「做完了」没有单独弹
    let all: Vec<String> = fx.popups().into_iter().map(|p| p[1].clone()).collect();
    let want = ["定时任务 拆开做 · 甲", "定时任务 要确认的 · 队员 w1", "定时任务 要确认的 · 甲", "定时任务 直接做 · 甲"];
    assert_eq!(all, if cfg!(target_os = "macos") { want.to_vec() } else { vec![] });
    // 收拾掉了的那一次：协作的记录也没了；还留着队员的改动的那一次不动
    wait_for("队员的会话都收场了", secs(20), || hosts_in(&fx.sb.cca).is_empty());
    assert!(fx.swarm_file(&id).exists());
    fx.ok(&["rm", "要确认的"]);
    assert!(!fx.swarm_file(&id).exists(), "{r}");
    assert!(fx.ok(&["rm", "拆开做"]).contains("这个文件夹没有删"));
    assert!(Path::new(worker["cwd"].str()).join("队员.txt").exists() && fx.swarm_file(&kept).exists());
}

/// 几个队员都停下来等人：一个叫一次，写清楚还有谁；接进去答了一个，另一个还在等；都答了就接着做，做完了才算完
fn workers_that_wait_for_you(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.lead_template();
    let prompt = "@start claude 乙 @ask\n@start codex 戊 @until 问二；@ask\n@reply 等它们";
    fx.task("一起问", "拆活", prompt, &["--account", "甲"]);
    fx.json(&["run", "一起问", "--json"]);
    let one = fx.state("一起问", "ask")["text"].str().to_string();
    assert!(one.starts_with("接进队员 w1 的会话去答：") && !one.contains("w2"), "{one}");
    fx.go("问二");
    let r = fx.until("一起问", "第二个也停下来", |r| r["text"].str() != one);
    assert_eq!((r["state"].str(), r["text"].str()), ("ask", format!("{one}；队员 w2 也在等你").as_str()), "{r}");
    fx.attach(&fx.worker(&r, 0), "<ask 1>", "@reply 答一", "<done 2>");
    let r = fx.until("一起问", "只剩第二个", |r| r["text"].str().starts_with("接进队员 w2 的会话去答"));
    assert!(r["state"].str() == "ask" && !r["text"].str().contains("w1"), "{r}");
    fx.attach(&fx.worker(&r, 1), "<ask 1>", "@until 答二\n@reply 答二", "<turn 2>");
    fx.state("一起问", "working");
    fx.go("答二");
    let r = fx.over("一起问");
    assert_eq!((r["state"].str(), r["said"].str(), r["text"].is_null()), ("done", "等它们", true), "{r}");
    if cfg!(target_os = "macos") {
        assert_eq!(["队员 w1", "队员 w2"].map(|w| fx.told_of(w).len()), [1, 1], "{:?}", fx.popups());
    }
}

/// 领队做完了、快收场时有人让它的队员接着做：收场以前再问一圈，问到了就等它。把领队的会话结束了，队员先收场，改动才收：没合进来的写清楚在哪
fn a_lead_that_ends(t: &mut Ctx) {
    let mut fx = Fx::new(t);
    // 队员很久才看一次领队还在不在，领队也很久才问一圈：下面说的都不是靠它们发现的
    fx.sb.set_env("CCA_SWARM_CHECK", "600").set_env("CCA_JOB_AFTER", "6");
    fx.lead_template();
    let gone = |fx: &Fx, sid: &str| !fx.sb.cca.join("remote").join(format!("{}.json", &sid[..12])).exists();
    fx.task("接着做", "拆活", "@start codex 戊 @reply 一\n@reply 派出去了", &["--account", "甲"]);
    fx.json(&["run", "接着做", "--json"]);
    let r = fx.state("接着做", "done");
    let (lead, w1) = (r["sid"].str().to_string(), fx.worker(&r, 0));
    fx.attach(&w1, "<done 1>", "@write 补.txt 补的\n@hang", "<hang 2>");
    fx.state("接着做", "working");
    assert_eq!(fx.run(&["remote-end", &lead[..12]]).code, 0);
    let r = fx.over("接着做");
    assert!(gone(&fx, &w1), "队员先收场");
    // 做完过一次的：还是做完了
    assert_eq!((r["state"].str(), r["said"].str(), r["code"].is_null()), ("done", "派出去了", true), "{r}");
    assert!(r["text"].str().starts_with("队员 w1 的改动没合进来，在 ") && r["text"].str().ends_with("（没提交）"), "{r}");
    // 一次都没做完的：领队自己那一份做完了，它说的照样记下
    fx.task("结束", "拆活", "@start codex 戊 @write 半.txt 一半；@hang\n@reply 交出去了", &["--account", "甲"]);
    fx.json(&["run", "结束", "--json"]);
    let r = fx.state("结束", "working");
    let lead = r["sid"].str().to_string();
    fx.attach(&lead, "<done 1>", "", "");
    let w1 = fx.worker(&r, 0);
    fx.attach(&w1, "<hang 1>", "", "");
    assert_eq!(fx.run(&["remote-end", &lead[..12]]).code, 0);
    let r = fx.over("结束");
    assert!(gone(&fx, &w1), "队员先收场");
    assert_eq!((r["state"].str(), r["code"].str(), r["said"].str()), ("failed", "ended", "交出去了"), "{r}");
    assert!(r["text"].str().contains("队员 w1 的改动没合进来，在 "), "{r}");
}

/// 做完以后有人接着聊：记着的还是没人时做出来的那一份，新的改动也收进去；聊到一半没了的也还是做完了。有人开着时不能删
fn going_on_after_it_is_done(t: &mut Ctx) {
    let mut fx = Fx::new(t);
    fx.sb.set_env("CCA_JOB_AFTER", "600");
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.task("整理", "改代码", "@write 1.txt 1\n@reply 头一份", &[]);
    fx.json(&["run", "整理", "--json"]);
    let r = fx.state("整理", "done");
    let (id, sid) = (r["id"].str().to_string(), r["sid"].str().to_string());
    let mut v = Term::start(&mut fx.sb.helper(["remote-attach", &sid]), 30, 100);
    v.expect("<done 1>");
    v.send("@write 2.txt 2\r");
    v.expect("<done 2>");
    let same =
        |r: &Value| (r["state"].str(), r["said"].str(), r["code"].is_null(), r["text"].is_null()) == ("done", "头一份", true, true);
    let r = fx.until("整理", "新的改动也收进去", |r| r["files"].i64() == 2);
    assert!(same(&r) && r["live"].bool() && r["decide"].bool(), "{r}");
    // 接着聊时额度用完了：这一次还是做完了
    let seq = fx.stored(&id)["seq"].i64();
    v.send("@write 3.txt 3\r@limit\r");
    v.expect("<limit 4>");
    let r = fx.until("整理", "这一轮也收好", |r| r["files"].i64() == 3 && fx.stored(&id)["seq"].i64() >= seq + 4);
    assert!(same(&r), "{r}");
    assert!(fx.no(&["rm", "整理"]).contains("上一次的会话还有人开着"));
    // 聊到一半程序没了：改了的照样收，不说「没做完」
    v.send("\x1b[200~@write 4.txt 4\n@quit 3\x1b[201~\r");
    let r = fx.over("整理");
    assert!(same(&r) && r["files"].i64() == 4 && r["open"].str() == "resume", "{r}");
    assert!(!fx.popups().iter().any(|p| p[0].contains("没做完")), "{:?}", fx.popups());
    drop(v);
    assert!(fx.ok(&["merge", &id]).starts_with("合并进 main 了"));
    assert!((1..=4).all(|n| fx.repo.join(format!("{n}.txt")).exists()));
    // 停下了、没有人开着的：删任务时结束它，文件夹收掉，还没合并的分支留着
    fx.ok(&["edit", "整理", "--prompt", "@write 5.txt 5\n@reply 又一份"]);
    fx.json(&["run", "整理", "--json"]);
    let r = fx.until("整理", "又做完一次", |r| r["said"].str() == "又一份" && r["state"].str() == "done");
    assert!(r["live"].bool(), "{r}");
    let said = fx.ok(&["rm", "整理"]);
    assert!(said.starts_with("删掉了：「整理」") && said.contains(r["branch"].str()) && !said.contains("没有删"), "{said}");
    assert!(hosts_in(&fx.sb.cca).is_empty());
    assert_eq!(fx.git(&["worktree", "list"]).lines().count(), 1);
}

/// 宿主被强行结束（断了电那样）：记成做到一半断了；下一次开始时把它改了的收好，等你处理
fn a_host_that_was_killed(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.task("整理", "改代码", "@write half.txt 一半\n@hang", &[]);
    fx.json(&["run", "整理", "--json"]);
    let r = fx.state("整理", "working");
    let (id, dir) = (r["id"].str().to_string(), PathBuf::from(r["dir"].str()));
    wait_for("文件写好了", secs(10), || dir.join("half.txt").exists());
    let host = fsx::read_json(fx.sb.cca.join("remote").join(format!("{}.json", &r["sid"].str()[..12])));
    // SAFETY: 这个用例自己起的宿主
    assert_eq!(unsafe { libc::kill(host["pid"].i64() as i32, libc::SIGKILL) }, 0);
    let r = fx.over("整理");
    assert_eq!((r["state"].str(), r["code"].str(), r["files"].i64(), r["decide"].bool()), ("failed", "gone", 0, false), "{r}");
    assert!(r["text"].str().starts_with("做到一半断了"), "{r}");
    fx.ok(&["edit", "整理", "--prompt", "@reply 没有发现"]);
    let r = wait_for("收好了", secs(60), || {
        fx.once("整理"); // 终端刚断，里面的程序可能还没退出：那就再下一次
        fx.runs("整理").into_iter().find(|r| r["id"].str() == id).filter(|r| r["files"].i64() == 1)
    });
    assert_eq!((r["state"].str(), r["code"].str(), r["decide"].bool()), ("failed", "gone", true), "{r}");
    assert!(fx.ok(&["log", &id]).contains("没做成，改了 1 个文件（还没合并）：做到一半断了"));
    let show = fx.git(&["show", "--name-only", "--format=%s", r["branch"].str()]);
    assert!(show.starts_with("定时任务 整理（没做完）") && show.contains("half.txt"), "{show}");
    assert!(!dir.exists(), "文件夹收掉了");
    assert!(fx.ok(&["merge", &id]).starts_with("合并进 main 了") && fx.repo.join("half.txt").exists());
    fx.run(&["remote-list"]); // 它留下的 socket 和说明
}

fn codex_and_agy_runs(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.template("聊天", "codex", &text(&fx.repo), &[]);
    fx.template("看图", "agy", &text(&fx.repo), &["--mode", "accept-edits"]);
    fx.task("丙的活", "聊天", "@write c.txt codex\n@reply 写好了 c", &[]);
    fx.task("丁的活", "看图", "@write d.txt agy\n@reply 写好了 d", &[]);
    for (name, tool, who, product, file) in
        [("丙的活", "codex", "庚", "Codex", "c.txt"), ("丁的活", "agy", "己", "Antigravity", "d.txt")]
    {
        fx.json(&["run", name, "--json"]);
        let r = fx.over(name);
        assert_eq!((r["state"].str(), r["tool"].str(), r["account"].str(), r["files"].i64()), ("done", tool, who, 1), "{r}");
        assert_eq!((r["said"].str(), r["open"].str()), (format!("写好了 {}", &file[..1]).as_str(), "resume"), "{r}");
        let show = fx.git(&["show", "--name-only", "--format=%s", r["branch"].str()]);
        assert!(show.contains(&format!("定时任务 {name}：")) && show.contains(file), "{show}");
        let a = fx.agents().into_iter().find(|a| a["tool"].str() == tool).unwrap();
        let args = strs(&a["args"]);
        if tool == "codex" {
            assert_eq!(args[0], "-c");
            assert!(args[1].starts_with("projects={") && args[1].contains(r["dir"].str().rsplit('/').next().unwrap()), "{args:?}");
            assert!(
                args[2] == "--" && args[3].starts_with("@write c.txt codex\n@reply 写好了 c\n\n（这次会话是 cca 的定时任务开的"),
                "{args:?}"
            );
            assert_eq!(r["prompt"].str(), "@write c.txt codex\n@reply 写好了 c", "记下的是你写的那句");
        } else {
            assert_eq!(args[..2], ["--mode", "accept-edits"]);
            assert!(args[2].starts_with("--prompt-interactive=@write d.txt agy\n@reply 写好了 d\n\n（这次会话"), "{args:?}");
            assert_eq!(a["env"].obj().get("AGY_CLI_OSC7501").map(Value::str), None, "这一个由 bash 的 agy_env 给");
        }
        fx.told([
            &format!("{product} 做完了"),
            &format!("定时任务 {name} · {who}"),
            &format!("写好了 {}（改了 1 个文件）", &file[..1]),
            "Glass",
        ]);
    }
}

fn seen_last(seen: &[String], one: &str) -> bool {
    seen.last().is_some_and(|s| s == one)
}

fn accounts_that_do_not_start(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.quota("claude", A, 80, 60, 5.0 * DAY);
    fx.quota("claude", B, 80, 90, 5.0 * DAY);
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.task("整理", "改代码", "@write a.txt 甲\n@reply 好了", &[]);
    // 头一个起不来（出口检测没过那样，还没到工具就退出了）：换下一个
    let fails = fx.sb.home.join("agent-fails");
    fsx::write(&fails, format!("{B}\n"));
    fx.json(&["run", "整理", "--json"]);
    // 换账号的空当里还是「在启动」，不闪一下「没做成」
    let mut seen: Vec<String> = Vec::new();
    let r = fx.until("整理", "收场", |r| {
        let one = format!("{} {}", r["state"].str(), if r["code"].is_null() { "" } else { r["code"].str() });
        if !seen_last(&seen, &one) {
            seen.push(one);
        }
        !r["live"].bool()
    });
    assert_eq!((r["state"].str(), r["account"].str(), r["files"].i64()), ("done", "甲", 1), "{r}");
    assert!(seen.iter().all(|s| ["starting ", "working ", "done "].contains(&s.as_str())), "{seen:?}");
    let keys = |fx: &Fx| fx.agents().iter().map(|a| a["key"].str().to_string()).collect::<Vec<_>>();
    assert_eq!(keys(&fx), [B, A]);
    // 都起不来：手动跑的当场说；没留下分支
    fsx::write(&fails, format!("{A}\n{B}\n"));
    fx.json(&["run", "整理", "--json"]);
    let r = fx.state("整理", "skipped");
    assert!(r["text"].str().starts_with("试了 2 个账号都没启动好，最后是「甲」："), "{r}");
    assert_eq!(fx.stored(r["id"].str())["who"].str(), A, "说的是哪个账号");
    assert!(r["branch"].is_null() && !r["live"].bool() && r["open"].is_null(), "{r}");
    assert_eq!(fx.git(&["branch", "--list", "cca-schedule/*"]).lines().count(), 1, "只有头一次的");
    if cfg!(target_os = "macos") {
        let p = wait_for("说一声", secs(10), || fx.popups().into_iter().find(|p| p[0] == "定时任务没开始"));
        assert_eq!((p[1].as_str(), p[3].as_str()), ("整理", "Ping"), "{p:?}");
    }
    // 到点的：过 20 分钟再试，先不算一次运行，也先不打扰
    let (told, before) = (fx.popups().len(), fx.runs("整理").len());
    let mut l = fx.launcher();
    fx.missed("整理");
    let d = wait_for("排上再试", secs(60), || Some(fx.doc("整理")).filter(|d| !d["retry"].is_null()));
    let wait = d["retry"]["at_epoch"].f64() - now();
    assert!((1100.0..=1200.0).contains(&wait) && !d["retry"]["text"].str().is_empty(), "{d}");
    assert_eq!((fx.runs("整理").len(), fx.popups().len()), (before, told));
    assert!(fx.ok(&["list"]).contains("再试"));
    // 额度都不够：没有账号可用，一样等一等再试
    fsx::write(&fails, "");
    fx.quota("claude", A, 80, 5, 5.0 * DAY);
    fx.quota("claude", B, 5, 90, 5.0 * DAY);
    fx.missed("整理");
    let d = wait_for("额度不够", secs(60), || {
        Some(fx.doc("整理")).filter(|d| d.path(&["retry", "code"]).as_str() == Some("quota"))
    });
    assert!(d["retry"]["text"].str().starts_with("额度都不够了"), "{d}");
    let _ = l.kill();
    // 等着再试的时候手动跑成了：说的是同一件事，不用再试
    fx.quota("claude", A, 80, 90, 5.0 * DAY);
    assert_eq!(fx.once("整理")["state"].str(), "done");
    assert!(fx.doc("整理")["retry"].is_null());
    // 会话里的 cca 才查出来的风险（出口启动时才知道）：原因码照它的记，手机上照码换一句不说账号的
    fsx::write(&fails, format!("{A}|risk_burned_exit\n"));
    let r = fx.once("整理");
    assert_eq!((r["state"].str(), r["code"].str()), ("skipped", "risk_burned_exit"), "{r}");
    assert_eq!(r["text"].str(), "「甲」：出口被封过号的账号用过", "{r}");
}

/// 一次最多开三个会话去试；再试的时候从没试过的接着来
fn the_next_try_goes_on(t: &mut Ctx) {
    let fx = Fx::new(t);
    for (key, week) in [(A, 90), (B, 80), (P, 70), (N, 60)] {
        let who = obj! {
            "emailAddress" => sandbox::email_of(key), "accountUuid" => sandbox::email_of(key), "organizationType" => "claude_max",
            "organizationRateLimitTier" => "default_claude_max_5x"
        };
        fsx::write_json(dirs(&fx.sb.cca, "claude", key).1.join(".claude.json"), &obj! { "oauthAccount" => who });
        fx.quota("claude", key, 80, week, 5.0 * DAY);
    }
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.task("整理", "改代码", "@reply 好了", &["--branch", "off"]);
    let fails = fx.sb.home.join("agent-fails");
    fsx::write(&fails, format!("{A}\n{B}\n{P}\n"));
    let r = fx.once("整理");
    assert_eq!(r["state"].str(), "skipped", "{r}");
    assert!(r["text"].str().starts_with("试了 3 个账号都没启动好，最后是「丙」："), "{r}");
    let r = fx.once("整理");
    assert_eq!((r["state"].str(), r["account"].str()), ("done", "丁"), "{r}");
    // 起来了：又从排在最前的开始
    fsx::write(&fails, "");
    assert_eq!(fx.once("整理")["account"].str(), "甲");
    let keys: Vec<String> = fx.agents().iter().map(|a| a["key"].str().to_string()).collect();
    assert_eq!(keys, [A, B, P, N, A]);
}

/// 额度缓存里看着好好的、其实用不了的：启动以前在这台机器上重新查一次，查出来的不用
fn accounts_it_cannot_use(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    let bad = |rows: &[(&str, &str)]| {
        let rows: String = rows.iter().map(|(key, code)| format!("{key}|{code}\n")).collect();
        fsx::write(fx.sb.home.join("usage-bad"), rows);
    };
    let old = |key: &str, week: i64| {
        let d = quota_doc("claude", key, 80, week, 5.0 * DAY, now() - 2.0 * HOUR);
        fsx::write_json(dirs(&fx.sb.cca, "claude", key).0.join("usage.json"), &d);
    };
    let pick = || {
        let d = fx.json(&["pick", "改代码", "--json"]);
        let all = d["accounts"].list().iter();
        let all: Vec<String> =
            all.map(|a| format!("{} {}", a["account"].str(), if a["usable"].bool() { "能用" } else { a["code"].str() })).collect();
        (all, d["none"].as_str().unwrap_or_default().to_string())
    };
    // 登录失效了的：换下一个
    old(A, 90);
    fx.quota("claude", B, 80, 50, 5.0 * DAY);
    bad(&[(A, "auth")]);
    let (all, _) = pick();
    assert_eq!(all[0], "乙 能用");
    assert!(all.contains(&"甲 login".to_string()), "{all:?}");
    assert!(fx.ok(&["pick", "改代码"]).contains("登录失效了，要重新登录"));
    fx.task("整理", "改代码", "@reply 好了", &["--branch", "off"]);
    assert_eq!(fx.once("整理")["account"].str(), "乙");
    // 指定了它的：说出来，等多久都没用，不再试
    fx.task("指定的", "改代码", "@reply 好了", &["--branch", "off", "--account", "甲"]);
    let mut l = fx.launcher();
    fx.missed("指定的");
    let r = fx.state("指定的", "skipped");
    assert_eq!((r["code"].str(), r["text"].str()), ("login", "「甲」登录失效了，要重新登录"), "{r}");
    assert!(fx.doc("指定的")["retry"].is_null());
    let _ = l.kill();
    // 查不到、说不清为什么的：别的都用不了再用它
    bad(&[(A, "nolimits")]);
    assert_eq!(pick().0[..2], ["乙 能用", "甲 能用"]);
    fx.quota("claude", B, 80, 5, 5.0 * DAY);
    assert_eq!(fx.once("整理")["account"].str(), "甲");
    // 出口都用不了：过一会儿可能就好了
    old(B, 50);
    bad(&[(A, "route"), (B, "trace")]);
    assert_eq!(pick().1, "账号的出口现在都用不了");
    let r = fx.once("整理");
    assert_eq!((r["state"].str(), r["code"].str()), ("skipped", "exit"), "{r}");
}

/// 你自己合并过以后，还开着的会话里接着又改了的：重新等你处理，不当合并过的收掉
fn going_on_after_you_merged(t: &mut Ctx) {
    let mut fx = Fx::new(t);
    fx.sb.set_env("CCA_JOB_AFTER", "600");
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.task("整理", "改代码", "@write 1.txt 1\n@reply 头一份", &[]);
    fx.json(&["run", "整理", "--json"]);
    let r = fx.state("整理", "done");
    let (id, sid, branch) = (r["id"].str().to_string(), r["sid"].str().to_string(), r["branch"].str().to_string());
    fx.git(&["merge", "-q", "--no-edit", &branch]);
    assert!(fx.no(&["merge", &id]).contains("已经合并了"));
    let r = fx.runs("整理").remove(0);
    assert_eq!((r["fate"].str(), r["decide"].bool(), r["live"].bool()), ("merged", false, true), "{r}");
    let mut v = Term::start(&mut fx.sb.helper(["remote-attach", &sid]), 30, 100);
    v.expect("<done 1>");
    v.send("@write 2.txt 2\r");
    v.expect("<done 2>");
    let r = fx.until("整理", "重新等你处理", |r| r["decide"].bool());
    assert_eq!((r["fate"].is_null(), r["files"].i64(), r["commit"].str().len()), (true, 1, 40), "只算新改的：{r}");
    v.send("@quit 0\r");
    let r = fx.over("整理");
    assert_eq!((r["decide"].bool(), r["branch"].str()), (true, branch.as_str()), "{r}");
    drop(v);
    assert!(fx.ok(&["merge", &id]).starts_with("合并进 main 了") && fx.repo.join("2.txt").exists());
    assert_eq!(fx.git(&["branch", "--list", "cca-schedule/*"]), "");
}

/// 会话结束以后续接着又改了的，没有宿主替它收：续接的会话结束时（bash 的 `run_account` → `back`）、合并以前收进它的分支
fn changes_after_the_session(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.task("整理", "改代码", "@write 1.txt 1\n@sleep 3\n@reply 头一份", &[]);
    // 收的时候别的 git 一直占着：没收好，说在哪；没人管也丢不了
    let run = fx.json(&["run", "整理", "--json"])["run"].str().to_string();
    let r = fx.state("整理", "working");
    let dir = PathBuf::from(r["dir"].str());
    wait_for("文件写好了", secs(10), || dir.join("1.txt").exists());
    let lock =
        PathBuf::from(fx.git(&["-C", r["dir"].str(), "rev-parse", "--path-format=absolute", "--git-path", "index.lock"]).trim());
    fsx::write(&lock, "");
    let r = fx.over("整理");
    assert_eq!((r["id"].str(), r["state"].str(), r["files"].i64(), r["commit"].is_null()), (run.as_str(), "done", 1, true), "{r}");
    assert!(r["text"].str().starts_with("改动没提交成，还在 ") && r["text"].str().contains("index.lock"), "{r}");
    fx.told(["Claude Code 做完了", "定时任务 整理 · 甲", "头一份（改了 1 个文件，没收好，看这一次的记录）", "Glass"]);
    assert!(fx.no(&["merge", &run]).contains("还不能合并：改动没提交成，还在 "));
    std::fs::remove_file(&lock).unwrap();
    // 续接的会话结束时：收好了说一句，没有新东西的不说
    let back = || fx.ok(&["back", &text(&dir)]);
    assert_eq!(back(), format!("收进了分支 {}，要的话合并：cca schedule merge {}\n", r["branch"].str(), &run[..6]));
    assert_eq!(back(), "");
    let r = fx.runs("整理").remove(0);
    assert_eq!((r["text"].is_null(), r["files"].i64(), r["decide"].bool()), (true, 1, true), "{r}");
    fsx::write(dir.join("2.txt"), "2\n");
    assert!(back().starts_with("收进了分支 "));
    // 终端直接关掉了、没来得及收的：合并以前收
    fsx::write(dir.join("3.txt"), "3\n");
    assert!(fx.ok(&["merge", &run]).contains("那一次改的 3 个文件"));
    assert!((1..=3).all(|n| fx.repo.join(format!("{n}.txt")).exists()) && !dir.exists());
    // 合并过了又续接（文件夹在原来的地方再开一次）：又改了的重新等你处理。续接照共享的会话记录找（平常 `py link` 把各账号的连过去）
    std::fs::create_dir_all(fx.sb.home.join(".claude")).unwrap();
    let mine = dirs(&fx.sb.cca, "claude", A).1.join("projects");
    std::os::unix::fs::symlink(mine, fx.sb.home.join(".claude").join("projects")).unwrap();
    let found = fx.run(&["past-find", r["session"].str()]);
    assert!(found.code == 0 && dir.join("3.txt").exists(), "{found:?}");
    assert_eq!(back(), "", "什么都没改");
    assert_eq!(fx.runs("整理").remove(0)["fate"].str(), "merged");
    fsx::write(dir.join("4.txt"), "4\n");
    assert!(back().starts_with("收进了分支 "));
    let r = fx.runs("整理").remove(0);
    assert_eq!((r["fate"].is_null(), r["files"].i64(), r["decide"].bool()), (true, 1, true), "{r}");
    assert!(fx.ok(&["merge", &run]).starts_with("合并进 main 了") && fx.repo.join("4.txt").exists());
    // 不在哪一次运行的文件夹里的：什么都不做
    assert_eq!(
        (fx.ok(&["back", "/"]), fx.ok(&["back", &text(&fx.repo.join(".cca-schedule/0123456789abcdef"))])),
        (String::new(), String::new())
    );
}

/// 在单独的分支里做不了的：要改的文件被 git 忽略了；刚检出来就和提交里的不一样
fn what_a_branch_cannot_do(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    let commit = |what: &str| {
        fx.git(&["add", "-A"]);
        fx.git(&["commit", "-q", "-m", what]);
    };
    let skipped = |name: &str, code: &str| {
        let r = fx.once(name);
        assert_eq!((r["state"].str(), r["code"].str(), r["branch"].is_null()), ("skipped", code, true), "{r}");
        assert!(r["text"].str().contains("关掉「在单独的 git 分支里做」（--branch off）"), "{r}");
        assert_eq!((fx.git(&["branch", "--list", "cca-schedule/*"]), fx.agents().len()), (String::new(), 0));
        r["text"].str().to_string()
    };
    let add = ["add", "--template", "改代码", "--preset", "permissions"];
    fx.ok(&add);
    fsx::write(fx.repo.join(".gitignore"), ".claude/\n");
    commit("忽略");
    assert!(skipped("少问几次权限", "ignored").contains(".claude/settings.json 被这个仓库的 git 忽略了"));
    assert!(fx.no(&["edit", "少问几次权限", "--at", "4:00"]).contains("被这个仓库的 git 忽略了"));
    fx.ok(&["edit", "少问几次权限", "--branch", "off"]);
    let again: Vec<&str> = add.into_iter().chain(["--name", "又一个"]).collect();
    assert!(fx.no(&again).contains("在单独的分支里改了带不回来"));
    // 存的是 CRLF、后来才说要转换的：检出来就是「改过的」
    fsx::write(fx.repo.join("a.txt"), "1\r\n2\r\n");
    commit("CRLF");
    fsx::write(fx.repo.join(".gitattributes"), "*.txt text\n");
    fx.git(&["add", ".gitattributes"]);
    fx.git(&["commit", "-q", "-m", "要转换"]);
    fx.task("整理", "改代码", "@reply 好了", &[]);
    assert!(skipped("整理", "uneven").starts_with("a.txt 刚检出来就和提交里的不一样"));
    fx.ok(&["edit", "整理", "--branch", "off"]);
    assert_eq!(fx.once("整理")["state"].str(), "done");
}

/// 合并到一半被叫停（按了 Ctrl-C、关了终端、系统要它结束）：还没开始写你的文件的，什么都没动；开始写了的做到底，不留下写了一半的
fn stopping_while_it_merges(t: &mut Ctx) {
    let fx = Fx::new(t);
    let home = &fx.sb.home;
    // 取出来要好一会儿的文件（像 git lfs 的）：合并时取两遍，先在一边写一份，再写进你的文件夹。停在第几遍由用例定，放行了才接着写
    let slow = home.join("slow");
    let script = "#!/bin/sh\necho >> \"$HOME/took\"\nif [ \"$(grep -c '' \"$HOME/took\")\" = \"$(cat \"$HOME/stop\")\" ]; then\n\
                  \t: > \"$HOME/here\"\n\tfor i in $(seq 1200); do [ ! -e \"$HOME/go\" ] || break; sleep 0.05; done\nfi\nexec cat\n";
    fsx::write_script(&slow, script);
    fsx::write(home.join("stop"), "0");
    fx.git(&["config", "filter.slow.smudge", &text(&slow)]);
    fsx::write(fx.repo.join(".gitattributes"), "*.slow filter=slow\n");
    fx.git(&["add", "-A"]);
    fx.git(&["commit", "-q", "-m", "要慢慢取的"]);
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    fx.task("整理", "改代码", "x", &[]);
    let made = |n: &str| {
        fx.ok(&["edit", "整理", "--prompt", &format!("@write a.txt {n}\n@write {n}.slow 慢 {n}\n@reply 好了")]);
        let r = fx.once("整理");
        assert_eq!((r["files"].i64(), r["decide"].bool()), (2, true), "{r}");
        r["id"].str()[..6].to_string()
    };
    let stop_at = |n: u32| {
        for f in ["took", "here", "go"] {
            let _ = std::fs::remove_file(home.join(f));
        }
        fsx::write(home.join("stop"), n.to_string());
    };
    let stopped = || wait_for("停在取那个文件的时候", secs(30), || home.join("here").exists());
    let seen = || {
        let one = |f: &str| fsx::try_read_text(fx.repo.join(f)).unwrap_or_default();
        let git = [["rev-parse", "HEAD"], ["status", "--porcelain"], ["worktree", "list"]].map(|a| fx.git(&a));
        (git, ["a.txt", "1.slow", "2.slow"].map(one), fx.repo.join(".cca-schedule").join(".merge").exists())
    };
    // 在终端里：真的 cca，按下去的 Ctrl-C 这个终端上的程序都收到
    let merge = |id: &str| {
        let mut cmd = fx.sb.cmd("/bin/bash");
        cmd.args([&text(&harness::repo().join("cca")), "schedule", "merge", id]).env("TERM", "xterm").cwd(&fx.repo);
        let mut v = Term::start(&mut cmd, 30, 200);
        while !home.join("here").exists() {
            assert!(v.pump(Duration::from_millis(50)), "{}", v.text());
        }
        v
    };
    let (id, was) = (made("1"), seen());
    stop_at(1);
    let mut v = merge(&id);
    v.send("\x03");
    v.expect("没有合并，什么都没动：你让它停下了");
    assert_eq!((v.wait(), seen()), (1, was.clone()));
    // 开始写了：按几次都一样，做完了再说
    stop_at(2);
    let mut v = merge(&id);
    v.send("\x03\x03");
    std::thread::sleep(Duration::from_millis(300));
    assert!(v.alive(), "{}", v.text());
    fx.go("go");
    v.expect("合并进 main 了：「整理」");
    assert_eq!(v.wait(), 0);
    let now = seen();
    assert_eq!((now.0[1].as_str(), &now.1[..2], now.2), ("", &["1\n".to_string(), "慢 1\n".to_string()][..], false));
    // 直接叫停的（系统要关机、界面 App 退出）
    let (id, was) = (made("2"), seen());
    for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        stop_at(1);
        let mut cmd = fx.sb.helper(["remote-schedule", "merge", &id]);
        cmd.session(kit::proc::Session::New).cwd(&fx.repo).stdin(Stdio::Null).stdout(Stdio::Null).stderr(Stdio::Null);
        let mut it = cmd.spawn().unwrap();
        stopped();
        it.signal_group(sig).unwrap();
        assert_eq!((it.wait_timeout(secs(20)).unwrap().map(|x| x.py()), seen()), (Some(1), was.clone()), "{sig}");
    }
    // 终端关了：合并的那个 cca 没有了，它照样做完、记下来
    stop_at(2);
    let mut v = merge(&id);
    v.hangup();
    std::thread::sleep(Duration::from_millis(300));
    fx.go("go");
    wait_for("收拾好", secs(20), || seen().0[2].lines().count() == 1);
    let (now, r) = (seen(), fx.until("整理", "合进来", |r| r["fate"].str() == "merged"));
    assert_eq!((now.0[1].as_str(), &now.1[..], now.2), ("", &["2\n", "慢 1\n", "慢 2\n"].map(str::to_string)[..], false), "{r}");
}

fn a_run_does_not_plan_more(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.template("改代码", "claude", &text(&fx.repo), &[]);
    let prompt = "@schedule list\n@schedule add --template 改代码 --name 偷偷 --prompt x --at 3:00\n@schedule run 看看\n@schedule edit 看看 --at 4:00\n\
                  @schedule off 看看\n@schedule rm 看看\n@template rm 改代码\n@template list\n@reply 好了";
    fx.task("看看", "改代码", prompt, &[]);
    fx.json(&["run", "看看", "--json"]);
    fx.over("看看");
    let log = fsx::read_text(fx.sb.home.join("schedule.log"));
    let said: Vec<Value> = log.lines().map(|l| json::parse(l).unwrap()).collect();
    assert_eq!(said.iter().map(|r| r["code"].i64()).collect::<Vec<_>>(), [0, 1, 1, 1, 1, 1, 1, 0], "{said:?}");
    assert!(said[1..7].iter().all(|r| r["said"].str().contains("定时任务的会话里不能")), "{said:?}");
    assert!(said[7]["said"].str().contains("改代码"), "{said:?}");
    // 放到后台、脱开了那个会话的（上一层层已经看不到它）：会话里的程序都带着这个环境变量（bash 的 `child_env`）
    let mut cmd = fx.sb.helper(["remote-schedule", "off", "看看"]);
    let r = sandbox::ran(cmd.env("CCA_IN_SCHEDULE", "0123456789abcdef").timeout(secs(30)));
    assert!(r.code == 1 && r.err.contains("定时任务的会话里不能"), "{r:?}");
    assert_eq!(fx.json(&["list", "--json"])["tasks"].list().len(), 1);
}
