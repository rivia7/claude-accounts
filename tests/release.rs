//! release.sh 的最后一段（推送、打 tag、建 Release；docs/dev/release.md「最后一段」）：断网了自己再试、没做完的能接着做（--resume）、
//! 不建出第二个 Release、附件齐了才公开。在临时的仓库里真的跑仓库里的这一份 release.sh：
//! - 远程是本机的裸仓库（路径里带着 github.com/仓库.git：release.sh 核对远程的地址）。[`GIT`]、[`GH`] 是替身，照剧本（[`Lab::plan`]）断网：
//!   git 的 push、fetch、ls-remote，别的原样交给真的；gh 在一个目录里记着那个 Release，照真的 gh 2.92 回答 release.sh 用的那几条
//!   （view 的 --jq 用系统的 jq 真的算），用到别的就报错
//! - 最后三个用例从头跑（[`Lab::whole`]）：编译、单元测试、回归、界面 App、Android 的安装包换成马上就好的替身（[`STUBS`]），接辅助程序、自检、
//!   签名是真的。别的用例直接跑 --resume，附件是几个小文件（[`Lab::files`]）

use kit::harness::{self, Ctx, Module, Need};
use kit::proc::Cmd;
use kit::pty::Pty;
use kit::sandbox::{ran, Ran};
use kit::{case, crypto, fsx};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAC: &[Need] = &[Need::MacOs, Need::Bin("jq")];

pub const MODULE: Module = Module {
    name: "release",
    src: include_str!("release.rs"),
    default: true,
    tests: &[
        case!(rides_out_a_bad_network).needs(MAC),
        case!(gives_up_and_goes_on_later).needs(MAC),
        case!(ctrl_c_keeps_the_files).needs(MAC),
        case!(goes_on_from_a_half_done_draft).needs(MAC),
        case!(wrong_files_touch_nothing).needs(MAC),
        case!(main_has_other_commits).needs(MAC),
        case!(the_tag_is_taken).needs(MAC),
        case!(a_public_release_is_left_alone).needs(MAC),
        case!(betas_are_never_latest).needs(MAC),
        case!(private_releases_leave_no_tag_here).needs(MAC),
        case!(a_failed_regression_stops_it).needs(MAC),
        case!(from_the_start_to_the_end).needs(MAC),
        case!(from_the_start_again).needs(MAC),
    ],
};

/// 用例里的版本号、仓库
const V: &str = "9.8.7";
const SLUG: &str = "example/cca";
/// [`Lab::files`] 里的附件（排好序）、更新说明
const NAMES: [&str; 4] = ["cca", "cca-app.zip", "cca.sig", "install.sh"];
const NOTES: &str = "修了几处\n第二行";
/// 说好的剧本（$LAB/plan，一行 “事情 怎么了”）：这件事下一次怎么了（空的是照常），用过就划掉，带 * 的每次都这样。
/// down 没连上，什么都没做；lost 做成了，只是没等到回话；half（上传）传了一半；torn（上传）传了一半，却说传好了
const PLAN: &str = r#"
step() {
	local n how
	n=$(grep -nm1 -e "^$1 " "$LAB/plan" | cut -d: -f1)
	[ -n "$n" ] || return 0
	how=$(sed -n "$n{s/^[^ ]* //;p;}" "$LAB/plan")
	case "$how" in *'*') ;; *) sed -i '' "$n""d" "$LAB/plan" ;; esac
	printf '%s' "$how" | tr -d '*'
}
"#;
/// git：push（记成 push-main、push-tag）、fetch、ls-remote 照剧本，别的原样交给真的
const GIT: &str = r#"#!/bin/bash
. "$LAB/plan.sh"
what=""
case "$1" in
	push) case "$*" in *:refs/heads/main) what=push-main ;; *) what=push-tag ;; esac ;;
	fetch|ls-remote) what=$1 ;;
esac
[ -n "$what" ] || exec /usr/bin/git "$@"
echo "$what" >> "$LAB/calls"
how=$(step "$what")
case "$how" in
	"") exec /usr/bin/git "$@" ;;
	lost) /usr/bin/git "$@" >/dev/null 2>&1 ;;
