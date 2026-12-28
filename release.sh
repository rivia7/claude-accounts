#!/bin/bash
# 发布当前提交（版本号取自 cca 里的 VERSION）：编辅助程序 → 跑 App 的单元测试 → 跑回归 → 把辅助程序接到 cca 后面 → 签名 → 编译界面 App
# → 打 tag → 推送 → 创建 GitHub Release
# （附件：cca（接着四种机器的辅助程序）、cca.sig、一键安装脚本 install.sh、界面 App cca-app.zip 和它的签名 cca-app.zip.sig、
#  Team 的同步服务器的一键安装脚本 cca-hub-install.sh、Android 上的 App cca-android.apk）
# Android 的安装包在测试机上编、签（bash android/box.sh release：测试机的地址、签名钥匙见 docs/dev/android.md「签名和发布」），
# 和回归一起在后台跑；测试机连不上、钥匙不对就不发
# 要装 Rust（rustup）和四个目标：rustup target add aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-musl aarch64-unknown-linux-musl
# 用法：./release.sh ["更新说明"]；签名私钥默认 ~/.ssh/cca_release_ed25519（可用 CCA_RELEASE_KEY 指定）
#       ./release.sh --resume 目录：接着做没做完的最后一段（推送、打 tag、建 Release）。这一段要连 GitHub，没成的自己隔一会儿再试；试完了
#       还没成，附件留在临时目录里、退出时说这条命令，不用从头编、跑回归（docs/dev/release.md「最后一段」）
# VERSION 是 X.Y.Z-beta.N 时发成测试版（GitHub 的 pre-release，不设为 Latest）：自动更新和一键安装都不会装它，
# 只能 cca update X.Y.Z-beta.N 或 install.sh 指定版本手动装
# 私有版（docs/dev/release.md「私有版」）：在私有仓库的检出里 CCA_RELEASE_PRIVATE=编号 ./release.sh ["更新说明"]，发 VERSION 加上这一段
# 编号的版本（3.8.13 → 3.8.13.1，3.8.14-beta.1 → 3.8.14-beta.1.1）。仓库里的 VERSION、WhatsNew 不改（私有仓库的 main 自动并进公开仓库的
# 提交，改了它们每次都在同一行起冲突）：发出去的 cca、App 是加了编号的版本号。推到私有仓库的远程（CCA_RELEASE_REMOTE，默认 private）
# 的 main，发布建在私有仓库（cca 的 PRIVATE_REPO）里，只发 cca、cca.sig、cca-app.zip、cca-app.zip.sig（一键安装、Team 的服务器的
# 安装脚本只从公开仓库发：私有版是装好以后 cca update private 换过去的）
set -euo pipefail
fail() { echo "✗ $*" >&2; exit 1; }
resume=""
case "${1:-}" in
	--resume)
		[ -d "${2:-}" ] || fail "用法：./release.sh --resume 目录（上次没做完时说的那个）"
		resume=$(cd "$2" && pwd) ;;
	--*) fail "不认识的参数：${1}（用法在 release.sh 开头）" ;;
esac
cd "$(dirname "$0")"
KEY="${CCA_RELEASE_KEY:-$HOME/.ssh/cca_release_ed25519}"

out="" chk="" apk_pid="" keep=""   # 放附件的目录、自检用的目录、在后台签 Android 安装包的进程；keep：附件留着，这时说的话
leave() {   # 退出时：临时的都删掉；附件做好了、没发完的留着
	[ -z "$apk_pid" ] || kill "$apk_pid" 2>/dev/null || true
	[ -z "$chk" ] || rm -rf "$chk"
	if [ -n "$keep" ]; then echo "  附件留在 ${out}。${keep}" >&2
	elif [ -n "$out" ]; then rm -rf "$out"; fi
}
trap leave EXIT

