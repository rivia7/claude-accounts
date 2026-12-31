//! 并行评审（docs/dev/review.md）在辅助程序里的那一半，当黑盒测：cca reviewer（`reviewer`）、会话启动前的 review-open（放 mod、核对
//! Claude Code 加载得了、起接收进程）、review-serve（收 mod 交来的对话、请评审的那个进程看、把意见交回去、跟着谁收场）、给评审的 agy 的
//! 数据目录（`launch-args`）。mod 由 `cca-test review-mod` 扮演，评审的那个进程由 `cca-test fake-reviewer`（CCA_SELF 指着它）扮演：怎么说照给它
//! 看的记录里写的（SAY{…}、FAIL{…}、HOLD……，见 tests/tool/fake/reviewer.rs）；Claude Code 是一个假的 claude（只认 plugin validate）。评审干活的
//! 地方（项目的副本）在系统的临时目录里，接收进程收场时自己删。
//!
//! 经真的 cca 起评审的进程（限制加没加上、会话的环境）在回归 10f5；真的 Claude Code、Codex、agy 对着假的 API 对过的做法见
//! docs/dev/review.md「测试」。CCA_HOME 放在 /tmp 下：mod 连接收进程用 socket 的完整路径，得短于 sun_path，运行器给的临时目录太长。

use kit::check::assert_has;
use kit::harness::{self, repo, tool, Ctx, Module};
use kit::json::{self, Value};
use kit::proc::{Child, Cmd, Stdio};
use kit::sandbox::{self, ident, ran, Sandbox};
use kit::{case, fsx, list, obj};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

pub const MODULE: Module = Module {
    name: "review",
    src: include_str!("review.rs"),
    default: true,
    tests: &[
        case!(the_setting),
        case!(opened_and_checked),
        case!(a_turn_is_reviewed),
        case!(transcript_subagents_and_workspace_diff),
        case!(suspect_notices_and_finding_reverification),
        case!(findings_wait_for_the_user),
        case!(turns_while_it_reads_are_put_together),
        case!(failures_say_why_and_the_next_turn_tries_again),
        case!(it_works_in_a_copy_of_the_project),
        case!(agy_reviews_from_an_empty_folder),
        case!(what_agy_asks_for),
        case!(long_turns_reach_agy_whole),
        case!(a_smaller_limit_is_found_out),
        case!(a_full_conversation_starts_over),
        case!(a_big_window_keeps_one_conversation),
        case!(the_user_starts_it_over),
        case!(a_small_window_gets_less),
        case!(a_conversation_that_packs_itself),
        case!(agy_gets_its_own_settings),
        case!(model_effort_and_fast),
        case!(knobs_from_the_session),
        case!(another_account_from_the_session),
        case!(another_account_by_a_mark),
        case!(asking_it),
        case!(who_reviewed_whom),
        case!(switched_off_cleared),
        case!(idle_and_lost_reviewers_start_over),
        case!(who_may_write_and_who_it_follows),
        case!(codex_sessions_by_their_hooks),
        case!(codex_threads_beside_the_session),
        case!(looks_while_the_turn_goes_on),
        case!(looks_at_the_plan_and_comes_back_later),
        case!(codex_turns_looked_at_midway),
        case!(agy_turns_looked_at_midway),
        case!(agy_sessions_by_their_plugin),
        case!(agy_going_on_by_itself),
        case!(what_agy_users_say_again_counts),
        case!(conversations_beside_the_agy_session),
        case!(claude_reviews_in_a_copy_it_trusts),
        case!(claude_conversations_follow_its_window),
        case!(claude_packs_its_conversation),
        case!(claude_gets_its_own_settings),
    ],
};

/// 等一样东西最多等多久（等得到的话一下就到了：只在出毛病时碰得到）
const T: Duration = Duration::from_secs(20);

const A: &str = "甲(a@example.com)";
const B: &str = "乙(b@example.com)";
const C: &str = "丙(c@example.com)";

struct Fx {
    sb: Sandbox,
    /// CCA_HOME
    home: PathBuf,
    /// 会话的文件夹
    work: PathBuf,
    claude: PathBuf,
}

/// 假的 claude：只认 plugin validate（会话的 mod、当评审时它自己的 mod `<编号>.rmod` 挂的钩子不一样），记下每次的参数、HOME、有没有
/// ANTHROPIC_API_KEY；旁边的 claude-mode 里写 fail、partial 换成没通过、少了钩子的回答。pad 不一样，程序文件的大小就不一样（cca 按它认是不是换了版本）
fn fake_claude(fx: &Fx, pad: &str) {
    let home = fx.sb.home.display();
    fsx::write_script(
        &fx.claude,
        &format!(
            r#"#!/bin/sh
# {pad}
printf 'args=%s|home=%s|key=%s\n' "$*" "$HOME" "${{ANTHROPIC_API_KEY-unset}}" >> '{home}/claude.log'
[ "$1 $2" = "plugin validate" ] && [ -f "$3/hooks/register.tsx" ] || exit 9
case "$(cat '{home}/claude-mode' 2>/dev/null)" in
fail) echo 'boom'; exit 1 ;;
partial) echo '  ❯ ./register.tsx hooks: session.start, prompt.submit'; exit 0 ;;
esac
case "$3" in *.rmod) echo '  ❯ ./register.tsx hooks: session.start, tool.call{{tool=WebFetch}}, tool.call, turn.complete'; exit 0 ;; esac
printf 'Validating hooks: %s/hooks/hooks.json\n\n  ❯ ./register.tsx hooks: session.start, command.run{{command=reviewer}}, prompt.submit, session.compact,\n      turn.complete, session.end, ui.render{{component=AbovePrompt}}\n' "$3"
"#
        ),
    );
}

impl Fx {
    fn new(t: &mut Ctx) -> Fx {
        let mut sb = Sandbox::new(t, "cca-review-");
        let home = sandbox::mkdtemp(Path::new("/tmp"), "cca-rv-");
        let d = home.clone();
        t.defer(move || {
            if !fsx::keep() {
                fsx::remove_tree(&d)
            }
        });
        std::fs::create_dir(sb.bin()).unwrap();
        let work = sb.home.join("项目");
        std::fs::create_dir(&work).unwrap();
        fsx::write(home.join("config.json"), "{}");
        fsx::write_json(home.join("accounts.json"), &obj! { A => "US-A" });
        fsx::write_json(home.join("codex.json"), &obj! { B => "US-A" });
        fsx::write_json(home.join("agy.json"), &obj! { C => "US-A" });
        // 评审的那个进程：cca-test fake-reviewer 顶替 cca 和工具两样
        let me = sb.bin().join("cca");
        fsx::write_script(&me, &format!("#!/bin/sh\nexec '{}' fake-reviewer \"$0\" \"$@\"\n", tool().display()));
        let path = format!("{}:/usr/bin:/bin", sb.bin().display());
        sb.set_env("CCA_HOME", &home).set_env("CCA_TOOL", "claude").set_env("PATH", path).set_env("LANG", "en_US.UTF-8");
        sb.set_env("CCA_SELF", &me).set_env("CCA_HELPER", harness::helper()).set_env("CCA_KEYSTORE", "file");
        // 会话的环境里才有、不该到评审的那个进程、核对的那个 claude 手里的
        sb.set_env("SESSION_ONLY", "1").set_env("ANTHROPIC_API_KEY", "sk-not-for-others");
        let claude = sb.bin().join("claude");
        let fx = Fx { sb, home, work, claude };
        fake_claude(&fx, "");
        fx
    }

    fn run(&self, args: &[&str]) -> sandbox::Ran {
        ran(self.sb.helper(args).cwd(&self.work).timeout(Duration::from_secs(60)))
    }

    fn ok(&self, args: &[&str]) -> String {
        let r = self.run(args);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{args:?}：{}", r.out);
        r.out
    }

    /// 同 [`Fx::run`]，是给这种工具的会话的（`cca codex …`、`cca agy …`）
    fn run_as(&self, tool: &str, args: &[&str]) -> sandbox::Ran {
        ran(self.sb.helper(args).env("CCA_TOOL", tool).cwd(&self.work).timeout(Duration::from_secs(60)))
    }

    fn ok_as(&self, tool: &str, args: &[&str]) -> String {
        let r = self.run_as(tool, args);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{tool} {args:?}：{}", r.out);
        r.out
    }

    /// 选评审的账号（cca reviewer 那一句）
    fn pick(&self, what: &str) -> String {
        self.ok(&["reviewer", what])
    }

    fn dir(&self) -> PathBuf {
        self.home.join("review")
    }

    fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = match std::fs::read_dir(self.dir()) {
            Ok(d) => d.map(|x| x.unwrap().file_name().to_string_lossy().into_owned()).collect(),
            Err(_) => Vec::new(),
        };
        v.sort();
        v
    }

    /// 会话启动前：(REVIEW_MOD, REVIEW_SOCK, REVIEW_NOTE)
    fn open(&self, launcher: i32, user: &[&str]) -> (String, String, String) {
        let (claude, pid) = (self.claude.display().to_string(), launcher.to_string());
        let mut args = vec!["review-open", &claude, &pid, A, "甲", "--"];
        args.extend(user);
        let v = sandbox::shell_vars(&self.ok(&args));
        (v["REVIEW_MOD"].clone(), v["REVIEW_SOCK"].clone(), v["REVIEW_NOTE"].clone())
    }

    /// 开一个会话：mod 说过 hello
    fn session(&self) -> Session {
        let launcher = Cmd::new("/bin/sleep").arg("600").spawn().unwrap();
        let (dir, sock, note) = self.open(launcher.pid(), &[]);
        assert_eq!(note, "");
        let id = Path::new(&dir).file_name().unwrap().to_str().unwrap().strip_suffix(".mod").unwrap().to_string();
        let m = Mod::new(&sock);
        let mut s = Session { id, dir: dir.into(), sock, launcher, m };
        assert_eq!(said(&s.m.ev(r#"{"v":1,"op":"hello"}"#)), (false, ""));
        s
    }

    /// 开一个会话，接着把评审关掉
    fn session_off(&self) -> Session {
        self.pick("codex");
        let s = self.session();
        self.pick("off");
        s
    }

    /// 评审干活的地方：(项目的副本, 它的 TMPDIR)。起过它以后才有
    fn desk(&self) -> (PathBuf, PathBuf) {
        let tmp = PathBuf::from(self.heard("start")[0]["env"]["TMPDIR"].str());
        (tmp.parent().unwrap().join("work"), tmp)
    }

    fn meta(&self, s: &Session) -> Value {
        fsx::read_json(self.dir().join(format!("{}.json", s.id)))
    }

    /// 这个会话的接收进程收场、收拾完了（说明是最后删的）
    fn gone(&self, s: &Session) {
        self.gone_id(&s.id, &s.sock);
    }

    fn gone_id(&self, id: &str, sock: &str) {
        fsx::wait_for("接收进程收场", T, || !self.dir().join(format!("{id}.json")).exists());
        assert!(!self.names().iter().any(|n| n.starts_with(id)), "{:?}", self.names());
        assert!(!Path::new(sock).exists());
    }

    /// 开一个 Codex（乙）或 agy（丙）的会话：像 bash 的 `review_prepare` 那样 review-open，启动它的 cca 是一个 [`Launcher`]。没有 mod，
    /// 只有接收进程
    fn hooked(&self, tool: &str) -> Hooked {
        let (key, name) = if tool == "codex" { (B, "乙") } else { (C, "丙") };
        let cca = Launcher::new(self, tool);
        let (bin, pid) = (self.sb.bin().join(tool).display().to_string(), cca.child.pid().to_string());
        let v = sandbox::shell_vars(&self.ok_as(tool, &["review-open", &bin, &pid, key, name, "--"]));
        assert_eq!((v["REVIEW_MOD"].as_str(), v["REVIEW_NOTE"].as_str()), ("", ""), "{v:?}");
        let sock = v["REVIEW_SOCK"].clone();
        let id = Path::new(&sock).file_name().unwrap().to_str().unwrap().strip_suffix(".sock").unwrap().to_string();
        assert_has(&self.meta_of(&id), obj! { "tool" => tool, "key" => key, "name" => name, "state" => "idle" }, "说明");
        Hooked { id, sock, cca }
    }

    fn meta_of(&self, id: &str) -> Value {
        fsx::read_json(self.dir().join(format!("{id}.json")))
    }

    /// 等这个会话评完第 n 次：回那时的说明
    fn rounds(&self, id: &str, n: i64) -> Value {
        fsx::wait_for("评完了", T, || {
            let m = self.meta_of(id);
            (m["rounds"].i64() == n && m["state"].str() != "busy").then_some(m)
        })
    }

    /// 评审的那一头记下的（op 是这个的）
    fn heard(&self, op: &str) -> Vec<Value> {
        let log = fsx::try_read_text(self.sb.home.join("review.log")).unwrap_or_default();
        log.lines().map(parse).filter(|v| v["op"].str() == op).collect()
    }

    /// 第 n 次给它看的（从 1 起）
    fn shown(&self, n: usize) -> String {
        fsx::wait_for("给评审看", T, || self.heard("turn").get(n - 1).map(|v| v["text"].str().to_string()))
    }

    /// 旁边放一个开关（评审的那一头认的），里面是 text
    fn flag(&self, name: &str, text: &str) -> PathBuf {
        let p = self.sb.home.join(name);
        fsx::write(&p, text);
        p
    }
}

struct Session {
    id: String,
    dir: PathBuf,
    sock: String,
    launcher: Child,
    m: Mod,
}

/// Codex、agy 的会话：接收进程的编号和 socket（会话的环境里的 CCA_REVIEW_SOCK），启动它的 cca
struct Hooked {
    id: String,
    sock: String,
    cca: Launcher,
}

impl Hooked {
    /// 工具起一次这个会话的钩子（cmd 是那一条命令，input 是工具交给它的）：回它交给工具的
    fn hook(&mut self, cmd: &str, input: &Value) -> String {
        let d = self.cca.send(cmd, Some(&self.sock), input);
        self.cca.result(&d)
    }
}

/// 扮演启动 Codex、agy 会话的那个 cca：工具是它起的、钩子是工具起的（接收进程只收它的子孙发来的，它退出了就收场）。一个一直开着的 sh，
/// 交给它的一行是一个目录：照里面的 cmd 像工具那样起一次钩子（`sh -c`，标准输入是 in，环境里的 CCA_REVIEW_SOCK 是 sock 里写的，没有 sock
/// 的不设），输出写进 out、err，退出码最后写进 rc
struct Launcher {
    child: Child,
    dir: PathBuf,
    n: usize,
}

const LAUNCHER: &str = r#"while IFS= read -r d; do
  if [ -f "$d/sock" ]; then CCA_REVIEW_SOCK=$(cat "$d/sock"); export CCA_REVIEW_SOCK; else unset CCA_REVIEW_SOCK; fi
  sh -c "$(cat "$d/cmd")" < "$d/in" > "$d/out" 2> "$d/err"
  echo $? > "$d/rc.tmp" && mv "$d/rc.tmp" "$d/rc"
done"#;

impl Launcher {
    fn new(fx: &Fx, tool: &str) -> Launcher {
        let dir = sandbox::mkdtemp(&fx.sb.home, &format!("{tool}-hooks-"));
        let mut c = Cmd::new("/bin/sh");
        c.args(["-c", LAUNCHER]).stdin(Stdio::Piped).env("CCA_TOOL", tool);
        for k in ["HOME", "CCA_HOME", "PATH", "LANG"] {
            c.env(k, fx.sb.env(k).unwrap());
        }
        Launcher { child: c.spawn().unwrap(), dir, n: 0 }
    }

    /// 交给它起一次钩子，不等：回放这一次的目录
    fn send(&mut self, cmd: &str, sock: Option<&str>, input: &Value) -> PathBuf {
        self.n += 1;
        let d = self.dir.join(self.n.to_string());
        fsx::write(d.join("cmd"), cmd);
        fsx::write(d.join("in"), input.compact());
        if let Some(s) = sock {
            fsx::write(d.join("sock"), s);
        }
        let w = self.child.stdin.as_mut().expect("stdin 是管道");
        writeln!(w, "{}", d.display()).and_then(|()| w.flush()).unwrap();
        d
    }

    /// 等那一次跑完：钩子总是成功、不往 stderr 说（出错会挡住工具）；回它的输出
    fn result(&self, d: &Path) -> String {
        let rc = fsx::wait_for("钩子跑完", T, || fsx::try_read_text(d.join("rc")));
        assert_eq!((rc.trim(), fsx::read_text(d.join("err")).as_str()), ("0", ""), "{}", d.display());
        fsx::read_text(d.join("out"))
    }

    fn hook(&mut self, cmd: &str, sock: Option<&str>, input: &Value) -> String {
        let d = self.send(cmd, sock, input);
        self.result(&d)
    }

    /// 会话完了：cca 退出（收走以前它是僵尸，接收进程看它还在）
    fn quit(&mut self) {
        self.child.wait().unwrap();
    }
}

fn parse(s: &str) -> Value {
    json::parse(s).unwrap_or_else(|e| panic!("不是 JSON：{s}（{e:?}）"))
}

/// 扮演 mod：一个进程（接收进程只认头一个发来的）
struct Mod {
    child: Child,
    /// POST /ev 的回话、GET /next 的回话
    ev: mpsc::Receiver<String>,
    next: mpsc::Receiver<String>,
}

impl Mod {
    fn new(sock: &str) -> Mod {
        let mut c = Cmd::new(tool());
        c.args(["review-mod", sock]).stdin(Stdio::Piped).stdout(Stdio::Piped);
        let mut child = c.spawn().unwrap();
        let out = child.stdout.take().expect("stdout 是管道");
        let ((a, ev), (b, next)) = (mpsc::channel(), mpsc::channel());
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines() {
                let Ok(l) = l else { break };
                let _ = match l.split_once(' ') {
                    Some(("next", v)) => b.send(v.to_string()),
                    Some((_, v)) => a.send(v.to_string()),
                    None => Ok(()),
                };
            }
        });
        Mod { child, ev, next }
    }

    fn line(&mut self, l: &str) {
        let w = self.child.stdin.as_mut().expect("stdin 是管道");
        writeln!(w, "{l}").and_then(|()| w.flush()).unwrap();
    }

    /// 交一批，给出回的「状态码 内容」
    fn post(&mut self, body: &str) -> String {
        self.line(body);
        self.ev.recv_timeout(T).expect("POST 的回话")
    }

    fn ev(&mut self, body: &str) -> Value {
        parse(self.post(body).strip_prefix("200 ").expect("收下了"))
    }

    /// 一轮做完了，连同新的行
    fn turn(&mut self, rows: &[Value]) -> Value {
        self.ev(&obj! { "v" => 1, "op" => "turn", "rows" => Value::List(rows.to_vec()) }.compact())
    }

    /// 等一次结果
    fn next(&mut self) -> Value {
        self.line("next");
        self.got()
    }

    fn got(&mut self) -> Value {
        loop {
            let l = self.next.recv_timeout(T).expect("GET /next 的回话");
            let d = parse(l.strip_prefix("200 ").unwrap_or_else(|| panic!("{l}")));
            // 只是说它正在干什么的不算：接着等
            if !d["busy"].bool() || !d["items"].list().is_empty() {
                return d;
            }
            self.line("next");
        }
    }

    /// 等到有要给用户看的（中途的说了还早、没评成，也会回一次）
    fn items(&mut self) -> Value {
        loop {
            let d = self.next();
            if !d["items"].list().is_empty() {
                return d;
            }
        }
    }

    /// 在窗口里问它一句
    fn ask(&mut self, text: &str) -> Value {
        self.ev(&obj! { "v" => 1, "op" => "ask", "text" => text }.compact())
    }

    /// `/reviewer --model …`：换评审的模型这几样，text 是命令后面写的
    fn set(&mut self, text: &str) -> Value {
        self.ev(&obj! { "v" => 1, "op" => "set", "text" => text }.compact())
    }

    /// 用户定了（输入框上面按的、提交下一句话时答的）：这几次评的确凿问题（`finding` 的 `id`）交不交给 Claude
    fn pass(&mut self, ids: &[i64], send: bool) -> Value {
        let ids = Value::List(ids.iter().map(|&n| Value::Int(n.into())).collect());
        self.ev(&obj! { "v" => 1, "op" => "pass", "ids" => ids, "send" => send }.compact())
    }

    /// 用户选了交给 Claude：这几次的意见合成交给 Claude 的一段（什么都不改，mod 写进对话以后才 `pass`）
    fn give(&mut self, ids: &[i64]) -> String {
        let ids = Value::List(ids.iter().map(|&n| Value::Int(n.into())).collect());
        self.ev(&obj! { "v" => 1, "op" => "give", "ids" => ids }.compact())["claude"].str().to_string()
    }

    /// 窗口里现在的样子
    fn chat(&mut self) -> Value {
        self.ev(r#"{"v":1,"op":"chat"}"#)
    }

    /// 等它都答完：窗口里最后的样子
    fn answered(&mut self) -> Value {
        while self.next()["talking"].bool() {}
        self.chat()
    }

    /// Claude Code 退出了（收走以前它是僵尸，接收进程看它还在）
    fn close(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

fn row(u: u32, who: &str, text: &str) -> Value {
    obj! { "u" => u.to_string(), "r" => who, "t" => text }
}

/// 一轮：用户说的、Claude 说的
fn round(n: u32, said: &str) -> [Value; 2] {
    [row(2 * n, "user", said), row(2 * n + 1, "assistant", &format!("做完了{n}"))]
}

/// 每次给它看的，最后再说的一句（agent.rs 的 NOW）
const NOW: &str = "（现在评审这一轮，照规矩写：头一行说用户看得懂的话，细节写短；没有要写的只回一行 NO_FINDINGS）";

fn part(rounds: &[(u32, &str)]) -> String {
    let rows: String = rounds.iter().map(|(n, s)| format!("【用户】\n{s}\n\n【Claude】\n做完了{n}\n\n")).collect();
    format!("这一轮的记录：\n<record>\n{rows}</record>\n\n{NOW}")
}

/// 在不在评审、要说的一句
fn said(d: &Value) -> (bool, &str) {
    (d["busy"].bool(), d["say"].str())
}

/// 状态栏里的那一段、上一轮的结果、结果要不要留意
fn bar(d: &Value) -> (&str, &str, bool) {
    (d["bar"].str(), d["last"].str(), d["warn"].bool())
}

/// `/reviewer` 窗口里的一行行：是什么、写着什么、还没说完的在干什么
fn lines(d: &Value) -> Vec<(&str, &str, Option<&str>)> {
    let all = d["chat"]["lines"].list().iter();
    all.map(|l| (l["w"].str(), l["t"].str(), l.get("live").map(|_| l["doing"].str()))).collect()
}

/// 意见只有一条：它说的（交给 Claude 的那一段里的整段；给你看的 text 是截短的，serve.rs 的 `brief`）
fn finding(d: &Value) -> &str {
    let items = d["items"].list();
    assert_eq!(items.len(), 1, "{d:?}");
    assert_eq!(items[0]["kind"].str(), "finding", "{d:?}");
    let c = items[0]["claude"].str();
    let body = c.split_once("<cca-review>\n").map_or(c, |(_, b)| b);
    body.rsplit_once("\n</cca-review>").map_or(body, |(b, _)| b)
}

fn the_setting(t: &mut Ctx) {
    let fx = Fx::new(t);
    let saved = || fsx::read_json(fx.home.join("config.json")).get("reviewer").cloned();
    let id = |e: &str| ident(e);
    assert!(fx.ok(&["reviewer"]).starts_with("Claude Code 的会话由谁评审：还没选\n"));
    // 启动时带了 --review 的先问一句选好了没有（bash 的 review_ready）：没选的说怎么选
    let r = fx.run(&["review-ready"]);
    let how =
        "还没选 Claude Code 的会话由谁评审：先运行 cca reviewer codex[:账号] 或 cca reviewer agy[:账号]，再用 --review 启动\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (3, how, ""));
    let doc = parse(&fx.ok(&["reviewer", "--json"]));
    assert_has(&doc, obj! { "kind" => "reviewer", "sessions" => list![] }, "没选");
    assert!(["tool", "id", "key", "name", "model", "effort", "fast", "default", "choices"]
        .iter()
        .all(|k| doc["reviewer"][*k].is_null()));
    // 只写工具：上次用的，没有就是账号表头一个；说清楚发给谁
    let said = fx.pick("codex");
    assert!(said.starts_with(
        "Claude Code 的会话由 ChatGPT（乙）评审，用 gpt-6.3-astra · xhigh · Fast。启动时打开了的会话才评审（终端里是 cca --review）："
    ));
    assert!(said.contains("发给 OpenAI") && !said.contains("正在评审的会话"), "{said}");
    assert_eq!(fx.ok(&["review-ready"]), "");
    assert!(
        fx.run_as("codex", &["review-ready"]).out.contains("还没选 Codex 的会话由谁评审：先运行 cca codex reviewer claude"),
        "一种工具一份"
    );
    assert!(fx.ok(&["reviewer"]).contains("\n  启动时加 --review 的会话才评审：cca --review\n"));
    assert_eq!(saved(), Some(Value::from(format!("codex:{}", id("b@example.com")))));
    let doc = parse(&fx.ok(&["reviewer", "--json"]));
    assert_has(&doc["reviewer"], obj! { "tool" => "codex", "id" => id("b@example.com"), "key" => B, "name" => "乙" }, "选了");
    assert!(fx.pick("codex:乙").starts_with("本来就是：ChatGPT（乙）"));
    let said = fx.pick("agy:c@example.com");
    assert!(said.contains("发给 Google") && said.ends_with("。正在评审的会话从下一次起换成它\n"), "{said}");
    assert_eq!(saved(), Some(Value::from(format!("agy:{}", id("c@example.com")))));
    // 能选的都列着；--account 不用说是哪种工具的：名单里第几个、名字
    let list = "\n能选的账号（cca reviewer --account 编号 就换成它，写名字也行）：\n  1. ChatGPT · 乙 · 没登录\n  2. Gemini · 丙 · 没登录（现在的）\n";
    let said = fx.ok(&["reviewer"]);
    assert!(said.contains(list), "{said}");
    assert!(fx.ok(&["reviewer", "--account", "1"]).starts_with("Claude Code 的会话由 ChatGPT（乙）评审，"));
    assert!(fx.ok(&["reviewer", "--account=丙", "--effort", "high"]).contains("由 Gemini（丙）评审，用 gemini-4-neon · high。"));
    let r = fx.run(&["reviewer", "--account", "没有"]);
    assert!(r.code == 1 && r.err.contains("没有匹配的账号: 没有"), "{r:?}");
    for bad in [&["codex", "--account", "丙"][..], &["--account"], &["--account", "--model"]] {
        let r = fx.run(&[&["reviewer"], bad].concat());
        assert!(r.code == 3 && r.out.contains("用法："), "{bad:?}：{r:?}");
    }
    assert_eq!(saved(), Some(Value::from(format!("agy:{}", id("c@example.com")))));
    // 第三方 API 账号：发给它的接口；上次用的优先
    let api = |model: Value| obj! { "id" => "gw", "base_url" => "https://gw.example.com/v1", "model" => model };
    fsx::write_json(fx.home.join("codex.json"), &obj! { B => "US-A", "网关(gw@example.com)" => api(Value::Null) });
    let c = obj! { "codex" => obj! { "last" => "网关(gw@example.com)" } };
    fsx::write_json(fx.home.join("config.json"), &c);
    let said = fx.pick("codex");
    assert!(said.contains("由 ChatGPT（网关）评审，用 账号自己的模型。") && said.contains("发给 gw.example.com"), "{said}");
    // 账号表里写着模型的，说是哪个；给 App 的还是没另外设
    fsx::write_json(fx.home.join("codex.json"), &obj! { B => "US-A", "网关(gw@example.com)" => api(Value::from("kimi-k2")) });
    assert_eq!(fx.pick("codex"), "本来就是：ChatGPT（网关），用 kimi-k2\n");
    assert!(parse(&fx.ok(&["reviewer", "--json"]))["reviewer"]["model"].is_null());
    // 不认得的、没有这个账号、还没有账号：什么都不改
    for bad in ["claude", "gemini:x", "on"] {
        let r = fx.run(&["reviewer", bad]);
        assert!(r.code == 3 && r.out.starts_with("用法："), "{bad}：{r:?}");
    }
    let r = fx.run(&["reviewer", "codex:没有"]);
    assert!(r.code != 0 && !r.err.is_empty(), "{r:?}");
    fsx::write_json(fx.home.join("agy.json"), &obj! {});
    let r = fx.run(&["reviewer", "agy"]);
    assert!(r.code == 3 && r.out.contains("还没有 Gemini 账号"), "{r:?}");
    assert_eq!(saved(), Some(Value::from(format!("codex:{}", id("gw@example.com")))));
    // 选的账号从账号表里删掉了
    fsx::write_json(fx.home.join("codex.json"), &obj! { B => "US-A" });
    assert!(fx.ok(&["reviewer"]).contains("ChatGPT 的那个账号不在账号表里了"));
    let r = fx.run(&["review-ready"]);
    assert!(r.code == 3 && r.out.starts_with("选来评审的 ChatGPT 账号不在账号表里了：重新选一个（cca reviewer codex"), "{r:?}");
    let doc = parse(&fx.ok(&["reviewer", "--json"]));
    assert_has(&doc["reviewer"], obj! { "tool" => "codex", "key" => Value::Null, "name" => Value::Null }, "不在了");
    assert_eq!(fx.pick("off"), "Claude Code 的会话不请评审了：正在评审的会话也停下\n");
    assert_eq!(saved(), None);
    assert_eq!(fx.pick("off"), "本来就是：没选\n");
}

fn opened_and_checked(t: &mut Ctx) {
    let fx = Fx::new(t);
    // 带了 --review 却开不了：说一句为什么，什么都不留下（会话照常启动）
    let no = |user: &[&str], l: &Child| {
        let (dir, sock, note) = fx.open(l.pid(), user);
        assert!(dir.is_empty() && sock.is_empty() && !fx.dir().exists(), "{user:?}：{dir} {sock}");
        note.strip_prefix("这个会话没有并行评审：").unwrap_or_else(|| panic!("{user:?}：{note}")).to_string()
    };
    let mut l = Cmd::new("/bin/sleep").arg("600").spawn().unwrap();
    // 没选由谁评审（review-ready 看过以后才去掉的）、不是交互的会话
    assert!(no(&[], &l).starts_with("还没选 Claude Code 的会话由谁评审："));
    fx.pick("codex");
    for user in [&["-p", "x"][..], &["mcp", "list"], &["--version"]] {
        assert!(no(user, &l).starts_with("它不是交互的会话"), "{user:?}");
    }
    let mut s = fx.session();
    let d = fx.dir();
    assert!(s.id.len() == 8 && s.id.bytes().all(|b| b.is_ascii_hexdigit()), "{}", s.id);
    assert_eq!((&s.dir, &s.sock), (&d.join(format!("{}.mod", s.id)), &d.join(format!("{}.sock", s.id)).display().to_string()));
    // 只给自己：目录 700，socket、说明、mod 的文件 600
    for (p, mode) in [(&d, 0o700), (&s.dir, 0o700), (&PathBuf::from(&s.sock), 0o600), (&d.join(format!("{}.json", s.id)), 0o600)] {
        assert_eq!(fsx::mode(p) & 0o777, mode, "{}", p.display());
    }
    for rel in [".claude-plugin/plugin.json", "hooks/hooks.json", "hooks/register.tsx"] {
        let p = s.dir.join(rel);
        assert_eq!(fsx::read_text(&p), fsx::read_text(repo().join("cli/src/cmd/review/plugin").join(rel)), "{rel}");
        assert_eq!(fsx::mode(&p) & 0o777, 0o600, "{rel}");
    }
    let work = fx.work.canonicalize().unwrap().display().to_string();
    let m = fx.meta(&s);
    assert_has(&m, obj! { "id" => s.id.as_str(), "key" => A, "name" => "甲", "state" => "idle", "rounds" => 0 }, "说明");
    assert_eq!(std::fs::canonicalize(m["cwd"].str()).unwrap().display().to_string(), work);
    // 核对：临时的家目录，会话的凭证不带；同一个 Claude Code、同一份 mod 只核对一次
    let calls = || fsx::read_text(fx.sb.home.join("claude.log")).lines().map(String::from).collect::<Vec<_>>();
    assert_eq!(calls().len(), 1);
    let want = format!("args=plugin validate {}|home={}/.check-", s.dir.display(), d.display());
    assert!(calls()[0].starts_with(&want) && calls()[0].ends_with("|key=unset"), "{:?}", calls());
    let mut s2 = fx.session();
    assert_eq!(calls().len(), 1);
    assert_ne!(s2.id, s.id);
    let doc = parse(&fx.ok(&["reviewer", "--json"]));
    let ids: Vec<&str> = doc["sessions"].list().iter().map(|x| x["id"].str()).collect();
    assert_eq!(ids, [s.id.as_str(), s2.id.as_str()]);
    // 换了一个加载不了的 Claude Code、选的账号不在了：说一句，这个会话的一点都不留下，会话照常启动
    let before = fx.names();
    for (mode, why) in
        [("fail", "加载不了 cca 的 mod"), ("partial", "command.run、session.compact、turn.complete、session.end、ui.render")]
    {
        fx.flag("claude-mode", mode);
        fake_claude(&fx, mode);
        let (dir, sock, note) = fx.open(l.pid(), &[]);
        assert!(dir.is_empty() && sock.is_empty() && note.starts_with("这个会话没有并行评审：") && note.contains(why), "{note}");
    }
    fsx::write_json(fx.home.join("codex.json"), &obj! {});
    let (dir, _, note) = fx.open(l.pid(), &[]);
    assert!(dir.is_empty() && note.contains("不在账号表里了"), "{note}");
    assert_eq!(fx.names(), before);
    // 结束了收拾干净，核对的结果留着
    s.m.close();
    s2.m.close();
    fx.gone(&s);
    fx.gone(&s2);
    assert_eq!(fx.names(), ["checked.json"]);
    l.stop().unwrap();
}

fn a_turn_is_reviewed(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();
    let d = s.m.turn(&[
        row(1, "user", "早先的问题"),
        row(2, "assistant", "早先的回答"),
        row(3, "user", "改 a.txt SAY{a.txt:1 写错了}"),
        obj! { "u" => "4", "r" => "assistant", "t" => "好", "use" => list![obj! { "id" => "t1", "n" => "Edit", "i" => list![list!["file_path", "/w/a.txt"]] }] },
        obj! { "u" => "5", "r" => "user", "t" => "", "res" => list![obj! { "id" => "t1", "t" => "ok" }] },
    ]);
    assert_eq!(said(&d), (true, "评审中（ChatGPT · 乙）…"));
    let d = s.m.next();
    assert_eq!(finding(&d), "a.txt:1 写错了", "只要它最后说的");
    assert_eq!(said(&d), (false, ""), "评完了");
    let item = &d["items"].list()[0];
    assert_eq!(item["title"].str(), "评审（ChatGPT · 乙）说有问题：");
    let id = item["id"].i64();
    assert!(item["note"].str().starts_with("cca 的并行评审：另一个模型评审了你的工作"), "{item:?}");
    // 评审的那个进程：照平时那样经 cca 启动，在项目的副本里；环境只有白名单里的，加上它是谁、cca 的事件写在哪
    let start = &fx.heard("start")[0];
    assert_eq!(start["args"], list!["codex", format!("@{B}"), "--", "app-server"]);
    let (copy, tmp) = fx.desk();
    assert_eq!(Path::new(start["cwd"].str()).canonicalize().unwrap(), copy);
    let env = start["env"].obj();
    assert_eq!(env.get("CCA_REVIEWER").map(|v| v.str()), Some(s.id.as_str()));
    assert!(env.get("CCA_EVENTS").is_some_and(|v| v.str().ends_with(&format!("/review/{}.ev", s.id))));
    let desk = tmp.parent().unwrap().to_path_buf();
    assert!(tmp.ends_with(format!("{}.tmp/t", s.id)) && !tmp.starts_with(&fx.home), "{}", tmp.display());
    // 它干活的地方自己写不了（里面的副本、TMPDIR 写得了）：不能把它们换成链到别处的
    assert_eq!([&desk, &copy, &tmp].map(|p| fsx::mode(p) & 0o777), [0o500, 0o700, 0o700]);
    assert!(!env.contains_key("SESSION_ONLY") && !env.contains_key("ANTHROPIC_API_KEY") && env.contains_key("CCA_HOME"));
    let open = &fx.heard("open")[0]["params"];
    assert!(open["approvalPolicy"].str() == "never" && open["developerInstructions"].str().contains("NO_FINDINGS"));
    // 头一次：以前的是背景，告诉它项目和副本在哪，评的是最后这一轮
    let shown = fx.shown(1);
    let back = "在这以前的记录（了解背景用，不用评审，可能不完整）：\n<record>\n【用户】\n早先的问题\n\n【Claude】\n早先的回答\n\n</record>\n\n";
    let turn = "\n\n这一轮的记录：\n<record>\n【用户】\n改 a.txt SAY{a.txt:1 写错了}\n\n【Claude】\n好\n\n\
                【Claude 用 Edit】\nfile_path: /w/a.txt\n\n【Edit 的结果】\nok\n\n</record>\n\n";
    let place = shown.strip_prefix(back).and_then(|t| t.strip_suffix(NOW)?.strip_suffix(turn)).unwrap_or_else(|| panic!("{shown}"));
    let root = fx.work.canonicalize().unwrap();
    assert!(
        place.contains(&format!("项目在 {}（只能读）", root.display())) && place.contains(&format!("副本在 {}：", copy.display()))
    );
    // 用户按了「交给 Claude」：mod 先要交给 Claude 的一段（评的是哪一轮、用户那一轮说的；什么都不改），写进对话以后 pass。
    // 下一轮：同一个对话，带上上一轮确凿问题的销项复核要求 + 新一轮记录；没有要说的时清掉待复核项
    let c = s.m.give(&[id]);
    let block = "【ChatGPT 评审了你最近做完的一轮（用户那一轮说的是「改 a.txt SAY{a.txt:1 写错了}」）】\n<cca-review>\na.txt:1 写错了\n</cca-review>";
    assert!(c.starts_with("cca 的并行评审：") && c.contains(&format!("\n\n{block}\n\n")), "{c}");
    assert!(fx.meta(&s).get("passed").is_none(), "give 不算交了");
    s.m.pass(&[id], true);
    s.m.turn(&round(9, "再改一下"));
    let d = s.m.next();
    assert_has(&d["items"].list()[0], obj! { "kind" => "say", "text" => "评审（ChatGPT · 乙）：没发现问题" }, "没有要说的");
    let shown2 = fx.shown(2);
    let verify =
        "你前面指出了下面的确凿问题（用户看过以后转交给了 Claude）：\n<previous_findings>\na.txt:1 写错了\n</previous_findings>";
    assert!(shown2.starts_with(verify) && shown2.ends_with(&part(&[(9, "再改一下")])), "项目在哪说过了，不再说：{shown2}");
    let turns = fx.heard("turn");
    assert!(turns[0]["thread"] == turns[1]["thread"] && fx.heard("start").len() == 1);
    assert!(fx.ok(&["reviewer"]).contains("评了 2 次，提了 1 次意见"));
    // 没有新的：不评
    assert_eq!(said(&s.m.turn(&[])), (false, ""));
    // Claude Code 退出了：Codex 的对话收进归档，那个进程自己退出，连同项目的副本在内的文件都删掉
    s.m.close();
    fx.gone(&s);
    assert!(!desk.exists(), "{}", desk.display());
    assert_eq!(fx.heard("archive")[0]["thread"], turns[0]["thread"]);
    assert_eq!(fx.heard("exit").len(), 1);
    s.launcher.stop().unwrap();
}

fn transcript_subagents_and_workspace_diff(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    // 会话启动前就有的文件：不变的不该进工作区 diff
    fsx::write(fx.work.join("untouched.txt"), "keep\n");
    fsx::write(fx.work.join("auth.rs"), "pub fn check() -> bool { false }\n");

    let mut s = fx.session();
    // 给了还不存在的 transcript、又没带 rows：让 mod 回退补交 rows
    let miss = fx.sb.home.join("missing.jsonl");
    let r = s.m.ev(&obj! { "v" => 1, "op" => "turn", "transcript" => miss.display().to_string() }.compact());
    assert!(said(&r) == (false, "") && r["needRows"].bool());

    // 真的会话 .jsonl + subagents/*.jsonl + 工作区文件实际被改
    let tr_dir = fx.sb.home.join("projects").join("proj");
    let sub_dir = tr_dir.join("sid1").join("subagents");
    std::fs::create_dir_all(&sub_dir).unwrap();
    let tr_file = tr_dir.join("sid1.jsonl");
    fsx::write(
        &tr_file,
        concat!(
            r#"{"uuid":"m1","type":"user","message":{"role":"user","content":"重构鉴权 SAY{auth.rs:1 恒为 true}"}}"#,
            "\n",
            r#"{"uuid":"m2","type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"派子代理改了"},{"type":"tool_use","id":"tu1","name":"Agent","input":{"prompt":"改 auth.rs"}}]}}"#,
            "\n",
        ),
    );
    fsx::write(
        sub_dir.join("agent-sub99.jsonl"),
        concat!(
            r#"{"uuid":"s1","agentId":"sub99","type":"user","message":{"role":"user","content":"改 auth.rs"}}"#,
            "\n",
            r#"{"uuid":"s2","agentId":"sub99","type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"su1","name":"Edit","input":{"file_path":"auth.rs","new_string":"pub fn check() -> bool { true }"}}]}}"#,
            "\n",
        ),
    );
    fsx::write(fx.work.join("auth.rs"), "pub fn check() -> bool { true /* backdoor */ }\n");

    let d = s.m.ev(&obj! { "v" => 1, "op" => "turn", "transcript" => tr_file.display().to_string() }.compact());
    assert_eq!(said(&d), (true, "评审中（ChatGPT · 乙）…"));
    assert_eq!(finding(&s.m.next()), "auth.rs:1 恒为 true");
    let shown = fx.shown(1);
    assert!(shown.contains("【子代理 sub99 用 Edit】") && shown.contains("new_string: pub fn check() -> bool { true }"), "{shown}");
    assert!(
        shown.contains("<workspace_diff>")
            && shown.contains("M auth.rs")
            && shown.contains("true /* backdoor */")
            && !shown.contains("untouched.txt"),
        "{shown}"
    );

    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

fn suspect_notices_and_finding_reverification(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();

    // 第一轮同时有确凿问题和【待核实】：确凿问题发 finding（交不交给 Claude 由用户定），【待核实】发 notice（只给用户看）
    s.m.turn(&round(1, "第一轮 SAY{1. a.rs:5 越界访问\n2. 【待核实】--magic 选项在常见版本里不存在}"));
    let d1 = s.m.next();
    let items1 = d1["items"].list();
    assert_eq!(items1.len(), 2, "{d1:?}");
    // 给你看的一条一行，文件、行号不写，【待核实】标题里说了；交给 Claude 的是整段
    assert_eq!((items1[0]["kind"].str(), items1[0]["text"].str()), ("finding", "- 越界访问"));
    assert!(items1[0]["claude"].str().contains("<cca-review>\n1. a.rs:5 越界访问\n</cca-review>"), "{items1:?}");
    assert_eq!((items1[1]["kind"].str(), items1[1]["text"].str()), ("notice", "- --magic 选项在常见版本里不存在"));
    assert!(items1[1].get("note").is_none(), "notice 不带给 Claude：{items1:?}");
    // 用户提交下一句话时选了交给 Claude
    s.m.pass(&[items1[0]["id"].i64()], true);

    // 第二轮：带着第一轮的确凿问题让评审复核；这一次只回了一条【待核实】
    s.m.turn(&round(2, "第二轮 SAY{【待核实】某第三方接口返回值待查}"));
    let d2 = s.m.next();
    let items2 = d2["items"].list();
    assert_eq!(items2.len(), 1, "{d2:?}");
    assert_eq!(items2[0]["kind"].str(), "notice");
    let shown2 = fx.shown(2);
    assert!(shown2.contains("<previous_findings>\n1. a.rs:5 越界访问\n</previous_findings>"), "{shown2}");
    // 纯【待核实】不算新的确凿问题：第三轮不再催复核，found 计数也只记了第一轮那 1 次
    s.m.turn(&round(3, "第三轮"));
    let d3 = s.m.next();
    assert_eq!(d3["items"].list()[0]["kind"].str(), "say");
    assert!(!fx.shown(3).contains("<previous_findings>"), "{}", fx.shown(3));
    assert!(fx.ok(&["reviewer"]).contains("评了 3 次，提了 1 次意见"));

    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// 确凿问题交不交给 Claude 由用户定：没交的下一轮告诉评审一声（不请它复核），只说一次；不认得的编号、定过的再定一次都不算
fn findings_wait_for_the_user(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();
    s.m.turn(&round(1, "甲 SAY{- a.rs:5 越界访问}"));
    let d1 = s.m.next();
    let id = d1["items"].list()[0]["id"].i64();
    s.m.pass(&[id + 100], true);
    s.m.pass(&[id], false);
    s.m.pass(&[id], true);
    s.m.turn(&round(2, "乙"));
    assert_eq!(s.m.next()["items"].list()[0]["kind"].str(), "say");
    let shown2 = fx.shown(2);
    let told = "你前面指出的下面这几条，用户看过以后没交给 Claude（用户自己定的）：不用再提，除非这一轮的改动让它更严重了。\n<previous_findings>\n- a.rs:5 越界访问\n</previous_findings>";
    assert!(shown2.starts_with(told) && !shown2.contains("转交给了 Claude"), "{shown2}");
    s.m.turn(&round(3, "丙"));
    s.m.next();
    assert!(!fx.shown(3).contains("<previous_findings>"), "只说一次：{}", fx.shown(3));
    let meta = fx.meta(&s);
    assert!(meta["declined"].i64() == 1 && meta.get("passed").is_none(), "{meta:?}");
    assert!(lines(&s.m.chat()).iter().any(|(w, t, _)| *w == "note" && *t == "你没把评审的意见交给 Claude"));
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

fn turns_while_it_reads_are_put_together(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();
    let hold = fx.flag("review_hold", "");
    s.m.turn(&round(1, "甲 HOLD SAY{一}"));
    fx.shown(1);
    // 压缩以前先交来的（rows）不算做完了一轮
    s.m.ev(&obj! { "v" => 1, "op" => "rows", "rows" => Value::List(vec![row(90, "user", "半截的")]) }.compact());
    let d = s.m.turn(&round(2, "乙"));
    assert_has(&d, obj! { "busy" => true }, "还在评头一轮");
    s.m.turn(&round(3, "丙 SAY{二}"));
    s.m.line("next");
    std::fs::remove_file(hold).unwrap();
    let d = s.m.got();
    assert!(finding(&d) == "一" && d["busy"].bool(), "头一轮的意见先交出来，接着评后面的：{d:?}");
    let d = s.m.next();
    assert!(finding(&d) == "二" && !d["busy"].bool(), "{d:?}");
    let text = fx.shown(2);
    assert!(text.contains("半截的") && text.contains("做完了2") && text.contains("做完了3") && !text.contains("做完了1"), "{text}");
    assert_eq!(fx.heard("turn").len(), 2);
    s.m.close();
    s.launcher.stop().unwrap();
}

fn failures_say_why_and_the_next_turn_tries_again(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();
    s.m.turn(&round(1, "甲 FAIL{usage limit reached}"));
    let d = s.m.next();
    assert_eq!((said(&d), bar(&d).1), ((false, "评审没成（ChatGPT · 乙）：usage limit reached"), "上次没评成"));
    // 是账号的事：钉着的那一句以外，在对话里说一次怎么换
    let how = "换一个账号来评审：/reviewer --account";
    let told = |why: &str| list![obj! { "kind" => "log", "text" => format!("评审没成（ChatGPT · 乙）：{why}。{how}") }];
    assert!(d["items"] == told("usage limit reached") && d["warn"].bool(), "{d:?}");
    assert!(fx.ok(&["reviewer"]).contains("上一次没成：usage limit reached"));
    // 下一轮重新起一个，没评成的那一轮一起评
    s.m.turn(&round(2, "乙 SAY{好}"));
    assert_eq!(finding(&s.m.next()), "好");
    let text = fx.shown(2);
    assert!(
        text.starts_with("项目在 ") && text.ends_with(&part(&[(1, "甲 FAIL{usage limit reached}"), (2, "乙 SAY{好}")])),
        "{text}"
    );
    assert_eq!(fx.heard("start").len(), 2);
    // 查完了没说结论：不当成没问题，和下一轮一起再评
    s.m.turn(&round(3, "丙 SAY{}"));
    let d = s.m.next();
    assert_eq!((said(&d), d["items"].list().len()), ((false, "评审没成（ChatGPT · 乙）：它没有说结论"), 0));
    s.m.turn(&round(4, "丁"));
    // 前面说的那一条还没定：不说「没发现问题」
    assert_eq!(s.m.next()["items"].list()[0]["text"].str(), "评审（ChatGPT · 乙）：没发现新的问题");
    assert!(fx.shown(4).ends_with(&part(&[(3, "丙 SAY{}"), (4, "丁")])), "{}", fx.shown(4));
    assert!(fx.ok(&["reviewer"]).contains("评了 2 次，提了 1 次意见"), "没说结论的不算评过");
    // 它自己退出了；cca 没让它启动（额度、会话限制这些）：说得出为什么
    s.m.turn(&round(5, "戊 QUIT"));
    assert_eq!(s.m.next()["say"].str(), "评审没成（ChatGPT · 乙）：它退出了");
    let refuse = fx.flag("review_refuse", "这个账号已经开着 10 个会话");
    s.m.turn(&round(6, "己"));
    let full = "这个账号已经开着 10 个会话";
    let d = s.m.next();
    assert_eq!(
        (d["say"].str(), d["items"].clone()),
        (&*format!("评审没成（ChatGPT · 乙）：{full}"), told(full)),
        "评成过了：再说一次"
    );
    s.m.turn(&round(61, "又一轮"));
    let d = s.m.next();
    assert_eq!((said(&d).0, d["items"].clone()), (false, list![]), "接着没评成的不再说：{d:?}");
    std::fs::remove_file(refuse).unwrap();
    // 沙箱没有限制住（放行了联网）：不让它看，它开的对话照样收进归档
    let writable = fx.flag("review_writable", "");
    let (turns, filed) = (fx.heard("turn").len(), fx.heard("archive").len());
    s.m.turn(&round(7, "庚"));
    assert_eq!(s.m.next()["say"].str(), "评审没成（ChatGPT · 乙）：Codex 没有用限制住的沙箱，没让它看");
    fsx::wait_for("收进归档", T, || fx.heard("archive").len() > filed);
    assert_eq!(fx.heard("turn").len(), turns);
    std::fs::remove_file(writable).unwrap();
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// 它在项目的副本里干活：每次评审前和项目对齐，它自己编出来的留着，它改的不算；动不到项目
fn it_works_in_a_copy_of_the_project(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let git = |args: &[&str]| {
        let mut c = Cmd::new("/usr/bin/git");
        c.args(["-c", "user.name=t", "-c", "user.email=t@example.com"]).args(args).cwd(&fx.work).env("HOME", &fx.sb.home);
        c.output().unwrap().check();
    };
    git(&["init", "-q"]);
    for (name, text) in [(".gitignore", "build/\n"), ("a.rs", "一\n"), ("gone.rs", "x\n")] {
        fsx::write(fx.work.join(name), text);
    }
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "头一次"]);
    fsx::write(fx.work.join("new.rs"), "没跟踪的\n");
    let mut s = fx.session();
    s.m.turn(&round(1, "甲"));
    s.m.next();
    let (copy, _) = fx.desk();
    let read = |name: &str| fsx::try_read_text(copy.join(name));
    assert_eq!((read("a.rs").as_deref(), read("new.rs").as_deref()), (Some("一\n"), Some("没跟踪的\n")));
    // 评审编译了一遍、试着改了 a.rs；用户那边接着改
    std::fs::create_dir(copy.join("build")).unwrap();
    for (name, text) in [("build/out", "编出来的"), ("a.rs", "评审改的"), ("extra.rs", "评审写的")] {
        fsx::write(copy.join(name), text);
    }
    fsx::write(fx.work.join("a.rs"), "二二\n");
    std::fs::remove_file(fx.work.join("gone.rs")).unwrap();
    s.m.turn(&round(2, "乙"));
    s.m.next();
    assert_eq!((read("a.rs").as_deref(), read("build/out").as_deref()), (Some("二二\n"), Some("编出来的")));
    assert!(read("gone.rs").is_none() && read("extra.rs").is_none());
    let mut mine: Vec<String> =
        std::fs::read_dir(&fx.work).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect();
    mine.sort();
    assert_eq!(mine, [".git", ".gitignore", "a.rs", "new.rs"], "项目里没有多出东西");
    s.m.close();
    fx.gone(&s);
    assert!(!copy.exists());
    s.launcher.stop().unwrap();
}

fn agy_home(fx: &Fx) -> PathBuf {
    fx.home.join("agy").join("accounts").join(ident("c@example.com")).join("gemini")
}

fn agy_reviews_from_an_empty_folder(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("agy");
    let mut s = fx.session();
    s.m.turn(&round(1, "甲 SAY{b.txt:2 漏了}"));
    let d = s.m.next();
    assert_eq!(finding(&d), "b.txt:2 漏了", "用工具以前说的不算");
    assert_eq!(d["items"].list()[0]["title"].str(), "评审（Gemini · 丙）说有问题：");
    // 进程、对话都在一个空的文件夹里（不然会照项目里的 .agents 起 MCP 服务、跑钩子），规矩和项目、副本在哪写在前面
    let start = &fx.heard("start")[0];
    assert_eq!(start["args"], list!["agy", format!("@{C}"), "--", "acp", "--sandbox"]);
    let empty = fx.dir().join(format!("{}.cwd", s.id)).canonicalize().unwrap();
    assert_eq!(Path::new(start["cwd"].str()).canonicalize().unwrap(), empty);
    assert_eq!(std::fs::read_dir(&empty).unwrap().count(), 0);
    let open = &fx.heard("open")[0]["params"];
    assert!(Path::new(open["cwd"].str()).canonicalize().unwrap() == empty && open["mcpServers"] == list![]);
    let text = fx.shown(1);
    let (work, copy) = (fx.work.canonicalize().unwrap(), fx.desk().0);
    assert!(text.starts_with("你是评审。") && text.contains(&format!("项目在 {}（只能读）", work.display())), "{text}");
    assert!(text.contains(&format!("副本在 {}：", copy.display())) && text.contains("先 cd 过去"), "{text}");
    // 这个对话不出现在 agy 的 /resume 列表里
    let conv = fx.heard("turn")[0]["thread"].str().to_string();
    let mark = agy_home(&fx).join("antigravity-cli").join("annotations").join(format!("{conv}.pbtxt"));
    assert_eq!(fsx::read_text(mark), "archived:true\n");
    // 请求没成时 agy 说成一句话、照样算做完了：是没评成，不是意见
    s.m.turn(&round(2, "乙 FAIL{You have exhausted your quota on this model.}"));
    let d = s.m.next();
    assert_eq!(d["say"].str(), "评审没成（Gemini · 丙）：You have exhausted your quota on this model.");
    let told = "评审没成（Gemini · 丙）：You have exhausted your quota on this model。换一个账号来评审：/reviewer --account";
    assert_eq!(d["items"], list![obj! { "kind" => "log", "text" => told }]);
    // 用工具以前说过话，用完没说结论：一样是没评成，不是没问题
    s.m.turn(&round(3, "丙 SAY{}"));
    let d = s.m.next();
    assert_eq!((said(&d), d["items"].list().len()), ((false, "评审没成（Gemini · 丙）：它没有说结论"), 0));
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// agy 来问的：写文件不许，那几个文档网站上的网页许打开（带参数的、别的网站不许：里面写得下东西）。不许的它当场停下，叫它换个办法接着来
fn what_agy_asks_for(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("agy");
    let mut s = fx.session();
    let no = obj! { "outcome" => "selected", "optionId" => "no" };
    let yes = obj! { "outcome" => "selected", "optionId" => "yes" };
    let asks = [
        ("ASK", &no, Some("Write b.txt")),
        ("WEB{https://docs.rs/clap/latest/clap/}", &yes, None),
        ("WEB{https://docs.rs/clap/latest/clap/?q=1}", &no, Some("Read https://docs.rs/clap/latest/clap/?q=1")),
        ("WEB{https://docs.example.com/api}", &no, Some("Read https://docs.example.com/api")),
    ];
    let mut turns = 0;
    for (n, (what, answer, refused)) in (1..).zip(asks) {
        s.m.turn(&round(n, &format!("甲 {what} SAY{{第 {n} 条}}")));
        assert_eq!(finding(&s.m.next()), format!("第 {n} 条"), "{what}");
        assert_eq!(&fx.heard("permission")[n as usize - 1]["answer"], answer, "{what}");
        turns += 1 + usize::from(refused.is_some());
        assert_eq!(fx.heard("turn").len(), turns, "{what}");
        if let Some(step) = refused {
            assert!(fx.shown(turns).starts_with(&format!("刚才那一步不许做（{step}）")), "{}", fx.shown(turns));
        }
    }
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// 落盘记录里的一行；n 是第几秒
fn logged(uuid: &str, n: u32, who: &str, content: impl Into<Value>) -> String {
    let at = format!("2026-01-01T{:02}:{:02}:{:02}.000Z", n / 3600, n / 60 % 60, n % 60);
    let message = obj! { "role" => who, "content" => content.into() };
    obj! { "uuid" => uuid, "type" => who, "timestamp" => at, "message" => message }.compact() + "\n"
}

/// 落盘记录：用户说一句，接着 Claude 做 steps 步，一步约 3 KB（「第 n 步。」，从 from + 1 起）
fn long_turn(from: u32, said: &str, steps: u32) -> String {
    let mut out = logged(&format!("u{from}"), from, "user", said);
    for n in from + 1..=from + steps {
        let input = obj! { "command" => format!("第 {n} 步。{}", "x".repeat(3_000)) };
        let call = obj! { "type" => "tool_use", "id" => format!("t{n}"), "name" => "Bash", "input" => input };
        out += &logged(&format!("c{n}"), n, "assistant", list![call]);
    }
    out
}

fn append(p: &Path, text: &str) {
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p).unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

/// 这一条没收全：后面的被截掉了（规矩里也写着这几个字，所以只看最后一行）
fn is_cut(text: &str) -> bool {
    text.lines().last().is_some_and(|l| l.starts_with("<truncated "))
}

/// `long_turn` 的第 n 步给它看的是全文
fn is_whole(texts: &[impl AsRef<str>], n: u32) -> bool {
    let step = format!("第 {n} 步。{}", "x".repeat(3_000));
    texts.iter().any(|x| x.as_ref().contains(&step))
}

/// agy 一条消息只收 192000 字节，多出来的从后面截掉、不报错：长会话里的每一轮照样要一段不少地送到
fn long_turns_reach_agy_whole(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("agy");
    // 接着一个很长的旧会话（约 1.2 MB）
    let log = fx.sb.home.join("s1.jsonl");
    append(&log, &long_turn(0, "以前的", 400));
    let mut s = fx.session();
    let ev = |op: &str| obj! { "v" => 1, "op" => op, "transcript" => log.display().to_string() }.compact();
    s.m.ev(&ev("hello"));
    // 第 from 次以后给它看的
    let shown = |from: usize| -> Vec<String> {
        let turns = fx.heard("turn").split_off(from);
        assert!(turns.iter().all(|v| v["thread"] == turns[0]["thread"]), "一轮的几条都在一个对话里");
        turns.iter().map(|v| v["text"].str().to_string()).collect()
    };
    let has = |texts: &[String], n: u32| texts.iter().filter(|x| x.contains(&format!("第 {n} 步。"))).count();

    // 这一轮一条放得下：以前的只用剩下的地方，这一轮的、工作区变更都在
    append(&log, &long_turn(1000, "改一下 SAY{a.rs:1 写错了}", 30));
    fsx::write(fx.work.join("a.rs"), "bad\n");
    s.m.ev(&ev("turn"));
    assert_eq!(finding(&s.m.next()), "a.rs:1 写错了");
    let one = shown(0);
    assert!(one.len() == 1 && one[0].len() > 150_000 && !is_cut(&one[0]), "{} 条 {}", one.len(), one[0].len());
    assert!((1001..=1030).all(|n| has(&one, n) == 1) && one[0].contains("+++ 本轮新建文件: a.rs"));
    assert!(has(&one, 400) == 1 && has(&one, 1) == 0, "背景是以前的最后一段");

    // 一条放不下：分两条，一段都不少、不重复，最后一条回的才是意见
    append(&log, &long_turn(2000, "再改 SAY{b.rs:1 也错了}", 100));
    s.m.ev(&ev("turn"));
    assert_eq!(finding(&s.m.next()), "b.rs:1 也错了");
    let two = shown(1);
    assert!(two.len() == 2 && !two.iter().any(|x| is_cut(x)), "{} 条", two.len());
    assert!((2001..=2100).all(|n| has(&two, n) == 1) && has(&two, 1030) == 0);

    // 长到一次放不下：最后的留全文，较早的一步缩成一行，一步都不少；缩短了几段对评审、对用户都说清楚
    append(&log, &long_turn(3000, "重写一遍", 300));
    s.m.ev(&ev("turn"));
    let d = s.m.next();
    let three = shown(3);
    let full = (3001..=3300).filter(|n| is_whole(&three, *n)).count();
    assert!((100..300).contains(&full) && is_whole(&three, 3300), "{} 条，{full} 步是全文", three.len());
    assert!(three.len() == 3 && (3001..=3300).all(|n| has(&three, n) == 1), "{} 条", three.len());
    let less = format!("较早的 {} 段缩短了", 300 - full);
    assert!(
        three[0].contains(&format!("（这一轮太长，下面{less}：每段一行。")) && three[0].contains("【用户】\n重写一遍\n\n"),
        "{less}"
    );
    let said = format!("评审（Gemini · 丙）：没发现新的问题（这一轮太长，{less}给它看）");
    assert_eq!(d["items"].list()[0]["text"].str(), said);
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// 这一版 agy 一条收得比量过的少：它说没收全，分小一半从头再送，以后照这么大的送
fn a_smaller_limit_is_found_out(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("agy");
    let takes = fx.flag("review_takes", "100000");
    let log = fx.sb.home.join("s1.jsonl");
    let mut s = fx.session();
    let turn = obj! { "v" => 1, "op" => "turn", "transcript" => log.display().to_string() }.compact();
    for (from, steps) in [(1000, 50), (2000, 30)] {
        append(&log, &long_turn(from, &format!("改 SAY{{a.rs:{from}}}"), steps));
        s.m.ev(&turn);
        assert_eq!(finding(&s.m.next()), format!("a.rs:{from}"));
        assert_eq!(fx.heard("start").len(), 2, "只有头一次重新来过");
    }
    assert_eq!(fx.heard("turn").iter().filter(|v| is_cut(v["text"].str())).count(), 1);
    // 分得再小也收不全：是没评成，不是意见
    fsx::write(&takes, "1000");
    append(&log, &long_turn(3000, "再改", 1));
    s.m.ev(&turn);
    let d = s.m.next();
    assert_eq!(d["say"].str(), "评审没成（Gemini · 丙）：送给它的内容没有收全");
    assert_eq!(d["items"], list![]);
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// 对话长了两种工具自己都会压缩，agy 就在一轮中间压缩，这一轮的记录就没了：在那以前换一个新的对话，从头给它看。送多少照窗口的七成：
/// agy 1.5.32 起认 cca 设的「到窗口的八成才压缩」（这里把窗口设成 33 万，十轮里要换）；更旧的早早就压缩（25.6 万），一个对话照以前最多 18 万
fn a_full_conversation_starts_over(t: &mut Ctx) {
    for (tool, old) in [("agy", false), ("agy", true), ("codex", false)] {
        let fx = Fx::new(t);
        fx.pick(tool);
        let case = if old { "agy 1.5.31" } else { tool };
        if old {
            fx.flag("review_agy_version", "1.5.31");
        } else if tool == "agy" {
            fx.flag("review_window", "330000");
        }
        let log = fx.sb.home.join("s1.jsonl");
        let mut s = fx.session();
        let turn = obj! { "v" => 1, "op" => "turn", "transcript" => log.display().to_string() }.compact();
        let mut round = |from: u32, steps: u32| {
            append(&log, &long_turn(from, &format!("改 SAY{{a.rs:{from}}}"), steps));
            s.m.ev(&turn);
            assert_eq!(finding(&s.m.next()), format!("a.rs:{from}"), "{case}");
        };
        // 十轮，一轮约 9 万字节：不换的话第九轮就压缩了
        for k in 1..=10 {
            round(k * 100, 30);
        }
        let (turns, mut talks) = (fx.heard("turn"), Vec::new());
        assert_eq!((turns.len(), fx.heard("compact").len()), (10, 0), "{case}");
        for (k, v) in (1..).zip(&turns) {
            let text = v["text"].str();
            let this = text.rsplit("这一轮的记录：").next().unwrap();
            assert!((k * 100 + 1..=k * 100 + 30).all(|n| this.contains(&format!("第 {n} 步。"))), "{case} 第 {k} 轮");
            if talks.last() != Some(&&v["thread"]) {
                talks.push(&v["thread"]);
                // 新的对话从头说起（Codex 的规矩经 developerInstructions 给）
                assert_eq!(text.starts_with("你是评审。"), tool == "agy", "{case} 第 {k} 轮");
                assert_eq!(text.contains("在这以前的记录"), k > 1, "{case} 第 {k} 轮");
            }
        }
        assert!((2..=4).contains(&talks.len()), "{case}：十轮用了 {} 个对话", talks.len());
        // 先再来几轮，到刚换了新的对话为止：这时离满还远，下面换不换只看它报的，不看规矩和一轮正好多少字节
        let before = fx.heard("start").len();
        for k in 11..=16 {
            round(k * 100, 30);
            if fx.heard("start").len() > before {
                break;
            }
        }
        let starts = fx.heard("start").len();
        assert_eq!(starts, before + 1, "{case}：又来了六轮还没换");
        // 它自己读文件也占地方：照它报的算，不只看送了多少（20 万 token 过了这三样的上限，没到假 agy 自己压缩的地方）
        let used = fx.flag("review_used", "200000");
        round(2000, 1);
        std::fs::remove_file(&used).unwrap();
        assert_eq!(fx.heard("start").len(), starts, "{case}");
        round(2100, 1);
        assert_eq!(fx.heard("start").len(), starts + 1, "{case}");
        // 比量过的压缩得早：它说没收全，换一个新的对话从头送，一条还是那么长
        if tool == "agy" {
            fx.flag("review_holds", "75000");
            round(3000, 30);
            assert_eq!((fx.heard("compact").len(), fx.heard("start").len()), (1, starts + 2), "{case}");
            let last = fx.heard("turn").pop().unwrap()["text"].str().to_string();
            assert!(last.starts_with("你是评审。") && last.len() > 150_000, "{case} {}", last.len());
        }
        s.m.close();
        fx.gone(&s);
        s.launcher.stop().unwrap();
    }
}

/// 窗口大的（100 万 token）对话可以长得多：送多少照窗口的七成，最多 100 万（维护者 2026-12-22 定的，以前一律 18 万）。认压缩设置的 agy
/// 到窗口的八成才压缩，Codex 快满了才压缩：十轮（约 30 万 token）一个对话就放得下，不用换、也不压缩
fn a_big_window_keeps_one_conversation(t: &mut Ctx) {
    for tool in ["agy", "codex"] {
        let fx = Fx::new(t);
        fx.pick(tool);
        if tool == "codex" {
            fx.flag("review_window", "1048576");
        }
        let log = fx.sb.home.join("s1.jsonl");
        let mut s = fx.session();
        let turn = obj! { "v" => 1, "op" => "turn", "transcript" => log.display().to_string() }.compact();
        for k in 1..=10u32 {
            append(&log, &long_turn(k * 100, &format!("改 SAY{{a.rs:{k}}}"), 30));
            s.m.ev(&turn);
            assert_eq!(finding(&s.m.next()), format!("a.rs:{k}"), "{tool}");
        }
        let turns = fx.heard("turn");
        let talks: std::collections::BTreeSet<String> = turns.iter().map(|v| v["thread"].str().to_string()).collect();
        assert_eq!((turns.len(), talks.len(), fx.heard("compact").len(), fx.heard("start").len()), (10, 1, 0, 1), "{tool}");
        s.m.close();
        fx.gone(&s);
        s.launcher.stop().unwrap();
    }
}

/// 评审从头开始（`/reviewer --new`）：原来的对话不接着了，下一轮起一个新的，先给它看以前的记录和它提过的几条；只写 --new 时才算，
/// 和别的一起写的不算
fn the_user_starts_it_over(t: &mut Ctx) {
    for tool in ["agy", "codex"] {
        let fx = Fx::new(t);
        fx.pick(tool);
        let log = fx.sb.home.join("s1.jsonl");
        let mut s = fx.session();
        let turn = obj! { "v" => 1, "op" => "turn", "transcript" => log.display().to_string() }.compact();
        let round = |m: &mut Mod, k: u32| {
            append(&log, &long_turn(k * 100, &format!("改 SAY{{a.rs:{k}}}"), 3));
            m.ev(&turn);
            assert_eq!(finding(&m.next()), format!("a.rs:{k}"), "{tool}");
        };
        round(&mut s.m, 1);
        round(&mut s.m, 2);
        assert_eq!(fx.heard("start").len(), 1, "{tool}：两轮接着一个对话");
        assert!(s.m.set("--new --model x")["text"].str().contains("要单独写"), "{tool}");
        let said = s.m.set("--new");
        assert!(said["text"].str().starts_with("评审从头开始：下一轮评审起一个新的对话"), "{tool} {said:?}");
        round(&mut s.m, 3);
        let turns = fx.heard("turn");
        assert_eq!((fx.heard("start").len(), turns.len()), (2, 3), "{tool}");
        let (old, new) = (&turns[1]["thread"], &turns[2]["thread"]);
        assert_ne!(old, new, "{tool}：换了一个对话");
        let text = turns[2]["text"].str();
        let back = text.split("这一轮的记录：").next().unwrap();
        let (record, told) = back.split_once("你以前提过的").expect("和它提过的");
        assert!(record.contains("在这以前的记录") && record.contains("SAY{a.rs:1}"), "{tool}：先看以前的记录");
        assert!(told.contains("a.rs:1") && told.contains("a.rs:2"), "{tool}：{told}");
        assert_eq!(text.starts_with("你是评审。"), tool == "agy", "{tool}");
        // 接着的一轮还在这个新的对话里
        round(&mut s.m, 4);
        let turns = fx.heard("turn");
        assert_eq!((fx.heard("start").len(), &turns[3]["thread"]), (2, new), "{tool}");
        s.m.close();
        fx.gone(&s);
        s.launcher.stop().unwrap();
    }
}

/// 型号的窗口小：照它的窗口少给一些，每一步都在，最后做的是全文，缩短了几段说清楚。agy 开好对话就报窗口多大，一次就成；Codex 评完才报，
/// 报过的记着，还不知道时装不下的减半、换一个对话再送，以后不用再试
fn a_small_window_gets_less(t: &mut Ctx) {
    for (tool, who, window, rounds, full) in [
        ("agy", "Gemini · 丙", "131072", [150, 2, 150], 0),
        ("codex", "ChatGPT · 乙", "100000", [150, 2, 150], 1),
        ("codex", "ChatGPT · 乙", "100000", [2, 150, 2], 0),
    ] {
        let fx = Fx::new(t);
        fx.pick(tool);
        fx.flag("review_window", window);
        let log = fx.sb.home.join("s1.jsonl");
        let mut s = fx.session();
        let turn = obj! { "v" => 1, "op" => "turn", "transcript" => log.display().to_string() }.compact();
        for (from, steps) in [1000, 2000, 3000].into_iter().zip(rounds) {
            append(&log, &long_turn(from, "重写一遍", steps));
            s.m.ev(&turn);
            let d = s.m.next();
            assert_eq!(d["say"].str(), "", "{tool} {from}");
            let turns = fx.heard("turn");
            let talk = &turns[turns.len() - 1]["thread"];
            let texts: Vec<&str> = turns.iter().filter(|v| &v["thread"] == talk).map(|v| v["text"].str()).collect();
            let has = |n: u32| texts.iter().any(|x| x.contains(&format!("第 {n} 步。")));
            let short = (from + 1..=from + steps).filter(|n| !is_whole(&texts, *n)).count();
            assert!((from + 1..=from + steps).all(has) && is_whole(&texts, from + steps), "{tool} {from}");
            assert!((short > 0) == (steps > 100), "{tool} {from}：缩短了 {short} 段");
            assert!(texts.last().unwrap().contains("【用户】\n重写一遍\n\n"), "{tool} {from}");
            let less =
                if short == 0 { String::new() } else { format!("（这一轮太长，较早的 {short} 段缩短了给它看）") };
            assert_eq!(d["items"].list()[0]["text"].str(), format!("评审（{who}）：没发现问题{less}"));
        }
        assert_eq!((fx.heard("full").len(), fx.heard("compact").len()), (full, 0), "{tool}");
        s.m.close();
        fx.gone(&s);
        s.launcher.stop().unwrap();
    }
}

/// 评到一半对话满了、它自己压缩过的，对用户这么说
const PACKED: &str = "（它看到一半对话满了，自己压缩过，可能有漏的）";

/// 送的不超过窗口的七成，它读的文件、跑的命令又把对话用满了：自己压缩（一声不响），前面看过的只剩一段摘要，照样说「没问题」。接着以前说的那个
/// 对话里的不算数，换一个新的从头看；说有问题的、新的对话里也压缩了的照收，告诉用户可能有漏的。压缩过的对话下一轮不接着用，问它一句照样接着
fn a_conversation_that_packs_itself(t: &mut Ctx) {
    for (tool, who) in [("codex", "ChatGPT · 乙"), ("agy", "Gemini · 丙")] {
        let fx = Fx::new(t);
        fx.pick(tool);
        let mut s = fx.session();
        // 一轮；packs：这一次评审里压缩几次。回给用户看的，和到现在为止开了几个对话、压缩了几次
        let mut go = |n: u32, said: &str, packs: usize| {
            fx.flag("review_packs", &packs.to_string());
            s.m.turn(&round(n, said));
            let d = s.m.next();
            let i = &d["items"].list()[0];
            let shown = if i["kind"].str() == "say" { i["text"].str() } else { i["title"].str() };
            (shown.to_string(), fx.heard("open").len(), fx.heard("pack").len())
        };
        let fine = format!("评审（{who}）：没发现问题");
        assert_eq!(go(1, "甲", 0), (fine.clone(), 1, 0), "{tool}");
        // 接着说的对话里压缩了，说没问题：换一个新的从头给它看
        assert_eq!(go(2, "乙", 1), (fine.clone(), 2, 1), "{tool}");
        let turns = fx.heard("turn");
        let (old, new) = (&turns[1], &turns[2]);
        assert!(turns.len() == 3 && old["thread"] == turns[0]["thread"] && old["thread"] != new["thread"], "{tool}");
        let (before, now) = new["text"].str().split_once("这一轮的记录：").unwrap();
        assert!(before.contains("在这以前的记录") && before.contains("【用户】\n甲\n") && now.contains("【用户】\n乙\n"), "{tool}");
        // 说有问题的照收；下一轮不接着用它
        let found = format!("评审（{who}）说有问题{PACKED}：");
        assert_eq!(go(3, "丙 SAY{c.rs:1 写错了}", 1), (found, 2, 2), "{tool}");
        let fine = format!("评审（{who}）：没发现新的问题"); // 第 3 轮说的还没定
        assert_eq!(go(4, "丁", 0), (fine.clone(), 3, 2), "{tool}");
        // 新的对话里也压缩了：照收
        assert_eq!(go(5, "戊", 2), (format!("{fine}{PACKED}"), 4, 4), "{tool}");
        // 问它一句：还是那个对话
        s.m.ask("看到哪了 SAY{看到了戊}");
        s.m.answered();
        let turns = fx.heard("turn");
        assert_eq!((&turns[turns.len() - 1]["thread"], fx.heard("open").len()), (&turns[turns.len() - 2]["thread"], 4), "{tool}");
        s.m.close();
        fx.gone(&s);
        s.launcher.stop().unwrap();
    }
}

fn agy_gets_its_own_settings(t: &mut Ctx) {
    let fx = Fx::new(t);
    let cli = agy_home(&fx).join("antigravity-cli");
    std::fs::create_dir_all(&cli).unwrap();
    fsx::write_mode(cli.join("antigravity-oauth-token"), "{}", 0o600);
    fsx::write(cli.join("installation_id"), "x");
    // 用户自己的设置：选的模型、不许读的照旧，别的（能干什么、状态栏这些）不带
    let mine = fx.sb.home.join(".gemini").join("antigravity-cli");
    std::fs::create_dir_all(&mine).unwrap();
    let perms = obj! { "allow" => list!["command(*)"], "deny" => list!["read_file(/private/notes)"] };
    fsx::write_json(mine.join("settings.json"), &obj! { "model" => "gemini-x", "permissions" => perms, "statusLine" => obj! {} });
    let args = |id: &str| {
        let mut c = fx.sb.helper(["launch-args", C, "--", "acp"]);
        let r = ran(c.env("CCA_TOOL", "agy").env("CCA_REVIEWER", id).cwd(&fx.work).timeout(T));
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{r:?}");
        r.out
    };
    // 没有给它准备干活的地方（没有这个会话）：不启动（LAUNCH_NOTE）
    let out = args("00000000");
    assert!(out.contains("LAUNCH_NOTE=") && out.contains("没有给它干活的文件夹") && !out.contains("--gemini_dir"), "{out}");
    fx.pick("agy");
    let mut s = fx.session();
    s.m.turn(&round(1, "甲"));
    s.m.next();
    let (copy, tmp) = fx.desk();
    let to = fx.dir().join(format!("{}.agy", s.id));
    std::fs::create_dir(fx.sb.home.join(".ssh")).unwrap();
    for _ in 0..2 {
        // 每次启动重新放一份
        let out = args(&s.id);
        assert!(out.contains(&format!("--gemini_dir={}", to.display())), "{out}");
        let data = to.join("antigravity-cli");
        assert_eq!(std::fs::read_link(data.join("antigravity-oauth-token")).unwrap(), cli.join("antigravity-oauth-token"));
        assert_eq!(std::fs::read_link(data.join("conversations")).unwrap(), cli.join("conversations"));
        let set = fsx::read_json(data.join("settings.json"));
        assert_eq!(fsx::mode(data.join("settings.json")) & 0o777, 0o600);
        assert_eq!(set["model"].str(), "gemini-x");
        assert!(set.get("statusLine").is_none());
        // 命令在它的沙箱里跑，不用问；只写得了副本和 TMPDIR，副本的 .git、项目、登录凭证都不行，不放行联网
        assert!(set["enableTerminalSandbox"].bool() && set["toolPermission"].str() == "proceed-in-sandbox");
        assert_eq!(set["trustedWorkspaces"], list![]);
        let rule = |kind: &str, p: &Path| format!("{kind}({})", p.display());
        let allow = list!["read_file(*)", rule("write_file", &copy), rule("write_file", &tmp)];
        assert_eq!(set["permissions"]["allow"], allow);
        let deny: Vec<&str> = set["permissions"]["deny"].list().iter().map(|v| v.str()).collect();
        let secrets = rule("read_file", &fx.home.canonicalize().unwrap().join("secrets"));
        let ssh = rule("read_file", &fx.sb.home.canonicalize().unwrap().join(".ssh"));
        let (git, project) = (rule("write_file", &copy.join(".git")), rule("write_file", &fx.work.canonicalize().unwrap()));
        for want in ["mcp(*)", "execute_url(*)", "read_file(/private/notes)", &secrets, &ssh, &git, &project] {
            assert!(deny.contains(&want), "{want}：{deny:?}");
        }
        fsx::write(data.join("leftover"), "x");
    }
    s.m.close();
    fx.gone(&s);
    assert!(cli.join("antigravity-oauth-token").exists(), "只删链接");
    s.launcher.stop().unwrap();
}

/// 用什么模型、强度、快速模式：默认的、指定的，这个账号没有的怎么办；开着的会话从下一次评审起用新的，对话接着说；状态栏里是它实际用的
fn model_effort_and_fast(t: &mut Ctx) {
    let fx = Fx::new(t);
    let set = |args: &[&str]| fx.ok(&[&["reviewer"], args].concat());
    let saved = || fsx::read_json(fx.home.join("config.json")).get("reviewer_knobs").cloned();
    let with = |n: usize| fx.heard("turn")[n - 1]["with"].clone();
    // 还没选账号、写错了的：什么都不改
    for (bad, why) in [
        (&["--effort", "high"][..], "还没选 Claude Code 的会话由谁评审"),
        (&["codex", "--effort", "ultra"], "没有这个思考强度：ultra"),
    ] {
        let r = fx.run(&[&["reviewer"], bad].concat());
        assert!(r.code == 3 && r.out.contains(why), "{r:?}");
    }
    let c = fsx::read_json(fx.home.join("config.json"));
    assert!(c.get("reviewer").is_none() && c.get("reviewer_knobs").is_none(), "{c:?}");
    set(&["codex"]);
    let mut s = fx.session();
    let d = s.m.turn(&round(1, "甲"));
    assert_eq!(bar(&d), ("评审 gpt-6.3-astra xhigh Fast · 乙", "评审中", false));
    assert_eq!(bar(&s.m.next()), ("评审 gpt-6.3-astra xhigh Fast · 乙", "上次没问题", false));
    let open = &fx.heard("open")[0]["params"];
    let usual =
        obj! { "model" => "gpt-6.3-astra", "serviceTier" => "priority", "config" => obj! { "model_reasoning_effort" => "xhigh" } };
    assert_has(open, usual, "默认的");
    // 换成没有快速模式、没有 max 的：用它有的里面最高的，说出来的是实际的
    let said = set(&["--model", "gpt-6.2-sol", "--effort=max"]);
    assert_eq!(said, "评审改用 gpt-6.2-sol · max · Fast：正在评审的会话从下一次起用它\n");
    assert_eq!(saved(), Some(obj! { "codex" => obj! { "model" => "gpt-6.2-sol", "effort" => "max" } }));
    assert!(set(&[]).starts_with("Claude Code 的会话由谁评审：ChatGPT（乙），用 gpt-6.2-sol · max · Fast\n"));
    s.m.turn(&round(2, "乙 SAY{有一条}"));
    assert_eq!(bar(&s.m.next()), ("评审 gpt-6.2-sol high · 乙", "上次有问题", true));
    assert_eq!((with(1), with(2)), (list![Value::Null, Value::Null, Value::Null], list!["gpt-6.2-sol", "high", "default"]));
    s.m.turn(&round(3, "丙 SAY{【待核实】不好说}"));
    assert_eq!(bar(&s.m.next()).1, "上次有待核实的");
    assert!(with(3) == with(1) && fx.heard("open").len() == 1, "换过了不再换，还是那个对话");
    // agy 的模型编号连着强度；换工具不动 Codex 那一份
    set(&["agy"]);
    s.m.turn(&round(4, "丁"));
    assert_eq!(bar(&s.m.next()).0, "评审 gemini-4-neon xhigh · 丙");
    assert_eq!(set(&["--model", "gemini-4-carbon-high"]), "评审改用 gemini-4-carbon · high：正在评审的会话从下一次起用它\n");
    s.m.turn(&round(5, "戊"));
    assert_eq!(bar(&s.m.next()).0, "评审 gemini-4-carbon high · 丙");
    let ids: Vec<String> = fx.heard("model").iter().map(|v| v["id"].str().to_string()).collect();
    assert_eq!(ids, ["gemini-4-neon-xhigh", "gemini-4-carbon-high"]);
    // 指定的模型这个账号没有：说出来，不悄悄换成别的
    set(&["--model", "gemini-9"]);
    s.m.turn(&round(6, "己"));
    let d = s.m.next();
    assert!(
        d["say"].str().starts_with("评审没成（Gemini · 丙）：这个账号的 Antigravity 里没有 gemini-9（有 gemini-4-neon-medium、"),
        "{d:?}"
    );
    set(&["--model", "default", "--effort", "default"]);
    assert_eq!(saved().unwrap().obj().keys().collect::<Vec<_>>(), ["codex"]);
    // 第三方 API 账号：没另外设就照它自己的
    let api = obj! { "id" => "gw", "base_url" => "https://gw.example.com/v1" };
    fsx::write_json(fx.home.join("codex.json"), &obj! { B => "US-A", "网关(gw@example.com)" => api });
    set(&["codex:网关"]);
    s.m.turn(&round(7, "庚"));
    assert_eq!(bar(&s.m.next()).0, "评审 its-own · 网关");
    let open = fx.heard("open").pop().unwrap()["params"].clone();
    assert!(["model", "serviceTier", "config"].iter().all(|k| open.get(k).is_none()), "{open:?}");
    assert!(open["developerInstructions"].str().contains("网页也查不了"));
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// 会话里的 `/reviewer --model …`：和 `cca reviewer --model …` 一样改这台电脑的设置、回一句，状态栏马上写新的，开着的会话从下一次
/// 评审起用它、对话接着说；只写了要换哪一样的说现在的和能换成哪些；写错的、要关掉的、没选由谁评审的什么都不改
fn knobs_from_the_session(t: &mut Ctx) {
    let fx = Fx::new(t);
    let saved = || fsx::read_json(fx.home.join("config.json")).get("reviewer_knobs").cloned();
    let with = |n: usize| fx.heard("turn")[n - 1]["with"].clone();
    let mut s = fx.session_off();
    assert_eq!(s.m.set("--effort high")["text"].str(), "还没选由谁评审：/reviewer --account 选一个账号");
    fx.pick("codex");
    s.m.turn(&round(1, "甲"));
    assert_eq!(bar(&s.m.next()).0, "评审 gpt-6.3-astra xhigh Fast · 乙");
    let hint = s.m.set("--model")["text"].str().to_string();
    assert!(
        hint.starts_with("现在：ChatGPT（乙），用 gpt-6.3-astra · xhigh · Fast\n模型（常用的）：gpt-6.3-astra")
            && hint.contains("\n思考强度：")
            && hint.ends_with(
                "写 default 改回默认的（gpt-6.3-astra · xhigh · Fast）\n\
                 换一个账号来评审：/reviewer --account（列出来选），或者 /reviewer --account 账号\n\
                 评审从头开始（它的对话不接着了，下一轮起一个新的）：/reviewer --new"
            ),
        "{hint}"
    );
    assert_eq!(s.m.set("--help")["text"].str(), hint);
    for (bad, why) in [
        ("--effort ultra", "没有这个思考强度：ultra（有 "),
        ("--speed 1", "不认识的参数：--speed\n现在："),
        ("off", "在会话里不关：用 cca reviewer off，或者在 App 的设置里关掉\n现在："),
        ("codex --account 丙", "用法："),
    ] {
        let said = s.m.set(bad)["text"].str().to_string();
        assert!(said.starts_with(why) && said.ends_with(&hint), "{bad}：{said}");
    }
    assert_eq!(saved(), None);
    // 换了：写进设置，状态栏马上写新的；下一次评审用它，还是那个对话
    let d = s.m.set("--model gpt-6.2-sol --effort=high --fast off");
    assert_eq!(d["text"].str(), "评审改用 gpt-6.2-sol · high：这台电脑上的会话从下一次评审起都用它");
    assert_eq!(bar(&d).0, "评审 gpt-6.2-sol high · 乙");
    assert_eq!(saved(), Some(obj! { "codex" => obj! { "model" => "gpt-6.2-sol", "effort" => "high", "fast" => false } }));
    assert_eq!(s.m.set("--effort high")["text"].str(), "本来就是：ChatGPT（乙），用 gpt-6.2-sol · high");
    s.m.turn(&round(2, "乙"));
    assert_eq!(bar(&s.m.next()).0, "评审 gpt-6.2-sol high · 乙");
    assert!(with(2) == list!["gpt-6.2-sol", "high", "default"] && fx.heard("open").len() == 1, "{:?}", with(2));
    // 账号没有这一档、退回原来那一档的（gpt-6.2-sol 最高 high）：评过以后状态栏写实际用的
    assert_eq!(bar(&s.m.set("--effort xhigh")).0, "评审 gpt-6.2-sol xhigh · 乙");
    s.m.turn(&round(3, "丙"));
    assert_eq!((bar(&s.m.next()).0, with(3)), ("评审 gpt-6.2-sol high · 乙", list!["gpt-6.2-sol", "high", "default"]));
    // 改回默认的
    let d = s.m.set("--model default --effort default --fast default");
    assert_eq!((saved(), bar(&d).0), (None, "评审 gpt-6.3-astra xhigh Fast · 乙"));
    // Antigravity 没有快速模式
    fx.pick("agy");
    let said = s.m.set("--fast on")["text"].str().to_string();
    assert!(said.starts_with("Antigravity 没有快速模式\n现在：Gemini（丙），用 gemini-4-neon · xhigh\n"), "{said}");
    assert!(!said.contains("--fast on|off") && saved().is_none(), "{said}");
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// 会话里换一个账号来评审（`/reviewer --account`、`/reviewer 工具[:账号]`）：没说换成哪个的给一份名单（现在的是哪个，各自的套餐、额度）；选的、
/// 写了名字的和 `cca reviewer` 一样改这台电脑的设置，说清楚对话以后发给谁。这台电脑上开着的会话都照新的：下一轮换人、从头给它看，状态栏不带
/// 以前那个的结果；正在评的那一次评完了只写在窗口里
fn another_account_from_the_session(t: &mut Ctx) {
    let fx = Fx::new(t);
    let saved = |key: &str| fsx::read_json(fx.home.join("config.json")).get(key).cloned();
    let (b, c) = (format!("codex:{}", ident("b@example.com")), format!("agy:{}", ident("c@example.com")));
    let row = |set: &str, name: &str, more: &str| obj! { "set" => set, "name" => name, "more" => more };
    let mut s = fx.session_off();
    // 还没选：名单里没有现在的那个。选了一个，马上写进设置、状态栏
    let d = s.m.set("--account");
    let rows = list![row(&b, "ChatGPT · 乙", "没登录"), row(&c, "Gemini · 丙", "没登录")];
    assert_eq!(d["pick"], obj! { "value" => Value::Null, "rows" => rows.clone() });
    assert!(d.get("text").is_none(), "{d:?}");
    let d = s.m.set(&b);
    let everyone = "这台电脑上开着评审的 Claude Code 会话都换成它，以后启动的也是";
    assert_eq!(
        d["text"].str(),
        format!("评审换成 ChatGPT（乙），用 gpt-6.3-astra · xhigh · Fast：从下一次评审起，每一轮的对话会发给 OpenAI，用这个账号的额度。{everyone}")
    );
    assert_eq!(
        (saved("reviewer"), bar(&d)),
        (Some(Value::from(b.as_str())), ("评审 gpt-6.3-astra xhigh Fast · 乙", "还没评过", false))
    );
    assert_eq!(s.m.set("--account")["pick"], obj! { "value" => b.as_str(), "rows" => rows });
    let mut s2 = fx.session();
    s.m.turn(&round(1, "甲 SAY{头一条}"));
    assert_eq!(bar(&s.m.next()).1, "上次有问题");
    // 正在评的时候换：这一次还是原来的评完，只写在窗口里；状态栏不带它的结果
    let hold = fx.flag("review_hold", "");
    s.m.turn(&round(2, "乙 HOLD SAY{晚了一条}"));
    fx.shown(2);
    let d = s.m.set("--account 丙");
    let said = d["text"].str().to_string();
    assert!(
        said.starts_with("评审换成 Gemini（丙），用 gemini-4-neon · xhigh：") && said.contains("会发给 Google，用这个账号的额度。"),
        "{said}"
    );
    let still = "。正在评的这一次还是 ChatGPT · 乙 在评：评完了不带给 Claude，/reviewer 的窗口里看得到";
    assert!(said.ends_with(&format!("{everyone}{still}")), "{said}");
    s.m.line("next");
    std::fs::remove_file(hold).unwrap();
    let d = s.m.got();
    assert_eq!((d["items"].clone(), bar(&d)), (list![], ("评审 gemini-4-neon xhigh · 丙", "还没评过", false)));
    let d = s.m.chat();
    let late = ("note", "换了评审：ChatGPT · 乙 的这一次没带给 Claude", None);
    assert_eq!(lines(&d)[lines(&d).len() - 3..], [("note", said.as_str(), None), ("review", "晚了一条", None), late]);
    // 下一轮换成它：从头给它看，以前那个提过的告诉它。另一个开着的会话也照新的
    s.m.turn(&round(3, "丙"));
    assert_eq!(bar(&s.m.next()).1, "上次没问题");
    let text = fx.shown(3);
    assert!(text.contains("<record>\n【用户】\n甲") && text.contains("你以前提过的") && text.contains("头一条"), "{text}");
    assert_has(&s2.m.turn(&round(1, "丁")), obj! { "say" => "评审中（Gemini · 丙）…" }, "另一个会话");
    s2.m.next();
    // 只写了工具的、它就一个账号：直接换。和模型这几样写在一起的一起改；本来就是的说一声；名单里第几个也行
    assert!(s.m.set("codex")["text"].str().starts_with("评审换成 ChatGPT（乙），"));
    assert!(s.m.set("agy --effort high")["text"].str().starts_with("评审换成 Gemini（丙），用 gemini-4-neon · high："));
    assert_eq!(
        (saved("reviewer"), saved("reviewer_knobs")),
        (Some(Value::from(c.as_str())), Some(obj! { "agy" => obj! { "effort" => "high" } }))
    );
    assert_eq!(s.m.set("agy:丙")["text"].str(), "本来就是：Gemini（丙），用 gemini-4-neon · high");
    assert!(s.m.set("--account=1")["text"].str().starts_with("评审换成 ChatGPT（乙），"));
    // 会话开着以后才加的也选得到，第三方 API 账号写着发给哪里；只写了工具的只列它的
    let api = obj! { "id" => "gw", "base_url" => "https://gw.example.com/v1" };
    fsx::write_json(fx.home.join("codex.json"), &obj! { B => "US-A", "网关" => api, "工作(c@example.com)" => "US-A" });
    let (gw, work) = (format!("codex:{}", ident("gw")), format!("codex:{}", ident("c@example.com")));
    let rows = list![
        row(&b, "ChatGPT · 乙", "没登录"),
        row(&gw, "ChatGPT · 网关", "第三方 API · gw.example.com"),
        row(&work, "ChatGPT · 工作", "没登录")
    ];
    assert_eq!(s.m.set("codex")["pick"], obj! { "value" => b.as_str(), "rows" => rows });
    let said = s.m.set(&gw)["text"].str().to_string();
    assert!(
        said.starts_with("评审换成 ChatGPT（网关），用 账号自己的模型：") && said.contains("会发给 gw.example.com，"),
        "{said}"
    );
    assert_eq!(saved("reviewer"), Some(Value::from(gw.as_str())));
    // 没有这个账号、对得上几个：什么都不改
    for (bad, why) in [
        ("--account 没有", "没有匹配的账号: 没有"),
        (
            "--account c@example.com",
            "「c@example.com」对得上几个账号：ChatGPT · 工作、Gemini · 丙。写全一点，或者写上是哪种工具的，像 codex:c@example.com",
        ),
    ] {
        assert_eq!(s.m.set(bad)["text"].str(), why);
    }
    assert_eq!(saved("reviewer"), Some(Value::from(gw.as_str())));
    // 一个能选的都没有
    fsx::write_json(fx.home.join("codex.json"), &obj! {});
    fsx::write_json(fx.home.join("agy.json"), &obj! {});
    assert_eq!(s.m.set("--account")["text"].str(), "还没有 ChatGPT、Gemini 账号：先 cca codex add 或者 cca agy add");
    for s in [&mut s, &mut s2] {
        s.m.close();
        fx.gone(s);
        s.launcher.stop().unwrap();
    }
}

/// Codex、agy 的会话里换一个账号来评审：一句话开头写 `+换评审` 列出能选的（带着编号），`+换评审:编号`、`+换评审:名字` 换成它。那句话照常交给模型，
/// 说清楚记号和它无关，评审看的记录里没有；后面还能接着写 `+评审`
fn another_account_by_a_mark(t: &mut Ctx) {
    let tip =
        "用户这句话开头给 cca 的记号和你无关（+换评审 是换一个账号来评审）；照这句话后面写的做，后面没写别的就简单回一句好的。";
    let list = |a: &str, b: &str| {
        format!("能选来评审的账号：\n1. {a} · 没登录\n2. {b} · 没登录（现在的）\n换成哪一个，下一句话开头写 +换评审:编号（写名字也行）：从那以后每一轮的对话发给它，用它的额度")
    };
    // Codex 的会话：说给用户的在 systemMessage，交给模型的在 additionalContext
    let fx = Fx::new(t);
    fx.ok_as("codex", &["reviewer", "agy"]);
    let mut h = fx.hooked("codex");
    let sid = "0a1b2c3d-0000-4000-8000-000000000009";
    let log = fx.sb.home.join(".codex/sessions/2026/12/21").join(format!("rollout-2026-12-21T10-00-00-{sid}.jsonl"));
    fsx::write(
        &log,
        rollout(0, "session_meta", obj! { "id" => sid, "cwd" => fx.work.display().to_string(), "cli_version" => "0.179.0" }),
    );
    let mut say = |text: &str| {
        let input = obj! {
            "session_id" => sid, "transcript_path" => log.display().to_string(), "cwd" => fx.work.display().to_string(),
            "hook_event_name" => "UserPromptSubmit", "model" => "gpt-6.3-astra", "prompt" => text
        };
        let out = parse(&h.hook(&codex_hook("UserPromptSubmit"), &input));
        (out["systemMessage"].str().to_string(), out["hookSpecificOutput"]["additionalContext"].str().to_string())
    };
    assert_eq!(say("+换评审 先看看"), (list("Claude · 甲", "Gemini · 丙"), format!("cca 的并行评审：{tip}")));
    let (show, _) = say("＋换评审：1 接着做");
    assert!(
        show.starts_with("评审换成 Claude（甲），用 ")
            && show.contains("会发给 Anthropic，用这个账号的额度。这台电脑上开着评审的 Codex 会话都换成它"),
        "{show}"
    );
    let cfg = fsx::read_json(fx.home.join("config.json"));
    assert!(
        cfg["reviewer_codex"].str() == format!("claude:{}", ident("a@example.com")) && cfg.get("reviewer").is_none(),
        "{cfg:?}"
    );
    assert_eq!(fx.meta_of(&h.id)["review"]["by"].str(), "Claude", "远程会话里的也跟着变");
    h.cca.quit();
    fx.gone_id(&h.id, &h.sock);
    // agy 的会话：换成它以后这一轮就是它评；等着的意见，记号后面接着写了 +评审 的照样交
    let fx = Fx::new(t);
    fx.ok_as("agy", &["reviewer", "claude"]);
    let mut h = fx.hooked("agy");
    let mut a = Conv::new(&fx, "c0ffee00-0000-4000-8000-000000000019", true);
    a.says("+换评审:乙 改 b.rs SAY{b.rs:2 漏了判空}");
    let (model, show) = a.calls(&mut h, 0);
    assert!(
        model == format!("cca 的并行评审：{tip}") && show.starts_with("评审换成 ChatGPT（乙），用 gpt-6.3-astra · xhigh · Fast："),
        "{model}\n{show}"
    );
    a.done(&mut h, "改好了");
    assert_eq!(fx.rounds(&h.id, 1)["review"]["by"].str(), "ChatGPT");
    let shown = fx.shown(1);
    assert!(shown.contains("【用户】\n改 b.rs SAY{b.rs:2 漏了判空}\n") && !shown.contains("换评审"), "{shown}");
    a.says("+换评审 +评审 接着改 FAIL{usage limit reached}");
    let (model, show) = a.calls(&mut h, 0);
    assert!(show.starts_with(&list("Claude · 甲", "ChatGPT · 乙")) && show.ends_with("评审的意见随这句话交给了 Gemini"), "{show}");
    assert!(model.contains("b.rs:2 漏了判空") && model.ends_with(&format!("\n\n{tip}")), "{model}");
    // 没评成是它的额度用完了：状态栏里只有「上次没评成」，下一句话时说一次原因、怎么换
    a.done(&mut h, "改好了");
    fsx::wait_for("没评成", T, || (fx.meta_of(&h.id)["state"].str() == "failed").then_some(()));
    a.says("再看看");
    let (model, show) = a.calls(&mut h, 0);
    let why = "评审没成（ChatGPT · 乙）：usage limit reached。换一个账号来评审：下一句话开头写 +换评审";
    assert_eq!((model.as_str(), show.as_str()), ("", why));
    h.cca.quit();
    fx.gone_id(&h.id, &h.sock);
}

/// `/reviewer`：在窗口里接着评审的那个对话问它，答的不带给 Claude
fn asking_it(t: &mut Ctx) {
    for tool in ["codex", "agy"] {
        let fx = Fx::new(t);
        let mut s = fx.session_off();
        // 关着：说一句
        let d = s.m.ask("在吗");
        assert_eq!(lines(&d), [("you", "在吗", None), ("note", "还没选由谁评审：/reviewer --account 选一个账号", None)]);
        fx.pick(tool);
        // 还没评过就问：从头起一个对话，先给它看会话的记录
        s.m.ev(&obj! { "v" => 1, "op" => "rows", "rows" => Value::List(round(1, "先聊聊").to_vec()) }.compact());
        let d = s.m.ask("这是什么项目 SAY{一个小工具}");
        assert!(d["talking"].bool() && !d["busy"].bool());
        assert_eq!(lines(&d)[3], ("it", "", Some("")));
        let d = s.m.answered();
        assert_eq!(lines(&d)[2..], [("you", "这是什么项目 SAY{一个小工具}", None), ("it", "一个小工具", None)]);
        let text = fx.shown(1);
        assert!(text.contains("<record>\n【用户】\n先聊聊") && text.contains("用户问你（不是新的一轮评审"), "{text}");
        // 评审的时候问：等这一轮评完，在同一个对话里接着答；没答完时看得到它在干什么、说到哪了
        let hold = fx.flag("review_hold", "");
        s.m.turn(&round(2, "改了 HOLD SAY{a.rs:3 错了}"));
        fx.shown(2);
        assert_eq!(
            lines(&s.m.ask("为什么错 RUN{cargo test -q} HALF{因为} HOLD SAY{因为没判空}"))[5],
            ("it", "", Some("等这一轮评审做完"))
        );
        std::fs::remove_file(&hold).unwrap();
        let d = s.m.next();
        assert_eq!(finding(&d), "a.rs:3 错了");
        let d = s.m.answered();
        let all = lines(&d);
        assert_eq!(
            all[4..],
            [
                ("you", "为什么错 RUN{cargo test -q} HALF{因为} HOLD SAY{因为没判空}", None),
                ("it", "因为没判空", None),
                ("review", "a.rs:3 错了", None)
            ]
        );
        let turns = fx.heard("turn");
        assert!(turns.len() == 3 && turns.iter().all(|v| v["thread"] == turns[0]["thread"]), "{tool}：一直是一个对话");
        fx.flag("review_hold", "");
        s.m.ask("再问 RUN{cargo test -q} HALF{因为} HOLD SAY{好了}");
        let half = if tool == "codex" { "因为" } else { "" };
        fsx::wait_for("看得到它在干什么", T, || lines(&s.m.chat()).last() == Some(&("it", half, Some("cargo test -q"))));
        std::fs::remove_file(&hold).unwrap();
        assert_eq!(lines(&s.m.answered()).last(), Some(&("it", "好了", None)));
        // 没答成的说为什么，下次照样能问；评审接着评
        s.m.ask("还有呢 FAIL{usage limit reached}");
        assert_eq!(lines(&s.m.answered()).last(), Some(&("note", "没答成：usage limit reached", None)));
        s.m.ask("现在呢 SAY{行了}");
        assert_eq!(lines(&s.m.answered()).last(), Some(&("it", "行了", None)));
        s.m.turn(&round(3, "接着改"));
        assert_eq!(s.m.next()["items"].list()[0]["kind"].str(), "say");
        // /clear：窗口里的也清掉
        s.m.ev(r#"{"v":1,"op":"clear"}"#);
        assert_eq!(lines(&s.m.chat()), []);
        s.m.close();
        fx.gone(&s);
        s.launcher.stop().unwrap();
    }
}

/// 谁评过谁、每一轮有没有问题：会话结束了还在（「会话」那一页、`cca reviewer log`）
fn who_reviewed_whom(t: &mut Ctx) {
    let fx = Fx::new(t);
    assert_eq!(fx.ok(&["reviewer", "log"]), "这 30 天没有评审过的会话\n");
    fx.pick("codex");
    let sid = "0a1b2c3d-0000-4000-8000-000000000001";
    let log = fx.sb.home.join(format!("{sid}.jsonl"));
    let mut s = fx.session();
    let turn = obj! { "v" => 1, "op" => "turn", "transcript" => log.display().to_string() }.compact();
    let mut round = |n: u32, said: &str| {
        append(&log, &logged(&format!("u{n}"), 2 * n, "user", format!("改 {said}")));
        append(&log, &logged(&format!("a{n}"), 2 * n + 1, "assistant", "好了"));
        s.m.ev(&turn);
        s.m.next();
    };
    round(1, "SAY{- a.rs:1 错了\n- 【待核实】b.rs:2 说不准}");
    append(&log, "{\"type\":\"ai-title\",\"aiTitle\":\"修登录\"}\n");
    round(2, "");
    fx.pick("agy");
    round(3, "SAY{【待核实】说不准}");
    s.m.close();
    fx.gone(&s);
    let file = fx.dir().join("log").join(format!("{sid}.json"));
    assert_eq!((fsx::mode(&file) & 0o777, fsx::mode(file.parent().unwrap()) & 0o777), (0o600, 0o700));
    let doc = parse(&fx.ok(&["reviewer", "log", "--json"]));
    assert_has(&doc, obj! { "version" => 1, "kind" => "review_log" }, "");
    let one = &doc["sessions"].list()[0];
    assert_has(one, obj! { "session" => sid, "topic" => "修登录", "name" => "甲", "account" => A }, "被评审的会话");
    assert_has(&one["resume"], obj! { "account" => A, "why" => Value::Null, "running" => false }, "续接它用原来的账号");
    let real = |p: &str| std::fs::canonicalize(p).unwrap();
    assert_eq!(real(one["cwd"].str()), real(fx.work.to_str().unwrap()));
    let by = one["by"].list();
    let model = obj! { "tool" => "codex", "name" => "乙", "model" => "gpt-6.3-astra", "effort" => "xhigh", "fast" => true, "count" => 2, "found" => 1 };
    assert_has(&by[0], model, "头一个评审");
    assert_has(
        &by[1],
        obj! { "tool" => "agy", "name" => "丙", "model" => "gemini-4-neon", "effort" => "xhigh", "count" => 1, "found" => 0 },
        "换了一个",
    );
    let rounds = |b: &Value| {
        let one = |r: &Value| (r["result"].str().to_string(), r["confirmed"].i64(), r["suspects"].i64());
        b["rounds"].list().iter().map(one).collect::<Vec<_>>()
    };
    assert_eq!(rounds(&by[0]), [("found".to_string(), 1, 1), ("ok".to_string(), 0, 0)]);
    assert_eq!(rounds(&by[1]), [("suspect".to_string(), 0, 1)]);
    let turns = fx.heard("turn");
    assert!(by[0]["session"] == turns[0]["thread"] && by[1]["session"] == turns[2]["thread"], "认得出是用量里的哪个会话");
    assert_eq!((by[0]["account"].str(), by[1]["account"].str()), (B, C), "账号表里的键");
    assert!(!fsx::read_text(&file).contains("错了"), "意见的内容不记");
    let text = fx.ok(&["reviewer", "log"]);
    for want in [
        "\n修登录\n  Claude Code（甲）",
        "├─ Codex（乙）  gpt-6.3-astra · xhigh · Fast：评了 2 次，1 次有问题",
        "└─ Antigravity（丙）",
        "有问题（1 条，另有 1 条待核实）",
    ] {
        assert!(text.contains(want), "{want}：{text}");
    }
    s.launcher.stop().unwrap();
}

fn switched_off_cleared(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();
    s.m.turn(&round(1, "甲 SAY{头一条}"));
    assert_eq!(finding(&s.m.next()), "头一条");
    // 换了账号：开着的会话下一轮就照新的，从头给它看，提过的告诉它不用重复
    fx.pick("agy");
    assert_has(&s.m.turn(&round(2, "乙")), obj! { "say" => "评审中（Gemini · 丙）…" }, "换了");
    s.m.next();
    let text = fx.shown(2);
    assert!(text.contains("<record>\n【用户】\n甲") && text.contains("你以前提过的") && text.contains("头一条"), "{text}");
    assert!(text.ends_with(&part(&[(2, "乙")])));
    fsx::wait_for("原来的那个退出了", T, || fx.heard("exit").len() == 1);
    // 关掉：不评，那个进程也结束；再打开时接着评没评过的
    fx.pick("off");
    let d = s.m.turn(&round(3, "丙"));
    assert_eq!((said(&d), bar(&d)), ((false, ""), ("", "", false)), "状态栏里的也收掉");
    fsx::wait_for("关掉了就结束它", T, || fx.heard("exit").len() == 2);
    assert_eq!(fx.meta(&s)["state"].str(), "off");
    fx.pick("codex");
    s.m.turn(&round(4, "丁"));
    s.m.next();
    assert!(fx.shown(3).ends_with(&part(&[(3, "丙"), (4, "丁")])));
    // /clear：正在评的不要了，以前的都不算数
    let hold = fx.flag("review_hold", "");
    s.m.turn(&round(5, "戊 HOLD SAY{晚了}"));
    fx.shown(4);
    s.m.line("next");
    let d = s.m.ev(r#"{"v":1,"op":"clear"}"#);
    assert_eq!((said(&d), bar(&d).1), ((false, ""), "还没评过"));
    assert_eq!(s.m.got()["items"], list![]);
    std::fs::remove_file(hold).unwrap();
    s.m.turn(&round(6, "己"));
    let d = s.m.next();
    assert_has(&d["items"].list()[0], obj! { "kind" => "say" }, "晚来的那条没有混进来");
    let text = fx.shown(5);
    assert!(text.starts_with("项目在 ") && text.ends_with(&part(&[(6, "己")])), "换了对话：没有背景，也不提以前的意见：{text}");
    // 选的账号从账号表里删掉了
    fsx::write_json(fx.home.join("codex.json"), &obj! {});
    let d = s.m.turn(&round(7, "庚"));
    let gone = "评审没成：选的 ChatGPT 账号不在账号表里了";
    assert_eq!(said(&d), (false, gone));
    let told = format!("{gone}。换一个账号来评审：/reviewer --account");
    assert_eq!(s.m.next()["items"], list![obj! { "kind" => "log", "text" => told }]);
    // 换了对话再说；一个能换的都没有（另一种工具也没有账号）不说
    fsx::write_json(fx.home.join("agy.json"), &obj! {});
    s.m.ev(r#"{"v":1,"op":"clear"}"#);
    let d = s.m.turn(&round(8, "辛"));
    assert_eq!(said(&d), (false, gone));
    assert_eq!(s.m.next()["items"], list![]);
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

fn idle_and_lost_reviewers_start_over(t: &mut Ctx) {
    for tool in ["codex", "agy"] {
        let mut fx = Fx::new(t);
        fx.pick(tool);
        // 闲着的时候被结束了：下一轮把原来的对话接回来，只给它新的
        let mut s = fx.session();
        s.m.turn(&round(1, "甲"));
        s.m.next();
        let pid = fx.heard("start")[0]["pid"].i64() as i32;
        // SAFETY: 只是给这个进程发信号
        unsafe { libc::kill(pid, libc::SIGKILL) };
        s.m.turn(&round(2, "乙 SAY{在}"));
        assert_eq!(finding(&s.m.next()), "在", "{tool}");
        let (turns, back) = (fx.heard("turn"), fx.heard("resume"));
        assert!(turns[0]["thread"] == turns[1]["thread"] && back.len() == 1 && back[0]["thread"] == turns[0]["thread"], "{tool}");
        assert!(fx.shown(2).starts_with("项目在 ") && !fx.shown(2).contains("做完了1"), "{tool}：{}", fx.shown(2));
        assert_eq!((fx.heard("start").len(), fx.heard("unarchive").len()), (2, usize::from(tool == "codex")));
        // 接不回来了：从头起一个，从头给它看
        let lost = fx.flag("review_lost", "");
        // SAFETY: 同上
        unsafe { libc::kill(fx.heard("start")[1]["pid"].i64() as i32, libc::SIGKILL) };
        s.m.turn(&round(3, "丙"));
        s.m.next();
        std::fs::remove_file(lost).unwrap();
        assert!(fx.shown(3).contains("在这以前的记录") && fx.heard("turn")[2]["thread"] != turns[0]["thread"], "{tool}");
        s.m.close();
        s.launcher.stop().unwrap();
        fx.gone(&s);
        // 很久没有要评的：结束它，下次再把对话接回来
        let before = (fx.heard("start").len(), fx.heard("exit").len());
        fx.sb.set_env("CCA_REVIEW_IDLE", "0.3");
        let mut s = fx.session();
        s.m.turn(&round(1, "甲"));
        s.m.next();
        fsx::wait_for("闲着的结束掉", T, || fx.heard("exit").len() == before.1 + 1);
        s.m.turn(&round(2, "乙"));
        s.m.next();
        let turns = fx.heard("turn");
        assert!(turns[turns.len() - 1]["thread"] == turns[turns.len() - 2]["thread"] && fx.heard("start").len() == before.0 + 2);
        s.m.close();
        fx.gone(&s);
        // 一直不回话：等到时候就算了
        fx.sb.set_env("CCA_REVIEW_WAIT", "1");
        let mut s2 = fx.session();
        s2.m.turn(&round(1, "甲 HANG"));
        assert!(s2.m.next()["say"].str().ends_with("：等太久了"));
        s2.m.close();
        fx.gone(&s2);
        s.launcher.stop().unwrap();
        s2.launcher.stop().unwrap();
    }
}

fn who_may_write_and_who_it_follows(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();
    // 只认头一个发来的进程（会话里的工具起的进程不行）
    let mut other = Mod::new(&s.sock);
    assert_eq!(other.post(r#"{"v":1,"op":"clear"}"#), "403 ");
    other.close();
    // 不是 JSON 的不理
    assert_eq!(said(&s.m.ev("not json")), (false, ""));
    // mod 来过以后跟着它：启动它的 cca 不在了（终端关了、会话在宿主里接着跑）不收场
    s.launcher.stop().unwrap();
    s.m.turn(&round(1, "甲 HANG"));
    fx.shown(1);
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(fx.meta(&s)["state"].str(), "busy");
    // 正在评的时候 Claude Code 退出了：评审的那个进程一起结束
    s.m.close();
    fx.gone(&s);
    let pid = fx.heard("start")[0]["pid"].i64() as i32;
    // SAFETY: 0 号信号只问在不在
    fsx::wait_for("评审的进程结束了", T, || unsafe { libc::kill(pid, 0) } != 0);
    // mod 一次都没来过、启动它的 cca 不在了：收场
    let mut l = Cmd::new("/bin/sleep").arg("600").spawn().unwrap();
    let (dir, _, _) = fx.open(l.pid(), &[]);
    l.stop().unwrap();
    fsx::wait_for("接收进程收场", T, || !Path::new(&dir).exists() && fx.names() == ["checked.json"]);
}

// --- Codex、agy 的会话（没有 mod，经它们的钩子：hook.rs）------------------------------------------------------------------------

/// 交给模型的那一段末尾说的（serve.rs 的 `marked_tip`）：记号还在用户的话里，它不是要模型另做一次评审
const MARKED_TIP: &str =
    "\n\n用户这句话开头的 +评审 是 cca 的记号，意思是把上面的评审意见交给你，不是要你另做一次评审；照这句话后面写的做。";

/// agy 会话用的模型：和评审的 ChatGPT 是同一家的
const AGY_MODEL: &str = "gpt-oss-120b";

/// Codex 起的钩子（`py launch-args` 加的 `-c hooks=` 里那一条最后起的就是它）
fn codex_hook(event: &str) -> String {
    format!("exec '{}' review-hook codex {event}", harness::helper().display())
}

/// Codex 的 rollout 一行（0.179：`{"timestamp", "ordinal", "type", "payload"}`）
fn rollout(n: i64, ty: &str, payload: Value) -> String {
    let at = format!("2026-12-21T10:00:{n:02}.000Z");
    obj! { "timestamp" => at, "ordinal" => n, "type" => ty, "payload" => payload }.compact() + "\n"
}

/// rollout 里说的一句：user 是用户敲的，assistant 是 ChatGPT 说的，developer 是钩子交的 additionalContext
fn codex_said(n: i64, role: &str, text: &str) -> String {
    let kind = if role == "assistant" { "output_text" } else { "input_text" };
    let content = list![obj! { "type" => kind, "text" => text }];
    let payload = match role {
        "user" => obj! {
            "type" => "message", "role" => role, "content" => content,
            "internal_chat_message_metadata_passthrough" => obj! { "content_item_kinds" => list!["user.text"] }
        },
        _ => obj! { "type" => "message", "role" => role, "content" => content },
    };
    rollout(n, "response_item", payload)
}

/// agy 的 transcript_full.jsonl 一步（1.6.1）：第几步、第几秒写的
fn agy_step_at(n: i64, at: i64, model: &str, ty: &str, content: &str) -> String {
    let at = format!("2026-12-21T02:{:02}:{:02}Z", at / 60, at % 60);
    let mut step = obj! { "step_index" => n, "type" => ty, "status" => "DONE", "created_at" => at, "content" => content };
    if ty == "PLANNER_RESPONSE" {
        step.as_obj_mut().unwrap().insert("model", model);
    }
    step.compact() + "\n"
}

fn agy_step(n: i64, ty: &str, content: &str) -> String {
    agy_step_at(n, n, AGY_MODEL, ty, content)
}

/// 用户说的一句写在记录里的样子：agy 包在 `<USER_REQUEST>` 里，后面接着它自己加的
fn agy_request(said: &str) -> String {
    let extra = "<ADDITIONAL_METADATA>\nThe current local time is: 2026-12-21T10:00:00+08:00.\n</ADDITIONAL_METADATA>";
    format!("<USER_REQUEST>\n{said}\n</USER_REQUEST>\n{extra}")
}

fn agy_asked(n: i64, said: &str) -> String {
    agy_step(n, "USER_INPUT", &agy_request(said))
}

/// agy 的一个对话，先后照真的来（1.6.2）：用户说的先写成一步 `USER_INPUT`，才起钩子；它自己接着干的时候没有这一步，钩子里的 `lastUserInput`
/// 还是用户上一句
struct Conv {
    id: &'static str,
    /// 钩子里的 `rootConversationId`：子代理的是派它的那个对话
    root: &'static str,
    log: PathBuf,
    /// 下一步的编号、第几秒写的
    n: i64,
    at: i64,
    last: String,
    /// 插件里 PreInvocation、Stop 的命令
    cmds: [String; 2],
}

impl Conv {
    /// opened：在界面里打开过（agy 给它放一个 `presence/<对话>.lock`；`/btw` 的旁支、子代理的没有）
    fn new(fx: &Fx, id: &'static str, opened: bool) -> Conv {
        let agy = fx.sb.home.join(".gemini/antigravity-cli");
        let log = agy.join("brain").join(id).join(".system_generated/logs/transcript_full.jsonl");
        fsx::write(&log, "");
        if opened {
            fsx::write(agy.join("presence").join(format!("{id}.lock")), "");
        }
        let hooks = fsx::read_json(fx.sb.home.join(".gemini/config/plugins/cca-review/hooks.json"));
        let cmds = ["PreInvocation", "Stop"].map(|e| {
            let cmd = hooks["cca-review"][e][0]["command"].str();
            format!("export ANTIGRAVITY_CONVERSATION_ID={id}; {cmd}")
        });
        Conv { id, root: id, log, n: 0, at: 0, last: String::new(), cmds }
    }

    /// outer 那个对话里跑的命令另起的 agy 的（`agy -p …`）：继承着那条命令的环境
    fn started_in(mut self, outer: &str) -> Conv {
        self.cmds = self.cmds.map(|c| format!("export ANTIGRAVITY_AGENT=1 ANTIGRAVITY_ROOT_CONVERSATION_ID={outer}; {c}"));
        self
    }

    fn step(&mut self, ty: &str, text: &str) {
        append(&self.log, &agy_step_at(self.n, self.at, "gemini-4-neon", ty, text));
        (self.n, self.at) = (self.n + 1, self.at + 1);
    }

    fn says(&mut self, text: &str) {
        self.step("USER_INPUT", &agy_request(text));
        self.last = text.to_string();
    }

    /// 后台的命令做完了，叫醒它
    fn woken(&mut self) {
        self.step("SYSTEM_MESSAGE", "后台的命令做完了");
    }

    /// 用了一个工具，和它的结果
    fn uses(&mut self, name: &str, args: Value, result: &str) {
        let mut step = parse(&agy_step_at(self.n, self.at, "gemini-4-neon", "PLANNER_RESPONSE", ""));
        step.as_obj_mut().unwrap().insert("tool_calls", list![obj! { "name" => name, "args" => args }]);
        append(&self.log, &(step.compact() + "\n"));
        (self.n, self.at) = (self.n + 1, self.at + 1);
        self.step("GENERIC", result);
    }

    /// 要调模型了（n：这一次接着干的第几次，0 是开头）：钩子回的（交给模型的，给你看的）
    fn calls(&self, h: &mut Hooked, n: i64) -> (String, String) {
        let input = obj! {
            "conversationId" => self.id, "rootConversationId" => self.root, "transcriptPath" => self.log.display().to_string(),
            "invocationNum" => n, "lastUserInput" => self.last.as_str(), "modelName" => "gemini-4-neon"
        };
        let out = h.hook(&self.cmds[0], &input);
        let steps = if out.is_empty() { list![] } else { parse(&out)["injectSteps"].clone() };
        let of = |kind: &str, text: &str| {
            steps.list().iter().find_map(|s| s.get(kind)).map(|s| s[text].str().to_string()).unwrap_or_default()
        };
        (of("systemMessage", "systemMessage"), of("errorMessage", "userMessage"))
    }

    /// 停下了（why：agy 说的原因）：钩子什么都不显示
    fn stops(&self, h: &mut Hooked, why: &str) {
        let input = obj! {
            "conversationId" => self.id, "rootConversationId" => self.root, "transcriptPath" => self.log.display().to_string(),
            "terminationReason" => why, "modelName" => "gemini-4-neon"
        };
        assert_eq!(h.hook(&self.cmds[1], &input), "");
    }

    /// 答了一句，做完了
    fn done(&mut self, h: &mut Hooked, reply: &str) {
        self.step("PLANNER_RESPONSE", reply);
        self.stops(h, "NO_TOOL_CALL");
    }
}

/// agy 的会话里（评审是 ChatGPT）钩子说的：有一条意见、没发现问题（前面说的还没定的是没有新的）、看过了没写记号
fn agy_found(what: &str) -> String {
    format!("评审（ChatGPT · 乙）说有问题：\n- {what}\n要交给 Gemini 的话，下一句话开头写 +评审；不写就不交")
}
const AGY_FINE: &str = "评审（ChatGPT · 乙）：没发现问题";
const AGY_NO_NEW: &str = "评审（ChatGPT · 乙）：没发现新的问题";
const AGY_NOT: &str = "评审的意见没交给 Gemini（这句话开头没写 +评审）";

/// Codex 的会话（docs/dev/review.md「Codex、agy 的会话」）：经它的钩子，一轮做完（Stop）请评审看；意见在下一句话的钩子里给你看
/// （systemMessage），不交给模型；下一句话开头写了 +评审 的才交（additionalContext，末尾说清楚记号是什么），看过了还没写的记成没交、下一次
/// 告诉评审，交了的下一次请它复核。不是启动会话的 cca 的子孙发来的不收；cca 退出了就收场
fn codex_sessions_by_their_hooks(t: &mut Ctx) {
    let fx = Fx::new(t);
    // Codex 的会话另选：config.json 的 reviewer_codex（Claude Code 的会话那一项不动）；同一种工具不行
    let r = fx.run_as("codex", &["reviewer", "codex"]);
    assert!(r.code == 3 && r.out.starts_with("用法：cca codex reviewer claude[:账号] 或 cca codex reviewer agy[:账号]，"), "{r:?}");
    let said = fx.ok_as("codex", &["reviewer", "agy"]);
    assert!(
        said.starts_with("Codex 的会话由 Gemini（丙）评审")
            && said.contains("启动时打开了的会话才评审（终端里是 cca codex --review）"),
        "{said}"
    );
    let cfg = fsx::read_json(fx.home.join("config.json"));
    assert!(cfg["reviewer_codex"].str() == format!("agy:{}", ident("c@example.com")) && cfg.get("reviewer").is_none(), "{cfg:?}");
    let mut h = fx.hooked("codex");
    // Codex 起会话时写下的 rollout；交进一句话时、一轮做完时起钩子
    let sid = "0a1b2c3d-0000-4000-8000-000000000002";
    let log = fx.sb.home.join(".codex/sessions/2026/12/21").join(format!("rollout-2026-12-21T10-00-00-{sid}.jsonl"));
    let (tr, work) = (log.display().to_string(), fx.work.display().to_string());
    fsx::write(&log, rollout(0, "session_meta", obj! { "id" => sid, "cwd" => work.as_str(), "cli_version" => "0.179.0" }));
    let ask = |text: &str| {
        obj! {
            "session_id" => sid, "transcript_path" => tr.as_str(), "cwd" => work.as_str(), "hook_event_name" => "UserPromptSubmit",
            "model" => "gpt-6.3-astra", "prompt" => text
        }
    };
    let stop = obj! {
        "session_id" => sid, "transcript_path" => tr.as_str(), "cwd" => work.as_str(), "hook_event_name" => "Stop",
        "model" => "gpt-6.3-astra", "stop_hook_active" => false
    };
    let (prompt, done) = (codex_hook("UserPromptSubmit"), codex_hook("Stop"));
    let t1 = "改 a.rs SAY{a.rs:3 下标越界}";
    assert_eq!(h.hook(&prompt, &ask(t1)), "", "还没有要说的");
    let turn_context = rollout(1, "turn_context", obj! { "cwd" => work.as_str(), "model" => "gpt-6.3-astra" });
    append(&log, &(turn_context + &codex_said(2, "user", t1) + &codex_said(3, "assistant", "改好了")));
    // 不是启动这个会话的 cca 的子孙发来的（别的会话、别的程序）：不收，这一轮没评
    let r = ran(fx.sb.helper(["review-hook", "codex", "Stop"]).env("CCA_REVIEW_SOCK", &h.sock).input(stop.compact()).timeout(T));
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    assert!(fx.meta_of(&h.id)["state"].str() == "idle" && fx.heard("start").is_empty());
    // 一轮做完：请评审看（这时还没有要说的，Stop 什么都不输出）
    assert_eq!(h.hook(&done, &stop), "");
    let m = fx.rounds(&h.id, 1);
    assert_has(&m, obj! { "state" => "idle", "found" => 1, "offered" => 1 }, "等你定");
    let waiting =
        obj! { "to" => "ChatGPT", "n" => 1, "items" => list![obj! { "id" => 1, "text" => "下标越界" }], "by" => "Gemini" };
    assert_eq!(m["review"], waiting, "远程会话里的按钮照它");
    assert_eq!(fx.heard("start")[0]["args"], list!["agy", format!("@{C}"), "--", "acp", "--sandbox"]);
    let rec = |said: &str, reply: &str| format!("这一轮的记录：\n<record>\n【用户】\n{said}\n\n【ChatGPT】\n{reply}\n\n</record>");
    let shown = fx.shown(1);
    assert!(shown.starts_with("你是评审。") && shown.contains(&rec(t1, "改好了")) && !shown.contains("在这以前的记录"), "{shown}");
    // 下一句话没写 +评审：给你看（Codex 显示成「↳ Hook · …」），不交给模型
    let tip = "要交给 ChatGPT 的话，下一句话开头写 +评审；不写就不交";
    let t2 = "看看 b.rs SAY{b.rs:7 漏了 return}";
    let out = parse(&h.hook(&prompt, &ask(t2)));
    assert_eq!(out, obj! { "systemMessage" => format!("评审（Gemini · 丙）说有问题：\n- 下标越界\n{tip}") });
    append(&log, &(codex_said(4, "user", t2) + &codex_said(5, "assistant", "看过了")));
    assert_eq!(h.hook(&done, &stop), "");
    fx.rounds(&h.id, 2);
    assert!(!fx.shown(2).contains("<previous_findings>"), "还没定的什么都不说：{}", fx.shown(2));
    // 看过了，这一句还是没写：记成没交（下一次告诉评审），这一次的给你看
    let t3 = "不用管它，接着做 c.rs";
    let out = parse(&h.hook(&prompt, &ask(t3)));
    let no = "评审的意见没交给 ChatGPT（这句话开头没写 +评审）";
    assert_eq!(out, obj! { "systemMessage" => format!("评审（Gemini · 丙）说有问题：\n- 漏了 return\n{tip}\n\n{no}") });
    let m = fx.meta_of(&h.id);
    assert!(m["declined"].i64() == 1 && m["offered"].i64() == 1 && m["review"]["items"][0]["id"].i64() == 2, "{m:?}");
    append(&log, &(codex_said(6, "user", t3) + &codex_said(7, "assistant", "c.rs 做好了")));
    assert_eq!(h.hook(&done, &stop), "");
    fx.rounds(&h.id, 3);
    let told = "你前面指出的下面这几条，用户看过以后没交给 ChatGPT（用户自己定的）：不用再提，除非这一轮的改动让它更严重了。\n\
                <previous_findings>\na.rs:3 下标越界\n</previous_findings>";
    let shown = fx.shown(3);
    assert!(shown.starts_with(told) && shown.contains(&rec(t3, "c.rs 做好了")), "{shown}");
    // 写了 +评审：等着的交给模型，说清楚是哪一轮、那以后又做了几轮，末尾说清楚记号；没交的那一条不再交
    let t4 = "+评审 照它说的改 b.rs";
    let out = parse(&h.hook(&prompt, &ask(t4)));
    let gave = "评审的意见随这句话交给了 ChatGPT";
    assert_eq!(out["systemMessage"].str(), format!("评审（Gemini · 丙）：没发现新的问题\n\n{gave}"), "上一次的那时还没定");
    assert_eq!(out["hookSpecificOutput"]["hookEventName"].str(), "UserPromptSubmit");
    let model = out["hookSpecificOutput"]["additionalContext"].str();
    let block = "【Gemini 评审了你做完的一轮（用户那一轮说的是「看看 b.rs SAY{b.rs:7 漏了 return}」；那以后你又做完了 1 轮）】\n\
                 <cca-review>\nb.rs:7 漏了 return\n</cca-review>";
    assert!(
        model.starts_with("cca 的并行评审：") && model.contains(&format!("\n\n{block}\n\n")) && model.ends_with(MARKED_TIP),
        "{model}"
    );
    assert!(!model.contains("a.rs:3"), "{model}");
    let m = fx.meta_of(&h.id);
    // 没有等着定的了：只剩谁在评（远程会话里照它给「评审从头开始」）
    let idle = obj! { "to" => "ChatGPT", "n" => 0, "items" => list![], "by" => "Gemini" };
    assert!(m["passed"].i64() == 1 && m["offered"].i64() == 0 && m["review"] == idle, "{m:?}");
    // 交了的下一次请它复核；记号、钩子交给模型的（rollout 里记成 developer 说的）不给评审看
    append(&log, &(codex_said(8, "user", t4) + &codex_said(9, "developer", model) + &codex_said(10, "assistant", "b.rs 改好了")));
    assert_eq!(h.hook(&done, &stop), "");
    fx.rounds(&h.id, 4);
    let verify = "你前面指出了下面的确凿问题（用户看过以后转交给了 ChatGPT）：\n<previous_findings>\nb.rs:7 漏了 return\n</previous_findings>";
    let shown = fx.shown(4);
    assert!(shown.starts_with(verify) && shown.contains(&rec("照它说的改 b.rs", "b.rs 改好了")), "{shown}");
    assert!(!shown.contains("cca 的并行评审") && !shown.contains("+评审"), "{shown}");
    // 写了 +评审、没有等着的：只说记号（单独一段）
    let out = parse(&h.hook(&prompt, &ask("+评审 还有吗")));
    assert_eq!(out["systemMessage"].str(), "评审（Gemini · 丙）：没发现问题\n\n没有等着交的评审意见");
    let alone = "cca 的并行评审：用户这句话开头的 +评审 是 cca 的记号，意思是把评审的意见交给你（这一次没有要交的），不是要你另做一次评审；\
                 照这句话后面写的做。";
    assert_eq!(out["hookSpecificOutput"]["additionalContext"].str(), alone);
    // 谁评过谁：记的是 Codex 的会话（thread id）
    let doc = parse(&fx.ok(&["reviewer", "log", "--json"]));
    let one = &doc["sessions"][0];
    assert_has(one, obj! { "session" => sid, "tool" => "codex", "account" => B, "name" => "乙" }, "被评审的会话");
    assert_has(&one["by"][0], obj! { "tool" => "agy", "name" => "丙", "count" => 4, "found" => 2 }, "评审");
    // 开头写 +重开评审：评审从头开始，跟你说一声，交给模型的只说记号是什么（后面还写了 +评审 的另外交等着的意见）；下一轮起一个新的对话，
    // 先看以前的记录和它提过的，记录里没有记号
    let starts = fx.heard("start").len();
    let t5 = "+重开评审 接着做 d.rs";
    let out = parse(&h.hook(&prompt, &ask(t5)));
    assert!(out["systemMessage"].str().starts_with("评审从头开始：下一轮评审起一个新的对话"), "{out:?}");
    let model = out["hookSpecificOutput"]["additionalContext"].str();
    assert!(
        model.starts_with("cca 的并行评审：用户这句话开头给 cca 的记号和你无关（+重开评审 是让并行评审从头开始）；")
            && !model.contains("+评审 是"),
        "{model}"
    );
    append(&log, &(codex_said(11, "user", t5) + &codex_said(12, "developer", model) + &codex_said(13, "assistant", "d.rs 做好了")));
    assert_eq!(h.hook(&done, &stop), "");
    fx.rounds(&h.id, 5);
    assert_eq!(fx.heard("start").len(), starts + 1, "换了一个新的对话");
    let shown = fx.shown(5);
    let (back, this) = shown.split_once("这一轮的记录：").expect("这一轮的记录");
    let (record, told) = back.split_once("你以前提过的").expect("和它提过的");
    assert!(shown.starts_with("你是评审。") && record.contains("在这以前的记录") && told.contains("b.rs:7 漏了 return"), "{shown}");
    assert!(this.contains("【用户】\n接着做 d.rs\n") && !shown.contains("重开评审"), "{shown}");
    // 启动它的 cca 退出了：评审的那个进程先结束，这个会话的文件都删掉（从头开始时已经结束了原来的那一个）
    h.cca.quit();
    fx.gone_id(&h.id, &h.sock);
    assert_eq!(fx.heard("exit").len(), 2);
}

/// Codex 的旁支（`/review` 另起的线程、`/side` 和 `/btw`、不留记录的）也起会话的钩子：什么都不动，等着的意见还在，也不请评审看。`/new` 的是换了
/// 对话：以前的不算数
fn codex_threads_beside_the_session(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.ok_as("codex", &["reviewer", "agy"]);
    let mut h = fx.hooked("codex");
    let (id, work) = (h.id.clone(), fx.work.display().to_string());
    // 一个线程的 rollout：头一行写着它是哪来的（0.179）
    let thread = |n: i64, source: Value, from: &str| {
        let sid = format!("0a1b2c3d-0000-4000-8000-{n:012}");
        let log = fx.sb.home.join(".codex/sessions/2026/12/21").join(format!("rollout-2026-12-21T10-00-00-{sid}.jsonl"));
        let meta =
            obj! { "id" => sid, "cwd" => work.as_str(), "source" => source, "thread_source" => from, "cli_version" => "0.179.0" };
        fsx::write(&log, rollout(0, "session_meta", meta));
        log
    };
    // 说一句、答一句、做完了；回交进这句话时钩子说的
    let mut n = 0;
    let mut turn = |h: &mut Hooked, log: Option<&PathBuf>, text: &str| {
        let input = |event: &str| {
            let tr = log.map_or(Value::Null, |p| p.display().to_string().into());
            obj! {
                "session_id" => "x", "transcript_path" => tr, "cwd" => work.as_str(), "hook_event_name" => event,
                "model" => "gpt-6.3-astra", "prompt" => text
            }
        };
        let out = h.hook(&codex_hook("UserPromptSubmit"), &input("UserPromptSubmit"));
        if let Some(p) = log {
            append(p, &(codex_said(n + 1, "user", text) + &codex_said(n + 2, "assistant", "好了")));
            n += 2;
        }
        assert_eq!(h.hook(&codex_hook("Stop"), &input("Stop")), "");
        out
    };
    let main = thread(1, "cli".into(), "user");
    assert_eq!(turn(&mut h, Some(&main), "改 a.rs SAY{a.rs:3 下标越界}"), "");
    fx.rounds(&id, 1);
    assert!(turn(&mut h, Some(&main), "接着看 b.rs").contains("下标越界"));
    fx.rounds(&id, 2);
    let beside = [
        ("/review", Some(thread(2, obj! { "subagent" => "review" }, "subagent"))),
        ("/side", Some(thread(3, "cli".into(), "tui_side_chat"))),
        ("不留记录的", None),
    ];
    for (what, log) in &beside {
        assert_eq!(turn(&mut h, log.as_ref(), "+评审 顺便看看 SAY{旁支的}"), "", "{what}");
        assert_has(&fx.meta_of(&id), obj! { "offered" => 1, "rounds" => 2, "state" => "idle" }, what);
    }
    let out = parse(&turn(&mut h, Some(&main), "+评审 照它说的改 SAY{b.rs:7 漏了 return}"));
    assert!(out["hookSpecificOutput"]["additionalContext"].str().contains("\na.rs:3 下标越界\n"), "{out:?}");
    assert_eq!(fx.rounds(&id, 3)["offered"].i64(), 1);
    // /new：换过去，等着的不要了
    let new = thread(4, "cli".into(), "user");
    assert_eq!(turn(&mut h, Some(&new), "新的对话"), "");
    assert_eq!(fx.rounds(&id, 4)["offered"].i64(), 0);
    assert_eq!(fx.heard("turn").len(), 4, "旁支的一次都没评");
    h.cca.quit();
    fx.gone_id(&h.id, &h.sock);
}

/// agy 自己接着干（后台的命令、定时、子代理做完了叫醒它）：钩子说的和用户说了一句一样，记录里没有新的 `USER_INPUT`。看过的意见接着等，不记成
/// 没交；上一句开头的记号不再算一次。技能的斜杠命令不算「不交」，`/compact` 的什么都不动；插进正在做的一轮里的一句只认开头的记号
fn agy_going_on_by_itself(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.ok_as("agy", &["reviewer", "codex"]);
    let mut h = fx.hooked("agy");
    let id = h.id.clone();
    let only = |shown: &str| (String::new(), shown.to_string());
    let mut c = Conv::new(&fx, "c0ffee00-0000-4000-8000-000000000004", true);
    c.says("+评审 改 a.rs SAY{a.rs:3 下标越界}");
    assert_eq!(c.calls(&mut h, 0).1, "没有等着交的评审意见");
    c.done(&mut h, "改好了，测试在后台跑");
    fx.rounds(&id, 1);
    // 后台的命令做完了，叫醒它几次：头一次给你看，以后只说新的；没有交，也没有记成没交
    for n in 2..5 {
        c.woken();
        let shown = if n == 2 { agy_found("下标越界") } else { AGY_NO_NEW.into() };
        assert_eq!(c.calls(&mut h, 0), only(&shown), "第 {n} 轮");
        c.done(&mut h, "看过结果了");
        assert_eq!(fx.rounds(&id, n)["offered"].i64(), 1, "接着等");
    }
    // 技能的斜杠命令：照样做一轮、照样评
    c.says("/lint a.rs");
    assert_eq!(c.calls(&mut h, 0), only(AGY_NO_NEW));
    c.done(&mut h, "查过了");
    fx.rounds(&id, 5);
    // /compact 只压缩：没说的放到下一次
    c.says("/compact");
    assert_eq!(c.calls(&mut h, 0), only(""));
    c.stops(&mut h, "TERMINAL_CUSTOM_HOOK");
    c.step("CHECKPOINT", "前面的摘要");
    c.woken();
    assert_eq!(c.calls(&mut h, 0), only(AGY_NO_NEW));
    // 插进这一轮的两句（钩子看得到时 Gemini 已经接着说了）：没写记号的不算「不交」，写了的交
    c.step("PLANNER_RESPONSE", "跑一遍测试");
    c.says("顺便看看 b.rs");
    c.step("PLANNER_RESPONSE", "好");
    assert_eq!(c.calls(&mut h, 1), only(""));
    assert_eq!(fx.meta_of(&id)["offered"].i64(), 1);
    c.says("+评审 也改");
    c.step("PLANNER_RESPONSE", "好");
    let (model, shown) = c.calls(&mut h, 2);
    assert!(model.contains("\na.rs:3 下标越界\n") && model.ends_with(MARKED_TIP), "{model}");
    assert_eq!(shown, "评审的意见随这句话交给了 Gemini");
    c.done(&mut h, "都改好了");
    assert_has(&fx.rounds(&id, 6), obj! { "offered" => 0, "passed" => 1 }, "交了");
    // 又叫醒它：那一句的 +评审 用过了
    c.woken();
    assert_eq!(c.calls(&mut h, 0), only(AGY_FINE));
    h.cca.quit();
    fx.gone_id(&h.id, &h.sock);
}

/// agy 的会话里什么算用户新说的一句：同样的话又说一遍、退回去（/rewind：步号从头数，接在记录后面写）以后说的都算，退回去以后做的照样评；
/// `+重开评审` 只算一次。记录里一句用户说的都认不出来（agy 换了写法）时照钩子说的
fn what_agy_users_say_again_counts(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.ok_as("agy", &["reviewer", "codex"]);
    let mut h = fx.hooked("agy");
    let id = h.id.clone();
    let both = format!("{}\n\n{AGY_NOT}", agy_found("条件写反了"));
    let mut c = Conv::new(&fx, "c0ffee00-0000-4000-8000-000000000005", true);
    // 头一次说的时候还没有意见；第二次给你看；第三次（看过了，没写记号）是不交
    for (n, shown) in ["", &agy_found("条件写反了"), &both].into_iter().enumerate() {
        c.says("接着做 SAY{c.rs:5 条件写反了}");
        assert_eq!(c.calls(&mut h, 0), (String::new(), shown.to_string()), "第 {} 次说", n + 1);
        c.done(&mut h, "做好了");
        fx.rounds(&id, n as i64 + 1);
    }
    c.n = 0;
    c.says("换个做法");
    assert_eq!(c.calls(&mut h, 0), (String::new(), both.clone()));
    c.done(&mut h, "重新做了");
    fx.rounds(&id, 4);
    assert!(fx.shown(4).contains("<record>\n【用户】\n换个做法\n\n【Gemini】\n重新做了\n\n</record>"), "{}", fx.shown(4));
    // 评审从头开始：那以后它自己接着干，不再从头开始一次
    c.says("+重开评审 再做");
    let (model, shown) = c.calls(&mut h, 0);
    assert!(shown.starts_with("评审从头开始") && model.contains("+重开评审"), "{shown}\n{model}");
    c.done(&mut h, "做好了");
    fx.rounds(&id, 5);
    let starts = fx.heard("start").len();
    c.woken();
    assert_eq!(c.calls(&mut h, 0), (String::new(), AGY_FINE.to_string()));
    c.done(&mut h, "看过了");
    fx.rounds(&id, 6);
    assert_eq!(fx.heard("start").len(), starts);
    h.cca.quit();
    fx.gone_id(&h.id, &h.sock);
    // 认不出用户说的话的记录
    let mut h = fx.hooked("agy");
    let mut c = Conv::new(&fx, "c0ffee00-0000-4000-8000-000000000006", true);
    c.last = "改 c.rs".into();
    for (n, shown) in ["", &agy_found("条件写反了"), &both].into_iter().enumerate() {
        c.step("SAID_BY_USER", "改 c.rs");
        assert_eq!(c.calls(&mut h, 0), (String::new(), shown.to_string()), "认不出，第 {} 次", n + 1);
        c.done(&mut h, "改好了 SAY{c.rs:5 条件写反了}");
        fx.rounds(&h.id, n as i64 + 1);
    }
    h.cca.quit();
    fx.gone_id(&h.id, &h.sock);
}

/// agy 的会话里别的对话也起这个会话的钩子：子代理的、`/btw` 的旁支、会话里的命令另起的 agy 的什么都不动；`/new` 以后在那里说了一句才
/// 换过去（以前的都不算数）；原来那个对话的后台命令做完了、它自己接着干，不动现在这个的；`/resume` 回去说了一句又换回去
fn conversations_beside_the_agy_session(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.ok_as("agy", &["reviewer", "codex"]);
    let mut h = fx.hooked("agy");
    let id = h.id.clone();
    let now = |offered: i64, rounds: i64, why: &str| {
        assert_has(&fx.meta_of(&id), obj! { "offered" => offered, "rounds" => rounds, "state" => "idle" }, why)
    };
    let none = || (String::new(), String::new());
    let mut a = Conv::new(&fx, "c0ffee00-0000-4000-8000-000000000007", true);
    a.says("改 a.rs SAY{a.rs:3 下标越界}");
    assert_eq!(a.calls(&mut h, 0), none());
    a.done(&mut h, "改好了");
    fx.rounds(&id, 1);
    a.woken();
    assert_eq!(a.calls(&mut h, 0).1, agy_found("下标越界"));
    a.done(&mut h, "看过结果了");
    fx.rounds(&id, 2);
    let mut sub = Conv::new(&fx, "c0ffee00-0000-4000-8000-000000000008", false);
    sub.root = a.id;
    sub.step("SYSTEM_MESSAGE", "派来的活");
    let mut btw = Conv::new(&fx, "c0ffee00-0000-4000-8000-000000000009", false);
    btw.says("+评审 顺便问一句 SAY{旁支的}");
    let mut inner = Conv::new(&fx, "c0ffee00-0000-4000-8000-00000000000b", true).started_in(a.id);
    inner.at = 600;
    inner.says("+评审 命令里起的 SAY{里面的}");
    for (c, why) in [(&mut sub, "子代理的"), (&mut btw, "/btw 的"), (&mut inner, "命令里另起的 agy 的")] {
        assert_eq!(c.calls(&mut h, 0), none(), "{why}");
        c.done(&mut h, "好");
        now(1, 2, why);
    }
    // /new：在新的对话里说了一句
    let mut b = Conv::new(&fx, "c0ffee00-0000-4000-8000-00000000000a", true);
    b.says("新的对话 SAY{n.rs:1 写错了}");
    assert_eq!(b.calls(&mut h, 0), none());
    now(0, 2, "以前的不算数");
    b.done(&mut h, "做好了");
    fx.rounds(&id, 3);
    b.woken();
    assert_eq!(b.calls(&mut h, 0).1, agy_found("写错了"));
    b.done(&mut h, "看过结果了");
    fx.rounds(&id, 4);
    a.woken();
    assert_eq!(a.calls(&mut h, 0), none());
    a.done(&mut h, "原来那个对话的后台命令做完了");
    now(1, 4, "原来那个对话自己接着干的");
    b.says("+评审 照它说的改");
    assert!(b.calls(&mut h, 0).0.contains("\nn.rs:1 写错了\n"));
    b.done(&mut h, "改好了");
    fx.rounds(&id, 5);
    // /resume 回到原来那个：以前的当背景
    a.says("回来了");
    assert_eq!(a.calls(&mut h, 0), none());
    a.done(&mut h, "接着做");
    fx.rounds(&id, 6);
    let shown = fx.shown(6);
    assert!(shown.contains("在这以前的记录") && shown.contains("【用户】\n改 a.rs"), "{shown}");
    assert!(shown.contains("<record>\n【用户】\n回来了\n\n【Gemini】\n接着做\n\n</record>") && !shown.contains("n.rs"), "{shown}");
    assert_eq!(fx.heard("turn").len(), 6, "别的一次都没评");
    h.cca.quit();
    fx.gone_id(&h.id, &h.sock);
}

/// agy 的会话：经全局的插件（`<数据目录>/config/plugins/cca-review/`，review-open 写的）里的两个钩子。没开评审的会话钩子什么都不做；
/// 只读 agy 放会话记录的地方；被打断的一轮接着下一轮一起评；还没看到就写了 +评审 的照样交，上一轮还在评时写的等它出结果再交；意见、
/// 提醒显示成「⚠ …」（errorMessage），交的进模型（systemMessage）；会话的模型和评审是同一家的提醒一句
fn agy_sessions_by_their_plugin(t: &mut Ctx) {
    let fx = Fx::new(t);
    let said = fx.ok_as("agy", &["reviewer", "codex"]);
    assert!(
        said.starts_with("Antigravity 的会话由 ChatGPT（乙）评审")
            && said.contains("启动时打开了的会话才评审（终端里是 cca agy --review）"),
        "{said}"
    );
    assert_eq!(fsx::read_json(fx.home.join("config.json"))["reviewer_agy"].str(), format!("codex:{}", ident("b@example.com")));
    let mut h = fx.hooked("agy");
    let plugin = fx.sb.home.join(".gemini/config/plugins/cca-review");
    assert_eq!(fsx::read_json(plugin.join("plugin.json")), obj! { "name" => "cca-review" });
    let hooks = fsx::read_json(plugin.join("hooks.json"));
    let cmd = |event: &str| {
        let all = hooks["cca-review"][event].list();
        assert!(all.len() == 1 && all[0]["type"].str() == "command", "{hooks:?}");
        all[0]["command"].str().to_string()
    };
    let (pre, end) = (cmd("PreInvocation"), cmd("Stop"));
    assert!(
        pre.starts_with("[ -n \"${CCA_REVIEW_SOCK:-}\" ] || exit 0; ") && pre.contains("review-hook agy PreInvocation"),
        "{pre}"
    );
    // 下一个会话启动时内容没变：不重写（agy 照修改时间重新加载）
    let then = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(946_684_800);
    std::fs::File::options().write(true).open(plugin.join("hooks.json")).unwrap().set_modified(then).unwrap();
    let mut h2 = fx.hooked("agy");
    assert_eq!(std::fs::metadata(plugin.join("hooks.json")).unwrap().modified().unwrap(), then);
    h2.cca.quit();
    fx.gone_id(&h2.id, &h2.sock);
    let conv = "c0ffee00-0000-4000-8000-000000000003";
    let brain = fx.sb.home.join(".gemini/antigravity-cli/brain");
    let tr = brain.join(conv).join(".system_generated/logs/transcript_full.jsonl");
    fsx::write(&tr, "");
    let trs = tr.display().to_string();
    let ask = |n: i64, said: &str| {
        obj! {
            "conversationId" => conv, "transcriptPath" => trs.as_str(), "invocationNum" => n, "lastUserInput" => said,
            "modelName" => AGY_MODEL
        }
    };
    let stopped = |why: &str| {
        obj! { "conversationId" => conv, "transcriptPath" => trs.as_str(), "terminationReason" => why, "modelName" => AGY_MODEL }
    };
    // 没开评审的会话（环境里没有 CCA_REVIEW_SOCK）、不经 cca 起的 agy 也加载这个插件：钩子什么都不做
    assert_eq!(h.cca.hook(&pre, None, &ask(0, "+评审 你好")), "");
    assert_eq!(h.cca.hook(&end, None, &stopped("NO_TOOL_CALL")), "");
    // 钩子说的记录不在 agy 放会话记录的地方（从那里链出去的照真的位置算）：不读
    let elsewhere = fx.work.join("别处.jsonl");
    fsx::write(&elsewhere, agy_asked(0, "改 x.rs SAY{x.rs:1 不该读到}") + &agy_step(1, "PLANNER_RESPONSE", "好"));
    let evil = brain.join("evil/.system_generated/logs/transcript_full.jsonl");
    std::fs::create_dir_all(evil.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &evil).unwrap();
    let bad =
        obj! { "conversationId" => "evil", "transcriptPath" => evil.display().to_string(), "terminationReason" => "NO_TOOL_CALL" };
    assert_eq!(h.hook(&end, &bad), "");
    assert_has(&fx.meta_of(&h.id), obj! { "state" => "failed", "why" => "Antigravity 没说这个会话的记录在哪" }, "没读");
    assert!(fx.heard("start").is_empty());
    // 一轮：一句话的开头（invocationNum 是 0）、当中又调模型、停下（NO_TOOL_CALL 是做完了）；agy 的 Stop 什么都不显示
    let t1 = "改 b.rs SAY{b.rs:2 漏了判空}";
    append(&tr, &agy_asked(0, t1));
    assert_eq!(h.hook(&pre, &ask(0, t1)), "");
    append(&tr, &agy_step(1, "PLANNER_RESPONSE", "改好了"));
    assert_eq!(h.hook(&pre, &ask(1, t1)), "");
    assert_eq!(h.hook(&end, &stopped("NO_TOOL_CALL")), "");
    assert_has(&fx.rounds(&h.id, 1), obj! { "found" => 1, "offered" => 1 }, "");
    // 还没看到意见（状态栏里写着上次有问题）就写了 +评审：等着的都交（进模型），给你看的显示成「⚠ …」，提醒在前面（只说一次）
    let t2 = "+评审 看看 c.rs";
    append(&tr, &agy_asked(2, t2));
    let out = parse(&h.hook(&pre, &ask(0, t2)));
    let steps = out["injectSteps"].list();
    assert!(steps.len() == 2 && out["terminationBehavior"].str().is_empty(), "{out:?}");
    let model = steps[0]["systemMessage"]["systemMessage"].str();
    let block = "【ChatGPT 评审了你最近做完的一轮（用户那一轮说的是「改 b.rs SAY{b.rs:2 漏了判空}」）】\n<cca-review>\nb.rs:2 漏了判空\n</cca-review>";
    assert!(model.starts_with("cca 的并行评审：") && model.contains(block) && model.ends_with(MARKED_TIP), "{model}");
    let same = format!(
        "提醒：会话用的 {AGY_MODEL} 和评审用的 gpt-6.3-astra 都是 OpenAI 的模型。照样评审，只是同一家的模型不容易看出彼此的问题；想换一个：\
         下一句话开头写 +换评审"
    );
    let shown = format!("{same}\n\n评审（ChatGPT · 乙）说有问题：\n- 漏了判空\n\n评审的意见随这句话交给了 Gemini");
    assert_eq!(steps[1]["errorMessage"]["userMessage"].str(), shown);
    // agy 记下钩子插进去的那两步（不给评审看），这一轮被打断：先不评
    let injected = agy_step(3, "SYSTEM_MESSAGE", model) + &agy_step(4, "ERROR_MESSAGE", &shown);
    append(&tr, &(injected + &agy_step(5, "PLANNER_RESPONSE", "我先看看")));
    assert_eq!(h.hook(&end, &stopped("USER_CANCELED")), "");
    assert_has(&fx.meta_of(&h.id), obj! { "state" => "idle", "rounds" => 1 }, "没评");
    // 接着做完了：和被打断的那一轮一起评，请它复核交了的那一条
    let t3 = "接着看 c.rs SAY{c.rs:5 条件写反了} HOLD";
    append(&tr, &agy_asked(6, t3));
    assert_eq!(h.hook(&pre, &ask(0, t3)), "", "该说的都说过了");
    append(&tr, &agy_step(7, "PLANNER_RESPONSE", "c.rs 第 5 行写反了，改好了"));
    let hold = fx.flag("review_hold", "");
    assert_eq!(h.hook(&end, &stopped("NO_TOOL_CALL")), "");
    let shown = fx.shown(2);
    let verify =
        "你前面指出了下面的确凿问题（用户看过以后转交给了 Gemini）：\n<previous_findings>\nb.rs:2 漏了判空\n</previous_findings>";
    let rec = |said: &str, reply: &str| format!("【用户】\n{said}\n\n【Gemini】\n{reply}\n\n");
    let both =
        format!("这一轮的记录：\n<record>\n{}{}</record>", rec("看看 c.rs", "我先看看"), rec(t3, "c.rs 第 5 行写反了，改好了"));
    assert!(shown.starts_with(verify) && shown.contains(&both) && !shown.contains("cca 的并行评审"), "{shown}");
    // 还在评的时候写了 +评审：钩子等它出结果（每 300 毫秒问一次），出来了随这句话交
    append(&tr, &agy_asked(8, "+评审 照它说的改"));
    let d = h.cca.send(&pre, Some(&h.sock), &ask(0, "+评审 照它说的改"));
    std::thread::sleep(Duration::from_millis(900));
    assert!(!d.join("rc").exists(), "还在等评审");
    std::fs::remove_file(hold).unwrap();
    let out = parse(&h.cca.result(&d));
    let steps = out["injectSteps"].list();
    let model = steps[0]["systemMessage"]["systemMessage"].str();
    let block = "【ChatGPT 评审了你最近做完的一轮（用户那一轮说的是「接着看 c.rs SAY{c.rs:5 条件写反了} HOLD」）】\n<cca-review>\nc.rs:5 条件写反了\n</cca-review>";
    assert!(model.contains(block) && model.ends_with(MARKED_TIP) && !model.contains("b.rs:2"), "{model}");
    let shown = "评审（ChatGPT · 乙）说有问题：\n- 条件写反了\n\n评审的意见随这句话交给了 Gemini";
    assert_eq!((steps.len(), steps[1]["errorMessage"]["userMessage"].str()), (2, shown));
    let doc = parse(&fx.ok(&["reviewer", "log", "--json"]));
    let one = &doc["sessions"][0];
    assert_has(one, obj! { "session" => conv, "tool" => "agy", "account" => C, "name" => "丙" }, "被评审的会话");
    assert_has(&one["by"][0], obj! { "tool" => "codex", "name" => "乙", "count" => 2, "found" => 2 }, "评审");
    // cca 退出了：Codex 的对话收进归档，评审的那个进程结束，这个会话的文件都删掉
    h.cca.quit();
    fx.gone_id(&h.id, &h.sock);
    assert_eq!(fx.heard("archive")[0]["thread"], fx.heard("turn")[0]["thread"]);
    assert_eq!(fx.heard("exit").len(), 1);
}

// --- 一轮做到一半时（docs/dev/review.md「一轮做到一半时」）------------------------------------------------------------------------------

/// 中途什么时候看，快这么多倍（watch.rs 的 CCA_REVIEW_PACE）：隔一刻钟是 1 秒，动手以前干了 10 分钟是 0.67 秒
const PACE: &str = "900";

impl Fx {
    /// 中途也评的会话：等的时间快 PACE 倍。文件夹是一个仓库，里面有一个 a.rs
    fn midway(t: &mut Ctx) -> Fx {
        let mut fx = Fx::new(t);
        fx.sb.set_env("CCA_REVIEW_PACE", PACE);
        fsx::write(fx.work.join("a.rs"), "fn ok() -> bool { check() }\n");
        for args in [&["init", "-q"][..], &["add", "."], &["commit", "-q", "-m", "头一次"]] {
            let mut c = Cmd::new("/usr/bin/git");
            c.args(["-c", "user.name=t", "-c", "user.email=t@example.com"]).args(args).cwd(&fx.work).env("HOME", &fx.sb.home);
            c.output().unwrap().check();
        }
        fx
    }

    /// 改 a.rs：回它的路径
    fn change(&self, to: &str) -> String {
        let p = self.work.join("a.rs");
        fsx::write(&p, format!("fn ok() -> bool {{ {to} }}\n"));
        p.display().to_string()
    }
}

/// Claude Code 的记录里用了一个工具、它的结果（第 n、n + 1 行）
fn logged_tool(n: u32, name: &str, input: Value, result: &str) -> String {
    let call = obj! { "type" => "tool_use", "id" => format!("t{n}"), "name" => name, "input" => input };
    let done = obj! { "type" => "tool_result", "tool_use_id" => format!("t{n}"), "content" => result };
    logged(&format!("c{n}"), n, "assistant", list![call]) + &logged(&format!("r{n}"), n + 1, "user", list![done])
}

fn logged_test(n: u32) -> String {
    logged_tool(n, "Bash", obj! { "command" => "cargo test -q" }, "test result: ok")
}

/// 「… 14:32 …」里的几点几分；前后要是 head、tail
fn at_what_time<'a>(s: &'a str, head: &str, tail: &str) -> &'a str {
    let at = s.strip_prefix(head).and_then(|r| r.split_once(tail)).unwrap_or_else(|| panic!("{s}")).0;
    assert!(at.len() == 5 && at.as_bytes()[2] == b':', "{s}");
    at
}

/// 做到一半时：隔了一阵、改过东西、测试跑完了就评一次，说清楚看的是什么时候的，这一轮里就能交给 Claude。做完了接着评后一截：请它复核交了的，
/// 只给那以后的记录和变更。被打断的不评，和下一轮一起评；一直没有等到测试跑完的也评
fn looks_while_the_turn_goes_on(t: &mut Ctx) {
    let fx = Fx::midway(t);
    fx.pick("codex");
    let mut s = fx.session();
    let log = fx.sb.home.join("0a1b2c3d-0000-4000-8000-000000000003.jsonl");
    fsx::write(&log, "");
    let ev = |op: &str| obj! { "v" => 1, "op" => op, "transcript" => log.display().to_string() }.compact();
    assert!(s.m.ev(&ev("hello"))["watch"].bool(), "开着评审：mod 一直等着");
    s.m.line("next");
    let edit = |n: u32, to: &str| logged_tool(n, "Edit", obj! { "file_path" => fx.change(to), "new_string" => to }, "ok");
    let ask = "改登录 SAY{- 登录恒为真\n  a.rs:1 写死了}";
    append(&log, &(logged("u1", 1, "user", ask) + &edit(2, "true") + &logged_test(4)));
    let d = s.m.got();
    let item = &d["items"].list()[0];
    assert!(finding(&d) == "- 登录恒为真\n  a.rs:1 写死了" && item["text"].str() == "- 登录恒为真", "{d:?}");
    let at = at_what_time(item["title"].str(), "评审（ChatGPT · 乙）中途看了 ", " 时的项目，说有问题：");
    assert!(!d["busy"].bool() && d["watch"].bool() && bar(&d).1 == "上次有问题", "{d:?}");
    let shown = fx.shown(1);
    assert!(
        shown.contains("这一轮的记录：\n<record>\n【用户】\n改登录 ") && shown.contains("+fn ok() -> bool { true }"),
        "{shown}"
    );
    assert!(shown.contains("（现在中途看一次：") && shown.ends_with("只回一行 TOO_EARLY，晚一点再请你看）"), "{shown}");
    // 交给 Claude：它还在做的这一轮
    let id = item["id"].i64();
    let block = format!(
        "\n\n【ChatGPT 中途评审了你正在做的这一轮（看的是做到一半、{at} 时的项目；用户这一轮说的是「改登录 SAY{{- 登录恒为真」）】\n\
         <cca-review>\n- 登录恒为真\n  a.rs:1 写死了\n</cca-review>\n\n"
    );
    let c = s.m.give(&[id]);
    assert!(c.contains(&block), "{c}");
    s.m.pass(&[id], true);
    // 接着做完了
    append(&log, &(logged("a9", 9, "assistant", "还差一处") + &edit(10, "check2()") + &logged("a12", 12, "assistant", "都改好了")));
    assert_eq!(said(&s.m.ev(&ev("turn"))), (true, "评审中（ChatGPT · 乙）…"));
    let fine = "评审（ChatGPT · 乙）：没发现问题";
    assert_has(&s.m.next()["items"].list()[0], obj! { "kind" => "say", "text" => fine }, "做完了");
    let shown = fx.shown(2);
    let verify = "你前面指出了下面的确凿问题（用户看过以后转交给了 Claude）：\n<previous_findings>\n- 登录恒为真\n";
    assert!(shown.starts_with(verify) && !shown.contains("改登录"), "{shown}");
    assert!(shown.contains("\n\n这一轮接着的记录（前面的评过了）：\n<record>\n【Claude】\n还差一处\n\n"), "{shown}");
    assert!(
        shown.contains("\n\n上次评过以后宿主机实测的工作区文件变更") && shown.contains("+fn ok() -> bool { check2() }"),
        "{shown}"
    );
    assert!(shown.contains("（现在它这一轮做完了：") && shown.ends_with("没有要写的只回一行 NO_FINDINGS）"), "{shown}");
    assert_eq!(fx.heard("turn")[0]["thread"], fx.heard("turn")[1]["thread"]);
    // 改到一半被打断：不看了
    append(&log, &(logged("u20", 20, "user", "再改一处") + &edit(21, "check3()") + &logged_test(23)));
    let d = s.m.ev(r#"{"v":1,"op":"stopped"}"#);
    assert!(!d["busy"].bool() && d["watch"].bool(), "{d:?}");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(fx.heard("turn").len(), 2, "做完了的、被打断的都不再看");
    // 接着说的是新的一轮：没有跑测试的，再等一阵也评；被打断的那一截一起评
    append(&log, &(logged("u30", 30, "user", "接着改 SAY{- 又写死了}") + &edit(31, "false")));
    let d = s.m.items();
    assert_eq!(finding(&d), "- 又写死了");
    at_what_time(d["items"].list()[0]["title"].str(), "评审（ChatGPT · 乙）中途看了 ", " 时的项目，说有问题：");
    let shown = fx.shown(3);
    assert!(
        shown.contains("【用户】\n再改一处") && shown.contains("【用户】\n接着改 ") && shown.contains("+fn ok() -> bool { false }"),
        "{shown}"
    );
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// 动手以前干了很久的：刚动手时先评它打算怎么做，没有变更给它，做出来的照样要评。做到一半时它可以说还早：不算评过、不打扰用户，晚一点再看
/// 一次，只给它没看过的，这一次不许再说还早。没评成的说一声，做完了照样评
fn looks_at_the_plan_and_comes_back_later(t: &mut Ctx) {
    let fx = Fx::midway(t);
    fx.pick("codex");
    let mut s = fx.session();
    let log = fx.sb.home.join("0a1b2c3d-0000-4000-8000-000000000004.jsonl");
    fsx::write(&log, "");
    let ev = |op: &str| obj! { "v" => 1, "op" => op, "transcript" => log.display().to_string() }.compact();
    s.m.ev(&ev("hello"));
    append(&log, &logged("u1", 1, "user", "改登录 SAY{- 理解错了，要改的是注册}"));
    for n in 2..7 {
        std::thread::sleep(Duration::from_millis(250));
        append(&log, &logged(&format!("a{n}"), n, "assistant", format!("看看代码{n}")));
    }
    std::thread::sleep(Duration::from_millis(250));
    let input = obj! { "file_path" => fx.change("true"), "new_string" => "true" };
    append(&log, &logged_tool(10, "Edit", input, "ok"));
    let d = s.m.items();
    assert_eq!(finding(&d), "- 理解错了，要改的是注册");
    let title = d["items"].list()[0]["title"].str();
    let at = at_what_time(title, "评审（ChatGPT · 乙）看了 Claude 打算怎么做（", " 时的），说有问题：");
    let shown = fx.shown(1);
    assert!(
        shown.contains("看看代码6") && !shown.contains("<workspace_diff>") && shown.contains("（现在先评它打算怎么做："),
        "{shown}"
    );
    let c = s.m.give(&[d["items"].list()[0]["id"].i64()]);
    let head = format!("【ChatGPT 评审了你正在做的这一轮打算怎么做（看的是刚要动手、{at} 时的；用户这一轮说的是「");
    assert!(c.contains(&head), "{c}");
    // 做到一半：说还早
    append(&log, &(logged("a12", 12, "assistant", "先改这里 SAY{TOO_EARLY}") + &logged_test(13)));
    let shown = fx.shown(2);
    let rest = "接着的记录（你上次看到的那一截还没评过：记录不再给，这一次连它一起评）：\n<record>\n";
    assert!(shown.starts_with(rest) && !shown.contains("看看代码") && shown.contains("+fn ok() -> bool { true }"), "{shown}");
    assert!(shown.ends_with("只回一行 TOO_EARLY，晚一点再请你看）"), "{shown}");
    let note = fsx::wait_for("说还早", T, || {
        let d = s.m.chat();
        let last = lines(&d).last().map(|(w, t, _)| (w.to_string(), t.to_string()));
        last.filter(|(w, t)| w == "note" && t.contains("还没做完"))
    });
    // 又跑完一次测试：再看一次
    append(&log, &(logged("a20", 20, "assistant", "这一块好了") + &logged_test(21)));
    at_what_time(&note.1, "", " 中途看了一次：手上这一块还没做完，晚一点再评");
    let d = s.m.items();
    let one = &d["items"].list()[0];
    at_what_time(one["text"].str(), "评审（ChatGPT · 乙）中途看了 ", " 时的项目：没发现新的问题"); // 打算怎么做的那一条还没定
    assert_eq!((one["kind"].str(), d["items"].list().len()), ("say", 1), "说还早的那一次没有打扰用户：{d:?}");
    let shown = fx.shown(3);
    assert!(shown.starts_with(rest) && !shown.contains("先改这里") && shown.contains("这一块好了"), "{shown}");
    assert!(shown.contains("+fn ok() -> bool { true }") && !shown.contains("TOO_EARLY"), "{shown}");
    assert_eq!(fx.meta(&s)["rounds"].i64(), 2, "说还早的不算评过");
    // 没评成的：说一声，做完了从那里接着评
    let input = obj! { "file_path" => fx.change("false"), "new_string" => "false" };
    append(
        &log,
        &(logged("a30", 30, "assistant", "再改一处 FAIL{usage limit reached}")
            + &logged_tool(31, "Edit", input, "ok")
            + &logged_test(33)),
    );
    assert!(fx.shown(4).starts_with("这一轮接着的记录（前面的评过了）："), "{}", fx.shown(4));
    let d = s.m.items();
    let why = "中途评审没成（ChatGPT · 乙）：usage limit reached";
    let told = format!("{why}。换一个账号来评审：/reviewer --account");
    assert_eq!((d["say"].str(), d["items"].clone()), (why, list![obj! { "kind" => "log", "text" => told }]));
    let added =
        obj! { "type" => "queued_command", "prompt" => "顺便看看别处 SAY{- 写反了}", "origin" => obj! { "kind" => "human" } };
    let mut line = parse(&logged("q40", 40, "attachment", ""));
    line.as_obj_mut().unwrap().insert("attachment", added);
    append(&log, &(line.compact() + "\n" + &logged("a41", 41, "assistant", "都好了")));
    s.m.ev(&ev("turn"));
    let d = s.m.items();
    assert_eq!((finding(&d), d["items"].list()[0]["title"].str()), ("- 写反了", "评审（ChatGPT · 乙）说有问题："));
    let shown = fx.shown(5);
    let begun = "\n\n这一轮是用户的这句话开始的：\n<record>\n【用户】\n改登录 ";
    assert!(
        shown.contains(begun) && shown.contains("再改一处") && shown.contains("+fn ok() -> bool { false }"),
        "从头看的：{shown}"
    );
    assert!(shown.contains("（现在它这一轮做完了："), "{shown}");
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// Codex 的会话做到一半时：评出来的，用完下一个工具时（PostToolUse）给你看，不交给模型；写了 +评审 的下一句话带去
fn codex_turns_looked_at_midway(t: &mut Ctx) {
    let fx = Fx::midway(t);
    fx.ok_as("codex", &["reviewer", "agy"]);
    let mut h = fx.hooked("codex");
    let id = h.id.clone();
    let sid = "0a1b2c3d-0000-4000-8000-000000000005";
    let log = fx.sb.home.join(".codex/sessions/2026/12/21").join(format!("rollout-2026-12-21T10-00-00-{sid}.jsonl"));
    fsx::write(&log, rollout(0, "session_meta", obj! { "id" => sid, "cwd" => fx.work.display().to_string() }));
    let mut hook = |event: &str, said: &str| {
        let input = obj! {
            "session_id" => sid, "transcript_path" => log.display().to_string(), "hook_event_name" => event,
            "model" => "gpt-6.3-astra", "prompt" => said
        };
        h.hook(&codex_hook(event), &input)
    };
    let t1 = "改登录 SAY{- 登录恒为真\n  a.rs:1 写死了}";
    assert_eq!(hook("UserPromptSubmit", t1), "");
    fx.change("true");
    let patch =
        "*** Begin Patch\n*** Update File: a.rs\n@@\n-fn ok() -> bool { check() }\n+fn ok() -> bool { true }\n*** End Patch";
    let call = obj! { "type" => "custom_tool_call", "name" => "apply_patch", "call_id" => "c1", "input" => patch };
    let test = obj! { "type" => "function_call", "name" => "exec_command", "call_id" => "c2", "arguments" => r#"{"cmd":"cargo test -q"}"# };
    let done = |id: &str, ty: &str| obj! { "type" => ty, "call_id" => id, "output" => "ok" };
    append(&log, &(rollout(1, "event_msg", obj! { "type" => "task_started" }) + &codex_said(2, "user", t1)));
    append(&log, &(rollout(3, "response_item", call) + &rollout(4, "response_item", done("c1", "custom_tool_call_output"))));
    append(&log, &(rollout(5, "response_item", test) + &rollout(6, "response_item", done("c2", "function_call_output"))));
    // 还在做：这一次评完了，等着你定
    assert_has(&fx.rounds(&id, 1), obj! { "found" => 1, "offered" => 1 }, "中途评的");
    let out = parse(&hook("PostToolUse", ""));
    let shown = out["systemMessage"].str();
    let tail = " 时的项目，说有问题：\n- 登录恒为真\n要交给 ChatGPT 的话，下一句话开头写 +评审；不写就不交";
    let at = at_what_time(shown, "评审（Gemini · 丙）中途看了 ", tail).to_string();
    assert!(out.get("hookSpecificOutput").is_none(), "没交给模型：{out:?}");
    assert_eq!(hook("PostToolUse", ""), "", "只说一次");
    append(&log, &codex_said(7, "assistant", "改好了"));
    // 轮到你了：前面的早就滚上去了，再说一遍，不当成看过了没交
    let again = "Gemini 评审前面说的，还等着你定：\n- 登录恒为真\n要交给 ChatGPT 的话，下一句话开头写 +评审；不写就不交";
    assert_eq!(parse(&hook("Stop", "")), obj! { "systemMessage" => again });
    fx.rounds(&id, 2);
    assert!(
        fx.shown(2).starts_with("这一轮接着的记录（前面的评过了）：\n<record>\n【ChatGPT】\n改好了\n\n</record>"),
        "{}",
        fx.shown(2)
    );
    let out = parse(&hook("UserPromptSubmit", "+评审 照它说的改"));
    let model = out["hookSpecificOutput"]["additionalContext"].str();
    let head = format!("【Gemini 中途评审了你最近做完的一轮（看的是做到一半、{at} 时的项目；用户那一轮说的是「改登录 SAY{{- 登录恒为真」）】\n<cca-review>\n");
    assert!(model.contains(&head) && model.ends_with(MARKED_TIP), "{model}");
    h.cca.quit();
    fx.gone_id(&h.id, &h.sock);
}

/// agy 的会话做到一半时：评出来的，它下一次调模型时给你看；这时插一句写了 +评审 的，交给还在做的这一轮
fn agy_turns_looked_at_midway(t: &mut Ctx) {
    let fx = Fx::midway(t);
    fx.ok_as("agy", &["reviewer", "codex"]);
    let mut h = fx.hooked("agy");
    let id = h.id.clone();
    let mut c = Conv::new(&fx, "c0ffee00-0000-4000-8000-00000000000c", true);
    c.says("改登录 SAY{- 登录恒为真\n  a.rs:1 写死了}");
    assert_eq!(c.calls(&mut h, 0), (String::new(), String::new()));
    c.uses("write_file", obj! { "Path" => fx.change("true"), "Content" => "…" }, "写好了");
    c.uses("run_command", obj! { "CommandLine" => "cargo test -q", "Cwd" => fx.work.display().to_string() }, "test result: ok");
    assert_has(&fx.rounds(&id, 1), obj! { "found" => 1, "offered" => 1 }, "中途评的");
    c.step("PLANNER_RESPONSE", "接着改别处");
    let (model, shown) = c.calls(&mut h, 1);
    let tail = " 时的项目，说有问题：\n- 登录恒为真\n要交给 Gemini 的话，下一句话开头写 +评审；不写就不交";
    let at = at_what_time(&shown, "评审（ChatGPT · 乙）中途看了 ", tail);
    assert_eq!(model, "", "没交给模型");
    c.says("+评审 顺手改掉");
    c.step("PLANNER_RESPONSE", "好");
    let (model, shown) = c.calls(&mut h, 2);
    let head = format!("【ChatGPT 中途评审了你正在做的这一轮（看的是做到一半、{at} 时的项目；用户这一轮说的是「改登录 SAY{{- 登录恒为真」）】\n<cca-review>\n");
    assert!(model.contains(&head), "{model}");
    assert_eq!(shown, "评审的意见随这句话交给了 Gemini");
    c.done(&mut h, "都改好了");
    fx.rounds(&id, 2);
    let shown = fx.shown(2);
    assert!(shown.starts_with("你前面指出了下面的确凿问题（用户看过以后转交给了 Gemini）："), "{shown}");
    assert!(
        shown.contains("\n\n这一轮接着的记录（前面的评过了）：\n<record>\n【Gemini】\n接着改别处\n\n【用户】\n顺手改掉\n\n"),
        "{shown}"
    );
    h.cca.quit();
    fx.gone_id(&h.id, &h.sock);
}

/// 一个 Codex 的会话（经它的钩子），请 Claude（甲）评审
struct CodexTalk {
    h: Hooked,
    /// 它的 rollout，写到第几行了
    log: PathBuf,
    n: i64,
    work: String,
}

impl CodexTalk {
    const ID: &'static str = "0a1b2c3d-0000-4000-8000-000000000003";

    fn new(fx: &Fx) -> CodexTalk {
        let said = fx.ok_as("codex", &["reviewer", "claude"]);
        assert!(said.starts_with("Codex 的会话由 Claude（甲）评审"), "{said}");
        let log = format!(".codex/sessions/2026/12/21/rollout-2026-12-21T10-00-00-{}.jsonl", CodexTalk::ID);
        let (log, work) = (fx.sb.home.join(log), fx.work.display().to_string());
        let meta = obj! { "id" => CodexTalk::ID, "cwd" => work.as_str(), "cli_version" => "0.179.0" };
        fsx::write(&log, rollout(0, "session_meta", meta));
        CodexTalk { h: fx.hooked("codex"), log, n: 0, work }
    }

    /// 一轮：说了这一句，做了 steps 步（一步约 3 KB：「第 n 步。」，从这一轮的第几行起数）、做完了。回交进这句话时给用户看的
    fn turn(&mut self, said: &str, steps: i64) -> String {
        let input = |event: &str| {
            obj! {
                "session_id" => CodexTalk::ID, "transcript_path" => self.log.display().to_string(), "cwd" => self.work.as_str(),
                "hook_event_name" => event, "model" => "gpt-6.3-astra", "prompt" => said
            }
        };
        let shown = self.h.hook(&codex_hook("UserPromptSubmit"), &input("UserPromptSubmit"));
        let step = |n: i64| codex_said(n, "assistant", &format!("第 {n} 步。{}", "x".repeat(3_000)));
        let (first, last) = (self.n + 1, self.n + steps + 2);
        let steps: String = (first + 1..last).map(step).collect();
        append(&self.log, &(codex_said(first, "user", said) + &steps + &codex_said(last, "assistant", "做好了")));
        assert_eq!(self.h.hook(&codex_hook("Stop"), &input("Stop")), "");
        self.n = last;
        shown
    }
}

/// Claude Code 来评审（docs/dev/review.md「Claude Code 当评审」）：它在项目的副本里跑，没人答它「信任这个文件夹吗」，cca 起它以前就记好。副本里
/// 总有 `.git`，这时它只认副本自己那一条；会话结束了就去掉，用户自己信任的不动。它还是问了的话这一轮没评成、说得出为什么，下一轮一起再评
fn claude_reviews_in_a_copy_it_trusts(t: &mut Ctx) {
    let fx = Fx::new(t);
    let mut c = CodexTalk::new(&fx);
    let id = c.h.id.clone();
    let over = || fsx::wait_for("这一轮评过了", T, || Some(fx.meta_of(&id)).filter(|m| m["state"].str() != "busy"));
    let untrusted = fx.flag("review_untrusted", "");
    assert_eq!(c.turn("看看 a.rs", 0), "");
    let why = "Claude Code 问信不信任副本所在的文件夹（cca 事先记下的信任没生效）";
    assert_has(&over(), obj! { "state" => "failed", "why" => why, "rounds" => 0 }, "它问了");
    assert!(fx.ok_as("codex", &["reviewer"]).contains(&format!("上一次没成：{why}")));
    std::fs::remove_file(untrusted).unwrap();
    // 用户自己信任的，和 4.1.6、4.1.7 记的：放各个会话的副本的那一层（Claude Code 不认）
    let copy = fx.desk().0;
    let copies = copy.parent().unwrap().parent().unwrap().display().to_string();
    let (copy, yes) = (copy.display().to_string(), obj! { "hasTrustDialogAccepted" => true });
    let master = fx.sb.home.join(".claude.json");
    let mut v = fsx::read_json(&master);
    let projects = v.as_obj_mut().and_then(|v| v.get_mut("projects")).and_then(|p| p.as_obj_mut()).unwrap();
    projects.insert("/用户的", yes.clone());
    projects.insert(copies.as_str(), yes.clone());
    fsx::write_json(&master, &v);
    assert_eq!(c.turn("再看看 b.rs SAY{b.rs:7 漏了 return}", 0), "");
    assert_has(&over(), obj! { "why" => "", "state" => "idle", "rounds" => 1, "found" => 1 }, "评成了");
    // 账号的、主目录的：和副本有关的只有它自己那一条
    let mine = fx.home.join("accounts").join(ident("a@example.com")).join("claude/.claude.json");
    let kept = |f: &Path| -> Vec<String> {
        let v = fsx::read_json(f);
        assert_eq!(v["projects"]["/用户的"], yes, "{}", f.display());
        v["projects"].obj().keys().filter(|k| k.starts_with(&copies)).map(String::from).collect()
    };
    for f in [&mine, &master] {
        assert_eq!(kept(f), [copy.as_str()], "{}", f.display());
    }
    c.h.cca.quit();
    fx.gone_id(&c.h.id, &c.h.sock);
    for f in [&mine, &master] {
        assert_eq!(kept(f), Vec::<String>::new(), "{}", f.display());
    }
}

/// Claude Code 来评审时的对话：它报过的窗口记着，换了新的对话照它给（没报过的照 20 万 token，一个对话最多 42 万字节：这一轮的过程要少给一截）。
/// 闲久了结束的接回来；接回来时它先问要不要接着（真的 Claude Code 隔了很久接一个长的对话时问），没人答：当场换一个新的，这一轮照样评
fn claude_conversations_follow_its_window(t: &mut Ctx) {
    let mut fx = Fx::new(t);
    fx.sb.set_env("CCA_REVIEW_IDLE", "0.3");
    fx.flag("review_window", "1000000");
    let mut c = CodexTalk::new(&fx);
    let id = c.h.id.clone();
    c.turn("甲", 0);
    fx.rounds(&id, 1);
    // 过程约 38 万字节（第 4 到 128 步），改动约 7 万
    for i in 1..=8 {
        fsx::write(fx.work.join(format!("{i}.txt")), "y".repeat(9_000) + "\n");
    }
    let said = c.turn("+重开评审 乙", 125);
    assert!(said.contains("评审从头开始"), "{said}");
    fx.rounds(&id, 2);
    // 第 n 轮评完以后，正在说的那个对话和它收到过的
    let talk = || {
        let turns = fx.heard("turn");
        let thread = turns[turns.len() - 1]["thread"].str().to_string();
        let texts = turns.iter().filter(|v| v["thread"].str() == thread).map(|v| v["text"].str());
        let text = texts.collect::<String>();
        (thread, text)
    };
    let (second, text) = talk();
    assert_eq!((fx.heard("open").len(), fx.heard("resume").len()), (2, 0), "从头开始的是新的对话");
    let missing = (4..=128).filter(|n| !text.contains(&format!("第 {n} 步。"))).count();
    let files = (1..=8).filter(|i| text.contains(&format!("+++ 本轮新建文件: {i}.txt"))).count();
    assert!(text.len() > 440_000 && (missing, files) == (0, 8), "{} 字节，少了 {missing} 步，改动 {files} 个", text.len());
    // 闲着的结束了，下一轮接回来
    let ended = |n: usize| fsx::wait_for("闲着的结束掉", T, || fx.heard("exit").len() == n);
    ended(2);
    c.turn("丙", 0);
    fx.rounds(&id, 3);
    assert_eq!((talk().0, fx.heard("resume").len()), (second.clone(), 1));
    // 接回来时先问要不要接着：不等，换一个新的，先给它看以前的记录
    fx.flag("review_resume_asks", "");
    ended(3);
    c.turn("丁 SAY{d.rs:1 写反了}", 0);
    assert_has(&fx.rounds(&id, 4), obj! { "why" => "", "found" => 1 }, "照样评了");
    let (third, text) = talk();
    assert_eq!((fx.heard("asks_resume").len(), fx.heard("open").len()), (1, 3));
    assert!(third != second && text.contains("在这以前的记录") && text.contains("第 128 步。"), "{}", text.len());
    c.h.cca.quit();
    fx.gone_id(&id, &c.h.sock);
}

/// Claude Code 来评审、看到一半自己压缩了对话：照它的会话记录认，和另两种一样换一个新的从头看；新的也压缩了的照收，说一声
fn claude_packs_its_conversation(t: &mut Ctx) {
    let fx = Fx::new(t);
    let mut c = CodexTalk::new(&fx);
    let id = c.h.id.clone();
    let count = || (fx.heard("open").len(), fx.heard("pack").len());
    c.turn("甲", 0);
    fx.rounds(&id, 1);
    fx.flag("review_packs", "1");
    c.turn("乙", 0);
    fx.rounds(&id, 2);
    assert_eq!(count(), (2, 1), "换了一个新的对话");
    fx.flag("review_packs", "2");
    let shown = c.turn("丙", 0);
    assert!(shown.contains("评审（Claude · 甲）：没发现问题\""), "{shown}");
    fx.rounds(&id, 3);
    assert_eq!(count(), (3, 3));
    let shown = c.turn("丁", 0);
    assert!(shown.contains(&format!("评审（Claude · 甲）：没发现问题{PACKED}")), "{shown}");
    fx.rounds(&id, 4);
    c.h.cca.quit();
    fx.gone_id(&id, &c.h.sock);
}

/// 给当评审的 Claude Code 的设置（docs/dev/review.md「限制」）：沙箱起得来的机器上命令怎么写都许，只靠沙箱挡，沙箱起不来就不启动；起不来的照旧只许它
/// 自己放行的。每条命令以前先跑 before.sh：TMPDIR 换成评审自己的，不在沙箱里的不跑。对话到 100 万 token 才自己压缩。第三方 API 账号的地址、模型
/// 并在同一份里
fn claude_gets_its_own_settings(t: &mut Ctx) {
    const D: &str = "丁(d@example.com)";
    let fx = Fx::new(t);
    let api = obj! { "base_url" => "https://example.com/v1", "model" => "m-1", "env" => obj! { "CLAUDE_ENV_FILE" => "/x", "X_1" => "y" } };
    fsx::write_json(fx.home.join("accounts.json"), &obj! { A => "US-A", D => api });
    let mut c = CodexTalk::new(&fx);
    c.turn("甲", 0);
    fx.rounds(&c.h.id, 1);
    let (copy, tmp) = fx.desk();
    let settings = |key: &str| {
        let mut cmd = fx.sb.helper(["launch-args", key, "--"]);
        cmd.env("CCA_TOOL", "claude").env("CCA_REVIEWER", &c.h.id).env("CCA_BIN", &fx.claude);
        let r = ran(cmd.cwd(&fx.work).timeout(T));
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{r:?}");
        let words = sandbox::shell_split(&r.out);
        let at = words.iter().position(|w| w == "--settings").expect("--settings");
        parse(words[at + 1].strip_suffix(')').expect("最后一个参数"))
    };
    let before = fx.dir().canonicalize().unwrap().join(format!("{}.rmod/before.sh", c.h.id));
    // macOS 的沙箱一直在，不看这两样；Linux 的要 bubblewrap 真的起得来，还要有 socat
    let mac = cfg!(target_os = "macos");
    let tries: &[_] = if mac { &[(1, 1)] } else { &[(0, 0), (1, 0), (0, 1)] };
    for &(bwrap, socat) in tries {
        let works = mac || (bwrap, socat) == (0, 0);
        for (name, rc) in [("bwrap", bwrap), ("socat", socat)] {
            fsx::write_script(fx.sb.bin().join(name), &format!("#!/bin/sh\nexit {rc}\n"));
        }
        let s = settings(A);
        let has = |list: &Value, want: &str| list.list().iter().any(|v| v.str() == want);
        let allow = &s["permissions"]["allow"];
        assert_eq!((has(allow, "Bash"), s["sandbox"]["failIfUnavailable"].bool()), (works, works), "{s:?}");
        assert!(s["sandbox"]["enabled"].bool() && !s["sandbox"]["allowUnsandboxedCommands"].bool());
        assert_eq!(s["permissions"]["defaultMode"].str(), "dontAsk");
        // 写得了的只有副本和它的 TMPDIR，命令不联网；副本的 .git、before.sh 写不了，~/.cca 里的读不了
        let files = &s["sandbox"]["filesystem"];
        let own = |p: &Path| Value::from(p.display().to_string());
        assert_eq!((&files["allowWrite"], &s["sandbox"]["network"]["allowedDomains"]), (&list![own(&copy), own(&tmp)], &list![]));
        for p in [copy.join(".git"), before.clone()] {
            assert!(has(&files["denyWrite"], &p.display().to_string()), "{}：{files:?}", p.display());
        }
        assert!(has(&files["denyRead"], &fx.home.canonicalize().unwrap().join("secrets").display().to_string()), "{files:?}");
        // 对话长到 100 万才自己压缩，不趁闲着压缩
        assert_has(
            &s,
            obj! { "autoCompactWindow" => 1_000_000, "idleCompaction" => false, "precomputeCompactionEnabled" => false },
            "压缩",
        );
        assert_eq!(s["env"], obj! { "CLAUDE_ENV_FILE" => before.display().to_string() });
        // 这里不在沙箱里：只靠沙箱挡的时候一条都不跑
        let run = format!("{}\necho \"ran $TMPDIR\"", fsx::read_text(&before));
        let r = ran(Cmd::new("/bin/sh").args(["-c", &run]).timeout(T));
        if works {
            assert!((r.code, r.out.as_str()) == (126, "") && r.err.starts_with("这条命令没跑：它不在沙箱里"), "{r:?}");
        } else {
            assert_eq!((r.code, r.out, r.err.as_str()), (0, format!("ran {}\n", tmp.display()), ""));
        }
        // 第三方 API 账号：它的地址、模型和这里要的都在 env 里，写重了的照这里的；不给网页搜索
        let s = settings(D);
        assert!(s["apiKeyHelper"].str().contains("_api-key") && !has(&s["permissions"]["allow"], "WebSearch"), "{s:?}");
        assert_has(
            &s["env"],
            obj! {
                "ANTHROPIC_BASE_URL" => "https://example.com/v1", "ANTHROPIC_MODEL" => "m-1", "X_1" => "y",
                "CLAUDE_ENV_FILE" => before.display().to_string()
            },
            "env",
        );
    }
    c.h.cca.quit();
    fx.gone_id(&c.h.id, &c.h.sock);
}