esac
echo "fatal: unable to access 'https://github.com/$SLUG.git/': Recv failure: Connection reset by peer" >&2
exit 128
"#;
/// gh release view|create|upload|edit TAG -R 仓库 …：那个 Release 在 $LAB/releases/TAG 里：draft、prerelease、latest、title、notes 各一个文件，
/// assets/ 下是附件（没传完的另在 starter/ 下有个记号）。同一个 tag 再建一个时放进 TAG+（真的 gh 也照样建，所以 release.sh 得先看）。
/// 要记的（$LAB/calls）：view、create、upload:名字、edit
const GH: &str = r#"#!/bin/bash
. "$LAB/plan.sh"
odd() { echo "假的 gh 不认识：$*" >&2; exit 90; }
offline() { echo 'Post "https://api.github.com/graphql": net/http: TLS handshake timeout' >&2; exit 1; }
missing() { echo "release not found" >&2; exit 1; }
all="$*"
[ "$1 $4 $5" = "release -R $SLUG" ] || odd "$all"
op=$2 d="$LAB/releases/$3"; shift 5
what=$op; [ "$op" != upload ] || what="upload:$(basename "$1")"
echo "$what" >> "$LAB/calls"
how=$(step "$what")
[ "$how" != down ] || offline
case "$op" in
	view)
		[ -d "$d" ] || missing
		[ "$1 $3 $#" = "--json --jq 4" ] || odd "$all"
		for f in "$d"/assets/*; do
			[ -e "$f" ] || continue
			n=$(basename "$f") s=uploaded sum="\"sha256:$(shasum -a 256 "$f" | cut -d' ' -f1)\""
			[ ! -e "$d/starter/$n" ] || s=starter sum=null
			[ ! -e "$LAB/no-digest" ] || sum=null
			echo "{\"name\":\"$n\",\"state\":\"$s\",\"digest\":$sum,\"size\":$(($(wc -c < "$f")))}"
		done | jq -s --argjson draft "$(cat "$d/draft")" '{isDraft: $draft, assets: .}' | jq -r "$4" ;;
	create)
		[ ! -d "$d" ] || d="$d+"
		mkdir -p "$d/assets" "$d/starter"
		echo false > "$d/draft"; echo false > "$d/prerelease"; echo unset > "$d/latest"
		while [ $# -gt 0 ]; do
			case "$1" in
				--draft) echo true > "$d/draft" ;;
				--title) echo "$2" > "$d/title"; shift ;;
				--notes-file) cp "$2" "$d/notes"; shift ;;
				--generate-notes) echo "(自动生成)" > "$d/notes" ;;
				--prerelease) echo true > "$d/prerelease" ;;
				--latest=false) ;;
				*) odd "$all" ;;
			esac
			shift
		done ;;
	upload)
		[ -d "$d" ] || missing
		[ "$2 $#" = "--clobber 2" ] || odd "$all"
		n=$(basename "$1"); rm -f "$d/starter/$n"
		cp "$1" "$d/assets/$n"
		case "$how" in half|torn) echo half > "$d/assets/$n"; touch "$d/starter/$n" ;; esac ;;
	edit)
		[ -d "$d" ] || missing
		for a in "$@"; do
			case "$a" in
				--draft=false) echo false > "$d/draft" ;;
				--latest) echo true > "$d/latest" ;;
				--latest=false) echo false > "$d/latest" ;;
				--prerelease) echo true > "$d/prerelease" ;;
				--notes-file) ;;
				"$LAB"/*/notes) cp "$a" "$d/notes" ;;
				*) odd "$all" ;;
			esac
		done
		[ -n "$how" ] || echo "https://github.com/$SLUG/releases/tag/$(basename "$d")" ;;
	*) odd "$all" ;;
esac
case "$how" in ""|torn) ;; *) offline ;; esac
"#;

/// 从头跑时的替身：名字（在仓库里的相对路径，或者 bin/ 下的命令）和内容
const STUBS: &[(&str, &str)] = &[
    ("cli/musl-env.sh", ":\n"),
    ("macos/test.sh", "echo '通过 1，失败 0'\n"),
    ("tests/regress.sh", "echo '1 passed, 0 failed'\n"),
    // release --check：签得了；release：签好了
    (
        "android/box.sh",
        "[ \"$2\" != --check ] || exit 0\nmkdir -p android/build/release\necho 安装包 > android/build/release/cca-android.apk\necho 签好了\n",
    ),
    (
        "macos/build.sh",
        r#"while [ $# -gt 0 ]; do case "$1" in --version) v=$2 ;; --out) out=$2 ;; esac; shift 2; done
mkdir -p "$out/Contents/MacOS"
echo 界面 > "$out/Contents/MacOS/cca"
plutil -create xml1 "$out/Contents/Info.plist"
plutil -insert CFBundleShortVersionString -string "$v" "$out/Contents/Info.plist"
"#,
    ),
    // 这台机器的辅助程序是真的，另外三种只有一行字：file 照它说
    (
        "bin/cargo",
        r#"while [ $# -gt 0 ]; do
	[ "$1" = --target ] || { shift; continue; }
	mkdir -p "target/$2/release"
	case "$(uname -m) $2" in
		"arm64 aarch64-apple-darwin"|"x86_64 x86_64-apple-darwin") cp "$LAB/helper" "target/$2/release/cca-core" ;;
		*aarch64-apple-darwin) echo "Mach-O 64-bit executable arm64" > "target/$2/release/cca-core" ;;
		*x86_64-apple-darwin) echo "Mach-O 64-bit executable x86_64" > "target/$2/release/cca-core" ;;
		*x86_64-unknown-linux-musl) echo "ELF 64-bit LSB pie executable, x86-64, static-pie linked" > "target/$2/release/cca-core" ;;
		*) echo "ELF 64-bit LSB executable, ARM aarch64, statically linked" > "target/$2/release/cca-core" ;;
	esac
	shift 2
done
"#,
    ),
    ("bin/file", "head -n 1 \"$2\" | LC_ALL=C grep -a '^ELF \\|^Mach-O ' || exec /usr/bin/file \"$@\"\n"),
    ("bin/lipo", "echo x86_64 arm64\n"),
    // 没有 Rosetta：另一种芯片的那一份是假的，运行不了
    ("bin/arch", "exit 1\n"),
];