# ---- 最后一段：推 main、推 tag、建 Release（publish）----
# 都要连 GitHub，网络断一下就会没成。所以每一步都能重来：先看 GitHub 上做到哪了，只做没做的；没成隔一会儿再试（again）
again() {   # again 说明 命令…：没成隔 20 秒再试，最多 6 次，还没成就停下。命令的退出码 2 是再试也没用：照原样返回，由调用的说为什么
	local what="$1" i rc; shift
	for i in 1 2 3 4 5 6; do
		[ "$i" = 1 ] || { echo "  没成：${what}。${CCA_RETRY_WAIT:-20} 秒后再试（第 ${i} 次，最多 6 次）" >&2; sleep "${CCA_RETRY_WAIT:-20}"; }
		rc=0; "$@" || rc=$?
		case $rc in 0|2) return $rc ;; esac
	done
	fail "没成：${what}"
}
push_main() {   # 要发的提交推到 main。2：main 上有这里没有的提交
	git push "$remote" "$rev:refs/heads/main" && return 0
	git fetch -q --no-tags "$remote" refs/heads/main || return 1
	git merge-base --is-ancestor "$rev" FETCH_HEAD && return 0   # 已经在上面了：上次推的，后来又有人推了新的
	git merge-base --is-ancestor FETCH_HEAD "$rev" || return 2
	return 1
}
tag_there() { git ls-remote "$remote" "refs/tags/v$v" "refs/tags/v$v^{}" | tail -n 1 | cut -f1; }   # GitHub 上的 v$v 是哪个提交（没有就是空的）
push_tag() {   # 推 tag（$tag 是做好附件时写好的对象，不经本地的 tag）。2：GitHub 上已经有这个 tag，是别的提交
	local at
	if git push "$remote" "$tag:refs/tags/v$v"; then
		# 私有版的本地不留：公开仓库的检出和这一份常常共用一个 .git，留着的话一句 git push --tags origin 就把它和私有的提交推到公开仓库
		[ -n "$priv" ] || git update-ref "refs/tags/v$v" "$tag"
		return 0
	fi
	at=$(tag_there) || return 1
	[ "$at" = "$rev" ] || { [ -z "$at" ] || return 2; return 1; }
	[ -n "$priv" ] || git fetch -q --no-tags "$remote" "+refs/tags/v$v:refs/tags/v$v" || true   # 推上去了、没等到回话，或者是上次从头跑的那一遍推的
}
rel() { local op="$1"; shift; gh release "$op" "v$v" "${gh_repo[@]}" "$@" </dev/null; }   # rel view|create|upload|edit [参数…]：GitHub 上的 v$v
rel_state() {   # none（没有）、draft（草稿）、public（公开了）。连不上时返回 1：不能当成没有，会建出第二个
	local r
	r=$(rel view --json isDraft --jq 'if .isDraft then "draft" else "public" end' 2>&1) || true
	case "$r" in
		draft|public) echo "$r" ;;
		"release not found") echo none ;;
		*) echo "$r" >&2; return 1 ;;
	esac
}
put_draft() {   # 没有 v$v 才建，先建成草稿：附件齐了才公开，中途断了也没有人会装到缺附件的版本。st 是它现在的样子（rel_state）
	st=$(rel_state) || return 1
	[ "$st" = none ] || return 0
	rel create --draft --title "v$v" "${notes[@]}" ${pre[@]+"${pre[@]}"} >/dev/null
}
uploaded() {   # 传好了的附件，一行一个：摘要（GitHub 没给的是大小） 名字
	rel view --json assets --jq '.assets[] | select(.state == "uploaded") | "\(.digest // .size) \(.name)"'
}
same() { grep -qxF -e "sha256:$2 $1" -e "$(($(wc -c < "$out/$1"))) $1" <<<"$3"; }   # same 名字 SHA-256 清单：清单（uploaded）里有它，和这里的一样
put_asset() {   # put_asset 名字 SHA-256：传一个附件；传好了的不再传，没传完的、不一样的换掉
	local list
	list=$(uploaded) && same "$1" "$2" "$list" && return 0
	rel upload "$out/$1" --clobber
}
assets_ok() {   # GitHub 上的附件一个不缺，都和这里的一样。对不上时：草稿的再看看（刚传的可能还没列出来），已经公开了的返回 2
	local list sum name
	list=$(uploaded) || return 1
	while read -r sum name; do
		same "$name" "$sum" "$list" || { [ "$st" != public ] || return 2; return 1; }
	done < "$out/sums"
}
publish() {   # 把 $out 里做好的附件发出去。里面另有：tag（v$v 的 tag 对象）、notes（更新说明，空的让 GitHub 自己生成）、sums（各个附件的 SHA-256）
	local tag rev st="" sum name
	tag=$(cat "$out/tag") rev=$(git rev-parse "$(cat "$out/tag")^{commit}")   # rev：编它们的提交
	local -a notes=(--generate-notes) show=(--latest)
	[ ${#pre[@]} -eq 0 ] || show=("${pre[@]}")
	if [ -s "$out/notes" ]; then   # 公开时再写一遍：草稿是上次从头跑时建的，里面的可能是改之前的
		notes=(--notes-file "$out/notes"); show+=("${notes[@]}")
	fi
	keep="接着发（不用从头编、跑回归）：${priv:+CCA_RELEASE_PRIVATE=$priv }${CCA_RELEASE_REMOTE:+CCA_RELEASE_REMOTE=$CCA_RELEASE_REMOTE }./release.sh --resume $out"
	echo "• 推送、打 tag、建 Release…"
	again "推送 main" push_main ||
		fail "${remote} 的 main 上有这里没有的提交：先合并进来推上去（合并，别变基：附件是照 ${rev:0:8} 编的），再接着发"
	again "推送 tag v$v" push_tag || { keep=""; fail "${remote} 上已经有 v${v}，是别的提交：换个版本号，从头再跑"; }
	again "建 Release 的草稿" put_draft
	if [ "$st" != public ]; then
		while read -r sum name <&4; do again "传 ${name}" put_asset "$name" "$sum"; done 4< "$out/sums"
	fi
	again "核对附件" assets_ok || { keep="用不着了就删掉它"; fail "GitHub 上的 v$v 早就公开了，附件和这里的不一样：没有动它"; }
	[ "$st" = public ] || again "公开 Release" rel edit --draft=false "${show[@]}"
	keep=""
	if [ -n "$priv" ]; then echo "✓ 已发布私有版 v${v}（私有仓库 ${slug}；换过去：cca update private）"
	elif [ ${#pre[@]} -gt 0 ]; then echo "✓ 已发布测试版 v${v}（手动装：cca update ${v}）"; else echo "✓ 已发布 v${v}"; fi
}

base=$(sed -n 's/^VERSION="\([0-9][0-9a-z.-]*\)"$/\1/p' cca | head -n 1)
[[ "$base" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-beta\.[0-9]+)?$ ]] || fail "cca 里的 VERSION 不对：${base}"
priv="${CCA_RELEASE_PRIVATE:-}" v="$base" remote=origin slug="" gh_repo=()
# 私有仓库的检出才有 docs/dev/private.md（私有的那个提交加的）：公开版不从它发（推到 origin 就把私有的改动公开了），私有版只从它发
if [ -z "$priv" ]; then
	[ ! -e docs/dev/private.md ] || fail "这是私有仓库的检出（有 docs/dev/private.md）：公开版只从公开仓库的检出发；发私有版是 CCA_RELEASE_PRIVATE=编号 ./release.sh"
	# 建 release 时明说是哪个仓库：这份 .git 里常常还有私有仓库的远程，不带 -R 时 gh 照远程的名字排序自己挑一个
	slug=$(sed -n 's|^UPDATE_REPO="https://github.com/\([A-Za-z0-9._/-]*\)".*$|\1|p' cca | head -n 1)
	[ -n "$slug" ] || fail "cca 里没有 UPDATE_REPO"
	gh_repo=(-R "$slug")
	url=$(git remote get-url origin 2>/dev/null) || fail "没有叫 origin 的远程（公开仓库 https://github.com/${slug}.git）"
	case "$url" in *"github.com/$slug"|*"github.com/$slug.git"|*"github.com:$slug"|*"github.com:$slug.git") ;; *) fail "远程 origin（${url}）不是公开仓库 ${slug}" ;; esac
else
	[[ "$priv" =~ ^[1-9][0-9]{0,3}$ ]] || fail "CCA_RELEASE_PRIVATE 是私有版的编号（1、2……）：${priv}"
	[ -e docs/dev/private.md ] || fail "私有版只从私有仓库的检出发（这里没有 docs/dev/private.md，不是私有仓库的 main）"
	v="$base.$priv" remote="${CCA_RELEASE_REMOTE:-private}"
	slug=$(sed -n 's|^PRIVATE_REPO="https://github.com/\([A-Za-z0-9._/-]*\)".*$|\1|p' cca | head -n 1)
	[ -n "$slug" ] || fail "cca 里没有 PRIVATE_REPO"
	gh_repo=(-R "$slug")
	url=$(git remote get-url "$remote" 2>/dev/null) || fail "没有叫 ${remote} 的远程：git remote add ${remote} https://github.com/${slug}.git，或者用 CCA_RELEASE_REMOTE 指定"
	case "$url" in *"github.com/$slug"|*"github.com/$slug.git"|*"github.com:$slug"|*"github.com:$slug.git") ;; *) fail "远程 ${remote}（${url}）不是私有仓库 ${slug}" ;; esac
