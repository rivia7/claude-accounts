#!/bin/bash
# /release 用（.claude/skills/release/SKILL.md「要不要传 TestFlight」）：上一个 TestFlight 构建以后，有没有会编进 iOS App 的改动。
# 上一个构建是从哪个提交编的，记在 docs/dev/ios.md「TestFlight」的「最近传的构建」那一行（每次传完照实改）。会编进 App 的：
# ios/ 下除了测试、脚本、文档的，加上 Xcode 工程从 ios/ 外面拿的（project.pbxproj 里 ../ 开头的路径：Logo 的字形、SwiftTerm 的核心、
# 换掉图形协议的脚本；两头的工程都算）。
#   bash .claude/skills/release/testflight-check.sh [--since 提交] [--until 提交]
# --since 不写就照那一行，--until 不写是 HEAD。列出改过的提交和文件，最后一行是结论（退出码都是 0，看最后一行；参数不对是 2）：
#   结论：没有会编进 iOS App 的改动，不用传 TestFlight
#   结论：有会编进 iOS App 的改动（N 个文件），要传 TestFlight（…）
#   结论：判断不了（原因），当作要传 TestFlight
set -uo pipefail
usage() {
	echo "用法：bash .claude/skills/release/testflight-check.sh [--since 提交] [--until 提交]" >&2
	exit 2
}
top=$(git rev-parse --show-toplevel 2>/dev/null) || { echo "不在 cca 的仓库里" >&2; exit 2; }
cd "$top" || exit 2
DOC=docs/dev/ios.md
PBX=ios/cca.xcodeproj/project.pbxproj
since="" until=HEAD
while [ $# -gt 0 ]; do
	case "$1" in
	--since) [ $# -ge 2 ] && [ -n "$2" ] || usage; since=$2; shift 2 ;;
	--until) [ $# -ge 2 ] && [ -n "$2" ] || usage; until=$2; shift 2 ;;
	*) usage ;;
	esac
done
unknown() {
	echo "结论：判断不了（$1），当作要传 TestFlight"
	exit 0
}
join() { awk 'NR > 1 { printf "、" } { printf "%s", $0 } END { print "" }'; }   # 一行一个 → 用顿号连成一行

if [ -z "$since" ]; then
	line=$(grep -m 1 '最近传的构建：' "$DOC" 2>/dev/null) || unknown "${DOC} 里没有「最近传的构建」那一行"
	build=$(printf '%s\n' "$line" | sed -n 's/.*最近传的构建：`\([0-9][0-9.]*\)`.*/\1/p')
	since=$(printf '%s\n' "$line" | sed -n 's/.*从 `\([0-9a-f]\{7,40\}\)` 编的.*/\1/p')
	[ -n "$since" ] || unknown "「最近传的构建」那一行里读不出是从哪个提交编的"
	echo "上一个 TestFlight 构建：${build:-（没写构建号）}，从 ${since} 编的（${DOC}「TestFlight」）"
fi
git rev-parse -q --verify "${since}^{commit}" >/dev/null || unknown "历史里没有 ${since}"
git rev-parse -q --verify "${until}^{commit}" >/dev/null || unknown "历史里没有 ${until}"
git merge-base --is-ancestor "$since" "$until" || unknown "${since} 不在 ${until} 的历史里"

# 会编进 App 的路径：ios/ 去掉测试、脚本、文档（TestDriver 只编进调试版），加上两头的工程从 ios/ 外面拿的
specs=(ios/ ':(exclude)ios/test.sh' ':(exclude)ios/testflight.sh' ':(exclude)ios/Tests' ':(exclude)ios/CcaRemoteKit/Tests'
	':(exclude)ios/tools' ':(exclude)ios/App/TestDriver.swift' ':(exclude,glob)ios/**/*.md')
# 工程里的文件、构建那一步写的是相对 ios/ 的路径（path = ../…、$(SRCROOT)/../…）；@executable_path/../Frameworks 这类运行时的路径不算，
# 只留那个提交里真有的
for rev in "$since" "$until"; do
	for p in $(git show "${rev}:${PBX}" 2>/dev/null | grep -oE '(path = |SRCROOT\)?/)\.\./[^;"\\ ]+' | sed -E 's#^(path = |SRCROOT\)?/)\.\./##' | sort -u); do
		case "$p" in "" | ../* | /*) continue ;; esac
		git cat-file -e "${rev}:${p}" 2>/dev/null && specs+=("$p")
	done
done

# git 出了错（路径不对之类）不能当作没有改动
files=$(git diff --name-only "$since" "$until" -- "${specs[@]}") || unknown "git diff 出错了"
all=$(git diff --name-only "$since" "$until" -- ios/) || unknown "git diff 出错了"
other=$(printf '%s\n' "$all" | grep -vxF -e "$files")
if [ -n "$files" ]; then
	n=$(printf '%s\n' "$files" | wc -l | tr -d ' ')
	echo "${since}..${until} 里会编进 iOS App 的改动（${n} 个文件）："
	git log --format='@@%h %s' --name-only "${since}..${until}" -- "${specs[@]}" |
		awk 'NF == 0 { next } /^@@/ { print "  " substr($0, 3); next } { print "      " $0 }'
fi
[ -z "$other" ] || echo "ios/ 下改了、但不编进 App 的：$(printf '%s\n' "$other" | join)"
if [ -z "$files" ]; then
	echo "结论：没有会编进 iOS App 的改动，不用传 TestFlight"
else
	echo "结论：有会编进 iOS App 的改动（${n} 个文件），要传 TestFlight（只改了注释、只给测试和截图用的可以不传，见 SKILL.md）"
fi