/// 一个临时的仓库、它的远程、替身，和“GitHub”上的样子
struct Lab {
    root: PathBuf,
    repo: PathBuf,
}

impl Lab {
    /// 仓库里只有 release.sh 和一个只写着版本号、仓库的 cca
    fn new(t: &mut Ctx) -> Lab {
        let lab = Lab::empty(t);
        lab.version(V);
        lab.commit("起头");
        lab.git(&["push", "-q", "origin", "main"]);
        lab
    }

    fn empty(t: &mut Ctx) -> Lab {
        let root = t.tmp("cca-release-test-");
        let repo = root.join("repo");
        let bin = root.join("bin");
        for dir in [&repo, &bin, &root.join("home"), &root.join("tmp"), &root.join("releases")] {
            std::fs::create_dir(dir).unwrap();
        }
        fsx::write(root.join("plan"), "");
        fsx::write(root.join("calls"), "");
        fsx::write(root.join("plan.sh"), PLAN);
        fsx::write_script(bin.join("git"), GIT);
        fsx::write_script(bin.join("gh"), GH);
        std::fs::copy(harness::repo().join("release.sh"), repo.join("release.sh")).unwrap();
        let lab = Lab { root, repo };
        lab.git(&["init", "-q", "-b", "main"]);
        lab.git(&["config", "user.name", "测试"]);
        lab.git(&["config", "user.email", "test@example.com"]);
        lab.remote("origin", SLUG);
        lab
    }

    /// 从头跑的仓库：cca、install.sh 是真的（版本号、仓库、签名的公钥换成测试的），别的是替身（[`STUBS`]）
    fn whole(t: &mut Ctx) -> Lab {
        let lab = Lab::empty(t);
        let key = lab.root.join("key");
        let mut cmd = lab.cmd("/usr/bin/ssh-keygen");
        let r = ran(cmd.args(["-q", "-t", "ed25519", "-N", "", "-C", "cca-release", "-f"]).arg(&key));
        assert_eq!(r.code, 0, "{}", r.err);
        let values = [
            ("VERSION", V.to_string()),
            ("ANDROID_APP", V.to_string()),
            ("UPDATE_REPO", format!("https://github.com/{SLUG}")),
            ("PRIVATE_REPO", format!("https://github.com/{SLUG}-private")),
            ("RELEASE_KEY", fsx::read_text(lab.root.join("key.pub")).trim().to_string()),
        ];
        for name in ["cca", "install.sh"] {
            let mut text = String::new();
            for line in fsx::read_text(harness::repo().join(name)).split_inclusive('\n') {
                match values.iter().find(|(key, _)| line.starts_with(&format!("{key}=\""))) {
                    Some((key, value)) => text += &format!("{key}=\"{value}\"\n"),
                    None => text += line,
                }
            }
            fsx::write_script(lab.repo.join(name), &text);
        }
        for (name, body) in STUBS {
            let dir = if name.starts_with("bin/") { &lab.root } else { &lab.repo };
            fsx::write_script(dir.join(name), &format!("#!/bin/bash\n{body}"));
        }
        std::fs::copy(harness::helper(), lab.root.join("helper")).unwrap();
        let note = format!("ReleaseNote(version: \"{V}\", title: \"\")\n");
        fsx::write(lab.repo.join("macos/Sources/CcaKit/Model/WhatsNew.swift"), note);
        fsx::write(lab.repo.join(".gitignore"), "cli/target/\nandroid/build/\n");
        lab
    }

    /// 加一个远程：本机的裸仓库
    fn remote(&self, name: &str, slug: &str) {
        let bare = self.root.join("github.com").join(format!("{slug}.git"));
        std::fs::create_dir_all(&bare).unwrap();
        let bare = bare.to_str().unwrap();
        self.git(&["init", "-q", "--bare", "-b", "main", bare]);
        self.git(&["remote", "add", name, bare]);
    }

    fn version(&self, v: &str) {
        let repos = format!("UPDATE_REPO=\"https://github.com/{SLUG}\"\nPRIVATE_REPO=\"https://github.com/{SLUG}-private\"\n");
        fsx::write(self.repo.join("cca"), format!("VERSION=\"{v}\"\n{repos}"));
    }

    /// 在仓库里跑真的 git（不经替身），给它说的话
    fn git(&self, args: &[&str]) -> String {
        let mut cmd = self.cmd("/usr/bin/git");
        let r = ran(cmd.args(args));
        assert_eq!(r.code, 0, "git {args:?}：{}", r.err);
        r.out.trim().to_string()
    }