fi
pre=()
case "$v" in *-beta.*) pre=(--prerelease --latest=false) ;; esac
if [ -n "$resume" ]; then   # 接着做最后一段：附件得是这一版的、和做好时一字节不差。都对才当成自己的目录（做完就删）
	[ -s "$resume/tag" ] && [ -s "$resume/sums" ] || fail "${resume} 里没有上次没发完的附件"
	LC_ALL=C grep -qxF "VERSION=\"$v\"" "$resume/cca" || fail "${resume} 里的附件不是 v${v}：先换到编它们的那个提交"
	git rev-parse -q --verify "$(cat "$resume/tag")^{commit}" >/dev/null || fail "${resume} 不是在这份检出里做的：到那一份里接着发"
	( cd "$resume" && shasum -a 256 -c --status sums ) || fail "${resume} 里的附件和做好时不一样：从头再跑 ./release.sh"
	out=$resume
	publish
	exit 0
fi
# 每个版本都要写“更新了什么”：界面 App 升级后第一次打开时一张张给你看（「帮助」菜单的「更新说明」能再看）。私有版给看的是它基于的公开版的
notes_src=macos/Sources/CcaKit/Model/WhatsNew.swift
grep -qF "ReleaseNote(version: \"$base\"" "$notes_src" ||
	fail "还没写 ${base} 的“更新了什么”：在 ${notes_src} 的 WhatsNew.all 最前面加一条 ReleaseNote(version: \"${base}\", …)；顺便看看新手教程（macos/Sources/CcaApp/Guide.swift 的 TutorialCard）要不要跟着改"
