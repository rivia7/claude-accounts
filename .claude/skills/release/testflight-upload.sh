#!/bin/bash
# /release 用（.claude/skills/release/SKILL.md 第 4 节）：把一个提交里的 iOS App 在这台 Mac 上编好、签名、传到 TestFlight，
# 再做完 App Store Connect 上的那几步（cca-core testflight-finish）。签名、上传用主检出 .env 里的 App Store Connect 的 API 密钥：
# 不用密码，也不用在 Xcode 里登录账号（docs/dev/ios.md「TestFlight」）。约 10 分钟，编译时很占 CPU：等 release.sh 跑完再跑。
#   bash .claude/skills/release/testflight-upload.sh [--no-upload] [--team 团队ID] [提交]
# 提交不写是 HEAD。编的是提交里的那一份（git archive 到临时目录），工作区里没提交的不算、也不碰。
# --no-upload：编、签名、查，不上传（换了证书、Xcode 以后先试一次）。--team：钥匙串里还没有开发证书的 Mac 上，第一次要写。
# 退出码：0 内部测试组可以装了（外部测试组怎样看 testflight-finish 说的）；1 没成（已经传上去的会写出构建号）；
# 2 传上去了，App Store Connect 还没处理完（照最后那一句接着等）。xcodebuild 的日志、查过签名的 .ipa 留在 ios/build/testflight/
set -uo pipefail
fail() { echo "✗ $*" >&2; exit 1; }
UPLOAD=1 TEAM="" REV=""
while [ $# -gt 0 ]; do
	case "$1" in
	--no-upload) UPLOAD="" && shift ;;
	--team) [ $# -ge 2 ] && [ -n "$2" ] || fail "--team 后面写团队 ID"; TEAM=$2; shift 2 ;;
	-*) fail "用法：bash .claude/skills/release/testflight-upload.sh [--no-upload] [--team 团队ID] [提交]" ;;
	*) [ -z "$REV" ] || fail "只写一个提交"; REV=$1; shift ;;
	esac
done
top=$(git -C "$(dirname "$0")" rev-parse --show-toplevel 2>/dev/null) || fail "不在 cca 的仓库里"
main=$(git -C "$top" worktree list --porcelain | sed -n '1s/^worktree //p')   # .env 只在主检出里
commit=$(git -C "$top" rev-parse -q --verify "${REV:-HEAD}^{commit}") || fail "没有这个提交：${REV}"
short=$(git -C "$top" rev-parse --short=8 "$commit")
core="$top/cli/target/release/cca-core"
[ -x "$core" ] || core="$main/cli/target/release/cca-core"
[ -x "$core" ] || fail "没有编好的 cca-core：先在 cli/ 里 cargo build --release --locked"

logs="$top/ios/build/testflight"
W=$(mktemp -d "${TMPDIR:-/tmp}/cca-testflight.XXXXXX") && W=$(cd "$W" && pwd -P) || fail "建不了临时目录"
bye() {   # 成没成都一样：日志、.ipa 留下，密钥、编译的那一份删掉
	mkdir -p "$logs" && cp "$W"/src/ios/build/testflight/*.log "$W"/src/ios/build/testflight/export/*.ipa "$logs/" 2>/dev/null
	rm -rf "$W"
}
trap bye EXIT
trap 'exit 130' INT TERM HUP
rm -f "$logs/archive.log" "$logs/export.log" "$logs/upload.log" "$logs/cca.ipa"   # 上次的，免得没走到那一步时看错
caffeinate -i -w $$ &   # 这期间不让 Mac 睡

"$core" testflight-key --env "$main/.env" --out "$W/asc" >/dev/null || exit 1   # 没成的原因它自己说
mkdir "$W/src" && git -C "$top" archive "$commit" | tar -x -C "$W/src" || fail "拿不出 ${short} 的文件"
echo "从 ${short} 编、签名${UPLOAD:+、上传}…… $(date +%T)"
args=(--asc "$W/asc")
[ -z "$TEAM" ] || args+=(--team "$TEAM")
[ -z "$UPLOAD" ] || args+=(--upload)
bash "$W/src/ios/testflight.sh" "${args[@]}" || fail "没成（日志在 ${logs}/）"
rm -rf "$W/asc"
[ -n "$UPLOAD" ] || { echo "只编、签名，没上传：${logs}/cca.ipa"; exit 0; }   # 上面说的那个路径跟着临时目录删掉

build=$(plutil -extract CFBundleVersion raw "$W/src/ios/build/testflight/ipa/Payload/cca.app/Info.plist") || fail "传上去了，但读不出构建号"
n=$(grep -c 'warning:' "$W/src/ios/build/testflight/upload.log")
[ "$n" = 0 ] || echo "上传时有 ${n} 处警告（${logs}/upload.log）"
echo "做 App Store Connect 上的那几步…… $(date +%T)"
"$core" testflight-finish --env "$main/.env" --build "$build" --notes "$W/src/ios/App/Model/WhatsNew.swift"
rc=$?
echo "传上去的构建：${build}，从 ${short} 编的（照它改 docs/dev/ios.md 的阶段表和「最近传的构建」）"
[ "$rc" != 2 ] || echo "还没处理完，接着等：${core} testflight-finish --env ${main}/.env --build ${build} --notes ios/App/Model/WhatsNew.swift"
exit "$rc"