    fn commit(&self, what: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", what]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// 远程上这个 ref（refs/heads/main、refs/tags/v9.8.7）是什么：tag 的是 tag 对象，加上 ^{} 的是它打在哪个提交上；没有是空的
    fn there(&self, remote: &str, name: &str) -> String {
        self.git(&["ls-remote", remote, name]).split_whitespace().next().unwrap_or("").to_string()
    }

    /// 本地的 tag（v 加版本号）
    fn tags(&self) -> String {
        self.git(&["tag", "--list", "v*"])
    }

    fn cmd(&self, prog: &str) -> Cmd {
        let mut cmd = Cmd::new(prog);
        let path = format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", self.root.join("bin").display());
        cmd.cwd(&self.repo).timeout(Duration::from_secs(120)).env("PATH", path).env("LANG", "en_US.UTF-8");
        cmd.env("HOME", self.root.join("home")).env("TMPDIR", self.root.join("tmp")).env("LAB", &self.root).env("SLUG", SLUG);
        cmd.env("GIT_CONFIG_NOSYSTEM", "1").env("CCA_RETRY_WAIT", "0").env("CCA_RELEASE_KEY", self.root.join("key"));
        cmd
    }

    /// 跑一行命令（像用户在仓库里敲的那样）
    fn sh(&self, line: &str) -> Ran {
        fsx::write(self.root.join("calls"), ""); // 每一次重新数
        ran(self.cmd("/bin/bash").args(["-c", line]))
    }

    fn resume(&self, dir: &Path) -> Ran {
        self.sh(&format!("./release.sh --resume {}", dir.display()))
    }

    fn plan(&self, lines: &[&str]) {
        fsx::write(self.root.join("plan"), lines.iter().map(|l| format!("{l}\n")).collect::<String>());
    }

    /// 剧本里还没出的事
    fn left(&self) -> String {
        fsx::read_text(self.root.join("plan"))
    }

    /// 上一次跑 release.sh 时连 GitHub 做了几次 what（push-main、push-tag、fetch、ls-remote、view、create、upload:名字、edit）
    fn count(&self, what: &str) -> usize {
        fsx::read_text(self.root.join("calls")).lines().filter(|l| *l == what).count()
    }

    /// 上一次跑 release.sh 时各个附件传了几次（照 [`NAMES`] 的先后）
    fn uploads(&self) -> [usize; 4] {
        NAMES.map(|name| self.count(&format!("upload:{name}")))
    }

    /// “GitHub”上的 Release，一个一个的 tag
    fn releases(&self) -> Vec<String> {
        names(&self.root.join("releases"))
    }

    /// 没发完时留下的那种目录：几个小文件当附件，tag 打在现在的提交上
    fn files(&self, v: &str) -> PathBuf {
        let dir = self.root.join("tmp").join("cca-release.made");
        std::fs::create_dir(&dir).unwrap();
        let mut sums = String::new();
        for name in NAMES {
            let body = if name == "cca" { format!("#!/bin/bash\nVERSION=\"{v}\"\n") } else { format!("{name} 的内容\n") };
            fsx::write(dir.join(name), &body);
            sums += &format!("{}  {name}\n", crypto::sha256_hex(body.as_bytes()));
        }
        fsx::write(dir.join("sums"), sums);
        fsx::write(dir.join("notes"), NOTES);
        fsx::write(dir.join("tag"), self.tag_object(v, "测试"));
        dir
    }

    /// 写好一个 v 的 tag 对象（在现在的提交上，打它的人叫 who）；本地没有这个 tag
    fn tag_object(&self, v: &str, who: &str) -> String {
        let head = self.git(&["rev-parse", "HEAD"]);
        let text = format!("object {head}\ntype commit\ntag v{v}\ntagger {who} <test@example.com> 1 +0000\n\nv{v}\n");
        let r = ran(self.cmd("/usr/bin/git").arg("mktag").input(text));
        assert_eq!(r.code, 0, "git mktag：{}", r.err);
        r.out.trim().to_string()
    }

    /// “GitHub”上放 Release v 的目录（GH 的说明）
    fn release(&self, v: &str) -> PathBuf {
        self.root.join("releases").join(format!("v{v}"))
    }

    /// “GitHub”上已经有的 Release v：附件照 (名字, 内容, 传完了没有)
    fn put_release(&self, v: &str, draft: bool, files: &[(&str, &[u8], bool)]) {
        let d = self.release(v);
        for (name, text) in
            [("draft", draft.to_string()), ("latest", "true".into()), ("title", format!("v{v}")), ("notes", "改之前的".into())]
        {
            fsx::write(d.join(name), text);
        }
        for sub in ["assets", "starter"] {
            std::fs::create_dir(d.join(sub)).unwrap();
        }
        for (name, body, whole) in files {
            fsx::write(d.join("assets").join(name), body);
            if !whole {
                fsx::write(d.join("starter").join(name), "");
            }
        }
    }

    /// 发好了：“GitHub”上只有这一个 Release，公开了，附件正好是这几个、内容一样、没有没传完的
    fn published(&self, v: &str, latest: bool, files: &[(String, Vec<u8>)]) {
        assert_eq!(self.releases(), [format!("v{v}")]);
        let d = self.release(v);
        let say = |name: &str| fsx::read_text(d.join(name)).trim().to_string();
        assert_eq!([say("draft"), say("latest"), say("title")], ["false", &latest.to_string(), &format!("v{v}")]);
        assert_eq!(names(&d.join("starter")), [""; 0], "有没传完的附件");
        let want: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names(&d.join("assets")), want);
        for (name, body) in files {
            assert!(fsx::read(d.join("assets").join(name)) == *body, "GitHub 上的 {name} 和做好的不一样");
        }
    }
}

/// 目录里的名字，排好序
fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    out.sort();
    out
}