[ -z "$(git status --porcelain)" ] || fail "有未提交的改动，先提交"
# tag 打过没有（私有版的只在 GitHub 上）。打过、就在这个提交上、Release 还没公开的：上次最后一段没做完，附件又没留下来，从头编一遍接着发
at=$(git rev-parse -q --verify "refs/tags/v$v^{commit}" || tag_there 2>/dev/null) || at=""
if [ -n "$at" ]; then
	used="v$v 已经发布过，先改 VERSION"; [ -z "$priv" ] || used="私有仓库里已经有 v${v}：换一个编号"
	[ "$at" = "$(git rev-parse HEAD)" ] || fail "$used"
	st=$(rel_state) || fail "v$v 的 tag 已经打过，这会儿连不上 GitHub，不知道发完了没有"
	[ "$st" != public ] || fail "$used"
	echo "• v$v 上次没发完（tag 打过了，Release 还没公开）：从头编一遍接着发。附件还留着的话，--resume 更快"
fi
# 嵌在 cca 里的公钥必须和签名私钥是一对，否则发出去的版本谁也装不上
pub=$(sed -n 's/^RELEASE_KEY="\(.*\)"$/\1/p' cca)
[ "$(cut -d' ' -f1,2 "$KEY.pub")" = "$(printf '%s' "$pub" | cut -d' ' -f1,2)" ] ||
	fail "cca 里的 RELEASE_KEY 和 $KEY.pub 不是一对"
[ "$(sed -n 's/^RELEASE_KEY="\(.*\)"$/\1/p' install.sh)" = "$pub" ] || fail "install.sh 里的 RELEASE_KEY 和 cca 里的不一致"

