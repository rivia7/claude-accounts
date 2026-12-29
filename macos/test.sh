#!/bin/bash
# cca App 的契约测试：编译 CcaKit + Tests/ContractTests/*.swift（本机架构）并运行。
#
#   bash macos/test.sh          手写的 Tests/Fixtures：通用不变量 + 针对这些数据的断言 + 各部件的单元测试
#   bash macos/test.sh 目录      真实的 cca 输出（tests/regress.sh 10g 生成）：只解码 + 通用不变量，缺的文件跳过
#   bash macos/test.sh --build  只编译（回归一开始就在后台编，用到它的几节就不用等）
#
# 另外检查 CcaKit 没有 import SwiftUI / AppKit。有失败时退出码非 0。只写 macos/build/ 下面的文件；几处同时跑也行（编译的那一步排队）。
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
BUILD="$HERE/build"

die() { printf '✗ %s\n' "$*" >&2; exit 1; }

if [ $# -gt 1 ]; then
	die "用法：bash macos/test.sh [真实输出的目录 | --build]"
elif [ "${1:-}" = --build ]; then
	MODE=""
elif [ $# -eq 1 ]; then
	[ -d "$1" ] || die "没有这个目录：$1"
	MODE=--generic
	DIR=$(cd "$1" && pwd)
else
	MODE=--full
	DIR="$HERE/Tests/Fixtures"
fi

# CcaKit 用 Foundation / Observation / CoreServices / CryptoKit（界面相关的都在 CcaApp）
bad=$(grep -rlE '^[[:space:]]*(@testable[[:space:]]+)?import[[:space:]]+(SwiftUI|AppKit|Cocoa|UIKit)([^[:alnum:]_]|$)' \
	"$HERE/Sources/CcaKit" || true)
[ -z "$bad" ] || die "CcaKit 里不能 import SwiftUI / AppKit：$bad"
printf '✓ CcaKit 没有 import SwiftUI / AppKit\n' >&2

command -v swiftc >/dev/null 2>&1 || die "没有 swiftc（先装 Command Line Tools：xcode-select --install）"

SOURCES=()
while IFS= read -r f; do SOURCES+=("$f"); done < <(find "$HERE/Sources/CcaKit" "$HERE/Tests/ContractTests" -name '*.swift' | LC_ALL=C sort)
# 和 iOS App 共用、只用 Foundation 的（同步输出攒成一整块：SyncFrames；「Claude 墓碑」那张夜景的排法：CemeteryScene）、登录时手机画面的解码（只用 AVFoundation，拿真的解码器跑）也在这里测
SOURCES+=("$HERE/../ios/App/Terminal/SyncFrames.swift" "$HERE/../ios/App/Views/CemeteryScene.swift" "$HERE/Sources/CcaApp/IOSVideoPipeline.swift")
[ ${#SOURCES[@]} -gt 1 ] || die "没找到 Sources/CcaKit、Tests/ContractTests 下的源文件"

ARCH=$(uname -m)
BIN="$BUILD/contract-tests"
mkdir -p "$BUILD/tmp"
TMP=$(mktemp -d "$BUILD/tmp/run.XXXXXX"); LOCK="$BIN.lock"; LOCKED=""
trap 'rm -rf "$TMP"; [ -z "$LOCKED" ] || rm -rf "$LOCK"' EXIT
# 一次只让一个编：别人正在编就等它编完（多半编的就是同一份）。占着的进程已经没了（被杀掉了）就接过来
blank=0
until mkdir "$LOCK" 2>/dev/null; do
	owner=$(cat "$LOCK/pid" 2>/dev/null || true)
	[ -n "$owner" ] && blank=0 || blank=$((blank + 1))   # 刚建好、还没写进程号的：只等一小会儿
	if [ $blank -gt 50 ] || { [ -n "$owner" ] && ! kill -0 "$owner" 2>/dev/null; }; then rm -rf "$LOCK"; blank=0; else sleep 0.2; fi
done
LOCKED=1; echo $$ > "$LOCK/pid"
# 源码（文件名和内容）、架构、编译器都没变就不重新编译（回归、发布时常常是刚编过的）
SUM=$( { printf '%s\n' "$ARCH" "${SOURCES[@]#"$HERE"/}"; swiftc --version 2>&1; cat "${SOURCES[@]}"; } | shasum | cut -d' ' -f1)
if [ -x "$BIN" ] && [ "$(cat "$BIN.sum" 2>/dev/null)" = "$SUM" ]; then
	printf '• 契约测试的源码没变，用上次编好的（%s）\n' "$ARCH" >&2
else
	printf '• 编译契约测试（%s）…\n' "$ARCH" >&2
	rm -f "$BIN.sum"
	# 分成几批同时编（swiftc 不说的话是一个文件一个进程、一个接一个，要两分多钟；12 个核全用上十几秒）。同时几个问 tests/jobs.sh
	# （macOS 上默认三分之一的核，JOBS=N 另给）。分批编要写明每个源文件编出来的放哪
	{
		printf '{'; i=0
		for f in "${SOURCES[@]}"; do [ $i -eq 0 ] || printf ','; printf '\n"%s": {"object": "%s/%d.o"}' "$f" "$TMP" $i; i=$((i + 1)); done
		printf '\n}\n'
	} > "$TMP/outputs.json"
	swiftc -Onone -swift-version 5 -module-name cca -target "$ARCH-apple-macos26.0" -enable-batch-mode -j "$(bash "$HERE/../tests/jobs.sh")" \
		-output-file-map "$TMP/outputs.json" "${SOURCES[@]}" -o "$TMP/contract-tests"
	mv -f "$TMP/contract-tests" "$BIN"   # 换上去（别处正在跑的还是原来那一份）
	printf '%s\n' "$SUM" > "$BIN.sum"
fi
rm -rf "$LOCK"; LOCKED=""
[ -n "$MODE" ] || exit 0

mkdir "$TMP/t"
CCA_TEST_TMP="$TMP/t" TMPDIR="$TMP/t/" "$BIN" "$MODE" "$DIR"