/// sums 里列的附件的名字和内容，排好序
fn assets(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let sums = fsx::read_text(dir.join("sums"));
    let mut out: Vec<_> = sums
        .lines()
        .map(|l| l.split_whitespace().last().unwrap().to_string())
        .map(|n| (n.clone(), fsx::read(dir.join(n))))
        .collect();
    out.sort();
    out
}

/// 没发完时说的接着发的命令，和里面的目录
fn hint(r: &Ran) -> (String, PathBuf) {
    let line = r.err.lines().last().unwrap_or("");
    let (_, cmd) = line.split_once("接着发（不用从头编、跑回归）：").unwrap_or_else(|| panic!("没说怎么接着发：{}", r.err));
    let dir = PathBuf::from(cmd.rsplit(' ').next().unwrap());
    assert!(line.contains(&format!("附件留在 {}", dir.display())), "{line}");
    (cmd.to_string(), dir)
}

/// 没连上、做成了却没等到回话、传了一半：每一步自己再试，做好了的不做第二遍
fn rides_out_a_bad_network(t: &mut Ctx) {
    let lab = Lab::new(t);
    let rev = lab.commit("要发的");
    let dir = lab.files(V);
    let (want, tag) = (assets(&dir), fsx::read_text(dir.join("tag")));
    lab.plan(&[
        "push-main down",
        "fetch down",
        "push-main lost",
        "push-tag down",
        "ls-remote down",
        "push-tag lost",
        "view down",
        "create down",
        "create lost",
        "upload:cca-app.zip half",
        "upload:cca.sig down",
        "upload:install.sh lost",
        "edit down",
        "edit lost",
    ]);
    let r = lab.resume(&dir);
    assert_eq!((r.code, lab.left().as_str()), (0, ""), "{}", r.err);
    assert!(r.out.ends_with(&format!("✓ 已发布 v{V}\n")), "{}", r.out);
    lab.published(V, true, &want);
    assert_eq!(fsx::read_text(lab.release(V).join("notes")), NOTES);
    assert_eq!((lab.count("create"), lab.uploads(), lab.count("edit")), (2, [1, 2, 2, 1], 3));
    assert_eq!(lab.there("origin", "refs/heads/main"), rev);
    assert_eq!(lab.there("origin", &format!("refs/tags/v{V}")), tag);
    assert_eq!(lab.git(&["rev-parse", &format!("refs/tags/v{V}")]), tag, "本地的 tag 和 GitHub 上的是同一个");
    assert!(!dir.exists(), "发完了，附件的目录要删掉");
}

/// 一直连不上：试 6 次停下，附件留着，说接着发的命令；照着跑就从没成的那一步接着做，发的还是编附件的那个提交
fn gives_up_and_goes_on_later(t: &mut Ctx) {
    let lab = Lab::new(t);
    let rev = lab.commit("要发的");
    let dir = lab.files(V);
    let want = assets(&dir);
    lab.plan(&["push-main down*", "fetch down*"]);
    let r = lab.resume(&dir);
    assert_eq!((r.code, lab.count("push-main"), lab.count("push-tag")), (1, 6, 0), "{}", r.err);
    assert!(r.err.contains("✗ 没成：推送 main\n"), "{}", r.err);
    assert_eq!(hint(&r), (format!("./release.sh --resume {}", dir.display()), dir.clone()));
    assert_eq!(lab.tags(), "", "没推上去的 tag 本地不留");

    lab.commit("这期间又提交的");
    lab.plan(&["create down*"]);
    let r = lab.sh(&hint(&r).0);
    assert_eq!((r.code, lab.count("create")), (1, 6), "{}", r.err);
    assert!(r.err.contains("✗ 没成：建 Release 的草稿\n") && lab.releases().is_empty(), "{}", r.err);
    assert_eq!(lab.there("origin", "refs/heads/main"), rev);

    // 附件没齐：不公开
    lab.plan(&["upload:cca.sig torn"]);
    let r = lab.sh(&hint(&r).0);
    assert_eq!((r.code, lab.count("edit")), (1, 0), "{}", r.err);
    assert!(r.err.contains("✗ 没成：核对附件\n"), "{}", r.err);

    let r = lab.sh(&hint(&r).0);
    assert_eq!((r.code, lab.uploads()), (0, [0, 0, 1, 0]), "{}", r.err);
    lab.published(V, true, &want);
    assert!(!dir.exists());
}

/// 等着再试的时候按 Ctrl-C：附件一样留着，说接着发的命令
fn ctrl_c_keeps_the_files(t: &mut Ctx) {
    let lab = Lab::new(t);
    lab.commit("要发的");
    let dir = lab.files(V);
    lab.plan(&["create down*"]);
    let limit = Duration::from_secs(30);
    let mut pty = Pty::open(24, 80).unwrap();
    let mut cmd = lab.cmd("/bin/bash");
    let mut child = pty.spawn(cmd.args(["./release.sh", "--resume"]).arg(&dir).env("CCA_RETRY_WAIT", "60")).unwrap();
    pty.expect("60 秒后再试", limit);
    pty.send("\x03").unwrap();
    let exit = pty.wait(&mut child, limit).unwrap();
    let said = String::from_utf8_lossy(&pty.out).into_owned();
    assert!(!exit.success() && said.ends_with(&format!("./release.sh --resume {}\r\n", dir.display())), "{said}");
    assert_eq!((names(&dir).len(), lab.count("create")), (NAMES.len() + 3, 1), "{said}");
}