# Android 上的 App（docs/dev/android.md「签名和发布」「新版本的提示」）：公开版每次都附上测试机上编、签好的 cca-android.apk（私有版不带：
# 下载的固定链接指向公开仓库最新的正式版）。cca 的 ANDROID_APP 是 App 最近一次改动的那一版：上一个正式版以后进安装包的东西（android/ 里
# 除了 guest、单元测试、调试版才有的、box.sh、docker、说明）改过，它就得是这次要发的正式版的号，配对的手机照它提示有新版本
apk_paths=(android ':(exclude)android/guest' ':(exclude,glob)android/*/src/test/**' ':(exclude)android/app/src/debug'
	':(exclude)android/box.sh' ':(exclude)android/docker' ':(exclude,glob)android/**/*.md')
ver_le() {   # ver_le X.Y.Z X.Y.Z：前一个不比后一个新
	local IFS=. i; local -a a b; read -r -a a <<<"$1"; read -r -a b <<<"$2"
	for i in 0 1 2; do
		[ "${a[i]}" -lt "${b[i]}" ] && return 0
		[ "${a[i]}" -gt "${b[i]}" ] && return 1
	done
	return 0
}
if [ -z "$priv" ]; then
	android_app=$(sed -n 's/^ANDROID_APP="\([^"]*\)".*$/\1/p' cca | head -n 1)
	[[ "$android_app" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "cca 里的 ANDROID_APP 不对：${android_app}（是正式版的号）"
	formal=${base%-beta.*}
	last=$(git describe --tags --abbrev=0 --match 'v[0-9]*' --exclude '*-beta.*' --exclude 'v*.*.*.*' HEAD 2>/dev/null || true)
	if [ -n "$last" ] && git diff --quiet "$last" HEAD -- "${apk_paths[@]}"; then
		ver_le "$android_app" "$formal" || fail "cca 里的 ANDROID_APP（${android_app}）比这次要发的 ${formal} 还新"
	else
		[ "$android_app" = "$formal" ] ||
			fail "上一个正式版（${last:-没有}）以后 Android 的 App 改过：cca 里的 ANDROID_APP 改成 ${formal}（docs/dev/android.md「新版本的提示」）"
	fi
	bash android/box.sh release --check || fail "Android 的安装包签不了（上面那一句说了为什么；docs/dev/android.md「签名和发布」）"
fi

# 辅助程序（cli/ 的 Rust 程序，原来是 cca 里内嵌的 Python）：四种机器各编一份，签名前接到 cca 后面（cca-core pack）。照 Cargo.lock 编
# （--locked）；程序里不留这台机器的路径（--remap-path-prefix：依赖库出错位置的字符串里本来带着 ~/.cargo 的绝对路径）
echo "• 编辅助程序（四种机器）…"
TARGETS="aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-musl aarch64-unknown-linux-musl"
# Linux 的两份是在这台 Mac 上交叉编译的：辅助程序带着 ring（TLS、签名），它里面的 C 和汇编要 cli/musl-env.sh 指定编译器和归档工具
# （缺 rustup 的 llvm-tools 组件时它自己说）。四个目标一条 cargo 命令编：cargo 自己并行，不用一个一个等（各个目标最后那一步的
# LTO 是单线程的）
( . cli/musl-env.sh ) || fail "交叉编译 Linux 的目标的环境没备好（上面那一句说了缺什么）"
targs=""; for t in $TARGETS; do targs="$targs --target $t"; done
# shellcheck disable=SC2086
( cd cli && . ./musl-env.sh && RUSTFLAGS="--remap-path-prefix=$HOME=~ --remap-path-prefix=$PWD=." cargo build --release --locked $targs ) >/dev/null 2>&1 ||
	fail "辅助程序编不出来：cd cli && . ./musl-env.sh && cargo build --release --locked${targs}（没装哪个目标就先 rustup target add 它）"
for t in $TARGETS; do
	! LC_ALL=C grep -qaF "$HOME/" "cli/target/$t/release/cca-core" || fail "辅助程序（${t}）里带着这台机器的路径"
	# 编出来的确实是这种机器的程序（Linux 的两份在这台 Mac 上运行不了，至少看文件头：64 位、静态链接）
	case "$t" in
		aarch64-apple-darwin) want='Mach-O 64-bit executable arm64' ;;
		x86_64-apple-darwin) want='Mach-O 64-bit executable x86_64' ;;
		x86_64-unknown-linux-musl) want='ELF 64-bit LSB .*x86-64.*static' ;;
		aarch64-unknown-linux-musl) want='ELF 64-bit LSB .*ARM aarch64.*static' ;;
	esac
	file -b "cli/target/$t/release/cca-core" | grep -q "$want" || fail "辅助程序（${t}）不是这种机器的程序：$(file -b "cli/target/$t/release/cca-core")"
