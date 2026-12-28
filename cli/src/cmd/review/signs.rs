//! 从会话的记录里认出中途评审看的几样（watch.rs 的 `Sign`）：改了项目里的东西、计划写好了、测试跑完了、提交了。照工具的名字（transcript.rs 的
//! `Batch::used`）、写的是哪个文件、跑的什么命令认。认不出的只是评得晚一点：到时候了照样评，一轮做完了也评。

use crate::core::base::CCA_HOME;
use crate::py::obj::V;
use crate::py::proc::getenv;
use crate::py::{json, path};
use crate::re;
use std::collections::HashSet;

/// 一次工具调用干的是什么
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Does {
    /// 改项目里的东西：调用的时候就算
    pub writes: bool,
    /// 把计划交给用户看
    pub plans: bool,
    /// 跑测试、提交：结果到了才算（[`Pending`]）
    pub checks: bool,
    /// 看后台的命令跑得怎样了（Codex 的 `wait`、`write_stdin`）
    pub polls: bool,
}

impl Does {
    pub fn and(self, o: Does) -> Does {
        Does {
            writes: self.writes || o.writes,
            plans: self.plans || o.plans,
            checks: self.checks || o.checks,
            polls: self.polls || o.polls,
        }
    }

    pub fn write(is: bool) -> Does {
        Does { writes: is, ..Does::default() }
    }
}

/// 在跑的测试、提交
#[derive(Default)]
pub struct Pending {
    /// 工具调用的编号：跑测试、提交的，看后台的命令跑得怎样了的
    checks: HashSet<String>,
    polls: HashSet<String>,
    /// 放到后台去了的，还没说跑完
    later: bool,
}

impl Pending {
    /// 编号是 id 的调用干的是 does
    pub fn called(&mut self, id: &str, does: Does) {
        if does.checks {
            self.checks.insert(id.to_string());
        }
        if does.polls {
            self.polls.insert(id.to_string());
        }
    }

    /// 编号是 id 的调用的结果到了：是不是一次测试、提交跑完了。放到后台去的等它后来的那一条
    pub fn done(&mut self, id: &str, said: &str) -> bool {
        let (check, poll) = (self.checks.remove(id), self.polls.remove(id));
        if !check && !poll {
            return false;
        }
        let on = still_running(said);
        self.later |= check && on;
        !on && (self.arrived() || check)
    }

    /// 后台的一件做完了：在等的测试、提交算跑完了（说不清是哪一件的时候也算：早评一点）
    pub fn arrived(&mut self) -> bool {
        std::mem::take(&mut self.later)
    }
}