/// 草稿里已经有一些附件：传好了的不动，传了一半的、内容不对的换掉，缺的补上，更新说明照这一次的。GitHub 没给摘要时照大小认
fn goes_on_from_a_half_done_draft(t: &mut Ctx) {
    for digest in [true, false] {
        t.sub(format!("摘要 {digest}"), |t| {
            let lab = Lab::new(t);
            lab.commit("要发的");
            let dir = lab.files(V);
            let want = assets(&dir);
            if !digest {
                fsx::write(lab.root.join("no-digest"), "");
            }
            let (cca, zip) = (&want[0].1[..], &want[1].1[..]);
            lab.put_release(V, true, &[("cca", cca, true), ("cca-app.zip", zip, false), ("cca.sig", b"old", true)]);
            let r = lab.resume(&dir);
            assert_eq!((r.code, lab.count("create"), lab.uploads()), (0, 0, [0, 1, 1, 1]), "{}", r.err);
            lab.published(V, true, &want);
            assert_eq!(fsx::read_text(lab.release(V).join("notes")), NOTES);
        });
    }
}

/// --resume 给的目录不对：说清楚，GitHub 上什么都不动，目录也不删（可能是用户自己的）
fn wrong_files_touch_nothing(t: &mut Ctx) {
    let lab = Lab::new(t);
    lab.commit("要发的");
    let dir = lab.files(V);
    let refused = |line: &str, why: &str| {
        let r = lab.sh(line);
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{line}：{}", r.err);
        assert!(r.err.contains(why), "{line}：{}", r.err);
        assert_eq!(fsx::read_text(lab.root.join("calls")), "", "{line}：不该连 GitHub");
    };
    let again = format!("./release.sh --resume {}", dir.display());
    refused("./release.sh --resume", "用法：");
    refused("./release.sh --resume 没有这个目录", "用法：");
    refused("./release.sh --resmue x", "不认识的参数：--resmue");
    let mine = lab.root.join("mine");
    fsx::write(mine.join("cca"), "别的东西\n");
    refused(&format!("./release.sh --resume {}", mine.display()), "没有上次没发完的附件");
    // 附件改过、少了一个
    let sig = fsx::read(dir.join("cca.sig"));
    fsx::write(dir.join("cca.sig"), "改过\n");
    refused(&again, "和做好时不一样");
    std::fs::remove_file(dir.join("cca.sig")).unwrap();
    refused(&again, "和做好时不一样");
    fsx::write(dir.join("cca.sig"), sig);
    // 在别的检出里做的：这里没有那个 tag 对象
    let tag = fsx::read(dir.join("tag"));
    fsx::write(dir.join("tag"), "1".repeat(40));
    refused(&again, "不是在这份检出里做的");
    fsx::write(dir.join("tag"), tag);
    // 这份检出已经是下一版了
    lab.version("9.8.8");
    refused(&again, "不是 v9.8.8");
    assert_eq!((names(&mine).len(), names(&dir).len()), (1, NAMES.len() + 3), "目录里的东西都还在");
    // 都对的时候发得出去（上面拒绝的是那一处不对，不是别的）
    lab.version(V);
    let r = lab.resume(&dir);
    assert_eq!(r.code, 0, "{}", r.err);
}

/// 这期间别人往 main 推了新的：不重试、不打 tag，说要合并；合并、推上去以后接着发，tag 打在编附件的那个提交上
fn main_has_other_commits(t: &mut Ctx) {
    let lab = Lab::new(t);
    lab.git(&["checkout", "-q", "-b", "other"]);
    lab.commit("别人的");
    lab.git(&["push", "-q", "origin", "other:main"]);
    lab.git(&["checkout", "-q", "main"]);
    let rev = lab.commit("要发的");
    let dir = lab.files(V);
    let r = lab.resume(&dir);
    assert_eq!((r.code, lab.count("push-main"), lab.count("push-tag")), (1, 1, 0), "{}", r.err);
    assert!(r.err.contains("main 上有这里没有的提交"), "{}", r.err);

    lab.git(&["merge", "-q", "--no-edit", "other"]);
    lab.git(&["push", "-q", "origin", "main"]);
    let merged = lab.git(&["rev-parse", "HEAD"]);
    let r = lab.sh(&hint(&r).0);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(lab.there("origin", "refs/heads/main"), merged);
    assert_eq!(lab.there("origin", &format!("refs/tags/v{V}^{{}}")), rev);
}