done
case "$(uname -m)" in arm64) host=aarch64-apple-darwin ;; *) host=x86_64-apple-darwin ;; esac

# Android 的安装包：测试机上编、跑单元测试、签、验、在模拟器里开一次（约 10 分钟），和下面的 App 单元测试、回归一起跑，回归完了再等它
if [ -z "$priv" ]; then
	echo "• 在测试机上编、签 Android 的安装包（后台）…"
	mkdir -p android/build
	bash android/box.sh release >android/build/release.log 2>&1 </dev/null &
	apk_pid=$!
fi

# App 的单元测试（macos/test.sh 不带参数：手写的夹具、各部件的单元测试，更新说明的用词和版本先后也在这里查）。
# 回归里只拿 cca 的真实输出跑契约测试的解码部分（macos/test.sh 目录），这些都不跑。放在回归前面：没通过就不用等回归
echo "• 跑 App 的单元测试…"
ut=$(bash macos/test.sh 2>&1) || {
	printf '%s\n' "$ut" | grep -E '^(FAIL|✗)|: error:' | head -n 20 >&2 || true
	sum=$(printf '%s\n' "$ut" | grep -E '^通过 [0-9]+，失败 [0-9]+' | tail -n 1 || true)
	fail "App 的单元测试没通过：${sum:-没跑完（编译不过或中途出错，见上面）}"
}
echo "  $(printf '%s\n' "$ut" | tail -n 1)"

# 回归用的就是要发布的那一份辅助程序（CCA_HELPER：不另编），总是全量、全在这台 Mac 上跑（suite 不交给测试机：那边编的不是这一份）。
# 没过的那几条都打出来，后面是它们自己的输出（DEBUG_OUT，一共最多 200 行）：偶尔才不过的，再跑一遍就看不到是哪一条了。
# 一条 FAIL 都没有的是没跑起来（编不出来这样的）：为什么在最后那几行里
echo "• 跑回归测试…"
res=$(DEBUG_OUT=1 CCA_REGRESS_BOX=off CCA_HELPER="$PWD/cli/target/$host/release/cca-core" bash tests/regress.sh 2>&1) || true
sum=$(printf '%s\n' "$res" | tail -n 1)
case "$sum" in
	*", 0 failed") echo "  $sum" ;;
	*)
		printf '%s\n' "$res" | LC_ALL=C awk '
			/^== / { at = $2 }
			/^FAIL  / { bad = on = 1; print "[" at "] " $0; next }
			on && /^      / { if (++n <= 200) print; next }
			{ on = 0 }
			END { exit !bad }' >&2 || printf '%s\n' "$res" | tail -n 31 | sed '$d' >&2
		fail "回归测试没通过：${sum}" ;;
esac

tmp="${TMPDIR:-/tmp}"; out=$(mktemp -d "${tmp%/}/cca-release.XXXXXX")
# 自检用的缓存目录：放在这个用户的临时目录里（cca 只认 /var/folders/ 下的 TMPDIR），每次都是空的——不然走的是这台机器上早就
# 解好的那一份，接在文件里的那一份根本没解
chk=$(mktemp -d "$(getconf DARWIN_USER_TEMP_DIR)cca-release-check.XXXXXX")
# 发布的 cca：仓库里的 cca 后面接上四种机器的辅助程序。接好以后在一个空的 HOME、空的缓存目录里真的运行一次（解出这台机器的那一份、
# 校验，经它报出版本号：cca _gui hello 只读，不联网），解出来的要和编出来的一字节不差。这台 Mac 能经 Rosetta 跑 Intel 的程序时，
# 另一种芯片的那一份也这样跑一次
src=cca
if [ -n "$priv" ]; then   # 私有版：只有发出去的这一份改版本号
	src="$out/cca.src"
	sed "s/^VERSION=\"$base\"\$/VERSION=\"$v\"/" cca > "$src"
	[ "$(grep -c '^VERSION=' "$src")" = 1 ] && grep -qx "VERSION=\"$v\"" "$src" || fail "私有版的版本号没改上"