/// 工具的结果说的是还在跑：Claude Code 放到后台的命令；Codex 还没跑完的脚本、里面还没跑完的命令（有 `session_id`、没有 `exit_code`，
/// 0.180 的真记录里数过）
fn still_running(said: &str) -> bool {
    let head = &said[..said.char_indices().nth(400).map_or(said.len(), |(i, _)| i)];
    re!(r"\b(?:in|to) the background\b|\brunning in background\b|\bbackgrounded\b|\bProcess running with session ID\b|^Script running\b").found(head)
        || (re!(r#""session_id":\s*\d"#).found(said) && !said.contains("\"exit_code\":"))
}

/// 写的是不是项目里的：会话的文件夹里的都算；临时文件，三种工具和 cca 自己放东西的地方不算
pub fn in_project(p: &str, cwd: &str) -> bool {
    let home = getenv("HOME").unwrap_or_default();
    let p = match p.strip_prefix("~/") {
        Some(rest) => path::join(&home, rest),
        None => p.to_string(),
    };
    if !p.starts_with('/') {
        return !p.is_empty() && !p.starts_with('$');
    }
    let bare = |p: &str| p.strip_prefix("/private").unwrap_or(p).trim_end_matches('/').to_string();
    let within = |p: &str, dir: &str| !dir.is_empty() && bare(p).strip_prefix(&*bare(dir)).is_some_and(|r| r.starts_with('/'));
    let inside = |dir: &str| within(&p, dir);
    // 会话的文件夹是解开链接以后的（serve.rs），工具写的多半是打开时的那个写法：解开了再比一次
    let linked = || within(&path::realpath(&p), &path::realpath(cwd));
    let own = [".claude", ".codex", ".gemini"].map(|d| path::join(&home, d));
    let scratch = ["/tmp", "/var/tmp", "/var/folders", "/dev/shm", "/dev"].map(str::to_string);
    let tmp = getenv("TMPDIR").unwrap_or_default();
    inside(cwd) || (!cwd.is_empty() && linked()) || !own.iter().chain(&scratch).chain([&tmp, &*CCA_HOME]).any(|d| inside(d))
}

/// 跑的命令（shell 的写法；Codex 旧版写成 `["bash", "-lc", "…"]` 的也认）
pub fn command(text: &str, cwd: &str) -> Does {
    let list = text.starts_with('[').then(|| json::loads(text).ok()).flatten().and_then(|v| v.as_list());
    if let Some(l) = list {
        let words: Vec<String> = l.items().iter().filter_map(V::as_str).map(str::to_string).collect();
        return one(&Simple { words, ..Simple::default() }, cwd);
    }
    split(text).iter().fold(Does::default(), |d, c| d.and(one(c, cwd)))
}

/// Codex 写成脚本的（`exec`）：里面的命令是 `cmd: "…"`
pub fn script(text: &str, cwd: &str) -> Does {
    let mut d = Does { polls: text.contains("write_stdin("), ..Does::default() };
    for m in re!(r#"\bcmd["']?\s*:\s*(?:String\.raw)?(["'`])"#).finditer(text) {
        let mut cmd = String::new();
        let mut rest = text[m.end(0)..].chars();
        while let Some(c) = rest.next() {
            match c {
                '\\' => match rest.next() {
                    Some('n') => cmd.push('\n'),
                    Some('t') => cmd.push('\t'),
                    c => cmd.extend(c),
                },
                c if m.g(1).starts_with(c) => break,
                c => cmd.push(c),
            }
        }
        d = d.and(command(&cmd, cwd));
    }
    d
}

/// 一条简单命令
#[derive(Debug, Default, PartialEq)]
struct Simple {
    /// 几个词，引号去掉了；重定向写进文件的是单独一个 `>`，后面跟着写到哪
    words: Vec<String>,
    /// 接在后面的 heredoc 的内容
    doc: String,
}

/// 把一段 shell 拆成一条一条的。只认到够用：引号、反斜杠、注释、`;` `&` `|` 括号和换行断开、heredoc 的内容另外放
fn split(text: &str) -> Vec<Simple> {
    let mut out = vec![Simple::default()];
    let (mut word, mut quoted) = (String::new(), false);
    // 这一行里开了头的 heredoc：结尾那一行、是哪一条命令的
    let mut docs: Vec<(String, usize)> = Vec::new();
    let mut it = text.chars().peekable();
    macro_rules! end_word {
        () => {
            if !word.is_empty() || quoted {
                out.last_mut().expect("至少有一条").words.push(std::mem::take(&mut word));
                quoted = false;
            }
        };
    }
    while let Some(c) = it.next() {
        match c {
            '\\' => word.extend(it.next().filter(|n| *n != '\n')),
            '\'' => {
                quoted = true;
                word.extend(it.by_ref().take_while(|c| *c != '\''));
            }
            '"' => {
                quoted = true;
                while let Some(c) = it.next().filter(|c| *c != '"') {
                    word.extend(if c == '\\' { it.next() } else { Some(c) });
                }
            }
            '#' if word.is_empty() && !quoted => while it.next_if(|c| *c != '\n').is_some() {},
            '>' => {
                // 前面的数字是哪一路（2>）；>&1 这样的不是写进文件
                if word.chars().all(|c| c.is_ascii_digit()) {
                    word.clear();
                }
                end_word!();
                while it.next_if(|c| matches!(c, '>' | '|')).is_some() {}
                if it.next_if_eq(&'&').is_some() {
                    while it.next_if(|c| c.is_ascii_digit() || *c == '-').is_some() {}
                } else {
                    out.last_mut().expect("至少有一条").words.push(">".into());
                }
            }
            '<' => {
                end_word!();
                if it.next_if_eq(&'<').is_some() && it.next_if_eq(&'<').is_none() {
                    while it.next_if(|c| matches!(c, '-' | ' ')).is_some() {}
                    let mut end = String::new();
                    while let Some(c) = it.next_if(|c| !c.is_whitespace() && !";&|()<>".contains(*c)) {
                        end.push(c);
                    }
                    docs.push((end.replace(['\'', '"', '\\'], ""), out.len() - 1));
                }
            }
            ';' | '&' | '|' | '(' | ')' | '`' | '\n' => {
                end_word!();
                if c == '\n' {
                    for (end, i) in std::mem::take(&mut docs) {
                        loop {
                            let line: String = std::iter::from_fn(|| it.next_if(|c| *c != '\n')).collect();
                            if it.next().is_none() || line.trim() == end {
                                break;
                            }
                            out[i].doc.push_str(&line);
                            out[i].doc.push('\n');
                        }
                    }
                }
                out.push(Simple::default());
            }
            c if c.is_whitespace() => end_word!(),
            c => word.push(c),
        }
    }
    end_word!();
    let _ = quoted;
    out.retain(|c| !c.words.is_empty());
    out
}

/// 去掉前面不是命令本身的：赋值、`then` 这样的词，`time`、`timeout 600`、`npx`、`uv run` 这样包在外面的
fn bare(mut w: &[String]) -> &[String] {
    loop {
        let Some(first) = w.first().map(String::as_str) else { return w };
        let second = w.get(1).map(String::as_str).unwrap_or_default();
        let skip = match path::basename(first) {
            _ if re!(r"^[A-Za-z_]\w*=").matches(first) => 1,
            "!" | "{" | "if" | "then" | "else" | "elif" | "while" | "until" | "do" => 1,
            "nice" | "sudo" if matches!(second, "-n" | "-u") => 3,
            "timeout" | "gtimeout" => {
                let mut i = 1;
                while let Some(a) = w.get(i).filter(|a| a.starts_with('-')) {
                    i += if matches!(a.as_str(), "-k" | "-s") { 2 } else { 1 };
                }
                i + 1
            }
            "time" | "env" | "nice" | "exec" | "command" | "xcrun" | "npx" | "bunx" | "sudo" | "nohup" | "caffeinate" => {
                1 + w[1..].iter().take_while(|a| a.starts_with('-')).count()
            }
            "uv" | "poetry" | "pipenv" | "pdm" | "hatch" if second == "run" => 2,
            "bundle" | "pnpm" | "yarn" | "npm" | "mise" | "direnv" if second == "exec" => 2,
            _ => return w,
        };
        w = &w[skip.min(w.len())..];
    }
}

/// 一条命令干的是什么
fn one(c: &Simple, cwd: &str) -> Does {
    let w = bare(&c.words);
    let Some((first, rest)) = w.split_first() else { return Does::default() };
    let prog = path::basename(first);
    // 交给另一个 shell 的：照里面写的
    let sh = matches!(prog, "sh" | "bash" | "zsh" | "dash");
    if sh || prog == "ssh" {
        let at = rest.iter().position(|a| a.starts_with('-') && !a.starts_with("--") && a.ends_with('c')).filter(|_| sh);
        let inner = match at {
            Some(i) => rest.get(i + 1),
            None => rest.last().filter(|a| !sh && a.contains(' ')),
        };
        if let Some(text) = inner {
            return command(text, cwd);
        }
    }
    Does { writes: writes(prog, rest, c, cwd), checks: checks(first, prog, rest), ..Does::default() }
}

/// git 的子命令和它后面的
fn git(rest: &[String]) -> (&str, &[String]) {
    let mut i = 0;
    while let Some(a) = rest.get(i).filter(|a| a.starts_with('-')) {
        i += if matches!(a.as_str(), "-C" | "-c" | "--git-dir" | "--work-tree") { 2 } else { 1 };
    }
    rest.get(i).map_or(("", &[]), |s| (s.as_str(), &rest[i + 1..]))
}

/// 会改文件的命令：原地改的、打补丁的、把写好的内容放进文件的
fn writes(prog: &str, rest: &[String], c: &Simple, cwd: &str) -> bool {
    // 单字母的几个选项写在一起的里面有没有 i（-i、-Ei、-0pi、-i.bak）
    let in_place = |a: &String| re!(r"^-[A-HJ-LN-Za-hj-z0-9]*i").matches(a) || a.starts_with("--in-place");
    // 脚本从 heredoc 来的：里面写了文件，不是写到临时的地方
    let code = || re!(r"\bwrite_text\(|\.write\(|\bwriteFile(?:Sync)?\(|\bFile\.write\(").found(&c.doc) && !c.doc.contains("/tmp/");
    match prog {
        "sed" | "gsed" | "perl" => rest.iter().any(in_place),
        "patch" => true,
        "git" => matches!(git(rest).0, "apply" | "am" | "cherry-pick" | "revert" | "merge" | "rebase" | "pull" | "mv" | "rm"),
        "tee" => rest.iter().any(|a| !a.starts_with('-') && in_project(a, cwd)),
        "cat" | "echo" | "printf" => rest.windows(2).any(|p| p[0] == ">" && in_project(&p[1], cwd)),
        p if p.starts_with("python") || matches!(p, "node" | "ruby") => code(),
        _ => false,
    }
}

/// 跑测试的、提交的命令。first：写着的程序（可能是路径），prog：它的名字
fn checks(first: &str, prog: &str, rest: &[String]) -> bool {
    let words = || rest.iter().map(String::as_str);
    let verb = words().find(|a| !a.starts_with(['-', '+'])).unwrap_or_default();
    // test、test:unit、check-all、appTest 这样的名字
    let named =
        |a: &str| re!(r"^(?:tests?|t|check|spec|e2e|verify|connected\w*)(?:$|[:_-])|^(?:test|check)[A-Z]|[a-z]Test$").matches(a);
    // 名字里写着是测试的脚本，放在 tests/ 里的脚本
    let script = |a: &str| {
        re!(r"(?:^|/)tests?/(?:[^/]+/)*[^/]+\.\w+$|(?:^|[/_.-])(?:tests?|regress|spec|e2e)(?:[_.-][^/]*)?\.(?:sh|bash|py|[cm]?[jt]sx?|rb)$").found(a)
    };
    match prog {
        "cargo" => matches!(verb, "test" | "nextest" | "t"),
        "go" | "swift" | "deno" | "flutter" | "dart" | "dotnet" | "mix" | "bazel" | "bazelisk" | "rails" | "playwright"
        | "cypress" | "meson" | "sbt" | "zig" | "xcodebuild" => words().any(|a| a == "test"),
        "npm" | "pnpm" | "yarn" | "bun" => {
            // 后面跟着一个值的选项：在哪个包里跑
            let takes = |a: &str| matches!(a, "--filter" | "-F" | "--workspace" | "-w" | "--prefix" | "--dir" | "-C" | "--cwd");
            let of = |i: usize| i > 0 && takes(&rest[i - 1]);
            let mut names = rest.iter().enumerate().filter(|(i, a)| !a.starts_with('-') && !of(*i)).map(|(_, a)| a.as_str());
            names.find(|a| !matches!(*a, "run" | "run-script")).is_some_and(named)
        }
        "pytest" | "py.test" | "tox" | "nox" | "vitest" | "jest" | "mocha" | "ava" | "ctest" | "rspec" | "phpunit" | "bats" => true,
        "gradle" | "gradlew" | "mvn" | "mvnw" => words().any(|a| a.rsplit(':').next().is_some_and(named)),
        "make" | "gmake" | "ninja" | "just" | "rake" | "task" => words().any(named),
        "git" => {
            let (sub, args) = git(rest);
            sub == "commit" && !args.iter().any(|a| a == "--dry-run")
        }
        // sh -n 只看写没写错
        "sh" | "bash" | "zsh" | "dash" => !words().any(|a| a == "-n") && script(verb),
        "node" | "ruby" | "tsx" => words().any(|a| a == "--test") || script(verb),
        p if p.starts_with("python") => {
            let module = words().skip_while(|a| *a != "-m").nth(1).unwrap_or_default();
            matches!(module, "pytest" | "unittest" | "tox" | "nose2") || script(verb)
        }
        _ => first.contains('/') && script(first),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn does(cmd: &str) -> (bool, bool) {
        let d = command(cmd, "/w");
        (d.writes, d.checks)
    }

    #[test]
    fn test_runs_and_commits() {
        for cmd in [
            "cargo test",
            "cd cli && cargo +nightly --locked test --profile kit -- review",
            "RUST_LOG=debug X='a b' timeout -k 5 600 cargo nextest run",
            "for i in 1 2; do go test ./...; done",
            "npm test",
            "npm run test:unit -- --watch=false",
            "pnpm --filter web run e2e",
            "pnpm -F web test",
            "yarn exec jest src/a.test.ts",
            "npx --yes vitest run",
            "uv run pytest -q",
            ".venv/bin/python3.12 -I -m pytest tests",
            "python3 tests/make_fixture.py",
            "node --experimental-vm-modules --test",
            "bash tests/regress.sh --changed 2>&1 | tail -5",
            "PRI=20 bash macos/test.sh",
            "./run_tests.sh",
            "tests/run.sh",
            "./gradlew :app:testDebugUnitTest",
            "mvn -q verify",
            "make -j8 check",
            "xcodebuild -scheme A test",
            "git commit -m 'x'",
            "git -C /w -c user.name=x commit -qF -",
            "(cd a; git add . && git commit -m \"$(cat <<'EOF'\nx\nEOF\n)\")",
            "bash -lc 'cd a && cargo test'",
            "ssh box 'cd a && cargo test'",
            r#"["bash", "-lc", "cargo test"]"#,
            "# 先编\ncargo build\ncargo test",
        ] {
            assert!(does(cmd).1, "{cmd}");
        }
        for cmd in [
            "cargo build --tests",
            "cargo run --bin cca-test",
            "echo cargo test",
            "grep -rn 'cargo test' docs",
            "cat tests/regress.sh",
            "sed -n 1,20p tests/regress.sh",
            "bash -n tests/regress.sh",
            "test -d x",
            "git log --grep commit",
            "git commit --dry-run",
            "git add tests/a.sh",
            "npm run build",
            "npm install test-utils",
            "cat > run.md <<EOF\ncargo test\nEOF",
            "# cargo test",
            "ls tests/",
            "",
        ] {
            assert!(!does(cmd).1, "{cmd}");
        }
    }

    #[test]
    fn commands_that_write() {
        for cmd in [
            "sed -i '' s/a/b/ a.rs",
            "sed -E -i.bak s/a/b/ a.rs",
            "perl -0pi -e 's/a/b/' a.rs",
            "patch -p1 < a.diff",
            "git -C /w apply a.diff",
            "cat > src/a.rs <<'EOF'\nfn main() {}\nEOF",
            "cat <<EOF >> a.md\nx\nEOF",
            "echo x | tee -a /w/a.txt",
            "python3 - <<'EOF'\nimport pathlib\npathlib.Path('a').write_text('x')\nEOF",
        ] {
            assert!(does(cmd).0, "{cmd}");
        }
        for cmd in [
            "sed -n 5,10p a.rs",
            "sed --expression=s/i/j/ a.rs",
            "perl -ne 'print if /x/' a",
            "cat a.rs",
            "cat a.rs > /tmp/a.rs",
            "echo x > \"$TMPDIR/x\"",
            "cargo build 2>/dev/null > /dev/null",
            "echo x >&2",
            "python3 - <<'EOF'\nprint(1)\nEOF",
            "git status",
        ] {
            assert!(!does(cmd).0, "{cmd}");
        }
        assert_eq!(does("sed -i '' s/a/b/ a.rs && cargo test"), (true, true));
    }

    #[test]
    fn scripts_of_codex() {
        let d = |s: &str| (script(s, "/w").writes, script(s, "/w").checks);
        assert_eq!(
            d(r#"const r = await tools.exec_command({cmd: "cd a && cargo test 2>&1", workdir: "/w"}); text(r)"#),
            (false, true)
        );
        assert_eq!(d(r#"await tools.exec_command({cmd:"cat > a.py <<'EOF'\nprint(\"cargo test\")\nEOF"})"#), (true, false));
        assert_eq!(d("tools.exec_command({cmd: String.raw`git commit -m 'x'`})"), (false, true));
        assert_eq!(d("text('cargo test')"), (false, false));
        assert!(script("await tools.write_stdin({session_id:7,chars:''})", "/w").polls);
    }

    #[test]
    fn which_files_count() {
        let home = getenv("HOME").unwrap_or_default();
        for p in ["a.rs", "/w/a.rs", "/other/a.rs"] {
            assert!(in_project(p, "/w"), "{p}");
        }
        assert_eq!(in_project("~/x/a.rs", "/w"), !home.starts_with("/tmp/"), "测试机上的家目录就在 /tmp 里");
        for p in ["", "$SP/a.js", "/tmp/a.js", "/private/tmp/a.js", "/var/folders/x/a", "/dev/null"] {
            assert!(!in_project(p, "/w"), "{p}");
        }
        for p in [".claude/projects/x/memory/a.md", ".codex/a", ".gemini/a"] {
            assert!(!in_project(&path::join(&home, p), "/w") && !in_project(&format!("~/{p}"), "/w"), "{p}");
        }
        assert!(in_project("/tmp/w/.claude/a.md", "/private/tmp/w"), "会话就开在那里");
        // 经过链接打开的文件夹
        let tmp = crate::cmd::review::diff::tests::Tmp::new("linked");
        let (real, link) = (format!("{}/real", tmp.0), format!("{}/link", tmp.0));
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(in_project(&format!("{link}/w/a.rs"), &format!("{real}/w")) && !in_project(&format!("{}/a.rs", tmp.0), &real));
    }

    /// 放到后台去的，等后来的那一条才算跑完；看它跑得怎样了的，说跑完了才算
    #[test]
    fn a_run_ends_with_its_result() {
        let (check, poll) = (Does { checks: true, ..Does::default() }, Does { polls: true, ..Does::default() });
        let mut p = Pending::default();
        p.called("a", check);
        p.called("w", Does::write(true));
        assert!(!p.done("b", "ok") && !p.done("w", "ok") && p.done("a", "ok") && !p.done("a", "ok") && !p.arrived());
        for on in [
            "Command running in background with ID: b1. Output is being written to: /x",
            "Command did not complete within 120s and was moved to the background.",
            "Chunk ID: 1\nWall time: 1.0 seconds\nProcess running with session ID 7\nOutput:\n",
            "Script running with cell ID 3\nWall time 10.0 seconds\nOutput:\n",
            "Script completed\nOutput:\n{\"chunk_id\":\"1\",\"session_id\":7,\"output\":\"\"}",
        ] {
            p.called("c", check);
            assert!(!p.done("c", on) && p.arrived() && !p.arrived(), "{on}");
        }
        p.called("c", check);
        p.called("p1", poll);
        p.called("p2", poll);
        assert!(!p.done("c", "Script running with cell ID 3") && !p.done("p1", "Script running with cell ID 3"));
        assert!(p.done("p2", "Script completed\n{\"exit_code\":0,\"session_id\":7}") && !p.arrived());
        p.called("p3", poll);
        assert!(!p.done("p3", "Script completed"), "后台跑着的不是测试");
    }
}