/// GitHub 上已经有这个 tag。是别的提交：停下，这些附件用不上了；就是这个提交（上次从头跑的那一遍推的）：用它
fn the_tag_is_taken(t: &mut Ctx) {
    let lab = Lab::new(t);
    let name = format!("refs/tags/v{V}");
    let old = lab.tag_object(V, "测试");
    lab.git(&["push", "-q", "origin", &format!("{old}:{name}")]);
    lab.commit("要发的");
    let dir = lab.files(V);
    let r = lab.resume(&dir);
    assert_eq!((r.code, lab.count("push-tag"), lab.count("create")), (1, 1, 0), "{}", r.err);
    assert!(r.err.contains(&format!("已经有 v{V}，是别的提交")) && !r.err.contains("接着发"), "{}", r.err);
    assert_eq!((dir.exists(), lab.tags().as_str()), (false, ""));

    let last = lab.tag_object(V, "上次");
    lab.git(&["push", "-q", "--force", "origin", &format!("{last}:{name}")]);
    let r = lab.resume(&lab.files(V));
    assert_eq!((r.code, lab.count("push-tag")), (0, 1), "{}", r.err);
    assert_eq!((lab.there("origin", &name), lab.git(&["rev-parse", &name])), (last.clone(), last));
}

/// 已经公开了的不再动：附件都对就算发完了（上次只是没等到回话），不对就停下
fn a_public_release_is_left_alone(t: &mut Ctx) {
    let lab = Lab::new(t);
    lab.commit("要发的");
    let dir = lab.files(V);
    let want = assets(&dir);
    lab.plan(&["edit lost*"]);
    let r = lab.resume(&dir);
    assert_eq!((r.code, lab.count("edit")), (1, 6), "{}", r.err);
    lab.plan(&[]);
    let r = lab.sh(&hint(&r).0);
    assert_eq!((r.code, lab.uploads(), lab.count("edit")), (0, [0; 4], 0), "{}", r.err);
    lab.published(V, true, &want);

    fsx::write(lab.release(V).join("assets/cca.sig"), "别的\n");
    let dir = lab.files(V);
    let r = lab.resume(&dir);
    assert_eq!((r.code, lab.uploads(), lab.count("edit")), (1, [0; 4], 0), "{}", r.err);
    assert!(r.err.contains("早就公开了，附件和这里的不一样") && !r.err.contains("--resume"), "{}", r.err);
    assert!(dir.exists(), "留着给人看是哪个不一样");
}

/// 测试版：pre-release，不设为 Latest
fn betas_are_never_latest(t: &mut Ctx) {
    let lab = Lab::new(t);
    let v = format!("{V}-beta.2");
    lab.version(&v);
    lab.commit("要发的");
    let dir = lab.files(&v);
    let want = assets(&dir);
    let r = lab.resume(&dir);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.ends_with(&format!("✓ 已发布测试版 v{v}（手动装：cca update {v}）\n")), "{}", r.out);
    lab.published(&v, false, &want);
    assert_eq!(fsx::read_text(lab.release(&v).join("prerelease")).trim(), "true");
}

/// 私有版：推到、发到私有仓库，公开仓库不碰，本地什么时候都没有这个 tag；接着发的命令带着编号和远程的名字
fn private_releases_leave_no_tag_here(t: &mut Ctx) {
    let lab = Lab::new(t);
    lab.remote("mine", &format!("{SLUG}-private"));
    fsx::write(lab.repo.join("docs/dev/private.md"), "私有的\n");
    let rev = lab.commit("要发的");
    let (v, name) = (format!("{V}.3"), format!("refs/tags/v{V}.3"));
    let dir = lab.files(&v);
    let want = assets(&dir);
    let env = format!("SLUG={SLUG}-private; export SLUG");
    let first = format!("CCA_RELEASE_PRIVATE=3 CCA_RELEASE_REMOTE=mine ./release.sh --resume {}", dir.display());
    lab.plan(&["push-tag lost", "create down*"]);
    let r = lab.sh(&format!("{env}; {first}"));
    assert_eq!((r.code, hint(&r).0, lab.tags().as_str()), (1, first.clone(), ""), "{}", r.err);

    lab.plan(&[]);
    let r = lab.sh(&format!("{env}; {first}"));
    assert_eq!((r.code, lab.tags().as_str()), (0, ""), "{}", r.err);
    assert!(r.out.ends_with(&format!("✓ 已发布私有版 v{v}（私有仓库 {SLUG}-private；换过去：cca update private）\n")), "{}", r.out);
    lab.published(&v, true, &want);
    assert_eq!((lab.there("mine", "refs/heads/main"), lab.there("mine", &format!("{name}^{{}}"))), (rev.clone(), rev.clone()));
    assert_ne!(lab.there("origin", "refs/heads/main"), rev);
    assert_eq!(lab.there("origin", &name), "");
}