fi
packs=(); for t in $TARGETS; do packs+=("$t=$PWD/cli/target/$t/release/cca-core"); done   # 写明四个目标的路径：私有版的输入在临时目录里，不写的话 pack 到它旁边找 cli/target
"cli/target/$host/release/cca-core" pack "$src" "$out/cca" "${packs[@]}" >/dev/null || fail "辅助程序没接上（cca-core pack）"
rm -f "$out/cca.src"
bash -n "$out/cca" || fail "接上辅助程序的 cca 语法不对"
selfcheck() {   # selfcheck 目标 [arch 的参数]：按这种芯片运行一次接好的 cca
	local t="$1" d="$chk/$1" sum; shift
	mkdir -p "$d/home" "$d/tmp"
	env -i HOME="$d/home" TMPDIR="${d#/private}/tmp/" PATH=/usr/bin:/bin:/usr/sbin:/sbin "$@" /bin/bash "$out/cca" _gui hello 2>/dev/null |
		grep -q "\"cca_version\": *\"$v\"" || fail "接上辅助程序的 cca 运行不了（${t}）"
	sum=$(shasum -a 256 "cli/target/$t/release/cca-core" | cut -d' ' -f1)
	[ "$(shasum -a 256 "$d/tmp/cca-helper/$sum" 2>/dev/null | cut -d' ' -f1)" = "$sum" ] || fail "接上辅助程序的 cca 解出来的和编出来的不一样（${t}）"
}
selfcheck "$host"
case "$host" in
	aarch64-apple-darwin) ! arch -x86_64 /usr/bin/true 2>/dev/null || selfcheck x86_64-apple-darwin arch -x86_64 ;;
esac
echo "  发布的 cca：$(( $(wc -c < "$out/cca") / 1024 )) KB"
assets=("$out/cca" "$out/cca.sig" "$out/cca-app.zip" "$out/cca-app.zip.sig")
if [ -n "$apk_pid" ]; then
	echo "• 等 Android 的安装包…"
	wait "$apk_pid" || { tail -n 20 android/build/release.log >&2; fail "Android 的安装包没编好、没签好（整份日志在 android/build/release.log）"; }
	apk_pid=""
	cp android/build/release/cca-android.apk "$out/cca-android.apk"
	assets+=("$out/cca-android.apk")
	echo "  $(tail -n 1 android/build/release.log)"
