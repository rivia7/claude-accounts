#!/bin/bash
# 测试、编译在这台机器上同时跑几样：打出一个数。
#   JOBS=N（正整数）：就是它
#   没给：macOS 上是核数的三分之一（不到 2 时是 2）——维护者的 Mac 上同时开着好几个会话、人也在用，不把核占满（维护者 2026-12-30 定的：
#        macOS 本机上的测试都限制资源占用，docs/dev/rust.md「在这台 Mac 上」）；别的系统（测试机、Linux 上的测试）是核数
# 用它的：tests/regress.sh（cca-test regress 同时跑几样的 JOBS、cargo 的 CARGO_BUILD_JOBS）、macos/test.sh（swiftc -j）、
# ios/test.sh（xcodebuild -jobs）、在这台 Mac 上交叉编译的两处（android/box.sh 的 e2e、tests/linux.sh：CARGO_BUILD_JOBS）。新写的在 macOS 上跑的测试、编译脚本也问它，别自己取核数（回归第 11 节查）
case "${JOBS:-}" in '' | *[!0-9]* | 0*) ;; *) echo "$JOBS"; exit 0 ;; esac
if [ "$(uname -s)" = Darwin ]; then
	n=$(sysctl -n hw.ncpu 2>/dev/null) || n=
	case "$n" in '' | *[!0-9]*) n=6 ;; esac
	n=$((n / 3)); [ "$n" -ge 2 ] || n=2
else
	n=$(nproc 2>/dev/null || getconf _NPROCESSORS_ONLN 2>/dev/null) || n=
	case "$n" in '' | *[!0-9]* | 0) n=4 ;; esac
fi
echo "$n"