/// 回归有没过的（它的退出码是 1）：说出是哪几条（在哪一节）、它们自己说了什么，过了的不说；停下，什么都没发。
/// 没跑起来的（编不出来）没有哪一条没过：最后几行都打出来
fn a_failed_regression_stops_it(t: &mut Ctx) {
    let lab = Lab::whole(t);
    let failed = r#"echo '== 3c  4 秒（1/2，4 秒了）'
echo 'PASS  甲'
echo 'FAIL  乙   [grep -q x]'
[ -z "$DEBUG_OUT" ] || printf '      | 第一行\n      ✗ grep -q x\n'
echo 'PASS  丙'
echo '      别的'
echo '== unit  16 秒（2/2，20 秒了）'
echo 'FAIL  丁   [suite_ok ding]'
printf '没过的 2 条：\n  [3c] FAIL  乙   [grep -q x]\n  [unit] FAIL  丁   [suite_ok ding]\n'
echo '---- 12 passed, 2 failed'
exit 1
"#;
    let said = "[3c] FAIL  乙   [grep -q x]\n      | 第一行\n      ✗ grep -q x\n[unit] FAIL  丁   [suite_ok ding]\n\
                ✗ 回归测试没通过：---- 12 passed, 2 failed\n";
    let broken = "echo 'error: 少了一个分号' >&2\necho 编不出来 >&2\nexit 1\n";
    for (script, want) in [(failed, said), (broken, "error: 少了一个分号\n✗ 回归测试没通过：编不出来\n")] {
        fsx::write(lab.repo.join("tests/regress.sh"), script);
        lab.commit("要发的");
        let r = lab.sh(&format!("./release.sh '{NOTES}'"));
        assert_eq!((r.code, r.err.as_str()), (1, want), "{}", r.out);
    }
    assert_eq!((lab.releases(), lab.tags().as_str()), (Vec::new(), ""));
}

/// 从头跑：七个附件都带上；最后一段没做完时留下的目录接得上，tag 上打的是头一次跑时的名字；发完了再跑说已经发布过
fn from_the_start_to_the_end(t: &mut Ctx) {
    let lab = Lab::whole(t);
    let rev = lab.commit("要发的");
    lab.plan(&["push-tag down*"]);
    let r = lab.sh(&format!("GIT_COMMITTER_NAME=发布的人 ./release.sh '{NOTES}'"));
    assert_eq!((r.code, lab.count("push-tag"), lab.tags().as_str()), (1, 6, ""), "{}{}", r.out, r.err);
    let (cmd, dir) = hint(&r);
    let want = assets(&dir);
    let all: Vec<&str> = want.iter().map(|(n, _)| n.as_str()).collect();
    let seven = ["cca", "cca-android.apk", "cca-app.zip", "cca-app.zip.sig", "cca-hub-install.sh", "cca.sig", "install.sh"];
    assert_eq!((all, names(&lab.root.join("tmp")).len()), (seven.to_vec(), 1));

    lab.plan(&[]);
    let r = lab.sh(&cmd);
    assert_eq!(r.code, 0, "{}", r.err);
    lab.published(V, true, &want);
    assert_eq!(fsx::read_text(lab.release(V).join("notes")), NOTES);
    let (name, commit) = (format!("refs/tags/v{V}"), format!("refs/tags/v{V}^{{}}"));
    assert_eq!(lab.there("origin", &commit), rev);
    let tag = lab.git(&["cat-file", "-p", &name]);
    assert!(
        tag.contains(&format!("\ntag v{V}\ntagger 发布的人 <test@example.com> ")) && tag.ends_with(&format!("\n\nv{V}")),
        "{tag}"
    );
    assert_eq!(names(&lab.root.join("tmp")), [""; 0], "临时的目录都删掉了");

    let r = lab.sh("./release.sh");
    assert_eq!((r.code, r.err), (1, format!("✗ v{V} 已经发布过，先改 VERSION\n")));
}

/// 没做完、附件也没留下来：再从头跑一遍就接着发（tag 已经推上去、Release 还没公开）。连不上 GitHub、不知道发完了没有时不开始
fn from_the_start_again(t: &mut Ctx) {
    let lab = Lab::whole(t);
    lab.remote("private", &format!("{SLUG}-private"));
    fsx::write(lab.repo.join("docs/dev/private.md"), "私有的\n");
    lab.commit("要发的");
    let run = format!("SLUG={SLUG}-private CCA_RELEASE_PRIVATE=1 ./release.sh");
    let v = format!("{V}.1");
    lab.plan(&["create lost", "upload:cca down*"]);
    let r = lab.sh(&run);
    assert_eq!((r.code, lab.count("upload:cca")), (1, 6), "{}{}", r.out, r.err);
    std::fs::remove_dir_all(hint(&r).1).unwrap();

    lab.plan(&["view down"]);
    let r = lab.sh(&run);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    assert!(r.err.contains("不知道发完了没有"), "{}", r.err);

    // 又提交了别的再跑：这个号已经打在上次那个提交上了
    let used = (1, format!("✗ 私有仓库里已经有 v{v}：换一个编号\n"));
    lab.commit("又改了");
    lab.plan(&[]);
    let r = lab.sh(&run);
    assert_eq!((r.code, r.err), used);
    lab.git(&["reset", "-q", "--hard", "HEAD~1"]);

    let r = lab.sh(&run);
    assert_eq!((r.code, lab.count("create")), (0, 0), "{}{}", r.out, r.err);
    let d = lab.release(&v);
    assert_eq!(
        (lab.releases(), names(&d.join("assets"))),
        (vec![format!("v{v}")], ["cca", "cca-app.zip", "cca-app.zip.sig", "cca.sig"].map(String::from).to_vec())
    );
    assert_eq!(fsx::read_text(d.join("draft")).trim(), "false");
    let cca = String::from_utf8_lossy(&fsx::read(d.join("assets/cca"))).into_owned();
    assert!(cca.contains(&format!("\nVERSION=\"{v}\"\n")), "发出去的 cca 带着编号");

    let r = lab.sh(&run);
    assert_eq!((r.code, r.err), used);
}