fi
if [ -z "$priv" ]; then   # 一键安装、Team 的服务器的安装脚本：只有公开版发
assets+=("$out/install.sh" "$out/cca-hub-install.sh")
cp install.sh "$out/install.sh"
# Team 的同步服务器的一键安装脚本（docs/dev/team.md「部署」）：就是 cca team deploy --script 打出来的那一份，用这台机器的辅助程序、照发布的 cca 的
# 走法生成（CCA_SELF 指着刚接好的那一份：要传到服务器上的服务端程序取的就是它后面接着的 Linux 的那两份）。核对：带着这一版的版本号；
# 两种机器的服务端程序解出来和编出来的一字节不差（和 HELPER_SUMS 记的、脚本里写的校验值是同一个），是那种机器的程序；sh -n 过得去；
# 不带只给 cca team deploy 用的那几项，也不带以前的东西（Python 的服务端程序、证书助手、网页端的文件）
his="$out/cca-hub-install.sh"
CCA_SELF="$out/cca" CCA_VERSION="$v" "cli/target/$host/release/cca-core" hub-installer > "$his" || fail "生成不了 Team 的同步服务器的安装脚本"
core_ok() {   # core_ok 机器名 目标 file 说的样子：安装脚本里这种机器的服务端程序对不对
	local arch="$1" t="$2" want="$3" f="$chk/core.$1" sum
	sed -n "/^	cat <<'CCA_HUB_CORE_${arch}_EOF'\$/,/^CCA_HUB_CORE_${arch}_EOF\$/p" "$his" | sed '1d;$d' | openssl base64 -d | gzip -dc > "$f" || return 1
	sum=$(shasum -a 256 "$f" | cut -d' ' -f1)
	[ "$sum" = "$(shasum -a 256 "cli/target/$t/release/cca-core" | cut -d' ' -f1)" ] && grep -qxF "CCA_HUB_CORE_SHA256_${arch}='$sum'" "$his" &&
		sed -n 's/^HELPER_SUMS="\([^"]*\)".*$/\1/p' "$out/cca" | tr ' ' '\n' | grep -qxF "$t=$sum" && file -b "$f" | grep -q "$want"
}
grep -qxF "CCA_HUB_VERSION='$v'" "$his" && /bin/dash -n "$his" && grep -qxF "CCA_HUB_CORES='X86_64 AARCH64'" "$his" &&
	core_ok X86_64 x86_64-unknown-linux-musl 'ELF 64-bit LSB .*x86-64.*static' && core_ok AARCH64 aarch64-unknown-linux-musl 'ELF 64-bit LSB .*ARM aarch64.*static' &&
	! grep -q "^CCA_HUB_MANAGED=\|_PY_EOF\|CCA_HUB_WEB_EOF" "$his" || fail "Team 的同步服务器的安装脚本不对（版本号、两种机器的服务端程序、语法、带着不该带的）"
fi
ssh-keygen -Y sign -q -n cca-release -f "$KEY" "$out/cca"
printf 'cca-release %s\n' "$pub" > "$out/allowed"
ssh-keygen -Y verify -f "$out/allowed" -I cca-release -n cca-release -s "$out/cca.sig" < "$out/cca" >/dev/null ||
	fail "签名自检失败"

# 图形界面 App（macos/）：和 cca 同一个版本号，Intel 和 Apple 芯片都能用；签名用单独的命名空间 cca-app，
# 和 cca 本身的签名不能互相顶替（cca gui 下载后按 cca-app 验签）
echo "• 编译界面 App…"
bash macos/build.sh --version "$v" --arch universal --out "$out/app/cca.app" >/dev/null || fail "界面 App 编译失败"
for a in x86_64 arm64; do
	lipo -archs "$out/app/cca.app/Contents/MacOS/cca" | grep -qw "$a" || fail "界面 App 里没有 ${a} 的代码"
done
[ "$(plutil -extract CFBundleShortVersionString raw "$out/app/cca.app/Contents/Info.plist")" = "$v" ] || fail "界面 App 的版本号不是 ${v}"
( cd "$out/app" && ditto -c -k --keepParent cca.app "$out/cca-app.zip" )
ssh-keygen -Y sign -q -n cca-app -f "$KEY" "$out/cca-app.zip"
printf 'cca-app %s\n' "$pub" > "$out/allowed-app"
ssh-keygen -Y verify -f "$out/allowed-app" -I cca-app -n cca-app -s "$out/cca-app.zip.sig" < "$out/cca-app.zip" >/dev/null ||
	fail "界面 App 签名自检失败"
! ssh-keygen -Y verify -f "$out/allowed" -I cca-release -n cca-release -s "$out/cca-app.zip.sig" < "$out/cca-app.zip" >/dev/null 2>&1 ||
	fail "界面 App 的签名不该在 cca-release 命名空间里通过"

# 记下发的是什么，最后一段没做完时 --resume 照它接着：tag 先写成对象（提交、打 tag 的人都定下来了，推上去以前本地没有这个 tag）、
# 更新说明、各个附件的 SHA-256
printf 'object %s\ntype commit\ntag v%s\ntagger %s\n\nv%s\n' "$(git rev-parse HEAD)" "$v" "$(git var GIT_COMMITTER_IDENT)" "$v" | git mktag > "$out/tag"
printf '%s' "${1:-}" > "$out/notes"
( cd "$out" && shasum -a 256 "${assets[@]##*/}" ) > "$out/sums"
publish
