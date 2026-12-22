#!/bin/bash
# 发出去的 bash 里，变量名后面不能紧跟非 ASCII 字符：macOS 的 bash 3.2 在 UTF-8 下会把字的头一个字节吞进变量名，变量名要加花括号。
# 这里是要查的文件的名单：cca、install.sh、release.sh、Team 的同步服务器的安装脚本（服务器上的 sh 可能是 bash）、macos 和 ios 下的脚本、
# App 里拼出来的 bash（Swift 源码，比如终端交接脚本）、Claude Code 的 hook（.claude/hooks）和 skill 的脚本（.claude/skills，通配符只认最后一段，
# 一个 skill 写一项）；是目录的查它下面的 .sh、.swift。tests/ 下的不在名单里。
#   bash tests/lint_dollar.sh cca-test的路径 仓库的根 cca的路径
# 打出 cca-test lint dollar 的那一行：ok，或者「：文件:行号、…」（见 tests/tool/lint.rs）。回归第 11 节的 lint_dollar、.claude/hooks/quick-lint.sh 都用这一份名单
# 第一个参数一定是 cca-test（编出来的程序）：下面照着执行 "$1" lint dollar …，传成 cca 就成了 cca lint dollar …，cca 把 lint 当成提示词、
# 在真的 ~/.cca 上用一个账号开出一个真的 Claude Code（2026-12-03、12-06 各出过一次）。所以是脚本（#! 开头的，cca 就是）、少了后两个参数的都不跑
if [ ! -f "${1:-}" ] || [ "$(head -c 2 "$1")" = '#!' ] || [ ! -d "${2:-}" ] || [ ! -f "${3:-}" ]; then
	echo "用法：bash tests/lint_dollar.sh cca-test的路径 仓库的根 cca的路径（cca-test 是编出来的程序：cd cli && cargo build --profile kit -p cca-tests）" >&2
	exit 2
fi
exec "$1" lint dollar "$2" "$3" install.sh release.sh server/hub-install.sh 'macos/*.sh' 'ios/*.sh' 'android/*.sh' macos/Sources macos/tools '.claude/hooks/*.sh' \
	'.claude/skills/new-model/*.sh' '.claude/skills/release/*.sh'
