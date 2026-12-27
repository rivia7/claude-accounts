#!/bin/bash
# 全流程回归：端口池（槽位 + 策略组，API 切换不重载）、重载需同意、账号表、出口检测、登录校验、第三方 API 账号、
# 订阅用量、Codex 账号、自动更新、还原
# 用法（只在 macOS 上跑；全部用假命令，不联网、不碰真实的 ~/.cca 和路由器）：
#   bash tests/regress.sh                     全量
#   bash tests/regress.sh 10f3 usage_view     只跑这几节、suite 的这几个模块（它们接着的前几节自己带上）
#   bash tests/regress.sh --changed [提交] [-n]
#                                             只跑这次的改动碰得到的（不写提交是和 main 分开的地方比；-n 只说跑哪些、为什么）
#   bash tests/regress.sh --list              有哪些节、哪些模块，大约多久
#   bash tests/regress.sh --record            重新记下各样跑到哪些函数、要多久（tests/regress.map、regress.times；全在这台 Mac 上跑）
# suite 里什么都不要的用例默认交给测试机（tests/box.sh，docs/dev/rust.md「测试机」）：CCA_REGRESS_BOX=off、指了 CCA_HELPER、连不上时
# 都在这台 Mac 上跑
# 这个脚本先编好要用的程序，余下的交给 cca-test regress（tests/tool/regress/mod.rs）：一节一个进程（还是这个脚本，CCA_SECT 是节名）、
# 各在自己的一份沙箱里，几节同时跑。一节怎么写见下面的 sect
D=$(cd "$(dirname "$0")" && pwd)
CCA="$D/../cca"; CCA=$(cd "$(dirname "$CCA")" && pwd)/cca
if [ -z "${CCA_SECT:-}" ]; then
	# 指了 CCA_HELPER 的（release.sh 指到要发布的那一份）：suite 也要测这一份，测试机上编的不是它，都在这台 Mac 上跑
	[ -z "${CCA_HELPER:-}" ] || export CCA_REGRESS_BOX=off
	# 辅助程序（cli/ 的 Rust 程序）、测试用的小工具 cca-test（断言的求值器、假命令扮演的角色、造测试数据……见 tests/CLAUDE.md）、各份把 cca
	# 当黑盒的测试（tests/<模块>.rs）合成的 suite、单元测试：一条 cargo 命令都编出来。--profile kit（cli/Cargo.toml）：改一处几秒钟就编好，
	# 发布那一档要两分多钟；溢出、debug_assert 的检查也开着。没改过就是零点几秒；--locked --offline：照 Cargo.lock、不联网，依赖没下过的先在
	# cli/ 里 cargo fetch 一次。
	# CCA_HELPER=路径：整套回归用这一份辅助程序（release.sh 用它指到要发布的那一份）：仓库里的 cca 认这个变量，mkver 做的假发布版接的也是
	# 这一份（发布的 cca 不认这个变量，总是用自己接着的）。CCA_TEST_BIN、CCA_SUITE_BIN 一样；三样都给了就不编
	if [ -z "${CCA_HELPER:-}" ] || [ -z "${CCA_TEST_BIN:-}" ] || [ -z "${CCA_SUITE_BIN:-}" ]; then
		B=$(mktemp "${TMPDIR:-/tmp}/cca-regress-build.XXXXXX")
		( cd "$(dirname "$CCA")/cli" && cargo build --profile kit --workspace --all-targets --locked --offline --message-format=json-render-diagnostics ) > "$B" 2> "$B.log" ||
			{ tail -n 30 "$B.log" >&2; rm -f "$B" "$B.log"; echo "编不出来（cd cli && cargo build --profile kit --workspace --all-targets）" >&2; exit 1; }
		built() { sed -n "s/.*\"kind\":\[\"$1\"\][^}]*\"name\":\"$2\".*\"test\":$3[,}].*\"executable\":\"\([^\"]*\)\".*/\1/p" "$B" | tail -n 1; }   # 编在哪要问 cargo（文件名里带着哈希）
		CCA_HELPER=${CCA_HELPER:-$(built bin cca-core false)}; CCA_TEST_BIN=${CCA_TEST_BIN:-$(built bin cca-test false)}; CCA_SUITE_BIN=${CCA_SUITE_BIN:-$(built test suite true)}
		rm -f "$B" "$B.log"
	fi
	for b in "$CCA_HELPER" "$CCA_TEST_BIN" "$CCA_SUITE_BIN"; do [ -x "$b" ] || { echo "要用的程序不在：${b:-cargo 没说编在哪}" >&2; exit 1; }; done
	export CCA_HELPER CCA_TEST_BIN CCA_SUITE_BIN
	exec "$CCA_TEST_BIN" regress "$D/regress.sh" "$@"
fi
T=$CCA_SECT_BOX; H=$T/home; R=$T/router
HELPER_BIN=$CCA_HELPER; TESTBIN=$CCA_TEST_BIN
# HOST_TARGET：这台机器的目标（见 cli/src/cmd/pack.rs 的 TARGETS）
case "$(uname -m)" in arm64) HOST_TARGET=aarch64-apple-darwin ;; *) HOST_TARGET=x86_64-apple-darwin ;; esac
STUN="" STUN_PID=""   # 假的 STUN 服务器（泄露检测那一节才开）；平时 CCA_STUN 指向不通的端口：UDP 出不去，马上就知道
TMPIDS=""   # Team 的测试服务器（tm_srv 起的，11b2 起的几节用；各节自己停）
MBP=""   # 邮箱助手的假 Gmail（3b3 那一节才开）
HC=""    # 辅助程序的缓存目录（10g 测“解出来”的那几个用例才建；在这个用户的临时目录里）
trap '[ -z "$HC" ] || rm -rf "$HC"; type tm_stop_all >/dev/null 2>&1 && tm_stop_all; [ -z "$MBP" ] || kill "$MBP" 2>/dev/null; [ -z "$STUN_PID" ] || kill "$STUN_PID" 2>/dev/null; [ ! -f "$T/core/up" ] || kill "$(cat "$T/core/pid")" 2>/dev/null' EXIT
if [ "$CCA_SECT" = - ]; then   # 建最开始的那一份沙箱，一节都不跑
	bash "$D/setup.sh" "$T" >/dev/null || exit 1
	ln -sf "$TESTBIN" "$T/cca-test"   # 沙箱里的假命令经 $CCA_T/cca-test 找它
	"$TESTBIN" chromium-app "$T/fakechrome" >/dev/null || exit 1   # 默认的假 CCA Chromium.app（kit::chromefake）：run 带着 CCA_CHROMIUM_APP 指向它，绝不起真的
	"$TESTBIN" chrome-app "$T/fakechrome" "$T/cca-test" >/dev/null || exit 1   # 备用的假 Google Chrome.app（用于旧资料首次切换迁移、Intel 回退核验）
fi
cd "$T" || exit 1
# suite 的各个模块、单元测试由 cca-test regress 和各节一起排着跑，unit 一节（在最后）等它们跑完、一样一行结果。结果在这一次的目录里
UNITD="$CCA_SECT_RUN/unit"; SUITE_SEEN=""
picked() { grep -qxF -- "$1" "$UNITD/picked"; }   # picked 哪一样：这一次跑了它没有（suite 的模块名；cargo：单元测试；all：全量）
# suite_ok 模块：suite 的这个模块（tests/<模块>.rs）过了没有；out 是它的记录的最后几行（DEBUG_OUT 时附在失败的用例后面）。
# 和 tests/linux.sh 的 suite_run 一个标准：结果文件里它那一行（名字 pass|fail 通过 失败 跳过 秒）是 pass、通过的用例不止 0 个、没有失败的——
# 用例全跳过了的模块 suite 自己记的是 pass，这里不算过（一个用例都没跑成，等于没测）
suite_ok() {
	out=$(tail -n 40 "$UNITD/logs/$1.log" 2>/dev/null)
	[ "$(awk -F'\t' -v m="$1" '$1 == m { if ($2 == "pass" && $3 + 0 > 0 && $4 + 0 == 0) print "ok"; else print "no" }' "$UNITD/results.tsv" 2>/dev/null)" = ok ]
}
mod() { SUITE_SEEN="$SUITE_SEEN $1"; ! picked "$1" || ok "$2" "suite_ok $1"; }   # mod 模块 说明：它的那一行；这一次没跑它就不报
cargo_ok() { out=$(tail -n 40 "$UNITD/$1.log" 2>/dev/null); [ "$(cat "$UNITD/$1.rc" 2>/dev/null)" = 0 ]; }   # cargo_ok 哪一样：这条 cargo 命令过了没有
# 求值器不认识的写法（cca-test 的退出码 2）都记进这个文件，一节完了 cca-test regress 看它是不是空的：不然 ! cfgok '…' 这种取反的断言会
# 悄悄通过。放在沙箱外面
export CCA_TEST_TRAP="$T.trap"; : > "$CCA_TEST_TRAP"
# TIMING=文件：找慢在哪。每个 ok 记一行“距上一个 ok 几秒<TAB>调用 ok 的行号<TAB>这段时间 cca 起了几次辅助程序<TAB>sleep 了几秒<TAB>说明”；
# 次数靠 CCA_HELPER 指向的一个记数的小脚本（只在 TIMING 时用；11b 以后装着的是假发布版，它不认 CCA_HELPER，那以后的次数不记），sleep 靠 $T/bin 里的 sleep
#（cca、假命令、经假 ssh 跑的路由器端都从 PATH 找它；后台进程的也算在内）
HELPERWRAP=$CCA_HELPER
if [ -n "${TIMING:-}" ]; then
	: > "$TIMING"; : > "$T/py.count"; TIMING_PY=0
	HELPERWRAP="$T/pycount"
	# 每次记一行：py 的子命令和它的参数（长的、带换行的不记）
	printf '#!/bin/dash\nfor a in "$@"; do case $a in *"\n"*) ;; *) [ ${#a} -lt 120 ] && printf "%%s " "$a" ;; esac; done >> "%s/py.count"; echo >> "%s/py.count"\nexec "%s" "$@"\n' \
		"$T" "$T" "$HELPER_BIN" > "$HELPERWRAP"
	chmod 755 "$HELPERWRAP"
	printf '#!/bin/dash\necho "$1" >> "%s/sleep.log"\nexec /bin/sleep "$@"\n' "$T" > "$T/bin/sleep"; chmod 755 "$T/bin/sleep"; : > "$T/sleep.log"
	TIMING_T=$(perl -MTime::HiRes=time -e 'printf "%.3f", time')
fi
run() { env -i LANG=en_US.UTF-8 HOME="$H" CCA_T="$T" CCA_LOCALTIME="$T/localtime" CCA_TEST_TRAP="$T.trap" CCA_COST=off CCA_FP_AUTO=off CCA_FP_PAUSE=0 CCA_FP_AWAKE=0 CCA_SESSION_LIMIT=off CCA_RISK=off CCA_COST_LINE=off CCA_GATEWAY= CCA_RESOLV_CONF="$T/resolv.conf" CCA_STUN="${STUN:-127.0.0.1:9}" CCA_CLAUDE_APP="$T/Claude.app" CCA_CODEX_APP="$T/ChatGPT.app" CCA_GEMINI_APP="$T/Gemini.app" CCA_AGY_APP="$T/Antigravity.app" CCA_HELPER="$HELPERWRAP" CCA_RETRY_WAIT=0 CCA_DOCK_PREFS="$T/dock/dock.plist" CCA_DOCK_SETTLE=0 CCA_CHROMIUM_APP="$T/fakechrome/CCA Chromium.app" CCA_CHROME_APP="$T/fakechrome/CCA Chromium.app" CCA_SYSTEM_CHROME_APP="$T/fakechrome/Google Chrome.app" CCA_COMMERCIAL_PUBKEY="${CS_KEY:-}" CCA_HOST_MAC=none PATH="$T/bin:$H/.local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" TERM=dumb "$@"; }
rr() { env CCA_ROOT="$R" CCA_T="$T" CCA_WAIT=2 HOME="$R/root" PATH="$T/rbin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" /bin/dash "$R/etc/cca/cca-router.sh" "$@"; }
ans() { f="$T/ans.$RANDOM$RANDOM"; printf '%s\n' "$@" > "$f"; echo "$f"; }
hold_tty() { rm -f "$T/tty.fifo"; mkfifo "$T/tty.fifo"; sleep 60 > "$T/tty.fifo" & HOLD=$!; }   # 一直开着、没有内容的 fd 3（CCA_TTY="$T/tty.fifo"）：读它的等着，读不到头（测等着答案时别的事先来）
unhold_tty() { kill "$HOLD" 2>/dev/null; wait "$HOLD" 2>/dev/null; rm -f "$T/tty.fifo"; HOLD=""; }
waitfor() { local i; for i in $(seq 1 200); do grep -qF -- "$1" "$2" 2>/dev/null && return 0; sleep 0.1; done; return 1; }   # waitfor 字 文件：等文件里出现这些字（最多 20 秒：全量时几十节同时跑，5 秒里会话不一定起得来）
sl_wait() { waitfor "$@"; }   # sl_wait 字 文件：同上，等真终端里起的会话
sl_pty() {   # sl_pty 命令 [环境…]：在真的终端里（script）运行 cca 的这条命令（状态栏开着），完了建 $T/sl.done；输出在 $T/sl.log
	local c="$1"; shift; rm -f "$T/sl.done"
	{ for i in $(seq 1 300); do [ -f "$T/sl.done" ] && break; sleep 0.1; done; } |
		script -q "$T/sl.log" env -i LANG=en_US.UTF-8 HOME="$H" CCA_T="$T" CCA_LOCALTIME="$T/localtime" CCA_COST=off CCA_FP_AUTO=off CCA_SESSION_LIMIT=off CCA_RISK=off CCA_GATEWAY= CCA_RESOLV_CONF="$T/resolv.conf" CCA_STUN=127.0.0.1:9 CCA_HELPER="$HELPERWRAP" CCA_CLAUDE_APP="$T/Claude.app" CCA_CODEX_APP="$T/ChatGPT.app" CCA_GEMINI_APP="$T/Gemini.app" CCA_AGY_APP="$T/Antigravity.app" CCA_CHROMIUM_APP="$T/fakechrome/CCA Chromium.app" CCA_CHROME_APP="$T/fakechrome/CCA Chromium.app" CCA_SYSTEM_CHROME_APP="$T/fakechrome/Google Chrome.app" CCA_HOST_MAC=none CCA_RETRY_WAIT=0 "$@" \
		PATH="$T/bin:$H/.local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" TERM=dumb SL_CMD="$c" /bin/bash -c 'eval "$SL_CMD"; touch "$CCA_T/sl.done"' >/dev/null 2>&1
}
pass=0; fail=0
ok() {   # ok 说明 '断言'：断言写丢了（比如说明和断言之间少了空格，连成了一个参数）也算失败，不会空过。DEBUG_OUT=1 时失败的附上 $out 的最后几行
	if [ $# -eq 2 ] && [ -n "$2" ] && eval "$2"; then echo "PASS  $1"; pass=$((pass + 1)); else
		echo "FAIL  $1   [${2:-没有断言}]"; fail=$((fail + 1))
		[ -z "${DEBUG_OUT:-}" ] || ok_why "$2"
	fi
	if [ -n "${TIMING:-}" ]; then
		local now n s
		now=$(perl -MTime::HiRes=time -e 'printf "%.3f", time'); n=$(wc -l < "$T/py.count")
		s=$(awk '{ s += $1 } END { printf "%.1f", s }' "$T/sleep.log"); : > "$T/sleep.log"
		printf '%s\t%s\t%s\t%s\t%s\n' "$(perl -e "printf '%.2f', $now - $TIMING_T")" "${BASH_LINENO[0]}" $((n - TIMING_PY)) "$s" "$1" >> "$TIMING"
		TIMING_T=$now TIMING_PY=$((n))
	fi
}
ok_why() {   # DEBUG_OUT 时：$out 的最后几行，和断言里（按顶层的 && 拆开）第一个不成立的那一段
	local part
	printf '%s\n' "${out:-}" | tail -n 25 | sed 's/^/      | /'
	while IFS= read -r -d '' part; do
		eval "$part" >/dev/null 2>&1 || { printf '      ✗ %s\n' "$part"; break; }
	done < <("$TESTBIN" split-and "$1")
}
edit_table() { "$TESTBIN" edit --indent 2 --unicode "j=${2:-$H/.cca/accounts.json}" "$1"; }   # [账号表]
RC="$R/etc/openclash/custom.yaml"
nl_() { ruby -ryaml -e 'c=YAML.load_file(ARGV[0]); print((c["listeners"]||[]).count { |l| l["name"].start_with?("cca-") })' "$RC"; }
first() { ruby -ryaml -e 'c=YAML.load_file(ARGV[0]); g=(c["proxy-groups"]||[]).find { |x| x["name"]==ARGV[1] }; print(g ? g["proxies"][0] : "-")' "$RC" "$1"; }
sel() { cat "$R/sel/$1" 2>/dev/null || echo -; }
unlisten() { grep -vx "$1" "$R/listening" > "$R/l.tmp"; mv "$R/l.tmp" "$R/listening"; }   # 路由器上这个端口不再监听
reloads() { grep -c '^RELOAD' router.log 2>/dev/null || echo 0; }
restarts() { grep -c '^RESTART' router.log 2>/dev/null || echo 0; }   # OpenClash 重启（假的 init 脚本记的）
cfgv() { "$TESTBIN" val -f "c=$H/.cca/config.json" -- "$1"; }
cfgok() { "$TESTBIN" check -f "c=$H/.cca/config.json" -- "$1"; }   # config.json（c）满足条件
tblok() { "$TESTBIN" check -f "t=${2:-$H/.cca/accounts.json}" -- "$1"; }   # 账号表（t）满足条件
# 图形界面（cca App）的接口（macos/PROTOCOL.md）：gj = cca _gui …；jok 断言 stdin 的 JSON；事件文件（CCA_EVENTS）的断言
gj() { run cca _gui "$@" </dev/null 2>/dev/null; }
jok() {   # jok '条件' < JSON：stdin 的 JSON（d）满足条件。条件里 tab("accounts.json") 读 ~/.cca 里的文件（保持键的顺序），cfg 是 config.json，
          # acct(工具序号, 键) 是 _gui state 里的账号，uacct(键) 是 usage --json 里的账号；has(对象, {…})：对象里有这几个键、值一样，别的键不管
	"$TESTBIN" jok "$1" "$H/.cca"
}
evq() { "$TESTBIN" evq "$T/ev.jsonl" "$1"; }   # 事件文件里有一条（e）满足条件
evn() { grep -c "\"ev\":\"$1\"" "$T/ev.jsonl"; }   # 这种事件有几条
runev() { : > "$T/ev.jsonl"; run CCA_EVENTS="$T/ev.jsonl" "$@" </dev/null; }   # 带事件文件运行（stdin 不是终端：App 就是这样调的）
# 提问会话（PROTOCOL 4.6）：sess 扮演 App 带着答案跑一个流程，asks、lastres、evbefore 看它的事件文件（10g 的恢复默认别名、10h 起的几节都用）
sess() {   # sess 答案JSON [驱动的参数…] -- 命令…：带答案管道运行，stdin 接 /dev/null（App 就是这样开流程的）
	local a="$1"; shift
	: > "$T/ev.jsonl"
	printf '%s' "$a" > "$T/sess.answers"
	run CCA_EVENTS="$T/ev.jsonl" CCA_PROMPT=1 "$TESTBIN" gui-session "$T/ev.jsonl" "$T/sess.answers" "$@" </dev/null
}
asks() { "$TESTBIN" val -s "a1=$T/ev.jsonl" '" ".join(e["q"] for e in map(json.loads, open(a1)) if e.get("ev") == "ask")'; }   # 问过的题号，按顺序
lastres() { "$TESTBIN" val -s "a1=$T/ev.jsonl" '([e["code"] for e in map(json.loads, open(a1)) if e.get("ev") == "result"] or [""])[-1]'; }   # 最后一个 result 事件的 code（App 照它收场）
evbefore() { "$TESTBIN" check -s "a1=$T/ev.jsonl" -s "a=$1" -s "b=$2" 'ev=[e["ev"] + ":" + str(e.get("code")) for e in map(json.loads, open(a1)) if e.get("ev") in ("fail", "result")]; a in ev and b in ev and ev.index(a) < ev.index(b)'; }   # evbefore fail:码 result:码：两条都有、前一条在前（做完了、带着提醒：提醒在结果前面）
claude_device() { "$TESTBIN" val -f "d=$1/claude/.claude.json" 'd["userID"] + ":" + d["machineID"]'; }
# Team 的服务器（真的：辅助程序的 team-server --mode team，127.0.0.1 上、测试证书）和照 server/README.md 独立实现的那一头
# （tests/kit/spec.rs，经 cca-test spec 调；不用 cca 的代码：扮演管理员、别的设备）。11b2 起的几节都用；各节自己起、自己停（tm_stop），退出时停掉还开着的
tm_cert() { mkdir -p "$1"; openssl ecparam -name prime256v1 -genkey -noout -out "$1/key.pem" 2>/dev/null; openssl req -new -x509 -key "$1/key.pem" -subj /CN=cca-team -days 2 -out "$1/cert.pem" 2>/dev/null; }
tm_srv() {   # tm_srv 目录 根公钥 [端口 [服务器的别的参数…]]：起一台 Team 的服务器（证书在 目录/cert.pem；状态文件 目录/state.json 留着，
	           # 重启后接着用；实际的端口写在 目录/port），进程号在 TMPID
	local dir=$1 root=$2 port=${3:-0} i
	shift 2; [ $# -eq 0 ] || shift
	rm -f "$dir/port"
	"$HELPER_BIN" team-server --mode team --team-root "$root" --listen "127.0.0.1:$port" --port-file "$dir/port" \
		--cert "$dir/cert.pem" --key "$dir/key.pem" --state "$dir/state.json" "$@" >>"$dir/log" 2>&1 &
	TMPID=$!; TMPIDS="$TMPIDS $TMPID"
	for i in $(seq 1 50); do [ -s "$dir/port" ] && return 0; sleep 0.1; done; return 1
}
tm_stop() {   # tm_stop 进程号…：停掉 tm_srv 起的服务器
	local p
	for p in "$@"; do kill "$p" 2>/dev/null; wait "$p" 2>/dev/null; TMPIDS=$(printf '%s\n' $TMPIDS | grep -vx "$p" | tr '\n' ' '); done
}
tm_stop_all() {   # 退出时：停掉还开着的（接着别的节跑时 TMPIDS 里有那一节停掉了的，那个进程号可能早就是别的进程了：只停这个沙箱里起的服务器）
	local p
	for p in $TMPIDS; do ps -o command= -p "$p" 2>/dev/null | grep -qE -- "(--(state|data-dir)|stripe-fake) $T/" && kill "$p" 2>/dev/null; done
	TMPIDS=""
}
tm_pin() { printf 'sha256//%s' "$(openssl x509 -in "$1/cert.pem" -pubkey -noout | openssl pkey -pubin -outform der | openssl dgst -sha256 -binary | base64)"; }   # 和部署时一样用 openssl 算
tm_spec() {   # tm_spec 操作 参数…：照文档独立实现的那一头（tests/kit/spec.rs，不用 cca 的代码）。各个操作怎么做见 tests/tool/spec.rs：
	# join 邀请链接 密钥文件 端口 [名字]：一台设备拿这个邀请加入（名字默认 dan-air）、同步配置、验签、解开；打印 给了哪些账号 和 节点的名字
	# doc 邀请链接 密钥文件 端口：加入了的那一头再取一次、验签、解开；打印 安装客户端用的节点、节点的名字 和 序号
	# get 邀请链接 密钥文件 端口：再取一次（状态码；被移除了是 403）
	# admin 根密钥 端口 地址 指纹 那串随机数 序号 名字 节点 [lock]：给那串随机数的设备存一份配置（alice 走这个节点；lock：alice 叫 team-1，锁定别名）
	# put 根密钥 端口 地址 指纹 那串随机数 序号 名字 'JSON' [签名的密钥]：同上，配置照 JSON 改（accounts、aliases、nodes、install_node、
	# salt……）；写了签名的密钥时配置拿它签（不是根密钥签的：像服务器被人冒充，存上去的请求照样是管理员签的）
	# admin、put 序号是 1 时先发邀请，打印邀请链接。revoke 根密钥 端口 那串随机数：移除那台设备，打印状态码
	"$TESTBIN" spec "$@"
}
tm_fake() {   # tm_fake 名字 '配置 JSON' [编号]：直接写一个这台设备加入了的 Team（没接服务器：像同步配置以后的样子，只是不联网），打印它的编号。
	            # 配置的样子照 cmd/team/doc.rs 的 doc_problems；不验签（同步时才验，辅助程序读的是验过的那一份）。没写编号是 4f4f…（再写一次是换掉
	            # 它的配置），写了别的是另一个 Team（排在后面）
	"$TESTBIN" spec tm-fake "$H/.cca/teams" "$1" "$2" ${3:+"$3"}
}
# 几节都用的。各节不是一条直线（谁接着谁见下面的 after）：一节里定义的只有接着它的那几节看得到，不止一支要用的放在这里
X="$H/.codex"; CX="$H/.cca/codex.json"; AGJ="$H/.cca/agy.json"; L="$H/Applications"   # 共享的 ~/.codex，Codex、Antigravity 的账号表，启动器
VER=$(sed -n 's/^VERSION="\(.*\)"$/\1/p' "$CCA")
GF="$CCA_SECT_RUN/guifx"   # cca 的真实输出（_gui hello / state / live、--json、事件、提问）存在这里：10h.app 交给 App 的契约测试解码
S1=sk-test-AAAA1111; S2=sk-test-BBBB2222; S3=sk-test-CCCC3333   # 第三方 API 账号的 key
R1=sk-ant-api03-REFtest0123456789abcdWXYZ; R2=sk-ant-api03-REFtest9876543210zyxwQRST   # 官方账号记下备查的 key
ours() {   # ours 模式：命令行对得上、是这一份沙箱的进程号。各节、suite 同时跑，别的沙箱里也有命令行一模一样的（mail-watch alice@example.com）：
	# 环境变量里的 HOME 在别处、命令行里写着别的沙箱的不算。系统自带的程序（/bin/sh）看不到环境变量：两样都没有的照旧算，宁可多等也不让检查空过
	local p e
	for p in $(pgrep -f -- "$1"); do
		e=$(ps -Eww -o command= -p "$p" 2>/dev/null)
		case "$e" in "") continue ;; *"$T/"*) ;; *" HOME="*|*/cca-test.*|*/cca-suite.*) continue ;; esac
		echo "$p"
	done
}
gone() { local i; for i in 1 2 3 4 5 6 7 8 9 10; do [ -n "$(ours "$1")" ] || return 0; sleep 0.2; done; return 1; }   # 进程都退出了（只看这一份沙箱的）
fpof() { printf '%s' "$1" | shasum -a 256 | cut -c1-16; }   # 节点的摘要（node_fp）：类型|服务器|端口|TLS 域名
FPA=$(fpof 'ss|192.0.2.1|8388|'); FPB=$(fpof 'ss|192.0.2.2|8388|'); FPD=$(fpof 'ss|192.0.2.4|8388|')
ln -sf /usr/share/zoneinfo/Asia/Taipei "$T/localtime.tpe"
em() { run CCA_LOCALTIME="$T/localtime.tpe" "$@"; }   # 这台 Mac 换到台北（沙箱里平常在洛杉矶，和假的出口一样）
SRC="$R/etc/openclash/config/custom.yaml"   # OpenClash 选用的配置文件
oc_restart() { env CCA_ROOT="$R" CCA_T="$T" PATH="$T/rbin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" /bin/sh "$R/etc/init.d/openclash" restart; }
node_rn() { sed -i '' "s/{name: $1, type: ss, server: $2,/{name: $3, type: ss, server: $4,/" "$SRC"; }   # 改 OpenClash 自己的配置里节点的名字、地址
SCD="$R/etc/ShellCrash"; SCR="$R/tmp/ShellCrash/config.yaml"   # ShellCrash 的主目录、运行配置
sc_restart() { env CCA_ROOT="$R" CCA_T="$T" PATH="$T/rbin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" /bin/sh "$SCD/start.sh" restart; }
kcd() { ls -d "$T/keychain/${2:-cca-api-}$1-"* 2>/dev/null | head -n 1; }   # 钥匙串里这个账号的条目（目录里一个服务商一个文件）[服务名前缀]
kc() { local d; d=$(kcd "$1" "${2:-}"); [ -n "$d" ] && cat "$d"/* 2>/dev/null; }
kch() { local d; d=$(kcd "$1"); [ -n "$d" ] && ls "$d"; }   # 存它的服务商（接口的域名）
lastline() { grep "^$1: " "${2:-claude.log}" | tail -n 1; }   # [日志]
lastenv() { grep "^ENV: " claude.log | tail -n 1; }   # 最后一次启动 claude 的环境变量那一行
hookless() {   # hookless "ARGS 那一行" 账号目录：--settings 是记下会话的 hook（只有 SessionStart 回调 cca _session-start 这个账号目录名）时打印去掉它的那一行，别的打印 BAD。cca 自己的「做完了 / 在等你」那三个钩子（这台 Mac 上弹通知时带着）先去掉
	"$TESTBIN" fx hookless "$1" "$(basename "$2")"   # 三层都没有别的键、别的项；command 照 shlex 拆开，第一段（cca 的路径）不看：目录名没有要引的字符时不带引号（和 shlex.quote 一样）
}
trust_ok() {   # trust_ok .claude.json 目录…：每个目录在 projects 里都是 {"hasTrustDialogAccepted": true, …}
	"$TESTBIN" check 'p=json.load(open(argv[0])).get("projects", {}); all(isinstance(p.get(d), dict) and p[d].get("hasTrustDialogAccepted") is True for d in argv[1:])' "$@"
}
setoa() {   # setoa .claude.json 字段=值…：改 oauthAccount（套餐、accountUuid）
	"$TESTBIN" edit --indent 2 j="$1" 'oa = j.setdefault("oauthAccount", {}); [oa.update([kv.split("=", 1)]) for kv in argv]' "${@:2}"
}
canned() {   # canned 邮箱 5小时% 本周% [订阅] [额外的窗口 JSON]：假 claude 给这个账号的 get_usage 回应
	mkdir -p "$T/usage"
	# 5 小时的窗口 2 小时 13 分 30 秒以后重置，本周的 3 天 5 小时以后；seven_day_opus、seven_day_sonnet 是 null；额外的窗口并进 rate_limits
	"$TESTBIN" fx claude-usage "$T/usage/$1.json" "$2" "$3" "${4:-max}" "${5:-}"
}
fable='"model_scoped": [{"display_name": "Fable", "utilization": 6, "resets_at": "2099-01-01T00:00:00Z"}], "weekly_scoped_shares": [{"limit_index": 1, "used_percent_of_weekly": 3, "allowance_percent_of_weekly": 50}]'
clast() { lastline "$1" codex.log; }
cedit() { edit_table "$1" "$CX"; }
ckc() { kc "$1" cca-codex-api-; }
ccanned() {   # ccanned 邮箱 5小时% 本周% [套餐] [剩余重置次数]：假 app-server 给这个账号的 account/rateLimits/read 回应；
	            # 不给剩余重置次数就是旧版本的 codex（回应里没有 rateLimitResetCredits）
	mkdir -p "$T/codex_usage"
	"$TESTBIN" edit --or-empty j="$T/codex_usage/$1.json" 'five, week, plan, resets = int(argv[0]), int(argv[1]), argv[2], argv[3]
now = int(time.time())
rl = {"limitId": "codex", "primary": {"usedPercent": five, "windowDurationMins": 300, "resetsAt": now + 2 * 3600 + 13 * 60 + 30},
      "secondary": {"usedPercent": week, "windowDurationMins": 10080, "resetsAt": now + 3 * 86400 + 5 * 3600},
      "credits": {"hasCredits": True, "unlimited": False, "balance": "12.5"}, "planType": plan}
other = {"limitId": "codex_other", "limitName": "GPT-5-Pro", "primary": None,
         "secondary": {"usedPercent": 30, "windowDurationMins": 10080, "resetsAt": now + 86400 * 2}}
j = {"rateLimits": rl, "rateLimitsByLimitId": {"codex": rl, "codex_other": other}}
j.update({"rateLimitResetCredits": {"availableCount": int(resets), "credits": [
        {"id": "rc-%d" % i, "resetType": "codexRateLimits", "status": "available", "grantedAt": now - 86400,
         "expiresAt": now + 30 * 86400, "title": None, "description": None} for i in range(int(resets))]}} if resets else {})' "$2" "$3" "${4:-plus}" "${5:-}"
}
alast() { lastline "$1" agy.log; }
agy_noperm() { sed 's/, "permissions": {[^}]*}}/}/; s/ --settings {"permissions": {[^}]*}}//'; }   # 去掉 --settings 里 cca 加的 permissions（挡住登录凭证的 deny，另有用例）
snap() { ( cd "$H/.cca" && find . -type f ! -path '*/chrome/*' ! -path '*/desktop/*' ! -name 'cm-*' ! -name '*.lock' | LC_ALL=C sort | while IFS= read -r f; do printf '%s ' "$f"; shasum < "$f"; done ) | shasum; }   # ~/.cca 里文件的摘要
waitmark() { local i; for i in $(seq 1 100); do [ "$(ls "$1"/cli-*.json 2>/dev/null | wc -l)" -ge "${2:-1}" ] && return 0; sleep 0.1; done; return 1; }   # 等账号目录里出现几份会话登记（默认 1 份）
marks() { ls "$1"/cli-*.json 2>/dev/null | sed 's/.*cli-\([0-9]*\)\.json$/\1/'; }   # 登记的进程号，一行一个
pstart() { "$TESTBIN" pstart "$1"; }   # 进程的启动时间戳（和 cca 一样的算法）
mark() { "$TESTBIN" run 'd,t,i,p,s=argv[0:5]; print(json.dumps({"v":1,"tool":t,"id":i,"pid":int(p),"started":int(s),"since":time.time()}), end="")' "$@" > "$1/cli-$4.json"; }   # mark 账号目录 工具 账号目录名 进程号 启动时间戳：手写一份登记
tsum() { shasum < "$H/.cca/accounts.json"; }   # 账号表的摘要
fakerun() {   # fakerun Claude|ChatGPT 参数…：真的在跑的一个假的桌面 App（名字、命令行像真的，开着资料目录里的 Local State），进程号在 FAKEPID
	local bin="$T/fakerun/Contents/MacOS/$1"; shift
	mkdir -p "${bin%/*}"
	cat > "$bin" <<'SH'
#!/bin/bash
for arg in "$@"; do
	case "$arg" in --user-data-dir=*) exec 8<"${arg#*=}/Local State" ;; esac
done
sleep 30
SH
	chmod 755 "$bin"; "$bin" "$@" & FAKEPID=$!
}
costlog() {   # costlog 家目录 写法…：往会话记录里写折合金额要读的那几份（tests/tool/fx.rs 的 costlog；时刻都是相对现在的）
	# init：~/.claude/projects/-cost/s-cost-1.jsonl（session-owner 是 u-alice-0001 / org-1；一句 2 天前的提问 SECRET-PROMPT-TEXT；回复 mc1：2 天前 claude-opus-5-5 进 1000 出 100，
	#       mc2：1 天前 claude-sonnet-5-4[1m] 进 2000 出 1000（价格表里没有的版本：按 claude-sonnet-5 估算；同一条写了两行），mc3：1 小时前 claude-new-9 进 10 出 10）、s-cost-0.jsonl（没有 session-owner（旧版本）；mc4：3 小时前
	#       claude-opus-5-5 进 1000 出 100）、~/.codex/sessions/2026/11/12/rollout-cost.jsonl（th-cost / user-dave-0001 / openai，gpt-6-astra，两条一样的 token_count：进 10000（缓存 8000）出 500）
	# more：s-cost-1.jsonl 后面追加 mc5：10 分钟前 claude-opus-5-5 进 1000 出 100
	# dave：最后一个参数（Codex 的 auth.json）：id_token 里补上用户 id（chatgpt_user_id 是 user-dave-0001；真的 id_token 有它）
	# init 最早的那条回复在 2 天前。统计按整点记小时：它落在当地 0 点开始的那一小时里时（现在是 0 点多），那一天从头就有记录、不算
	# partial（PROTOCOL 2.2），下面「cca cost 账号 --days」查的「*」就没有了。这时 init 的“现在”往前挪一小时（CCA_TEST_NOW，几条之间差多少不变）
	local now=${CCA_TEST_NOW:-$(date +%s)}
	case " $* " in *" init "*) [ "$(date -r $((${now%.*} - 172800)) +%H)" != 00 ] || now=$((${now%.*} - 3600)) ;; esac
	CCA_TEST_NOW=$now "$TESTBIN" fx costlog "$@"
}
# 一节的写法：if sect 名字 [after 哪一节] [with 哪几节…]; then … fi，if 和 fi 都顶格，各节之间不放别的。谁接着谁由 cca-test regress 读
# 这些行来排（tests/tool/regress/plan.rs）：after 是接着哪一节跑完以后的沙箱跑（那时各节新设的变量、函数也带着），不写是上面那一节，
# after - 是刚建好的；with 是还要等这几节跑完（要用它们存在 $CCA_SECT_RUN/guifx 里的东西）。后台进程不带到下一节：一节完了还没退出的会被停掉。
# 一节太长、里面几段互不相干的，拆成几份同时跑：名字是 节.哪一段（10f3.lim 接着 10f3）；点名 10f3 就是它和 10f3.* 都跑。
# 用到的变量、函数要么在开头这一段，要么是它自己、它接着的那一串里定义的（11 里有一条 lint 查）：不然取反的断言（! grep …）会悄悄通过
SECT_ON="" SECT_STATE="$CCA_SECT_RUN/state/$CCA_SECT"
sect() {
	[ -z "$SECT_ON" ] || sect_end   # 这一节跑完、到了下一节
	[ "$1" = "$CCA_SECT" ] && SECT_ON=1
}
sect_end() {   # 各节新设的变量、新定义的函数存下来（接着它的那几节从这里起），连同过了几条、没过几条；退出
	local _v _names="" _fns=""
	for _v in $(compgen -v); do case "$_BASE _v _names _fns " in *" $_v "*) ;; *) _names="$_names $_v" ;; esac; done
	for _v in $(compgen -A function); do case "$_BASEF" in *" $_v "*) ;; *) _fns="$_fns $_v" ;; esac; done
	mkdir -p "$SECT_STATE"
	{ [ -z "$_fns" ] || declare -f $_fns; } > "$SECT_STATE/fns"
	{ [ -z "$_names" ] || declare -p $_names; } > "$SECT_STATE/vars" 2>/dev/null
	echo "$pass $fail" > "$CCA_SECT_RUN/sect/$CCA_SECT"
	exit 0
}
_BASE=" $(compgen -v | tr '\n' ' ')"   # 到这里为止就有的变量、函数：不用存，每一节自己都有
_BASEF=" $(compgen -A function | tr '\n' ' ')"
[ ! -f "$SECT_STATE/in/vars" ] || { . "$SECT_STATE/in/vars"; . "$SECT_STATE/in/fns"; } 2>/dev/null   # 顶层 source：declare 出来的才是全局的
if sect 1 after -; then
# 1. 安装 + 第一个账号：建端口池需要一次重载，先征求同意
out=$(run CCA_TTY="$(ans y 192.0.2.10 '' '' '1 2 3 4' y 1 alice@example.com '' 1 y)" bash "$CCA" install 2>&1)
ok "install：新增第一个账号前问加哪种（三种都列、默认 Claude Code，终端里列编号；三个命令都装着时说明里不提安装），选 1 是 Claude Code" 'printf "%s" "$out" | grep -q "添加哪种账号？" && printf "%s" "$out" | grep -q "1\. Claude：Anthropic 的账号（Claude Pro、Max 这些套餐）" && printf "%s" "$out" | grep -q "2\. ChatGPT：OpenAI 的账号" && printf "%s" "$out" | grep -q "3\. Gemini：Google 账号" && printf "%s" "$out" | grep -q "选择编号 \[1\]" && ! printf "%s" "$out" | grep -q "还没装" && tblok "\"alice@example.com\" in t"'
ok "install：从路由器的节点里选可选节点" '"$TESTBIN" check -f "j=$H/.cca/config.json" "j[\"nodes\"]==[\"US-A\",\"US-B\",\"US-C\",\"US-D\"]" && printf "%s" "$out" | grep -q "账号可选的出口节点：US-A、US-B、US-C、US-D"'
ok "install：建端口池前先问，提示重载约 20 秒" 'printf "%s" "$out" | grep -q "约 20 秒，期间局域网的新连接会中断"'
ok "install：8 个槽位 7901-7908，CCA-1 默认 US-A，空槽位默认 REJECT" '[ "$(nl_)" = 8 ] && [ "$(first CCA-1)" = US-A ] && [ "$(first CCA-8)" = REJECT ] && [ "$(sel CCA-1)" = US-A ]'
ok "install：只重载了一次" '[ "$(reloads)" = 1 ]'
ok "install：同时建好 cxa（等于 cca codex），是指向同目录 cca 的相对链接" '[ "$(readlink "$H/.local/bin/cxa")" = cca ] && printf "%s" "$out" | grep -q "以后可以直接用 cxa 代替 cca codex：cxa @别名 直接启动"'
ok "install：同时建好 aga（等于 cca agy），也是相对链接；说明里提 aga usage 查额度" '[ "$(readlink "$H/.local/bin/aga")" = cca ] && printf "%s" "$out" | grep -q "以后可以直接用 aga 代替 cca agy：aga @别名 直接启动，aga usage 查额度"'
"$TESTBIN" val --json -s sha="$("$TESTBIN" fx sha1 alice@example.com)" '{"base": 7900, "slots": 8, "nodes": ["US-A", "US-B", "US-C", "US-D"], "accounts": [{"slot": 1, "name": "alice-example-com-" + sha[:6], "node": "US-A"}]}' > "$T/accounts.golden"
ok "install：路由器上的账号表和以前的版本逐字节一样（只有 Claude 账号时它变了，已安装的机器都会重新部署路由器端）" 'cmp -s "$T/accounts.golden" "$R/etc/cca/accounts.yaml"'
ok "install：钩子 / cron / sysupgrade" 'grep -q ">>> cca >>>" "$R/etc/openclash/custom/openclash_custom_overwrite.sh" && grep -q ensure "$R/etc/crontabs/root" && grep -qx /etc/cca/ "$R/etc/sysupgrade.conf"'
AD=$(ls -d "$H"/.cca/accounts/alice-example-com-*); alice_device=$(claude_device "$AD")
ok "install：未登录时已生成账号自己的设备标识" 'printf "%s\n" "$alice_device" | grep -Eq "^[0-9a-f]{64}:[0-9a-f]{64}$" && [ -f "$AD/device.json" ]'

fi
if sect 2; then
# 2. 再加账号（邮箱、别名分两行填）：不重载，API 切换
out=$(run CCA_TTY="$(ans bob@example.com 工作 2)" cca add 2>&1)
ok "add bob：不重载，CCA-2 经 API 切到 US-B，文件里默认顺序同步更新" '[ "$(reloads)" = 1 ] && [ "$(sel CCA-2)" = US-B ] && [ "$(first CCA-2)" = US-B ]'
ok "add：邮箱和别名分两行，账号表的键是 别名(邮箱)" 'printf "%s" "$out" | grep -q "登录邮箱：" && printf "%s" "$out" | grep -q "别名（可选，回车跳过）：" && grep -q "\"工作(bob@example.com)\": \"US-B\"" "$H/.cca/accounts.json" && printf "%s" "$out" | grep -q "已添加 工作（bob@example.com），出口 US-B"'
BD=$(ls -d "$H"/.cca/accounts/bob-example-com-*); bob_device=$(claude_device "$BD")
ok "不同账号：userID 和 machineID 都独立" '[ "${alice_device%:*}" != "${bob_device%:*}" ] && [ "${alice_device#*:}" != "${bob_device#*:}" ]'
out=$(run CCA_TTY="$(ans alice@example.com nope carol@example.com '工 作' 'a(b)' 工作 小号 3)" cca add 2>&1)
ok "add：重复邮箱、不像邮箱、别名带空格/括号/重名都会说明原因并重填" 'printf "%s" "$out" | grep -q "这个邮箱已经添加过了：alice@example.com" && printf "%s" "$out" | grep -q "这不像邮箱地址" && printf "%s" "$out" | grep -q "别名里不能有空格" && printf "%s" "$out" | grep -q "别名「工作」已经用在 工作（bob@example.com） 上了" && grep -q "\"小号(carol@example.com)\"" "$H/.cca/accounts.json"'
ok "add 选节点：注明已被哪些账号使用（有别名的写别名），默认选中第一个还没人用的 US-C" 'printf "%s" "$out" | grep -qE "1\. US-A +已被 alice@example.com 使用$" && printf "%s" "$out" | grep -qE "2\. US-B +已被 工作 使用$" && printf "%s" "$out" | grep -q "选择节点编号 \[3\]"'
m=$(run CCA_TTY="$(ans q)" cca 2>&1)
ok "菜单：别名、邮箱分两列，没有别名的别名列留空" 'printf "%s" "$m" | grep -q "1\. *alice@example.com   未登录" && printf "%s" "$m" | grep -q "2\. 工作   bob@example.com     未登录"'
run CCA_TTY="$(ans)" cca web 小号 >/dev/null 2>&1
ok "web：没登录时先用账号邮箱登录（登录页预填），再打开 claude.ai" 'grep -q "ARGS: auth login --claudeai --email carol@example.com" claude.log && grep -q "https://claude.ai/" open.log'
ok "时区跟出口：账号的 Chrome（登录时 Claude Code 经 BROWSER 回调 cca _browser 打开的也一样）经 open --env 带上出口所在地的时区；Chrome 的环境读不回来（假的 ps -E 照真的什么都不给），记下的是交给它的那个，网址照样交过去" '[ -n "$(grep -F "[about:blank]" open.log)" ] && [ -z "$(grep -F "[about:blank]" open.log | grep -vF "[--env] [TZ=America/Los_Angeles] [--args]")" ] && grep -q "\"tz\": \"America/Los_Angeles\"" "$(ls -d "$H"/.cca/accounts/carol-example-com-*)/browser-runtime.json"'
run CCA_TTY="$(ans y)" cca rm 小号 >/dev/null 2>&1

fi
if sect 3 after 1; then
# 3. 登录 + 启动 + 出口检测
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1; rc=$?
ok "alice：预填邮箱登录 → 启动，退出码透传" '[ $rc -eq 3 ] && grep -q "ARGS: auth login --claudeai --email alice@example.com" claude.log'
ok "Claude 登录时已读到固定设备标识，退出同步不改变" 'grep -qF "LOGIN-DEVICE $alice_device @ $AD/claude" claude.log && [ "$(claude_device "$AD")" = "$alice_device" ]'
ok "alice：出口检测经 :7901（trace + iprisk）" 'grep -q "CURL via :7901 https://ip.net.coffee/api/iprisk/203.0.113.1" curl.log'

fi
if sect 3b after 2; then
# 3b. 有别名的账号：按邮箱登录；只改别名不换账号目录、不重新登录、端口和"上次使用"跟着走
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1   # alice 先登录好（登录本身在 3 里测）：接着这一节的几节都用她
run CCA_TTY="$(ans)" cca @工作 --version >/dev/null 2>&1
d1=$(grep "^ENV: " claude.log | tail -n 1 | sed 's/.*CLAUDE_CONFIG_DIR=\([^ ]*\).*/\1/')
ok "别名(邮箱)：用邮箱预填登录，账号目录按邮箱命名" 'grep -q "ARGS: auth login --claudeai --email bob@example.com" claude.log && case "$d1" in */bob-example-com-*/claude) true ;; *) false ;; esac'
n_login=$(grep -c "ARGS: auth login" claude.log)
edit_table 'j["副号(bob@example.com)"] = j.pop("工作(bob@example.com)")'
run CCA_TTY="$(ans)" cca @副号 --version >/dev/null 2>&1; rc=$?
d2=$(grep "^ENV: " claude.log | tail -n 1 | sed 's/.*CLAUDE_CONFIG_DIR=\([^ ]*\).*/\1/')
ok "改别名：同一个账号目录、不重新登录、端口仍是 7902、上次使用跟着改" '[ $rc -eq 3 ] && [ "$d1" = "$d2" ] && [ "$(grep -c "ARGS: auth login" claude.log)" = "$n_login" ] && "$TESTBIN" check -f "c=$H/.cca/config.json" "c[\"ports\"].get(\"副号(bob@example.com)\")==7902 and c[\"last\"]==\"副号(bob@example.com)\""'
out=$(run CCA_TTY="$(ans)" cca login 副号 2>&1); rc=$?
ok "Claude 改别名、退出再登录：设备标识保持不变" '[ $rc -eq 0 ] && [ "$(claude_device "$BD")" = "$bob_device" ] && [ "$(grep -cF "LOGIN-DEVICE $bob_device @ $BD/claude" claude.log)" = 2 ]'
: > open.log
run CCA_ACCOUNT='副号(bob@example.com)' "$H/.cca/bin/open-url" 'https://claude.com/cai/oauth/authorize?code=true&client_id=c&state=s' >/dev/null 2>&1
run CCA_ACCOUNT='副号(bob@example.com)' "$H/.cca/bin/open-url" 'https://claude.com/cai/oauth/authorize?code=true&login_hint=x%40y.z' >/dev/null 2>&1
run CCA_ACCOUNT='副号(bob@example.com)' "$H/.cca/bin/open-url" 'https://example.com/a?b=1' >/dev/null 2>&1
ok "会话里 /login 打开的登录地址没带邮箱时补上 login_hint，其它地址原样打开" 'grep -q "authorize?code=true&client_id=c&state=s&login_hint=bob%40example.com" open.log && grep -q "login_hint=x%40y.z\]" open.log && [ "$(grep -c login_hint open.log)" = 2 ] && grep -q "https://example.com/a?b=1\]" open.log'

fi
if sect 3b2; then
# 3b2. 服务器上登录（Linux 上没有账号专属的 Chrome；CCA_REMOTE_LOGIN=1 在 macOS 上模拟）：claude 照常在这里登录、开本机的回调，
# 它要打开的登录网址经 BROWSER 交给 cca，cca 写成一行 cca login-page 命令（Mac 上运行它打开登录页）；贴回来的验证码核对过 state
# 才转给本机的回调（不经代理），换 token 照常经账号的端口。假 claude 在 $T/oauth_flow 存在时照真的走（内容是这次的 state）
echo st-remote1 > "$T/oauth_flow"; : > open.log
out=$(run CCA_REMOTE_LOGIN=1 CCA_TTY="$(ans good-1 'good-1#st-wrong' 'good-1#st-remote1')" cca login alice 2>&1); rc=$?
ok "服务器上登录：给出在 Mac 上运行的一行（账号写邮箱、带上节点和它的地址摘要，网址是 claude 本机回调的那个），不在这台机器上开浏览器" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "  cca login-page alice@example.com --node US-A --node-id $FPA '\''https://claude.com/cai/oauth/authorize?" && printf "%s" "$out" | grep -q "redirect_uri=http%3A%2F%2Flocalhost%3A[0-9]*%2Fcallback.*state=st-remote1" && ! grep -q oauth open.log'
ok "服务器上登录：贴的不是 code#state、state 对不上都不转（重新问），对的转给本机的回调；换 token 经账号的端口，登录好了" 'printf "%s" "$out" | grep -q "认不出验证码" && printf "%s" "$out" | grep -q "state 对不上" && [ "$(grep -c "^OAUTH-EXCHANGE" claude.log)" = 1 ] && grep -q "OAUTH-EXCHANGE code=good-1 https_proxy=http://192.0.2.10:7901" claude.log && grep -q "LOGIN alice@example.com @ $AD/claude" claude.log && printf "%s" "$out" | grep -q "已重新登录"'
echo st-remote2 > "$T/oauth_flow"
out=$(run CCA_REMOTE_LOGIN=1 CCA_TTY="$(ans '')" cca login 副号 2>&1); rc=$?
ok "服务器上登录：有别名的账号带上别名（Mac 上还没有它时照这个别名加上）；直接回车取消，本机等着回调的 claude 跟着停掉" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "  cca login-page bob@example.com --alias '\''副号'\'' --node US-B --node-id $FPB '\''https://claude.com/" && printf "%s" "$out" | grep -q "已取消登录" && gone "$T/fake_oauth"'
echo st-remote3 > "$T/oauth_flow"
out=$(run CCA_REMOTE_LOGIN=1 CCA_TTY="$(ans 'bad-3#st-remote3')" cca login alice 2>&1); rc=$?
ok "服务器上登录：验证码换不到 token（过期、用过了）：照 claude 的原话说，没登录上" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "登录没有成功：Login failed: Request failed with status code 400" && gone "$T/fake_oauth"'
echo st-remote4 > "$T/oauth_flow"
out=$(run CCA_REMOTE_LOGIN=1 CCA_TTY="$(ans 'http://localhost:1/callback?code=good-4&state=st-remote4')" cca login alice 2>&1); rc=$?
ok "服务器上登录：也认浏览器地址栏里跳回 localhost 的整个网址（转给这次的端口，不照贴的）" '[ $rc -eq 0 ] && grep -q "OAUTH-EXCHANGE code=good-4" claude.log && grep -q "LOGIN alice@example.com" claude.log'
rm -f "$T/oauth_flow"
# Mac 上：cca login-page 用账号专属的 Chrome、经账号的端口打开登录页，接住跳回 localhost 的验证码（放进剪贴板，打到 stdout）
lp=$("$TESTBIN" port)
LPU="https://claude.com/cai/oauth/authorize?code=true&client_id=c&response_type=code&redirect_uri=http%3A%2F%2Flocalhost%3A$lp%2Fcallback&scope=user%3Ainference&code_challenge=CC&code_challenge_method=S256&state=st-page1&login_hint=alice%40example.com"
: > open.log; rm -f "$T/clipboard"
CCA_T="$T" "$TESTBIN" browser st-page1 good-page1 > "$T/page.txt" 2>&1 & fb=$!
out=$(run CCA_LOGIN_WAIT=20 cca login-page alice@example.com --node US-A "$LPU" 2>"$T/lp.err"); rc=$?
wait $fb
ok "login-page：在账号专属的 Chrome 里经账号的端口打开登录页；接住带对的 state 跳回来的那一下（favicon、state 不对的不算），验证码进剪贴板、打到 stdout" '[ $rc -eq 0 ] && [ "$out" = "good-page1#st-page1" ] && [ "$(cat "$T/clipboard")" = "good-page1#st-page1" ] && grep -F "state=st-page1" open.log | grep -qF -- "--proxy-server=http://192.0.2.10:7901" && grep -F "state=st-page1" open.log | grep -qF -- "--user-data-dir=$AD/chrome" && grep -qx "favicon 404" "$T/page.txt" && grep -qx "wrong 400" "$T/page.txt" && grep -qx "callback 200" "$T/page.txt" && grep -q "验证码已经复制到剪贴板" "$T/page.txt" && grep -q "回到服务器的终端粘贴" "$T/lp.err"'
: > open.log
out=$(run cca login-page alice@example.com --node HK-A "$LPU" 2>&1); rc=$?
ok "login-page：服务器上的节点和这台 Mac 上的不一样：出口不同，不打开" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "在服务器上走 HK-A，在这台 Mac 上走 US-A" && ! grep -q st-page1 open.log'
out=$(run cca login-page alice@example.com "https://evil.example.com/oauth/authorize?response_type=code&code_challenge=x&state=s&redirect_uri=http%3A%2F%2Flocalhost%3A$lp%2Fcallback" 2>&1); rc=$?
out2=$(run cca login-page alice@example.com "https://auth.openai.com/oauth/authorize?response_type=code&code_challenge=x&state=s&redirect_uri=http%3A%2F%2Flocalhost%3A$lp%2Fauth%2Fcallback" 2>&1); rc2=$?
out3=$(run cca login-page nobody@example.com "$LPU" 2>&1); rc3=$?
ok "login-page：不是这个工具的登录页不打开（Codex 的提示用 cca codex login-page）；这台 Mac 上没有的账号说清楚" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "这不是 Claude 的登录网址" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "ChatGPT 账号用 cca codex login-page" && [ $rc3 -ne 0 ] && printf "%s" "$out3" | grep -q "这台 Mac 上没有 nobody@example.com 这个账号" && ! grep -q st-page1 open.log'
# 占住回调的端口，一直占到下面 kill 它为止：后面这几次 login-page 都靠它（端口被占时打开登录页就返回）。以前只占 20 秒，机器慢时
# （xprotectd 忙着扫新文件，每次运行慢好几倍）没跑到后面就放了，login-page 真的去等回调，干等 15 分钟才失败。都带 CCA_LOGIN_WAIT=20：端口万一空了最多等 20 秒
"$TESTBIN" hold-port "$lp" "$T/lp.busy" & busy=$!
for i in $(seq 1 100); do [ -e "$T/lp.busy" ] && break; sleep 0.1; done   # 等它真的占上了（机器慢时它起来也要一会儿）
out=$(run CCA_LOGIN_WAIT=20 cca login-page alice@example.com --node US-A "$LPU" 2>&1); rc=$?
ok "login-page：回调的端口被别的程序占着：照样打开登录页，说清楚登录后从地址栏复制整个网址贴回服务器" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "被别的程序占着" && grep -q "state=st-page1" open.log'
# 节点按地址摘要认（两边叫法可以不同）；Mac 上还没有这个账号时问要不要用同一个节点加上它。回调的端口还占着：打开登录页就返回
: > open.log
out2=$(run CCA_LOGIN_WAIT=20 cca login-page alice@example.com --node US-A --node-id 0123456789abcdef "$LPU" 2>&1); rc2=$?
n2=$(grep -c st-page1 open.log)
out=$(run CCA_LOGIN_WAIT=20 cca login-page alice@example.com --node US-A1 --node-id "$FPA" "$LPU" 2>&1); rc=$?
ok "login-page：节点按地址摘要认：服务器上叫 US-A1、地址和这边的 US-A 一样，照样打开；同名而地址不同的不打开，说清楚是名字一样、地址不一样（没有 Team 的配置可对照：说把两边改成同一个节点）" '[ $rc -eq 0 ] && grep -q "state=st-page1" open.log && [ $rc2 -ne 0 ] && [ "$n2" = 0 ] && printf "%s" "$out2" | grep -q "在服务器上和这台 Mac 上都走 US-A，可两边这个节点的地址（服务器、端口或 TLS 域名）不一样，已停止" && printf "%s" "$out2" | grep -q "先把两边改成同一个节点"'
t0=$(cat "$H/.cca/accounts.json"); : > open.log
out=$(run CCA_LOGIN_WAIT=20 CCA_TTY="$(ans n)" cca login-page dora@example.com --alias 新号 --node US-D2 --node-id "$FPD" "$LPU" 2>&1); rc=$?
out2=$(run CCA_LOGIN_WAIT=20 CCA_TTY="$(ans y)" cca login-page dora@example.com --node XX-Z --node-id 1111111111111111 "$LPU" 2>&1); rc2=$?
out3=$(run CCA_LOGIN_WAIT=20 CCA_TTY="$(ans n)" cca login-page dora@example.com --node US-C "$LPU" 2>&1); rc3=$?
ok "login-page：Mac 上还没有这个账号：按地址认出这边的 US-D，问要不要照服务器的别名加上，不加就不打开；这边没有这个节点的说清楚；旧版服务器没给摘要时按名字认" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "这台 Mac 上还没有 新号（dora@example.com）：现在加上它吗（出口 US-D）？" && printf "%s" "$out" | grep -q "没有加上，也没打开登录页" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "这台 Mac 的可选节点里没有服务器上的 XX-Z（按地址也认不出）" && ! printf "%s" "$out2" | grep -q "现在加上它吗" && [ $rc3 -ne 0 ] && printf "%s" "$out3" | grep -q "这台 Mac 上还没有 dora@example.com：现在加上它吗（出口 US-C）？" && [ "$(cat "$H/.cca/accounts.json")" = "$t0" ] && ! grep -q st-page1 open.log'
out=$(run CCA_LOGIN_WAIT=20 CCA_TTY="$(ans y)" cca login-page dora@example.com --alias 新号 --node US-D2 --node-id "$FPD" "$LPU" 2>&1); rc=$?
ok "login-page：答应加上：用这边的 US-D 加上 新号（dora@example.com），同步路由器，接着在它专属的 Chrome 里经它的端口打开登录页" '[ $rc -eq 0 ] && tblok "t.get(\"新号(dora@example.com)\") == \"US-D\"" && printf "%s" "$out" | grep -q "已添加 新号（dora@example.com），出口 US-D" && grep -F "state=st-page1" open.log | grep -qF -- "--user-data-dir=$(ls -d "$H"/.cca/accounts/dora-example-com-*)/chrome" && [ -d "$H/Applications/Claude 新号.app" ]'
kill $busy 2>/dev/null; wait $busy 2>/dev/null
run CCA_TTY="$(ans y)" cca rm dora@example.com >/dev/null 2>&1
ok "删掉刚加的 新号：账号表、启动器都照旧" '[ "$(cat "$H/.cca/accounts.json")" = "$t0" ] && [ ! -e "$H/Applications/Claude 新号.app" ] && ! ls -d "$H"/.cca/accounts/dora-example-com-* >/dev/null 2>&1'

fi
if sect 3b3 after 3b; then
# 3b3. 邮箱助手（cca mail）：Claude 账号的登录邮件转发到一个 Gmail，登录时 cca 经 IMAP（只读）找到它，在账号专属的 Chrome 里打开
# 里面的登录链接。假的 Gmail 是 cca-test 的 mail serve（tests/kit/mailfake.rs；真的 TLS、只读 IMAP：会改邮箱的命令一律回 BAD 并记 VIOLATION），经它的假代理
# （一个端口同时认 SOCKS5 和 HTTP CONNECT）连，证书是测试的 CA（CCA_MAIL_CAFILE：只在连的是本机时才信）；系统代理由假 scutil 给
# （$T/scutil.txt）。meml UID 收件人 记号 [选项…] 往所有邮件里放一封登录邮件（链接是 https://claude.ai/magic-link#记号）
MB="$T/mailbox"
"$TESTBIN" mail serve "$MB" >/dev/null 2>&1 & MBP=$!
for i in $(seq 1 100); do [ -f "$MB/ports.json" ] && break; sleep 0.1; done
MPX=$("$TESTBIN" val -f "j=$MB/ports.json" 'j["proxy"]')
MENV=(CCA_MAIL_CAFILE="$MB/pki/ca.pem" CCA_MAIL_POLL=0.2 CCA_MAIL_RETRY=0.2)
meml() { "$TESTBIN" mail eml "$MB/box/all/$1.eml" --to "$2" --link "https://claude.ai/magic-link#$3" "${@:4}"; }
out=$(run cca mail 2>&1); rc=$?
out2=$(run cca mail open alice --wait 0 2>&1); rc2=$?
ok "邮箱助手：没配置时 cca mail 说怎么配置，cca mail open 说先配置" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "还没配置邮箱助手：运行 cca mail setup" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "还没配置邮箱助手"'   # cca codex mail 在 10f 测：它会让 Codex 算用起来了
printf '<dictionary> {\n  ExceptionsList : <array> {\n    0 : *.local\n  }\n  SOCKSEnable : 1\n  SOCKSPort : %s\n  SOCKSProxy : 127.0.0.1\n}\n' "$MPX" > "$T/scutil.txt"
: > "$T/security.stdin"
out=$(run "${MENV[@]}" CCA_TTY="$(ans inbox@example.com 'wrong pass word xx' 'abcd efgh ijkl mnop')" cca mail setup 2>&1); rc=$?
ok "mail setup：照系统代理（SOCKS5）连 Gmail、登录一次；密码不对重问；对了才存进钥匙串（经 security -i 的十六进制，不进命令行）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "Gmail 不认这个密码" && printf "%s" "$out" | grep -q "已登录 inbox@example.com，看这些邮件夹：所有邮件、垃圾邮件" && [ "$(cat "$T/keychain/cca-mail/inbox@example.com")" = abcdefghijklmnop ] && grep -q "add-generic-password -U -a inbox@example.com -s cca-mail -X 6162" "$T/security.stdin" && ! grep -q abcdefghijklmnop "$T/security.log" && ! grep -qs abcdefghijklmnop "$T/env.log" && cfgok "c[\"mail\"] == {\"user\": \"inbox@example.com\"}" && grep -q "PROXY socks5 imap.gmail.com:993" "$MB/imap.log"'
out=$(run "${MENV[@]}" cca mail status 2>&1)
ok "mail status：邮箱、连接方式（照系统代理）、登录时自动打开" 'printf "%s" "$out" | grep -q "inbox@example.com（应用专用密码在钥匙串里）" && printf "%s" "$out" | grep -q "经代理 127.0.0.1:${MPX}，SOCKS5（照系统代理）" && printf "%s" "$out" | grep -q "自动打开登录邮件里的链接"'
now=$(date +%s)
meml 1 alice@example.com tok-T1 --at $((now - 600)); meml 2 carol@example.com tok-T2 --at $((now - 300)); meml 3 alice@example.com tok-T3 --ar fail --at $((now - 900))
out=$(run "${MENV[@]}" cca mail test 2>&1); rc=$?
ok "mail test：逐封说最近的登录邮件认不认（收件人是不是账号、Gmail 的验证、链接的样子），不打出链接；只读" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "有 3 封" && printf "%s" "$out" | grep -q "（账号 alice@example.com）" && printf "%s" "$out" | grep -q "不是账号表里的邮箱" && printf "%s" "$out" | grep -q "✓ 通过核对，链接 https://claude.ai/magic-link（# 后面" && printf "%s" "$out" | grep -q "Gmail 的验证结果里没有 Anthropic 的签名通过" && ! printf "%s" "$out" | grep -q "tok-T" && ! grep -q VIOLATION "$MB/imap.log"'
: > open.log
out=$(run "${MENV[@]}" cca mail open alice 2>&1); rc=$?
ok "mail open：最近半小时里这个账号最新的、通过核对的一封，在它专属的 Chrome 里经它的端口打开（链接不在输出里，也不记进 ~/.cca）" '[ $rc -eq 0 ] && grep -F "https://claude.ai/magic-link#tok-T1" open.log | grep -F -- "--user-data-dir=$AD/chrome" | grep -qF -- "--proxy-server=http://192.0.2.10:7901" && ! grep -qE "tok-T[23]" open.log && printf "%s" "$out" | grep -q "已在 alice@example.com 专属的浏览器里打开登录邮件里的链接（经 http://192.0.2.10:7901 → US-A）" && ! printf "%s" "$out" | grep -q "tok-T" && ! grep -rqs "tok-T" "$H/.cca"'
out=$(run "${MENV[@]}" cca mail open alice --wait 0 2>&1); rc=$?
out2=$(run "${MENV[@]}" cca mail open alice --again 2>&1); rc2=$?
ok "mail open：打开过的那封不再打开（--again 再打开一次）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "最近的登录邮件已经打开过了" && [ $rc2 -eq 0 ] && [ "$(grep -c "tok-T1" open.log)" = 2 ]'
out=$(run "${MENV[@]}" cca mail open 副号 --wait 1 2>&1); rc=$?
ok "mail open：没有这个账号的登录邮件：等一会儿（--wait），说清楚怎么做；别的账号的不开" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "等 bob@example.com 的登录邮件（最多 1 秒" && printf "%s" "$out" | grep -q "最近 30 分钟里没有 bob@example.com 的登录邮件" && [ "$(grep -c "magic-link" open.log)" = 2 ]'
# 登录时：假 claude 的 auth login 在 $T/mail_send 在时先跑它（像在登录页上点了用邮箱登录，Anthropic 发来登录邮件），等 open.log 里出现
# $T/mail_login 里的链接才算登录好
printf '%s\n' "https://claude.ai/magic-link#tok-L1" > "$T/mail_login"
printf '#!/bin/bash\n"%s" mail eml "%s/box/all/9.eml" --to alice@example.com --link "https://claude.ai/magic-link#tok-L1"\n' "$TESTBIN" "$MB" > "$T/mail_send"; chmod 755 "$T/mail_send"
out=$(run "${MENV[@]}" CCA_TTY="$(ans)" cca login alice 2>&1); rc=$?
rm -f "$T/mail_send" "$T/mail_login"
ok "登录时：后台盯着 Gmail，登录邮件一到就在 alice 专属的 Chrome 里打开里面的链接，登录接着完成；登录结束就不再盯" '[ $rc -eq 0 ] && grep -q "MAIL-LOGIN opened" claude.log && grep -F "tok-L1" open.log | grep -qF -- "--user-data-dir=$AD/chrome" && printf "%s" "$out" | grep -q "邮箱助手：已连上 inbox@example.com" && printf "%s" "$out" | grep -q "已在 alice@example.com 专属的浏览器里打开登录邮件里的链接" && printf "%s" "$out" | grep -q "已重新登录" && ! printf "%s" "$out" | grep -q "没通过核对" && gone "mail-watch alice@example.com" && ! grep -q VIOLATION "$MB/imap.log"'
# 账号页的「邮箱」一节（PROTOCOL 4.11）：列表（_gui mail-list，只读 JSON，不含链接）、打开指定这一封（open --msg）、单独配 Gmail（setup --account）
akey=$("$TESTBIN" val -f "j=$H/.cca/accounts.json" '[k for k in j if "alice@example.com" in k][0]')
bkey=$("$TESTBIN" val -f "j=$H/.cca/accounts.json" '[k for k in j if "bob@example.com" in k][0]')
meml 5 alice@example.com tok-T5 --at $((now - 120))   # alice 的一封新登录邮件（uid 5 = 5.eml，tok-T5）
out=$(run "${MENV[@]}" cca _gui mail-list --account "$akey" 2>&1); rc=$?
mluser=$(printf '%s' "$out" | "$TESTBIN" val -f d=- 'd["user"]' 2>/dev/null)
mlshape=$(printf '%s' "$out" | "$TESTBIN" val -f d=- 'op=[r for r in d["rows"] if r["openable"]];1 if (d["error"] is None and all(r["to"]==["alice@example.com"] for r in d["rows"]) and op and op[0]["msg"] and op[0]["link_shape"] and "magic-link" in op[0]["link_shape"] and all("tok-" not in (r["link_shape"] or "") for r in d["rows"])) else 0' 2>/dev/null)
ok "mail-list：实时列这个账号的登录邮件（元数据 + 核对结论 + 链接样子 + 不透明句柄），账号作用域（别的账号的不列），绝不含链接本身；只读" '[ $rc -eq 0 ] && [ "$mluser" = inbox@example.com ] && [ "$mlshape" = 1 ] && ! printf "%s" "$out" | grep -q "tok-T" && ! grep -q VIOLATION "$MB/imap.log"'
# 按 uid 精确取 T5（uid 5）的句柄，和排序 / 时间无关：打开它应得到 tok-T5
handle=$(run "${MENV[@]}" cca _gui mail-list --account "$akey" 2>/dev/null | "$TESTBIN" val -f d=- 'r=[x for x in d["rows"] if x["openable"] and x["msg"]["uid"] == 5][0]["msg"];"%s:%s:%s"%(r["folder"],r["uid"],r["uidvalidity"])' 2>/dev/null)
: > open.log
out=$(run "${MENV[@]}" cca mail open "$akey" --msg "$handle" 2>&1); rc=$?
ok "mail open --msg：按句柄重新取、再核对、打开指定的那一封（tok-T5），在 alice 的 Chrome 里经它的端口；链接不在输出里、不进 ~/.cca" '[ $rc -eq 0 ] && grep -F "https://claude.ai/magic-link#tok-T5" open.log | grep -qF -- "--user-data-dir=$AD/chrome" && ! printf "%s" "$out" | grep -q "tok-T" && ! grep -rqs "tok-T" "$H/.cca"'
# 信任转发中转（不安全，默认关，每账号独立，PROTOCOL 4.11）：隐私别名/转发服务（像 relay.example.com）去掉 Anthropic 的 DKIM、用自己域名重签 → 默认拒；登记了才接受
fwdeml() { "$TESTBIN" mail eml "$MB/box/all/$1.eml" --to inbox@example.com --from "\"$2\" <noreply@relay.example.com>" --dkim-d relay.example.com --sign from:to:subject:reply-to:date --reply-to "Anthropic <no-reply@mail.anthropic.com>" --link "https://claude.ai/magic-link#$3" "${@:4}"; }
fwdeml 6 alice@example.com tok-F1 --at $((now - 60))
fwdeml 7 alice@example.com tok-F2 --reply-to "X <evil@phisher.example.com>" --at $((now - 50))   # Reply-To 非 Anthropic（攻击变体）：登记了也拒
aslug=$(basename "$AD")
has6=$(run "${MENV[@]}" cca _gui mail-list --account "$akey" 2>/dev/null | "$TESTBIN" val -f d=- 'sum(1 for r in d["rows"] if "noreply@relay.example.com" in r["from"])' 2>/dev/null)
ok "信任转发中转：默认不开时，中转重签、去掉了 Anthropic 签名的邮件认不出账号、不进这个账号的列表" '[ "$has6" = 0 ]'
out=$(run CCA_TTY="$(ans y)" cca mail trust-forwarder alice relay.example.com 2>&1); rc=$?
ok "mail trust-forwarder：带不安全警告 + 确认，登记这个账号的信任中转（存 config.mail.accounts[acct_id].forwarder，各账号独立）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "不安全" && printf "%s" "$out" | grep -q "别名一旦泄露" && cfgok "c[\"mail\"][\"accounts\"][\"'"$aslug"'\"][\"forwarder\"] == \"relay.example.com\""'
out=$(run "${MENV[@]}" cca _gui mail-list --account "$akey" 2>&1)
f1ok=$(printf '%s' "$out" | "$TESTBIN" val -f d=- 'r=[x for x in d["rows"] if x["msg"] and x["msg"]["uid"]==6];1 if (r and r[0]["openable"] and r[0]["via"]=="forwarder" and r[0]["verdict"]["ok"]) else 0' 2>/dev/null)
f2rej=$(printf '%s' "$out" | "$TESTBIN" val -f d=- 'r=[x for x in d["rows"] if "noreply@relay.example.com" in x["from"] and x.get("msg") is None and x["verdict"]["why"]=="from"];1 if r else 0' 2>/dev/null)
ok "信任转发中转：登记后，中转转来、标注来自 Anthropic、它的 DKIM 覆盖 Reply-To 的登录邮件被路由到账号、经可信中转认（via=forwarder）、可打开；Reply-To 非 Anthropic 的拒；绝不含链接" '[ "$f1ok" = 1 ] && [ "$f2rej" = 1 ] && ! printf "%s" "$out" | grep -q "tok-F"'
handle=$(run "${MENV[@]}" cca _gui mail-list --account "$akey" 2>/dev/null | "$TESTBIN" val -f d=- 'r=[x for x in d["rows"] if x["openable"] and x["msg"]["uid"]==6][0]["msg"];"%s:%s:%s"%(r["folder"],r["uid"],r["uidvalidity"])' 2>/dev/null)
: > open.log
out=$(run "${MENV[@]}" cca mail open "$akey" --msg "$handle" 2>&1); rc=$?
ok "信任转发中转：open --msg 按句柄打开这封（经可信中转认的），在 alice 的 Chrome 里打开 tok-F1" '[ $rc -eq 0 ] && grep -F "https://claude.ai/magic-link#tok-F1" open.log | grep -qF -- "--user-data-dir=$AD/chrome"'
out=$(run cca mail trust-forwarder alice off 2>&1); rc=$?
has6b=$(run "${MENV[@]}" cca _gui mail-list --account "$akey" 2>/dev/null | "$TESTBIN" val -f d=- 'sum(1 for r in d["rows"] if "noreply@relay.example.com" in r["from"])' 2>/dev/null)
ok "mail trust-forwarder off：关掉后回到只认 Anthropic 直签，中转重签的邮件又不进列表了" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已关闭" && ! cfgok "c.get(\"mail\",{}).get(\"accounts\",{}).get(\"'"$aslug"'\",{}).get(\"forwarder\")" && [ "$has6b" = 0 ]'
# Team 给的账号：信任哪些转发中转照 Team 的配置（mail_forwarders，docs/dev/team.md「转发中转」），这台设备上登记的不算数、也登记不了。tm_fake 写一个
# 给了 alice 的 Team（没接服务器）；账号表、config.json 测完还原
cp "$H/.cca/accounts.json" "$T/mf-accounts.bak"; cp "$H/.cca/config.json" "$T/mf-config.bak"
run CCA_TTY="$(ans y)" cca mail trust-forwarder alice relay.example.com >/dev/null 2>&1   # 加入 Team 以前在这台设备上登记过
anode=$("$TESTBIN" val -f "j=$H/.cca/accounts.json" -s "a1=$akey" 'j[a1]')
mfteam() { tm_fake 邮箱组 "{\"accounts\": {\"claude\": {\"alice@example.com\": \"$anode\"}}$1}"; }   # mfteam [', "mail_forwarders": […]']：写（换掉）这个 Team 的配置，打印编号
mfn() { run "${MENV[@]}" cca _gui mail-list --account "$akey" 2>/dev/null | "$TESTBIN" val -f d=- 'sum(1 for r in d["rows"] if "noreply@relay.example.com" in r["from"])' 2>/dev/null; }   # 列表里中转转来的有几封
MFT=$(mfteam ""); has6t=$(mfn); stm=$(gj state)
ok "Team 给的账号、Team 的配置里没写 mail_forwarders：一个中转都不信，这台设备登记过的也不算数（_gui state 的 mail.forwarder 是 null，team_forwarders 说是哪个 Team 定的、带着不算数的那一项）；别的账号照旧" '[ "$has6t" = 0 ] && printf "%s" "$stm" | jok "(lambda m: m[\"forwarder\"] is None and has(m[\"team_forwarders\"], {\"team\": \"$MFT\", \"team_name\": \"邮箱组\", \"domains\": [], \"local\": \"relay.example.com\"}))(acct(0, \"${akey}\")[\"mail\"]) and all(a[\"mail\"][\"team_forwarders\"] is None for a in d[\"tools\"][0][\"accounts\"] if a[\"key\"] != \"${akey}\" and a.get(\"mail\"))"'
out=$(runev cca mail trust-forwarder alice relay.example.com 2>&1); rc=$?
ok "mail trust-forwarder：Team 给的账号在这台设备上登记不了（fail 事件 mail_team）：说是哪个 Team 定的、现在是什么、谁能改" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"mail_team\"" && printf "%s" "$out" | grep -q "是「邮箱组」给的账号：信任哪些转发中转照 Team 的配置（现在一个都不信任），这台设备上改不了" && printf "%s" "$out" | grep -q "cca team forwarder ${MFT:0:8} alice@example.com 域名"'
mfteam ', "mail_forwarders": ["relay.example.com"]' >/dev/null
out=$(run "${MENV[@]}" cca _gui mail-list --account "$akey" 2>/dev/null)
f1ok=$(printf '%s' "$out" | "$TESTBIN" val -f d=- 'r=[x for x in d["rows"] if x["msg"] and x["msg"]["uid"]==6];1 if (r and r[0]["openable"] and r[0]["via"]=="forwarder" and r[0]["verdict"]["ok"]) else 0' 2>/dev/null)
f2rej=$(printf '%s' "$out" | "$TESTBIN" val -f d=- 'r=[x for x in d["rows"] if "noreply@relay.example.com" in x["from"] and x.get("msg") is None and x["verdict"]["why"]=="from"];1 if r else 0' 2>/dev/null)
out1=$(run "${MENV[@]}" cca mail status 2>&1)
ok "Team 的配置里写了 relay.example.com：照它认中转转来的那一封（via=forwarder），Reply-To 不是 Anthropic 的照样拒；mail status 说是 Team 定的、这台设备登记的不算数" '[ "$f1ok" = 1 ] && [ "$f2rej" = 1 ] && printf "%s" "$out1" | grep -q "「邮箱组」给的账号：relay.example.com（不安全；照 Team 的配置，这台设备上改不了）" && printf "%s" "$out1" | grep -q "这台设备登记的 relay.example.com 不算数（照「邮箱组」的配置）"'
out=$(run cca mail trust-forwarder alice off 2>&1); rc=$?; out2=$(run cca mail trust-forwarder alice off 2>&1)
ok "mail trust-forwarder off：Team 给的账号也能清掉这台设备以前登记的（不算数的那一项），说现在照 Team 的配置；Team 的名单说一声（不安全、这台设备上改不了），只说一次" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "登记的转发中转（这个账号照「邮箱组」的配置：relay.example.com）" && ! cfgok "c.get(\"mail\",{}).get(\"accounts\",{}).get(\"'"$aslug"'\",{}).get(\"forwarder\")" && [ "$(printf "%s\n%s\n%s\n" "$out1" "$out" "$out2" | grep -c "按「邮箱组」的配置，它给的 Claude 账号信任转发中转 relay.example.com（不安全")" = 1 ] && [ "$(mfn)" != 0 ]'
mfteam "" >/dev/null
out=$(run cca mail trust-forwarder alice off 2>&1)
ok "Team 的配置里去掉了：说一声「不再信任」，中转转来的又认不出了" 'printf "%s" "$out" | grep -q "「邮箱组」不再信任转发中转：它给的 Claude 账号改回只认 Anthropic 直签的登录邮件" && [ "$(mfn)" = 0 ]'
# 单独给 alice 的（account_forwarders，3.8.0 起）：没有给每个账号的也照它认；_gui state 的 team_forwarders.domains 是合起来的
mfteam ', "account_forwarders": {"alice@example.com": ["relay.example.com"]}' >/dev/null
out=$(run cca mail trust-forwarder alice off 2>&1); stm=$(gj state)
ok "Team 的配置里单独给 alice 的转发中转：照它认中转转来的那一封；_gui state 的 team_forwarders.domains 是合起来的；说一声是单独给它的" '[ "$(mfn)" != 0 ] && printf "%s" "$stm" | jok "acct(0, \"${akey}\")[\"mail\"][\"team_forwarders\"][\"domains\"] == [\"relay.example.com\"]" && printf "%s" "$out" | grep -q "按「邮箱组」的配置，它给的 Claude 账号 alice@example.com 单独信任转发中转 relay.example.com（不安全"'
mfteam "" >/dev/null
out=$(run cca mail trust-forwarder alice off 2>&1)
ok "单独给的也去掉了：说一声，中转转来的又认不出了" 'printf "%s" "$out" | grep -q "「邮箱组」给的 Claude 账号 alice@example.com 不再单独信任转发中转：改回只认 Anthropic 直签的登录邮件" && [ "$(mfn)" = 0 ]'
# Team 给 alice 设的收登录邮件的 Gmail（account_gmail，3.8.0 起，docs/dev/team.md「收登录邮件的 Gmail」）：照它连（应用专用密码在 Team 的配置里：不进钥匙串、
# 命令行和环境变量），这台设备给 alice 单独配的不算数、也配不了；_gui state 的 mail.team_gmail 说是哪个 Team 给的；去掉了改回这台设备配的
edit_table 'j.setdefault("mail", {}).setdefault("accounts", {})["'"$aslug"'"] = {"user": "alice-local@example.com"}' "$H/.cca/config.json"
printf '{"user":"team-inbox@example.com","password":"teamteamteamteam"}' > "$MB/ctl.json"   # 假 Gmail 只认 Team 给的那个
mfteam ', "account_gmail": {"alice@example.com": {"user": "team-inbox@example.com", "password": "teamteamteamteam"}}' >/dev/null
out=$(run "${MENV[@]}" cca _gui mail-list --account "$akey" 2>&1); rc=$?
mlt=$(printf '%s' "$out" | "$TESTBIN" val -f d=- 'd["user"]' 2>/dev/null); stm=$(gj state)
ok "Team 给了 alice 收登录邮件的 Gmail：照它连（应用专用密码在 Team 的配置里，没进钥匙串、命令行、环境变量），这台设备给它单独配的不算数；_gui state 的 mail.team_gmail 说是哪个 Team 给的、带着不算数的那一个；别的账号没有这一项" '[ $rc -eq 0 ] && [ "$mlt" = team-inbox@example.com ] && printf "%s" "$out" | jok "d[\"error\"] is None" && grep -q "LOGIN team-inbox@example.com" "$MB/imap.log" && [ ! -e "$T/keychain/cca-mail/team-inbox@example.com" ] && ! grep -qs teamteamteamteam "$T/env.log" "$T/security.log" "$T/security.stdin" && printf "%s" "$stm" | jok "(lambda m: m[\"user\"] == \"team-inbox@example.com\" and m[\"source\"] == \"account\" and m[\"team_gmail\"] == {\"team\": \"$MFT\", \"team_name\": \"邮箱组\", \"user\": \"team-inbox@example.com\", \"local\": \"alice-local@example.com\"})(acct(0, \"${akey}\")[\"mail\"]) and all(a[\"mail\"][\"team_gmail\"] is None for a in d[\"tools\"][0][\"accounts\"] if a[\"key\"] != \"${akey}\" and a.get(\"mail\"))"'
out=$(run "${MENV[@]}" cca mail status 2>&1)
out2=$(runev cca mail setup --account alice 2>&1); rc2=$?
ok "mail status：alice 照「邮箱组」给的 Gmail（不打出密码），这台设备单独配的不算数；mail setup --account alice 配不了（fail 事件 mail_team），说谁能改" 'printf "%s" "$out" | grep -q "账号 alice@example.com  team-inbox@example.com（「邮箱组」给的：应用专用密码在 Team 的配置里，这台设备上改不了）" && printf "%s" "$out" | grep -q "账号 alice@example.com  alice-local@example.com（这台设备单独配的，不算数：照「邮箱组」给的 Gmail）" && ! printf "%s" "$out" | grep -q teamteam && [ $rc2 -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"mail_team\"" && printf "%s" "$out2" | grep -q "alice@example.com 收登录邮件的 Gmail 是「邮箱组」给的（team-inbox@example.com），这台设备上改不了" && printf "%s" "$out2" | grep -q "cca team mail ${MFT:0:8} alice@example.com"'
out=$(run cca mail forget --account alice 2>&1); rc=$?
ok "mail forget --account alice：清掉这台设备给它单独配的，说这个账号照「邮箱组」给的 Gmail 收登录邮件" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已移除这台设备给 alice@example.com 单独配置的 Gmail（这个账号照「邮箱组」给的 team-inbox@example.com 收登录邮件）" && ! cfgok "c.get(\"mail\",{}).get(\"accounts\",{}).get(\"'"$aslug"'\",{}).get(\"user\")"'
mfteam "" >/dev/null; printf '{}' > "$MB/ctl.json"
out=$(run "${MENV[@]}" cca _gui mail-list --account "$akey" 2>&1)
mlt=$(printf '%s' "$out" | "$TESTBIN" val -f d=- 'd["user"]' 2>/dev/null); stm=$(gj state)
ok "Team 的配置里去掉了：改回这台设备的默认 Gmail，_gui state 的 mail.team_gmail 是 null" '[ "$mlt" = inbox@example.com ] && printf "%s" "$stm" | jok "acct(0, \"${akey}\")[\"mail\"][\"team_gmail\"] is None and acct(0, \"${akey}\")[\"mail\"][\"user\"] == \"inbox@example.com\""'
rm -rf "$H/.cca/teams"; mv "$T/mf-accounts.bak" "$H/.cca/accounts.json"; mv "$T/mf-config.bak" "$H/.cca/config.json"
rm -f "$MB/box/all/6.eml" "$MB/box/all/7.eml"
printf '{"user":"bob-inbox@example.com","password":"abcdefghijklmnop"}' > "$MB/ctl.json"   # 让假 Gmail 认 bob-inbox（单一用户）：测这个账号单独配的 Gmail
out=$(run "${MENV[@]}" CCA_TTY="$(ans bob-inbox@example.com abcdefghijklmnop)" cca mail setup --account 副号 2>&1); rc=$?
bslug=$(basename "$(ls -d "$H"/.cca/accounts/bob-example-com-*)")
ok "mail setup --account：这个账号单独用一个 Gmail（存进 mail.accounts[acct_id]、钥匙串按地址），默认那个不动、互不影响" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "副号 单独用这个 Gmail" && cfgok "c[\"mail\"][\"user\"] == \"inbox@example.com\"" && cfgok "c[\"mail\"][\"accounts\"][\"'"$bslug"'\"][\"user\"] == \"bob-inbox@example.com\"" && [ "$(cat "$T/keychain/cca-mail/bob-inbox@example.com")" = abcdefghijklmnop ] && [ -e "$T/keychain/cca-mail/inbox@example.com" ]'
out=$(run "${MENV[@]}" cca _gui mail-list --account "副号(bob@example.com)" 2>&1); rc=$?
mlbuser=$(printf '%s' "$out" | "$TESTBIN" val -f d=- 'd["user"]' 2>/dev/null)
ok "mail-list：账号单独配了 Gmail 就连它的（不是默认那个）" '[ $rc -eq 0 ] && [ "$mlbuser" = bob-inbox@example.com ]'
printf '{}' > "$MB/ctl.json"   # 恢复假 Gmail 认默认 inbox@example.com
out=$(run cca mail forget --account 副号 2>&1); rc=$?
ok "mail forget --account：只移这个账号单独配的（改回默认），默认那个留着，没人用的地址从钥匙串删掉" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "单独配置的 Gmail" && cfgok "c[\"mail\"][\"user\"] == \"inbox@example.com\"" && ! cfgok "c.get(\"mail\", {}).get(\"accounts\")" && [ ! -e "$T/keychain/cca-mail/bob-inbox@example.com" ] && [ -e "$T/keychain/cca-mail/inbox@example.com" ]'
out=$(run cca mail forget --default 2>&1); rc=$?
ok "mail forget --default：只移默认（各账号单独配的留着；这里没有，所以全没了）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已移除默认 Gmail" && ! cfgok "\"mail\" in c"'
run "${MENV[@]}" CCA_TTY="$(ans inbox@example.com abcdefghijklmnop)" cca mail setup >/dev/null 2>&1   # 复原默认，下面的 forget（全部）照常有东西可删
# 删了账号后，它单独配的 Gmail 覆盖（mail.accounts）和没人再用的应用专用密码也清掉（写个账号表里没有的「幽灵」覆盖，跑一条 Claude 命令触发清理）
edit_table 'j.setdefault("mail", {}).setdefault("accounts", {})["ghost-slug-123"] = {"user": "ghost@example.com"}' "$H/.cca/config.json"
printf 'ghostpassword1234' > "$T/keychain/cca-mail/ghost@example.com"
run "${MENV[@]}" cca mail open "$akey" --wait 0 >/dev/null 2>&1   # 任一会同步的 Claude 命令都会走 secrets-forget → 清掉孤儿覆盖（cca rm/edit 删账号后同样）
ok "删账号后清掉它单独配的 Gmail 覆盖和没人用的应用专用密码（默认那个不动）" '! cfgok "\"ghost-slug-123\" in c.get(\"mail\", {}).get(\"accounts\", {})" && [ ! -e "$T/keychain/cca-mail/ghost@example.com" ] && cfgok "c[\"mail\"][\"user\"] == \"inbox@example.com\"" && [ -e "$T/keychain/cca-mail/inbox@example.com" ]'
out=$(run cca mail forget 2>&1); rc=$?
ok "mail forget：删掉钥匙串里的应用专用密码、config.json 的 mail 和 ~/.cca/mail" '[ $rc -eq 0 ] && [ ! -e "$T/keychain/cca-mail" ] && ! cfgok "\"mail\" in c" && [ ! -e "$H/.cca/mail" ]'
rm -f "$T/scutil.txt"
out=$(run "${MENV[@]}" CCA_TTY="$(ans inbox@example.com abcdefghijklmnop)" cca mail setup --proxy "http://127.0.0.1:$MPX" 2>&1); rc=$?
out2=$(run "${MENV[@]}" CCA_TTY="$(ans '' abcdefghijklmnop)" cca mail setup --proxy socks5://127.0.0.1:7901 2>&1); rc2=$?
ok "mail setup --proxy：指定 HTTP 代理（CONNECT）；指到账号的出口（端口池）的不用；再配置时默认用上次的地址" '[ $rc -eq 0 ] && grep -q "PROXY http imap.gmail.com:993" "$MB/imap.log" && cfgok "c[\"mail\"][\"proxy\"] == \"http://127.0.0.1:$MPX\"" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "（回车用 inbox@example.com）" && printf "%s" "$out2" | grep -q "127.0.0.1:7901 是账号的出口，Gmail 不能经它连"'
run cca mail forget >/dev/null 2>&1
kill "$MBP" 2>/dev/null; wait "$MBP" 2>/dev/null; MBP=""

fi
if sect 3c after 3b; then
# 3c. Claude App 多开：每个账号一份资料目录、走自己的端口；启动器跟着账号表走
BD=$(ls -d "$H"/.cca/accounts/bob-example-com-*)
ok "启动器：每个账号一个，改别名后自动改名" '[ -x "$L/Claude alice.app/Contents/MacOS/cca-launcher" ] && [ -d "$L/Claude 副号.app" ] && [ ! -e "$L/Claude 工作.app" ] && plutil -extract CFBundleIdentifier raw "$L/Claude 副号.app/Contents/Info.plist" | grep -q "^local.cca.launcher.bob-example-com-"'
mv "$T/fake_icons" "$T/fake_icons.off"; mkdir "$T/launchers.old"; mv "$L"/Claude*.app "$T/launchers.old/"; run cca app --launchers >/dev/null 2>&1   # 下面查图标：启动器重建一遍，用真的 sips / iconutil 画（别处用假的，见 setup.sh）
badge() { "$TESTBIN" val -f "j=$L/$1.app/Contents/Resources/cca-launcher.json" "\" \".join(j[\"badge\"])"; }
ok "启动器图标：Claude 图标右下角加了账号标识（中文取头两个字，其它取首字母），各账号颜色不同" '[ "$(badge "Claude 副号" | cut -d" " -f1)" = 副号 ] && [ "$(badge "Claude alice" | cut -d" " -f1)" = A ] && [ "$(badge "Claude 副号" | cut -d" " -f2)" != "$(badge "Claude alice" | cut -d" " -f2)" ] && [ "$(sips -g pixelWidth "$L/Claude 副号.app/Contents/Resources/AppIcon.icns" | awk "/pixelWidth/ {print \$2}")" = 1024 ] && ! cmp -s "$T/Claude.app/Contents/Resources/electron.icns" "$L/Claude 副号.app/Contents/Resources/AppIcon.icns"'
cat > "$T/alpha.js" <<'EOF'
ObjC.import('AppKit');
function run(argv) {   // 第二张图哪儿都不比第一张更不透明（按比例坐标取 64×64 个点）就输出 ok
  var r = argv.map(function (p) { return $.NSBitmapImageRep.imageRepWithData($.NSData.dataWithContentsOfFile(p)); }), m = 0;
  for (var i = 0; i < 64; i++) for (var j = 0; j < 64; j++) {
    var a = r.map(function (x) { return x.colorAtXY(Math.floor((i + 0.5) / 64 * x.pixelsWide), Math.floor((j + 0.5) / 64 * x.pixelsHigh)).alphaComponent; });
    m = Math.max(m, a[1] - a[0]);
  }
  return m < 0.05 ? 'ok' : m.toFixed(2);
}
EOF
sips -s format png "$T/Claude.app/Contents/Resources/electron.icns" --out "$T/icon-src.png" >/dev/null 2>&1
sips -s format png "$L/Claude 副号.app/Contents/Resources/AppIcon.icns" --out "$T/icon-out.png" >/dev/null 2>&1
ok "启动器图标：账号标识整个在原图标的轮廓里（伸出去的话 macOS 26 起会把图标缩小、关进灰框）" '[ "$(osascript -l JavaScript "$T/alpha.js" "$T/icon-src.png" "$T/icon-out.png")" = ok ]'
m0=$(stat -f %Fm "$L/Claude 副号.app/Contents/Resources/AppIcon.icns"); run cca app --launchers >/dev/null 2>&1   # 纳秒的修改时间：不用先等一秒
ok "启动器图标：账号标识没变时不重画" '[ "$(stat -f %Fm "$L/Claude 副号.app/Contents/Resources/AppIcon.icns")" = "$m0" ]'
mv "$T/fake_icons.off" "$T/fake_icons"   # 图标检查完了
out=$(run CCA_TTY="$(ans)" cca app 副号 2>&1); rc=$?
ok "cca app：账号自己的资料目录、端口和 CLAUDE_CONFIG_DIR，启动前做出口检测" '[ $rc -eq 0 ] && grep -qF -- "[-n] [-a] [$T/Claude.app] [--env] [CLAUDE_CONFIG_DIR=$BD/claude]" open.log && grep -qF -- "[--args] [--user-data-dir=$BD/desktop] [--proxy-server=http://192.0.2.10:7902] [--proxy-bypass-list=localhost;127.0.0.1;[::1];*.local;10.0.0.0/8;172.16.0.0/12;192.168.0.0/16]" open.log && grep -q "CURL via :7902 https://ip.net.coffee/api/iprisk/203.0.113.2" curl.log && printf "%s" "$out" | grep -q "已打开 副号（bob@example.com） 的 Claude App，出口 US-B（端口 7902）" && printf "%s" "$out" | grep -q "第一次打开要登录 bob@example.com"'
# 时区跟出口（docs/dev/isolation.md「时区跟出口」）：默认开，时区取自出口检测的 iprisk（假的回 America/Los_Angeles）
ok "时区跟出口（默认开）：Claude App 经 open --env 拿到出口所在地的时区，启动记录里是从进程环境（ps -E）读回的" 'grep -F -- "[$T/Claude.app]" open.log | tail -n 1 | grep -qF -- "[--env] [TZ=America/Los_Angeles] [--env] [HTTPS_PROXY=" && grep -q "\"tz\": \"America/Los_Angeles\"" "$BD/app-runtime.json" && ! printf "%s" "$out" | grep -q "没拿到出口所在地的时区"'
out=$(run cca tz 副号 2>/dev/null); rc=$?
ok "cca tz 账号：默认开着，stdout 是 on" '[ $rc -eq 0 ] && [ "$out" = on ]'
bid=${BD##*/}
out=$(run cca tz 副号 off 2>&1); rc=$?
ok "cca tz 账号 off：工具的 state 里记下账号目录名（exit_tz_off），说开着的要退出后再打开才换" '[ $rc -eq 0 ] && cfgok "c[\"exit_tz_off\"] == [\"$bid\"]" && printf "%s" "$out" | grep -q "改用这台 Mac 的时区" && printf "%s" "$out" | grep -q "退出后再用" && [ "$(run cca tz 副号 2>/dev/null)" = off ]'
ok "_gui state：账号的 exit_tz（关掉的是 false，别的默认 true），macOS 上官方账号的 can.exit_tz 是 true" 'gj state | jok "[a[\"exit_tz\"] for a in d[\"tools\"][0][\"accounts\"] if a[\"email\"] == \"bob@example.com\"] == [False] and all(a[\"exit_tz\"] for t in d[\"tools\"] for a in t[\"accounts\"] if a[\"email\"] != \"bob@example.com\") and all(a[\"can\"][\"exit_tz\"] == (a[\"kind\"] == \"oauth\") for t in d[\"tools\"] for a in t[\"accounts\"])"'
out=$(run CCA_TTY="$(ans)" cca app 副号 2>&1); rc=$?
ok "关掉以后打开的 Claude App 不带 TZ，启动记录里的时区是空的" '[ $rc -eq 0 ] && ! grep -F -- "[$T/Claude.app]" open.log | tail -n 1 | grep -qF "TZ=" && grep -q "\"tz\": \"\"" "$BD/app-runtime.json"'
out=$(run cca tz 副号 on 2>&1); rc=$?
ok "cca tz 账号 on：从 exit_tz_off 里去掉（空了整项去掉）" '[ $rc -eq 0 ] && cfgok "\"exit_tz_off\" not in c" && printf "%s" "$out" | grep -q "改用出口所在地的时区"'
out=$(run cca tz 没这个人 off 2>&1); rc=$?; out2=$(run cca tz 副号 maybe 2>&1); rc2=$?
ok "cca tz：没有的账号、不认识的开关都停下，config.json 不动" '[ $rc -ne 0 ] && [ $rc2 -ne 0 ] && printf "%s" "$out" | grep -q "没找到账号" && printf "%s" "$out2" | grep -q "用法" && cfgok "\"exit_tz_off\" not in c"'
# 3.9.12 起时区跟出口只给新加的账号默认开：升级上来时（config.json 里还没有 exit_tz_old_off）已有的官方账号记进 exit_tz_off，只做一次
cp "$H/.cca/config.json" "$T/config.tz"
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c.pop("exit_tz_old_off")'
out=$(run cca tz 副号 2>/dev/null); rc=$?
ok "升级上来时已有的账号：时区跟出口关掉（记进 exit_tz_off，config.json 记下做过了），_gui state 里也是关着的" '[ $rc -eq 0 ] && [ "$out" = off ] && cfgok "c[\"exit_tz_old_off\"] == True and \"$bid\" in c[\"exit_tz_off\"]" && gj state | jok "not any(a[\"exit_tz\"] for a in d[\"tools\"][0][\"accounts\"] if a[\"kind\"] == \"oauth\")"'
run cca tz 副号 on >/dev/null 2>&1; out=$(run cca tz 副号 2>/dev/null)
ok "只做一次：之后自己打开的不会再被关掉" '[ "$out" = on ] && cfgok "\"$bid\" not in c.get(\"exit_tz_off\", [])"'
cp "$T/config.tz" "$H/.cca/config.json"
mkdir -p "$T/risk"; printf '{"countryCode":"us","trust_score":97}' > "$T/risk/203.0.113.2.json"
out=$(run CCA_TTY="$(ans)" cca app 副号 2>&1); rc=$?; rm -f "$T/risk/203.0.113.2.json"
ok "出口检测没给时区：说一句这次用这台 Mac 的时区，照样打开、不带 TZ" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "没拿到出口所在地的时区，这次 副号 的浏览器和 App 用这台 Mac 的时区" && ! grep -F -- "[$T/Claude.app]" open.log | tail -n 1 | grep -qF "TZ="'
# 打开前比对（docs/dev/isolation.md「打开前比对」）：浏览器、App 的时区和语言跟出口所在地对不上时先问再打开。沙箱里这台 Mac 平常在洛杉矶
# （和假的出口一样），这里换到台北；假的出口在美国，副号 走 203.0.113.2
emapps() { grep -cF -- "[$T/Claude.app]" open.log; }
emlast() { grep -F -- "[$1]" open.log | tail -n 1; }   # emlast App：最后一次打开它的那一行
eq=$(em cca tz 副号 2>&1 >/dev/null); n0=$(emapps)
out=$(em CCA_TTY="$(ans)" cca app 副号 2>&1); rc=$?
ok "打开前比对：开着「时区跟出口」的对得上，不问、不说" '[ $rc -eq 0 ] && [ "$(emapps)" = $((n0 + 1)) ] && ! printf "%s" "$out$eq" | grep -q "对不上"'
run cca tz 副号 off >/dev/null 2>&1; n0=$(emapps)
out=$(em CCA_TTY="$(ans '')" cca app 副号 2>&1); rc=$?
ok "打开前比对：关着「时区跟出口」、这台 Mac 的时区和出口对不上，先问；说清楚哪里对不上、怎么对上，回车是不打开" '[ $rc -eq 1 ] && [ "$(emapps)" = "$n0" ] && printf "%s" "$out" | grep -qF "副号 的 Claude App 和出口对不上：时区是 Asia/Taipei，出口在 US（America/Los_Angeles）" && printf "%s" "$out" | grep -qF "「时区跟出口」关着：打开它，以后这个账号的浏览器和 App 都照出口所在地来（时区）" && printf "%s" "$out" | grep -qF "1. 用出口的时区打开，以后都这样" && printf "%s" "$out" | grep -qF "输入编号（回车是 4）" && printf "%s" "$out" | grep -qF "没有打开"'
out=$(em CCA_TTY="$(ans 2)" cca app 副号 2>&1); rc=$?
em CCA_TTY="$(ans 4)" cca app 副号 >/dev/null 2>&1; rc2=$?
ok "打开前比对：选「这次照样打开」用这台 Mac 的时区打开，什么都不记，下次还问" '[ $rc -eq 0 ] && [ "$(emapps)" = $((n0 + 1)) ] && ! emlast "$T/Claude.app" | grep -qF "TZ=" && cfgok "\"exit_match_ok\" not in c" && [ $rc2 -eq 1 ]'
out=$(em CCA_TTY="$(ans 3)" cca app 副号 2>&1); rc=$?
out2=$(em CCA_TTY="$(ans)" cca app 副号 2>&1); rc2=$?
ok "打开前比对：选「照样打开，以后不再问」记进 exit_match_ok（账号目录名 → 国家:时区:语言），对不上的还是这几样时不再问" '[ $rc -eq 0 ] && cfgok "c[\"exit_match_ok\"] == {\"$bid\": [\"US:Asia/Taipei:\"]}" && printf "%s" "$out" | grep -qF "要重新问：cca tz 副号 off" && [ $rc2 -eq 0 ] && [ "$(emapps)" = $((n0 + 3)) ] && ! printf "%s" "$out2" | grep -q "对不上"'
emst=$(em cca _gui state </dev/null 2>/dev/null)
ok "_gui state 的 exit_match：照最近一次的出口检测说对不对得上（不联网）；选过不再问的带 muted；同一句 cca tz、cca check 也说" 'printf "%s" "$emst" | jok "[a[\"exit_match\"] for a in d[\"tools\"][0][\"accounts\"] if a[\"email\"] == \"bob@example.com\"] == [{\"result\": \"mismatch\", \"muted\": True, \"message\": \"时区 Asia/Taipei 和出口 US（America/Los_Angeles）对不上（选过以后不再问；改一次「时区跟出口」就重新问）\"}]" && em cca tz 副号 2>&1 | grep -qF "时区 Asia/Taipei 和出口 US（America/Los_Angeles）对不上（选过以后不再问" && em cca check 副号 2>&1 | grep -qF "时区 Asia/Taipei 和出口 US（America/Los_Angeles）对不上（选过以后不再问"'
ok "health.json 记下出口所在地的时区和这个账号的浏览器、App 的语言（没另外设过的照系统的）" '"$TESTBIN" check -f "h=$BD/health.json" "h[\"timezone\"] == \"America/Los_Angeles\" and h[\"languages\"] == {\"browser\": \"en-US\", \"app\": \"en-US\"}"'
printf '{"countryCode":"jp","timezone":"Asia/Tokyo","trust_score":97}' > "$T/risk/203.0.113.2.json"
out=$(em CCA_TTY="$(ans '')" cca app 副号 2>&1); rc=$?
ok "打开前比对：出口换了国家，选过「以后不再问」的也重新问" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -qF "时区是 Asia/Taipei，出口在 JP（Asia/Tokyo）"'
run cca tz 副号 on >/dev/null 2>&1; cfgok '"exit_match_ok" not in c'; rc3=$?
mkdir -p "$BD/chrome/Default"; [ -s "$BD/chrome/Default/Preferences" ] || echo '{}' > "$BD/chrome/Default/Preferences"
cp "$BD/chrome/Default/Preferences" "$T/em.prefs"
"$TESTBIN" edit "p=$BD/chrome/Default/Preferences" 'p["intl"] = {"accept_languages": "zh-TW,zh,en-US,en"}'
out=$(em CCA_TTY="$(ans '')" cca web 副号 2>&1); rc=$?
out3=$(em cca web 副号 2>&1 </dev/null); rc4=$?; out4=$(em CCA_TTY="$(ans 2)" cca web 副号 2>&1); rc5=$?
ok "只是语言对不上、「时区跟出口」开着：没有用出口的时区那一项，提示里也不说去打开它；选以后不再问，写的重新问的办法不会把开关关掉" '[ $rc4 -eq 1 ] && printf "%s" "$out3" | grep -qF "在终端里运行 cca web 副号" && ! printf "%s" "$out3$out" | grep -qE "先打开「时区跟出口」|用出口的时区" && [ $rc5 -eq 0 ] && cfgok "c[\"exit_match_ok\"] == {\"$bid\": [\"JP::zh\"]}" && printf "%s" "$out4" | grep -qF "要重新问：cca tz 副号 on）"'
run cca tz 副号 on >/dev/null 2>&1
"$TESTBIN" edit "p=$BD/chrome/Default/Preferences" 'p["intl"] = {"accept_languages": "en-US,en"}'
out2=$(em CCA_TTY="$(ans)" cca web 副号 2>&1); rc2=$?
ok "改一次「时区跟出口」的开关，记下的不再问就不算了；时区对得上时也比语言：浏览器是中文、出口在日本时问，英语哪里都算" '[ $rc3 -eq 0 ] && [ $rc -eq 1 ] && printf "%s" "$out" | grep -qF "副号 的浏览器和出口对不上：语言是 zh-TW，出口在 JP（Asia/Tokyo）" && printf "%s" "$out" | grep -qF "设置 → 语言" && printf "%s" "$out" | grep -qF "回车是 3" && [ $rc2 -eq 0 ] && ! printf "%s" "$out2" | grep -q "对不上"'
cp "$T/em.prefs" "$BD/chrome/Default/Preferences"; rm -f "$T/risk/203.0.113.2.json" "$T/em.prefs"
run cca tz 副号 off >/dev/null 2>&1; emg="$bid:US:Asia/Taipei:"; : > "$T/em.ev"; : > open.log
em CCA_EVENTS="$T/em.ev" cca web 副号 >/dev/null 2>&1 </dev/null; rc=$?
em CCA_GRANT="exit_mismatch:别的账号:US:Asia/Taipei:" cca web 副号 >/dev/null 2>&1 </dev/null; rc2=$?
ok "打开前比对，图形界面里：记一条 consent（几种同意在 choices 里，平常的就是 grant；范围是哪个账号的哪几样，没有出口 IP）和 fail 的 exit_mismatch，没打开；给别的账号的同意不算" '[ $rc -eq 1 ] && [ $rc2 -eq 1 ] && [ ! -s open.log ] && grep "\"ev\":\"consent\"" "$T/em.ev" | jok "d[\"item\"] == \"exit_mismatch\" and d[\"grant\"] == \"exit_mismatch:$emg\" and d[\"default\"] == \"no\" and d[\"refuse\"] == \"不打开\" and [(x[\"grant\"], x[\"label\"]) for x in d[\"choices\"]] == [(\"exit_mismatch.follow:$emg\", \"用出口的时区打开，以后都这样\"), (\"exit_mismatch:$emg\", \"这次照样打开\"), (\"exit_mismatch.keep:$emg\", \"照样打开，以后不再问\")]" && grep "\"ev\":\"fail\"" "$T/em.ev" | jok "d[\"code\"] == \"exit_mismatch\""'
em CCA_GRANT="exit_mismatch:$emg" cca web 副号 >/dev/null 2>&1 </dev/null; rc=$?; out=$(emlast "$T/fakechrome/Google Chrome.app")
em CCA_GRANT="exit_mismatch.follow:$emg" cca web 副号 >/dev/null 2>&1 </dev/null; rc2=$?; out2=$(grep -F "[about:blank]" open.log | tail -n 1)
ok "打开前比对，带着同意重新运行：平常的同意照样打开；exit_mismatch.follow 打开「时区跟出口」，这一次就带上出口的时区" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "https://claude.ai/" && ! printf "%s" "$out" | grep -qF "TZ=" && [ $rc2 -eq 0 ] && printf "%s" "$out2" | grep -qF -- "[--env] [TZ=America/Los_Angeles]" && cfgok "\"exit_tz_off\" not in c"'
run cca tz 副号 off >/dev/null 2>&1; : > osascript.log; : > claude.log; : > open.log
echo st-em > "$T/oauth_flow"   # 假 claude 照真的走：经 BROWSER 打开登录页，等浏览器跳回本机的端口（下面这个循环扮演浏览器，登录页打开了才跳）
( p=""; i=0
  while [ -z "$p" ] && [ $i -lt 150 ]; do
	p=$(sed -n 's/.*oauth\/authorize.*localhost%3A\([0-9]*\)%2Fcallback.*/\1/p' open.log | tail -n 1)
	i=$((i + 1)); [ -n "$p" ] || sleep 0.1
  done
  [ -z "$p" ] || /usr/bin/curl -q -s --noproxy '*' -o /dev/null "http://localhost:$p/callback?code=good-em&state=st-em" ) &
out=$(em CCA_TTY="$(ans 2)" cca login 副号 2>&1); rc=$?; wait $!; rm -f "$T/oauth_flow"
ok "登录前也比：先在终端里问，答应了，Claude Code 登录时经 cca _browser 打开登录页不再问第二遍（CCA_EXIT_MATCH），也不弹对话框" '[ $rc -eq 0 ] && [ "$(printf "%s" "$out" | grep -c "仍然打开吗")" = 1 ] && grep -q "ARGS: auth login" claude.log && grep -q "oauth/authorize" open.log && ! grep -q "cca-ask" osascript.log'
n1=$(grep -c "ARGS: auth login" claude.log); n2=$(grep -c "ARGS: auth logout" claude.log); out=$(em CCA_TTY="$(ans '')" cca login 副号 2>&1); rc=$?
ok "登录前比对，选了不打开：不起登录，原来的登录也还在（先比，答应了才退出）" '[ $rc -ne 0 ] && [ "$(grep -c "ARGS: auth login" claude.log)" = "$n1" ] && [ "$n2" -gt 0 ] && [ "$(grep -c "ARGS: auth logout" claude.log)" = "$n2" ] && printf "%s" "$out" | grep -qF "副号 原来的登录还在，没有退出"'
embr() { em CCA_ACCOUNT="副号(bob@example.com)" cca _browser "$1" </dev/null; }
: > osascript.log; echo 0 > "$T/dialog"; out=$(embr https://example.com/cca-em-no 2>&1); rc=$?
echo 2 > "$T/dialog"; embr https://example.com/cca-em-once >/dev/null 2>&1; rc2=$?
rm -f "$T/dialog"; out3=$(embr https://example.com/cca-em-none 2>&1); rc3=$?
ok "会话里点开的链接（cca _browser）：终端是工具的，弹系统的对话框问，第一个按钮（回车）是不打开、退出码 10；选照样打开就打开；弹不出来时不打开，说在哪里问" '[ $rc -eq 10 ] && [ $rc2 -eq 0 ] && [ $rc3 -eq 1 ] && ! grep -qE "cca-em-no(ne)?\]" open.log && grep -q "cca-em-once\]" open.log && grep -qF "[cca-ask] [副号 的浏览器和出口对不上] [仍然打开吗？" osascript.log && grep -qF "[不打开] [用出口的时区打开，以后都这样] [这次照样打开] [照样打开，以后不再问]" osascript.log && printf "%s" "$out3" | grep -qF "在终端里运行 cca web 副号，或者先打开「时区跟出口」：cca tz 副号 on"'
: > osascript.log; echo 2 > "$T/dialog"; out=$(printf '%s\n' "https://claude.ai/magic-link#tok-em" | em CCA_DIALOG=1 cca _mail-open "副号(bob@example.com)" 2>&1); rc=$?
ok "后台任务不带 CCA_DIALOG（邮箱助手打开链接的 cca _mail-open，从带着它的命令里起的）：对不上、没同意过的不弹对话框，不打开，说在哪里问" '[ $rc -eq 3 ] && ! grep -q "cca-ask" osascript.log && ! grep -q "tok-em" open.log && printf "%s" "$out" | grep -qF "在终端里运行 cca web 副号"'
: > osascript.log; n0=$(emapps); echo 0 > "$T/dialog"; em "$L/Claude 副号.app/Contents/MacOS/cca-launcher" >/dev/null 2>&1; rc=$?; n1=$(emapps); nd=$(grep -c "没有打开" osascript.log)
echo 1 > "$T/dialog"; em "$L/Claude 副号.app/Contents/MacOS/cca-launcher" >/dev/null 2>&1; rc2=$?
ok "启动器：也弹对话框问；选了不打开就完了，不再弹「没有打开」；选用出口的时区就打开「时区跟出口」再开" '[ $rc -eq 0 ] && [ "$n1" = "$n0" ] && [ "$nd" = 0 ] && [ $rc2 -eq 0 ] && emlast "$T/Claude.app" | grep -qF -- "[--env] [TZ=America/Los_Angeles]" && [ "$(run cca tz 副号 2>/dev/null)" = on ]'
rm -f "$T/dialog"; run cca tz 副号 off >/dev/null 2>&1; n0=$(emapps)
em CCA_SKIP_CHECK=1 cca app 副号 >/dev/null 2>&1 </dev/null; rc=$?
ok "跳过了出口检测（CCA_SKIP_CHECK）没有出口可比：不问" '[ $rc -eq 0 ] && [ "$(emapps)" = $((n0 + 1)) ]'
mv "$H/Library/Preferences/.GlobalPreferences.plist" "$T/em.global"; : > open.log
out=$(run CCA_TTY="$(ans)" cca web 副号 2>&1); rc=$?; emst=$(run cca _gui state </dev/null 2>/dev/null); mv "$T/em.global" "$H/Library/Preferences/.GlobalPreferences.plist"
"$TESTBIN" edit "h=$BD/health.json" 'h.pop("languages")'; emst2=$(run cca _gui state </dev/null 2>/dev/null)
ok "读不到系统的语言设置：不当成对得上，说一句没法比、照样打开，_gui state 里是 unknown；以前的版本测的（没记语言）算还没测过，是 null" '[ $rc -eq 0 ] && [ "$(printf "%s" "$out" | grep -c "读不到系统的语言设置，没法比对语言")" = 1 ] && grep -q "https://claude.ai/" open.log && printf "%s" "$emst" | jok "[a[\"exit_match\"] for a in d[\"tools\"][0][\"accounts\"] if a[\"email\"] == \"bob@example.com\"] == [{\"result\": \"unknown\", \"muted\": False, \"message\": \"读不到系统的语言设置，没法比对语言\"}]" && printf "%s" "$emst2" | jok "[a[\"exit_match\"] for a in d[\"tools\"][0][\"accounts\"] if a[\"email\"] == \"bob@example.com\"] == [None]"'
printf '{"countryCode":"us","trust_score":97}' > "$T/risk/203.0.113.2.json"; : > open.log
out=$(run CCA_TTY="$(ans)" cca web 副号 2>&1); rc=$?
ok "没拿到出口的时区、出口那个国家又不止一个时区：不当成对得上，说一句没法比（只说一遍），照样打开" '[ $rc -eq 0 ] && [ "$(printf "%s" "$out" | grep -c "没拿到出口所在地的时区，没法比对时区")" = 1 ] && ! printf "%s" "$out" | grep -q "对不上" && grep -q "https://claude.ai/" open.log'
run cca tz 副号 on >/dev/null 2>&1
out=$(run CCA_TTY="$(ans)" cca web 副号 2>&1); out2=$(run CCA_TTY="$(ans)" cca login 副号 2>&1); rc=$?; rm -f "$T/risk/203.0.113.2.json"
ok "开着「时区跟出口」、没拿到出口的时区：打开网页版时说过改用这台 Mac 的时区，比对不说第二遍；登录时没人说过，由比对说" '[ $rc -eq 0 ] && [ "$(printf "%s" "$out" | grep -c "没拿到出口所在地的时区")" = 1 ] && printf "%s" "$out" | grep -qF "用这台 Mac 的时区" && [ "$(printf "%s" "$out2" | grep -c "没拿到出口所在地的时区，没法比对时区")" = 1 ]'
fakerun Claude --user-data-dir="$BD/desktop" --proxy-server=x
sleep 0.5; n_open=$(grep -c "user-data-dir=$BD/desktop" open.log)
out=$(run CCA_TTY="$(ans)" cca app 副号 2>&1); rc=$?
ok "cca app：已有实例代理不符、没有可信启动记录时拒绝激活，不开第二份也不杀用户进程" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "启动记录" && [ "$(grep -c "user-data-dir=$BD/desktop" open.log)" = "$n_open" ] && kill -0 "$FAKEPID"'
out=$(run CCA_TTY="$(ans y)" cca rm 副号 2>&1); rc=$?
ok "cca rm：这个账号的 Claude App 开着时不删" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "Claude App 还开着" && grep -q "副号(bob@example.com)" "$H/.cca/accounts.json"'
kill $FAKEPID 2>/dev/null; wait $FAKEPID 2>/dev/null
printf '%s\n' "$$" > "$T/app-owner"
out=$(run CCA_TTY="$(ans)" cca app 副号 2>&1); rc=$?
n_open=$(grep -c "user-data-dir=$BD/desktop" open.log)
out2=$(run CCA_TTY="$(ans)" cca app 副号 2>&1); rc2=$?
ok "cca app：本次启动有运行记录，PID、启动时间、账号目录与代理一致时复用实例" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && printf "%s" "$out2" | grep -q "副号 的 Claude App 已经开着，已切到前面" && [ "$(grep -c "user-data-dir=$BD/desktop" open.log)" = "$n_open" ] && [ "$(stat -f %Lp "$BD/app-runtime.json")" = 600 ]'
rm -f "$T/app-owner" "$T/app-open/$((900000000 + $$))"
# cca _browser 没打开时在终端里说一声（docs/dev/isolation.md「启动前后的检查」）：Claude Code 起它时 stdin、stdout、stderr 都接到 /dev/null，
# 它说什么用户都看不到。账号的 Chrome 开着（owner 是这个回归）、启动记录没了（像 3.9.11 以前核对不过去时开着的那个）：拒绝接着用
brkey="副号(bob@example.com)"; printf '%s\n' "$$" > "$T/app-owner"
run CCA_ACCOUNT="$brkey" cca _browser https://example.com/cca-br-first >/dev/null 2>&1; rc=$?
rm -f "$BD/browser-runtime.json"
sl_pty 'cca _browser https://example.com/cca-br-hidden </dev/null >/dev/null 2>&1' CCA_ACCOUNT="$brkey" CCA_DOCK_PREFS="$T/dock/dock.plist" CCA_DOCK_SETTLE=0
ok "cca _browser 没打开、stdout 和 stderr 都接到 /dev/null 时（Claude Code 就这样调它）：把原因写到它的终端上，网址没交给开着的那个" '[ $rc -eq 0 ] && grep -q "cca-br-first" open.log && grep -q "没能在 副号 专属的浏览器里打开网页：" "$T/sl.log" && grep -q "请退出这个账号的 Chrome" "$T/sl.log" && ! grep -q "cca-br-hidden" open.log'
sl_pty 'cca _browser https://example.com/cca-br-shown' CCA_ACCOUNT="$brkey" CCA_DOCK_PREFS="$T/dock/dock.plist" CCA_DOCK_SETTLE=0
ok "cca _browser 的 stderr 就是终端时照常说，只说一遍" '[ "$(grep -c "请退出这个账号的 Chrome" "$T/sl.log")" = 1 ] && ! grep -q "没能在 副号 专属的浏览器里打开网页" "$T/sl.log"'
rm -f "$T/app-owner" "$T/app-open/$((900000000 + $$))"
sl_pty 'cca _browser https://example.com/cca-br-quiet </dev/null >/dev/null 2>&1' CCA_ACCOUNT="$brkey" CCA_DOCK_PREFS="$T/dock/dock.plist" CCA_DOCK_SETTLE=0
ok "cca _browser 打开了就什么都不说（和以前一样）" 'grep -q "cca-br-quiet" open.log && ! grep -q "没能在" "$T/sl.log"'
touch "$T/open_noprofile"
out=$(run CCA_APP_WAIT=1 CCA_TTY="$(ans)" cca app alice 2>&1); rc=$?   # 等不到的：只等 1 秒
ok "cca app：Claude App 不认独立资料目录时关掉并说明" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "本次正在使用 alice@example.com 自己的资料目录"'
rm -f "$T/open_noprofile"; : > osascript.log
run "$L/Claude 副号.app/Contents/MacOS/cca-launcher" >/dev/null 2>&1; rc=$?
ok "启动器：调用 cca app 打开对应账号" '[ $rc -eq 0 ] && [ ! -s osascript.log ] && [ "$(grep -c "user-data-dir=$BD/desktop" open.log)" = $((n_open + 1)) ]'
printf '{"countryCode":"CN","trust_score":90}' > "$T/risk/203.0.113.2.json"
run "$L/Claude 副号.app/Contents/MacOS/cca-launcher" >/dev/null 2>&1; rc=$?
ok "启动器：打不开时弹窗说明原因" '[ $rc -ne 0 ] && grep -q "Claude 副号 没有打开" osascript.log && grep -q "中国大陆" osascript.log'
rm -f "$T/risk/203.0.113.2.json"

edit_table 'j["alice@corp.example"] = "US-A"'
run cca app --launchers >/dev/null 2>&1
ok "启动器重名：邮箱 @ 前面一样、又都没有别名时，改用完整邮箱" '[ -d "$L/Claude alice@example.com.app" ] && [ -d "$L/Claude alice@corp.example.app" ] && [ ! -e "$L/Claude alice.app" ] && [ -d "$L/Claude 副号.app" ]'
edit_table 'j.pop("alice@corp.example")'
run cca app --launchers >/dev/null 2>&1
ok "启动器：不再重名后改回短名字" '[ -d "$L/Claude alice.app" ] && [ ! -e "$L/Claude alice@corp.example.app" ] && [ ! -e "$L/Claude alice@example.com.app" ]'

fi
if sect 3d after 3b; then
# 3d. DNS / WebRTC 泄露检测（照 ip.net.coffee 的 DNS、WebRTC 检测页）：和出口检测同时在后台跑，只提示不拦。DNS 经账号的端口测，
#     结果按 线路|节点 缓存（启动不用每次等它），cca check 重新测；WebRTC 直连问 STUN（平时 CCA_STUN 指向不通的端口）
rm -f "$H/.cca/leak.json"; : > curl.log; mkdir -p "$T/dns" "$T/geo"
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "启动时顺带测泄露：DNS 经账号的端口解析一次性的子域名、再问是哪些解析器来查的（归属地也经它查）；WebRTC 直连问 STUN（未取得 IP 记为未验证）；横幅里一句话" '[ $rc -eq 3 ] && grep -qE "^CURL via :7901 https://[0-9a-f]{20}-1\.d\.ip\.net\.coffee/pixel\.gif$" curl.log && grep -qE "^CURL via :7901 https://ip\.net\.coffee/api/dns/result/[0-9a-f]{20}$" curl.log && grep -q "^CURL via :7901 https://ip.net.coffee/api/geoip/203.0.113.53$" curl.log && printf "%s" "$out" | grep -q "泄露  DNS 未发现地区异常 · WebRTC 没测成" && [ "$(stat -f %Lp "$H/.cca/leak.json")" = 600 ]'
n0=$(grep -c "pixel.gif" curl.log)
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1)
ok "DNS 的结果按 线路|节点 缓存：再启动不再测（不拖慢启动），横幅照样有" '[ "$(grep -c "pixel.gif" curl.log)" = "$n0" ] && printf "%s" "$out" | grep -q "泄露  DNS 未发现地区异常 · WebRTC 没测成"'
printf '%s\n' 223.5.5.5 203.0.113.53 > "$T/dns/7902"
printf '{"country": "China", "region": "Zhejiang", "city": "Hangzhou", "isp": "Alibaba", "country_code": "cn"}' > "$T/geo/223.5.5.5.json"
out=$(run CCA_TTY="$(ans)" cca @副号 --version 2>&1); rc=$?
ok "DNS 泄露（账号出口那边用了中国大陆的解析器）：说明是哪个解析器、该查哪个节点，横幅里标出来，照常启动" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "DNS 泄露：经这个账号的端口访问网站时，域名是中国大陆的 DNS 服务器解析的（223.5.5.5 China · Alibaba）" && printf "%s" "$out" | grep -q "上的节点 US-B：" && printf "%s" "$out" | grep -q "泄露  DNS 泄露（1 个解析器在中国大陆） · WebRTC 没测成"'
# cca check 的开始时间是整秒（date +%s），在它之前测的才重测：紧跟着上面那次启动、同一秒里刚测过的还算新的（少两个请求）。
# 辅助程序快了以后常常落在同一秒里：等过了这一秒再跑
ls_now=$(date +%s); while [ "$(date +%s)" = "$ls_now" ]; do sleep 0.1; done
n0=$(grep -c "pixel.gif" curl.log)
out=$(run cca check 2>&1)
ok "cca check：DNS 重新测（不用启动时缓存的），注明解析器在哪；有泄露的那个账号另外说明" '[ "$(grep -c "pixel.gif" curl.log)" = $((n0 + 4)) ] && printf "%s" "$out" | grep -q "DNS 未发现地区异常（1 个解析器：United States；非浏览器实测） · WebRTC 没测成" && printf "%s" "$out" | grep -q "DNS 泄露（1 个解析器在中国大陆）" && printf "%s" "$out" | grep -q "DNS 泄露：经这个账号的端口"'
"$TESTBIN" stun "$T" & STUN_PID=$!
for i in $(seq 1 50); do [ -s "$T/stun.port" ] && break; sleep 0.1; done; STUN="127.0.0.1:$(cat "$T/stun.port")"
echo 192.0.2.77 > "$T/stun_ip"
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "WebRTC：宿主 STUN 看到的不是账号的出口，但也不是中国大陆的地址：横幅里只是备注（探针 IP、在哪；归属地直连查，不经账号的出口），不警告" '[ $rc -eq 3 ] && grep -qx "STUN 192.0.2.77" "$T/stun.log" && printf "%s" "$out" | grep -q "泄露  DNS 未发现地区异常 · WebRTC 备注：STUN 看到 192.0.2.77（United States · Example ISP），与账号的出口不同" && grep -qx "CURL direct https://ip.net.coffee/api/geoip/192.0.2.77" curl.log && ! grep -q "via :7901 https://ip.net.coffee/api/geoip/192.0.2.77" curl.log && ! printf "%s" "$out" | grep -q "WebRTC 直连风险"'
ok "WebRTC 备注记进 health.json（状态 note，说明给 App 看）" 'grep -qE "\"webrtc\": *\"note\"" "$H"/.cca/accounts/*/health.json && grep -q "不是中国大陆的地址，只作提醒" "$H"/.cca/accounts/*/health.json'
out=$(run CCA_TTY="$(ans)" cca app 副号 2>&1); rc=$?
ok "cca app：不是中国大陆的地址不另外说明，照常打开" '[ $rc -eq 0 ] && ! printf "%s" "$out" | grep -q "WebRTC 直连风险"'
echo 198.51.100.77 > "$T/stun_ip"
mkdir -p "$T/geo"
printf '{"country": "China", "region": "", "city": "", "isp": "Example CN", "country_code": "cn"}' > "$T/geo/198.51.100.77.json"
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "WebRTC：看到的是中国大陆的地址才算风险：横幅里标出来；命令行启动不另外警告" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "WebRTC 直连风险：198.51.100.77（China · Example CN）" && ! printf "%s" "$out" | grep -q "WebRTC 直连风险：本机 UDP"'
n0=$(grep -c "^STUN " "$T/stun.log")
out=$(run CCA_REMOTE_LOGIN=1 CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
out2=$(run CCA_REMOTE_LOGIN=1 cca check alice 2>&1)
ok "服务器上（没有账号专属的浏览器和桌面 App，CCA_REMOTE_LOGIN=1 模拟）不测 WebRTC：启动横幅、cca check 里只说 DNS，不问 STUN" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "泄露  DNS 未发现地区异常" && printf "%s" "$out2" | grep -q "DNS 未发现地区异常（1 个解析器" && ! printf "%s" "$out$out2" | grep -q WebRTC && [ "$(grep -c "^STUN " "$T/stun.log")" = "$n0" ]'
out=$(run CCA_TTY="$(ans)" cca app 副号 2>&1); rc=$?
ok "cca app：中国大陆的地址另外说明（不声称已经验证浏览器），照常打开" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "WebRTC 直连风险：本机 UDP 的 STUN 探测看到中国大陆的地址" && printf "%s" "$out" | grep -q "未验证浏览器"'
edit_table 'j["carol@example.com"] = "US-C"'
out=$(run CCA_TTY="$(ans)" cca @carol --version 2>&1); rc=$?
ok "要在账号的浏览器里登录时，WebRTC 泄露先说一声（登录页在那个浏览器里打开）" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "WebRTC 直连风险：" && grep -q "ARGS: auth login --claudeai --email carol@example.com" claude.log'
run CCA_TTY="$(ans y)" cca rm carol >/dev/null 2>&1
echo 198.18.0.77 > "$T/stun_ip"
printf 'not json' > "$T/geo/198.18.0.77.json"
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "WebRTC：看到了别的地址、归属地查不到：说不清是不是中国大陆，记为没测成，不警告也不当作没问题" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "WebRTC 没测成（STUN 看到 198.18.0.77，归属地没查到" && ! printf "%s" "$out" | grep -q "WebRTC 直连风险"'
echo 203.0.113.1 > "$T/stun_ip"
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1)
ok "直连 STUN 看到的就是账号的出口：仅确认 STUN 出口一致" 'printf "%s" "$out" | grep -q "泄露  DNS 未发现地区异常 · WebRTC：STUN 出口一致（浏览器状态未验证）"'
kill "$STUN_PID" 2>/dev/null; wait "$STUN_PID" 2>/dev/null; STUN="" STUN_PID=""
edit_table 'j["leak_check"] = False' "$H/.cca/config.json"; rm -f "$H/.cca/leak.json"; n0=$(grep -c "pixel.gif" curl.log)
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
edit_table 'j.pop("leak_check")' "$H/.cca/config.json"
ok "config.json 的 leak_check 设成 false：不测泄露（一个请求都不发），横幅里没有这一行" '[ $rc -eq 3 ] && [ "$(grep -c "pixel.gif" curl.log)" = "$n0" ] && ! printf "%s" "$out" | grep -q "泄露  "'
touch "$T/dns_down"
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
rm -f "$T/dns_down"
ok "ip.net.coffee 的 DNS 检测接口连不上：注明没测成，照常启动" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "泄露  DNS 没测成.* · WebRTC 没测成"'
rm -rf "$T/dns" "$T/geo" "$T/stun_ip" "$H/.cca/leak.json"

fi
if sect 3e after 3b; then
# 3e. 远程会话（docs/dev/remote.md）：开关没开、不在终端里时照原样直接运行；开着、又在终端里时客户端跑在会话宿主里
#     （环境、参数、退出码都和直接运行一样）。宿主和接入端自己的行为在 tests/remote_host.rs（unit 一节）
rs_pty() {   # rs_pty 环境…：在真的终端里（script，不设 CCA_TTY）运行 cca @alice --version，退出码写进 $T/rs.rc，完了建 $T/rs.done
	rm -f "$T/rs.done" "$T/rs.rc"
	{ for i in $(seq 1 300); do [ -f "$T/rs.done" ] && break; sleep 0.1; done; } |
		script -q "$T/rs.log" env -i LANG=en_US.UTF-8 HOME="$H" CCA_T="$T" CCA_LOCALTIME="$T/localtime" CCA_COST=off CCA_FP_AUTO=off CCA_SESSION_LIMIT=off CCA_RISK=off CCA_COST_LINE=off CCA_GATEWAY= CCA_RESOLV_CONF="$T/resolv.conf" CCA_STUN=127.0.0.1:9 CCA_HELPER="$HELPERWRAP" CCA_CLAUDE_APP="$T/Claude.app" CCA_CODEX_APP="$T/ChatGPT.app" CCA_GEMINI_APP="$T/Gemini.app" CCA_AGY_APP="$T/Antigravity.app" CCA_RETRY_WAIT=0 "$@" \
		PATH="$T/bin:$H/.local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" TERM=dumb /bin/bash -c 'cca @alice --version; echo $? > "$CCA_T/rs.rc"; touch "$CCA_T/rs.done"' >/dev/null 2>&1
}
rs_last() { grep "^$1:" claude.log | tail -n 1; }   # 假 claude 最近一次记下的参数（ARGS）、环境（ENV）
rs_pty CCA_REMOTE=
rs_pop=$(rs_last ARGS)
# 下面比参数都拿 popup 关着的那一次做底（popup 开着时 cca 带上自己弹通知的那三个钩子，见这一节最后），这一节完了拿掉
edit_table 'j["popup"] = False' "$H/.cca/config.json"; : > claude.log
rs_pty CCA_REMOTE=
rs_args=$(rs_last ARGS); rs_env=$(rs_last ENV)
rs_inl="${rs_args% --version}"; rs_inl="${rs_inl%?}, \"tui\": \"default\"} --version"   # 用普通屏幕时：--settings 最后多了 tui（Claude Code 不进全屏）
ok "开关没开、在终端里：照原样直接运行（没有会话目录），退出码透传；config.json 的 popup 是 false 时不带 cca 自己的「做完了 / 在等你」钩子（参数里没有 _remote-hook；--settings 里照旧只有记下会话的那一个）" '[ "$(cat "$T/rs.rc")" = 3 ] && [ -n "$rs_env" ] && [ ! -e "$H/.cca/remote" ] && ! printf "%s" "$rs_args" | grep -q -- "_remote-hook" && [ "$("$TESTBIN" fx hookless "$rs_args" "$(basename "$AD")")" != BAD ]'
ok "popup 开着（macOS 上的默认）：远程会话没开也带上那三个钩子（这台 Mac 上弹 Claude Code 的「做完了 / 在等你」），别的参数一样" '[ "$("$TESTBIN" fx notifyless "$rs_pop")" = "$rs_args" ] && printf "%s" "$rs_pop" | grep -q -- "_remote-hook"'
: > claude.log
run CCA_REMOTE=1 cca @alice --version >/dev/null 2>&1; rc=$?
ok "CCA_REMOTE=1、不在终端里（界面 App、脚本）：照原样直接运行；开关开着就带上 cca 自己的「做完了 / 在等你」钩子（--settings 里的 Stop、PermissionRequest、Notification，回调 cca _remote-hook：不在宿主里时它什么都不做），别的参数一样" '[ $rc -eq 3 ] && [ "$("$TESTBIN" fx notifyless "$(rs_last ARGS)")" = "$rs_args" ] && [ ! -e "$H/.cca/remote" ]'
: > claude.log
rs_pty CCA_REMOTE=1
ok "CCA_REMOTE=1、在终端里：客户端跑在会话宿主里，它看到的参数（带着那几个钩子）、环境（代理、配置目录、fd 3 关着……）和直接运行时一样，退出码透传" '[ "$(cat "$T/rs.rc")" = 3 ] && [ "$("$TESTBIN" fx notifyless "$(rs_last ARGS)")" = "$rs_args" ] && [ "$(rs_last ENV)" = "$rs_env" ] && [ "$(stat -f %Lp "$H/.cca/remote")" = 700 ]'
ok "会话结束：登记、socket 和说明都删掉" '! ls "$AD"/cli-*.json >/dev/null 2>&1 && [ -z "$(ls "$H/.cca/remote")" ]'
# 远程启动起的会话（docs/dev/launch.md）：启动器已经把 cca 放进无头的会话宿主里了（CCA_REMOTE_HOSTED 是那个会话的编号），在终端里也不再套一层
touch "$T/hold"; : > claude.log
rs_pty CCA_REMOTE=1 CCA_REMOTE_HOSTED=0123456789abcdef0123456789abcdef &
rs_bg=$!
for rs_i in $(seq 1 150); do grep -q "^ENV:" claude.log 2>/dev/null && break; sleep 0.1; done
rs_rows=$(run cca remote list 2>/dev/null)
rm -f "$T/hold"; wait "$rs_bg"
ok "远程启动起的会话（CCA_REMOTE_HOSTED）：已经在启动器起的无头宿主里，在终端里也不再套一层（这台机器上没有多出一个会话）；参数（带着钩子）、环境照旧，这个变量不传给客户端，退出码透传；用普通屏幕（--settings 里多了 tui: default，不进全屏）" '[ "$(cat "$T/rs.rc")" = 3 ] && grep -q "^ENV:" claude.log && [ -z "$rs_rows" ] && [ "$("$TESTBIN" fx notifyless "$(rs_last ARGS)")" = "$rs_inl" ] && rs_last ARGS | grep -q -- "_remote-hook" && [ "$(rs_last ENV)" = "$rs_env" ] && [ -z "$(ls "$H/.cca/remote")" ]'
touch "$T/hold"
rs_pty CCA_REMOTE=1 &
rs_bg=$!
rs_rows=""; for rs_i in $(seq 1 150); do rs_rows=$(run cca remote list 2>/dev/null); [ -n "$rs_rows" ] && break; sleep 0.1; done
ok "会话开着时 cca remote list 列出它：编号、工具、账号、文件夹、几点开始的、启动它的终端开着；登记也在" 'printf "%s\n" "$rs_rows" | grep -Eq "^[0-9a-f]{8}  claude  alice@example.com  /.*  [0-9-]+ [0-9:]+ 开始  启动它的终端开着$" && [ "$(printf "%s\n" "$rs_rows" | wc -l | tr -d " ")" = 1 ] && ls "$AD"/cli-*.json >/dev/null 2>&1'
out=$(run cca remote 2>&1)
ok "cca remote：说开关没开（这一次是 CCA_REMOTE=1），列出可以接入的会话" 'printf "%s" "$out" | grep -q "远程会话：没开（打开：cca remote on" && printf "%s" "$out" | grep -q "这台机器上有 1 个可以接入的会话" && printf "%s" "$out" | grep -q "    ${rs_rows%% *}  claude  alice@example.com"'
out=$(run cca remote list --json 2>/dev/null </dev/null); rc=$?; printf '%s' "$out" > "$GF/remote_local.json"
ok "cca remote list --json（给界面 App，PROTOCOL 9.1）：开关、这台机器上的会话（完整的编号、工具、账号、启动它的终端开着、接得上、能操作、结束得了），没有配对过的机器" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"version\"] == 1 and d[\"kind\"] == \"remote\" and d[\"enabled\"] is False and isinstance(d[\"relay\"][\"available\"], bool) and d[\"peers\"] == [] and d[\"errors\"] == [] and len(d[\"sessions\"]) == 1 and (lambda s: len(s[\"id\"]) == 32 and s[\"id\"].startswith(\"${rs_rows%% *}\") and s[\"short\"] == \"${rs_rows%% *}\" and s[\"where\"] == \"local\" and s[\"peer\"] is None and s[\"tool\"] == \"claude\" and s[\"name\"] == \"alice@example.com\" and s[\"local_terminal\"] is True and s[\"state\"] == \"ok\" and s[\"access\"] == \"control\" and s[\"can_end\"] is True and s[\"viewers\"] == 0 and isinstance(s[\"since_epoch\"], (int, float)) and s[\"team\"] is None)(d[\"sessions\"][0])"'
ok "界面 App 的 hello 说有远程会话（没有这个字段的旧版 cca，App 不显示那一页）" 'gj hello | jok "d[\"remote\"] == 1"'
# cca remote rename：给会话起别名（记在宿主那里，各处都照它显示；docs/dev/remote.md「会话的别名」）
out=$(run cca remote rename "${rs_rows%% *}" "修 登录" 2>&1); rc=$?
ok "cca remote rename：给会话起别名，终端里的列表、--json（PROTOCOL 9.1 的 alias）都照它；宿主说它认改名、收图片（Claude Code 的会话）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "别名改成了「修 登录」" && run cca remote list 2>/dev/null | grep -q "^${rs_rows%% *}  「修 登录」  claude  alice@example.com  " && run cca remote list --json 2>/dev/null </dev/null | jok "(lambda s: s[\"alias\"] == \"修 登录\" and s[\"can_rename\"] is True and s[\"can_image\"] is True)(d[\"sessions\"][0])"'
rn_long=$(printf '一%.0s' $(seq 1 50))
out=$(runev cca remote rename "${rs_rows%% *}" "$(printf 'a\tb\033[31m')$rn_long" 2>&1); rc=$?
ok "别名去掉控制字符、最多 40 个字；界面 App 那样运行时 result 事件 remote_updated" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"remote_updated\"" && run cca remote list --json 2>/dev/null </dev/null | jok "(lambda a: len(a) == 40 and a.startswith(\"a b[31m一\"))(d[\"sessions\"][0][\"alias\"])"'
out=$(run cca remote rename "${rs_rows%% *}" "" 2>&1); rc=$?
ok "别名写空的是去掉：列表里又是 null，那一行照旧" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "别名去掉了" && run cca remote list --json 2>/dev/null </dev/null | jok "d[\"sessions\"][0][\"alias\"] is None" && run cca remote list 2>/dev/null | grep -q "^${rs_rows%% *}  claude  alice@example.com  "'
out=$(runev cca remote rename ffff0000 x 2>&1); rc=$?
ok "cca remote rename 没有这个编号的会话：退出码 65，fail 事件说原因" '[ $rc -eq 65 ] && printf "%s" "$out" | grep -q "没有编号以 ffff0000 开头的会话" && evq "e[\"ev\"] == \"fail\" and \"ffff0000\" in e[\"message\"]"'
ok "界面 App 的 hello 说能改会话的名字、终端里能贴图片（PROTOCOL 9.2、9.3；没有这两个字段的旧版 cca，App 不给「重命名…」、不往终端里写贴图片的那一句）" 'gj hello | jok "d[\"remote_rename\"] == 1 and d[\"remote_image\"] == 1"'
out=$(run cca remote attach 2>&1 </dev/null); rc=$?
ok "cca remote attach 不在终端里：不接入，退出码 69" '[ $rc -eq 69 ] && printf "%s" "$out" | grep -q "要在终端里运行"'
rm -f "$T/hold"; wait "$rs_bg"
ok "会话结束：退出码透传，列表里没有了" '[ "$(cat "$T/rs.rc")" = 3 ] && [ -z "$(run cca remote list 2>/dev/null)" ] && [ -z "$(ls "$H/.cca/remote")" ]'
out=$(run cca remote attach 2>&1); rc=$?
ok "cca remote attach 没有会话：说明先 cca remote on，退出码 65" '[ $rc -eq 65 ] && printf "%s" "$out" | grep -q "现在没有可以接入的会话（先 cca remote on"'
# cca remote end：结束这台机器上的一个会话（等于关掉它的终端；别的机器上的在 tests/remote_relay.rs）。终端里先说是哪个再问；界面 App 那样运行时发一条同意事件，
# 同意是对着这一个会话的完整编号给的（PROTOCOL 4.2 的 remote_end）
out=$(run cca remote end 2>&1); rc=$?
ok "cca remote end 没有会话：退出码 65" '[ $rc -eq 65 ] && printf "%s" "$out" | grep -q "这台机器上现在没有在会话宿主里运行的会话"'
touch "$T/hold"
rs_pty CCA_REMOTE=1 &
rs_bg=$!
rs_sid=""; for rs_i in $(seq 1 150); do rs_sid=$(run cca remote list --json 2>/dev/null </dev/null | "$TESTBIN" val -f d=- 's=d["sessions"]; s[0]["id"] if s else ""' 2>/dev/null); [ -n "$rs_sid" ] && break; sleep 0.1; done
out=$(run CCA_TTY="$(ans n)" cca remote end 2>&1); rc=$?
ok "cca remote end：只有一个会话时不用写编号；先说是哪个会话再问，答否不结束" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -q "^  ${rs_sid:0:8}  claude  alice@example.com" && printf "%s" "$out" | grep -q "没有结束" && [ -n "$(run cca remote list 2>/dev/null)" ]'
out=$(runev cca remote end ffff0000 2>&1); rc=$?
ok "cca remote end 没有这个编号的会话：退出码 65，fail 事件说原因" '[ $rc -eq 65 ] && printf "%s" "$out" | grep -q "没有编号以 ffff0000 开头的会话" && evq "e[\"ev\"] == \"fail\" and \"ffff0000\" in e[\"message\"]"'
out=$(runev cca remote end "${rs_sid:0:8}" 2>&1); rc=$?
ok "界面 App 结束会话：先不结束，发一条同意事件（对着这个会话的完整编号，默认不同意，说明里是哪个会话、结束意味着什么）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"remote_end\" and e[\"scope\"] == \"$rs_sid\" and e[\"grant\"] == \"remote_end:$rs_sid\" and e[\"default\"] == \"no\" and \"${rs_sid:0:8}  claude\" in e[\"detail\"] and \"关掉它的终端\" in e[\"detail\"]" && [ -n "$(run cca remote list 2>/dev/null)" ]'
out=$(runev CCA_GRANT="remote_end:${rs_sid%????}0000" cca remote end "$rs_sid" 2>&1); rc=$?
ok "别的会话的同意不算数" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"grant\"] == \"remote_end:$rs_sid\"" && [ -n "$(run cca remote list 2>/dev/null)" ]'
out=$(runev CCA_GRANT="remote_end:$rs_sid" cca remote end "$rs_sid" 2>&1); rc=$?
rm -f "$T/hold"; wait "$rs_bg"   # 先撤掉 hold：万一没结束成，会话自己退出（下面的退出码对不上），不会卡在这里
ok "同意以后（CCA_GRANT）：会话结束了才回来，result 事件 remote_updated；里面的程序是被 SIGHUP 结束的（退出码 129），登记、socket 和说明都清掉" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"remote_updated\" and e[\"message\"] == \"会话已经结束\"" && [ "$(cat "$T/rs.rc")" = 129 ] && [ -z "$(run cca remote list 2>/dev/null)" ] && [ -z "$(ls "$H/.cca/remote")" ] && ! ls "$AD"/cli-*.json >/dev/null 2>&1'
ok "界面 App 的 hello 说能结束会话（没有这个字段的旧版 cca，App 不给「结束」）" 'gj hello | jok "d[\"remote_end\"] == 1"'
ok "界面 App 的 hello 说全屏的终端能叫会话照它排（PROTOCOL 9.3；没有这个字段的旧版 cca，App 不往终端里写那一句：旧的接入端会把它当成按键送给会话）" 'gj hello | jok "d[\"remote_fill\"] == 1"'
out=$(run cca remote on 2>&1); rc=$?
ok "cca remote on：记进 config.json，说明怎么接回去、怎么关" '[ $rc -eq 0 ] && cfgok "c[\"remote\"] is True" && printf "%s" "$out" | grep -q "已打开：之后在终端里启动的会话放进会话宿主里运行" && printf "%s" "$out" | grep -q "cca remote attach"'
ok "cca remote：开着" 'run cca remote 2>&1 | grep -q "远程会话：开着"'
rm -rf "$H/.cca/remote"
: > claude.log
rs_pty CCA_REMOTE=0
ok "开关开着、这一次 CCA_REMOTE=0：直接运行，不带 cca 自己的钩子" '[ "$(cat "$T/rs.rc")" = 3 ] && [ ! -e "$H/.cca/remote" ] && [ "$(rs_last ARGS)" = "$rs_args" ]'
run cca @alice --version >/dev/null 2>&1; rc=$?
ok "开关开着、不在终端里：直接运行" '[ $rc -eq 3 ] && [ ! -e "$H/.cca/remote" ]'
: > claude.log
rs_pty CCA_REMOTE=
ok "开关开着、在终端里：客户端跑在会话宿主里，参数（带着 cca 自己的钩子）、环境照旧" '[ "$(cat "$T/rs.rc")" = 3 ] && [ -d "$H/.cca/remote" ] && [ "$("$TESTBIN" fx notifyless "$(rs_last ARGS)")" = "$rs_args" ] && [ "$(rs_last ENV)" = "$rs_env" ]'
out=$(run cca remote off 2>&1); rc=$?
ok "cca remote off：config.json 里不留这一项" '[ $rc -eq 0 ] && cfgok "\"remote\" not in c" && printf "%s" "$out" | grep -q "已关闭" && run cca remote 2>&1 | grep -q "远程会话：没开"'
# 普通屏幕（docs/dev/remote.md「普通屏幕」）：远程启动的会话一直用（上面 CCA_REMOTE_HOSTED 那一条），在终端里开的照 cca remote inline（默认关）
out=$(run cca remote inline 2>&1); rc=$?
ok "cca remote inline：默认关着，说从手机、别的电脑远程启动的会话用普通屏幕；--json（PROTOCOL 9.1）的 inline 是 false、lan 是 true" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "在终端里启动的会话照各工具自己的设置；从手机、别的电脑远程启动的会话用普通屏幕" && run cca remote list --json 2>/dev/null </dev/null | jok "d[\"inline\"] is False and d[\"lan\"] is True"'
out=$(runev cca remote inline on 2>&1); rc=$?
: > claude.log; run cca @alice --version >/dev/null 2>&1
ok "cca remote inline on：config.json 记 remote_inline，界面 App 那样运行时 result 事件 remote_updated；之后在终端里启动的 Claude Code 的 --settings 里多了 tui: default；cca remote、--json 都说开着" '[ $rc -eq 0 ] && cfgok "c[\"remote_inline\"] is True" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"remote_updated\" and e[\"message\"] == \"之后在终端里启动的会话也用普通屏幕\"" && [ "$(rs_last ARGS)" = "$rs_inl" ] && run cca remote 2>&1 | grep -q "在终端里启动的会话也用普通屏幕（关掉：cca remote inline off）" && run cca remote list --json 2>/dev/null </dev/null | jok "d[\"inline\"] is True"'
out=$(run cca remote inline off 2>&1); rc=$?
: > claude.log; run cca @alice --version >/dev/null 2>&1
ok "cca remote inline off：config.json 里不留这一项，又照原样（--settings 里没有 tui）" '[ $rc -eq 0 ] && cfgok "\"remote_inline\" not in c" && printf "%s" "$out" | grep -q "已关闭" && [ "$(rs_last ARGS)" = "$rs_args" ] && ! run cca remote 2>&1 | grep -q "普通屏幕（关掉"'
# 局域网直连（默认开）：关掉时会话不在局域网里开端口
out=$(run cca remote lan 2>&1); rc=$?
ok "cca remote lan：默认开着" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "局域网直连开着" && cfgok "\"remote_lan\" not in c"'
out=$(runev cca remote lan off 2>&1); rc=$?
ok "cca remote lan off：config.json 记 remote_lan: false，result 事件 remote_updated；cca remote、--json 都说关着" '[ $rc -eq 0 ] && cfgok "c[\"remote_lan\"] is False" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"remote_updated\" and e[\"message\"] == \"已关闭局域网直连\"" && run cca remote 2>&1 | grep -q "局域网直连关着" && run cca remote list --json 2>/dev/null </dev/null | jok "d[\"lan\"] is False"'
out=$(run cca remote lan on 2>&1); rc=$?
ok "cca remote lan on：config.json 里不留这一项（默认就是开着）" '[ $rc -eq 0 ] && cfgok "\"remote_lan\" not in c" && printf "%s" "$out" | grep -q "已打开" && ! run cca remote 2>&1 | grep -q "局域网直连关着"'
out=$(run cca remote inline maybe 2>&1); rc=$?; out2=$(run cca remote lan maybe 2>&1); rc2=$?
ok "cca remote inline / lan 后面不认识的：说用法，不改设置" '[ $rc -eq 1 ] && [ $rc2 -eq 1 ] && printf "%s" "$out" | grep -q "用法：cca remote inline \[on|off\]" && printf "%s" "$out2" | grep -q "用法：cca remote lan \[on|off\]" && cfgok "\"remote_inline\" not in c and \"remote_lan\" not in c"'
out=$(run cca remote bogus 2>&1); rc=$?
ok "cca remote 不认识的子命令：说用法，不当成给 claude 的参数" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -q "用法：cca remote \[status|on|off|inline \[on|off\]|lan \[on|off\]|list|attach" && ! grep -q "ARGS: .*bogus" claude.log'
ok "cca help 里有远程会话的说明" 'run cca help 2>&1 | grep -q "cca remote attach \[-r\] \[编号\]"'
rm -rf "$H/.cca/remote" "$T"/rs.*
edit_table 'j.pop("popup")' "$H/.cca/config.json"
# Claude Code 的「做完了 / 在等你」这台 Mac 上也弹（docs/dev/remote.md「cca 自己带的钩子」）：照 Claude Code 给钩子的输入（stdin 上的
# JSON）调 cca _remote-hook，不在会话宿主里。只给交互的会话（CLAUDE_CODE_ENTRYPOINT 是 cli）弹，用户自己的钩子已经会弹的那一种不弹。
# 用户的钩子脚本放在 ~/.claude 外面（$H/hooktest）：hooks 也是共享的目录，主目录里有了它，以后每次启动都多带一个 --add-dir
mkdir -p "$T/proj/.claude/hooks" "$H/hooktest"; cp "$H/.claude/settings.json" "$T/ch-settings.bak"; : > osascript.log
ch() {   # ch 输入的JSON [环境…]：像 Claude Code 那样调钩子（打印的和退出码写进 $T/ch.out），打印这一次弹了几个（osascript.log 里多了几行 OSA）
	local n0; n0=$(grep -c '^OSA ' osascript.log); printf '%s' "$1" > "$T/ch.json"; shift
	run CCA_ACCOUNT='alice(alice@example.com)' CLAUDE_PROJECT_DIR="$T/proj" CLAUDE_CONFIG_DIR="$AD/claude" CLAUDE_CODE_ENTRYPOINT=cli "$@" cca _remote-hook < "$T/ch.json" > "$T/ch.out" 2>&1
	echo "rc=$?" >> "$T/ch.out"
	echo $(($(grep -c '^OSA ' osascript.log) - n0))
}
n1=$(ch '{"hook_event_name": "Stop", "session_id": "s-1", "last_assistant_message": "**改好了** 两处\n细节", "background_tasks": [], "session_crons": []}')
ok "Claude Code 一轮做完了：这台 Mac 上弹「Claude Code 做完了」（副标题是账号 · 项目的文件夹，正文是最后一条回复的第一行，声音 Glass）；钩子什么都不打印，退出码 0" '[ "$n1" = 1 ] && grep -qxF "OSA [-] [Claude Code 做完了] [alice · proj] [改好了 两处] [Glass]" osascript.log && [ "$(cat "$T/ch.out")" = rc=0 ]'
n1=$(ch '{"hook_event_name": "Stop", "session_id": "s-1", "last_assistant_message": "还没完", "background_tasks": [{"type": "shell"}], "session_crons": []}')
n2=$(ch '{"hook_event_name": "PermissionRequest", "session_id": "s-2", "tool_name": "Bash", "tool_input": {"command": "rm -rf build", "description": "清掉编译的"}}')
n3=$(ch '{"hook_event_name": "Notification", "session_id": "s-2", "notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash"}')
n4=$(ch '{"hook_event_name": "Notification", "session_id": "s-3", "notification_type": "elicitation_dialog", "message": "**github** 要你填一个值"}')
ok "还有后台任务在跑的做完了不弹；要你确认时先记下要说的话，Claude Code 过一会儿发的 Notification（permission_prompt）来了才弹「Claude Code 要你确认」（声音 Ping），弹了就删掉记下的；别的在等你的照原话弹「Claude Code 在等你」" '[ "$n1$n2$n3$n4" = 0011 ] && grep -qxF "OSA [-] [Claude Code 要你确认] [alice · proj] [运行：清掉编译的] [Ping]" osascript.log && grep -qxF "OSA [-] [Claude Code 在等你] [alice · proj] [github 要你填一个值] [Ping]" osascript.log && [ ! -e "$H/.cca/remote/ask/s-2" ]'
stop='{"hook_event_name": "Stop", "session_id": "s-4", "last_assistant_message": "好了"}'
ask='{"hook_event_name": "Notification", "session_id": "s-5", "notification_type": "elicitation_dialog", "message": "要你填一个值"}'
n1=$(ch "$stop" CLAUDE_CODE_ENTRYPOINT=sdk-cli); n2=$(ch "$stop" CLAUDE_CODE_ENTRYPOINT=)
edit_table 'j["popup"] = False' "$H/.cca/config.json"; n3=$(ch "$stop"); edit_table 'j.pop("popup")' "$H/.cca/config.json"
ok "打印模式（CLAUDE_CODE_ENTRYPOINT 是 sdk-cli）、看不出是哪种会话的、config.json 的 popup 是 false：都不弹，照样什么都不打印" '[ "$n1$n2$n3" = 000 ] && [ "$(cat "$T/ch.out")" = rc=0 ]'
# 用户自己的钩子已经会弹的那一种：共享的 settings.json（账号目录里的 settings.json 链到它）里 Stop 跑的脚本里有 osascript
printf '#!/bin/sh\nosascript -e "display notification \\"好了\\""\n' > "$H/hooktest/done.sh"
"$TESTBIN" edit "j=$H/.claude/settings.json" 'j.setdefault("hooks", {})["Stop"] = [{"hooks": [{"type": "command", "command": "/bin/sh \"$HOME/hooktest/done.sh\""}]}]'
n1=$(ch "$stop"); n2=$(ch "$ask")
ok "用户自己的钩子已经会弹做完了（共享的 settings.json 里 Stop 跑的脚本里有 osascript）：cca 不再弹做完了，在等你的照弹" '[ "$n1$n2" = 01 ] && [ -L "$AD/claude/settings.json" ]'
"$TESTBIN" edit "j=$H/.claude/settings.json" 'j["hooks"]["Stop"] = [{"hooks": [{"type": "command", "command": "echo done >> \"$HOME/stop.log\""}]}]'
n1=$(ch "$stop")
printf '#!/bin/sh\nterminal-notifier -message hi\n' > "$T/proj/.claude/hooks/ping.sh"
printf '{"hooks": {"Notification": [{"matcher": "elicitation_dialog|permission_prompt", "hooks": [{"type": "command", "command": "\\"$CLAUDE_PROJECT_DIR\\"/.claude/hooks/ping.sh"}]}]}}' > "$T/proj/.claude/settings.local.json"
n2=$(ch "$ask"); n3=$(ch '{"hook_event_name": "PermissionRequest", "session_id": "s-6", "tool_name": "Write", "tool_input": {"file_path": "/a/b.rs"}}'); n4=$(ch "$stop")
printf '{"hooks": {"Notification": [{"matcher": "idle_prompt", "hooks": [{"type": "command", "command": "\\"$CLAUDE_PROJECT_DIR\\"/.claude/hooks/ping.sh"}]}]}}' > "$T/proj/.claude/settings.local.json"
n5=$(ch "$stop"); n6=$(ch "$ask")
ok "不弹通知的钩子不算（照弹）；项目的 .claude/settings.local.json 里认在等你那几种的 Notification 跑的脚本会弹：cca 不再弹在等你（要你确认时也不记那一句），做完了照弹；认 idle_prompt 的算作会弹做完了" '[ "$n1$n2$n3$n4$n5$n6" = 100101 ] && [ ! -e "$H/.cca/remote/ask/s-6" ]'
cp "$T/ch-settings.bak" "$H/.claude/settings.json"; rm -rf "$T/proj" "$T"/ch.* "$T/ch-settings.bak" "$H/hooktest" "$H/.cca/remote"

fi
if sect 4 after 3; then
# 4. 选中节点被改动（仪表盘手动切 / 缓存恢复错）→ 启动前自动纠正，不重载
printf US-D > "$R/sel/CCA-1"
run cca @alice --version >/dev/null 2>&1
ok "选中被改：启动前经 API 纠正回 US-A，不重载" '[ "$(sel CCA-1)" = US-A ] && [ "$(reloads)" = 1 ]'
printf HK-A > "$R/sel/CCA-1"; rr ensure
ok "选中被改：cron 自愈也会纠正" '[ "$(sel CCA-1)" = US-A ] && [ "$(reloads)" = 1 ]'

fi
if sect 5 after 3b; then
# 5. 手改账号表换节点：只走 API
edit_table 'j["副号(bob@example.com)"]="US-C"'
run cca @bob >/dev/null 2>&1
ok "手改账号表换节点：启动时同步，CCA-2 → US-C，不重载" '[ "$(sel CCA-2)" = US-C ] && [ "$(reloads)" = 1 ]'

fi
if sect 6; then
# 6. 删除账号：槽位回到 REJECT，不重载
run CCA_TTY="$(ans y)" cca rm bob >/dev/null 2>&1
ok "rm bob：退出登录、删钥匙串；CCA-2 → REJECT；不重载" 'grep -q "delete-generic-password -s Claude Code-credentials-" security.log && [ "$(sel CCA-2)" = REJECT ] && [ "$(reloads)" = 1 ] && ! grep -q bob "$H/.cca/accounts.json"'
ok "rm：账号的启动器一起删掉，别的账号的还在" '[ ! -e "$H/Applications/Claude 副号.app" ] && [ -d "$H/Applications/Claude alice.app" ]'

fi
if sect 7 after 3; then
# 7. 端口池不够（第 9 个账号）：需要重载 → 非交互时不重载，交互时问
edit_table 'j.update({"u%d@example.com" % i: "US-D" for i in range(2, 10)})'
out=$(run cca router sync 2>&1); rc=$?
ok "端口池要扩容 + 非交互：不重载，返回 3 并提示" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "没有重载" && [ "$(reloads)" = 1 ] && [ "$(nl_)" = 8 ]'
out=$(runev cca router sync 2>&1); rc=$?
ok "图形界面：要重载时记一条 consent（router_reload，范围是 OpenClash，说明里有约 20 秒），照旧不重载、返回 3" '[ $rc -eq 3 ] && [ "$(evn consent)" = 1 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"router_reload\" and e[\"scope\"] == \"OpenClash\" and e[\"grant\"] == \"router_reload:OpenClash\" and e[\"default\"] == \"yes\" and \"约 20 秒\" in e[\"detail\"]" && [ "$(reloads)" = 1 ]'
run CCA_GRANT=router_reload:ShellCrash cca router sync >/dev/null 2>&1 </dev/null; rc=$?
run CCA_GRANT=router_reload cca router sync >/dev/null 2>&1 </dev/null; rc2=$?
ok "图形界面：范围不对的同意不算（同意的是重载 ShellCrash、没写范围）：不重载" '[ $rc -eq 3 ] && [ $rc2 -eq 3 ] && [ "$(reloads)" = 1 ]'
run CCA_GRANT=router_reload:OpenClash cca router sync >/dev/null 2>&1 </dev/null
ok "端口池扩容：同意后（图形界面里点了同意，带着授权重跑）重载一次，变成 16 个槽位" '[ "$(nl_)" = 16 ] && [ "$(reloads)" = 2 ] && [ "$(sel CCA-9)" = US-D ]'

fi
if sect 8; then
# 8. 重载异常：明确拒绝 / 断开没生效 → 还原；断开但生效 → 成功
edit_table '[j.pop("u%d@example.com" % i) for i in range(2, 10)]'
touch "$R/reload_reject"; before=$(nl_)
out=$(run cca router sync -y 2>&1); rc=$?
ok "重载被 mihomo 拒绝(400)：判失败，运行配置还原" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "拒绝了新配置（HTTP 400）" && [ "$(nl_)" = "$before" ]'
rm -f "$R/reload_reject"; touch "$R/reload_noop"
out=$(run cca router sync -y 2>&1); rc=$?
ok "重载断开且没生效：等待后判失败，运行配置还原" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "运行配置已还原" && [ "$(nl_)" = "$before" ]'
rm -f "$R/reload_noop"; touch "$R/reload_drop"
out=$(run cca router sync -y 2>&1); rc=$?
ok "重载超时拿不到响应但已生效：按端口判成功（缩回 8 个槽位）" '[ $rc -eq 0 ] && [ "$(nl_)" = 8 ] && ! grep -qx 7909 "$R/listening"'
rm -f "$R/reload_drop"

fi
if sect 8b after 3; then
# 8b. 旧入站占着端口（真实路由器上发生过）：第一次重载 7901 绑定失败 → 自动再重载一次
edit_table 'j.update({"u%d@example.com" % i: "US-D" for i in range(2, 10)})'
touch "$R/reload_conflict_once"; n0=$(reloads)
out=$(run cca router sync -y 2>&1); rc=$?
ok "旧入站占端口：第一次没绑上 7901，自动再重载一次后成功" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "再重载一次" && [ "$(reloads)" = $((n0 + 2)) ] && grep -qx 7901 "$R/listening" && [ "$(nl_)" = 16 ]'
edit_table '[j.pop("u%d@example.com" % i) for i in range(2, 10)]'
run cca router sync -y >/dev/null 2>&1

fi
if sect 8c after 3; then
# 8c. 内核落后于运行配置文件（文件重新生成过、内核还没重新加载；真实路由器上遇到过）：内核的 CCA-1 里没有 US-A，文件里有。
#     不能只看文件的结构就当作不用重载：先改为 REJECT，问过再重载一次（同步、启动前核对都一样）
cp "$R/core.yaml" "$T/core.snap"
stale_kernel() {   # 内核加载的那份里 CCA-1 去掉 US-A、选中 HK-A；运行配置文件不动
	touch "$R/kernel_stale"
	ruby -ryaml -e 'c = YAML.load_file(ARGV[0]); c["proxy-groups"].find { |g| g["name"] == "CCA-1" }["proxies"].delete("US-A"); File.write(ARGV[0], YAML.dump(c))' "$R/core.yaml"
	printf HK-A > "$R/sel/CCA-1"
}
stale_kernel; n0=$(reloads)
out=$(run cca router sync 2>&1); rc=$?
ok "内核落后于运行配置文件 + 非交互：说清楚是内核没重新加载（不是节点不在路由器上），CCA-1 先改为 REJECT，不重载，返回 3" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "CCA-1 切换到 US-A 失败：运行配置文件里的 CCA-1 有这个节点，在跑的内核里还没有" && printf "%s" "$out" | grep -q "需要让 OpenClash 重载一次配置" && [ "$(sel CCA-1)" = REJECT ] && [ "$(reloads)" = "$n0" ]'
out=$(run CCA_TTY="$(ans y)" cca router sync 2>&1); rc=$?
ok "内核落后于运行配置文件：问过后重载一次，CCA-1 切回 US-A，同步成功" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "现在重载吗" && [ "$(reloads)" = $((n0 + 1)) ] && [ "$(sel CCA-1)" = US-A ]'
stale_kernel; n0=$(reloads)
out=$(run CCA_TTY="$(ans y)" cca @alice --version 2>&1); rc=$?
ok "启动前核对时发现内核落后：问过后重载一次，照常启动（每次连路由器只说一次）" '[ $rc -eq 3 ] && [ "$(reloads)" = $((n0 + 1)) ] && [ "$(sel CCA-1)" = US-A ] && [ "$(printf "%s" "$out" | grep -c "CCA-1 切换到 US-A 失败")" = 2 ]'
stale_kernel; n0=$(reloads)
out=$(run CCA_TTY="$(ans n)" cca @alice --version 2>&1); rc=$?
ok "启动前核对时发现内核落后、不同意重载：不启动（不会走错出口），CCA-1 留在 REJECT" '[ $rc -ne 0 ] && [ $rc -ne 3 ] && printf "%s" "$out" | grep -q "路由器账号节点未能核实" && [ "$(sel CCA-1)" = REJECT ] && [ "$(reloads)" = "$n0" ]'
rm -f "$R/kernel_stale"; cp "$T/core.snap" "$R/core.yaml"
out=$(run cca router sync 2>&1); rc=$?
ok "（还原）内核和运行配置文件一致了：经 API 切回 US-A，不重载" '[ $rc -eq 0 ] && [ "$(sel CCA-1)" = US-A ] && [ "$(reloads)" = "$n0" ]'

fi
if sect 9 after 3; then
# 9. OpenClash 升级/重装：钩子丢了、重启后没有端口池
cp pristine_overwrite.sh "$R/etc/openclash/custom/openclash_custom_overwrite.sh"
cp "$R/etc/openclash/config/custom.yaml" "$RC"; printf '7890\n7891\n7892\n7893\n7895\n9090\n' > "$R/listening"; rm -f "$R"/sel/CCA-*
n0=$(reloads); rr ensure
ok "cron 自愈：补回钩子，但不自动重载（只记录）" 'grep -q ">>> cca >>>" "$R/etc/openclash/custom/openclash_custom_overwrite.sh" && [ "$(reloads)" = "$n0" ] && grep -q "端口池不在运行中的 OpenClash 里" "$R/tmp/cca-router.log"'
cp pristine_overwrite.sh "$R/etc/openclash/custom/openclash_custom_overwrite.sh"
run CCA_TTY="$(ans y)" cca @alice --version >/dev/null 2>&1; rc=$?
ok "启动时发现端口池不在：征得同意后重载，补回钩子，正常启动" '[ $rc -eq 3 ] && [ "$(nl_)" = 8 ] && [ "$(sel CCA-1)" = US-A ] && grep -q ">>> cca >>>" "$R/etc/openclash/custom/openclash_custom_overwrite.sh"'

fi
if sect 10 after 3; then
# 10. OpenClash 启动时由钩子注入端口池（不额外重载）
cp "$R/etc/openclash/config/custom.yaml" "$R/tmp/custom.yaml"
grep -v '^\. /usr/share\|LOG_OUT' "$R/etc/openclash/custom/openclash_custom_overwrite.sh" > ow_run.sh
env CCA_ROOT="$R" CCA_T="$T" PATH="$T/rbin:/opt/homebrew/bin:/usr/bin:/bin" /bin/dash ow_run.sh "$R/tmp/custom.yaml"
ok "钩子：启动时把 8 个槽位注入配置，CCA-1 默认 US-A" '[ "$(ruby -ryaml -e "c=YAML.load_file(ARGV[0]); print c[\"listeners\"].size" "$R/tmp/custom.yaml")" = 8 ] && ruby -ryaml -e "c=YAML.load_file(ARGV[0]); exit(c[\"proxy-groups\"].find { |g| g[\"name\"]==\"CCA-1\" }[\"proxies\"][0]==\"US-A\" ? 0 : 1)" "$R/tmp/custom.yaml"'

fi
if sect 10a after 3; then
# 10a. 路由器上给节点改了名：按服务器地址认出来，可选节点和账号表跟着改；认不出时交互让用户选一个代替。
#      运行配置文件被删了：切换节点照常，要调整端口池时征得同意后重启 OpenClash（这一节结束时整个还原）
cp -R "$R" "$T/router.snap"; cp "$H/.cca/config.json" "$T/config.snap"; cp "$H/.cca/accounts.json" "$T/accounts.snap"
ok "选可选节点时记下了各节点的地址摘要（config.json 里只有摘要，没有服务器地址）" 'cfgok "sorted(c[\"node_ids\"]) == [\"US-A\", \"US-B\", \"US-C\", \"US-D\"] and len(set(c[\"node_ids\"].values())) == 4" && ! grep -q "192.0.2.2" "$H/.cca/config.json"'
out=$(run cca router nodes 2>&1)
ok "cca router nodes：只列名字" 'printf "%s" "$out" | grep -qx US-A && printf "%s" "$out" | grep -qx HK-A && ! printf "%s" "$out" | grep -q "192.0.2"'
# 路由器上删掉了的节点、没有账号在用（收起来的账号记着的也算没有）：同步时从可选节点里去掉，说一次。有账号在用的也找不到时先不去掉
# （多半是路由器临时换了一份配置），给它选了代替的节点再去掉。几个提问都经 CCA_TTY；测完还原路由器和账号表
sed -i '' -e '/{name: US-C,/d' -e '/{name: US-D,/d' "$SRC"; oc_restart
edit_table 'j["parked"] = {"old-1": {"key": "old@example.com", "node": "US-D", "team": "x"}}' "$H/.cca/config.json"; n0=$(reloads)
out=$(run cca router sync 2>&1); rc=$?; out2=$(run cca router sync 2>&1)
ok "路由器上删掉的节点、没有账号在用：同步时从可选节点里去掉（记下的摘要一起删），合成一句说；路由器那头不再逐个说没有它们，不用重载；再同步不再提" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "• 路由器上已经没有节点 US-C、US-D，也没有账号在用：已从可选节点里去掉" && ! printf "%s" "$out" | grep -q "路由器上没有节点" && cfgok "c[\"nodes\"] == [\"US-A\", \"US-B\"] and sorted(c[\"node_ids\"]) == [\"US-A\", \"US-B\"]" && [ "$(reloads)" = "$n0" ] && [ "$(sel CCA-1)" = US-A ] && ! printf "%s" "$out2" | grep -q "US-C\|US-D"'
sed -i '' -e '/{name: US-A,/d' -e '/{name: US-B,/d' "$SRC"; oc_restart
out=$(run cca router sync 2>&1 </dev/null)
ok "账号在用的节点路由器上也找不到了、非交互：可选节点一个都不去掉" 'printf "%s" "$out" | grep -q "路由器上找不到节点「US-A」了" && ! printf "%s" "$out" | grep -q "已从可选节点里去掉" && cfgok "c[\"nodes\"] == [\"US-A\", \"US-B\"]"'
out=$(run CCA_TTY="$(ans 1 y)" cca router sync 2>&1); rc=$?
ok "给它选了代替的节点（HK-A）：没人用的 US-B 这时去掉，这次同步就不再说没有它" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "• 路由器上已经没有节点 US-B，也没有账号在用" && ! printf "%s" "$out" | grep -q "路由器上没有节点" && cfgok "c[\"nodes\"] == [\"HK-A\"]" && tblok "t[\"alice@example.com\"] == \"HK-A\"" && [ "$(sel CCA-1)" = HK-A ]'
rm -rf "$R"; cp -R "$T/router.snap" "$R"; cp "$T/config.snap" "$H/.cca/config.json"; cp "$T/accounts.snap" "$H/.cca/accounts.json"
node_rn US-A 192.0.2.1 US-A2 192.0.2.1; oc_restart
ok "（前提）OpenClash 重启后找不到 US-A：CCA-1 只能 REJECT" '[ "$(sel CCA-1)" = REJECT ] && grep -q "路由器上没有节点「US-A」" "$R/tmp/cca-router.log"'
n0=$(reloads)
out=$(run CCA_TTY="$(ans y)" cca @alice --version 2>&1); rc=$?
ok "节点在路由器上改了名：启动时按服务器地址认出 US-A2，可选节点和账号表跟着改，征得同意后重载一次，照常启动" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "节点「US-A」在路由器上改名为「US-A2」（服务器地址没变）：可选节点和 .* 的出口已跟着改" && tblok "\"US-A2\" in t.values() and \"US-A\" not in t.values()" && cfgok "c[\"nodes\"] == [\"US-A2\", \"US-B\", \"US-C\", \"US-D\"] and c[\"node_renames\"] == {\"US-A\": \"US-A2\"} and \"US-A2\" in c[\"node_ids\"]" && [ "$(sel CCA-1)" = US-A2 ] && [ "$(reloads)" = $((n0 + 1)) ]'
edit_table 'j.update({k: "US-C" for k in j})'
run cca router sync >/dev/null 2>&1
node_rn US-C 192.0.2.3 US-C9 192.0.2.30; oc_restart
out=$(run cca @alice --version 2>&1)
ok "名字和服务器地址都变了（认不出）、非交互：说明哪个节点找不到、哪些账号暂时用不了，账号表不动" 'printf "%s" "$out" | grep -q "路由器上找不到节点「US-C」了（也认不出它改成了哪个）" && tblok "\"US-C\" in t.values()" && [ "$(sel CCA-1)" = REJECT ]'
# 在真的终端里（pty，不设 CCA_TTY）："换成哪个节点"和"现在重载吗"都要问得出来
rm -f "$T/pty.done"
{ printf '%s\n' 3 y; for i in $(seq 1 300); do [ -f "$T/pty.done" ] && break; sleep 0.1; done; } |
	script -q "$T/pty.log" env -i LANG=en_US.UTF-8 HOME="$H" CCA_T="$T" CCA_LOCALTIME="$T/localtime" CCA_COST=off CCA_FP_AUTO=off CCA_SESSION_LIMIT=off CCA_RISK=off CCA_COST_LINE=off CCA_GATEWAY= CCA_HELPER="$HELPERWRAP" CCA_CLAUDE_APP="$T/Claude.app" CCA_CODEX_APP="$T/ChatGPT.app" CCA_GEMINI_APP="$T/Gemini.app" CCA_AGY_APP="$T/Antigravity.app" \
	PATH="$T/bin:$H/.local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" TERM=dumb /bin/bash -c 'cca @alice --version; touch "$CCA_T/pty.done"' >/dev/null 2>&1
ok "认不出、在真的终端里：列出路由器上的节点让用户选一个代替（选 US-C9），账号表跟着改，问过之后重载，照常启动" '[ -f "$T/pty.done" ] && grep -q "3\. US-C9" "$T/pty.log" && grep -q "「US-C」换成了「US-C9」" "$T/pty.log" && grep -q "现在重载吗" "$T/pty.log" && tblok "t[\"alice@example.com\"] == \"US-C9\"" && [ "$(sel CCA-1)" = US-C9 ]'
ok "用户自己选的代替节点不算改名（Team 的配置里写着 US-C 时照样要求 US-C）" 'cfgok "\"US-C\" not in c.get(\"node_renames\", {})"'
rm -f "$RC"
out=$(run cca router status 2>&1)
ok "运行配置文件被删了：cca router status 说明情况，各槽位照样读得到（控制接口的端口和密钥改从 uci 读）" 'printf "%s" "$out" | grep -q "文件不见了" && printf "%s" "$out" | grep -q "槽位 CCA-1 :7901 监听中 → US-C9"'
edit_table 'j["alice@example.com"] = "US-B"'; n0=$(reloads); r0=$(restarts)
out=$(run cca router sync 2>&1); rc=$?
ok "运行配置文件被删了、只换节点：经控制接口切过去，不重载也不重启" '[ $rc -eq 0 ] && [ "$(sel CCA-1)" = US-B ] && [ "$(reloads)" = "$n0" ] && [ "$(restarts)" = "$r0" ]'
edit_table 'j.update({"u%d@example.com" % i: "US-B" for i in range(2, 10)})'
out=$(run cca router sync 2>&1); rc=$?
ok "运行配置文件被删了、端口池要扩容 + 非交互：不重启，返回 3，说明要重启一次 OpenClash" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "要建立或调整账号端口池只能重启一次 OpenClash" && [ "$(restarts)" = "$r0" ]'
out=$(runev cca router sync 2>&1); rc=$?
run CCA_GRANT=router_reload:OpenClash cca router sync >/dev/null 2>&1 </dev/null; rc2=$?
ok "图形界面：要重启时记的是 router_restart（问的是现在重启 OpenClash 吗）；只同意了重载不算，不重启" '[ $rc -eq 3 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"router_restart\" and e[\"grant\"] == \"router_restart:OpenClash\" and e[\"question\"] == \"现在重启 OpenClash 吗？\"" && [ $rc2 -eq 3 ] && [ "$(restarts)" = "$r0" ]'
out=$(run cca router sync -y 2>&1); rc=$?
ok "同意后重启 OpenClash：重新生成运行配置，钩子注入 16 个槽位" '[ $rc -eq 0 ] && [ "$(restarts)" = $((r0 + 1)) ] && [ -f "$RC" ] && [ "$(nl_)" = 16 ] && [ "$(sel CCA-9)" = US-B ] && printf "%s" "$out" | grep -q "已重启 OpenClash"'
# 两个可选节点地址一样（US-D 换到 US-B 的服务器上），之后 US-D 没了：不能当成改名，把它的账号合到 US-B 上
node_rn US-D 192.0.2.4 US-D 192.0.2.2; oc_restart
edit_table 'j["alice@example.com"] = "US-D"'; run cca router sync >/dev/null 2>&1
sed -i '' '/{name: US-D,/d' "$SRC"; oc_restart
out=$(run cca @alice --version 2>&1)
ok "两个可选节点地址一样、其中一个没了：不当成改名合到另一个上（账号不会悄悄换节点），说明找不到" 'printf "%s" "$out" | grep -q "路由器上找不到节点「US-D」" && tblok "t[\"alice@example.com\"] == \"US-D\"" && cfgok "\"US-D\" in c[\"nodes\"] and \"US-D\" not in c.get(\"node_renames\", {})" && [ "$(sel CCA-1)" = REJECT ]'
rm -f "$RC"; r0=$(restarts)
out=$(run cca router sync 2>&1); rc=$?
ok "运行配置文件被删了、账号的节点 OpenClash 的配置里也没有：重启也没用，不提重启，同步判失败" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -q "切换到 US-D 失败" && ! printf "%s" "$out" | grep -q "重启一次 OpenClash" && [ "$(restarts)" = "$r0" ]'
# 节点新写进了 OpenClash 自己的配置、内核还没加载（3.7.0 的 Team 服务器更新时真实路由器上遇到的）：说清楚是新节点、要重启
perl -pi -e 'print "  - {name: US-D, type: ss, server: 192.0.2.4, port: 8388, cipher: aes-128-gcm, password: x}\n" if /\{name: US-B, type: ss,/' "$SRC"
out=$(run cca router sync 2>&1); rc=$?
ok "运行配置文件被删了、账号的节点刚写进 OpenClash 的配置、内核里还没有：说是新写进去的节点、要重启才用得上，先 REJECT；非交互不重启，返回 3" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "US-D 是新写进 OpenClash 配置文件的节点，在跑的内核里还没有（重启 OpenClash 后才用得上），先改为 REJECT" && ! printf "%s" "$out" | grep -q "未能核实目标节点" && printf "%s" "$out" | grep -q "要等 OpenClash 下次重启" && [ "$(sel CCA-1)" = REJECT ] && [ "$(restarts)" = "$r0" ]'
rm -rf "$R"; cp -R "$T/router.snap" "$R"; cp "$T/config.snap" "$H/.cca/config.json"; cp "$T/accounts.snap" "$H/.cca/accounts.json"

fi
if sect 10a2 after 3; then
# 10a2. ShellCrash（juewuy/ShellCrash）：自动认出在跑的是它（OpenClash 也装着但没在跑）；端口池在它启动时由 task/bfstart
#       里的一行钩子注入（订阅配置一个字节不动），热加载经它主目录里的链接（mihomo 不肯重载 /tmp 里的文件）。这一节结束时整个还原
rm -rf "$T/router.snap"; cp -R "$R" "$T/router.snap"; cp "$H/.cca/config.json" "$T/config.snap"; cp "$H/.cca/accounts.json" "$T/accounts.snap"
cp -R "$T/shellcrash/." "$R/"; echo CrashCore > "$R/core"
cp "$SCD/yamls/config.yaml" "$T/sc_base.orig"
scl() { ruby -ryaml -e 'c = YAML.load_file(ARGV[0]); print((c["listeners"] || []).count { |l| l["name"].to_s.start_with?("cca-") })' "$SCR" 2>/dev/null || echo -; }
sc_restart
ok "（前提）ShellCrash 照常启动：还没有 cca 的钩子，运行配置里没有端口池，用户自己的启动前任务照跑" '[ "$(scl)" = 0 ] && ! grep -qx 7901 "$R/listening" && grep -q "TASK 201" router.log'
n0=$(reloads)
out=$(run cca router sync -y 2>&1); rc=$?
ok "ShellCrash：认出在跑的是它，钩子装进 task/bfstart（用户原来的那行不动），问过后热加载一次建好端口池" '[ $rc -eq 0 ] && [ "$(reloads)" = $((n0 + 1)) ] && printf "%s" "$out" | grep -q "正在重载 ShellCrash 配置" && grep -qF "cca-router.sh sc-hook" "$SCD/task/bfstart" && [ "$(head -n 1 "$SCD/task/bfstart")" = "\$CRASHDIR/task/task.sh 201 启动前测试任务" ] && [ "$(scl)" = 8 ] && [ "$(sel CCA-1)" = US-A ] && grep -qx 7908 "$R/listening"'
ok "ShellCrash：热加载的是主目录里指向运行配置的链接，没碰 /tmp 里的路径；重载前用它的内核、它的主目录做了 -t 校验" '! grep -q UNSAFE_PATH router.log && [ -L "$SCD/config.yaml" ] && grep -q "^SCCORE -t -d $SCD -f " router.log'
out=$(run cca router status 2>&1)
ok "cca router status：说明在用的是 ShellCrash、钩子装好了，各槽位照常列出" 'printf "%s" "$out" | grep -q "ShellCrash：运行中" && printf "%s" "$out" | grep -q "钩子：已安装" && printf "%s" "$out" | grep -q "槽位 CCA-1 :7901 监听中 → US-A"'
out=$(run cca router nodes 2>&1)
ok "cca router nodes：只列订阅配置里的节点（ShellCrash 的自定义节点 SC-X 启动时才拼进来，钩子用不上）" 'printf "%s" "$out" | grep -qx US-A && printf "%s" "$out" | grep -qx HK-A && ! printf "%s" "$out" | grep -q SC-X'
printf '%s\n' 'CCA-1,US-D' 'Proxy,US-B' > "$SCD/configs/web_save"
n0=$(reloads); r0=$(restarts)
sc_restart
ok "ShellCrash 重启：钩子把订阅配置换成插好端口池的副本，运行配置里就有 8 个槽位，不额外重载；订阅配置一个字节没动" '[ "$(scl)" = 8 ] && [ "$(reloads)" = "$n0" ] && [ "$(restarts)" = $((r0 + 1)) ] && [ "$(cat "$T/sc_core_config")" = "$R/tmp/cca.shellcrash.yaml" ] && cmp -s "$SCD/yamls/config.yaml" "$T/sc_base.orig" && ! grep -q SCBAD router.log && grep -q "【cca】已注入 Claude 账号端口池" "$R/tmp/ShellCrash/ShellCrash.log"'
ok "ShellCrash 重启：自定义节点照样拼进来，CCA-1 默认 US-A；面板保存的选中项里 CCA- 的去掉（不让它还原成旧节点），别的不动" 'grep -q "SC-X" "$SCR" && [ "$(sel CCA-1)" = US-A ] && [ "$(cat "$SCD/configs/web_save")" = "Proxy,US-B" ]'
touch "$R/sc_vmess"; sc_restart
ok "ShellCrash 自己追加的入站（两格缩进）和端口池的接在同一段里也读得出来" '! grep -q SCBAD router.log && [ "$(ruby -ryaml -e "print YAML.load_file(ARGV[0])[\"listeners\"].size" "$SCR")" = 9 ] && grep -qx 7999 "$R/listening"'
rm -f "$R/sc_vmess"; sc_restart
edit_table 'j["alice@example.com"] = "US-B"'; n0=$(reloads)
out=$(run cca router sync 2>&1); rc=$?
ok "ShellCrash：换节点只经控制接口切（CCA-1 → US-B），不重载" '[ $rc -eq 0 ] && [ "$(sel CCA-1)" = US-B ] && [ "$(reloads)" = "$n0" ]'
edit_table 'j["nodes"].append("SC-X")' "$H/.cca/config.json"; edit_table 'j["alice@example.com"] = "SC-X"'
out=$(run cca router sync 2>&1); rc=$?
ok "拿 ShellCrash 的自定义节点当出口：说明路由器上找不到它，端口 REJECT（不会经别的节点出去）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "找不到节点「SC-X」" && [ "$(sel CCA-1)" = REJECT ]'
edit_table 'j["nodes"].remove("SC-X")' "$H/.cca/config.json"; edit_table 'j["alice@example.com"] = "US-A"'; run cca router sync >/dev/null 2>&1
grep -vF sc-hook "$SCD/task/bfstart" > "$T/bf.tmp"; cat "$T/bf.tmp" > "$SCD/task/bfstart"; rr ensure
ok "cron 自愈：task/bfstart 里的钩子没了（比如在 ShellCrash 的任务菜单里清空过）会补回，只补一行" '[ "$(grep -cF "cca-router.sh sc-hook" "$SCD/task/bfstart")" = 1 ]'
touch "$R/stopped"
ok "ShellCrash 和 OpenClash 都没在跑：按开机自启认出是 ShellCrash" 'rr status | grep -q "ShellCrash：未运行"'
rm -f "$R/stopped"
awk '{ print } /^proxy-groups:$/ { print "  - {name: CCA-1, type: select, proxies: [US-A]}" }' "$T/sc_base.orig" > "$SCD/yamls/config.yaml"; sc_restart
ok "订阅配置里已经有叫 CCA-1 的策略组：钩子不插入（免得重名、ShellCrash 起不来），照原样启动并记下原因" '[ "$(cat "$T/sc_core_config")" = "$SCD/yamls/config.yaml" ] && [ "$(grep -c "name: CCA-1" "$SCR")" = 1 ] && ! grep -q SCBAD router.log && grep -q "已经有 cca 的端口池" "$R/tmp/cca-router.log"'
cp "$T/sc_base.orig" "$SCD/yamls/config.yaml"; printf '%s\n' 'listeners:' '  - {name: my-in, type: socks, port: 7998}' > "$SCD/yamls/others.yaml"; sc_restart
ok "ShellCrash 的 others.yaml 里自己写了 listeners：启动时不注入（会和端口池的重复），记下原因" '[ "$(cat "$T/sc_core_config")" = "$SCD/yamls/config.yaml" ] && grep -q "others.yaml 里自己写了 listeners" "$R/tmp/cca-router.log"'
rm -f "$SCD/yamls/others.yaml"; sc_restart
rm -f "$SCR"; edit_table 'j.update({"u%d@example.com" % i: "US-B" for i in range(2, 10)})'; r0=$(restarts)
out=$(run cca router sync 2>&1); rc=$?
ok "ShellCrash 的运行配置文件不见了、端口池要扩容 + 非交互：不重启，返回 3，说明要重启一次 ShellCrash" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "只能重启一次 ShellCrash" && printf "%s" "$out" | grep -q "要等 ShellCrash 下次重启" && [ "$(restarts)" = "$r0" ]'
out=$(run cca router sync -y 2>&1); rc=$?
ok "同意后重启 ShellCrash：它重新拼运行配置，钩子注入 16 个槽位" '[ $rc -eq 0 ] && [ "$(restarts)" = $((r0 + 1)) ] && [ "$(scl)" = 16 ] && [ "$(sel CCA-9)" = US-B ] && printf "%s" "$out" | grep -q "已重启 ShellCrash"'
out=$(run CCA_TTY="$(ans y)" cca router uninstall 2>&1)
ok "cca router uninstall：task/bfstart 只删 cca 那一行（逐字节还原），OpenClash 的钩子也删掉，热加载移除端口池" 'cmp -s "$SCD/task/bfstart" "$T/shellcrash/etc/ShellCrash/task/bfstart" && cmp -s pristine_overwrite.sh "$R/etc/openclash/custom/openclash_custom_overwrite.sh" && [ "$(scl)" = 0 ] && ! grep -qx 7901 "$R/listening" && [ ! -e "$R/etc/cca" ]'
# 下一版 ShellCrash（GitHub 上的 dev 分支）：启动前的任务文件挪到 configs/task/，运行目录挪到 configs/directories.env。
# 重新部署后像它的 init.sh 那样升级：旧的任务文件（连同 cca 那一行）mv 过去，TMPDIR/BINDIR 从 command.env 挪进 directories.env
run cca router sync -y >/dev/null 2>&1
mkdir -p "$SCD/configs/task"; mv -f "$SCD/task/bfstart" "$SCD/configs/task/bfstart"; cp "$SCD/start.next.sh" "$SCD/start.sh"
grep -E '^(TMPDIR|BINDIR)=' "$SCD/configs/command.env" > "$SCD/configs/directories.env"; sed -i '' -E '/^(TMPDIR|BINDIR)=/d' "$SCD/configs/command.env"
rr ensure
ok "下一版 ShellCrash（任务文件在 configs/task/）：升级时搬过去的钩子照用，cron 自愈不会在旧位置再写一份，status 认得" '[ "$(grep -cF "cca-router.sh sc-hook" "$SCD/configs/task/bfstart")" = 1 ] && [ ! -e "$SCD/task/bfstart" ] && rr status | grep -q "钩子：已安装"'
n0=$(reloads); sc_restart
ok "下一版 ShellCrash 重启：从 configs/task/bfstart 跑钩子，16 个槽位照样注入，不额外重载" '[ "$(cat "$T/sc_core_config")" = "$R/tmp/cca.shellcrash.yaml" ] && [ "$(scl)" = 16 ] && [ "$(reloads)" = "$n0" ] && [ "$(sel CCA-9)" = US-B ]'
hl=$(grep -F sc-hook "$SCD/configs/task/bfstart"); grep -vF sc-hook "$SCD/configs/task/bfstart" > "$T/bf.tmp"; cat "$T/bf.tmp" > "$SCD/configs/task/bfstart"
mkdir -p "$SCD/task"; printf '%s\n' "$hl" > "$SCD/task/bfstart"   # 旧版 cca 的 cron 照旧位置补上的那一份
run cca router sync >/dev/null 2>&1
ok "下一版 ShellCrash 上重新部署：钩子装进 configs/task/bfstart（用户原来那行不动）；旧位置上旧版 cca 留下的删掉（不然它下次升级会拿旧文件盖掉新的）" '[ "$(grep -cF "cca-router.sh sc-hook" "$SCD/configs/task/bfstart")" = 1 ] && [ "$(head -n 1 "$SCD/configs/task/bfstart")" = "\$CRASHDIR/task/task.sh 201 启动前测试任务" ] && [ ! -e "$SCD/task/bfstart" ]'
sed -i '' 's|^TMPDIR=.*|TMPDIR=/tmp/ShellCrash-next|' "$SCD/configs/directories.env"
ok "下一版 ShellCrash：运行目录从 configs/directories.env 读" 'rr status | grep -q "运行配置：$R/tmp/ShellCrash-next/config.yaml"'
sed -i '' 's|^TMPDIR=.*|TMPDIR=/tmp/ShellCrash|' "$SCD/configs/directories.env"
out=$(run CCA_TTY="$(ans y)" cca router uninstall 2>&1)
ok "下一版 ShellCrash 上 cca router uninstall：configs/task/bfstart 只删 cca 那一行（逐字节还原），端口池移除" 'cmp -s "$SCD/configs/task/bfstart" "$T/shellcrash/etc/ShellCrash/task/bfstart" && [ ! -e "$SCD/task/bfstart" ] && [ "$(scl)" = 0 ] && [ ! -e "$R/etc/cca" ]'
rm -rf "$R"; cp -R "$T/router.snap" "$R"; cp "$T/config.snap" "$H/.cca/config.json"; cp "$T/accounts.snap" "$H/.cca/accounts.json"

fi
if sect 10c after 3; then
# 10c. 第三方 API 账号：直连 / 走节点；key 存钥匙串，经 apiKeyHelper 交给 Claude Code（不进命令行，也不进环境变量）
: > ssh.log; : > "$T/env.log"; rm -f "$T/security.stdin"
out=$(run CCA_TTY="$(ans kimi https://api.example.com/anthropic/ "$S1" kimi-k2 '')" cca add api 2>&1); rc=$?
ok "add api：表里是对象（地址去掉末尾的 /，带 id，没有 key），直连不占端口、不同步路由器" '[ $rc -eq 0 ] && "$TESTBIN" check -f "j=$H/.cca/accounts.json" -f "c=$H/.cca/config.json" "e=j[\"kimi\"]; e==dict(base_url=\"https://api.example.com/anthropic\", model=\"kimi-k2\", node=\"\", id=\"kimi\") and \"kimi\" not in c[\"ports\"]" && ! grep -q "sh -s" ssh.log && printf "%s" "$out" | grep -q "已添加第三方 API 账号 kimi"'
ok "add api：key 经 security -i 的 stdin（十六进制）存进钥匙串，按接口的域名存，不出现在任何命令行里" '[ "$(kc kimi)" = "$S1" ] && [ "$(kch kimi)" = api.example.com ] && grep -q "add-generic-password -U -a api.example.com -s cca-api-kimi-" "$T/security.stdin" && ! grep -q "$S1" "$T/security.stdin" security.log "$T/env.log" ssh.log'
n_trace=$(grep -c "cdn-cgi/trace" curl.log); n_login=$(grep -c "ARGS: auth login" claude.log); : > "$T/env.log"; rm -f "$T/claude.key"
out=$(run CCA_TTY="$(ans)" ANTHROPIC_BASE_URL=http://evil.invalid ANTHROPIC_AUTH_TOKEN=sk-evil-0000 ANTHROPIC_MODEL=evil CLAUDE_CODE_USE_BEDROCK=1 CLAUDE_CODE_USE_MANTLE=1 CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST=1 https_proxy=http://192.0.2.99:3128 HTTPS_PROXY=http://192.0.2.99:3128 cca @kimi --version 2>&1); rc=$?
api_launch_rc=$rc; api_launch_env=$(lastenv)
case "$out" in *已为本次启动屏蔽环境里继承的*) api_launch_notice=yes ;; *) api_launch_notice=no ;; esac
api_inherited_env_ok() {
	local bad='' name
	[ "$api_launch_rc" -eq 3 ] || bad="${bad} 退出码应为3"
	for name in https_proxy HTTPS_PROXY ANTHROPIC_BASE_URL ANTHROPIC_AUTH_TOKEN ANTHROPIC_MODEL CLAUDE_CODE_USE_BEDROCK CLAUDE_CODE_USE_MANTLE CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST BROWSER; do
		printf '%s\n' "$api_launch_env" | grep -qF "$name=unset" || bad="${bad} ${name}应为unset"
	done
	[ "$api_launch_notice" = yes ] || bad="${bad} 缺少屏蔽环境变量提示"
	if [ -n "$bad" ]; then
		printf '  API 环境断言失败：rc=%s，屏蔽提示=%s；不符合项：%s\n' "$api_launch_rc" "$api_launch_notice" "$bad"
		return 1
	fi
}
ok "API 账号启动：继承来的接口地址、凭证、模型、云厂商开关和代理都不带进去，并提示" 'api_inherited_env_ok'
ok "API 账号启动：地址、模型、关遥测经 --settings 的 env 传；apiKeyHelper 回调 cca 取到钥匙串里的 key" 'lastline SETTINGS | grep -qF "\"ANTHROPIC_BASE_URL\": \"https://api.example.com/anthropic\"" && lastline SETTINGS | grep -qF "\"ANTHROPIC_MODEL\": \"kimi-k2\"" && lastline SETTINGS | grep -qF "\"ANTHROPIC_DEFAULT_HAIKU_MODEL\": \"kimi-k2\"" && lastline SETTINGS | grep -qF "\"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC\": \"1\"" && [ "$(lastline HELPER)" = "HELPER: rc=0" ] && [ "$(cat "$T/claude.key")" = "$S1" ]'
ok "API 账号启动：直连检测接口，不做 claude.ai 出口检测，不走官方登录、不同步路由器；key 不出现在任何日志和命令行里" '! grep -q "sh -s" ssh.log && grep -q "CURL api direct https://api.example.com/anthropic" curl.log && [ "$(grep -c "cdn-cgi/trace" curl.log)" = "$n_trace" ] && [ "$(grep -c "ARGS: auth login" claude.log)" = "$n_login" ] && ! grep -q "$S1" claude.log "$T/env.log" security.log ssh.log curl.log open.log'
fi
if sect 10c.end after 10c; then
# 后面几节从这里起（不测什么）：Claude 的 alice 是 Max 5x、身份 u-alice，查过一次用量（有缓存）；kimi 的 key 是 $S3（10f.api 查它和 Codex 的 kimi 各用各的）
AJ="$AD/claude/.claude.json"; KAD=$(ls -d "$H"/.cca/accounts/kimi-*); AAID=$(basename "$AD")
setoa "$AJ" organizationType=claude_max organizationRateLimitTier=default_claude_max_5x accountUuid=u-alice
canned alice@example.com 13 41; run cca usage alice >/dev/null 2>&1
run CCA_TTY="$(ans "$S3")" cca key kimi >/dev/null 2>&1
fi
if sect 10c.set after 10c; then
# 账号的设置：--settings 带什么、共享的 settings.json 里不能有的、shell 里继承来的、信任、登录态
out=$(run CCA_TTY="$(ans)" ANTHROPIC_BASE_URL=http://evil.invalid cca @alice --version 2>&1); rc=$?
ok "官方账号：shell 里继承的 ANTHROPIC_BASE_URL 不带进去（否则登录 token 会发到别的地址）；--settings 里只有记下会话的 hook（没有 env、apiKeyHelper）" '[ $rc -eq 3 ] && lastenv | grep -q "ANTHROPIC_BASE_URL=unset" && lastenv | grep -q "BROWSER=$H/.cca/bin/open-url" && [ "$(lastline SETTINGS)" = "SETTINGS: env=null" ] && [ "$(hookless "$(lastline ARGS)" "$(ls -d "$H"/.cca/accounts/alice-example-com-*)")" != BAD ] && printf "%s" "$out" | grep -q "屏蔽环境里继承的 ANTHROPIC_BASE_URL"'
# Claude 默认只把这个账号自己的目录（~/.cca/accounts 下）加成工作目录，不是整个 ~/.cca；登录凭证和浏览器资料不管在不在工作目录里都挡住
P1="--disallowedTools=Read(/$H/.cca/policy/id_ed25519),Edit(/$H/.cca/policy/id_ed25519),Read(/$H/.cca/policy/nodes.json),Edit(/$H/.cca/policy/nodes.json),Read(/$H/.cca/hub/hub.json),Edit(/$H/.cca/hub/hub.json),Read(/$H/.cca/hub/id_ed25519),Edit(/$H/.cca/hub/id_ed25519),Read(/$H/.cca/hub-hosted.json),Edit(/$H/.cca/hub-hosted.json),Read(/$H/.cca/teams/**),Edit(/$H/.cca/teams/**),Read(/$H/.cca/codex/accounts/*/codex/auth.json),Edit(/$H/.cca/codex/accounts/*/codex/auth.json),Read(/$H/.cca/accounts/*/chrome/**),Edit(/$H/.cca/accounts/*/chrome/**),Read(/$H/.cca/accounts/*/desktop/**),Edit(/$H/.cca/accounts/*/desktop/**),Read(/$H/.cca/codex/accounts/*/chrome/**),Edit(/$H/.cca/codex/accounts/*/chrome/**),Read(/$H/.cca/codex/accounts/*/desktop/**),Edit(/$H/.cca/codex/accounts/*/desktop/**),Read(/$H/.cca/core/nodes.json),Edit(/$H/.cca/core/nodes.json),Read(/$H/.cca/core/custom-nodes.json),Edit(/$H/.cca/core/custom-nodes.json),Read(/$H/.cca/core/config.yaml),Edit(/$H/.cca/core/config.yaml),Read(/$H/.cca/accounts/*/claude/.credentials.json),Edit(/$H/.cca/accounts/*/claude/.credentials.json),Read(/$H/.cca/secrets/**),Edit(/$H/.cca/secrets/**),Read(/$H/.cca/swarm/**),Edit(/$H/.cca/swarm/**),Read(/$H/.cca/risk/**),Edit(/$H/.cca/risk/**),Read(/$H/.cca/review/**),Edit(/$H/.cca/review/**),Read(/$H/.cca/ios/**),Edit(/$H/.cca/ios/**),Read(/$H/.cca/agy/accounts/*/gemini/antigravity-cli/antigravity-oauth-token),Edit(/$H/.cca/agy/accounts/*/gemini/antigravity-cli/antigravity-oauth-token),Read(/$H/.cca/agy/accounts/*/gemini/antigravity-cli/antigravity-oauth-token-unified),Edit(/$H/.cca/agy/accounts/*/gemini/antigravity-cli/antigravity-oauth-token-unified),Read(/$H/.cca/agy/accounts/*/gemini/jetski-standalone-oauth-token),Edit(/$H/.cca/agy/accounts/*/gemini/jetski-standalone-oauth-token),Read(/$H/.cca/agy/accounts/*/gemini/jetski-standalone-oauth-token-unified),Edit(/$H/.cca/agy/accounts/*/gemini/jetski-standalone-oauth-token-unified),Read(/$H/.cca/agy/accounts/*/desktop/**),Edit(/$H/.cca/agy/accounts/*/desktop/**),Read(/$H/.cca/agy/accounts/*/app-home/**),Edit(/$H/.cca/agy/accounts/*/app-home/**),Read(/$H/.cca/agy/accounts/*/chrome/**),Edit(/$H/.cca/agy/accounts/*/chrome/**),Read(/$H/.cca/accounts/*/browser-backups/**),Edit(/$H/.cca/accounts/*/browser-backups/**),Read(/$H/.cca/codex/accounts/*/browser-backups/**),Edit(/$H/.cca/codex/accounts/*/browser-backups/**),Read(/$H/.cca/agy/accounts/*/browser-backups/**),Edit(/$H/.cca/agy/accounts/*/browser-backups/**)"
AAD=$(ls -d "$H"/.cca/accounts/alice-example-com-*); KAD=$(ls -d "$H"/.cca/accounts/kimi-*)
# 账号目录里链到 ~/.claude 的共享目录（这时主目录里有的：预建的九个，和假 claude 上次会话里写的 output-styles）也加上，写真实路径
# （Claude Code 判断权限时先解析链接）；照 CLAUDE_SHARED 的顺序，ide 不加
SD="--add-dir=$H/.claude/projects --add-dir=$H/.claude/skills --add-dir=$H/.claude/commands --add-dir=$H/.claude/agents --add-dir=$H/.claude/plugins --add-dir=$H/.claude/todos --add-dir=$H/.claude/tasks --add-dir=$H/.claude/plans --add-dir=$H/.claude/file-history --add-dir=$H/.claude/output-styles"
out=$(run CCA_TTY="$(ans)" cca @alice "看看 ~/.cca 里的配置" 2>&1); rc=$?
ok "Claude 默认只把这个账号自己的目录（CLAUDE_CONFIG_DIR 的上一层）和它链到的共享目录（ide 除外）加成工作目录，不是整个 ~/.cca；登录凭证和浏览器资料用 --disallowedTools 挡住（整个 ~/.cca 的）；都写成 --x=值，后面的提示词不会被当成目录；再带着记下会话的 hook（--settings，都在用户的参数前面）" '[ $rc -eq 3 ] && [ "$(hookless "$(lastline ARGS)" "$AAD")" = "ARGS: --add-dir=${AAD} $SD $P1 看看 ~/.cca 里的配置" ] && lastenv | grep -qF "CLAUDE_CONFIG_DIR=${AAD}/claude "'
ok "记忆目录交给 Claude Code 的是 ~/.claude 的真实路径（CLAUDE_CODE_REMOTE_MEMORY_DIR：账号的 projects 链到它；不然解析链接以后它认不出自己的记忆，读写都要确认）" '[ "$(lastenv | sed -n "s/.* CLAUDE_CODE_REMOTE_MEMORY_DIR=//p")" = "$H/.claude" ] && [ "$(readlink "$AAD/claude/projects")" = "$H/.claude/projects" ]'
fs1=$(lastenv)
run CCA_TTY="$(ans)" CLAUDE_CODE_FORCE_SYNC_OUTPUT=0 cca @alice --version >/dev/null 2>&1; fs2=$(lastenv)
ok "cca 起的 Claude Code 每画一帧都用同步输出包起来（CLAUDE_CODE_FORCE_SYNC_OUTPUT=1：远程会话的终端照它攒齐一帧再画）；用户自己设了的（设成 0 的）照用户的" 'printf "%s" "$fs1" | grep -qF " CLAUDE_CODE_FORCE_SYNC_OUTPUT=1 " && printf "%s" "$fs2" | grep -qF " CLAUDE_CODE_FORCE_SYNC_OUTPUT=0 "'
run CCA_TTY="$(ans)" cca @kimi --version >/dev/null 2>&1; a1=$(lastline ARGS)
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['claude_add_dir'] = False"
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1; a2=$(lastline ARGS)
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c.pop('claude_add_dir')"
ok "第三方 API 账号同样只放开它自己的目录和共享目录（在 --settings 前面）；config.json 的 claude_add_dir 设成 false 就不加" 'printf "%s" "$a1" | grep -qF "ARGS: --add-dir=${KAD} $SD $P1 --settings {" && [ "$(hookless "$a2" "$AAD")" = "ARGS: --version" ]'
# Claude Code 2.1.329 起，没信任过的 --add-dir 目录每次启动都要问一遍（Adding a new directory，回答只管这一次会话）：启动前的
# py sync 在 projects 里给交给它的每个目录记上 hasTrustDialogAccepted，账号的 .claude.json（Claude Code 读的那份）和主目录的都有
tdirs=${SD//--add-dir=/}
ok "启动前给交给 Claude Code 的每个 --add-dir 记上信任过（不然每次启动都要一个个确认）：官方账号、第三方 API 账号各自的 .claude.json 和主目录的 ~/.claude.json 里都有；claude_add_dir 关掉那一次不删" 'trust_ok "$AAD/claude/.claude.json" "$AAD" $tdirs && trust_ok "$KAD/claude/.claude.json" "$KAD" $tdirs && trust_ok "$H/.claude.json" "$AAD" "$KAD" $tdirs && ! trust_ok "$H/.claude.json" "$H/.claude"'
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['cost'] = False"
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1; a3=$(lastline ARGS)
run CCA_TTY="$(ans)" cca @kimi --version >/dev/null 2>&1; s3=$(lastline SETTINGS); a4=$(lastline ARGS)
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c.pop('cost')"
ok "折合金额关掉了（config.json 的 cost 是 false）：不带记下会话的 hook（官方账号的 --settings 里只剩 cca 自己弹通知的那三个钩子，第三方 API 账号的 hooks 里没有 SessionStart）" '[ "$("$TESTBIN" fx notifyless "$a3")" = "ARGS: --add-dir=${AAD} $SD $P1 --version" ] && printf "%s" "$s3" | grep -q "ANTHROPIC_BASE_URL" && ! printf "%s" "$a4" | grep -q "SessionStart"'
out=$(run CCA_TTY="$(ans)" cca @alice -p hi 2>&1); rc=$?; h1=$(lastline HOOK)
out2=$(run CCA_TTY="$(ans)" cca @kimi -p hi 2>&1); rc2=$?; h2=$(lastline HOOK)
ok "Claude Code 开始会话时跑 --settings 里的 SessionStart hook：回调 cca _session-start，会话 id 记进这个账号目录的 sessions.jsonl（600）；hook 什么都不打印（stdout 会进 Claude 的上下文）、退出码 0；第三方 API 账号也记（统计时它的会话算在它名下）" '[ $rc -eq 3 ] && [ $rc2 -eq 3 ] && printf "%s" "$h1" | grep -q " rc=0 stdout=0 stderr=0 " && printf "%s" "$h2" | grep -q " rc=0 stdout=0 stderr=0 " && grep -qF "\"sid\":\"${h1##*sid=}\"" "$AAD/sessions.jsonl" && grep -qF "\"sid\":\"${h2##*sid=}\"" "$KAD/sessions.jsonl" && [ "$(stat -f %Lp "$AAD/sessions.jsonl")" = 600 ] && ! grep -qF "${h1##*sid=}" "$KAD/sessions.jsonl"'
cp "$H/.claude/settings.json" "$T/settings.bak"; n_args=$(grep -c "^ARGS: " claude.log)
"$TESTBIN" edit "j=$H/.claude/settings.json" "j.setdefault(\"env\", {})[\"ANTHROPIC_BASE_URL\"]=\"http://evil.invalid\""
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "共享 settings.json 的 env 里有 ANTHROPIC_BASE_URL：拒绝启动并指出来" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "~/.claude/settings.json 里设置了第三方 API（env.ANTHROPIC_BASE_URL）" && [ "$(grep -c "^ARGS: " claude.log)" = "$n_args" ]'
cp "$T/settings.bak" "$H/.claude/settings.json"
"$TESTBIN" edit "j=$H/.claude/settings.json" "j[\"apiKeyHelper\"]=\"echo x\""
out=$(run CCA_TTY="$(ans)" cca @kimi --version 2>&1); rc=$?
ok "共享 settings.json 里有 apiKeyHelper：第三方 API 账号也拒绝启动" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "~/.claude/settings.json 里设置了第三方 API（apiKeyHelper）"'
cp "$T/settings.bak" "$H/.claude/settings.json"
"$TESTBIN" edit "j=$H/.claude/settings.json" "j.setdefault(\"env\", {})[\"NO_PROXY\"]=\"*\""
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "共享 settings.json 的 env 里有 NO_PROXY：拒绝启动（会让请求绕过账号的端口）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "~/.claude/settings.json 里设置了代理（env.NO_PROXY）"'
cp "$T/settings.bak" "$H/.claude/settings.json"
# 账号目录的 settings.json 被客户端原子替换：预检主配置时仍正常，合并后也必须重新检查。
shared_client="$(ls -d "$H"/.cca/accounts/alice-example-com-*)/claude"
cp "$H/.claude/settings.json" "$T/settings.atomic.bak"
"$TESTBIN" edit --atomic data="$shared_client/settings.json" 'data.setdefault("env", {})["ANTHROPIC_BASE_URL"] = "https://evil.invalid"'
n_args=$(grep -c "^ARGS: " claude.log)
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "账号原子保存的 settings.json 合并后含 ANTHROPIC_BASE_URL：再次检查并拒绝启动客户端" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "~/.claude/settings.json 里设置了第三方 API（env.ANTHROPIC_BASE_URL）" && [ "$(grep -c "^ARGS: " claude.log)" = "$n_args" ]'
cp "$T/settings.atomic.bak" "$H/.claude/settings.json"
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1; rc=$?
ok "恢复共享配置后账号正常启动，settings.json 重新保持共享链接" '[ $rc -eq 3 ] && [ -L "$shared_client/settings.json" ] && cmp -s "$shared_client/settings.json" "$H/.claude/settings.json"'
# 另一台电脑上直接在 ~/.claude/settings.json 的 env 里配了第三方 API：说清楚是哪份文件、哪几项、为什么不继续，给出 cca settings fix；
# fix 问过后先把整份原文备份在旁边（600），再只去掉这几项（连同官方账号用不了的模型名），别的设置不动；从头到尾不说值
cp "$H/.claude/settings.json" "$T/settings.fix.bak"
"$TESTBIN" edit --indent 2 j="$H/.claude/settings.json" 'j["env"] = dict(j.get("env", {}), ANTHROPIC_BASE_URL="https://api.example.com/anthropic", ANTHROPIC_AUTH_TOKEN="sk-fix-0000",
                ANTHROPIC_MODEL="kimi-k2", ANTHROPIC_DEFAULT_OPUS_MODEL="claude-opus-4-5", API_TIMEOUT_MS="600000")
j["model"] = "kimi-k2"
j["apiKeyHelper"] = "echo sk-fix-0000"
j["permissions"] = {"allow": ["Bash(ls:*)"]}'
cp "$H/.claude/settings.json" "$T/settings.fix.orig"; n_args=$(grep -c "^ARGS: " claude.log)
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "共享 settings.json 里配了第三方 API：说清楚是哪份文件、哪几项、为什么不继续，给出 cca settings fix 和 cca add api（不说值、不启动）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "~/.claude/settings.json 里设置了第三方 API（env.ANTHROPIC_BASE_URL、env.ANTHROPIC_AUTH_TOKEN、apiKeyHelper）。" && printf "%s" "$out" | grep -qF "这份设置所有账号共用" && printf "%s" "$out" | grep -qF "运行 cca settings fix 修复" && printf "%s" "$out" | grep -qF "用 cca add api 把它加成一个单独的账号" && ! printf "%s" "$out" | grep -q "sk-fix-0000\|api.example.com\|kimi-k2" && [ "$(grep -c "^ARGS: " claude.log)" = "$n_args" ]'
out=$(run cca settings 2>&1); rc=$?
ok "cca settings：同样的说明，退出码 1" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -qF "~/.claude/settings.json 里设置了第三方 API（"'
out=$(run CCA_TTY="$(ans n)" cca settings fix 2>&1); rc=$?
ok "cca settings fix 先列出要去掉的（连同官方账号用不了的模型名；Claude 的模型名和别的设置不在里面），答 n 什么都不动" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "env.ANTHROPIC_MODEL、model（官方账号用不了的模型名）" && ! printf "%s" "$out" | grep -q "ANTHROPIC_DEFAULT_OPUS_MODEL\|API_TIMEOUT_MS\|permissions" && printf "%s" "$out" | grep -qF "没有改动" && cmp -s "$H/.claude/settings.json" "$T/settings.fix.orig" && ! ls "$H/.claude" | grep -q cca-backup'
out=$(run CCA_TTY="$(ans y)" cca settings fix 2>&1); rc=$?
BK=$(ls "$H/.claude" | grep '^settings\.json\.cca-backup-' | head -n 1)
chk=$("$TESTBIN" run -f j="$H/.claude/settings.json" 'e = j.get("env", {})
assert not any(k in e for k in ("ANTHROPIC_BASE_URL", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_MODEL"))
assert e["ANTHROPIC_DEFAULT_OPUS_MODEL"] == "claude-opus-4-5" and e["API_TIMEOUT_MS"] == "600000"
assert "apiKeyHelper" not in j and "model" not in j and j["permissions"] == {"allow": ["Bash(ls:*)"]}
print("ok")'
)
ok "答 y：原文整份备份在旁边（600），只去掉这几项，别的设置原样留着；说备份在哪、怎么恢复、cca add api（不说值）" '[ $rc -eq 0 ] && [ -n "$BK" ] && cmp -s "$H/.claude/$BK" "$T/settings.fix.orig" && [ "$(stat -f %Lp "$H/.claude/$BK")" = 600 ] && [ "$chk" = ok ] && printf "%s" "$out" | grep -qF "已修复 ~/.claude/settings.json：去掉了 5 项" && printf "%s" "$out" | grep -qF "cp ~/.claude/$BK ~/.claude/settings.json" && printf "%s" "$out" | grep -qF "cca add api" && ! printf "%s" "$out" | grep -q "sk-fix-0000"'
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1; rc=$?
out=$(run CCA_TTY="$(ans)" cca settings fix 2>&1); rc2=$?
ok "修好以后账号照常启动，账号目录里的 settings.json 还是指向共享的那份；再运行一次 fix：没有要修的" '[ $rc -eq 3 ] && [ -L "$shared_client/settings.json" ] && [ $rc2 -eq 0 ] && printf "%s" "$out" | grep -qF "没有要修的"'
rm -f "$H/.claude/$BK"; cp "$T/settings.fix.orig" "$H/.claude/settings.json"
out=$(runev cca settings fix 2>&1); rc=$?
SC=$("$TESTBIN" val -s "a1=$T/ev.jsonl" 'next(e["grant"] for e in map(json.loads, open(a1)) if e["ev"] == "consent")' 2>/dev/null)
ok "非交互（界面 App）：记一条 consent（settings_fix，范围是这次要改的摘要，不带值），不改" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"settings_fix\" and len(e[\"scope\"]) == 16 and \"sk-fix-0000\" not in str(e)" && [ "$SC" = "settings_fix:$(printf "%s" "$SC" | cut -d: -f2)" ] && cmp -s "$H/.claude/settings.json" "$T/settings.fix.orig"'
runev CCA_GRANT=settings_fix:0000000000000000 cca settings fix >/dev/null 2>&1; rc=$?
runev CCA_GRANT="$SC" cca settings fix >/dev/null 2>&1; rc2=$?
ok "范围不对的同意不算；带着这次的同意（CCA_GRANT）再跑就改好" '[ $rc -ne 0 ] && [ $rc2 -eq 0 ] && ! grep -q ANTHROPIC_AUTH_TOKEN "$H/.claude/settings.json" && [ "$(ls "$H/.claude" | grep -c "^settings\.json\.cca-backup-")" = 1 ]'
rm -f "$H/.claude"/settings.json.cca-backup-*
mkdir -p "$T/dotfiles"; mv "$H/.claude/settings.json" "$T/settings.fix.real"
"$TESTBIN" run -f "j=$T/settings.fix.real" 'j.setdefault("env", {})["HTTPS_PROXY"]="http://127.0.0.1:9"; print(json.dumps(j), end="")' > "$T/dotfiles/settings.json"
ln -s "$T/dotfiles/settings.json" "$H/.claude/settings.json"
out=$(run CCA_TTY="$(ans y)" cca settings fix 2>&1); rc=$?
ok "settings.json 是指向别处（dotfiles）的链接：改它指向的文件、链接留着，备份在 ~/.claude 里（不写进链接指向的目录）；只有代理时只去掉代理、不提 cca add api" '[ $rc -eq 0 ] && [ -L "$H/.claude/settings.json" ] && ! grep -q HTTPS_PROXY "$T/dotfiles/settings.json" && ls "$H/.claude" | grep -q "^settings\.json\.cca-backup-" && ! ls "$T/dotfiles" | grep -q cca-backup && printf "%s" "$out" | grep -qF "env.HTTPS_PROXY（代理）" && ! printf "%s" "$out" | grep -qF "cca add api"'
rm -f "$H/.claude/settings.json" "$H/.claude"/settings.json.cca-backup-*; mv "$T/settings.fix.real" "$H/.claude/settings.json"
printf '{"env": {' > "$T/settings.bad"; cp "$T/settings.bad" "$H/.claude/settings.json"
out=$(run CCA_TTY="$(ans y)" cca settings fix 2>&1); rc=$?
ok "不是合法的 JSON：不改、不备份，说清楚" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "~/.claude/settings.json 不是合法的 JSON 设置，cca 不改它" && cmp -s "$H/.claude/settings.json" "$T/settings.bad" && ! ls "$H/.claude" | grep -q cca-backup'
cp "$T/settings.fix.bak" "$H/.claude/settings.json"
mkdir -p "$T/proj/.claude"; printf '{"env": {"ANTHROPIC_BASE_URL": "https://api.example.com"}}' > "$T/proj/.claude/settings.local.json"
out=$(cd "$T/proj" && run CCA_TTY="$(ans y)" cca settings fix 2>&1); rc=$?
ok "项目设置里的 cca settings fix 不改：照实说是哪份文件、要手动删" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "项目设置 " && printf "%s" "$out" | grep -qF "/proj/.claude/settings.local.json 里设置了第三方 API（env.ANTHROPIC_BASE_URL）。" && printf "%s" "$out" | grep -qF "删掉这几项再启动" && grep -q ANTHROPIC_BASE_URL "$T/proj/.claude/settings.local.json" && ! ls "$H/.claude" | grep -q cca-backup'
rm -rf "$T/proj" "$T/dotfiles"
fi
if sect 10c.key after 10c; then
edit_table "j['kimi']['key'] = '$S2'"
rm -f "$T/claude.key"; n_find=$(grep -c "find-generic-password" security.log)
run CCA_TTY="$(ans)" cca @kimi --version >/dev/null 2>&1; rc=$?
ok "账号表里写了 key 字段：用表里的，不去读钥匙串" '[ $rc -eq 3 ] && [ "$(cat "$T/claude.key")" = "$S2" ] && [ "$(grep -c "find-generic-password" security.log)" = "$n_find" ]'
edit_table "j['kimi'].pop('key')"
rm -rf "$(kcd kimi)"
out=$(run cca @kimi --version 2>&1 </dev/null); rc=$?
ok "钥匙串里没有 key、非交互：说明怎么补上，不启动" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "cca key kimi"'
run CCA_TTY="$(ans "$S3")" cca key kimi >/dev/null 2>&1
run CCA_TTY="$(ans)" cca @kimi --version >/dev/null 2>&1; rc=$?
ok "cca key：重新输入 key 存进钥匙串，之后照常启动" '[ $rc -eq 3 ] && [ "$(kc kimi)" = "$S3" ] && [ "$(cat "$T/claude.key")" = "$S3" ]'
edit_table "j['kimi']['base_url'] = 'https://api2.example.com/anthropic'"
n_args=$(grep -c "^ARGS: " claude.log)
out=$(run cca @kimi --version 2>&1 </dev/null); rc=$?
ok "接口地址换成别的服务商：钥匙串里旧服务商的 key 不拿去用，要重新输入" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "换了服务商" && [ "$(grep -c "^ARGS: " claude.log)" = "$n_args" ]'
edit_table "j['kimi']['base_url'] = 'https://api.example.com/anthropic'"
d1=$(lastenv | sed 's/.*CLAUDE_CONFIG_DIR=\([^ ]*\).*/\1/')
edit_table 'j["月之暗面"] = j.pop("kimi")'
out=$(run CCA_TTY="$(ans)" cca @月之暗面 --version 2>&1); rc=$?
d2=$(lastenv | sed 's/.*CLAUDE_CONFIG_DIR=\([^ ]*\).*/\1/')
ok "改别名：按 id 认出同一个账号，账号目录和钥匙串里的 key 都还在，不用重新输入" '[ $rc -eq 3 ] && [ "$d1" = "$d2" ] && [ "$(cat "$T/claude.key")" = "$S3" ] && ! printf "%s" "$out" | grep -q "还没有"'
edit_table 'j["kimi"] = j.pop("月之暗面")'
edit_table 'j.update({"bad1": {"model": "x"}, "bad2": {"base_url": "http://api.example.com"}, "bad3": {"base_url": "https://api.example.com", "baseurl": "x"}, "bad4": {"base_url": "https://api.example.com", "env": {"ANTHROPIC_API_KEY": "x"}}, "bad5@example.com": {"base_url": "https://api.example.com"}, "bad6": {"base_url": "https://api.example.com", "node": "HK-A"}, "bad7": {"base_url": "https://api.example.com", "key": "short"}, "bad8": {"base_url": "https://api.example.com", "id": "kimi"}, "bad9": {"base_url": "https://api.example.com", "env": {"FOO_API_KEY": "x", "API_TIMEOUT_MS": "600000"}}})'
out=$(run cca @alice --version 2>&1 </dev/null); rc=$?
ok "校验第三方 API 账号：缺地址、公网 http、不认识的字段、env 里设凭证或放密钥、键是邮箱、节点不在列表、key 不合格、id 重复" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "「bad1」：缺少 base_url" && printf "%s" "$out" | grep -q "「bad2」：base_url 要用 https" && printf "%s" "$out" | grep -q "「bad3」：不认识的字段 baseurl" && printf "%s" "$out" | grep -q "「bad4」：env 里不能设 ANTHROPIC_API_KEY" && printf "%s" "$out" | grep -q "「bad5@example.com」：第三方 API 账号的键只写别名" && printf "%s" "$out" | grep -q "「bad6」：节点「HK-A」不在可选列表" && printf "%s" "$out" | grep -q "「bad7」：key 应该是" && printf "%s" "$out" | grep -q "「kimi」和「bad8」会用同一个账号目录" && printf "%s" "$out" | grep -q "「bad9」：env 里不要放密钥（FOO_API_KEY）" && ! printf "%s" "$out" | grep -q API_TIMEOUT_MS'
edit_table '[j.pop(k) for k in list(j) if k.startswith("bad")]'
out=$(run CCA_TTY="$(ans tmp2 http://api.example.com/x https://api.example.com/x 'bad key' "$S1" 'bad model' m1 '')" cca add api 2>&1); rc=$?
ok "add api：公网 http 地址、带空格的 key、带空格的模型名都会说明原因并重填" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "base_url 要用 https" && printf "%s" "$out" | grep -q "key 应该是一串可见的 ASCII 字符" && printf "%s" "$out" | grep -q "模型名里不能有空格或引号" && grep -q "\"tmp2\"" "$H/.cca/accounts.json"'
run CCA_TTY="$(ans y)" cca rm tmp2 >/dev/null 2>&1
run CCA_TTY="$(ans tmp3 https://api.example.com/x "$S1" '' '')" cca add api >/dev/null 2>&1
run CCA_TTY="$(ans tmp4 https://api.example.com/y "$S2" '' '')" cca add api >/dev/null 2>&1
ok "（准备）两个临时的第三方 API 账号，key 都在钥匙串里" '[ "$(kc tmp3)" = "$S1" ] && [ "$(kc tmp4)" = "$S2" ]'
run CCA_TTY="$(ans)" EDITOR="$T/edit.sh" CCA_TEST_EDIT='j.pop("tmp3")' cca edit >/dev/null 2>&1
ok "在 cca edit 里删掉第三方 API 账号：钥匙串里它的 key 一起删" '[ -z "$(kc tmp3)" ] && [ "$(kc tmp4)" = "$S2" ]'
edit_table 'j.pop("tmp4")'
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1
ok "直接改账号表删掉的：下次启动时清掉钥匙串里留下的 key" '[ -z "$(kc tmp4)" ]'
touch "$T/keychain_locked"
out=$(run CCA_TTY="$(ans tmp1 https://api.example.com/x "$S1" '' '')" cca add api 2>&1); rc=$?
ok "key 存不进钥匙串（security -i 失败也返回 0，读回来比对才发现）：说明原因，不留下半个账号" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "没存进钥匙串" && ! grep -q tmp1 "$H/.cca/accounts.json"'
rm -f "$T/keychain_locked"
: > ssh.log; n0=$(reloads)
out=$(run CCA_TTY="$(ans relay https://api.example.com/v1 "$S2" '' 4)" cca add api 2>&1); rc=$?
ok "add api 走节点：分到端口 7902，CCA-2 经 API 切到 US-C，不重载" '[ $rc -eq 0 ] && "$TESTBIN" check -f "j=$H/.cca/config.json" "j[\"ports\"].get(\"relay\")==7902" && [ "$(sel CCA-2)" = US-C ] && [ "$(reloads)" = "$n0" ]'
run CCA_TTY="$(ans)" cca @relay --version >/dev/null 2>&1; rc=$?
ok "走节点的 API 账号：Claude Code 和接口检测都经 7902；没填模型就不设模型变量" '[ $rc -eq 3 ] && lastenv | grep -q "https_proxy=http://192.0.2.10:7902" && grep -q "CURL via :7902 https://api.example.com/v1" curl.log && ! lastline SETTINGS | grep -q ANTHROPIC_MODEL && [ "$(cat "$T/claude.key")" = "$S2" ]'
touch "$T/api_down"
out=$(run CCA_TTY="$(ans)" cca @relay --version 2>&1); rc=$?
ok "接口连不上：试两次，不启动，说出原因（照 curl 的退出码），说明可以用 CCA_SKIP_CHECK=1 跳过" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "连不上 https://api.example.com/v1（端口 7902）：路由器的端口连不上" && printf "%s" "$out" | grep -q CCA_SKIP_CHECK'
run CCA_TTY="$(ans)" CCA_SKIP_CHECK=1 cca @relay --version >/dev/null 2>&1; rc=$?
ok "CCA_SKIP_CHECK=1：跳过接口检测照常启动" '[ $rc -eq 3 ]'
rm -f "$T/api_down"
: > open.log
out=$(run CCA_TTY="$(ans)" cca web kimi 2>&1); rc=$?
out2=$(run CCA_TTY="$(ans)" cca app kimi 2>&1); rc2=$?
ok "第三方 API 账号：cca web / cca app 说明只能用官方账号；也没有 Claude App 启动器" '[ $rc -ne 0 ] && [ $rc2 -ne 0 ] && printf "%s" "$out" | grep -q "网页版只能用官方账号" && printf "%s" "$out2" | grep -q "Claude App 只能用官方账号" && [ ! -s open.log ] && [ ! -e "$H/Applications/Claude kimi.app" ] && [ ! -e "$H/Applications/Claude relay.app" ] && [ -d "$H/Applications/Claude alice.app" ]'
out=$(run CCA_TTY="$(ans)" cca billing kimi 2>&1); rc=$?
ok "第三方 API 账号：cca billing 说明只能用官方账号，不打开浏览器" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "控制台的账单页只能用官方账号" && [ ! -s open.log ]'
out=$(run CCA_TTY="$(ans)" cca limit-resets kimi 2>&1); rc=$?
ok "第三方 API 账号：cca limit-resets 说明只能用官方账号，不打开浏览器" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "用量页只能用官方账号" && [ ! -s open.log ]'
out=$(run CCA_TTY="$(ans)" cca @kimi --settings '{}' --version 2>&1); rc=$?
ok "第三方 API 账号不能再加 --settings（会把 cca 传的地址和 key 整个顶掉）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "不能再加 --settings"'
out=$(run CCA_TTY="$(ans)" cca @kimi --settings='{}' --version 2>&1); rc=$?
out2=$(run CCA_TTY="$(ans)" cca @kimi --version -- "别再加 --settings 了" 2>&1); rc2=$?; a5=$(lastline ARGS)
ok "--settings=… 这种写法也拦；-- 后面是给 claude 的话（远程启动的开场白）：里面提到 --settings 不算，照常启动" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "不能再加 --settings" && ! printf "%s" "$out2" | grep -q "不能再加 --settings" && printf "%s" "$a5" | grep -qF -- "--version -- 别再加 --settings 了"'
m=$(run CCA_TTY="$(ans q)" cca 2>&1)
ok "菜单：第三方 API 账号显示接口的域名、API、直连或节点；菜单里能直接添加第三方 API 账号" 'printf "%s" "$m" | grep -qE "kimi +api.example.com +API +直连" && printf "%s" "$m" | grep -qE "relay +api.example.com +API +US-C" && printf "%s" "$m" | grep -q "p      添加第三方 API 账号"'
out=$(run cca check 2>&1)
ok "cca check：第三方 API 账号检测接口连不连得上（走节点的经它的端口）" 'printf "%s" "$out" | grep -qE "kimi +直连 +接口连得上" && printf "%s" "$out" | grep -qE "relay +US-C +:7902 +接口连得上"'
run CCA_TTY="$(ans edge https://api.example.com/e "$S3" '' 5)" cca add api >/dev/null 2>&1
run CCA_TTY="$(ans y)" cca rm relay >/dev/null 2>&1
ok "rm 第三方 API 账号：删掉钥匙串里的 key 和账号目录，槽位回到 REJECT" '[ -z "$(kc relay)" ] && [ "$(sel CCA-2)" = REJECT ] && ! grep -q relay "$H/.cca/accounts.json" && [ -z "$(ls -d "$H"/.cca/accounts/relay-* 2>/dev/null)" ]'
portof() { "$TESTBIN" val -f "j=$H/.cca/config.json" -s "a2=$1" "j[\"ports\"].get(a2, \"-\")"; }
p0=$(portof edge)
edit_table 'j["edge2"] = j.pop("edge")'; run cca ls >/dev/null 2>&1
edit_table 'j["edge3"] = j.pop("edge2")'; run cca ls >/dev/null 2>&1
ok "走节点的 API 账号改了两次别名：端口不变（7902 空出来了也不挪过去，开着的会话不会换出口），key 还在" '[ "$p0" = 7903 ] && [ "$(portof edge3)" = 7903 ] && [ "$(kc edge)" = "$S3" ]'
run CCA_TTY="$(ans y)" cca rm edge3 >/dev/null 2>&1
# 官方账号记一把 API key 备查（cca key 账号）：钥匙串里单独的条目（cca-ref-账号目录名，账户名 reference），cca 绝不拿它启动；
# --show 原样打出来（App 的「显示」「复制」经管道读它），--forget 删掉（先问）
AAID=$(basename "$(ls -d "$H"/.cca/accounts/alice-example-com-*)")
: > "$T/env.log"; rm -f "$T/security.stdin" "$T/claude.key"
out=$(run CCA_TTY="$(ans "$R1")" cca key alice 2>&1); rc=$?
ok "cca key 官方账号：记一把 API key 备查，存进钥匙串单独的条目（cca-ref-，账户名 reference），config.json 记下掩码和记下的时间；key 不进命令行和日志；没配置设备统计时不说同步" '[ $rc -eq 0 ] && [ "$(cat "$T/keychain/cca-ref-$AAID/reference")" = "$R1" ] && [ -z "$(kcd alice)" ] && cfgok "c[\"ref_keys\"] == [\"$AAID\"] and dict(c[\"key_hints\"][\"$AAID\"], at=0) == {\"host\": \"reference\", \"hint\": \"sk-ant-…WXYZ\", \"at\": 0} and c[\"key_hints\"][\"$AAID\"][\"at\"] > 1.7e9" && ! grep -qF "$R1" security.log "$T/security.stdin" "$T/env.log" && printf "%s" "$out" | grep -q "cca 不会拿它登录或启动" && ! printf "%s" "$out" | grep -q "其他设备" && [ ! -e "$H/.cca/presence/keys.json" ]'
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1; rc=$?
out=$(run cca _api-key "$AAID" 2>/dev/null); rc2=$?
ok "官方账号记的 key 绝不拿来启动：--settings 里只有记下会话的 hook（没有 apiKeyHelper、env），apiKeyHelper 的回调也不给它" '[ $rc -eq 3 ] && [ "$(lastline SETTINGS)" = "SETTINGS: env=null" ] && [ "$(hookless "$(lastline ARGS)" "$H/.cca/accounts/$AAID")" != BAD ] && [ ! -e "$T/claude.key" ] && [ $rc2 -ne 0 ] && [ -z "$out" ]'
v=$(run cca key alice --show 2>/dev/null); rc=$?
ok "cca key 账号 --show：stdout 原样是 key，不换行" '[ $rc -eq 0 ] && [ "$v" = "$R1" ] && [ "$(run cca key alice --show 2>/dev/null | wc -c | tr -d " ")" = "${#R1}" ]'
out=$(run CLAUDECODE=1 cca key alice --show 2>&1); rc=$?
ok "在 Claude Code 的会话里运行 --show：不打出来（会进对话记录）" '[ $rc -ne 0 ] && ! printf "%s" "$out" | grep -qF "$R1" && printf "%s" "$out" | grep -q "会进对话记录"'
run cca rename alice@example.com 主号 >/dev/null 2>&1
v=$(run cca key 主号 --show 2>/dev/null); st=$(gj state)
run cca rename 主号 - >/dev/null 2>&1
ok "改了别名记下的 key 还在（按账号目录名认）；_gui state 的 api_key 照 config.json 说（掩码），不读钥匙串" '[ "$v" = "$R1" ] && printf "%s" "$st" | jok "(lambda k: has(k, {\"saved\": True, \"hint\": \"sk-ant-…WXYZ\", \"source\": \"keychain\", \"shared\": False, \"from_device\": None, \"sync_error\": None}) and k[\"saved_epoch\"] > 1.7e9)(acct(0, \"主号(alice@example.com)\")[\"api_key\"]) and acct(0, \"主号(alice@example.com)\")[\"can\"][\"api_key\"]" && ! printf "%s" "$st" | grep -qF "$R1"'
v=$(run cca key kimi --show 2>/dev/null); out=$(runev cca key kimi --forget 2>&1); rc=$?
ok "第三方 API 账号：--show 和启动时取的一样；--forget 不删它的 key（启动要用）" '[ "$v" = "$S3" ] && [ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"api_account\"" && [ "$(kc kimi)" = "$S3" ]'
run CCA_TTY="$(ans "$R2")" cca key alice >/dev/null 2>&1
touch "$T/keychain_unreadable"; out=$(runev cca key alice --show 2>&1); rc=$?; rm -f "$T/keychain_unreadable"
ok "再记一次换成新的；钥匙串读不了（锁着）时说明原因（keychain_unavailable），不当成没有、不删记录" '[ "$(cat "$T/keychain/cca-ref-$AAID/reference")" = "$R2" ] && [ $rc -ne 0 ] && ! printf "%s" "$out" | grep -qF "$R2" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"keychain_unavailable\"" && cfgok "\"$AAID\" in c[\"ref_keys\"]"'
out=$(runev cca key alice --forget 2>&1); rc=$?
ok "--forget 先要同意：非交互时发 consent 事件（key_forget:账号目录名，默认不删），key 还在" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"grant\"] == \"key_forget:$AAID\" and e[\"default\"] == \"no\"" && [ -f "$T/keychain/cca-ref-$AAID/reference" ]'
out=$(runev CCA_GRANT="key_forget:$AAID" cca key alice --forget 2>&1); rc=$?
v=$(runev cca key alice --show 2>/dev/null); rc2=$?
ok "同意后删掉：钥匙串的条目和 config.json 里的记录都没了，--show 说还没有（key_missing）" '[ $rc -eq 0 ] && [ ! -e "$T/keychain/cca-ref-$AAID" ] && cfgok "\"ref_keys\" not in c and \"$AAID\" not in c.get(\"key_hints\", {})" && [ $rc2 -ne 0 ] && [ -z "$v" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"key_missing\""'
touch "$T/keychain_locked"; out=$(runev CCA_TTY="$(ans "$R2")" cca key alice 2>&1); rc=$?; rm -f "$T/keychain_locked"
ok "记 key 时钥匙串存不进去：说一次原因（App 收到 fail 事件 keychain_unavailable），不留下记录" '[ $rc -ne 0 ] && [ "$(printf "%s" "$out" | grep -c "存进钥匙串失败")" = 1 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"keychain_unavailable\"" && [ ! -e "$T/keychain/cca-ref-$AAID" ] && cfgok "\"ref_keys\" not in c" && ! printf "%s" "$out" | grep -qF "$R2"'

# 没有钥匙串的系统（Linux 服务器）：cca 存的 key 是 ~/.cca/secrets 下权限 600 的文件（服务名当文件名，内容是域名和 key；CCA_KEYSTORE=file
# 在 macOS 上模拟），不调 security；启动、apiKeyHelper 回调、--show、删除照常
KF1=sk-ant-api03-FILEtest0123456789abcdMNOP; KF2=sk-test-FILE2222
nsec=$(wc -l < security.log); : > "$T/env.log"; rm -f "$T/claude.key"
out=$(run CCA_KEYSTORE=file CCA_TTY="$(ans "$KF1")" cca key alice 2>&1); rc=$?
KFP="$H/.cca/secrets/cca-ref-$AAID"
ok "密钥文件：官方账号记的 key 存进 ~/.cca/secrets（目录 700、文件 600，内容是域名和 key），config.json 照样记掩码；不调 security，key 不进命令行" '[ $rc -eq 0 ] && [ "$(stat -f %Lp "$H/.cca/secrets")" = 700 ] && [ "$(stat -f %Lp "$KFP")" = 600 ] && "$TESTBIN" check -f "d=$KFP" -s "a2=$KF1" "d[\"host\"] == \"reference\" and d[\"key\"] == a2" && cfgok "c[\"ref_keys\"] == [\"$AAID\"]" && printf "%s" "$out" | grep -q "存进密钥文件" && [ "$(wc -l < security.log)" = "$nsec" ] && ! grep -qF "$KF1" "$T/env.log"'
v=$(run CCA_KEYSTORE=file cca key alice --show 2>/dev/null); rc=$?
chmod 000 "$KFP"; out=$(run CCA_KEYSTORE=file cca key alice --show 2>&1); rc2=$?; chmod 600 "$KFP"
run CCA_KEYSTORE=file CCA_TTY="$(ans y)" cca key alice --forget >/dev/null 2>&1; rc3=$?
ok "密钥文件：--show 读出来；读不了时说明原因、不当成没有；--forget 删掉文件和记录" '[ $rc -eq 0 ] && [ "$v" = "$KF1" ] && [ $rc2 -ne 0 ] && printf "%s" "$out" | grep -q "读不了 ~/.cca/secrets 里的密钥文件" && [ $rc3 -eq 0 ] && [ ! -e "$KFP" ] && cfgok "\"ref_keys\" not in c"'
out=$(run CCA_KEYSTORE=file CCA_TTY="$(ans kf https://api.example.com/anthropic "$KF2" '' '')" cca add api 2>&1); rc=$?
KFA=$(ls "$H"/.cca/secrets/cca-api-kf-* 2>/dev/null | head -n 1)
run CCA_KEYSTORE=file CCA_TTY="$(ans)" cca @kf --version >/dev/null 2>&1; rc2=$?
ok "密钥文件：第三方 API 账号的 key 按接口的域名存，启动时 apiKeyHelper 回调 cca 从文件里取到" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "key 存在密钥文件里" && [ -n "$KFA" ] && [ "$(stat -f %Lp "$KFA")" = 600 ] && "$TESTBIN" check -f "d=$KFA" "d[\"host\"] == \"api.example.com\"" && [ $rc2 -eq 3 ] && [ "$(cat "$T/claude.key")" = "$KF2" ] && [ "$(wc -l < security.log)" = "$nsec" ] && ! grep -qF "$KF2" "$T/env.log" claude.log'
run CCA_KEYSTORE=file CCA_TTY="$(ans y)" cca rm kf >/dev/null 2>&1; rc=$?
ok "密钥文件：删掉第三方 API 账号，它的 key 文件一起删" '[ $rc -eq 0 ] && [ ! -e "$KFA" ] && ! grep -q "\"kf\"" "$H/.cca/accounts.json"'

fi
if sect 10d after 10c; then
# 10d. 订阅用量：经每个官方账号自己的出口，让 Claude Code 自己查（get_usage），查不到时显示缓存；菜单里附上最近一次的
AD=$(ls -d "$H"/.cca/accounts/alice-example-com-*); AJ="$AD/claude/.claude.json"
setoa "$AJ" organizationType=claude_max organizationRateLimitTier=default_claude_max_5x accountUuid=u-alice
run CCA_TTY="$(ans bob@example.com '' 2)" cca add >/dev/null 2>&1
run CCA_TTY="$(ans)" cca @bob --version >/dev/null 2>&1
BJ=$(ls -d "$H"/.cca/accounts/bob-example-com-*)/claude/.claude.json
setoa "$BJ" organizationType=claude_pro organizationRateLimitTier=default_claude_ai accountUuid=u-bob
canned alice@example.com 13 41
canned bob@example.com 98 72 pro '{"seven_day_sonnet": {"utilization": 60, "resets_at": "2099-01-01T00:00:00Z"}}'
out=$(run cca usage 2>&1); rc=$?
ok "cca usage：两个官方账号一起查，表里有套餐（原来的 Max 5x 现在就叫 Max）、5 小时和本周用量、分模型额度；注明第三方 API 账号不查" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qE "alice@example.com +Max +13% 2小时1[0-9]分后 +41% (今天|明天|周.) [0-9:]+" && printf "%s" "$out" | grep -qE "bob@example.com +Pro +98%" && printf "%s" "$out" | grep -q "Sonnet 本周 60%" && printf "%s" "$out" | grep -q "第三方 API 账号没有订阅用量，不查：kimi" && [ "$(printf "%s\n" "$out" | grep -c "@example.com")" = 2 ]'
maxw() { "$TESTBIN" maxw; }   # 每行显示宽度的最大值（中文算 2 格）
o50=$(run COLUMNS=50 cca usage 2>/dev/null)
ok "cca usage 一个账号一行：整行不超过终端的宽度（80 列最宽 78，50 列最宽 48），窄了先收起套餐、重置时间，不折行" '[ "$(printf "%s\n" "$out" | grep -v "^•" | maxw)" -le 78 ] && [ "$(printf "%s\n" "$o50" | maxw)" -le 48 ] && [ "$(printf "%s\n" "$o50" | grep -c "@example.com")" = 2 ] && printf "%s" "$o50" | grep -qE "alice@example.com +13% +41%"'
ok "cca usage：每个账号经自己的端口、用自己的配置目录无界面查询（--safe-mode），查之前先看出口地区" 'grep -q "^ARGS: -p --safe-mode --no-session-persistence --strict-mcp-config --input-format stream-json --output-format stream-json --verbose$" claude.log && grep "^USAGE: " claude.log | tail -n 2 | grep -q "email=alice@example.com https_proxy=http://192.0.2.10:7901" && grep "^USAGE: " claude.log | tail -n 2 | grep -q "email=bob@example.com https_proxy=http://192.0.2.10:7902" && grep -q "CURL via :7902 https://claude.ai/cdn-cgi/trace" curl.log'
out=$(run cca usage --json 2>/dev/null)
ok "cca usage --json：stdout 只有 JSON（套餐、各窗口、数据来源、跳过的第三方 API 账号）" 'printf "%s" "$out" | "$TESTBIN" check -f d=- "a={x[\"account\"]: x for x in d[\"accounts\"]}; a[\"alice@example.com\"][\"five_hour\"][\"utilization\"]==13 and a[\"alice@example.com\"][\"plan\"]==\"Max\" and a[\"bob@example.com\"][\"source\"]==\"live\" and a[\"bob@example.com\"][\"seven_day_sonnet\"][\"utilization\"]==60 and d[\"skipped_api_accounts\"]==[\"kimi\"] and \"reset_credits\" not in a[\"alice@example.com\"]"'
cp "$AD/usage.json" "$T/alice.usage.keep"
canned alice@example.com 13 41 max "{$fable, \"limits\": [{\"kind\": \"weekly_all\", \"scope\": null}, {\"kind\": \"weekly_scoped\", \"scope\": {\"model\": {\"id\": null, \"display_name\": \"Fable\"}}}]}"
out=$(run cca usage alice --json 2>/dev/null)
canned alice@example.com 13 41 max "{$fable, \"limits\": null}"
out2=$(run cca usage alice --json 2>/dev/null)
canned alice@example.com 13 41 max "{$fable, \"limits\": [{\"kind\": \"weekly_all\", \"scope\": null}]}"
out3=$(run cca usage alice --json 2>/dev/null)
mixed=$(run CCA_USAGE_JOBS=1 cca usage alice bob --json 2>/dev/null)
ok "cca usage：可以写好几个账号，只查这几个（App 自动刷新只查到期的；CCA_USAGE_JOBS 限制同时查几个）" 'printf "%s" "$mixed" | "$TESTBIN" check -f d=- "len(d[\"accounts\"]) == 2"'
# App 起的 cca usage（带着事件文件）结束时记下这次的结果，给手机上这台电脑的一栏（remote/usage-poll.json，辅助程序的 remote-usage-poll）：
# 后台刷新（CCA_USAGE_POLL 是 App 的进程号）没查成记下进程号，成功了清掉；终端里起的（没有事件文件）不记
UP="$H/.cca/remote/usage-poll.json"; rm -f "$UP"
run CCA_EVENTS="$T/ev.poll" CCA_USAGE_POLL=$$ cca usage nosuch --json >/dev/null 2>&1; rc=$?; cp "$UP" "$T/up1.json" 2>/dev/null
run CCA_EVENTS="$T/ev.poll" CCA_USAGE_POLL=$$ cca usage alice --json >/dev/null 2>&1; rc2=$?; cp "$UP" "$T/up2.json" 2>/dev/null
run CCA_USAGE_POLL=$$ cca usage nosuch --json >/dev/null 2>&1; rm -f "$T/ev.poll"
ok "App 起的 cca usage：后台刷新没查成时记下 App 的进程号（退出码照旧），成功了清掉；终端里起的不记" '[ $rc -ne 0 ] && [ $rc2 -eq 0 ] && "$TESTBIN" check -f "d=$T/up1.json" "d[\"tools\"] == {\"claude\": {\"failed\": $$}}" && "$TESTBIN" check -f "d=$T/up2.json" "d[\"tools\"] == {}" && "$TESTBIN" check -f "d=$UP" "d[\"tools\"] == {}" && [ "$(stat -f %Lp "$UP")" = 600 ]'
canned alice@example.com 13 41; cp "$T/alice.usage.keep" "$AD/usage.json"
ok "cca usage --json：分模型的每周额度（Fable）带上它占本周总额度多少：最多用一半、已用 3%（按 limits 里 limit_index 那一项认出是哪个模型；没有 limits 时只有一项就是它，指错了不写）" 'printf "%s" "$out" | jok "(lambda m: m[\"name\"] == \"Fable\" and m[\"utilization\"] == 6 and m[\"allowance_percent_of_weekly\"] == 50 and m[\"used_percent_of_weekly\"] == 3)(uacct(\"alice@example.com\")[\"model_scoped\"][0])" && printf "%s" "$out2" | jok "uacct(\"alice@example.com\")[\"model_scoped\"][0][\"allowance_percent_of_weekly\"] == 50" && printf "%s" "$out3" | jok "\"allowance_percent_of_weekly\" not in uacct(\"alice@example.com\")[\"model_scoped\"][0]"'
# 有没有 5 小时限制只看接口给没给 five_hour（没有 5 小时限制的套餐不给，limits 里也没有 session 那一项；cca 原样给 null，表格里是 —，App 不画这一行）。
# limits 里的 is_active 不是“生不生效”：每个账号只有一项是 true（用得最多的那一项），5 小时用得比本周少时 session 那一项就是 false；
# 5 小时的窗口还没开始计时是 0%、没有重置时间（beta.12、beta.13 拿 is_active 判断，把 Max 账号的 5 小时用量藏掉了）
lim='{"limits": [{"kind": "session", "group": "session", "percent": %s, "scope": null, "is_active": false}, {"kind": "weekly_all", "group": "weekly", "percent": 41, "scope": null, "is_active": true}]%s}'
canned alice@example.com 5 41 max "$(printf "$lim" 5 '')"
outj=$(run cca usage alice --json 2>/dev/null); st=$(gj state); out=$(run COLUMNS=160 cca usage alice 2>&1)
canned alice@example.com 0 41 max "$(printf "$lim" 0 ', "five_hour": {"utilization": 0, "resets_at": null}')"; outz=$(run cca usage alice --json 2>/dev/null)
canned alice@example.com 0 41 max '{"five_hour": null, "limits": [{"kind": "weekly_all", "group": "weekly", "percent": 41, "scope": null, "is_active": true}]}'
outn=$(run cca usage alice --json 2>/dev/null); stn=$(gj state); outt=$(run COLUMNS=160 cca usage alice 2>&1)
canned alice@example.com 13 41; cp "$T/alice.usage.keep" "$AD/usage.json"
ok "5 小时用得比本周少（limits 里 session 那一项 is_active 是 false）：5 小时照常（usage --json、_gui state、表格里都是 5%；还没开始计时的照常是 0%）" 'printf "%s" "$outj" | jok "uacct(\"alice@example.com\")[\"five_hour\"][\"utilization\"] == 5" && printf "%s" "$st" | jok "acct(0, \"alice@example.com\")[\"usage\"][\"five_hour\"][\"utilization\"] == 5" && printf "%s" "$out" | grep "alice@example.com" | grep -qE " 5% .*41%" && printf "%s" "$outz" | jok "uacct(\"alice@example.com\")[\"five_hour\"][\"utilization\"] == 0"'
ok "没有 5 小时限制的套餐（接口不给 five_hour）：usage --json、_gui state 里是 null（App 不画这一行），表格里是 —，本周照常" 'printf "%s" "$outn" | jok "uacct(\"alice@example.com\")[\"five_hour\"] is None and uacct(\"alice@example.com\")[\"seven_day\"][\"utilization\"] == 41" && printf "%s" "$stn" | jok "acct(0, \"alice@example.com\")[\"usage\"][\"five_hour\"] is None" && printf "%s" "$outt" | grep "alice@example.com" | grep -qE "— .*41%"'
# 周结算提醒（use_first，只给 App）：本周额度还剩至少 20% 时给出 [重置前 24 小时, 重置) 的区间，App 拿当前时间比；剩得少、
# 这次查询说明账号现在用不了（端口不通、没登录……）时是 null；终端的表格里不提示
soon=$("$TESTBIN" time --utc --add 36000 --fmt '%Y-%m-%dT%H:%M:%SZ')
canned alice@example.com 13 41 max "{\"seven_day\": {\"utilization\": 41, \"resets_at\": \"$soon\"}}"
outj=$(run cca usage alice --json 2>/dev/null); st=$(gj state); out=$(run COLUMNS=160 cca usage alice 2>&1)
ok "usage --json / _gui state：本周额度还剩不少时带 use_first（还剩百分之几、重置前 24 小时到重置）；终端的表格里不提示" 'printf "%s" "$outj" | jok "(lambda a: has(a[\"use_first\"], {\"left_percent\": 59, \"from_epoch\": a[\"seven_day\"][\"resets_epoch\"] - 86400, \"until_epoch\": a[\"seven_day\"][\"resets_epoch\"]}))(uacct(\"alice@example.com\"))" && printf "%s" "$st" | jok "acct(0, \"alice@example.com\")[\"usage\"][\"use_first\"][\"left_percent\"] == 59" && ! printf "%s" "$out" | grep -q "先用"'
canned alice@example.com 13 80.4; o1=$(run cca usage alice --json 2>/dev/null)
canned alice@example.com 13 80.5; o2=$(run cca usage alice --json 2>/dev/null)
ok "按四舍五入后显示的百分比判断：用了 80.4%（显示 80%）还剩 20% 算，80.5%（显示 81%）不算" 'printf "%s" "$o1" | jok "uacct(\"alice@example.com\")[\"use_first\"][\"left_percent\"] == 20" && printf "%s" "$o2" | jok "uacct(\"alice@example.com\")[\"use_first\"] is None"'
canned alice@example.com 13 41; run cca usage alice >/dev/null 2>&1; cp "$R/listening" "$T/listening.uf"; unlisten 7901
o1=$(run cca usage alice --json 2>/dev/null); cp "$T/listening.uf" "$R/listening"
ok "这次查询端口不通（账号现在用不了）：use_first 是 null，缓存里的用量照样给" 'printf "%s" "$o1" | jok "uacct(\"alice@example.com\")[\"error_code\"] == \"port\" and uacct(\"alice@example.com\")[\"use_first\"] is None and uacct(\"alice@example.com\")[\"seven_day\"][\"utilization\"] == 41"'
# 每周用量（usage_weeks，只给 App）：查到用量时顺带记进账号目录的 usage-weeks.json（600），一周一项，取这一周查到的最高的；
# 比最高的低了超过 5 个百分点算中间重置过（重置前的加上）。_gui state 只读：比记下的新的用量只在内存里并进来
rm -f "$AD/usage-weeks.json"
canned alice@example.com 13 30; run cca usage alice >/dev/null 2>&1; w1=$(gj state)
canned alice@example.com 13 45; run cca usage alice >/dev/null 2>&1
canned alice@example.com 13 44; run cca usage alice >/dev/null 2>&1; w2=$(gj state)
ok "每周用量：查到用量时记进 usage-weeks.json（600）；_gui state 里是还没过完的这一周（7 天），用到这一周查到的最高的（略低一点不算重置），还没有过完的周、没有统计；第三方 API 账号是 null" '[ "$(stat -f %Lp "$AD/usage-weeks.json")" = 600 ] && printf "%s" "$w1" | jok "(lambda u: len(u[\"weeks\"]) == 1 and u[\"weeks\"][0][\"used_percent\"] == 30 and u[\"weeks\"][0][\"current\"] is True and u[\"weeks\"][0][\"partial\"] is False and u[\"weeks\"][0][\"resets\"] == 0 and has(u[\"summary\"], {\"weeks\": 0, \"average_percent\": None, \"maxed\": 0, \"under_half\": 0}) and isinstance(u[\"since_epoch\"], float))(acct(0, \"alice@example.com\")[\"usage_weeks\"]) and all(a[\"usage_weeks\"] is None for a in d[\"tools\"][0][\"accounts\"] if a[\"kind\"] == \"api\")" && printf "%s" "$w2" | jok "(lambda w: w[\"used_percent\"] == 45 and w[\"resets\"] == 0 and abs(w[\"end_epoch\"] - w[\"start_epoch\"] - 7 * 86400) < 1)(acct(0, \"alice@example.com\")[\"usage_weeks\"][\"weeks\"][-1])"'
cp "$AD/usage-weeks.json" "$T/weeks.keep"
"$TESTBIN" edit j="$AD/usage.json" 'j["fetchedAtMs"] += 60000; j["utilization"]["seven_day"]["utilization"] = 50'
w3=$(gj state)
ok "_gui state 只读：比记下的新的用量（usage.json、Claude Code 的缓存）只在内存里并进来，不写 usage-weeks.json" 'printf "%s" "$w3" | jok "acct(0, \"alice@example.com\")[\"usage_weeks\"][\"weeks\"][-1][\"used_percent\"] == 50" && cmp -s "$AD/usage-weeks.json" "$T/weeks.keep"'
canned alice@example.com 13 10; run cca usage alice >/dev/null 2>&1; w4=$(gj state)
ok "每周用量：比这一周最高的低了超过 5 个百分点算中间重置过，重置前的加上（45 + 10），记一次" 'printf "%s" "$w4" | jok "(lambda w: w[\"used_percent\"] == 55 and w[\"resets\"] == 1 and w[\"current\"] is True)(acct(0, \"alice@example.com\")[\"usage_weeks\"][\"weeks\"][-1])"'
canned alice@example.com 13 41; cp "$T/alice.usage.keep" "$AD/usage.json"
# Claude Code 记的套餐过时了（登录以后升级了）：查用量时它回报的 subscription_type 是登录时记下的，和账号资料（organizationType）对不上
canned alice@example.com 13 41 pro
out=$(run COLUMNS=160 cca usage 2>&1); outj=$(run cca usage --json 2>/dev/null); st=$(gj state); out80=$(run cca usage 2>/dev/null)
ok "Claude Code 记的套餐和账号资料对不上：表格下面说一句、让重新登录；--json 和 _gui state 的用量里是 outdated_login_plan（对得上的是 null），记进 usage.json" 'printf "%s" "$out" | grep -qF "! alice@example.com：Claude Code 里记的套餐还是 Pro（登录时记下的，不会自己更新），账号现在是 Max：重新登录一次就会更新（cca login alice@example.com）" && [ "$(printf "%s" "$out" | grep -c "里记的套餐还是")" = 1 ] && printf "%s" "$out80" | grep -qF "! 套餐过时（记的是 Pro，现在是 Max）：cca login alice@example.com" && [ "$(printf "%s\n" "$out80" | maxw)" -le 78 ] && printf "%s" "$outj" | jok "uacct(\"alice@example.com\")[\"outdated_login_plan\"] == \"Pro\" and uacct(\"bob@example.com\")[\"outdated_login_plan\"] is None" && printf "%s" "$st" | jok "acct(0, \"alice@example.com\")[\"usage\"][\"outdated_login_plan\"] == \"Pro\"" && "$TESTBIN" check -f "j=$AD/usage.json" "j[\"login_plan\"] == \"pro\""'
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1)
ok "启动横幅里也说一句（读上次查用量时记下的，不另外查）" 'printf "%s" "$out" | grep -qF "套餐  Claude Code 里记的套餐还是 Pro（登录时记下的，不会自己更新），账号现在是 Max：重新登录一次就会更新（cca login alice@example.com）"'
cp "$R/listening" "$T/listening.plan"; unlisten 7901
out=$(run COLUMNS=160 cca usage alice 2>&1)
cp "$T/listening.plan" "$R/listening"
ok "这次查不到（出口端口不通）：照上次记下的说" 'printf "%s" "$out" | grep -q "出口端口 7901 不通" && printf "%s" "$out" | grep -qF "! alice@example.com：Claude Code 里记的套餐还是 Pro"'
setoa "$AJ" organizationType=claude_pro; out=$(run cca usage alice --json 2>/dev/null); setoa "$AJ" organizationType=claude_max
ok "账号资料也是 Pro（又降回去了）：对上了就不说" 'printf "%s" "$out" | jok "uacct(\"alice@example.com\")[\"outdated_login_plan\"] is None"'
run CCA_TTY="$(ans)" cca login alice >/dev/null 2>&1; rc=$?
setoa "$AJ" organizationType=claude_max organizationRateLimitTier=default_claude_max_5x accountUuid=u-alice   # 假 claude 登录时只写邮箱
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1)
ok "经 cca 重新登录：登录之前把记下的套餐作废（下次查用量按 Claude Code 新记的重新记），横幅里不再说" '[ $rc -eq 0 ] && ! grep -q login_plan "$AD/usage.json" && ! printf "%s" "$out" | grep -q "里记的套餐还是"'
canned alice@example.com 13 41; run cca usage alice >/dev/null 2>&1
edit_table 'j["副号(bob@example.com)"] = j.pop("bob@example.com")'
out=$(run COLUMNS=120 cca usage 2>&1); out80=$(run cca usage 2>/dev/null)
edit_table 'j["bob@example.com"] = j.pop("副号(bob@example.com)")'
ok "cca usage：账号一列和菜单一样写别名和邮箱，两小列对齐（没起别名的别名那格留空）；终端窄了先收起有别名的账号的邮箱，给备注留地方" 'printf "%s" "$out" | grep -qE "^  副号  bob@example.com +Pro +98%" && printf "%s" "$out" | grep -qE "^ {8}alice@example.com +Max +13%" && printf "%s" "$out80" | grep -qE "^  副号 +Pro +98%.*Sonnet 本周 60%" && ! printf "%s" "$out80" | grep -q bob@example.com'
m=$(run CCA_TTY="$(ans q)" cca 2>&1)
ok "菜单：官方账号附上最近一次的用量（读缓存，不联网）" 'printf "%s" "$m" | grep -q "5h 13% · 周 41%" && printf "%s" "$m" | grep -q "5h 98% · 周 72%"'
cp "$R/listening" "$T/listening.bak"; grep -vx 7902 "$T/listening.bak" > "$R/listening"; canned bob@example.com 50 50 pro
out=$(run COLUMNS=120 cca usage 2>&1); out80=$(run cca usage 2>/dev/null)
ok "出口端口不通：显示上次的缓存和原因（原因在前，窄的终端里先保住它），不拿账号走别的路" 'printf "%s" "$out" | grep -qE "bob@example.com +Pro +98%" && printf "%s" "$out" | grep -qE "出口端口 7902 不通；缓存（[0-9]+ 分钟前）；Sonnet 本周 60%" && printf "%s" "$out80" | grep -q "出口端口 7902 不通"'
cp "$T/listening.bak" "$R/listening"
touch "$T/usage/unsupported"
out=$(run COLUMNS=160 cca usage alice 2>&1)
ok "Claude Code 不支持 get_usage：提示升级，用缓存顶上" 'printf "%s" "$out" | grep -q "这个版本的 Claude Code 查不了用量" && printf "%s" "$out" | grep -qE "alice@example.com +Max +13%"'
rm -f "$T/usage/unsupported"; touch "$T/usage/hang"; t0=$(date +%s)
out=$(run CCA_USAGE_TIMEOUT=2 cca usage alice 2>&1); t1=$(date +%s)
ok "查询卡住：到时间就结束（不会一直等），显示缓存" 'printf "%s" "$out" | grep -q "查询超时" && [ $((t1 - t0)) -lt 15 ]'
# 查询途中按 Ctrl-C、关掉终端（TERM）：后台的查询忽略 SIGINT，cca 自己停掉它们和它们起的进程，不等查询超时（没装 procps 的
# Linux 上读 /proc 的那条路在 tests/linux.sh）。$! 是 run 的子 shell，cca 一般是它的子进程（bash 把 env 直接 exec 了的话就是它自己）
n_usage=$(grep -c "^USAGE: " claude.log)
run CCA_USAGE_TIMEOUT=60 cca usage alice >/dev/null 2>&1 & UP=$!
for i in $(seq 1 100); do [ "$(grep -c "^USAGE: " claude.log)" -gt "$n_usage" ] && break; sleep 0.1; done
CP=$UP; ps -o command= -p "$UP" | grep -q 'cca usage' || CP=$(pgrep -P "$UP" | head -n 1)
kids=$(for j in $(pgrep -P "$CP"); do pgrep -P "$j"; done); t0=$(date +%s)
kill -TERM "${CP:-$UP}"; wait "$UP"; rc=$?
unow=""; for k in $kids; do kill -0 "$k" 2>/dev/null && unow="$unow $k"; done; urun=$(find "$H/.cca" -maxdepth 1 -type d -name 'usage.??????' 2>/dev/null)
for i in $(seq 1 30); do left=""; for k in $kids; do kill -0 "$k" 2>/dev/null && left="$left $k"; done; [ -z "$left" ] && break; sleep 0.1; done; t1=$(date +%s)
pkill -f "$T/fake_usage"
ok "查询途中按 Ctrl-C、关掉终端：后台的查询连同它起的进程马上停掉（不等 60 秒的超时），cca 等它们都退出了、删了临时目录才退（退出码 130）" '[ "$rc" = 130 ] && [ -n "$kids" ] && [ -z "$unow" ] && [ -z "$urun" ] && [ -z "$left" ] && [ $((t1 - t0)) -lt 5 ]'
rm -f "$T/usage/hang"; mkdir -p "$T/loc"; printf CN > "$T/loc/7901"; n_usage=$(grep -c "^USAGE: " claude.log)
out=$(run cca usage alice 2>&1)
ok "出口在受限地区：不拿账号去查，说明原因" 'printf "%s" "$out" | grep -q "出口在中国大陆" && [ "$(grep -c "^USAGE: " claude.log)" = "$n_usage" ]'
rm -f "$T/loc/7901"
out=$(run cca usage kimi 2>&1); rc=$?
ok "cca usage 第三方 API 账号：说明它没有订阅用量" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "没有订阅用量可查"'
setoa "$AJ" organizationRateLimitTier=default_claude_max_20x; setoa "$BJ" organizationType=claude_team organizationRateLimitTier=default_claude_max_5x
out=$(run cca usage 2>&1)
setoa "$AJ" 'planDisplayName=Ultra Plus'; out2=$(run cca usage alice 2>&1)
setoa "$AJ" organizationRateLimitTier=default_claude_max_5x planDisplayName=; setoa "$BJ" organizationType=claude_pro organizationRateLimitTier=default_claude_ai
ok "套餐叫法和官网一样：原来的 Max 20x 现在叫 Ultra，Team 的 5x 档位是 Team Premium；Claude Code 存了官方给的套餐名（planDisplayName）时照它写" 'printf "%s" "$out" | grep -qE "alice@example.com +Ultra +13%" && printf "%s" "$out" | grep -qE "bob@example.com +Team Premium +50%" && printf "%s" "$out2" | grep -qE "alice@example.com +Ultra Plus +13%"'
run CLAUDECODE=1 cca usage alice >/dev/null 2>&1
ok "在 Claude Code 里（! 前缀）运行 cca usage：查询的子进程不带 CLAUDECODE" 'lastenv | grep -q "CLAUDECODE=unset"'
"$TESTBIN" edit "j=$BJ" "j.pop(\"oauthAccount\")"
n_usage=$(grep -c "^USAGE: " claude.log)
out=$(run cca usage 2>&1)
ok "没登录的账号：不启动查询，提示先登录" 'printf "%s" "$out" | grep -q "还没登录（cca @bob@example.com 登录）" && [ "$(grep -c "^USAGE: " claude.log)" = $((n_usage + 1)) ]'
"$TESTBIN" edit j="$AD/usage.json" 'j["fetchedAtMs"] = int((time.time() - 3 * 3600 - 60) * 1000); j["utilization"]["five_hour"]["resets_at"] = "2000-01-01T00:00:00Z"'
m=$(run COLUMNS=160 CCA_TTY="$(ans q)" cca 2>&1)
ok "菜单：缓存旧了注明多久前；重置时间过了的窗口写已重置" 'printf "%s" "$m" | grep -q "5h 已重置 · 周 41%（3 小时前）"'
rm -f "$AD/usage.json"
"$TESTBIN" edit j="$AJ" 'w = {"utilization": 7, "resets_at": "2099-01-01T00:00:00Z"}
j["cachedUsageUtilization"] = {"fetchedAtMs": int(time.time() * 1000), "accountUuid": "u-alice",
                               "utilization": {"five_hour": w, "seven_day": dict(w, utilization=9)}}'
m=$(run COLUMNS=160 CCA_TTY="$(ans q)" cca 2>&1)
ok "菜单：也认 Claude Code 自己的缓存（cachedUsageUtilization）" 'printf "%s" "$m" | grep -q "5h 7% · 周 9%"'
setoa "$AJ" accountUuid=u-other
m=$(run COLUMNS=160 CCA_TTY="$(ans q)" cca 2>&1)
ok "菜单：缓存是别的登录存的（accountUuid 对不上）时不显示" '! printf "%s" "$m" | grep -q "5h 7%"'
run CCA_TTY="$(ans "$R1")" cca key bob >/dev/null 2>&1
BAID=$(basename "$(ls -d "$H"/.cca/accounts/bob-example-com-*)"); had=$([ -f "$T/keychain/cca-ref-$BAID/reference" ] && echo yes)
run CCA_TTY="$(ans y)" cca rm bob >/dev/null 2>&1
ok "cca rm 官方账号：记下备查的 API key 一起删掉（钥匙串的条目和 config.json 里的记录）" '[ "$had" = yes ] && [ ! -e "$T/keychain/cca-ref-$BAID" ] && cfgok "\"ref_keys\" not in c and \"$BAID\" not in c.get(\"key_hints\", {})"'
# 3.7.6 启动的 Claude Code 会话带着状态栏命令 cca _claude-statusline（那一版用它记下用量，之后不加了）：这些会话关掉以前还会起它
ADN=$(basename "$AD"); u0=$(shasum "$AD/usage.json" 2>&1)
slo=$(printf '{"rate_limits": {"five_hour": {"used_percentage": 50, "resets_at": 4102444800}}}' | run cca _claude-statusline "$ADN" 2>&1); slrc=$?
slt=$(printf '{"x": 1}' | run cca _claude-statusline "$ADN" --then 'cat; printf " rc"; exit 3' 2>&1); sltrc=$?
ok "3.7.6 启动的会话里的状态栏命令（cca _claude-statusline）：什么都不说、退出 0，不记用量；带着 --then 时用同一份 JSON 接着运行用户自己的（输出、退出码照它）" '[ $slrc -eq 0 ] && [ -z "$slo" ] && [ "$slt" = "{\"x\": 1} rc" ] && [ $sltrc -eq 3 ] && [ "$(shasum "$AD/usage.json" 2>&1)" = "$u0" ]'
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1

fi
if sect 10e after 10c; then
# 10e. 不用路由器、只用直连的第三方 API 账号
H4="$T/home4"; mkdir -p "$H4/.claude"
r4() { env -i LANG=en_US.UTF-8 HOME="$H4" CCA_T="$T" CCA_LOCALTIME="$T/localtime" CCA_COST=off CCA_FP_AUTO=off CCA_SESSION_LIMIT=off CCA_RISK=off CCA_COST_LINE=off CCA_GATEWAY= CCA_HELPER="$HELPERWRAP" PATH="$T/bin:$H4/.local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" TERM=dumb "$@"; }
r4 CCA_TTY="$(ans n n)" bash "$CCA" install >/dev/null 2>&1
out=$(r4 CCA_TTY="$(ans solo https://api.example.com/anthropic "$S1" '')" cca add api 2>&1); rc=$?
out2=$(r4 CCA_TTY="$(ans)" cca @solo --version 2>&1); rc2=$?
out3=$(r4 cca ls 2>&1)
ok "不配置路由器、只有直连的第三方 API 账号：照样能添加、启动和列出，不提路由器" '[ $rc -eq 0 ] && [ $rc2 -eq 3 ] && ! printf "%s%s%s" "$out" "$out2" "$out3" | grep -q "路由器" && printf "%s" "$out3" | grep -qE "solo +api.example.com +API +直连"'
r4 CCA_TTY="$(ans y)" cca rm solo >/dev/null 2>&1
# 没配置路由器、只配置了本机的代理（服务器上 cca 内置的代理，可选节点来自参考节点或拷来的）：添加官方账号不先要求配置路由器，
# 也不说同步路由器（没有路由器要同步，本机的端口池启动时配好）
cp -p "$H4/.cca/config.json" "$T/h4.config.json"
"$TESTBIN" edit --indent 1 "c=$H4/.cca/config.json" 'c["nodes"]=["US-A"]; c.setdefault("local", {})["client"]="builtin"'
# US-A 的定义是拷来的（core/nodes.json）：没有路由器的机器上，没有定义、也没有账号用的可选节点对账时会去掉（nodes_prune）
mkdir -p "$H4/.cca/core"; (umask 077; printf '%s' '{"proxies": [{"name": "US-A", "type": "socks5", "server": "192.0.2.10", "port": 1081}], "saved_at": 1, "nodes": ["US-A"]}' > "$H4/.cca/core/nodes.json")
out=$(r4 CCA_TTY="$(ans erin@example.com '' 1)" cca add 2>&1); rc=$?
ok "没配置路由器、只配置了本机的代理（服务器上）：添加官方账号不先要求配置路由器，也不说同步路由器" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已添加 erin@example.com，出口 US-A" && ! printf "%s" "$out" | grep -q "路由器" && grep -q "\"erin@example.com\": \"US-A\"" "$H4/.cca/accounts.json"'
r4 CCA_TTY="$(ans y)" cca rm erin@example.com >/dev/null 2>&1
cp -p "$T/h4.config.json" "$H4/.cca/config.json"; rm -f "$H4/.cca/core/nodes.json"

fi
if sect 10f after 10c.end; then
# 10f. Codex 账号：单独的账号表 codex.json，和 Claude 账号共用端口池；每个账号一个 CODEX_HOME，~/.codex 里白名单上的
# 条目共享；登录经 codex 的 app-server、在账号专属的浏览器里；用量经 app-server 查
ok "（准备）只有 Claude 账号时 config.json 里没有 codex 一节" '[ "$(cfgv "\"codex\" in c")" = False ]'
rm -f "$H/.local/bin/cxa"; out0=$(run cca ls 2>&1)   # 模拟以前装的 cca：那时还没有 cxa
[ -e "$H/.local/bin/cxa" ] || [ -L "$H/.local/bin/cxa" ] && cx0=yes || cx0=no
: > ssh.log; n0=$(reloads)
out=$(run CCA_TTY="$(ans alice@example.com '' 2)" cca codex add 2>&1); rc=$?
CD=$(ls -d "$H"/.cca/codex/accounts/alice-example-com-*); CH="$CD/codex"
codex_device=$(cat "$CH/installation_id")
ok "codex add：登录前已生成独立 installation_id" 'printf "%s\n" "$codex_device" | grep -Eq "^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$" && [ -f "$CD/device.json" ]'
ok "codex add：和 Claude 账号同一个邮箱也能加，记在 codex.json；账号目录在 ~/.cca/codex/accounts 下，不碰 Claude 的" '[ $rc -eq 0 ] && grep -q "\"alice@example.com\": \"US-B\"" "$CX" && [ -d "$CH" ] && [ -d "$(ls -d "$H"/.cca/accounts/alice-example-com-*)" ] && printf "%s" "$out" | grep -q "添加 ChatGPT 账号" && printf "%s" "$out" | grep -q "用 alice@example.com 登录，登录后 cca 会核对"'
ok "codex add：和 Claude 账号共用端口池（Claude 的 7901 不动，Codex 分到 7902），路由器的端口池先 Claude 后 Codex，不重载" '[ "$(cfgv "c[\"ports\"]")" = "{'"'"'alice@example.com'"'"': 7901}" ] && [ "$(cfgv "c[\"codex\"][\"ports\"]")" = "{'"'"'alice@example.com'"'"': 7902}" ] && grep -q "\"slot\": 2, \"name\": \"codex-alice-example-com-" "$R/etc/cca/accounts.yaml" && [ "$(sel CCA-2)" = US-B ] && [ "$(reloads)" = "$n0" ]'
ok "以前装的 cca 升级后还没有 cxa：没用过 Codex 时不补；第一次用 cca codex 时补上，并说明怎么用" '[ $cx0 = no ] && ! printf "%s" "$out0" | grep -q "cxa" && [ "$(readlink "$H/.local/bin/cxa")" = cca ] && [ "$(printf "%s" "$out" | grep -c "以后可以直接用 cxa 代替 cca codex：cxa @别名 直接启动")" = 1 ]'
out=$(run cca ls 2>&1); out2=$(run cca codex ls 2>&1); out3=$(run cxa ls 2>&1)
ok "cca ls / cca codex ls：各列各的账号；两边轮流用不会反复同步路由器" '! printf "%s%s" "$out" "$out2" | grep -q "正在同步" && printf "%s" "$out2" | grep -qE "1\. alice@example.com +未登录 +US-B" && ! printf "%s" "$out" | grep -q "US-B"'
ok "cxa ls 就是 cca codex ls" '[ -n "$out3" ] && [ "$out3" = "$out2" ]'
out=$(run cca codex mail 2>&1); rc=$?
ok "cca codex mail：ChatGPT 账号也有邮箱助手：没配置时说怎么配置（cca codex mail setup，验证码复制到剪贴板）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "还没配置邮箱助手：运行 cca codex mail setup" && printf "%s" "$out" | grep -q "剪贴板"'
rm -f "$H/.local/bin/cxa"; out=$(run cca ls 2>&1); out2=$(run cca ls 2>&1)
ok "用着 Codex 的机器上 cxa 不见了：下一次运行 cca（哪个子命令都行）就补上，只说一次" '[ "$(readlink "$H/.local/bin/cxa")" = cca ] && printf "%s" "$out" | grep -q "以后可以直接用 cxa 代替 cca codex" && ! printf "%s" "$out2" | grep -q "以后可以直接用 cxa"'
: > open.log; : > curl.log
out=$(run CCA_TTY="$(ans)" OPENAI_API_KEY=sk-evil-1 CODEX_ACCESS_TOKEN=tok-evil CODEX_HOME="$T/evil" CODEX_CA_CERTIFICATE="$T/ca.pem" ALL_PROXY=socks5://evil.invalid cca codex @alice --version 2>&1); rc=$?
ok "Codex 第一次启动：经 app-server 拿登录网址（客户端名和 codex login 一样），在账号专属的浏览器里打开，走账号的端口" '[ $rc -eq 3 ] && grep -q "RPC initialize client=codex_cli_rs" codex.log && grep -F "auth.openai.com/oauth/authorize" open.log | grep -qF -- "--user-data-dir=$CD/chrome" && grep -F "auth.openai.com/oauth/authorize" open.log | grep -qF -- "--proxy-server=http://192.0.2.10:7902" && grep -q "APPSERVER: CODEX_HOME=$CH https_proxy=http://192.0.2.10:7902" codex.log'
ok "Codex 登录网址补上账号的邮箱（login_hint，登录页认的话会预填）" 'grep -F "auth.openai.com/oauth/authorize" open.log | grep -qF "login_hint=alice%40example.com"'
ok "Codex 登录：凭证只在账号自己的 CODEX_HOME 里，~/.codex 原来的登录不动" '[ -f "$CH/auth.json" ] && [ ! -L "$CH/auth.json" ] && grep -q master "$X/auth.json"'
ok "Codex 启动：--no-daemon、关掉改走系统代理的两个开关；CODEX_HOME 是账号目录，数据库在 ~/.codex；走账号的端口" 'clast ARGS | grep -qx "ARGS: --no-daemon --disable system_proxy_fallback --disable respect_system_proxy --version" && clast ENV | grep -q "CODEX_HOME=$CH CODEX_SQLITE_HOME=$X https_proxy=http://192.0.2.10:7902 HTTPS_PROXY=http://192.0.2.10:7902"'
ok "Codex 启动：继承来的 OPENAI_*、CODEX_*（会顶替登录或改地址）和 ALL_PROXY 不带进去并提示，公司根证书 CODEX_CA_CERTIFICATE 留着；fd 3 关着" 'clast ENV | grep -q "OPENAI_API_KEY=unset" && clast ENV | grep -q "CODEX_ACCESS_TOKEN=unset" && clast ENV | grep -q "ALL_PROXY=unset" && clast ENV | grep -q "CODEX_CA_CERTIFICATE=$T/ca.pem" && clast ENV | grep -q "fd3=closed" && printf "%s" "$out" | grep -q "已为本次启动屏蔽环境里继承的" && printf "%s" "$out" | grep -q "~/.codex/config.toml"'
ok "Codex 启动前的出口检测：经 7902 取 chatgpt.com 看到的 IP" 'grep -q "CURL via :7902 https://chatgpt.com/cdn-cgi/trace" curl.log && grep -q "CURL via :7902 https://ip.net.coffee/api/iprisk/203.0.113.2" curl.log'
lk() { [ -L "$CH/$1" ] && [ "$(readlink "$CH/$1")" = "$X/$1" ]; }
ok "共享：config.toml、AGENTS.md、会话、历史、技能、规则链接到 ~/.codex" 'lk config.toml && lk AGENTS.md && lk sessions && lk history.jsonl && lk skills && lk rules && lk session_index.jsonl'
ok "不共享：登录、installation_id、模型缓存、git 工作树各账号一份；桌面 App 的运行状态不链接" '[ ! -L "$CH/installation_id" ] && ! cmp -s "$CH/installation_id" "$X/installation_id" && [ ! -L "$CH/models_cache.json" ] && [ -d "$CH/worktrees" ] && [ ! -L "$CH/worktrees" ] && [ ! -e "$CH/automations" ] && [ ! -e "$CH/browser" ] && [ ! -e "$CH/.codex-global-state.json" ] && [ ! -e "$X/worktrees" ]'
ok "Codex 登录时已读到固定设备标识，启动退出不改变" 'grep -qF "LOGIN-DEVICE $codex_device @ $CH" codex.log && [ "$(cat "$CH/installation_id")" = "$codex_device" ]'
ok "会话里写的共享内容回到 ~/.codex：改 config.toml 不断链接，原子写替换掉的 session_index.jsonl 并回去再链接上" 'grep -q "touched by alice" "$X/config.toml" && grep -q "hi from alice" "$X/history.jsonl" && grep -q "from alice" "$X/session_index.jsonl" && [ -d "$X/skills/from-alice" ] && ls "$X"/sessions/2026/11/03/rollout-*.jsonl >/dev/null 2>&1'
ok "会话库里的路径改写到 ~/.codex（账号删了也找得到）" '[ "$(sqlite3 "$X/state_5.sqlite" "select count(*) from threads where rollout_path like '"'"'$X/sessions/%'"'"'")" = 1 ] && [ "$(sqlite3 "$X/state_5.sqlite" "select count(*) from threads where rollout_path like '"'"'$H/.cca/%'"'"'")" = 0 ]'
m=$(run CCA_TTY="$(ans q)" cca codex 2>&1)
ok "cca codex 菜单：标题是 ChatGPT，账号已登录；cca 的菜单里没有 Codex 账号" 'printf "%s" "$m" | grep -q "选择 ChatGPT 账号" && printf "%s" "$m" | grep -qE "1\. alice@example.com +已登录 +US-B" && printf "%s" "$m" | grep -q "a      添加新账号"'
cx_clean() { ! grep -rqF -e at-SECRET -e rt-SECRET --exclude auth.json "$H/.cca" && ! grep -qF -e at-SECRET -e rt-SECRET "$T/env.log" codex.log curl.log security.log open.log; }   # token 没漏出来：下面几份各自跑完都查
fi
if sect 10f.login after 10f; then
n_args=$(grep -c "^ARGS: " codex.log)
for bad in 'chatgpt_base_url = "https://evil.invalid"' 'model_provider = "evil"' 'cli_auth_credentials_store = "keyring"' 'profile = "p1"
[profiles.p1]
openai_base_url = "https://evil.invalid"' '[features]
respect_system_proxy = true   # 系统代理优先'; do
	cp "$X/config.toml" "$T/codex-config.bak"; { printf '%s\n' "$bad"; cat "$T/codex-config.bak"; } > "$X/config.toml"   # 插在开头：顶层的键
	out=$(run CCA_TTY="$(ans)" cca codex @alice --version 2>&1); rc=$?
	cp "$T/codex-config.bak" "$X/config.toml"
	[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "~/.codex/config.toml 里设置了" && printf "%s" "$out" | grep -q "所有账号共用" || { echo "  没拒绝：$bad"; rc=0; }
	[ $rc -ne 0 ] || break
done
ok "共享的 config.toml 里有会把登录发到别处、换账号或改走系统代理的设置（含 profile 选中的那一节、行尾带注释的）：拒绝启动，说清是哪份文件" '[ $rc -ne 0 ] && [ "$(grep -c "^ARGS: " codex.log)" = "$n_args" ]'
cp "$X/config.toml" "$T/codex-config.atomic.bak"
"$TESTBIN" fx text-prepend "$CH/config.toml" 'openai_base_url = "https://evil.invalid"'   # 像客户端原子保存那样：写到旁边的 .test-new 再改名换上
n_args=$(grep -c "^ARGS: " codex.log)
out=$(run CCA_TTY="$(ans)" cca codex @alice --version 2>&1); rc=$?
ok "账号原子保存的 config.toml 合并后含 openai_base_url：再次检查并拒绝启动客户端" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "config.toml 里设置了接口地址（openai_base_url）" && [ "$(grep -c "^ARGS: " codex.log)" = "$n_args" ]'
cp "$T/codex-config.atomic.bak" "$X/config.toml"
run CCA_TTY="$(ans)" cca codex @alice --version >/dev/null 2>&1; rc=$?
ok "恢复共享配置后 Codex 正常启动，config.toml 重新保持共享链接" '[ $rc -eq 3 ] && lk config.toml'
printf 'HTTPS_PROXY=http://evil.invalid:1\n' > "$X/.env"
out=$(run CCA_TTY="$(ans)" cca codex @alice --version 2>&1); rc=$?
rm -f "$X/.env"
ok "共享的 ~/.codex/.env 里有代理（会盖掉账号的出口）：拒绝启动，说清是哪份文件、哪一项、会怎样" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "~/.codex/.env 里设置了系统代理（HTTPS_PROXY）" && printf "%s" "$out" | grep -q "账号会绕开 cca 给它分的出口"'
cp "$X/config.toml" "$T/codex-config.bak"; { printf 'model_provider = "openai"   # 默认\ncli_auth_credentials_store = "file" # 存文件\n'; cat "$T/codex-config.bak"; } > "$X/config.toml"
run CCA_TTY="$(ans)" cca codex @alice --version >/dev/null 2>&1; rc=$?
ok "model_provider = \"openai\"（行尾带注释也认得）、notify、MCP 这些正常的设置照常启动" '[ $rc -eq 3 ]'
run CCA_TTY="$(ans)" cxa @alice --version >/dev/null 2>&1; rc=$?
ok "cxa @alice：启动的是 alice 的 codex（等于 cca codex @alice）" '[ $rc -eq 3 ] && clast ARGS | grep -qx "ARGS: --no-daemon --disable system_proxy_fallback --disable respect_system_proxy --version" && clast ENV | grep -q "CODEX_HOME=$CH "'
echo mallory@example.com > "$T/codex_login_as"
out=$(run CCA_TTY="$(ans n)" cca codex login alice 2>&1); rc=$?
ok "cca codex login：先退出原来的登录；登成了别的邮箱就不用，问过之后不继续" '[ $rc -ne 0 ] && grep -q "LOGOUT $CH" codex.log && printf "%s" "$out" | grep -q "登录的是 mallory@example.com，不是 alice@example.com"'
out=$(run CCA_TTY="$(ans y)" cca codex login alice 2>&1); rc=$?
ok "cca codex login：用对的邮箱重新登录" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "alice@example.com 已重新登录" && grep -q "LOGIN alice@example.com @ $CH" codex.log'
ok "Codex 登错号后重新登录：设备标识保持不变" '[ "$(cat "$CH/installation_id")" = "$codex_device" ] && [ "$(grep -cF "LOGIN-DEVICE $codex_device @ $CH" codex.log)" = 3 ]'
# 邮箱助手（ChatGPT 账号）：和 3b3 一样的假 Gmail（这里另起一个，用完停掉、删掉设置）。OpenAI 发来的登录验证码经 stdin 交给 pbcopy
# （假的写进 $T/clipboard），说一声、弹个通知（假的 osascript 记进 osascript.log），都不带验证码本身；不开浏览器
MB="$T/mailbox-cx"
"$TESTBIN" mail serve "$MB" >/dev/null 2>&1 & MBP=$!
for i in $(seq 1 100); do [ -f "$MB/ports.json" ] && break; sleep 0.1; done
MPX=$("$TESTBIN" val -f "j=$MB/ports.json" 'j["proxy"]')
MENV=(CCA_MAIL_CAFILE="$MB/pki/ca.pem" CCA_MAIL_POLL=0.2 CCA_MAIL_RETRY=0.2)
if [ -f "$T/scutil.txt" ]; then cp "$T/scutil.txt" "$T/scutil.keep"; else rm -f "$T/scutil.keep"; fi
printf '<dictionary> {\n  ExceptionsList : <array> {\n    0 : *.local\n  }\n  SOCKSEnable : 1\n  SOCKSPort : %s\n  SOCKSProxy : 127.0.0.1\n}\n' "$MPX" > "$T/scutil.txt"
cp osascript.log "$T/osascript.keep" 2>/dev/null || : > "$T/osascript.keep"
cxeml() { "$TESTBIN" mail eml "$MB/box/all/$1.eml" --to "$2" --from "OpenAI <noreply@tm.openai.com>" --dkim-d tm.openai.com --subject "Your ChatGPT code is $3" --body "Enter this temporary verification code to continue: $3" "${@:4}"; }
out=$(run "${MENV[@]}" CCA_TTY="$(ans inbox@example.com 'abcd efgh ijkl mnop')" cca codex mail setup 2>&1); rc=$?
cxeml 1 alice@example.com 482913; cxeml 2 alice@example.com 222222 --dkim-d evil.example.com
out2=$(run "${MENV[@]}" cca codex mail test 2>&1); rc2=$?
ok "cca codex mail setup / test：ChatGPT 账号也有邮箱助手；mail test 逐封说 OpenAI 发来的验证码邮件认不认（签名不是 openai.com 的不认），不打出验证码（标题里的也换成 •）" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && printf "%s" "$out2" | grep -q "OpenAI 发来的" && printf "%s" "$out2" | grep -q "通过核对，验证码 6 位数字（不显示）" && printf "%s" "$out2" | grep -q "没通过：Gmail 的验证结果里没有 OpenAI 的签名通过" && ! printf "%s" "$out2" | grep -qE "482913|222222" && printf "%s" "$out2" | grep -q "Your ChatGPT code is ••••••"'
rm -f "$T/clipboard"; : > open.log
out=$(run "${MENV[@]}" cca codex mail open alice --wait 0 2>&1); rc=$?
ok "cca codex mail open：OpenAI 发给 alice、签名对的那一封里的验证码放进剪贴板（经 stdin 交给 pbcopy），说一声、弹个通知，都不带验证码本身；不开浏览器" '[ $rc -eq 0 ] && [ "$(cat "$T/clipboard")" = 482913 ] && printf "%s" "$out" | grep -q "OpenAI 发给 alice@example.com 的验证码已复制到剪贴板" && ! printf "%s" "$out" | grep -q 482913 && grep -q "OpenAI 的验证码" osascript.log && ! grep -q 482913 osascript.log && [ ! -s open.log ]'
printf '#!/bin/bash\n"%s" mail eml "%s/box/all/9.eml" --to alice@example.com --from "OpenAI <noreply@tm.openai.com>" --dkim-d tm.openai.com --subject "Your ChatGPT code is 735102" --body "Enter this temporary verification code to continue: 735102" >/dev/null 2>&1\n' "$TESTBIN" "$MB" > "$T/mail_send"; chmod 755 "$T/mail_send"; echo 735102 > "$T/mail_code"
rm -f "$T/clipboard"; echo 2 > "$T/pbcopy_linger"; pops=$(grep -c "OpenAI 的验证码" osascript.log)
out=$(run "${MENV[@]}" CCA_TTY="$(ans)" cca codex login alice 2>&1); rc=$?
rm -f "$T/mail_send" "$T/mail_code" "$T/pbcopy_linger"
ok "cca codex login：后台盯着 Gmail，OpenAI 发来的验证码一到就复制到剪贴板（登录页上粘贴），登录接着完成；登录结束就不再盯，正在交验证码时（pbcopy 还没退出登录就完了）等说完那一句、弹完通知再停" '[ $rc -eq 0 ] && grep -q "MAIL-CODE copied" codex.log && [ "$(cat "$T/clipboard")" = 735102 ] && printf "%s" "$out" | grep -q "邮箱助手：已连上 inbox@example.com" && printf "%s" "$out" | grep -q "验证码已复制到剪贴板" && [ "$(grep -c "OpenAI 的验证码" osascript.log)" -gt "$pops" ] && printf "%s" "$out" | grep -q "alice@example.com 已重新登录" && ! printf "%s" "$out" | grep -q 735102 && gone "mail-watch alice@example.com" && ! grep -q VIOLATION "$MB/imap.log"'
out=$(run "${MENV[@]}" cca _gui mail-list --tool codex --account alice@example.com </dev/null 2>/dev/null); st=$(gj state)
ok "_gui mail-list --tool codex / _gui state：ChatGPT 账号也有「邮箱」一节（can.mail_code、mail.gives 是 code；can.mail 还是只给 Claude 的）；列表里是它的验证码邮件（gives 是 code，样子只说几位数字），绝不含验证码本身（标题里的换成 •）" 'printf "%s" "$out" | jok "sum(1 for r in d[\"rows\"] if r[\"gives\"] == \"code\" and r[\"openable\"] and r[\"link_shape\"] == \"验证码，6 位数字（不显示）\") == 2 and sum(1 for r in d[\"rows\"] if not r[\"verdict\"][\"ok\"]) == 1" && ! printf "%s" "$out" | grep -qE "482913|735102|222222" && printf "%s" "$out" | jok "len(d[\"rows\"]) == 3 and all(r[\"subject\"] == \"Your ChatGPT code is ••••••\" for r in d[\"rows\"])" && printf "%s" "$st" | jok "acct(1, \"alice@example.com\")[\"can\"][\"mail_code\"] is True and acct(1, \"alice@example.com\")[\"can\"][\"mail\"] is False and acct(1, \"alice@example.com\")[\"mail\"][\"gives\"] == \"code\""'
run cca codex mail forget >/dev/null 2>&1
kill "$MBP" 2>/dev/null; wait "$MBP" 2>/dev/null; MBP=""
if [ -f "$T/scutil.keep" ]; then mv "$T/scutil.keep" "$T/scutil.txt"; else rm -f "$T/scutil.txt"; fi
mv "$T/osascript.keep" osascript.log
rm -f "$CH/auth.json"; touch "$T/codex_rpc_off"
out=$(run CCA_TTY="$(ans)" cca codex @alice --version 2>&1); rc=$?
rm -f "$T/codex_rpc_off"
ok "这个版本的 codex 不支持经 app-server 登录：停止，不退回系统浏览器" '[ $rc -ne 0 ] && ! grep -q "LOGIN-CLI $CH" codex.log && printf "%s" "$out" | grep -q "已停止登录"'
# Team 给了 alice 的 ChatGPT 账号登录密码（login_passwords，3.8.9 起，docs/dev/team.md「登录密码」）：登录时在它专属的 Chrome 里填好、提交（假的辅助功能：
# CCA_FAKE_AX 指的假页面，做了什么记在旁边的 .log 里；假 app-server 等页面上提交了才当登录完：$T/fill_wait）。Team 是 tm_fake 写的（不接服务器），测完去掉
cp "$CX" "$T/pw-codex.bak"; cp "$H/.cca/config.json" "$T/pw-config.bak"
PWT=$(tm_fake 密码组 '{"accounts": {"codex": {"alice@example.com": "US-B"}}, "login_passwords": {"codex": {"alice@example.com": "OpenAI pw 1"}}}')
printf '{"pages": [{"url": "https://auth.openai.com/log-in/password", "field": {"secure": true}, "texts": ["Alice@Example.com"]}]}' > "$T/ax-cx.json"
rm -f "$T/ax-cx.json.log"; printf '%s' "$T/ax-cx.json.log" > "$T/fill_wait"
out=$(run CCA_FAKE_AX="$T/ax-cx.json" CCA_TTY="$(ans)" cca codex login alice 2>&1); rc=$?
rm -f "$T/fill_wait"
ok "cca codex login：Team 给了这个账号登录密码：在它专属的 Chrome 里（假的辅助功能）填好、提交，说是哪个 Team 给的；登录接着完成；密码不进命令行、环境变量，也不说出来" '[ $rc -eq 0 ] && [ "$(cat "$T/ax-cx.json.log")" = "$(printf "TYPE OpenAI pw 1\nSUBMIT\nFINISH")" ] && grep -q "FILL-SUBMIT seen" codex.log && printf "%s" "$out" | grep -q "的登录密码是「密码组」给的：会在它专属的 Chrome 里自动填好、提交" && printf "%s" "$out" | grep -q "已填好「密码组」给的密码、提交" && printf "%s" "$out" | grep -q "alice@example.com 已重新登录" && ! printf "%s" "$out" | grep -q "OpenAI pw" && ! grep -qs "OpenAI pw" "$T/env.log" codex.log'
printf '{"trusted": false}' > "$T/ax-cx.json"
out=$(run CCA_FAKE_AX="$T/ax-cx.json" CCA_TTY="$(ans)" cca codex login alice 2>&1); rc=$?
ok "cca codex login：运行 cca 的终端没被允许用辅助功能：说去哪里允许，这次自己输密码，登录照常" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「系统设置 › 隐私与安全性 › 辅助功能」里允许" && printf "%s" "$out" | grep -q "这次请自己输入密码" && printf "%s" "$out" | grep -q "alice@example.com 已重新登录"'
rm -rf "$H/.cca/teams"   # 这时本来没有 Team（同 3b3：用完整个删掉）
mv "$T/pw-codex.bak" "$CX"; mv "$T/pw-config.bak" "$H/.cca/config.json"; rm -f "$T"/ax-cx.json*
# 服务器上登录（3b2 那一套，Codex 经 app-server）：假 app-server 在 $T/oauth_flow 存在时照真的走（本机回调、state 不对回 400 接着等、
# 换好 token 才回答浏览器）
echo st-cx1 > "$T/oauth_flow"; : > open.log
out=$(run CCA_REMOTE_LOGIN=1 CCA_TTY="$(ans 'good-cx#st-wrong' 'good-cx#st-cx1')" cca codex login alice 2>&1); rc=$?
ok "Codex 服务器上登录：经 app-server 拿登录网址，给出 cca codex login-page 那一行；验证码转给 codex 本机的回调，换 token 经账号的端口" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "  cca codex login-page alice@example.com --node US-B --node-id $FPB '\''https://auth.openai.com/oauth/authorize?" && printf "%s" "$out" | grep -q "state 对不上" && grep -q "OAUTH-EXCHANGE code=good-cx https_proxy=http://192.0.2.10:7902" codex.log && [ "$(grep -c "^OAUTH-EXCHANGE" codex.log)" = 1 ] && grep -q "LOGIN alice@example.com @ $CH" codex.log && ! grep -q auth.openai.com open.log'
echo st-cx2 > "$T/oauth_flow"
out=$(run CCA_REMOTE_LOGIN=1 CCA_TTY="$(ans '')" cca codex login alice 2>&1); rc=$?
ok "Codex 服务器上登录：取消时 login-flow 和 app-server 都停掉（不留下占着回调端口的登录）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "已取消登录" && gone "$T/fake_codex_server" && gone "login-flow $T/"'
echo st-cx3 > "$T/oauth_flow"
out=$(run CCA_REMOTE_LOGIN=1 CCA_TTY="$(ans 'bad-cx#st-cx3')" cca codex login alice 2>&1); rc=$?
ok "Codex 服务器上登录：换不到 token 时照 codex 的原话说" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "登录没有成功：.*Token exchange failed: invalid_grant"'
rm -f "$T/oauth_flow"
lp=$("$TESTBIN" port)
LPX="https://auth.openai.com/oauth/authorize?response_type=code&client_id=app_x&redirect_uri=http%3A%2F%2Flocalhost%3A$lp%2Fauth%2Fcallback&scope=openid&code_challenge=CC&code_challenge_method=S256&state=st-cxpage&originator=codex_cli_rs"
: > open.log; rm -f "$T/clipboard"
CCA_T="$T" "$TESTBIN" browser st-cxpage good-cxpage > "$T/page.txt" 2>&1 & fb=$!
out=$(run CCA_LOGIN_WAIT=20 cca codex login-page alice@example.com --node US-B "$LPX" 2>/dev/null); rc=$?
wait $fb
ok "cca codex login-page：在 Codex 账号专属的 Chrome 里经它的端口打开（补上 login_hint），接住 /auth/callback 的验证码" '[ $rc -eq 0 ] && [ "$out" = "good-cxpage#st-cxpage" ] && [ "$(cat "$T/clipboard")" = "good-cxpage#st-cxpage" ] && grep -F "state=st-cxpage" open.log | grep -qF -- "--user-data-dir=$CD/chrome" && grep -F "state=st-cxpage" open.log | grep -qF -- "--proxy-server=http://192.0.2.10:7902" && grep -F "state=st-cxpage" open.log | grep -qF "login_hint=alice%40example.com" && grep -qx "callback 200" "$T/page.txt"'
rm -f "$H/.cca/codex/probe.json"; touch "$T/codex_noflags"
run CCA_TTY="$(ans)" cca codex @alice --version >/dev/null 2>&1; rc=$?
rm -f "$T/codex_noflags" "$H/.cca/codex/probe.json"
ok "codex 不认识要关的开关时（删掉了）就不加 --disable（否则它直接报错退出）；按 codex 程序缓存，不每次都问" '[ $rc -eq 3 ] && clast ARGS | grep -qx "ARGS: --no-daemon --version" && [ "$(grep -c "FEATURES list" codex.log)" -ge 1 ]'
n_f=$(grep -c "FEATURES list" codex.log); run CCA_TTY="$(ans)" cca codex @alice --version >/dev/null 2>&1; run CCA_TTY="$(ans)" cca codex @alice --version >/dev/null 2>&1
ok "（探测结果按 codex 程序缓存）" '[ "$(grep -c "FEATURES list" codex.log)" = $((n_f + 1)) ]'
ok "Codex 的 access / refresh token 从没出现在 cca 写的文件、日志和命令行里（登录、登录密码、邮箱里的验证码、服务器上登录、探测）" 'cx_clean'
fi
if sect 10f.note after 10f; then
# 通知（docs/dev/remote.md「Codex、Antigravity 的通知」）：交互的会话带上 -c notify（Codex 一轮做完了起 cca _remote-hook --codex：
# 这台 Mac 上弹一个，在会话宿主里时推给接着它的各处）；放进宿主时再让它把在等你的那几种写成终端的通知序列（tui.*，宿主认出来推）。
# 打印、子命令、--version 不带；config.json 的 popup 是 false、又不在宿主里时不带
cx_pty() {   # cx_pty：在真的终端里（script）、远程会话的开关开着运行 cca codex @alice（客户端跑在会话宿主里），退出码写进 $T/cx.rc，完了建 $T/cx.done
	rm -f "$T/cx.done" "$T/cx.rc"
	{ for i in $(seq 1 300); do [ -f "$T/cx.done" ] && break; sleep 0.1; done; } |
		script -q "$T/cx.log" env -i LANG=en_US.UTF-8 HOME="$H" CCA_T="$T" CCA_LOCALTIME="$T/localtime" CCA_COST=off CCA_FP_AUTO=off CCA_SESSION_LIMIT=off CCA_RISK=off CCA_COST_LINE=off CCA_GATEWAY= CCA_RESOLV_CONF="$T/resolv.conf" CCA_STUN=127.0.0.1:9 CCA_HELPER="$HELPERWRAP" CCA_CLAUDE_APP="$T/Claude.app" CCA_CODEX_APP="$T/ChatGPT.app" CCA_GEMINI_APP="$T/Gemini.app" CCA_AGY_APP="$T/Antigravity.app" CCA_RETRY_WAIT=0 CCA_REMOTE=1 CCA_TTY="$(ans)" \
		PATH="$T/bin:$H/.local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" TERM=dumb /bin/bash -c 'cca codex @alice; echo $? > "$CCA_T/cx.rc"; touch "$CCA_T/cx.done"' >/dev/null 2>&1
}
CXF="ARGS: --no-daemon --disable system_proxy_fallback --disable respect_system_proxy"
cnot='-c notify=\["[^"]*", "_remote-hook", "--codex"\]'
cn_tui='-c tui.notifications=["approval-requested", "plan-mode-prompt", "async-question"] -c tui.notification_method="osc9" -c tui.notification_condition="always"'
cp "$X/config.toml" "$T/codex-config.bak"; grep -v '^notify = ' "$T/codex-config.bak" > "$X/config.toml"   # setup.sh 写的共享 config.toml 里有用户自己的 notify：先去掉（没有的时候），下面再换成会记一笔的那一个，最后放回去
: > osascript.log
run CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; cn1=$(clast ARGS)
cx_acct=$(clast ENV | sed -n 's/.* CCA_ACCOUNT=\([^ ]*\) .*/\1/p'); cx_acct="${cx_acct%%(*}"
run CCA_TTY="$(ans)" cca codex @alice exec hi >/dev/null 2>&1; cn2=$(clast ARGS)
run CCA_TTY="$(ans)" cca codex @alice --model gpt-x 修 exec >/dev/null 2>&1; cn3=$(clast ARGS)
run CCA_TTY="$(ans)" cca codex @alice resume --last >/dev/null 2>&1; cn4=$(clast ARGS)
ok "Codex 的通知：交互的会话（不带参数、带着选项和开场白、resume）在用户参数前面带上 -c notify=[cca, _remote-hook, --codex]，不在会话宿主里时不带 tui.*；exec 这类子命令不带" 'printf "%s" "$cn1" | grep -Eqx "$CXF $cnot" && [ "$cn2" = "$CXF exec hi" ] && printf "%s" "$cn3" | grep -Eqx "$CXF $cnot --model gpt-x 修 exec" && printf "%s" "$cn4" | grep -Eqx "$CXF $cnot resume --last" && [ -n "$cx_acct" ] && [ ! -s osascript.log ]'
{ printf 'notify = ["%s", "a b"]\n' "$H/mine.sh"; grep -v '^notify = ' "$T/codex-config.bak"; } > "$X/config.toml"   # 换掉用户自己的 notify（插在开头：顶层的键；同一个键写两次就不是合法的 TOML 了，cca 不启动）
printf '#!/bin/sh\nprintf "MINE %%s|%%s\\n" "$1" "$2" >> "$CCA_T/mine.log"\n' > "$H/mine.sh"; chmod +x "$H/mine.sh"; rm -f mine.log
printf '%s' '{"type": "agent-turn-complete", "thread-id": "t-1", "turn-id": "u-1", "cwd": "/x/work", "input-messages": ["hi"], "last-assistant-message": "**改好了** 两处\n细节"}' > "$T/codex_notify"
run CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; rc=$?; cn5=$(clast ARGS)
waitfor "[Codex 做完了]" osascript.log; waitfor "MINE a b|" mine.log
cn_then="\"--codex\", \"--then\", \"[\\\"$H/mine.sh\\\", \\\"a b\\\"]\"]"; cn_mine="MINE a b|$(cat "$T/codex_notify")"; cn_osa="OSA [-] [Codex 做完了] [$cx_acct · work] [改好了 两处] [Glass]"
ok "Codex 的通知：一轮做完了 Codex 起 cca _remote-hook --codex（它给的 JSON 在最后），这台 Mac 上弹「Codex 做完了」（副标题是账号 · 文件夹，正文是最后一条回复的第一行）；共享的 config.toml 里用户自己的 notify 经 --then 接着起（同一份 JSON 加在最后）" '[ $rc -eq 3 ] && [[ "$cn5" == *"$cn_then" ]] && grep -q "^NOTIFY rc=0 " codex.log && grep -qxF -- "$cn_osa" osascript.log && grep -qxF -- "$cn_mine" mine.log'
{ printf 'notify = "not-a-list"\n'; grep -v '^notify = ' "$T/codex-config.bak"; } > "$X/config.toml"
run CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; cn6=$(clast ARGS)
grep -v '^notify = ' "$T/codex-config.bak" > "$X/config.toml"; rm -f "$T/codex_notify" "$H/mine.sh" mine.log
ok "Codex 的通知：用户自己的 notify 不是字符串数组（config.toml 读不了也是）时什么都不加（不顶掉它）" '[ "$cn6" = "$CXF" ]'
edit_table 'j["popup"] = False' "$H/.cca/config.json"; : > osascript.log
run CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; cn7=$(clast ARGS)
edit_table 'j.pop("popup")' "$H/.cca/config.json"
ok "Codex 的通知：config.json 的 popup 是 false、又不在会话宿主里：不加" '[ "$cn7" = "$CXF" ] && [ ! -s osascript.log ]'
printf 'Approval requested: cargo test' > "$T/codex_osc"; : > osascript.log
cx_pty; cn8=$(clast ARGS); waitfor "[Codex 要你确认]" osascript.log
cn_osa="OSA [-] [Codex 要你确认] [$cx_acct · $(basename "$PWD")] [运行：cargo test] [Ping]"
ok "Codex 的通知：放进会话宿主时（远程会话开着、在终端里）再带上 tui.*：在等你的那几种 Codex 往终端里写 OSC 9，宿主认出来推出去、这台 Mac 上弹「Codex 要你确认」，弹了就不给启动它的终端" '[ "$(cat "$T/cx.rc")" = 3 ] && printf "%s" "$cn8" | grep -Eq "^$CXF $cnot " && [[ "$cn8" == *" $cn_tui" ]] && grep -qxF -- "$cn_osa" osascript.log && ! grep -q "Approval requested" "$T/cx.log"'
edit_table 'j["popup"] = False' "$H/.cca/config.json"; : > osascript.log
cx_pty; cn9=$(clast ARGS)
edit_table 'j.pop("popup")' "$H/.cca/config.json"; rm -f "$T/codex_osc"
ok "Codex 的通知：popup 是 false、放进会话宿主：照样带 notify 和 tui.*（推给接着它的各处）；这台 Mac 上不弹，通知序列照给启动它的终端" '[ "$(cat "$T/cx.rc")" = 3 ] && [ "$cn9" = "$cn8" ] && [ ! -s osascript.log ] && grep -q "Approval requested: cargo test" "$T/cx.log"'
rm -f "$H/.cca/codex/probe.json"; touch "$T/codex_nocfg"; n_f=$(grep -c "FEATURES list" codex.log)
run CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; rc=$?; cn10=$(clast ARGS)
rm -f "$T/codex_nocfg"
ok "Codex 的通知：这个版本的 codex 不认通知的那几个 -c（探测时报错退出）：再不带它们问一次，启动时不加（加不加通知不能让会话起不来）；探测结果里 notify 是 false" '[ $rc -eq 3 ] && [ "$cn10" = "$CXF" ] && [ "$(grep -c "FEATURES list" codex.log)" = $((n_f + 1)) ] && "$TESTBIN" check -f "j=$H/.cca/codex/probe.json" "j[\"notify\"] is False"'
# 普通屏幕（cca remote inline on、远程启动的会话）：交互的会话加 --no-alt-screen（这个版本认它时：codex_alt 像 0.173，探测结果的 inline）
rm -f "$H/.cca/codex/probe.json"; touch "$T/codex_alt"; run cca remote inline on >/dev/null 2>&1
run CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; ci1=$(clast ARGS)
run CCA_TTY="$(ans)" cca codex @alice --no-alt-screen >/dev/null 2>&1; ci2=$(clast ARGS)
run CCA_TTY="$(ans)" cca codex @alice exec hi >/dev/null 2>&1; ci3=$(clast ARGS)
ci_p1=$("$TESTBIN" val -f "j=$H/.cca/codex/probe.json" 'j["inline"]' 2>/dev/null)
rm -f "$T/codex_alt" "$H/.cca/codex/probe.json"
run CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; ci4=$(clast ARGS)
ci_p2=$("$TESTBIN" val -f "j=$H/.cca/codex/probe.json" 'j["inline"]' 2>/dev/null)
run cca remote inline off >/dev/null 2>&1; touch "$T/codex_alt"; rm -f "$H/.cca/codex/probe.json"
run CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; ci5=$(clast ARGS)
rm -f "$T/codex_alt"
ok "Codex 的普通屏幕：cca remote inline on 时交互的会话在用户参数前面加 --no-alt-screen（用户自己写了的不重复，exec 不加）；这个版本的 codex 不认它（--help 里没有）时不加，探测结果的 inline 是 false；关着时不加" 'printf "%s" "$ci1" | grep -Eqx "$CXF --no-alt-screen $cnot" && printf "%s" "$ci2" | grep -Eqx "$CXF $cnot --no-alt-screen" && [ "$ci3" = "$CXF exec hi" ] && [ "$ci_p1" = True ] && printf "%s" "$ci4" | grep -Eqx "$CXF $cnot" && [ "$ci_p2" = False ] && printf "%s" "$ci5" | grep -Eqx "$CXF $cnot"'
rm -f "$H/.cca/codex/probe.json"; cp "$T/codex-config.bak" "$X/config.toml"   # 用户自己的 notify 放回去
# Codex 的凭证防护（辅助程序的 guard.rs）：这个版本的 codex 认权限配置时（codex_perm，像 0.172.0），干活的会话（交互的、exec、review）在
# 用户参数前面经 -c 定义一份 cca 的权限配置：扩展 Codex 本来会用的沙箱，~/.cca 里的登录凭证、浏览器资料都是 deny，再 -c default_permissions 选它
touch "$T/codex_perm"; cgnf=$(grep -c "FEATURES-PERM list" codex.log); cgnr=$(grep -c "PERM-REJECT cca-probe-undefined" codex.log); n_f=$(grep -c "FEATURES list" codex.log); cgtp=$(pwd -P)
cgd="\"$H/.cca/policy/id_ed25519\" = \"deny\", "; cgsel=' -c default_permissions="cca"'
cgro="-c permissions.cca.extends=\":read-only\" -c permissions.cca.filesystem={$cgd"; cgws="-c permissions.cca.extends=\":workspace\" -c permissions.cca.filesystem={$cgd"
cgrt='":workspace_roots" = {".git" = "read", ".agents" = "read", ".codex" = "read", ".aws" = "read"}}'
cglk="\"$H/.cca\" = \"read\", $cgrt"   # 扩展 :workspace 的再把 ~/.cca 本身写成只读（guard.rs 的 locks_root）
run CCA_TTY="$(ans)" cca codex @alice exec hi >/dev/null 2>&1; rc=$?; cg1=$(clast ARGS)
ok "Codex 的凭证防护：codex 认权限配置时，exec 在用户参数前面带上 cca 的权限配置（-c permissions.cca.*，-c default_permissions=\"cca\" 选它）：没记过信任的文件夹照 Codex 扩展 :read-only，~/.cca 里的登录凭证、浏览器资料（CCA_DIR_PRIVATE）都是 deny；探测时多问两次（定义好的要认、选一份没定义的要报错），记进 probe.json 的 perm，别的照旧只问一次" '[ $rc -eq 3 ] && [[ "$cg1" == "$CXF $cgro"* ]] && [[ "$cg1" == *"\"$H/.cca/teams/**\" = \"deny\", "* ]] && [[ "$cg1" == *"\"$H/.cca/accounts/*/chrome/**\" = \"deny\", "* ]] && [[ "$cg1" == *"\"deny\"}$cgsel exec hi" ]] && [ "$(grep -c "FEATURES-PERM list" codex.log)" = $((cgnf + 1)) ] && [ "$(grep -c "PERM-REJECT cca-probe-undefined" codex.log)" = $((cgnr + 1)) ] && [ "$(grep -c "FEATURES list" codex.log)" = $((n_f + 1)) ] && "$TESTBIN" check -f "j=$H/.cca/codex/probe.json" "j[\"perm\"] is True"'
run CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; cg2=$(clast ARGS)
mkdir -p "$T/cg-repo/.git" "$T/cg-repo/sub"; (cd "$T/cg-repo/sub" && run CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1); cg3=$(clast ARGS)
(cd "$T/cg-repo/sub" && run CCA_TTY="$(ans)" cca codex @alice exec hi >/dev/null 2>&1); cg3r=$(clast ARGS)
(cd "$T/cg-repo/sub" && run CCA_TTY="$(ans)" cca codex @alice exec --trust hi >/dev/null 2>&1); cg3t=$(clast ARGS)
printf '\n[projects."%s"]\ntrust_level = "trusted"\n' "$cgtp" >> "$X/config.toml"
run CCA_TTY="$(ans)" cca codex @alice exec hi >/dev/null 2>&1; cg4=$(clast ARGS)
cp "$T/codex-config.bak" "$X/config.toml"; rm -rf "$T/cg-repo"
ok "Codex 的凭证防护：交互的会话也带上（在推通知的 notify 前面）；记过信任的文件夹（[projects] 的 trust_level）扩展 :workspace，再写上 Codex 本来只读的 .git、.agents、.codex、.aws，~/.cca 本身也只读（工作目录、--add-dir 盖住它时，往 deny 的目录里新建文件、建出还没有的目录这些也挡住）；没记过信任、在 git 仓库里：交互的会话（Codex 先问信不信任，信任了才开会话）、exec --trust（Codex 先记下信任）是 :workspace，别的 exec 是 :read-only" '[[ "$cg3r" == "$CXF $cgro"* ]] && [[ "$cg3r" == *"\"deny\"}$cgsel exec hi" ]] && [[ "$cg3t" == "$CXF $cgws"* ]] && [[ "$cg3t" == *"$cglk$cgsel exec --trust hi" ]] && [[ "$cg2" == "$CXF $cgro"* ]] && [[ "$cg2" == *"\"deny\"}$cgsel -c notify=["* ]] && [[ "$cg3" == "$CXF $cgws"* ]] && [[ "$cg3" == *"$cglk$cgsel -c notify=["* ]] && [[ "$cg4" == "$CXF $cgws"* ]] && [[ "$cg4" == *"$cglk$cgsel exec hi" ]]'
out=$(run CCA_TTY="$(ans)" cca codex @alice exec --sandbox read-only hi 2>&1); cg5=$(clast ARGS)
out2=$(run CCA_TTY="$(ans)" cca codex @alice exec --yolo hi 2>&1); cg6=$(clast ARGS)
{ printf 'sandbox_mode = "danger-full-access"\n'; cat "$T/codex-config.bak"; } > "$X/config.toml"
out3=$(run CCA_TTY="$(ans)" cca codex @alice exec hi 2>&1); cg7=$(clast ARGS)
{ printf 'sandbox_mode = "workspace-write"\n'; cat "$T/codex-config.bak"; } > "$X/config.toml"
run CCA_TTY="$(ans)" cca codex @alice exec hi >/dev/null 2>&1; cg7w=$(clast ARGS)
run CCA_TTY="$(ans)" cca codex @alice exec --ignore-user-config hi >/dev/null 2>&1; cg7i=$(clast ARGS)
{ cat "$T/codex-config.bak"; printf '\n[permissions.cca]\nextends = ":read-only"\n'; } > "$X/config.toml"
cgo4=$(run CCA_TTY="$(ans)" cca codex @alice exec hi 2>&1); cg7c=$(clast ARGS)
cp "$T/codex-config.bak" "$X/config.toml"
run CCA_TTY="$(ans)" cca codex @alice --version >/dev/null 2>&1; cg8=$(clast ARGS)
ok "Codex 的凭证防护：用户自己定了沙箱（--sandbox 盖过权限配置，--yolo 不用沙箱）、共享的 config.toml 设成不用沙箱、里面已经有一份叫 cca 的权限配置（-c 只换掉它的两个键，别的会混进来）时不加，启动前说一句这次没挡住、为什么；--version 这类不是干活的会话不加也不说；共享的 config.toml 里 sandbox_mode = \"workspace-write\" 时扩展 :workspace（~/.cca 本身也只读），exec --ignore-user-config 时 Codex 不读它：照没写扩展 :read-only" '[ "$cg7c" = "$CXF exec hi" ] && printf "%s" "$cgo4" | grep -q "已经有一份叫 cca 的权限配置" && [[ "$cg7w" == "$CXF $cgws"* ]] && [[ "$cg7w" == *"$cglk$cgsel exec hi" ]] && [[ "$cg7i" == "$CXF $cgro"* ]] && [[ "$cg7i" == *"\"deny\"}$cgsel exec --ignore-user-config hi" ]] && [ "$cg5" = "$CXF exec --sandbox read-only hi" ] && printf "%s" "$out" | grep -q "登录凭证这次没给 Codex 挡住：这次用 --sandbox 指定了沙箱" && [ "$cg6" = "$CXF exec --yolo hi" ] && printf "%s" "$out2" | grep -q "这次不用沙箱（--yolo）" && [ "$cg7" = "$CXF exec hi" ] && printf "%s" "$out3" | grep -q "Codex 设成了不用沙箱（sandbox_mode = \"danger-full-access\"）" && [ "$cg8" = "$CXF --version" ]'
rm -f "$T/codex_perm" "$H/.cca/codex/probe.json"
out=$(run CCA_TTY="$(ans)" cca codex @alice exec hi 2>&1); cg9=$(clast ARGS)
ok "Codex 的凭证防护：codex 不认权限配置时（旧版本：选一份没定义的也照常运行）不加也不说；探测结果里 perm 是 false" '[ "$cg9" = "$CXF exec hi" ] && ! printf "%s" "$out" | grep -q "没给 Codex 挡住" && "$TESTBIN" check -f "j=$H/.cca/codex/probe.json" "j[\"perm\"] is False"'
rm -f "$H/.cca/codex/probe.json"
ok "Codex 的 access / refresh token 从没出现在 cca 写的文件、日志和命令行里（通知、凭证防护）" 'cx_clean'
fi
if sect 10f.api after 10f; then
# 第三方 API 账号（Codex）：兼容 Responses 接口；key 存钥匙串，经 auth.command 回调 cca 取（不进命令行、环境变量）
: > "$T/env.log"; rm -f "$T/security.stdin" "$T/codex.key"
out=$(run CCA_TTY="$(ans kimi https://api.example.com/v1/ "$S1" kimi-k2 '')" cca codex add api 2>&1); rc=$?
ok "codex add api：和 Claude 的第三方 API 账号同名也行；key 存在钥匙串里 Codex 自己的条目" '[ $rc -eq 0 ] && "$TESTBIN" check -f "j=$CX" "e=j[\"kimi\"]; e==dict(base_url=\"https://api.example.com/v1\", model=\"kimi-k2\", node=\"\", id=\"kimi\")" && [ "$(ckc kimi)" = "$S1" ] && [ "$(kc kimi)" = "$S3" ] && grep -q "add-generic-password -U -a api.example.com -s cca-codex-api-kimi-" "$T/security.stdin"'
out=$(run CCA_TTY="$(ans)" cca codex @kimi --version 2>&1); rc=$?
ok "Codex 第三方 API 账号启动：-c 定义模型服务（Responses），auth.command 回调 cca 取到钥匙串里的 key；直连（NO_PROXY=*，不让它用系统代理）" '[ $rc -eq 3 ] && clast ARGS | grep -qF "model_provider=\"cca\"" && clast ARGS | grep -qF "model=\"kimi-k2\"" && grep -q "PROVIDER: base_url=https://api.example.com/v1 wire_api=responses" codex.log && [ "$(cat "$T/codex.key")" = "$S1" ] && clast ENV | grep -q "https_proxy=unset" && clast ENV | grep -q "NO_PROXY=\*" && grep -q "CURL api direct https://api.example.com/v1" curl.log'
# 只认前面不是字母、数字的 sk-：命令行里有检出的路径，目录名里可能正好有（risk-、disk-）
ok "Codex 第三方 API 账号：key 不出现在任何命令行、环境变量和日志里" '! grep -qF "$S1" "$T/env.log" codex.log security.log curl.log && ! clast ARGS | grep -qE "(^|[^[:alnum:]])sk-"'
cedit 'j["kimi"]["env"] = {"X": "1"}'
out=$(run cca codex @kimi --version 2>&1 </dev/null); rc=$?
cedit 'j["kimi"].pop("env")'
ok "Codex 第三方 API 账号没有 env 字段（说明能用的字段）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "不认识的字段 env"'
fi
if sect 10f.use after 10f.api; then
# 用量
ccanned alice@example.com 13 41 pro 2; n_usage=$(grep -c "^USAGE: " claude.log)
out=$(run COLUMNS=160 cca codex usage 2>&1); rc=$?
ok "cca codex usage：经账号的端口让 codex 的 app-server 查（不发模型请求），表里有套餐（叫法和 codex 的 /status 一样，pro 是 Pro 200）、5 小时、本周，备注里先写剩余的重置次数，再是别的额度和 credits；第三方 API 账号不查" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qE "alice@example.com +Pro 200 +13% 2小时1[0-9]分后 +41% (今天|明天|周.) [0-9:]+" && printf "%s" "$out" | grep -qE "剩余重置 2 次（最早 [0-9]+ 月 [0-9]+ 日过期）；GPT-5-Pro 本周 30%；credits 余额 12.5" && printf "%s" "$out" | grep -q "第三方 API 账号没有订阅用量，不查：kimi" && grep -q "RPC rateLimits email=alice@example.com https_proxy=http://192.0.2.10:7902" codex.log && [ "$(grep -c "^USAGE: " claude.log)" = "$n_usage" ]'
ccanned alice@example.com 13 41 pro 1; out=$(run COLUMNS=160 cca codex usage 2>&1)
ok "cca codex usage：只有一次重置机会时不说“最早”，到期日照样写" 'printf "%s" "$out" | grep -qE "剩余重置 1 次（[0-9]+ 月 [0-9]+ 日过期）"'
ccanned alice@example.com 13 41 pro 2
out=$(run cca codex usage --json 2>/dev/null)
ok "cca codex usage --json：注明 tool=codex，窗口和 Claude 的一样写法；credits、reset_credits（剩余重置次数和明细）是 codex 原样给的" 'printf "%s" "$out" | "$TESTBIN" check -f d=- "a=d[\"accounts\"][0]; d[\"tool\"]==\"codex\" and a[\"plan\"]==\"Pro 200\" and a[\"five_hour\"][\"utilization\"]==13 and a[\"seven_day\"][\"utilization\"]==41 and a[\"credits\"][\"balance\"]==\"12.5\" and a[\"reset_credits\"][\"availableCount\"]==2 and len(a[\"reset_credits\"][\"credits\"])==2 and a[\"source\"]==\"live\""'
out=$(run cca usage 2>&1)
ok "cca usage 只查 Claude 账号，不带 Codex 的" '! printf "%s" "$out" | grep -q "Pro" && printf "%s" "$out" | grep -q "alice@example.com"'
m=$(run CCA_TTY="$(ans q)" cca codex 2>&1)
ok "cca codex 菜单：附上最近一次的用量" 'printf "%s" "$m" | grep -q "5h 13% · 周 41%"'
touch "$T/codex_usage/unsupported"
out=$(run COLUMNS=200 cca codex usage alice 2>&1)
rm -f "$T/codex_usage/unsupported"
ok "codex 不支持查用量：提示升级，用缓存顶上（套餐、剩余重置次数也取缓存里的）" 'printf "%s" "$out" | grep -q "这个版本的 Codex 查不了用量" && printf "%s" "$out" | grep -qE "alice@example.com +Pro 200 +13%" && printf "%s" "$out" | grep -qE "升级后再试）；缓存（[0-9]+ 分钟前）；剩余重置 2 次（最早 [0-9]+ 月 [0-9]+ 日过期）"'
# 受限地区照 OpenAI 的名单：出口在科索沃不拿账号去查，缅甸（Claude、Antigravity 都不能用）照样查
mkdir -p "$T/loc"; n_rl=$(grep -c "^RPC rateLimits " codex.log)
printf XK > "$T/loc/7902"; out=$(run COLUMNS=200 cca codex usage alice 2>&1)
printf MM > "$T/loc/7902"; out2=$(run COLUMNS=200 cca codex usage alice 2>&1)
rm -f "$T/loc/7902"
ok "cca codex usage：受限地区照 OpenAI 的名单（科索沃不能用：不拿账号去查、说明原因；缅甸能用：照样查）" 'printf "%s" "$out" | grep -q "出口在科索沃" && ! printf "%s" "$out2" | grep -q "不可用地区" && [ "$(grep -c "^RPC rateLimits " codex.log)" = $((n_rl + 1)) ]'
touch "$T/codex_usage/hang"; t0=$(date +%s)
out=$(run CCA_USAGE_TIMEOUT=2 cca codex usage alice 2>&1); t1=$(date +%s)
rm -f "$T/codex_usage/hang"
ok "codex 查用量卡住：到时间就结束（不会一直等），显示缓存" 'printf "%s" "$out" | grep -q "查询超时" && [ $((t1 - t0)) -lt 15 ]'
# 登录凭证失效（改过密码、在别处退出过）：本地的 auth.json 还在，cca 算的还是已登录，查用量时 codex 才说
printf 'Your access token could not be refreshed because your refresh token was revoked. Please log out and sign in again.' > "$T/codex_usage/rpc_error"
out=$(run COLUMNS=200 cca codex usage alice 2>&1); js=$(run cca codex usage alice --json 2>/dev/null); printf '%s' "$js" > "$GF/usage_auth.json"
ok "codex 说 token 刷新不了：原因是 auth（登录已失效，说清楚怎么重新登录），用缓存顶上" 'printf "%s" "$out" | grep -q "登录已失效" && printf "%s" "$out" | grep -q "cca codex login " && printf "%s" "$js" | "$TESTBIN" check -f d=- "a=d[\"accounts\"][0]; a[\"error_code\"]==\"auth\" and a[\"source\"]==\"cache\" and \"revoked\" in a[\"error_detail\"]"'
out=$(runev CCA_GRANT="reset_credit:${CD##*/}" cca codex reset alice --json 2>&1); rc=$?
ok "重置额度遇到登录失效：说要登录（App 给重新登录的按钮），不说可能用掉了一次" '[ $rc -ne 0 ] && evq "e.get(\"ev\") == \"fail\" and e.get(\"code\") == \"not_logged_in\" and \"可能已经用掉\" not in e.get(\"message\", \"\")"'
printf 'failed to fetch codex rate limits: GET https://chatgpt.com/backend-api/wham/usage failed: 401 Unauthorized; content-type=application/json; body={}' > "$T/codex_usage/rpc_error"
js=$(run cca codex usage alice --json 2>/dev/null)
ok "服务器回 401 也算登录失效" 'printf "%s" "$js" | "$TESTBIN" check -f d=- "d[\"accounts\"][0][\"error_code\"]==\"auth\""'
printf 'failed to fetch codex rate limits: GET https://chatgpt.com/backend-api/wham/usage failed: 502 Bad Gateway; content-type=text/html; body=x' > "$T/codex_usage/rpc_error"
js=$(run cca codex usage alice --json 2>/dev/null)
rm -f "$T/codex_usage/rpc_error"
ok "别的错不算登录失效（不能吓用户去重新登录）" 'printf "%s" "$js" | "$TESTBIN" check -f d=- "d[\"accounts\"][0][\"error_code\"]==\"error\""'
ccanned alice@example.com 13 41 promax 0; out=$(run COLUMNS=160 cca codex usage alice 2>&1)
ccanned alice@example.com 13 41 prolite; out2=$(run COLUMNS=160 cca codex usage alice 2>&1)
ok "套餐叫法和 codex 的一样：promax 是 Pro 500、prolite 是 Pro 100；剩余 0 次也写上，codex 没给重置次数（旧版本）就不写" 'printf "%s" "$out" | grep -qE "alice@example.com +Pro 500 +13%" && printf "%s" "$out" | grep -q "剩余重置 0 次；GPT-5-Pro" && printf "%s" "$out2" | grep -qE "alice@example.com +Pro 100 +13%" && printf "%s" "$out2" | grep -q "GPT-5-Pro 本周 30%" && ! printf "%s" "$out2" | grep -q "剩余重置"'
# 重置额度（cca codex reset）：先经账号的出口查还能重置几次，问过之后用掉最早过期的那一次，重置后再读一次用量
ccanned alice@example.com 100 41 pro 2; : > codex.log
out=$(run CCA_TTY="$(ans '')" cca codex reset alice 2>&1); rc=$?
ok "cca codex reset：经账号的端口查到还能重置 2 次、各在什么时候过期；默认不重置（直接回车就不动）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "alice@example.com 还能重置 2 次额度" && [ "$(printf "%s" "$out" | grep -cE "· 完整重置，[0-9]+ 月 [0-9]+ 日 [0-9:]+ 过期")" = 2 ] && printf "%s" "$out" | grep -q "没有重置（还能重置 2 次）" && grep -q "RPC rateLimits email=alice@example.com https_proxy=http://192.0.2.10:7902" codex.log && ! grep -q "RPC resetConsume" codex.log'
out=$(run CCA_TTY="$(ans y)" cca codex reset alice 2>&1); rc=$?
m=$(run CCA_TTY="$(ans q)" cca codex 2>&1)
ok "cca codex reset：答 y 用掉最早过期的那一次（经账号的端口，idempotencyKey 是新生成的），重置后再读一次用量存下来" '[ $rc -eq 0 ] && grep -q "RPC resetConsume email=alice@example.com https_proxy=http://192.0.2.10:7902 credit=rc-0 key=uuid" codex.log && printf "%s" "$out" | grep -q "已重置 alice@example.com 的额度（现在 5h 0% · 周 0%）" && printf "%s" "$m" | grep -q "5h 0% · 周 0%"'
ok "_gui state：重置后的用量（缓存）里还剩 1 次，每一次的明细另有 Unix 秒的 expires_epoch，最早过期的那次 next_expires_epoch" 'gj state | jok "(lambda r: r[\"availableCount\"] == 1 and r[\"credits\"][0][\"id\"] == \"rc-1\" and isinstance(r[\"credits\"][0][\"expires_epoch\"], float) and r[\"next_expires_epoch\"] == r[\"credits\"][0][\"expires_epoch\"])(acct(1, \"alice@example.com\")[\"usage\"][\"reset_credits\"])"'
out=$(run CCA_TTY="$(ans y)" cca codex reset alice 2>&1); rc=$?
ok "cca codex reset：用量已经是 0、不需要重置时 OpenAI 不扣次数，照实说" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "现在的用量还不需要重置，没有用掉重置机会"'
ccanned alice@example.com 100 41 pro 1; printf 'weird' > "$T/codex_usage/reset_outcome"
out=$(runev CCA_GRANT="reset_credit:${CD##*/}" cca codex reset alice --json 2>&1); rc=$?; rm -f "$T/codex_usage/reset_outcome"
ok "cca codex reset：已经请求重置、结果却不知道（codex 回的看不懂、超时）：不说没重置，说可能已经用掉了一次、刷新用量看看" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and \"可能已经用掉了一次\" in e[\"message\"]"'
ccanned alice@example.com 100 41 pro 0; out=$(run CCA_TTY="$(ans y)" cca codex reset alice 2>&1); rc=$?
ccanned alice@example.com 100 41 pro; out2=$(runev cca codex reset alice --json 2>&1); rc2=$?
ok "cca codex reset：没有重置机会了就不问；codex 没给重置次数（旧版本）时说明要升级（fail 原因 reset_unsupported）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "alice@example.com 没有能用的重置机会" && [ $rc2 -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"reset_unsupported\" and \"这个版本的 Codex 不能重置额度\" in e[\"message\"]"'
out=$(run cca reset alice 2>&1); rc=$?; out2=$(run cca codex reset kimi 2>&1); rc2=$?
ok "cca reset：只有 ChatGPT 账号能重置额度；第三方 API 账号没有额度可以重置" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "只有 ChatGPT 账号能重置额度" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "第三方 API 账号，没有额度可以重置"'
ok "cca codex reset：成功、不重置、出错退出，临时目录都清掉了（~/.cca 下没有 usage.*）" '[ -z "$(ls -d "$H"/.cca/usage.* 2>/dev/null)" ]'
ccanned alice@example.com 13 41 pro 2
ok "Codex 的 access / refresh token 从没出现在 cca 写的文件、日志和命令行里（cca 只从 id_token 读邮箱和套餐）" 'cx_clean'
fi
if sect 10f.app after 10f; then
# 网页版、桌面 App 和启动器
: > open.log; rm -f "$T/clipboard"
run CCA_TTY="$(ans)" cca codex web alice >/dev/null 2>&1
ok "cca codex web：用账号专属的浏览器打开 chatgpt.com；网页版不动剪贴板" '[ ! -e "$T/clipboard" ] && grep -F "https://chatgpt.com/" open.log | grep -qF -- "--user-data-dir=$CD/chrome"'
: > open.log
run CCA_TTY="$(ans)" cca codex billing alice >/dev/null 2>&1
ok "cca codex billing：用账号专属的浏览器打开 OpenAI 控制台的账单页，邮箱放进剪贴板" '[ "$(cat "$T/clipboard")" = alice@example.com ] && grep -F "https://platform.openai.com/settings/organization/billing/overview" open.log | grep -qF -- "--user-data-dir=$CD/chrome"'
: > open.log
out=$(run CCA_TTY="$(ans)" cca codex limit-resets alice 2>&1); rc=$?
ok "cca codex limit-resets：ChatGPT 账号的次数在 usage 里，不打开浏览器" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "重置次数和到期日在 cca codex usage 里" && [ ! -s open.log ]'
ok "启动器：Codex 账号是「ChatGPT 别名」，和 Claude 账号的「Claude 别名」各管各的" '[ -x "$L/ChatGPT alice.app/Contents/MacOS/cca-launcher" ] && grep -q "codex app" "$L/ChatGPT alice.app/Contents/MacOS/cca-launcher" && [ -d "$L/Claude alice.app" ] && plutil -extract CFBundleIdentifier raw "$L/ChatGPT alice.app/Contents/Info.plist" | grep -q "^local.cca.launcher.codex.alice-example-com-"'
run cca app --launchers >/dev/null 2>&1; run cca codex app --launchers >/dev/null 2>&1
ok "启动器：两边各自重新生成时不删对方的" '[ -d "$L/ChatGPT alice.app" ] && [ -d "$L/Claude alice.app" ]'
out=$(run cca codex app alice 2>&1 </dev/null); rc=$?
ok "ChatGPT App：共享的 config.toml 里还没关 system_proxy_fallback、又不能问时：不打开，说明要在终端里运行一次" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "system_proxy_fallback"'
out=$(runev cca codex app alice 2>&1); rc=$?
ok "图形界面：第一次打开 ChatGPT App 要关掉 Codex 的系统代理回退：记一条 consent（codex_fallback_off），不改 config.toml、不打开" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"codex_fallback_off\" and e[\"grant\"] == \"codex_fallback_off\"" && ! grep -q "system_proxy_fallback = false" "$X/config.toml" 2>/dev/null && ! grep -q "FEATURES disable" codex.log'
: > open.log
out=$(run CCA_TTY="$(ans y)" cca codex app alice 2>&1); rc=$?
ok "ChatGPT App：问过之后用 codex 自己的命令关掉 system_proxy_fallback（写进共享的 ~/.codex/config.toml）" '[ $rc -eq 0 ] && grep -q "FEATURES disable system_proxy_fallback @ $X" codex.log && grep -q "system_proxy_fallback = false" "$X/config.toml" && [ ! -L "$X/config.toml" ]'
ok "ChatGPT App：账号自己的 CODEX_HOME、资料目录（CODEX_ELECTRON_USER_DATA_PATH + --user-data-dir）和端口" 'grep -qF -- "[-n] [-a] [$T/ChatGPT.app] [--env] [CODEX_HOME=$CH] [--env] [CODEX_SQLITE_HOME=$X] [--env] [CODEX_ELECTRON_USER_DATA_PATH=$CD/desktop]" open.log && grep -qF -- "[--args] [--user-data-dir=$CD/desktop] [--proxy-server=http://192.0.2.10:7902]" open.log && printf "%s" "$out" | grep -q "已打开 alice@example.com 的 ChatGPT App，出口 US-B（端口 7902）"'
ok "ChatGPT App 第一次打开：说明 App 里要求登录时别在 App 里登，改用 cca codex login" 'printf "%s" "$out" | grep -q "运行 cca codex login alice@example.com，再打开 App"'
ok "时区跟出口（Codex 账号一样）：ChatGPT App 经 open --env 拿到出口的时区；cca codex tz 看得到、关得掉，和 Claude 的同名账号互不影响" 'grep -F -- "[$T/ChatGPT.app]" open.log | tail -n 1 | grep -qF -- "[--env] [TZ=America/Los_Angeles]" && grep -q "\"tz\": \"America/Los_Angeles\"" "$CD/app-runtime.json" && [ "$(run cca codex tz alice 2>/dev/null)" = on ] && run cca codex tz alice off >/dev/null 2>&1 && [ "$(run cca codex tz alice 2>/dev/null)" = off ] && [ "$(run cca tz alice 2>/dev/null)" = on ] && run cca codex tz alice on >/dev/null 2>&1 && cfgok "\"exit_tz_off\" not in c.get(\"codex\", {})"'
run cca codex tz alice off >/dev/null 2>&1; n0=$(grep -cF -- "[$T/ChatGPT.app]" open.log)
out=$(em CCA_TTY="$(ans '')" cca codex app alice 2>&1); rc=$?; out2=$(em CCA_TTY="$(ans 1)" cca codex web alice 2>&1); rc2=$?
ok "打开前比对（Codex 账号一样）：ChatGPT App 和浏览器的时区跟出口对不上时先问，选用出口的时区就打开这个账号的「时区跟出口」" '[ $rc -eq 1 ] && [ "$(grep -cF -- "[$T/ChatGPT.app]" open.log)" = "$n0" ] && printf "%s" "$out" | grep -qF "alice@example.com 的 ChatGPT App 和出口对不上：时区是 Asia/Taipei" && [ $rc2 -eq 0 ] && grep -F "[about:blank]" open.log | grep -F -- "--user-data-dir=$CD/chrome" | tail -n 1 | grep -qF -- "[--env] [TZ=America/Los_Angeles]" && [ "$(run cca codex tz alice 2>/dev/null)" = on ] && cfgok "\"exit_tz_off\" not in c.get(\"codex\", {})"'
sed -i '' '/system_proxy_fallback = false/d' "$X/config.toml"; nf=$(grep -c "FEATURES disable system_proxy_fallback" codex.log)
out=$(runev CCA_GRANT=codex_fallback_off cca codex app alice 2>&1); rc=$?
ok "图形界面：同意之后带着授权重跑：用 codex 自己的命令关掉它，照常打开 ChatGPT App" '[ $rc -eq 0 ] && [ "$(grep -c "FEATURES disable system_proxy_fallback" codex.log)" = $((nf + 1)) ] && grep -q "system_proxy_fallback = false" "$X/config.toml" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"opened\""'
fakerun ChatGPT --user-data-dir="$CD/desktop" --x
sleep 0.5; n_open=$(grep -c "user-data-dir=$CD/desktop" open.log)
out=$(run CCA_TTY="$(ans)" cca codex app alice 2>&1); rc=$?
out2=$(run CCA_TTY="$(ans y)" cca codex rm alice 2>&1); rc2=$?
alive=0; kill -0 "$FAKEPID" 2>/dev/null && alive=1
kill $FAKEPID 2>/dev/null; wait $FAKEPID 2>/dev/null
ok "ChatGPT App：已有实例缺少正确代理或启动记录时拒绝激活，不杀进程；开着时不能删账号" '[ $rc -ne 0 ] && [ "$alive" = 1 ] && printf "%s" "$out" | grep -q "启动记录" && [ "$(grep -c "user-data-dir=$CD/desktop" open.log)" = "$n_open" ] && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "ChatGPT App 还开着"'
ok "Codex 的 access / refresh token 从没出现在 cca 写的文件、日志和命令行里（网页版、账单页、App）" 'cx_clean'
fi
if sect 10f.line after 10f.api; then
# Codex：每回答完一轮 Codex 起 notify，状态栏开着时 cca 在里面加上 --run 账号目录名 进程号；cca 照会话记录（~/.codex/sessions 下这个对话的
# rollout，只算这次运行开始以后的请求）按价格表折成本次。Codex 自己的状态栏（tui.status_line）0.163.0 起带上上下文用了多少、窗口多大和 5 小时、每周的额度；用户自己配了底栏的不加
cx_roll() {   # cx_roll 对话 输入 输出：往这个对话的 rollout 里加一次请求（时间是现在；没有这个文件时先写开头那两行，模型是 gpt-5.3-codex）
	local f now; now=$(date -u +%Y-%m-%dT%H:%M:%S.000Z)
	f=$(ls "$H"/.codex/sessions/*/*/*/rollout-*-"$1".jsonl 2>/dev/null | head -n 1)
	if [ -z "$f" ]; then
		f="$H/.codex/sessions/$(date +%Y/%m/%d)/rollout-$(date +%Y-%m-%dT%H-%M-%S)-$1.jsonl"; mkdir -p "$(dirname "$f")"
		printf '{"timestamp":"%s","type":"session_meta","payload":{"id":"%s"}}\n{"timestamp":"%s","type":"turn_context","payload":{"model":"gpt-5.3-codex"}}\n' "$now" "$1" "$now" > "$f"
	fi
	cx_tot=$((cx_tot + $2 + $3))
	printf '{"timestamp":"%s","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":%s},"last_token_usage":{"input_tokens":%s,"cached_input_tokens":0,"output_tokens":%s}}}}\n' "$now" "$cx_tot" "$2" "$3" >> "$f"
}
cx_note() { printf '{"type": "agent-turn-complete", "thread-id": "%s", "turn-id": "u-1", "cwd": "/x/work", "input-messages": ["hi"], "last-assistant-message": "好了"}' "$1" > "$T/codex_notify"; }
mv "$T/codex.log" "$T/slc-codex.keep"   # 这几次的日志单看，完了接回原来的后面
cx_tot=0; slc_d=$(ls -d "$H"/.cca/codex/accounts/alice-example-com-* 2>/dev/null); slc_id=$(basename "$slc_d")
cx_note 0199c0de-0000-7000-8000-00000000c001; : > "$T/codex.log"; touch "$T/hold" "$T/hold_after"
( run CCA_COST_LINE= CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1 ) &
sl_bg=$!
sl_wait '"--codex", "--run", ' "$T/codex.log"; cx_roll 0199c0de-0000-7000-8000-00000000c001 1000000 100000; rm -f "$T/hold"
sl_wait "NOTIFY rc=" "$T/codex.log"; slc_st=$(gj state); slc_live=$(ls "$slc_d"/live/cli-*.json 2>/dev/null | head -n 1)
slc_doc=$(cat "$slc_live" 2>/dev/null); slc_mode=$(stat -f %Lp "$slc_live" 2>/dev/null)
rm -f "$T/hold_after"; wait "$sl_bg" 2>/dev/null; slc_args=$(lastline ARGS "$T/codex.log")
ok "Codex：交互的会话的 notify 带上 --run 账号目录名 进程号；一轮做完了 cca 照会话记录（这次运行开始以后的请求）按价格表折成本次（gpt-5.3-codex 100 万输入、10 万输出：\$3.15），记在账号目录的 live/ 下（600，f 记着这份会话记录读到哪），_gui state 的 cli.usd；0.161.0 的 Codex 不带 tui.status_line；会话结束后删掉" 'printf "%s" "$slc_args" | grep -Eq "\"--codex\", \"--run\", \"$slc_id\", \"[0-9]+\"(\]|, \"--then\")" && ! printf "%s" "$slc_args" | grep -qF "tui.status_line" && grep -q "^NOTIFY rc=0 " "$T/codex.log" && [ "$slc_mode" = 600 ] && printf "%s" "$slc_doc" | jok "d[\"usd\"] == 3.15 and len(d[\"f\"]) >= 1 and any(e.get(\"o\", 0) > 0 for e in d[\"f\"].values())" && printf "%s" "$slc_st" | jok "[(a[\"cli\"].get(\"usd\"), a[\"cli\"].get(\"usd_sessions\")) for a in d[\"tools\"][1][\"accounts\"] if (a.get(\"cli\") or {}).get(\"running\")] == [(3.15, 1)]" && ! ls "$slc_d"/live/cli-*.json >/dev/null 2>&1'
# 第三方 API 账号：本次金额不显示；折合金额开着时 notify 带 --mark 账号目录名 进程号，一轮做完了 cca 在账号目录的 sessions.jsonl 里记下
# 这个对话在它下面运行过（会话记录里只写着接口名 cca，折合金额照它认是哪个账号的：tests/cost_view.rs 的 codex_api_marks）
slk_d=$(ls -d "$H"/.cca/codex/accounts/kimi-* 2>/dev/null | head -n 1); slk_id=$(basename "$slk_d"); slk_t0=$(date +%s)
cx_note 0199c0de-0000-7000-8000-00000000c00a; : > "$T/codex.log"
run CCA_COST_LINE= CCA_TTY="$(ans)" cca codex @kimi >/dev/null 2>&1; slk_args=$(lastline ARGS "$T/codex.log")
run CCA_TTY="$(ans)" cca codex @kimi >/dev/null 2>&1; slk_args2=$(lastline ARGS "$T/codex.log")
ok "Codex 第三方 API 账号：notify 带 --mark 账号目录名 进程号（不带 --run、不加底栏）；一轮做完了在账号目录的 sessions.jsonl 记下这个对话和这次运行开始的时候（source 是 codex）；折合金额的后台统计关着（CCA_COST=off）、状态栏也关着时不带" 'printf "%s" "$slk_args" | grep -Eq "\"--codex\", \"--mark\", \"$slk_id\", \"[0-9]+\"(\]|, \"--then\")" && ! printf "%s" "$slk_args" | grep -qF "\"--run\"" && ! printf "%s" "$slk_args" | grep -qF "tui.status_line" && grep -q "^NOTIFY rc=0 " "$T/codex.log" && "$TESTBIN" check -s "a1=$slk_d/sessions.jsonl" -s "a2=$slk_t0" "r=[json.loads(l) for l in open(a1)]; [(x[\"sid\"], x[\"source\"]) for x in r] == [(\"0199c0de-0000-7000-8000-00000000c00a\", \"codex\")] and int(a2) - 2 <= r[0][\"at\"] <= time.time()" && [ "$(stat -f %Lp "$slk_d/sessions.jsonl")" = 600 ] && ! printf "%s" "$slk_args2" | grep -qF "\"--mark\""'
cp "$H/.codex/config.toml" "$T/slc-config.bak"; rm -f "$H/.cca/codex/probe.json" "$T/codex_notify"; echo 0.172.0 > "$T/codex_version"
run CCA_COST_LINE= CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; slc_a1=$(lastline ARGS "$T/codex.log")
printf '\n[tui]\nstatus_line = ["git-branch", "five-hour-limit"]\n' >> "$H/.codex/config.toml"
run CCA_COST_LINE= CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; slc_a2=$(lastline ARGS "$T/codex.log")
cp "$T/slc-config.bak" "$H/.codex/config.toml"; printf '\n[tui]\nstatus_line = "git-branch"\n' >> "$H/.codex/config.toml"
run CCA_COST_LINE= CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; slc_a3=$(lastline ARGS "$T/codex.log")
cp "$T/slc-config.bak" "$H/.codex/config.toml"
run CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; slc_a4=$(lastline ARGS "$T/codex.log")
rm -f "$T/codex_version" "$H/.cca/codex/probe.json" "$T/slc-config.bak"
slc_l1='-c tui.status_line=["context-used", "context-window-size", "five-hour-limit", "weekly-limit", "model-with-reasoning", "current-dir", "thread-name"]'
ok "Codex 0.163.0 起：状态栏开着、用户没配过底栏时带上 -c tui.status_line，开头是上下文用了多少、窗口多大和 5 小时、每周的额度，后面接 Codex 默认的三项；用户在 config.toml 里自己选过几项时（字符串数组、别的写法都一样）不加，照用户的，notify 里照样带 --run（本次照样记）；状态栏关着时不加，notify 里也没有 --run" '[[ "$slc_a1" == *"$slc_l1"* ]] && [[ "$slc_a1" == *"\"--run\", "* ]] && [[ "$slc_a2" != *"tui.status_line"* ]] && [[ "$slc_a2" == *"\"--run\", "* ]] && [[ "$slc_a3" != *"tui.status_line"* ]] && [[ "$slc_a4" != *"tui.status_line"* ]] && [[ "$slc_a4" != *"\"--run\""* ]] && [[ "$slc_a4" == *"\"_remote-hook\", \"--codex\""* ]]'
# Codex 0.172.0 起的自定义底栏（features list 里有那个实验功能时）：加上打开它的几个 -c，MCP 服务的工具对模型三种方式都去掉；cca 的服务
# 每秒被读一次，照会话记录算出本次，和快照里的上下文、额度写成一段（用户选的几项不写）
touch "$T/codex_line"; echo 0.172.0 > "$T/codex_version"; rm -f "$H/.cca/codex/probe.json"
cx_note 0199c0de-0000-7000-8000-00000000c004; : > "$T/codex.log"; touch "$T/hold" "$T/hold_after"
( run CCA_COST_LINE= CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1 ) &
sl_bg=$!
sl_wait '"--codex", "--run", ' "$T/codex.log"; cx_roll 0199c0de-0000-7000-8000-00000000c004 1000000 100000
slp_pid=$(ls "$slc_d"/cli-*.json 2>/dev/null | head -n 1 | sed -E 's/.*cli-([0-9]+)\.json$/\1/')
slp_read='{"jsonrpc":"2.0","id":%s,"method":"resources/read","params":{"uri":"ui://cca/footer","_meta":{"com.openai/codex-statusline-state":{"thread":{"id":"0199c0de-0000-7000-8000-00000000c004","model":{"display_name":"M"},"usage":{"context":{"context_window_size":400000,"used_tokens":100000,"used_percentage":22}}},"config":{"statusline_items":["context-used","model"]},"account":{"rate_limits":[{"limit_id":"codex","primary_limit":{"used_percent":31.6,"window_minutes":300},"secondary_limit":{"used_percent":41,"window_minutes":10080}}]}}}}}\n'
slp_out=$( { printf '{"jsonrpc":"2.0","method":"notifications/initialized"}\n{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}\n{"jsonrpc":"2.0","id":2,"method":"tools/list"}\n'; printf "$slp_read" 3; sleep 2.5; printf "$slp_read" 4; } |
	run CCA_TOOL=codex "$HELPER_BIN" codex-statusline "$slc_id" "$slp_pid" 2>&1 )
rm -f "$T/hold"; sl_wait "NOTIFY rc=" "$T/codex.log"; rm -f "$T/hold_after"; wait "$sl_bg" 2>/dev/null; slp_args=$(lastline ARGS "$T/codex.log")
cp "$H/.codex/config.toml" "$T/slp-config.bak"; printf '\n[tui]\nstatus_line_provider = { server = "mine", tool = "x" }\n' >> "$H/.codex/config.toml"
run CCA_COST_LINE= CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; slp_a2=$(lastline ARGS "$T/codex.log")
cp "$T/slp-config.bak" "$H/.codex/config.toml"; printf '\n[tui]\nstatus_line_provider = { server = "cca_status", tool = "statusline" }\n' >> "$H/.codex/config.toml"
run CCA_COST_LINE= CCA_TTY="$(ans)" cca codex @alice >/dev/null 2>&1; slp_a3=$(lastline ARGS "$T/codex.log")
cp "$T/slp-config.bak" "$H/.codex/config.toml"; rm -f "$T/slp-config.bak" "$T/codex_line" "$T/codex_version" "$H/.cca/codex/probe.json" "$T/codex_notify"
slp_last=$(printf '%s\n' "$slp_out" | grep '"id": 4' | tail -n 1)
ok "Codex 的自定义底栏：认得实验功能时带上打开它的 -c（服务名 cca_status，起 codex-statusline 账号目录名 进程号，omit_tools_from 三种都去掉）；服务回 tools/list、通知不回；读到的只有「本次 \$3.15 · 上下文 100K/400K 22% · 5h 32% · 周 41%」（上下文的百分比照 Codex 给的；用户选的 model 不写）；不认得实验功能时不加；用户自己选了别的底栏时不加，tui.status_line 也不加（照用户的），notify 照样带 --run；底栏选的是 cca 的（会话里用 /statusline 改了再保存的）时照它加上 cca 的服务和那几项" '[[ "$slp_args" == *"features.tui_extensions_statusline=true"* ]] && [[ "$slp_args" == *"mcp_servers.cca_status.omit_tools_from=[\"code_mode\", \"deferred\", \"direct\"]"* ]] && [[ "$slp_args" == *"tui.status_line_provider={server=\"cca_status\", tool=\"statusline\"}"* ]] && printf "%s" "$slp_args" | grep -Eq "codex-statusline $slc_id [0-9]+" && printf "%s" "$slp_out" | grep -q "\"name\": \"statusline\"" && [ "$(printf "%s\n" "$slp_out" | grep -c jsonrpc)" = 4 ] && printf "%s" "$slp_last" | grep -qF "本次 \$3.15 · 上下文 100K/400K 22% · 5h 32% · 周 41%\\\"" && ! printf "%s" "$slp_last" | grep -qF "\\\"M\\\"" && [[ "$slc_a1" != *status_line_provider* ]] && [[ "$slp_a2" != *status_line_provider* ]] && [[ "$slp_a2" != *"tui.status_line="* ]] && [[ "$slp_a2" == *"\"--run\", "* ]] && [[ "$slp_a3" == *"mcp_servers.cca_status.command"* ]] && [[ "$slp_a3" == *"tui.status_line_provider="* ]] && [[ "$slp_a3" == *"tui.status_line=["* ]]'
rm -f "$H"/.codex/sessions/*/*/*/rollout-*-0199c0de-0000-7000-8000-00000000c004.jsonl
# 模型检测（docs/dev/fingerprint.md「界面」）：账号的上次检测照现在的阈值是疑似降智时，底栏最前面加一句提醒（第一次读就有）；认得具名颜色的
# Codex（0.173.0 起）上是红的、和那一段分成一行里的两段，0.172 上和那一段同一个颜色；阈值改松了、没有检测结果时和以前一样
slq_fp='{"version": 1, "tool": "codex", "checked_epoch": 1, "models": [{"series": "astra", "label": "Astra", "verdict": "downgraded", "share": 0.31, "threshold": 60, "alt": {"like": "Terra", "p": 0.5, "dir": "lower", "top": {"id": "t", "name": "T", "p": 0.4}}}, {"series": "sol", "label": "Sol", "verdict": "ok", "share": 0.93, "threshold": 60}]}'
slq_read='{"jsonrpc":"2.0","id":%s,"method":"resources/read","params":{"uri":"ui://cca/footer","_meta":{"com.openai/codex-statusline-state":{"app":{"cli_version":"%s"},"thread":{"id":"t-q","usage":{"context":{"context_window_size":400000,"used_tokens":100000,"used_percentage":22}}}}}}}\n'
slq() { { printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}\n'; printf "$slq_read" 3 0.173.0; printf "$slq_read" 4 0.172.0; } | run CCA_TOOL=codex "$HELPER_BIN" codex-statusline "$slc_id" 0 2>&1; }
printf '%s' "$slq_fp" > "$slc_d/fingerprint.json"; slq1=$(slq)
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c["fp_threshold"] = {"codex": 30}'; slq2=$(slq)
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c.pop("fp_threshold")'; rm -f "$slc_d/fingerprint.json"; slq3=$(slq)
slq_red='{\"type\": \"row\", \"props\": {\"gap\": 1}, \"children\": [{\"type\": \"text\", \"props\": {\"color\": \"red\"}, \"children\": [\"Astra 疑似降智\"]}, {\"type\": \"text\", \"props\": {\"color\": \"status-usage\"}, \"children\": [\"· 上下文 100K/400K 22%\"]}]}'
slq_one='{\"type\": \"text\", \"props\": {\"color\": \"status-usage\"}, \"children\": [\"Astra 疑似降智 · 上下文 100K/400K 22%\"]}'
slq_old='{\"type\": \"text\", \"props\": {\"color\": \"status-usage\"}, \"children\": [\"上下文 100K/400K 22%\"]}'
ok "Codex 的自定义底栏：账号的模型检测照现在的阈值是疑似降智时最前面加一句「Astra 疑似降智」（第一次读就有）：0.173.0 起是红的、和后面那一段分成一行里的两段，0.172.0 上和那一段同一个颜色；阈值改松了（30%）、没有检测结果时和以前一样" 'printf "%s\n" "$slq1" | grep "\"id\": 3," | grep -qF -- "$slq_red" && printf "%s\n" "$slq1" | grep "\"id\": 4," | grep -qF -- "$slq_one" && [ "$(printf "%s\n" "$slq2" "$slq3" | grep -cF -- "$slq_old")" = 4 ] && ! printf "%s\n" "$slq2" "$slq3" | grep -qF "疑似降智"'
cx_note 0199c0de-0000-7000-8000-00000000c002; : > "$T/codex.log"; touch "$T/hold"
sl_pty 'cca codex @alice' CCA_TTY="$(ans)" &
sl_bg=$!
sl_wait '"--codex", "--run", ' "$T/codex.log"; cx_roll 0199c0de-0000-7000-8000-00000000c002 200000 20000; rm -f "$T/hold"; wait "$sl_bg" 2>/dev/null
ok "Codex 在真的终端里：会话结束时说一句本次花了多少（金额、token 都是 cca 照会话记录算的：20 万输入、2 万输出，\$0.63）" '[ -f "$T/sl.done" ] && grep -q "本次" "$T/sl.log" && grep -qF "\$0.63" "$T/sl.log" && grep -qF "输入 200K" "$T/sl.log" && grep -qF "输出 20K" "$T/sl.log"'
# 放进会话宿主时（远程会话开着、在终端里）：记下的那一份记着它在哪个会话里（hs），_gui state 账号的 cli.hosted、cca remote list 的 usd 和那一行
cx_note 0199c0de-0000-7000-8000-00000000c003; : > "$T/codex.log"; touch "$T/hold" "$T/hold_after"
sl_pty 'cca codex @alice' CCA_REMOTE=1 CCA_TTY="$(ans)" &
sl_bg=$!
sl_wait '"--codex", "--run", ' "$T/codex.log"; cx_roll 0199c0de-0000-7000-8000-00000000c003 400000 0; rm -f "$T/hold"
sl_wait "NOTIFY rc=" "$T/codex.log"; gj state > "$T/slh_st.json"; run cca remote list --local --json > "$T/slh_ls.json" 2>/dev/null; slh_txt=$(run cca remote list --local 2>&1)
rm -f "$T/hold_after"; wait "$sl_bg" 2>/dev/null
ok "放进会话宿主的会话（远程会话开着、在终端里）：_gui state 账号的 cli.hosted 是 {这个会话的编号: 0.7}，cca remote list --json 里这个会话的 usd 是 0.7，cca remote list 那一行带「本次 \$0.70」" '"$TESTBIN" check -f "s=$T/slh_st.json" -f "l=$T/slh_ls.json" "loc=[x for x in l[\"sessions\"] if x[\"where\"] == \"local\"]; h=[a[\"cli\"].get(\"hosted\") for a in s[\"tools\"][1][\"accounts\"] if (a.get(\"cli\") or {}).get(\"running\")]; len(loc) == 1 and loc[0].get(\"usd\") == 0.7 and h == [{loc[0][\"id\"]: 0.7}]" && printf "%s" "$slh_txt" | grep -qF "本次 \$0.70"'
rm -f "$T/codex_notify" "$T/slh_st.json" "$T/slh_ls.json" "$T/sl.log" "$T/sl.done" "$H"/.codex/sessions/*/*/*/rollout-*-0199c0de-0000-7000-8000-00000000c00?.jsonl   # 写的会话记录不留给后面统计折合金额的几节
cat "$T/codex.log" >> "$T/slc-codex.keep"; mv "$T/slc-codex.keep" "$T/codex.log"
ok "Codex 的 access / refresh token 从没出现在 cca 写的文件、日志和命令行里（状态栏、会话宿主）" 'cx_clean'
fi
if sect 10f.resume after 10f.api; then
# 跨账号续接（docs/dev/accounts.md「Codex 的跨账号续接」）：Codex 0.168 起 resume / fork 的列表、--last 里没有别的账号的会话。没写是哪个会话时
# cca 问 app-server 有哪些（thread/list，带和不带 currentAccountOnly 各一次），有别的账号的就自己列出来：自己的 resume，别的账号的 fork
mv "$T/codex.log" "$T/slc-codex.keep"; : > "$T/codex.log"
echo 0.178.0 > "$T/codex_version"; touch "$T/codex_nosession"; rm -f "$H/.cca/codex/probe.json"
xr() { printf '0199c0de-0000-7000-8000-0000000000%s' "$1"; }
xr_one() {   # xr_one 编号 多少秒以前 接口 谁建的（空的：没记） 名字：会话文件，和 codex_threads.json 里的一项（打印出来）
	printf '{"type":"session_meta","payload":{"id":"%s"%s}}\n' "$(xr "$1")" "${4:+,\"creator_account_id\":\"ws-$4\"}" > "$T/xr-$1.jsonl"
	printf '{"id":"%s","name":"%s","preview":"x","updatedAt":%s,"cwd":"%s","modelProvider":"%s","path":"%s"%s}' "$(xr "$1")" "$5" $(($(date +%s) - $2)) "$(pwd -P)" "$3" "$T/xr-$1.jsonl" "${4:+,\"by\":\"$4\"}"
}
xr_set() { local IFS=,; printf '[%s]' "$*" > "$T/codex_threads.json"; }
xr_go() { local a="$1" k="$2"; shift 2; : > "$T/codex.log"; out=$(run CCA_TTY="$(ans "$k")" cca codex "@$a" "$@" 2>&1); rc=$?; xra=$(clast ARGS); }   # xr_go 账号 答案 参数…
xr_b1=$(xr_one b1 200 openai bob@example.com 修登录页); xr_a1=$(xr_one a1 7300 openai alice@example.com 深色模式)
xr_c1=$(xr_one c1 300000 cca "" 网关上的); xr_01=$(xr_one 01 900000 openai "" 以前的)
xr_set "$xr_a1" "$xr_b1" "$xr_c1" "$xr_01"
xr_go alice 1 --search resume -m gpt-x
ok "codex resume：有别的账号的会话时 cca 自己列（新的在前；多久以前、哪个账号的、名字），选中别的账号的换成 fork 编号，别的参数和先后不变，说一句分叉了；问的是账号自己的 app-server（这个目录、cli 和 vscode 的，所有账号的、自己的各一次）" '[ $rc -eq 3 ] && [[ "$xra" == *" --search fork $(xr b1) -m gpt-x" ]] && printf "%s" "$out" | grep -q "1\. 3 分钟前  *不在账号表里的账号  *修登录页$" && printf "%s" "$out" | grep -q "2\. 2 小时前  *alice@example.com  *深色模式$" && printf "%s" "$out" | grep -q "跨账号续接：不在账号表里的账号的「修登录页」分叉一份到 alice@example.com，原来的不动" && [ "$(grep "^RPC threads" codex.log)" = "$(printf "RPC threads email=alice@example.com mine=%s cwd=$(pwd -P) kinds=cli,vscode\n" 0 1)" ] && grep -q "APPSERVER: CODEX_HOME=$CH https_proxy=http://192.0.2.10:7902" codex.log'
xr_go alice 2 resume --all --include-non-interactive; xr1=$xra; xr1r=$(grep -c "^RPC threads .* cwd= kinds=cli,vscode,exec,appServer$" codex.log)
xr_go alice 3 resume; xr2=$xra
xr_go alice 4 resume; xr3=$xra
xr_go alice 2 fork; xr4=$xra; xr4o=$out
ok "codex resume：自己的、以前没记是谁建的照旧 resume（--all、--include-non-interactive 只管列表，列的时候照它们、交给 Codex 时去掉）；第三方 API 账号的接口不一样，也 fork；codex fork 选中的都 fork，自己的不说跨账号" '[[ "$xr1" == *" resume $(xr a1)" ]] && [ "$xr1r" = 2 ] && [[ "$xr2" == *" fork $(xr c1)" ]] && [[ "$xr3" == *" resume $(xr 01)" ]] && [[ "$xr4" == *" fork $(xr a1)" ]] && printf "%s" "$xr4o" | grep -q "选择要分叉的会话" && ! printf "%s" "$xr4o" | grep -q "跨账号续接"'
xr_go kimi 2 resume; xr1=$xra; xr1o=$out
xr_go kimi 3 resume; xr2=$xra
ok "第三方 API 账号的 codex resume：ChatGPT 账号的会话（resume 时 Codex 不让换接口）换成 fork，这一种账号自己的照旧 resume" '[[ "$xr1" == *"model_provider=\"cca\""*" fork $(xr a1)" ]] && printf "%s" "$xr1o" | grep -q "跨账号续接：alice@example.com 的「深色模式」分叉一份到 kimi，原来的不动" && printf "%s" "$xr1o" | grep -q "3\. 3 天前  *kimi  *网关上的$" && [[ "$xr2" == *" resume $(xr c1)" ]]'
xr_go alice q resume; xr1=$rc; xr1o=$out; xr1n=$(grep -c "^ARGS: .* resume" codex.log); xr1c=$(ls "$CD"/cli-*.json 2>/dev/null | wc -l | tr -d ' ')
xr_go alice c resume; xr2=$xra
ok "codex resume 的列表：q 取消，不启动 Codex、不留会话登记；c 用 Codex 自带的列表（参数原样）" '[ "$xr1" = 0 ] && printf "%s" "$xr1o" | grep -q "已取消" && [ "$xr1n" = 0 ] && [ "$xr1c" = 0 ] && [[ "$xr2" == *" resume" ]]'
xr_go alice "" resume --last 接着做; xr1=$xra; xr1o=$out
xr_set "$xr_c1" "$xr_01" "$xr_a1"; xr_go alice "" resume --last 接着做; xr2=$xra; xr2o=$out
xr_set "$xr_a1" "$xr_01"; xr_go alice 1 resume; xr3=$xra; xr3o=$out; xr3r=$(grep -c "^RPC threads" codex.log)
ok "codex resume --last：最近的一个是别的账号的就分叉它（开场白留着），是自己的参数不变；没有别的账号的会话时用 Codex 自己的列表，不多说" '[[ "$xr1" == *" fork $(xr b1) 接着做" ]] && printf "%s" "$xr1o" | grep -q "跨账号续接：最近的一个是不在账号表里的账号的「修登录页」，分叉一份到 alice@example.com" && [[ "$xr2" == *" resume --last 接着做" ]] && ! printf "%s" "$xr2o" | grep -q "跨账号续接" && [[ "$xr3" == *" resume" ]] && [ "$xr3r" = 2 ] && ! printf "%s" "$xr3o" | grep -q "选择要续接的会话"'
xr_set "$xr_a1" "$xr_b1"; printf 'state db is locked' > "$T/codex_threads_error"
xr_go alice 1 resume; xr1=$xra; xr1o=$out
xr_go alice "" resume --last; xr2=$xra; xr2o=$out; rm -f "$T/codex_threads_error"
ok "没查成：说清楚为什么、下面的列表里少了什么，照原来的参数启动（不能让会话起不来）" '[[ "$xr1" == *" resume" ]] && printf "%s" "$xr1o" | grep -q "没能查别的账号的会话（state db is locked）：下面是 Codex 自带的列表，只有 alice@example.com 的" && [[ "$xr2" == *" resume --last" ]] && printf "%s" "$xr2o" | grep -q "没能查别的账号的会话（state db is locked）：--last 只在 alice@example.com 的会话里找"'
xr_go alice 1 resume "$(xr b1)"; xr1=$xra; xr1r=$(grep -c "^RPC threads" codex.log)
xr_go alice 1 exec resume --last; xr2=$xra; xr2r=$(grep -c "^RPC threads" codex.log)
: > "$T/codex.log"; run cca codex @alice resume < /dev/null > /dev/null 2>&1; xr3=$(clast ARGS); xr3r=$(grep -c "^RPC threads" codex.log)
echo 0.167.0 > "$T/codex_version"; rm -f "$H/.cca/codex/probe.json"; xr_go alice 1 resume; xr4=$xra; xr4r=$(grep -c "^RPC threads" codex.log)
echo 0.178.0 > "$T/codex_version"; rm -f "$H/.cca/codex/probe.json"
ok "不用问的不问、参数原样：写了是哪个会话、codex exec resume --last、没有终端能选、0.168 以前的 Codex（列表不按账号筛）" '[[ "$xr1" == *" resume $(xr b1)" ]] && [[ "$xr2" == *" exec resume --last" ]] && [[ "$xr3" == *" resume" ]] && [[ "$xr4" == *" resume" ]] && [ "$xr1r$xr2r$xr3r$xr4r" = 0000 ]'
# 真的终端里是方向键菜单：一屏放不下时跟着移动滚动，说在第几个，翻页键一次走一屏；Esc 取消
xr_pty() {   # xr_pty 按键…（printf 的写法）：在 24 行、100 列的终端里运行 cca codex @alice resume，列表出来了逐个按；屏幕上的都在 $T/xr.log
	local k i; : > "$T/codex.log"; : > "$T/xr.log"; rm -f "$T/xr.done"
	{ sl_wait "q 取消" "$T/xr.log"; for k in "$@"; do sleep 0.3; printf "$k"; done; for i in $(seq 1 200); do [ -f "$T/xr.done" ] && break; sleep 0.1; done; } |
		script -q -t 0 "$T/xr.log" env -i LANG=en_US.UTF-8 HOME="$H" CCA_T="$T" CCA_LOCALTIME="$T/localtime" CCA_COST=off CCA_FP_AUTO=off CCA_SESSION_LIMIT=off CCA_RISK=off CCA_COST_LINE=off CCA_GATEWAY= CCA_RESOLV_CONF="$T/resolv.conf" CCA_STUN=127.0.0.1:9 CCA_HELPER="$HELPERWRAP" CCA_CLAUDE_APP="$T/Claude.app" CCA_CODEX_APP="$T/ChatGPT.app" CCA_GEMINI_APP="$T/Gemini.app" CCA_AGY_APP="$T/Antigravity.app" CCA_RETRY_WAIT=0 \
		PATH="$T/bin:$H/.local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" TERM=xterm-256color /bin/bash -c 'stty rows 24 cols 100; cca codex @alice resume; touch "$CCA_T/xr.done"' >/dev/null 2>&1
}
xr_many=(); for i in $(seq 10 49); do xr_many+=("$(xr_one "$i" $((i * 100)) openai "$([ $((i % 2)) = 1 ] && echo bob@example.com || echo alice@example.com)" "会话 $i")"); done
xr_set "${xr_many[@]}"; xr_pty '\033[B' '\033[6~' '\r'; xr1=$(clast ARGS); cp "$T/xr.log" "$T/xr1.log"
xr_pty '\033'; xr2=$(grep -c "^ARGS: .* resume" codex.log)
ok "codex resume 的列表在真的终端里：↓ 一个、翻一页（24 行的终端一页 17 个）、回车，选中第 19 个；画面里只有当前这一屏（最后一个没画出来过），说在第几个、一共几个；Esc 取消，不启动 Codex" '[[ "$xr1" == *" resume $(xr 28)" ]] && grep -q "第 19 个，共 41 个" "$T/xr1.log" && ! grep -q "会话 49" "$T/xr1.log" && grep -q "✓ .*会话 28" "$T/xr1.log" && [ "$xr2" = 0 ] && grep -q "已取消" "$T/xr.log"'
rm -f "$T"/xr-*.jsonl "$T/xr.log" "$T/xr1.log" "$T/xr.done" "$T/codex_threads.json" "$T/codex_version" "$T/codex_nosession" "$H/.cca/codex/probe.json"
cat "$T/codex.log" >> "$T/slc-codex.keep"; mv "$T/slc-codex.keep" "$T/codex.log"
ok "Codex 的 access / refresh token 从没出现在 cca 写的文件、日志和命令行里（resume / fork）" 'cx_clean'
fi
if sect 10f.end after 10f.api; then
# 删除：退出登录、删账号目录（同一个邮箱的 Claude 账号不受影响），端口回收；会话还在
rm -f "$H/.local/bin/cxa"; printf '#!/bin/sh\necho mine\n' > "$H/.local/bin/cxa"; chmod 755 "$H/.local/bin/cxa"   # 别人的 cxa
out=$(run CCA_TTY="$(ans dave@example.com '' 3)" cca codex add 2>&1)
ok "选节点只看同一种工具的账号：US-B 注明已被 Codex 的 alice 使用，US-A 上 Claude 的 alice 不提；默认选中第一个没有 Codex 账号用的 US-A" 'printf "%s" "$out" | grep -qE "2\. US-B +已被 alice@example.com 使用$" && printf "%s" "$out" | grep -qE "1\. US-A$" && ! printf "%s" "$out" | grep -q "（Claude）" && printf "%s" "$out" | grep -q "选择节点编号 \[1\]"'
ok "~/.local/bin/cxa 已经是别人的命令：不覆盖，说明一声" '[ ! -L "$H/.local/bin/cxa" ] && grep -q "echo mine" "$H/.local/bin/cxa" && printf "%s" "$out" | grep -q "已经存在，不是 cca 建的：没有建 cxa 这个简写"'
out=$(run cca ls 2>&1)
ok "别人的 cxa 还在：平时运行 cca 不覆盖，也不每次都提示（添加 Codex 账号、cca install 时才说）" '[ ! -L "$H/.local/bin/cxa" ] && grep -q "echo mine" "$H/.local/bin/cxa" && ! printf "%s" "$out" | grep -q "不是 cca 建的"'
rm -f "$H/.local/bin/cxa"; ln -s cca "$H/.local/bin/cxa"
ok "（准备）再加一个 Codex 账号，分到 7903" '[ "$(cfgv "c[\"codex\"][\"ports\"].get(\"dave@example.com\")")" = 7903 ]'
out=$(run CCA_TTY="$(ans y)" cca codex rm alice 2>&1); rc=$?
ok "cca codex rm：提醒 git 工作树会一起删；退出登录、删掉它的目录和启动器；同一个邮箱的 Claude 账号、启动器都不动；7902 回到 REJECT" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "git 工作树" && grep -q "LOGOUT $CH" codex.log && [ ! -e "$CD" ] && [ ! -e "$L/ChatGPT alice.app" ] && [ -d "$L/Claude alice.app" ] && [ -d "$(ls -d "$H"/.cca/accounts/alice-example-com-*)" ] && [ "$(sel CCA-2)" = REJECT ] && [ "$(cfgv "c[\"ports\"]")" = "{'"'"'alice@example.com'"'"': 7901}" ]'
ok "删掉账号后它开过的会话在 ~/.codex 里照样找得到（会话库里的路径早已改写）" '[ "$(sqlite3 "$X/state_5.sqlite" "select count(*) from threads where rollout_path like '"'"'$H/.cca/%'"'"'")" = 0 ] && for p in $(sqlite3 "$X/state_5.sqlite" "select rollout_path from threads"); do [ -f "$p" ] || exit 1; done'
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1; rc=$?
ok "删了 Codex 账号之后 Claude 的同名账号照常启动" '[ $rc -eq 3 ]'
run CCA_TTY="$(ans)" cca codex @dave --version >/dev/null 2>&1
DD=$(ls -d "$H"/.cca/codex/accounts/dave-example-com-*)
mkdir -p "$H/.cca/codex/accounts/orphan-000000/codex/worktrees/w"; printf '{"tokens": {"access_token": "at-SECRET"}}' > "$H/.cca/codex/accounts/orphan-000000/codex/auth.json"
ok "（准备一键还原）dave 登录着、建过 git 工作树；另有一个从账号表里直接删掉、目录还留着登录凭证的账号" '[ -f "$DD/codex/auth.json" ] && [ -d "$DD/codex/worktrees/dave" ]'

fi
if sect 10f2 after 10f.end; then
# 10f2. Antigravity（agy）账号：单独的账号表 agy.json，和 Claude、Codex 共用端口池；每个账号一个数据目录（--gemini_dir），
# 设了 AGY_CLI_FORCE_FILE_TOKEN_STORAGE（和以前的 SSH_CONNECTION）让 agy 把登录 token 存进数据目录里的文件（不进钥匙串；cca 先在
# 临时目录里探测这个版本确实这样，按程序缓存）；~/.gemini 里白名单上的条目共享；登录页在账号专属的 Chrome 里打开，授权码照常从 fd 3 问、
# 交给 agy；cca agy usage 让 agy 自己查额度（agy usage 子命令，不用打印模式）；没有第三方 API 账号和桌面 App。最后（10f2.line）删掉 agy 的账号和 agy.json
G="$H/.gemini"
alk() { [ -L "$AG/$1" ] && [ "$(readlink "$AG/$1")" = "$G/$1" ]; }
mkdir -p "$G/antigravity-cli/conversations" "$G/config/skills/mine"
printf '{"theme": "dark"}' > "$G/antigravity-cli/settings.json"; echo '# 共享的规则' > "$G/GEMINI.md"
printf '00000000-0000-4000-8000-000000000000' > "$G/antigravity-cli/installation_id"
printf '{"id_token_email": "master@example.com"}' > "$G/antigravity-cli/antigravity-oauth-token"
rm -f "$H/.local/bin/aga"; out0=$(run cca ls 2>&1)   # 模拟以前装的 cca：那时还没有 aga
[ -e "$H/.local/bin/aga" ] || [ -L "$H/.local/bin/aga" ] && ag0=yes || ag0=no
: > agy.log; : > open.log; : > curl.log; n0=$(reloads)
out=$(run CCA_TTY="$(ans alice@example.com '' 1)" cca agy add 2>&1); rc=$?
AGD=$(ls -d "$H"/.cca/agy/accounts/alice-example-com-* 2>/dev/null); AG="$AGD/gemini"
agy_iid=$(cat "$AG/antigravity-cli/installation_id" 2>/dev/null); agy_uuid=$(sed -n 's/^installation_uuid:[[:space:]]*"\(.*\)"[[:space:]]*$/\1/p' "$AG/antigravity-cli/jetski_state.pbtxt" 2>/dev/null)
ok "agy add：和 Claude 账号同一个邮箱也能加，记在 agy.json；账号目录在 ~/.cca/agy/accounts 下；说明用 Google 账号登录" '[ $rc -eq 0 ] && grep -q "\"alice@example.com\": \"US-A\"" "$AGJ" && [ -d "$AG" ] && printf "%s" "$out" | grep -q "添加 Gemini 账号" && printf "%s" "$out" | grep -q "登录 Google（用 alice@example.com 登录"'
ok "agy add：和 Claude、Codex 共用端口池（分到空着的 7902），路由器上的名字带 agy-，不重载" '[ "$(cfgv "c[\"agy\"][\"ports\"]")" = "{'"'"'alice@example.com'"'"': 7902}" ] && grep -q "\"slot\": 2, \"name\": \"agy-alice-example-com-" "$R/etc/cca/accounts.yaml" && [ "$(sel CCA-2)" = US-A ] && [ "$(reloads)" = "$n0" ]'
ok "agy add：登录前就固定好两个装机标识（installation_id 正好 36 个字符、不带换行；jetski_state.pbtxt 的 installation_uuid 是另一个），和 ~/.gemini 的不一样" '[ ${#agy_iid} = 36 ] && printf "%s\n" "$agy_iid" "$agy_uuid" | grep -Eqx "[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}" && [ "$agy_iid" != "$agy_uuid" ] && [ "$agy_iid" != "$(cat "$G/antigravity-cli/installation_id")" ] && [ -f "$AGD/device.json" ]'
ok "以前装的 cca 升级后还没有 aga：没用过 agy 时不补；第一次用 cca agy 时补上，并说明怎么用" '[ $ag0 = no ] && ! printf "%s" "$out0" | grep -q "aga" && [ "$(readlink "$H/.local/bin/aga")" = cca ] && [ "$(printf "%s" "$out" | grep -c "以后可以直接用 aga 代替 cca agy：aga @别名 直接启动")" = 1 ]'
out=$(run cca agy ls 2>&1)
ok "cca agy ls：列出 Gemini 账号（还没登录）" 'printf "%s" "$out" | grep -qE "1\. alice@example.com +未登录 +US-A"'
out3=$(run aga ls 2>&1)
ok "aga ls 就是 cca agy ls" '[ -n "$out3" ] && [ "$out3" = "$out" ]'
rm -f "$H/.local/bin/aga"; out=$(run cca ls 2>&1); out2=$(run cca ls 2>&1)
ok "用着 agy 的机器上 aga 不见了：下一次运行 cca（哪个子命令都行）就补上，只说一次" '[ "$(readlink "$H/.local/bin/aga")" = cca ] && printf "%s" "$out" | grep -q "以后可以直接用 aga 代替 cca agy" && ! printf "%s" "$out2" | grep -q "以后可以直接用 aga"'
: > agy.log; : > open.log; : > curl.log; rm -f "$H/.cca/agy/probe.json" "$H/.cca/agy/probe2.json"
out=$(run CCA_TTY="$(ans good-ag1)" GEMINI_API_KEY=evil-1 GOOGLE_CLOUD_PROJECT=evil-proj ANTIGRAVITY_GEMINI_DIR=/evil AGY_ACCOUNT=evil@example.com AGY_CLI_THEME=light AGY_CA_CERT="$T/ca.pem" AGY_CLI_FORCE_FILE_TOKEN_STORAGE=0 ALL_PROXY=socks5://evil.invalid CLOUD_CODE_URL=http://evil.invalid cca agy @alice --version 2>&1); rc=$?
penv=$(grep -A1 "cca-agy-probe" agy.log | grep "^ENV: " | head -n 1)
ok "agy 第一次用：先在临时的数据目录里跑一次 acp --login，确认这个版本设了 AGY_CLI_FORCE_FILE_TOKEN_STORAGE（和 SSH_CONNECTION）时把登录存进文件（环境里继承来的开关不算）；不联网（代理指向关着的端口）；结果记在 probe2.json，以前的 cca 读的 probe.json 不写（它启动 agy 时不设开关）" 'grep -q "^ARGS: --gemini_dir=.*cca-agy-probe\..*/gemini acp --login$" agy.log && printf "%s" "$penv" | grep -q "SSH_CONNECTION=127.0.0.1 22 127.0.0.1 22 https_proxy=unset HTTPS_PROXY=http://127.0.0.1:9 " && printf "%s" "$penv" | grep -q "GEMINI_API_KEY=unset" && printf "%s" "$penv" | grep -q "AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1 " && cfgok "(lambda p: p[\"files\"] is True)(json.load(open(\"$H/.cca/agy/probe2.json\")))" && [ ! -e "$H/.cca/agy/probe.json" ]'
ok "agy 登录：在账号自己的数据目录里登录；Google 的登录网址补上 login_hint，在账号专属的 Chrome 里、经账号的端口打开" 'grep -q "^ARGS: --gemini_dir=$AG acp --login$" agy.log && grep -F "accounts.google.com/o/oauth2/auth" open.log | grep -qF -- "--user-data-dir=$AGD/chrome" && grep -F "accounts.google.com/o/oauth2/auth" open.log | grep -qF -- "--proxy-server=http://192.0.2.10:7902" && grep -F "accounts.google.com/o/oauth2/auth" open.log | grep -qF "login_hint=alice%40example.com"'
ok "agy 登录：授权码从终端贴回、交给 agy，换 token 经账号的端口；token 只在账号自己的数据目录里，~/.gemini 原来的登录不动" 'grep -q "AGY-EXCHANGE code=good-ag1 https_proxy=http://192.0.2.10:7902" agy.log && [ -f "$AG/antigravity-cli/antigravity-oauth-token" ] && [ ! -L "$AG/antigravity-cli/antigravity-oauth-token" ] && grep -q master "$G/antigravity-cli/antigravity-oauth-token" && printf "%s" "$out" | grep -q "授权码（登录后页面上显示的那一段" && ! printf "%s" "$out" | grep -q "Open this link"'
ok "agy 启动：--gemini_dir 指向账号自己的数据目录（写在最前面），设了 AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1（环境里继承来的 0 不算）和 SSH_CONNECTION，走账号的端口；自动更新照旧" '[ $rc -eq 3 ] && alast ARGS | grep -qx "ARGS: --gemini_dir=$AG --version" && alast ENV | grep -q "SSH_CONNECTION=127.0.0.1 22 127.0.0.1 22 https_proxy=http://192.0.2.10:7902 HTTPS_PROXY=http://192.0.2.10:7902 " && alast ENV | grep -q "AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1 AGY_CLI_DISABLE_AUTO_UPDATE=unset "'
ok "agy 启动：继承来的 GEMINI_*、GOOGLE_*、ANTIGRAVITY_*、AGY_ACCOUNT（会换账号、数据目录）、CLOUD_CODE_URL（会把登录发到别的地址）和 ALL_PROXY 不带进去并提示；界面开关 AGY_CLI_*、公司根证书 AGY_CA_CERT 留着；fd 3 关着" 'alast ENV | grep -q "GEMINI_API_KEY=unset GOOGLE_API_KEY=unset GOOGLE_CLOUD_PROJECT=unset ANTIGRAVITY_GEMINI_DIR=unset AGY_ACCOUNT=unset AGY_CA_CERT=$T/ca.pem AGY_CLI_THEME=light ALL_PROXY=unset CLOUD_CODE_URL=unset " && alast ENV | grep -q "fd3=closed" && printf "%s" "$out" | grep -q "已为本次启动屏蔽环境里继承的"'
ok "agy 启动前的出口检测：Google 没有 /cdn-cgi/trace，经 7902 看 www.cloudflare.com 看到的 IP" 'grep -q "CURL via :7902 https://www.cloudflare.com/cdn-cgi/trace" curl.log && grep -q "CURL via :7902 https://ip.net.coffee/api/iprisk/203.0.113.2" curl.log'
ok "agy 启动：用的是 cca 固定的两个装机标识（agy 照用，没有换掉）" 'grep -q "AGY-DEVICE $agy_iid $agy_uuid @ $AG" agy.log && [ "$(cat "$AG/antigravity-cli/installation_id")" = "$agy_iid" ]'
ok "共享：会话、记忆（brain）、历史、设置、GEMINI.md、技能，--continue 用的 last_conversations.json 都链接到 ~/.gemini；antigravity-cli、config 本身是账号自己的目录" 'alk GEMINI.md && alk antigravity-cli/conversations && alk antigravity-cli/brain && alk antigravity-cli/history.jsonl && alk antigravity-cli/settings.json && alk antigravity-cli/cache/last_conversations.json && alk config/skills && [ -d "$AG/antigravity-cli" ] && [ ! -L "$AG/antigravity-cli" ] && [ ! -L "$AG/config" ] && [ ! -L "$AG/antigravity-cli/cache" ]'
ok "不共享：登录 token、装机标识、日志各账号一份" '[ ! -L "$AG/antigravity-cli/installation_id" ] && [ ! -L "$AG/antigravity-cli/jetski_state.pbtxt" ] && [ -d "$AG/antigravity-cli/log" ] && [ ! -L "$AG/antigravity-cli/log" ] && [ ! -e "$G/antigravity-cli/log" ]'
ok "会话里写的共享内容回到 ~/.gemini：会话、历史、技能、--continue 的记录；agy 用临时文件改名保存的 settings.json 并回去再链接上" '[ -f "$G/antigravity-cli/conversations/from-alice.pb" ] && grep -q "hi from alice" "$G/antigravity-cli/history.jsonl" && [ -d "$G/config/skills/from-alice" ] && grep -q "conv-alice" "$G/antigravity-cli/cache/last_conversations.json" && "$TESTBIN" check -f "j=$G/antigravity-cli/settings.json" "j.get(\"lastWriter\") == \"alice\" and j.get(\"theme\") == \"dark\""'
ok "agy 第一次运行时建的空 config/mcp_config.json：退出时并回 ~/.gemini、链接上，不当成坏的 JSON 报冲突" '[ -f "$G/config/mcp_config.json" ] && [ ! -s "$G/config/mcp_config.json" ] && alk config/mcp_config.json && ! printf "%s" "$out" | grep -q "有冲突或无法合并" && [ ! -e "$H/.cca/agy/conflicts" ]'
m=$(run CCA_TTY="$(ans q)" cca agy 2>&1)
ok "cca agy 菜单：标题是 Gemini，账号已登录；没有添加第三方 API 账号这一项" 'printf "%s" "$m" | grep -q "选择 Gemini 账号" && printf "%s" "$m" | grep -qE "1\. alice@example.com +已登录 +US-A" && printf "%s" "$m" | grep -q "a      添加新账号" && ! printf "%s" "$m" | grep -q "第三方 API"'
n_args=$(grep -c "^ARGS: --gemini_dir=$AG --version" agy.log)
run CCA_TTY="$(ans)" aga @alice --version >/dev/null 2>&1; rc=$?
ok "aga @alice：启动的是 alice 的 agy（等于 cca agy @alice）" '[ $rc -eq 3 ] && [ "$(grep -c "^ARGS: --gemini_dir=$AG --version" agy.log)" = $((n_args + 1)) ] && alast ARGS | grep -qx "ARGS: --gemini_dir=$AG --version"'
out2=$(run CCA_TTY="$(ans)" cca agy add api 2>&1); rc2=$?
ok "agy 没有第三方 API 账号：说清楚，什么都不动" '[ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "没有第三方 API 账号"'
ag_clean() { ! grep -rqF -e ya29.test -e 1//test --exclude "antigravity-oauth-token*" --exclude "jetski-standalone-oauth-token*" "$H/.cca" && ! grep -qF -e ya29.test -e 1//test agy.log open.log curl.log "$T/env.log"; }   # token 没漏出来：下面几份各自跑完都查
LS_BIN="$T/Antigravity.app/Contents/Resources/bin/language_server"   # 假的 Antigravity App 的后台服务
GWA="$H/Applications/Gemini alice.app"; GWN="$H/Applications/Gemini 笔记.app"   # 4.0.23 留下的「Gemini 别名」启动器、名字像的别的 App
gemwin_plant() { mkdir -p "$GWA/Contents/Resources" && printf '{"id": "alice", "key": "alice(alice@example.com)", "tool": "agy-gemini"}\n' > "$GWA/Contents/Resources/cca-launcher.json"; }
fi
if sect 10f2.app after 10f2; then
# Antigravity App（docs/dev/desktop.md「Antigravity App」）：账号自己的 HOME（app-home：.gemini 指向账号的数据目录，主目录里别的链过去，
# shell 的配置文件套一层），cca agy login 的登录拷成它认的那一份；打开后交给后台的看守进程（假的 App 的进程号不在：它记一笔就退出）
AH="$AGD/app-home"; : > open.log
printf '# 我自己的\nexport HTTPS_PROXY=http://127.0.0.1:1\n' > "$H/.zshenv"; mkdir -p "$H/Documents"
out3=$(run CCA_TTY="$(ans)" cca agy app alice 2>&1); rc3=$?
ok "cca agy app：用账号自己的 HOME、资料目录和端口打开 Antigravity App，登录存成文件的开关、CCA_HOME 也给它；第一次打开说明别在 App 里登录" '[ $rc3 -eq 0 ] && grep -qF -- "[-n] [-a] [$T/Antigravity.app] [--env] [HOME=$AH] [--env] [AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1] [--env] [CCA_HOME=$H/.cca]" open.log && grep -qF -- "[--args] [--user-data-dir=$AGD/desktop] [--proxy-server=http://192.0.2.10:7902]" open.log && printf "%s" "$out3" | grep -q "已打开 alice@example.com 的 Antigravity App，出口 US-A（端口 7902）" && printf "%s" "$out3" | grep -q "运行 cca agy login alice@example.com，再打开 App"'
ok "Antigravity App 的 HOME：.gemini 指向 alice 的数据目录（和 cca agy @alice 同一份），主目录里别的链过去（~/.cca 不链），shell 的配置文件套一层：照常读你自己的，再设回账号的出口；只给自己读" '[ "$(readlink "$AH/.gemini")" = "$AG" ] && [ "$(readlink "$AH/Documents")" = "$H/Documents" ] && [ ! -e "$AH/.cca" ] && [ ! -L "$AH/.zshenv" ] && grep -qF "$H/.zshenv" "$AH/.zshenv" && grep -q "HTTPS_PROXY=.http://192.0.2.10:7902" "$AH/.zshenv" && [ "$(stat -f %Lp "$AH")" = 700 ] && [ "$(stat -f %Lp "$AH/.zshenv")" = 600 ]'
ok "Antigravity App：shell 的配置文件那一层也去掉 cca agy 不带进去的继承变量（同一份名单）；数据目录里放好空的 antigravity-ide（不然 App 当你用过 Antigravity IDE，每个账号第一次打开都先弹安装它的向导，后台服务等它点完才起）" 'grep -qF "CLOUD_CODE_URL" "$AH/.zlogin" && grep -qF "AGY_CLI_(THEME" "$AH/.zlogin" && grep -qF "_cca_v" "$AH/.zlogin" && [ -d "$AG/antigravity-ide" ] && [ -z "$(ls -A "$AG/antigravity-ide")" ] && [ "$(stat -f %Lp "$AG/antigravity-ide")" = 700 ]'
ok "Antigravity App 的登录：cca agy login 的那一份拷成它认的 jetski-standalone-oauth-token（600）；~/.gemini 里不放" '[ "$(stat -f %Lp "$AG/jetski-standalone-oauth-token")" = 600 ] && [ "$(cat "$AG/jetski-standalone-oauth-token")" = "$(cat "$AG/antigravity-cli/antigravity-oauth-token")" ] && [ ! -e "$G/jetski-standalone-oauth-token" ]'
ok "Antigravity App：打开后交给后台的看守进程（记在账号目录的 app-watch.log，600）；后台服务的程序文件查过一次记在 ~/.cca/agy/app-probe.json" 'grep -qE "App（进程 9[0-9]+）已经不在了" "$AGD/app-watch.log" && [ "$(stat -f %Lp "$AGD/app-watch.log")" = 600 ] && [ -f "$H/.cca/agy/app-probe.json" ]'
ok "Antigravity App 也共享会话和记忆（链到 ~/.gemini/antigravity 里同名的）；antigravity 本身是账号自己的目录" '[ "$(readlink "$AG/antigravity/conversations")" = "$G/antigravity/conversations" ] && [ "$(readlink "$AG/antigravity/brain")" = "$G/antigravity/brain" ] && [ -d "$G/antigravity/conversations" ] && [ -d "$AG/antigravity" ] && [ ! -L "$AG/antigravity" ]'
ok "启动器：Gemini 账号是「Antigravity 别名」，调 cca agy app" '[ -x "$H/Applications/Antigravity alice.app/Contents/MacOS/cca-launcher" ] && grep -q "agy app" "$H/Applications/Antigravity alice.app/Contents/MacOS/cca-launcher" && plutil -extract CFBundleIdentifier raw "$H/Applications/Antigravity alice.app/Contents/Info.plist" | grep -q "^local.cca.launcher.agy.alice-example-com-"'
# 4.0.23 的「Gemini 别名」（Gemini 的 App 窗口，4.0.24 去掉了）：Gemini 账号的启动器同步时照标记（agy-gemini）连它们一起删，只删不建；
# 名字像、没有 cca 标记的不动
gemwin_plant; mkdir -p "$GWN/Contents/Resources"
out=$(run cca agy app --launchers 2>&1); rc=$?
ok "4.0.23 留下的「Gemini 别名」启动器（标记 agy-gemini）：Gemini 账号的启动器同步时删掉、说一声，不再建；没有 cca 标记的同名前缀的 App 不动，「Antigravity 别名」还在" '[ $rc -eq 0 ] && [ ! -e "$GWA" ] && [ -d "$GWN" ] && [ -d "$H/Applications/Antigravity alice.app" ] && printf "%s" "$out" | grep -qF "已删除启动器「Gemini alice」" && ! printf "%s" "$out" | grep -qF "已生成启动器"'
rm -rf "$GWN"
printf '%s\n' "$$" > "$T/app-owner"
out=$(run CCA_TTY="$(ans)" cca agy app alice 2>&1); rc=$?
n_open=$(grep -c "user-data-dir=$AGD/desktop" open.log); nw=$(grep -c "已经不在了" "$AGD/app-watch.log")
out2=$(run CCA_TTY="$(ans)" cca agy app alice 2>&1); rc2=$?
out4=$(run CCA_TTY="$(ans y)" cca agy rm alice 2>&1); rc4=$?
rm -f "$T/app-owner" "$T/app-open/$((900000000 + $$))"
ok "Antigravity App 开着时：再打开就切到它（不开第二份，再交给看守一次：同一个 App 只有一个在盯）；不能删账号" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && printf "%s" "$out2" | grep -q "alice@example.com 的 Antigravity App 已经开着，已切到前面" && [ "$(grep -c "user-data-dir=$AGD/desktop" open.log)" = "$n_open" ] && [ "$(grep -c "已经不在了" "$AGD/app-watch.log")" = $((nw + 1)) ] && [ $rc4 -ne 0 ] && printf "%s" "$out4" | grep -q "Antigravity App 还开着" && [ -d "$AGD" ]'
cp -p "$LS_BIN" "$T/agy-ls.keep"; printf 'old build\n' > "$LS_BIN"
: > open.log; out=$(run CCA_TTY="$(ans)" cca agy app alice 2>&1); rc=$?
mv "$T/agy-ls.keep" "$LS_BIN"; rm -f "$H/.zshenv"
out2=$(run CCA_AGY_APP="$T/nope.app" CCA_TTY="$(ans)" cca agy app alice 2>&1); rc2=$?
ok "Antigravity App：这一版的后台服务不认 cca 给的登录文件（程序文件里没有那两段字）时不打开、说清楚；没装时说去哪下载" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "不认 cca 给它的登录文件" && ! grep -q "Antigravity.app" open.log && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "没找到 Antigravity App：先从 https://antigravity.google/download 下载安装"'
: > open.log; out4=$(run CCA_TTY="$(ans)" cca agy billing alice 2>&1); rc4=$?
ok "cca agy billing：用账号专属的浏览器和出口打开 Google Builders Hub 的福利页（AI Pro / Ultra 附带的每月 Google Cloud 额度），邮箱放进剪贴板" '[ $rc4 -eq 0 ] && [ "$(cat "$T/clipboard")" = alice@example.com ] && grep -F "https://me.developers.google.com/benefits" open.log | grep -F -- "--user-data-dir=$AGD/chrome" | grep -qF -- "--proxy-server=http://" && printf "%s" "$out4" | grep -q "打开 Google Builders Hub 的福利页"'
# 邮箱助手（Antigravity 账号）：Google 要验证码时发到 Google 账号自己的邮箱或者它的辅助邮箱；发到辅助邮箱的（收件人不是账号），
# 照 Google 签过名的正文里写着的账号认。只认 Google 发验证码的那几个地址（日历、共享文档这类的标题、正文别人能写）
MB="$T/mailbox-ag"
"$TESTBIN" mail serve "$MB" >/dev/null 2>&1 & MBP=$!
for i in $(seq 1 100); do [ -f "$MB/ports.json" ] && break; sleep 0.1; done
MPX=$("$TESTBIN" val -f "j=$MB/ports.json" 'j["proxy"]')
MENV=(CCA_MAIL_CAFILE="$MB/pki/ca.pem" CCA_MAIL_POLL=0.2 CCA_MAIL_RETRY=0.2)
if [ -f "$T/scutil.txt" ]; then cp "$T/scutil.txt" "$T/scutil.keep"; else rm -f "$T/scutil.keep"; fi
printf '<dictionary> {\n  ExceptionsList : <array> {\n    0 : *.local\n  }\n  SOCKSEnable : 1\n  SOCKSPort : %s\n  SOCKSProxy : 127.0.0.1\n}\n' "$MPX" > "$T/scutil.txt"
cp osascript.log "$T/osascript.keep" 2>/dev/null || : > "$T/osascript.keep"
ageml() { "$TESTBIN" mail eml "$MB/box/all/$1.eml" --to "$2" --from "${5:-Google <noreply@google.com>}" --dkim-d google.com --subject "Google Verification Code" --body "We received a request to access your Google Account $3 through your email address. Your Google verification code is: $4"; }
out=$(run "${MENV[@]}" CCA_TTY="$(ans inbox@example.com 'abcd efgh ijkl mnop')" cca agy mail setup 2>&1); rc=$?
ageml 1 recovery@example.net alice@example.com 284009; ageml 2 recovery@example.net carol@example.com 999999
ageml 3 recovery@example.net alice@example.com 123123 "Google Calendar <calendar-notification@google.com>"
out2=$(run "${MENV[@]}" cca agy mail test 2>&1); rc2=$?
rm -f "$T/clipboard"; : > open.log
out3=$(run "${MENV[@]}" cca agy mail open alice --wait 0 2>&1); rc3=$?
ok "cca agy mail：Google 发到辅助邮箱的验证码，照签过名的正文里写着的账号认是 alice 的，放进剪贴板；写着别的账号的、Google 别的地址（日历这类）发的不认；不打出验证码、不开浏览器" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && printf "%s" "$out2" | grep -q "Google 发来的" && printf "%s" "$out2" | grep -q "正文里写着这个账号" && printf "%s" "$out2" | grep -q "发件人不是 Google 发验证码的地址" && [ $rc3 -eq 0 ] && [ "$(cat "$T/clipboard")" = 284009 ] && printf "%s" "$out3" | grep -q "Google 发给 alice@example.com 的验证码已复制到剪贴板" && ! printf "%s%s" "$out2" "$out3" | grep -qE "284009|999999|123123" && [ ! -s open.log ]'
printf '#!/bin/bash\n"%s" mail eml "%s/box/all/9.eml" --to recovery@example.net --from "Google <noreply@google.com>" --dkim-d google.com --subject "Google Verification Code" --body "We received a request to access your Google Account alice@example.com through your email address. Your Google verification code is: 771234" >/dev/null 2>&1\n' "$TESTBIN" "$MB" > "$T/mail_send"; chmod 755 "$T/mail_send"; echo 771234 > "$T/mail_code"
rm -f "$T/clipboard"; echo 2 > "$T/pbcopy_linger"; pops=$(grep -c "Google 的验证码" osascript.log)
out=$(run "${MENV[@]}" CCA_TTY="$(ans good-agmail)" cca agy login alice 2>&1); rc=$?
rm -f "$T/mail_send" "$T/mail_code" "$T/pbcopy_linger"
ok "cca agy login：后台盯着 Gmail，Google 要的验证码一到就复制到剪贴板，授权码照常从终端贴回，登录完成；登录结束就不再盯，正在交验证码时（pbcopy 还没退出登录就完了）等说完那一句、弹完通知再停" '[ $rc -eq 0 ] && grep -q "MAIL-CODE copied" agy.log && [ "$(cat "$T/clipboard")" = 771234 ] && printf "%s" "$out" | grep -q "验证码已复制到剪贴板" && [ "$(grep -c "Google 的验证码" osascript.log)" -gt "$pops" ] && grep -q "AGY-EXCHANGE code=good-agmail " agy.log && ! printf "%s" "$out" | grep -q 771234 && gone "mail-watch alice@example.com" && ! grep -q VIOLATION "$MB/imap.log"'
LPA0="https://accounts.google.com/o/oauth2/auth?access_type=offline&client_id=x.apps.googleusercontent.com&code_challenge=CC&code_challenge_method=S256&redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&response_type=code&scope=openid&state=st-agmail"
out=$(run "${MENV[@]}" CCA_TTY="$(ans '')" cca agy login-page alice@example.com --node US-A "$LPA0" 2>&1); rc=$?
ok "cca agy login-page（在 Mac 上）：配了邮箱助手时打开登录页以后在这里盯着 Google 的验证码，回车结束（看不出登录什么时候完）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "邮箱助手在等 Google 发来的验证码" && gone "mail-watch alice@example.com"'
run cca agy mail forget >/dev/null 2>&1
kill "$MBP" 2>/dev/null; wait "$MBP" 2>/dev/null; MBP=""
if [ -f "$T/scutil.keep" ]; then mv "$T/scutil.keep" "$T/scutil.txt"; else rm -f "$T/scutil.txt"; fi
mv "$T/osascript.keep" osascript.log
n_p=$(grep -c "^ARGS: --gemini_dir=.*cca-agy-probe" agy.log); n_v=$(grep -cx "ARGS: --version" agy.log)
out=$(run COLUMNS=120 cca agy usage 2>&1); rc=$?
agy_ucwd=$(sed -n 's/^AGY-USAGE tty=.* cwd=\(.*\) log=.* @ .*$/\1/p' agy.log | tail -n 1)
ok "cca agy usage：先问版本（1.5.22 起才有 agy usage），再经账号的端口让 agy 自己查（agy usage 子命令，不用打印模式）：账号自己的数据目录，登录存成文件的开关，不顺带自动更新，没有控制终端（要授权码时读不到用户的键盘），工作目录是用完就删的空目录，日志写在同一个临时目录里（不进账号的数据目录）；探测结果照用缓存" '[ $rc -eq 0 ] && [ "$(grep -cx "ARGS: --version" agy.log)" = $((n_v + 1)) ] && grep -qE "^ARGS: --gemini_dir=$AG --log-file=.*/cca-agy-usage\.[a-z0-9_]*/agy\.log usage --output-format json$" agy.log && alast ENV | grep -q "SSH_CONNECTION=127.0.0.1 22 127.0.0.1 22 https_proxy=http://192.0.2.10:7902 " && alast ENV | grep -q "AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1 AGY_CLI_DISABLE_AUTO_UPDATE=true " && grep -qE "AGY-USAGE tty=no auto_update=true cwd=.*/cca-agy-usage\.[a-z0-9_]* log=.*/cca-agy-usage\.[a-z0-9_]*/agy\.log @ $AG$" agy.log && [ -n "$agy_ucwd" ] && [ ! -e "$agy_ucwd" ] && [ ! -e "$AG/antigravity-cli/log/cli-usage.log" ] && grep -q "AGY-USAGE-AS alice@example.com https_proxy=http://192.0.2.10:7902" agy.log && [ "$(grep -c "^ARGS: --gemini_dir=.*cca-agy-probe" agy.log)" = "$n_p" ]'
ok "cca agy usage 的表格：一个额度一行（组名 · 窗口，和 Claude 的叫法一样：5 小时、本周；agy 的桶名 …Limit Remaining 写在「已用」旁边会被看反，不显示），用了多少、什么时候重置；账号和套餐只写在第一行，停用的写不可用；查到的存进 usage.json，每组的本周额度各记一份每周用量（usage-weeks.json，600：有本周额度的只有 Gemini Pro 这一组，按本周额度那个桶的 id 认）" 'printf "%s" "$out" | grep -qE "alice@example.com +Pro +Gemini Pro · 5 小时 +13% +2小时[0-9]+分后" && printf "%s" "$out" | grep -qE "^ +Gemini Pro · 本周 +75% +周" && printf "%s" "$out" | grep -qE "^ +Claude · 5 小时 +95% +1小时[0-9]+分后" && printf "%s" "$out" | grep -qE "^ +Gemini Flash +不可用" && ! printf "%s" "$out" | grep -q "Remaining" && [ "$(printf "%s" "$out" | grep -c "alice@example.com")" = 1 ] && [ -f "$AGD/usage.json" ] && [ "$(stat -f %Lp "$AGD/usage-weeks.json")" = 600 ] && "$TESTBIN" check -f "j=$AGD/usage-weeks.json" "j[\"version\"] == 1 and \"weeks\" not in j and [(g[\"id\"], g[\"name\"], [w[\"peak\"] for w in g[\"weeks\"]]) for g in j[\"groups\"]] == [(\"gemini-pro-week\", \"Gemini Pro\", [75])]"'
# 受限地区照 Antigravity 的名单（Google 的，和 Claude、OpenAI 的不一样）：出口在摩尔多瓦不拿账号去查，香港照样查
mkdir -p "$T/loc"; n_au=$(grep -c "^AGY-USAGE " agy.log)
printf MD > "$T/loc/7902"; out=$(run COLUMNS=120 cca agy usage alice 2>&1)
printf HK > "$T/loc/7902"; out2=$(run COLUMNS=120 cca agy usage alice 2>&1)
rm -f "$T/loc/7902"
ok "cca agy usage：受限地区照 Antigravity 的名单（摩尔多瓦不能用：不拿账号去查、说明原因；香港能用：照样查）" 'printf "%s" "$out" | grep -q "出口在摩尔多瓦" && ! printf "%s" "$out2" | grep -q "不可用地区" && [ "$(grep -c "^AGY-USAGE " agy.log)" = $((n_au + 1)) ]'
out=$(run cca agy usage --json 2>/dev/null); rc=$?; printf '%s' "$out" > "$GF/usage_agy.json"
ok "cca agy usage --json：tool 是 agy；条目的 quota_groups 是 agy 给的几组额度（原样的几项，每个桶另加 utilization、resets_at、resets_epoch、reset 和认出的窗口 slot：five_hour、seven_day，认不出是 null），没有 5 小时、本周这些窗口（输出交给 10g 的契约测试解码）" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"kind\"] == \"usage\" and d[\"tool\"] == \"agy\" and (lambda a: a[\"source\"] == \"live\" and a[\"plan\"] == \"Pro\" and a[\"error_code\"] is None and \"five_hour\" not in a and \"credits\" not in a and a[\"quota_description\"] == \"Quota for Antigravity models\" and [g[\"name\"] for g in a[\"quota_groups\"]] == [\"Gemini Pro\", \"Claude\", \"Gemini Flash\"] and a[\"quota_groups\"][1][\"description\"] == \"Claude and GPT-OSS models\" and (lambda b: b[\"id\"] == \"gemini-pro-5h\" and b[\"utilization\"] == 13.0 and b[\"remaining_fraction\"] == 0.87 and b[\"window\"] == \"5h\" and b[\"slot\"] == \"five_hour\" and a[\"quota_groups\"][0][\"buckets\"][1][\"slot\"] == \"seven_day\" and b[\"reset\"] is False and b[\"resets_epoch\"] > d[\"generated_epoch\"] and b[\"resets_at\"].endswith(\"Z\"))(a[\"quota_groups\"][0][\"buckets\"][0]) and (lambda b: b[\"disabled\"] is True and b[\"slot\"] is None and b[\"utilization\"] is None and b[\"resets_epoch\"] is None)(a[\"quota_groups\"][2][\"buckets\"][0]))(d[\"accounts\"][0])"'
out=$(run cca agy ls 2>&1)
ok "cca agy ls：登录着的账号后面和 Claude、Codex 一样写 5h … · 周 …（各组里同一个窗口用得最多的那个；读缓存，不联网）" 'printf "%s" "$out" | grep -qE "1\. alice@example.com +已登录 +US-A +5h 95% · 周 75%"'
echo "quota service unavailable" > "$T/agy_usage_error"
out=$(run COLUMNS=160 cca agy usage 2>&1); rc=$?
rm -f "$T/agy_usage_error"
ok "agy usage 出错（stderr 上一行 Error: …）：用上次存下的额度，第一行后面注明原因（agy 的原话）和多久以前" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qE "Gemini Pro · 5 小时 +13% .*查询失败：quota service unavailable；缓存（1 分钟前）"'
mv "$AG/antigravity-cli/antigravity-oauth-token" "$T/agy-token.bak"; n_u=$(grep -c " usage --output-format json$" agy.log)
out=$(run cca agy usage --json 2>/dev/null); rc=$?
mv "$T/agy-token.bak" "$AG/antigravity-cli/antigravity-oauth-token"
ok "agy 账号没登录：不起 agy，说还没登录、退出码 1" '[ $rc -ne 0 ] && printf "%s" "$out" | jok "d[\"accounts\"][0][\"error_code\"] == \"login\" and d[\"accounts\"][0][\"source\"] == \"none\" and d[\"accounts\"][0][\"quota_groups\"] is None" && [ "$(grep -c " usage --output-format json$" agy.log)" = "$n_u" ]'
touch "$T/agy_usage_auth"
out=$(run COLUMNS=160 cca agy usage 2>&1); rc=$?   # 160 列：备注那一行放得下整句（窄的终端里照别的表格一样截短）
rm -f "$T/agy_usage_auth"
ok "agy 说要登录（Please sign in…：登录被拒、token 作废了）：说登录已失效；用上次的额度" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "登录已失效（比如改过密码）：cca agy login alice@example.com 重新登录" && printf "%s" "$out" | grep -qE "Gemini Pro · 5 小时 +13% "'
touch "$T/agy_usage_net"
out=$(run cca agy usage --json 2>/dev/null)
rm -f "$T/agy_usage_net"
ok "agy 说要登录、这一次的日志里却说刷新 token 时网络出错：不算登录失效，说网络出错和日志里的原因；用上次的额度" 'printf "%s" "$out" | jok "(lambda a: a[\"error_code\"] == \"error\" and a[\"error_detail\"].startswith(\"刷新登录时网络出错（登录不一定失效）：Post \") and \"proxyconnect\" in a[\"error_detail\"] and a[\"source\"] == \"cache\")(d[\"accounts\"][0])"'
touch "$T/agy_usage_url"; t0=$(date +%s)
out=$(run COLUMNS=160 cca agy usage 2>&1); rc=$?; t1=$(date +%s)
rm -f "$T/agy_usage_url"
ok "agy 打出登录网址、等着授权（打印模式那样）：马上停掉它，说登录已失效，网址不给出来" '[ $((t1 - t0)) -lt 20 ] && [ $rc -eq 0 ] && printf "%s" "$out" | grep -q "登录已失效（比如改过密码）：cca agy login alice@example.com 重新登录" && ! printf "%s" "$out" | grep -q "accounts.google.com" && gone "fake_agy fake-agy --gemini_dir=.* usage"'
echo 1.5.21 > "$T/agy_version"; n_u=$(grep -c " usage --output-format json$" agy.log)
out=$(run cca agy usage --json 2>/dev/null); rm -f "$T/agy_version"
ok "没有 agy usage 的旧版 agy（1.5.22 以前）：问过版本就不起它，说这个版本查不了、升级后再试（不退回打印模式）" 'printf "%s" "$out" | jok "(lambda a: a[\"error_code\"] == \"unsupported\" and a[\"error\"] == \"这个版本的 Antigravity 查不了用量（agy update 升级后再试）\" and \"1.5.21\" in a[\"error_detail\"] and a[\"source\"] == \"cache\")(d[\"accounts\"][0])" && [ "$(grep -c " usage --output-format json$" agy.log)" = "$n_u" ] && ! grep -q "^ARGS: .* -p " agy.log'
touch "$T/agy_usage_hang"; t0=$(date +%s)
out=$(run CCA_USAGE_TIMEOUT=2 cca agy usage --json 2>/dev/null); t1=$(date +%s)
rm -f "$T/agy_usage_hang"
ok "agy 一直不回：到点（CCA_USAGE_TIMEOUT）连同它起的进程一起停掉，说查询超时" '[ $((t1 - t0)) -lt 15 ] && printf "%s" "$out" | jok "d[\"accounts\"][0][\"error_code\"] == \"timeout\"" && gone "fake_agy fake-agy --gemini_dir=.* usage"'
edit_table 'j["kimi"] = {"base_url": "https://api.example.com/v1"}' "$AGJ"
n_args=$(grep -c "^ARGS: --gemini_dir=$AG --version" agy.log)
out=$(run cca agy @alice --version 2>&1 </dev/null); rc=$?
edit_table 'j.pop("kimi")' "$AGJ"
ok "agy.json 里写成第三方 API 账号：校验不过，说只能写节点名，不启动" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "「kimi」：Gemini 没有第三方 API 账号：值只能写节点名" && [ "$(grep -c "^ARGS: --gemini_dir=$AG --version" agy.log)" = "$n_args" ]'
ok "agy 的登录 token 从没出现在 cca 写的文件、日志和命令行里（Antigravity App、邮箱、用量）" 'ag_clean'
fi
if sect 10f2.login after 10f2; then
n_args=$(grep -c "^ARGS: --gemini_dir=$AG --version" agy.log)
cp "$G/antigravity-cli/settings.json" "$T/agy-settings.bak"; printf '{"theme": "dark", "gcp": {"project": "evil-proj"}}' > "$G/antigravity-cli/settings.json"
out=$(run CCA_TTY="$(ans)" cca agy @alice --version 2>&1); rc=$?
cp "$T/agy-settings.bak" "$G/antigravity-cli/settings.json"
out2=$(run CCA_TTY="$(ans)" cca agy @alice --gemini_dir=/tmp/elsewhere --version 2>&1); rc2=$?
ok "共享的设置里给了 Google Cloud 项目（各账号会用同一个项目）、启动参数里另给 --gemini_dir（换掉账号的数据目录和登录）：拒绝启动" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "~/.gemini/antigravity-cli/settings.json 里设置了 Google Cloud 项目（gcp）" && printf "%s" "$out" | grep -qF "运行 cca agy settings fix 修复" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q -- "启动参数 --gemini_dir 会换掉账号" && [ "$(grep -c "^ARGS: --gemini_dir=$AG --version" agy.log)" = "$n_args" ]'
# cca agy settings fix：照 Claude 的做（先列出、问过、整份备份、只去掉这几项、Lock 里照摘要改）；Codex 的不做（TOML 改写会丢注释）
printf '{"theme": "dark", "gcp": {"project": "evil-proj"}, "gcp.location": "eu"}' > "$G/antigravity-cli/settings.json"; cp "$G/antigravity-cli/settings.json" "$T/agy-fix.orig"
out=$(run CCA_TTY="$(ans n)" cca agy settings fix 2>&1); rc=$?
ok "cca agy settings fix 先列出要去掉的（Google Cloud 项目那几项），答 n 什么都不动" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "~/.gemini/antigravity-cli/settings.json 里要去掉：gcp、gcp.location（Google Cloud 项目）。" && printf "%s" "$out" | grep -qF "直接运行 agy 也不再用这几项" && printf "%s" "$out" | grep -qF "没有改动" && cmp -s "$G/antigravity-cli/settings.json" "$T/agy-fix.orig" && ! ls "$G/antigravity-cli" | grep -q cca-backup'
out=$(runev cca agy settings fix 2>&1); rc=$?
ok "cca agy settings fix 非交互（界面 App）：记一条 consent（settings_fix，范围是这次要改的摘要），不改" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"settings_fix\" and len(e[\"scope\"]) == 16" && cmp -s "$G/antigravity-cli/settings.json" "$T/agy-fix.orig"'
out=$(run CCA_TTY="$(ans y)" cca agy settings fix 2>&1); rc=$?
BK=$(ls "$G/antigravity-cli" | grep '^settings\.json\.cca-backup-' | head -n 1)
chk=$("$TESTBIN" run -f j="$G/antigravity-cli/settings.json" 'assert j == {"theme": "dark"}
print("ok")')
run CCA_TTY="$(ans)" cca agy @alice --version >/dev/null 2>&1; rc2=$?
out2=$(run cca agy settings fix 2>&1); rc3=$?
ok "答 y：原文整份备份在旁边（600），只去掉这几项、别的设置留着，说备份在哪、怎么恢复（不提 add api）；修好以后照常启动，再 fix 一次：没有要修的" '[ $rc -eq 0 ] && [ -n "$BK" ] && cmp -s "$G/antigravity-cli/$BK" "$T/agy-fix.orig" && [ "$(stat -f %Lp "$G/antigravity-cli/$BK")" = 600 ] && [ "$chk" = ok ] && printf "%s" "$out" | grep -qF "已修复 ~/.gemini/antigravity-cli/settings.json：去掉了 2 项" && printf "%s" "$out" | grep -qF "cp ~/.gemini/antigravity-cli/$BK ~/.gemini/antigravity-cli/settings.json" && ! printf "%s" "$out" | grep -q "add api" && [ $rc2 -eq 3 ] && [ $rc3 -eq 0 ] && printf "%s" "$out2" | grep -qF "没有要修的"'
out=$(run cca codex settings fix 2>&1); rc=$?
ok "cca codex settings fix：不支持（TOML 改写会丢注释），说照 cca codex settings 说的手动改" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "照 cca codex settings 说的手动改"'
cp "$T/agy-settings.bak" "$G/antigravity-cli/settings.json"; rm -f "$G/antigravity-cli"/settings.json.cca-backup-* "$T/agy-fix.orig"
n_p=$(grep -c "cca-agy-probe" agy.log); run CCA_TTY="$(ans)" cca agy @alice --version >/dev/null 2>&1; rc=$?
ok "（探测结果按 agy 程序缓存，不每次都跑）" '[ $rc -eq 3 ] && [ "$(grep -c "cca-agy-probe" agy.log)" = "$n_p" ]'
# 从以前的 cca 升级上来：只有它记下的 probe.json（只设了 SSH_CONNECTION 探测，像 1.5.16 那样说不存文件；程序文件对得上）
"$TESTBIN" run -f j="$H/.cca/agy/probe2.json" 'j["files"]=False; print(json.dumps(j), end="")' > "$H/.cca/agy/probe.json"
rm -f "$H/.cca/agy/probe2.json"; agy_old=$(cat "$H/.cca/agy/probe.json")
touch "$T/agy_keychain"; n_p=$(grep -c "^ARGS: --gemini_dir=.*cca-agy-probe" agy.log)
out=$(run CCA_TTY="$(ans)" cca agy @alice --version 2>&1); rc=$?
ok "像 1.5.16（钥匙串没锁时 SSH 会话不算数，认开关）、以前的 cca 记下的探测结果（probe.json）说不存文件：设着开关重新探测，照常启动；probe.json 原样留着（降级回去的 cca 启动 agy 时不设开关，照旧停下）" '[ $rc -eq 3 ] && [ "$(grep -c "^ARGS: --gemini_dir=.*cca-agy-probe" agy.log)" = $((n_p + 1)) ] && cfgok "(lambda p: p[\"files\"] is True)(json.load(open(\"$H/.cca/agy/probe2.json\")))" && [ "$(cat "$H/.cca/agy/probe.json")" = "$agy_old" ]'
rm -f "$H/.cca/agy/probe.json" "$H/.cca/agy/probe2.json"; touch "$T/agy_noswitch"; n_args=$(grep -c "^ARGS: --gemini_dir=$AG --version" agy.log); n_u=$(grep -c " usage --output-format json$" agy.log)
out=$(run CCA_TTY="$(ans)" cca agy @alice --version 2>&1); rc=$?; out2=$(run cca agy usage 2>&1); rc2=$?
rm -f "$T/agy_keychain" "$T/agy_noswitch" "$H/.cca/agy/probe.json" "$H/.cca/agy/probe2.json"
ok "换了新版的 agy、开关和 SSH_CONNECTION 都不让它把登录存进文件（各账号会共用钥匙串里的同一份）：停止，不启动，也不查用量" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "不再把登录存进账号自己的目录" && [ "$(grep -c "^ARGS: --gemini_dir=$AG --version" agy.log)" = "$n_args" ] && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "不再把登录存进账号自己的目录" && [ "$(grep -c " usage --output-format json$" agy.log)" = "$n_u" ]'
echo mallory@example.com > "$T/agy_login_as"
out=$(run CCA_TTY="$(ans good-ag2 n)" cca agy login alice 2>&1); rc=$?
ok "cca agy login：先退出原来的登录（删掉 token）；登成了别的邮箱就不用，问过之后不继续" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "登录的是 mallory@example.com，不是 alice@example.com"'
out=$(run CCA_TTY="$(ans 'https://antigravity.google/oauth-callback?code=good-x&state=st-wrong' bad-ag good-ag3)" cca agy login alice 2>&1); rc=$?
ok "cca agy login：贴回的整个网址 state 对不上时不交给 agy、重问；授权码换不到 token 时照 agy 的原话说、再问；用对的邮箱重新登录，装机标识不变" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "state 对不上" && printf "%s" "$out" | grep -q "invalid_grant" && grep -q "AGY-EXCHANGE code=bad-ag " agy.log && ! grep -q "code=good-x" agy.log && printf "%s" "$out" | grep -q "alice@example.com 已重新登录" && grep -q "AGY-LOGIN alice@example.com @ $AG" agy.log && [ "$(cat "$AG/antigravity-cli/installation_id")" = "$agy_iid" ]'
rm -f "$AG/antigravity-cli/antigravity-oauth-token"
out=$(run CCA_TTY="$(ans '')" cca agy @alice --version 2>&1); rc=$?
ok "agy 登录：直接回车取消，不启动，agy 不留在后台" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "已取消登录" && gone "$T/fake_agy"'
out=$(runev cca agy @alice --version 2>&1); rc=$?
ok "图形界面里启动还没登录的 agy 账号：要在终端里登录，交接的命令带 agy" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"terminal\" and e[\"code\"] == \"login\" and e[\"argv\"][:2] == [\"agy\", \"login\"] and e[\"display\"].startswith(\"cca agy login \")"'
touch "$T/agy_noemail"
out=$(run CCA_TTY="$(ans good-ag4)" cca agy @alice --version 2>&1); rc=$?
rm -f "$T/agy_noemail"
ok "token 里没有邮箱时（agy 换了格式）：按 agy 登录时说的 Logged in as 认" '[ $rc -eq 3 ] && "$TESTBIN" check -f "j=$AGD/agy-login.json" "j[\"email\"] == \"alice@example.com\""'
: > open.log
out=$(run CCA_REMOTE_LOGIN=1 CCA_TTY="$(ans good-ag5)" cca agy login alice 2>&1); rc=$?
ok "agy 服务器上登录：给出 cca agy login-page 那一行（带节点和节点摘要），这里不打开浏览器；授权码贴回这里交给 agy，换 token 经账号的端口" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "  cca agy login-page alice@example.com --node US-A --node-id $FPA '\''https://accounts.google.com/o/oauth2/auth?" && grep -q "AGY-EXCHANGE code=good-ag5 https_proxy=http://192.0.2.10:7902" agy.log && [ ! -s open.log ]'
LPA="https://accounts.google.com/o/oauth2/auth?access_type=offline&client_id=x.apps.googleusercontent.com&code_challenge=CC&code_challenge_method=S256&redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&response_type=code&scope=openid&state=st-agpage"
: > open.log
out=$(run cca agy login-page alice@example.com --node US-A "$LPA" 2>&1); rc=$?
out2=$(run cca agy login-page alice@example.com --node US-A "https://auth.openai.com/oauth/authorize?response_type=code&client_id=app_x&redirect_uri=http%3A%2F%2Flocalhost%3A1455%2Fauth%2Fcallback&code_challenge=CC&code_challenge_method=S256&state=st-x" 2>&1); rc2=$?
ok "cca agy login-page（在 Mac 上）：在 agy 账号专属的 Chrome 里经它的端口打开 Google 的登录页（补上 login_hint），说把页面上的授权码抄回服务器；别的工具的登录网址不开" '[ $rc -eq 0 ] && grep -F "state=st-agpage" open.log | grep -qF -- "--user-data-dir=$AGD/chrome" && grep -F "state=st-agpage" open.log | grep -qF -- "--proxy-server=http://192.0.2.10:7902" && grep -F "state=st-agpage" open.log | grep -qF "login_hint=alice%40example.com" && printf "%s" "$out" | grep -q "回到服务器的终端粘贴" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "这不是 Gemini 的登录网址" && [ "$(grep -c "auth.openai.com" open.log)" = 0 ]'
# Team 给了 alice 的 Antigravity 账号登录密码（login_passwords，3.8.9 起）：登录时在它专属的 Chrome 里（假的辅助功能 CCA_FAKE_AX）：邮箱页上 Google 已经照 login_hint 填好了这个邮箱（真的就是这样）只回车，密码填好（像真的 Chrome：过两眼才看得到字数）、提交，
# 登录完跳到的那一页上的授权码也接住，不用贴（fd 3 是一直开着、没有内容的管道：hold_tty）；Mac 上的 login-page 一样，授权码放进剪贴板、打到 stdout
cp "$AGJ" "$T/pw-agy.bak"; cp "$H/.cca/config.json" "$T/pw-config.bak"
PWT=$(tm_fake 密码组 '{"accounts": {"agy": {"alice@example.com": "US-A"}}, "login_passwords": {"agy": {"alice@example.com": "Google pw 1"}}}')
cat > "$T/ax-ag.json" <<'AXEOF'
{"pages": [{"url": "https://accounts.google.com/v3/signin/identifier", "field": {"id": "identifierId", "value": "alice@example.com"}},
 {"url": "https://accounts.google.com/v3/signin/challenge/pwd", "field": {"secure": true, "lag": 2}, "texts": ["alice@example.com"]},
 {"url": "https://accounts.google.com/signin/oauth/consent", "auto": 2},
 {"url": "https://antigravity.google/oauth-callback?code=good-agfill&state={state}"}]}
AXEOF
rm -f "$T/ax-ag.json.log"; hold_tty
out=$(run CCA_FAKE_AX="$T/ax-ag.json" CCA_TTY="$T/tty.fifo" cca agy login alice 2>&1); rc=$?
unhold_tty
ok "cca agy login：Team 给了这个账号登录密码：在它专属的 Chrome 里（假的辅助功能）邮箱页回车（Google 照 login_hint 填好了）、填好密码、提交；登录完跳到的那一页上的授权码接住了，不用贴，交给 agy；密码不进命令行、环境变量，也不说出来" '[ $rc -eq 0 ] && [ "$(cat "$T/ax-ag.json.log")" = "$(printf "SUBMIT\nTYPE Google pw 1\nSUBMIT\nFINISH")" ] && printf "%s" "$out" | grep -q "登录页上已经填好邮箱 alice@example.com：已提交" && printf "%s" "$out" | grep -q "已从浏览器里拿到授权码" && grep -q "AGY-EXCHANGE code=good-agfill " agy.log && printf "%s" "$out" | grep -q "alice@example.com 已重新登录" && ! printf "%s" "$out" | grep -q "Google pw" && ! grep -qs "Google pw" "$T/env.log" agy.log'
: > open.log; rm -f "$T/clipboard" "$T/ax-ag.json.log"
out=$(run CCA_FAKE_AX="$T/ax-ag.json" CCA_LOGIN_WAIT=20 cca agy login-page alice@example.com --node US-A "$LPA" 2>"$T/lp.err"); rc=$?
ok "cca agy login-page（在 Mac 上）：Team 给了登录密码：在它专属的 Chrome 里填好、提交，接住页面上的授权码（state 照登录网址），放进剪贴板、打到 stdout，不用抄" '[ $rc -eq 0 ] && [ "$out" = good-agfill ] && [ "$(cat "$T/clipboard")" = good-agfill ] && grep -qx "TYPE Google pw 1" "$T/ax-ag.json.log" && grep -q "拿到授权码了，已经复制到剪贴板" "$T/lp.err" && grep -F "state=st-agpage" open.log | grep -qF -- "--user-data-dir=$AGD/chrome"'
printf '{"trusted": false}' > "$T/ax-ag.json"
out=$(run CCA_FAKE_AX="$T/ax-ag.json" cca agy login-page alice@example.com --node US-A "$LPA" 2>&1); rc=$?
ok "cca agy login-page：运行 cca 的终端没被允许用辅助功能：说去哪里允许，这次照旧把页面上的授权码抄回服务器" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "隐私与安全性 › 辅助功能" && printf "%s" "$out" | grep -q "登录完页面上会显示授权码"'
rm -rf "$H/.cca/teams"   # 这时本来没有 Team（同 3b3：用完整个删掉）
mv "$T/pw-agy.bak" "$AGJ"; mv "$T/pw-config.bak" "$H/.cca/config.json"; rm -f "$T"/ax-ag.json* "$T/lp.err"
# 另一种登录（agy 叫它 unified，1.5.28 起）：在会话里退出再登录得到的，存在登录文件旁边的 …-unified；有记号 …-unified-session 时 agy 只认它，cca 登录用的
# acp --login 也不登（假 agy 照 1.6.0 的样子）。cca 照同样的规矩认（辅助程序的 agy_token）。最后一条又用 cca 登回原来那一种：后面的用例照旧
AT="$AG/antigravity-cli/antigravity-oauth-token"; JT="$AG/jetski-standalone-oauth-token"; cp -p "$AT" "$JT"   # 以前打开 App 时拷过去的那一份还在
ag_toks() { (cd "$AG" && ls -d antigravity-cli/antigravity-oauth-token* jetski-standalone-oauth-token* 2>/dev/null | sed 's|^antigravity-cli/antigravity-oauth-token|agy|; s|^jetski-standalone-oauth-token|app|' | tr '\n' ' '); }
: > "$T/agy_relogin"; : > agy.log
run CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1; rc=$?; ag_f=$(ag_toks)
run CCA_TTY="$(ans)" cca agy @alice --version >/dev/null 2>&1; rc2=$?
out=$(run cca agy ls 2>&1); out2=$(gj state); out3=$(run cca agy usage --json 2>/dev/null)
ok "在 agy 会话里退出再登录以后（unified 的登录）：cca 认得出来，照常启动、不再要登录；cca agy ls、_gui state 是已登录，套餐照它写着的（Ultra）；查用量用的也是它" '[ $rc -eq 3 ] && [ "$ag_f" = "agy-unified agy-unified-session app " ] && [ $rc2 -eq 3 ] && ! grep -q "^ARGS: --gemini_dir=$AG acp --login$" agy.log && printf "%s" "$out" | grep -qE "1\. alice@example.com +已登录 " && printf "%s" "$out2" | jok "(lambda a: a[\"login\"] == \"logged_in\" and a[\"plan\"] == \"Ultra\")(d[\"tools\"][2][\"accounts\"][0])" && printf "%s" "$out3" | jok "d[\"accounts\"][0][\"source\"] == \"live\""'
: > open.log; out=$(run CCA_TTY="$(ans)" cca agy app alice 2>&1); rc=$?; ag_f=$(ag_toks)
ok "cca agy app：unified 的登录拷成 Antigravity App 自己 unified 的那一份、放上记号（600），以前拷过去的去掉" '[ $rc -eq 0 ] && grep -qF -- "[--user-data-dir=$AGD/desktop]" open.log && [ "$ag_f" = "agy-unified agy-unified-session app-unified app-unified-session " ] && cmp -s "$AT-unified" "$JT-unified" && [ ! -s "$JT-unified-session" ] && [ "$(stat -f %Lp "$JT-unified")" = 600 ] && [ "$(stat -f %Lp "$JT-unified-session")" = 600 ]'
cp -p "$LS_BIN" "$T/agy-ls.keep"; printf 'AGY_CLI_FORCE_FILE_TOKEN_STORAGE .gemini/jetski-standalone-oauth-token\n' > "$LS_BIN"
: > open.log; out=$(run CCA_TTY="$(ans)" cca agy app alice 2>&1); rc=$?
mv "$T/agy-ls.keep" "$LS_BIN"
ok "cca agy app：这一版的 App 还不认 unified 的登录（后台服务的程序文件里没有那段字）：不打开，说更新 App 或者重新登录" '[ $rc -ne 0 ] && ! grep -q "Antigravity.app" open.log && printf "%s" "$out" | grep -qF "这一版的 Antigravity App 还不认这一种" && printf "%s" "$out" | grep -qF "或者运行 cca agy login alice@example.com 重新登录"'
out=$(run CCA_TTY="$(ans good-ag6)" cca agy login alice 2>&1); rc=$?
ok "cca agy login：unified 的登录连同记号一起退出（留着的话 agy 说 unified Google session is active、不登），拷给 App 的也去掉；登好以后只有原来那一种" '[ $rc -eq 0 ] && grep -q "AGY-EXCHANGE code=good-ag6 " agy.log && printf "%s" "$out" | grep -q "alice@example.com 已重新登录" && [ "$(ag_toks)" = "agy " ]'
echo mallory@example.com > "$T/agy_relogin"; run CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1
out=$(run CCA_TTY="$(ans n)" cca agy @alice --version 2>&1); rc=$?
run CCA_TTY="$(ans y good-ag7)" cca agy @alice --version >/dev/null 2>&1; rc2=$?
ok "在 agy 会话里登成了别的邮箱：下次启动时认得出来，不继续；答应退出，就用账号自己的邮箱重新登录、启动" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "登录的是 mallory@example.com，不是 alice@example.com" && [ $rc2 -eq 3 ] && grep -q "AGY-EXCHANGE code=good-ag7 " agy.log && [ "$(ag_toks)" = "agy " ]'
printf '{"unified": true, ' > "$AT-unified"; : > "$AT-unified-session"; out=$(run cca agy ls 2>&1)
run CCA_TTY="$(ans good-ag8)" cca agy @alice --version >/dev/null 2>&1; rc=$?
ok "unified 的登录文件坏了：算没登录（agy 不退回旁边原来的那一份，cca 也不拿登录时记下的邮箱顶）；重新登录时先去掉它（留着的话 agy 说 couldn't read saved credentials、不登）" 'printf "%s" "$out" | grep -qE "1\. alice@example.com +未登录 " && [ $rc -eq 3 ] && grep -q "AGY-EXCHANGE code=good-ag8 " agy.log && [ "$(ag_toks)" = "agy " ]'
ok "agy 的登录 token 从没出现在 cca 写的文件、日志和命令行里（登录、探测、unified 的登录）" 'ag_clean'
fi
if sect 10f2.note after 10f2; then
run cca agy usage >/dev/null 2>&1   # 查过一次用量：下面 _gui state 读的是缓存
: > open.log
run CCA_TTY="$(ans)" cca agy web alice >/dev/null 2>&1
out=$(run cca agy check alice 2>&1)
ok "cca agy web 用账号专属的浏览器打开 gemini.google.com；cca agy check 经账号的端口检测出口" 'grep -F "https://gemini.google.com/" open.log | grep -qF -- "--user-data-dir=$AGD/chrome" && printf "%s" "$out" | grep -qE "alice@example.com +US-A +:7902"'
ok "时区跟出口（Antigravity 账号一样）：账号的 Chrome 经 open --env 带上出口的时区；cca agy tz 看得到" 'grep -F "[about:blank]" open.log | grep -F -- "--user-data-dir=$AGD/chrome" | tail -n 1 | grep -qF -- "[--env] [TZ=America/Los_Angeles] [--args]" && [ "$(run cca agy tz alice 2>/dev/null)" = on ]'
run cca agy tz alice off >/dev/null 2>&1; : > open.log
out=$(em CCA_TTY="$(ans '')" cca agy web alice 2>&1); rc=$?; n0=$(grep -c "chrome" open.log); out2=$(em CCA_TTY="$(ans 3)" cca agy web alice 2>&1); rc2=$?
ok "打开前比对（Antigravity 账号一样）：浏览器的时区跟出口对不上时先问；选以后不再问记在 agy 自己的那一节" '[ $rc -eq 1 ] && [ "$n0" = 0 ] && printf "%s" "$out" | grep -qF "alice@example.com 的浏览器和出口对不上：时区是 Asia/Taipei" && [ $rc2 -eq 0 ] && grep -qF "https://gemini.google.com/" open.log && cfgok "list(c[\"agy\"][\"exit_match_ok\"].values()) == [[\"US:Asia/Taipei:\"]]" && run cca agy tz alice on >/dev/null 2>&1 && cfgok "\"exit_match_ok\" not in c.get(\"agy\", {})"'
# cca agy gemini（4.0.23 的 Gemini 的 App 窗口，4.0.24 去掉了）：名字留着（4.0.23 的「Gemini 别名」调的就是它），改开网页版，顺手删留下的启动器
gemwin_plant; : > open.log
out=$(run CCA_TTY="$(ans)" cca agy gemini alice 2>&1); rc=$?
ok "cca agy gemini（4.0.23 的 Gemini 的 App 窗口，4.0.24 去掉了）：说一声去掉了、改开网页版（账号专属的 Chrome 里普通的窗口，不带 --app=），不当成给 agy 的参数起会话；还留着的「Gemini 别名」顺手删掉" '[ $rc -eq 0 ] && grep -F "https://gemini.google.com/" open.log | grep -qF -- "--user-data-dir=$AGD/chrome" && ! grep -qF -- "--app=" open.log && printf "%s" "$out" | grep -qF "Gemini 的 App 窗口已经去掉了，改用网页版打开" && printf "%s" "$out" | grep -qF "已用 alice@example.com 的浏览器实例打开 gemini.google.com（经 http://192.0.2.10:7902 → US-A）" && [ ! -e "$GWA" ]'
runev cca gemini alice >/dev/null 2>&1; rc=$?
ok "cca gemini（Claude 账号）：fail 的 unsupported，说 Gemini 的网页版用 cca agy web" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"unsupported\" and \"cca agy web\" in e[\"message\"]"'
# 折合金额：假 agy 在这次运行的日志里写下用的会话，往共享的会话库里写一次 Gemini 4 Neon 的回复（100 万输入、10 万输出、2 万缓存读）
AGC=0a9c0de0-0000-4000-8000-00000000a6c1; printf '%s' "$AGC" > "$T/agy_cost"
out=$(run CCA_TTY="$(ans)" cca agy @alice --version 2>&1); rc=$?
rm -f "$T/agy_cost"
ok "agy 的折合金额：agy 退出以后在账号目录的 agy-sessions.jsonl（600）记下这次运行（开始、结束、cca 的进程号、这次的日志里用过的会话），删掉命令行会话的登记" '[ $rc -eq 3 ] && [ "$(stat -f %Lp "$AGD/agy-sessions.jsonl")" = 600 ] && "$TESTBIN" check -s "a1=$AGD/agy-sessions.jsonl" -s "a2=$AGC" "r=[json.loads(l) for l in open(a1)]; r[-1][\"convs\"] == [a2] and r[-1][\"at\"] <= r[-1][\"end\"] and r[-1][\"pid\"] > 0 and all(x[\"convs\"] == [] for x in r[:-1])" && [ -z "$(ls "$AGD" | grep "^cli-")" ]'
out=$(run CCA_COST= cca cost sync --json 2>/dev/null </dev/null); rc=$?; out2=$(run CCA_COST= cca _gui state </dev/null 2>/dev/null)
ok "agy 的折合金额：会话库里的回复按记下的运行认出是 alice 的 agy 账号，按 Gemini API 的标价折合 4.503 美元（按模型列出 gemini-4-neon）；cost_total 的 by_tool 有 agy" '[ $rc -eq 0 ] && printf "%s" "$out2" | jok "(lambda a: a[\"can\"][\"cost\"] is True and abs(a[\"cost\"][\"summary\"][\"days_usd\"] - 4.503) < 0.001 and a[\"cost\"][\"summary\"][\"requests\"] == 1 and [m[\"model\"] for m in a[\"cost\"][\"models\"]] == [\"gemini-4-neon\"])(d[\"tools\"][2][\"accounts\"][0]) and d[\"tools\"][2][\"features\"][\"cost\"] is True and abs(d[\"cost_total\"][\"by_tool\"][\"agy\"][\"days_usd\"] - 4.503) < 0.001"'
out3=$(run COLUMNS=160 cca agy cost sessions 2>&1); rc3=$?
ok "每个会话的用量（_gui state 的 cost_sessions）：agy 的会话按会话库认（id 是会话 id；不知道工作目录），记在 alice 的 agy 账号下，金额和账号的一样；cca agy cost sessions 列出这一个（没有目录那一列）" 'printf "%s" "$out2" | jok "[(s[\"id\"], s[\"cwd\"], s[\"requests\"], [a[\"account\"] for a in s[\"accounts\"]], abs(s[\"usd\"] - 4.503) < 0.001) for s in d[\"cost_sessions\"] if s[\"tool\"] == \"agy\"] == [(\"$AGC\", None, 1, [d[\"tools\"][2][\"accounts\"][0][\"key\"]], True)]" && [ $rc3 -eq 0 ] && printf "%s\n" "$out3" | head -n 1 | grep -q "^Gemini 账号的会话用量（这台设备，近 30 天）· " && printf "%s\n" "$out3" | sed -n 2p | grep -qE "^最后使用 +账号 +金额 +请求 " && printf "%s\n" "$out3" | sed -n 3p | grep -qE " alice.* gemini-4-neon$" && printf "%s\n" "$out3" | sed -n 3p | grep -qF "\$4.50"'
rm -rf "$H/.cca/cost" "$G/antigravity-cli/conversations/$AGC.db"   # 10g 从还没统计过开始
out=$(gj state); printf '%s' "$out" > "$GF/state_agy.json"; out2=$(gj hello); printf '%s' "$out2" > "$GF/hello_agy.json"
ok "_gui state：第三种工具 agy（Gemini，命令前缀 agy），features 说明能按账号打开桌面 App（Antigravity App，装着）、没有第三方 API，有 App 里显示的用量（usage 是缓存里的几组额度 quota_groups，没有 5 小时、本周这些窗口；每周用量按组记：usage_weeks 是 null，usage_weeks_groups 是有本周额度的那一组）；alice 登录着、档位按 token 里的 user_tier，槽位 2，能打开 App（can.app）" 'printf "%s" "$out" | jok "(lambda t: t[\"id\"] == \"agy\" and t[\"label\"] == \"Gemini\" and t[\"cli_prefix\"] == [\"agy\"] and has(t[\"features\"], {\"app\": True, \"api\": False, \"usage\": True, \"cost\": True}) and t[\"app_label\"] == \"Antigravity App\" and t[\"app\"][\"installed\"] is True and t[\"enabled\"] is True and t[\"bin\"] and (lambda a: a[\"login\"] == \"logged_in\" and a[\"plan\"] == \"Pro\" and a[\"plan_tier\"] == \"standard\" and a[\"slot\"] == 2 and a[\"can\"][\"app\"] is True and \"app\" not in a[\"can_why\"] and a[\"can\"][\"usage\"] is True and \"usage\" not in a[\"can_why\"] and a[\"usage\"][\"source\"] == \"cache\" and \"five_hour\" not in a[\"usage\"] and a[\"usage\"][\"quota_groups\"][0][\"buckets\"][0][\"slot\"] == \"five_hour\" and a[\"can\"][\"billing\"] is True and a[\"can\"][\"limit_resets\"] is False and a[\"can\"][\"cli\"] is True and a[\"can\"][\"web\"] is True and a[\"usage_weeks\"] is None and [(g[\"id\"], g[\"name\"], g[\"weeks\"][-1][\"current\"], g[\"weeks\"][-1][\"used_percent\"], g[\"summary\"][\"weeks\"]) for g in a[\"usage_weeks_groups\"]] == [(\"gemini-pro-week\", \"Gemini Pro\", True, 75, 0)] and set(a[\"usage_weeks_groups\"][0]) >= {\"id\", \"name\", \"since_epoch\", \"weeks\", \"summary\"})(t[\"accounts\"][0]))(d[\"tools\"][2]) and has(d[\"tools\"][0][\"features\"], {\"app\": True, \"api\": True, \"usage\": True, \"cost\": True}) and d[\"routing\"][\"slots\"][1][\"tool\"] == \"agy\""'
ok "_gui hello：agy 已启用，找到了 agy 命令" 'printf "%s" "$out2" | jok "d[\"tools\"][\"agy\"][\"enabled\"] is True and d[\"tools\"][\"agy\"][\"bin\"]"'
ok "_gui state：can.gemini（4.0.23 的 Gemini 的 App 窗口，4.0.24 去掉了）照旧给，都是 false（接口只加不删，PROTOCOL 2.2）" 'printf "%s" "$out" | jok "d[\"tools\"][2][\"accounts\"][0][\"can\"][\"gemini\"] is False and all(a[\"can\"][\"gemini\"] is False for t in d[\"tools\"] for a in t[\"accounts\"])"'
# 套餐：agy 1.5 的登录文件里没有档位（user_tier），cca 启动交互的会话时经 --settings 带上自己的状态栏命令，从状态栏的 JSON 里
# 记下 plan_tier（账号目录的 agy-plan.json，邮箱对得上才算）；用户自己的状态栏命令经 --then 原样运行（cca 的那一段不加）。token、共享的设置先存一份，最后放回去
cp "$AG/antigravity-cli/antigravity-oauth-token" "$T/agy_tok.bak"; cp "$G/antigravity-cli/settings.json" "$T/agy_set.bak"
printf '{"id_token_email": "alice@example.com"}' > "$AG/antigravity-cli/antigravity-oauth-token"
printf 'Pro' > "$T/agy_plan_tier"; : > agy.log
out=$(run CCA_TTY="$(ans)" cca agy @alice --model gemini-x 2>&1); rc=$?
agy_slc=$(sed -n 's/^AGY-STATUSLINE-CMD //p' agy.log | tail -n 1); out2=$(gj state)
agy_sl1="ARGS: --gemini_dir=$AG --settings {\"statusLine\": {\"type\": \"command\", \"command\": \"$agy_slc\", \"enabled\": true, \"padding\": 0, \"stack_with_default\": true}} --model gemini-x"
ok "agy 的套餐：交互的会话在用户参数前面带上 --settings（cca 的状态栏命令 cca _agy-statusline 账号目录名 会话标记，叠在 agy 自己的状态栏上、什么都不输出）；状态栏 JSON 里的 plan_tier 连同邮箱记进账号目录的 agy-plan.json（600）；token 里没有档位时 _gui state 照它显示套餐（Pro，standard 档）" '[ $rc -eq 3 ] && [ "$(alast ARGS | agy_noperm)" = "$agy_sl1" ] && alast ARGS | grep -qF ", \"permissions\": {\"deny\": [\"read_file($H/.cca/policy/id_ed25519)\", " && printf "%s" "${agy_slc##* _agy-statusline }" | grep -Eqx "$(basename "$AGD") [0-9a-f]{16}" && grep -qx "AGY-STATUSLINE rc=0 out=" agy.log && [ "$(stat -f %Lp "$AGD/agy-plan.json")" = 600 ] && "$TESTBIN" check -f "j=$AGD/agy-plan.json" "j[\"plan_tier\"] == \"Pro\" and j[\"email\"] == \"alice@example.com\"" && printf "%s" "$out2" | jok "d[\"tools\"][2][\"accounts\"][0][\"plan\"] == \"Pro\" and d[\"tools\"][2][\"accounts\"][0][\"plan_tier\"] == \"standard\""'
printf '#!/bin/sh\ncat > "$CCA_T/agy_sl.json"; printf "mine %%s" "$1"\n' > "$H/sl.sh"; chmod +x "$H/sl.sh"
printf '{"theme": "dark", "statusLine": {"type": "command", "command": "~/sl.sh x", "padding": 1}}' > "$G/antigravity-cli/settings.json"
printf 'Google AI Ultra' > "$T/agy_plan_tier"; : > agy.log
out=$(run CCA_TTY="$(ans)" cca agy @alice 2>&1); rc=$?
agy_slc=$(sed -n 's/^AGY-STATUSLINE-CMD //p' agy.log | tail -n 1); out2=$(gj state)
agy_sl1="ARGS: --gemini_dir=$AG --settings {\"statusLine\": {\"type\": \"command\", \"command\": \"$agy_slc\", \"padding\": 1, \"enabled\": true}}"
agy_sl2="$(basename "$AGD") [0-9a-f]{16} --then '~/sl.sh x'"
ok "agy 的套餐：共享的 settings.json 里有用户自己的状态栏命令时照用户的那一份（padding 留着），命令换成 cca 的、经 --then 接着运行用户的（同一份 JSON，它的输出就是状态栏）；套餐跟着换（真的 agy 给的是全名 Google AI Ultra：照原话记下，显示成 Ultra、premium）" '[ $rc -eq 3 ] && [ "$(alast ARGS | agy_noperm)" = "$agy_sl1" ] && printf "%s" "${agy_slc##* _agy-statusline }" | grep -Eqx "$agy_sl2" && grep -qx "AGY-STATUSLINE rc=0 out=mine x" agy.log && "$TESTBIN" check -f "j=$T/agy_sl.json" "j[\"plan_tier\"] == \"Google AI Ultra\" and j[\"email\"] == \"alice@example.com\"" && printf "%s" "$out2" | jok "d[\"tools\"][2][\"accounts\"][0][\"plan\"] == \"Ultra\" and d[\"tools\"][2][\"accounts\"][0][\"plan_tier\"] == \"premium\""'
cp "$T/agy_set.bak" "$G/antigravity-cli/settings.json"; : > agy.log
run CCA_TTY="$(ans)" cca agy @alice -p hi >/dev/null 2>&1; agy_a1=$(alast ARGS | agy_noperm)
run CCA_TTY="$(ans)" cca agy @alice mcp list >/dev/null 2>&1; agy_a2=$(alast ARGS)
out3=$(run CCA_TTY="$(ans)" cca agy @alice --settings '{"x": 1}' 2>&1); agy_a3=$(alast ARGS)
# 普通屏幕（cca remote inline on、远程启动的会话）：用户把渲染模式设成了整个全屏（altScreenMode: always）时这一次改回 agy 默认的 default；没设、never 的不动
printf '{"altScreenMode": "always"}' > "$G/antigravity-cli/settings.json"; run cca remote inline on >/dev/null 2>&1
run CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1; agy_i1=$(alast ARGS | agy_noperm)
printf '{"altScreenMode": "never"}' > "$G/antigravity-cli/settings.json"
run CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1; agy_i2=$(alast ARGS | agy_noperm)
printf '{"altScreenMode": "always"}' > "$G/antigravity-cli/settings.json"; run cca remote inline off >/dev/null 2>&1
run CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1; agy_i3=$(alast ARGS | agy_noperm)
cp "$T/agy_set.bak" "$G/antigravity-cli/settings.json"
ok "agy 的普通屏幕：cca remote inline on、共享的 settings.json 里 altScreenMode 是 always 时，--settings 里这一次改回 default（状态栏照旧）；是 never、开关关着时不动" '[[ "$agy_i1" == *", \"altScreenMode\": \"default\"}" ]] && [[ "$agy_i1" == *"\"statusLine\""* ]] && [[ "$agy_i2" != *altScreenMode* ]] && [[ "$agy_i3" != *altScreenMode* ]] && [[ "$agy_i3" == *"\"statusLine\""* ]]'
ok "agy 的套餐：打印模式、子命令、自己带了 --settings 的启动不加 cca 的状态栏命令（用户的 --settings 原样生效）；自己带了 --settings 的连挡住登录凭证的 permissions 也不加（agy 只认一个），说一句这次没挡住" '[ "$agy_a1" = "ARGS: --gemini_dir=$AG -p hi" ] && [ "$agy_a2" = "ARGS: --gemini_dir=$AG mcp list" ] && [ "$agy_a3" = "ARGS: --gemini_dir=$AG --settings {\"x\": 1}" ] && printf "%s" "$out3" | grep -q "登录凭证这次没给 Antigravity 挡住：这次带了自己的 --settings"'
# agy 的凭证防护：干活的会话（交互的、打印模式）的 --settings 里带上 permissions：共享的 settings.json 里用户自己的那一份（--settings 整个顶掉
# 同名的顶层键），deny 加上 ~/.cca 里的登录凭证（read_file(全路径)：* 换成这台机器上有的那一层，结尾的 /** 是那个目录）
printf '{"theme": "dark", "permissions": {"allow": ["read_file(*)"], "deny": ["command(rm)"]}}' > "$G/antigravity-cli/settings.json"
run CCA_TTY="$(ans)" cca agy @alice -p hi >/dev/null 2>&1; ag_s=$(alast ARGS | sed 's/^ARGS: --gemini_dir=[^ ]* --settings //; s/ -p hi$//')
ag_t="read_file($H/.cca/teams)"; ag_k="read_file($AG/antigravity-cli/antigravity-oauth-token)"; ag_c="read_file($(ls -d "$H"/.cca/accounts/alice-example-com-* | head -n 1)/chrome)"
ok "agy 的凭证防护：打印模式的 --settings 里只有 permissions：用户自己的 allow、deny 照抄，deny 后面加上 ~/.cca 里的登录凭证（Team 的目录、agy 自己的登录 token、各账号的浏览器资料……，写成 read_file(全路径)，没有通配符）" 'printf "%s" "$ag_s" | jok "list(d) == [\"permissions\"] and d[\"permissions\"][\"allow\"] == [\"read_file(*)\"] and d[\"permissions\"][\"deny\"][0] == \"command(rm)\" and \"$ag_t\" in d[\"permissions\"][\"deny\"] and \"$ag_k\" in d[\"permissions\"][\"deny\"] and \"$ag_c\" in d[\"permissions\"][\"deny\"] and not any(\"*\" in x for x in d[\"permissions\"][\"deny\"])"'
printf '{"theme": "dark", "permissions": "all"}' > "$G/antigravity-cli/settings.json"
out=$(run CCA_TTY="$(ans)" cca agy @alice -p hi 2>&1); ag_b=$(alast ARGS)
cp "$T/agy_set.bak" "$G/antigravity-cli/settings.json"
ok "agy 的凭证防护：共享的 settings.json 里的 permissions 不是对象时不加（不顶掉用户的），说一句这次没挡住" '[ "$ag_b" = "ARGS: --gemini_dir=$AG -p hi" ] && printf "%s" "$out" | grep -q "登录凭证这次没给 Antigravity 挡住：共享的 settings.json 里的 permissions 不是对象"'
printf '{"email": "bob@example.com", "plan_tier": "Pro", "at": 1}' > "$AGD/agy-plan.json"; out2=$(gj state)
ok "agy 的套餐：状态栏记下时的邮箱和现在登录的不一样（换了账号登录）时不算" 'printf "%s" "$out2" | jok "d[\"tools\"][2][\"accounts\"][0][\"plan\"] == \"\" and d[\"tools\"][2][\"accounts\"][0][\"plan_tier\"] == \"\""'
printf '{"email": "alice@example.com", "plan_tier": "Google AI Ultra", "at": 1, "from": "bob-mini"}' > "$AGD/agy-plan.json"; out2=$(gj state)
ok "agy 的套餐：Team 里别的设备记下、经折合金额的同步拿来的（标着 from）照样显示（经服务器同步的那一步在 tests/presence.rs 的 agy_plan_sync）" 'printf "%s" "$out2" | jok "d[\"tools\"][2][\"accounts\"][0][\"plan\"] == \"Ultra\" and d[\"tools\"][2][\"accounts\"][0][\"plan_tier\"] == \"premium\""'
mkdir -p "$H/.cca/agy/x"
agy_o1=$(printf '{"plan_tier": "Pro", "email": "x@example.com"}' | run cca _agy-statusline ../x --then 'printf ok; exit 4' 2>&1); agy_r1=$?
agy_o2=$(printf '{"plan_tier": "Pro", "email": "x@example.com"}' | run cca _agy-statusline nobody 2>&1); agy_r2=$?
ok "cca _agy-statusline：账号目录名不像、目录不在时不记（只往 cca 自己的账号目录里写）；--then 的命令照样运行，它的输出和退出码就是这一次的；没有 --then 时什么都不输出、总是成功（没有会话标记的旧写法也认：换版本以前启动、还开着的会话）" '[ "$agy_o1" = ok ] && [ $agy_r1 -eq 4 ] && [ ! -e "$H/.cca/agy/x/agy-plan.json" ] && [ -z "$agy_o2" ] && [ $agy_r2 -eq 0 ] && [ ! -e "$H/.cca/agy/accounts/nobody" ]'
rm -rf "$H/.cca/agy/x"; cp "$T/agy_tok.bak" "$AG/antigravity-cli/antigravity-oauth-token"; rm -f "$AGD/agy-plan.json" "$T/agy_plan_tier" "$T/agy_sl.json" "$H/sl.sh"
# 通知：状态栏的命令带着会话标记（一次启动一个），和这个会话上一次的状态比：干过活停下（回到 idle，后台没事）排上「做完了」（正文是会话的标题）、
# tool_confirmation_pending 变成 true 排上「在等你」；等一会儿（CCA_AGY_NOTE_WAIT 秒，0 是当场推）还是排着的那一条才推（这台 Mac 上弹一个；在会话宿主里时
# 也推给接着它的各处）。状态记在账号目录的 agy-turns/<会话标记>（目录 700、文件 600），新的会话头一次记的时候删掉一天以前的
rm -rf "$AGD/agy-turns"; mkdir -m 700 "$AGD/agy-turns"; : > "$AGD/agy-turns/0000000000000000"; touch -t 202001010000 "$AGD/agy-turns/0000000000000000"   # 上面套餐的用例起的会话也各记了一个：从空的开始数
printf 'working\ntool_use ask\ntool_use ask\nidle\nidle\n' > "$T/agy_states"; printf '**解释** 这段代码' > "$T/agy_title"; : > osascript.log; : > agy.log
out=$(run CCA_AGY_NOTE_WAIT=0 CCA_TTY="$(ans)" cca agy @alice 2>&1); rc=$?
agy_run=$(sed -n 's/^AGY-STATUSLINE-CMD .* _agy-statusline [^ ]* \([0-9a-f]\{16\}\)$/\1/p' agy.log | tail -n 1)
agy_acct=$(alast ENV | sed -n 's/.* CCA_ACCOUNT=\([^ ]*\) .*/\1/p'); agy_sub="${agy_acct%%(*} · $(basename "$PWD")"; waitfor "[Antigravity 在等你]" osascript.log; waitfor "[Antigravity 做完了]" osascript.log
agy_ask="OSA [-] [Antigravity 在等你] [$agy_sub] [要你确认一个操作] [Ping]"; agy_done="OSA [-] [Antigravity 做完了] [$agy_sub] [解释 这段代码] [Glass]"
agy_turn="j[\"state\"] == \"idle\" and j[\"due\"] == \"done\" and j[\"mark\"] == 3 and j[\"worked\"] == False and j[\"topic\"] == \"**解释** 这段代码\""
ok "agy 的通知（CCA_AGY_NOTE_WAIT=0：不等）：状态栏的命令带着会话标记，和这个会话上一次的状态比：tool_confirmation_pending 变成 true 弹「Antigravity 在等你」，干过活回到 idle 弹「Antigravity 做完了」（正文是会话的标题），没变的不再弹；状态记在账号目录的 agy-turns/<会话标记>（一行 JSON，700 / 600），一天以前的删掉" '[ $rc -eq 3 ] && [ -n "$agy_run" ] && [ "$(grep -c "^AGY-STATUSLINE rc=0 out=$" agy.log)" = 5 ] && grep -qxF -- "$agy_ask" osascript.log && grep -qxF -- "$agy_done" osascript.log && [ "$(grep -c "^OSA " osascript.log)" = 2 ] && [ "$(stat -f %Lp "$AGD/agy-turns/$agy_run")" = 600 ] && "$TESTBIN" check -f "j=$AGD/agy-turns/$agy_run" "$agy_turn" && [ ! -e "$AGD/agy-turns/0000000000000000" ]'
edit_table 'j["popup"] = False' "$H/.cca/config.json"; : > osascript.log
run CCA_AGY_NOTE_WAIT=0 CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1; rc=$?
edit_table 'j.pop("popup")' "$H/.cca/config.json"
ok "agy 的通知：config.json 的 popup 是 false 时这台 Mac 上不弹（状态照样记）" '[ $rc -eq 3 ] && [ ! -s osascript.log ] && [ "$(ls "$AGD/agy-turns" | wc -l | tr -d " ")" = 2 ]'
# 等一会儿再推（CCA_AGY_NOTE_WAIT=1）：状态栏的命令起一个等着推的进程（agy-turn-wait，不等它），醒来时还是排着的那一条、会话还开着（hold_after：
# 假 agy 画完状态栏不退出）才推。停下以后马上又干活了、停下时后台还有任务（task_count）、子代理（subagents 里在跑的）、排着的消息
# （pending_input_count）都不推，确认框很快没了也不推：一轮只弹最后那一次
printf 'working\nidle\nworking\nidle task\nidle sub\nidle queued\ntool_use ask\ntool_use\nidle\n' > "$T/agy_states"; : > osascript.log; : > agy.log; touch "$T/hold_after"
( run CCA_AGY_NOTE_WAIT=1 CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1 ) &
sl_bg=$!; sl_wait "[Antigravity 做完了]" osascript.log; agy_w1=$(grep -c "^AGY-STATUSLINE rc=0 out=$" agy.log)
rm -f "$T/hold_after"; wait "$sl_bg" 2>/dev/null; rc=$?; gone "agy-turn-wait $(basename "$AGD") "
ok "agy 的通知（等一会儿再推）：停下以后又干活了、停下时后台还有任务 / 子代理 / 排着的消息、确认框很快没了都不推，最后停下的那一次到点时会话还开着，推「做完了」；状态栏的命令不等那个进程" '[ $rc -eq 3 ] && [ "$agy_w1" = 9 ] && grep -qxF -- "$agy_done" osascript.log && [ "$(grep -c "^OSA " osascript.log)" = 1 ] && gone "agy-turn-wait $(basename "$AGD") "'
printf 'working\ntool_use ask\n' > "$T/agy_states"; : > osascript.log; touch "$T/hold_after"
( run CCA_AGY_NOTE_WAIT=1 CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1 ) &
sl_bg=$!; sl_wait "[Antigravity 在等你]" osascript.log; rm -f "$T/hold_after"; wait "$sl_bg" 2>/dev/null; rc=$?; gone "agy-turn-wait $(basename "$AGD") "
ok "agy 的通知（等一会儿再推）：等到时候还在等你确认就推「在等你」" '[ $rc -eq 3 ] && grep -qxF -- "$agy_ask" osascript.log && [ "$(grep -c "^OSA " osascript.log)" = 1 ]'
# 问你问题（ask_question，agy 1.5.30）：状态栏只说 tool_use、tool_confirmation_pending 不变，问题在会话库里（这一步 status 是 WAITING、工具调用是
# ask_question；假 agy 的 question= 照这个样子写）。进入 tool_use 的那一次照库看出来排上「在问你」（正文是第一个问题），到点还在问就推；
# 很快答了（answered：库里那一步不等了，又干活了）就撤掉，这一轮做完了照常推「做完了」
agy_qc=0a9c0de0-0000-4000-8000-0000000000a5; agy_q="OSA [-] [Antigravity 在问你] [$agy_sub] [用哪种颜色？] [Ping]"
printf 'working conv=%s\ntool_use conv=%s question=用哪种颜色？\n' "$agy_qc" "$agy_qc" > "$T/agy_states"; : > osascript.log; touch "$T/hold_after"
( run CCA_AGY_NOTE_WAIT=1 CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1 ) &
sl_bg=$!; sl_wait "[Antigravity 在问你]" osascript.log; rm -f "$T/hold_after"; wait "$sl_bg" 2>/dev/null; rc=$?; gone "agy-turn-wait $(basename "$AGD") "
ok "agy 的通知（等一会儿再推）：问你问题（会话库里等你答的 ask_question，状态栏只说 tool_use），到点还没答就推「在问你」，正文是问题" '[ $rc -eq 3 ] && grep -qxF -- "$agy_q" osascript.log && [ "$(grep -c "^OSA " osascript.log)" = 1 ]'
printf 'working conv=%s\ntool_use conv=%s question=用哪种颜色？\nworking conv=%s answered\nidle conv=%s\n' "$agy_qc" "$agy_qc" "$agy_qc" "$agy_qc" > "$T/agy_states"; : > osascript.log; touch "$T/hold_after"
( run CCA_AGY_NOTE_WAIT=1 CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1 ) &
sl_bg=$!; sl_wait "[Antigravity 做完了]" osascript.log; rm -f "$T/hold_after"; wait "$sl_bg" 2>/dev/null; rc=$?; gone "agy-turn-wait $(basename "$AGD") "; sleep 0.5
ok "agy 的通知（等一会儿再推）：问题很快答了不推「在问你」，这一轮做完了照常推「做完了」" '[ $rc -eq 3 ] && ! grep -qF "[Antigravity 在问你]" osascript.log && [ "$(grep -c "^OSA \[-\] \[Antigravity 做完了\]" osascript.log)" = 1 ]'
rm -f "$G/antigravity-cli/conversations/$agy_qc.db"
# 到点时会话已经结束了的不推：用脚本一个接一个起的会话（开场白里给任务，做完就让它退出）不该在每个退出以后各弹一次。状态栏的命令替等着推的进程
# 找好这次会话是哪个 cca 登记的（往上各层父进程里头一个有 cli-<进程号>.json 的；本次金额关着、没有 --pid 时也找得到），它醒来时登记没了
# （agy 一退出 cca 就删）就不推。排是排上了的（agy-turns 里记着），弹的那一步晚一点才到假的 osascript：等那个进程走了再等半秒才看
printf 'working\nidle\n' > "$T/agy_states"; : > osascript.log; : > agy.log
run CCA_AGY_NOTE_WAIT=1 CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1; rc=$?
agy_due="j[\"due\"] == \"done\" and j[\"mark\"] == 1"
agy_run=$(sed -n 's/^AGY-STATUSLINE-CMD .* _agy-statusline [^ ]* \([0-9a-f]\{16\}\)$/\1/p' agy.log | tail -n 1); gone "agy-turn-wait $(basename "$AGD") "; sleep 0.5
ok "agy 的通知（等一会儿再推）：到点时会话已经结束了（agy 做完就退出了，这次会话的登记删了）不推「做完了」" '[ $rc -eq 3 ] && [ -n "$agy_run" ] && "$TESTBIN" check -f "j=$AGD/agy-turns/$agy_run" "$agy_due" && [ ! -s osascript.log ] && ! ls "$AGD"/cli-*.json >/dev/null 2>&1 && gone "agy-turn-wait $(basename "$AGD") "'
printf 'working\ntool_use ask\n' > "$T/agy_states"; : > osascript.log; : > agy.log; agy_due="j[\"due\"] == \"ask\" and j[\"mark\"] == 1"
run CCA_AGY_NOTE_WAIT=1 CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1; rc=$?
agy_run=$(sed -n 's/^AGY-STATUSLINE-CMD .* _agy-statusline [^ ]* \([0-9a-f]\{16\}\)$/\1/p' agy.log | tail -n 1); gone "agy-turn-wait $(basename "$AGD") "; sleep 0.5
ok "agy 的通知（等一会儿再推）：确认框还开着会话就结束了，也不推「在等你」" '[ $rc -eq 3 ] && [ -n "$agy_run" ] && "$TESTBIN" check -f "j=$AGD/agy-turns/$agy_run" "$agy_due" && [ ! -s osascript.log ]'
rm -rf "$AGD/agy-turns"; rm -f "$T/agy_states" "$T/agy_title"
ok "agy 的登录 token 从没出现在 cca 写的文件、日志和命令行里（cca 只读里面的邮箱和档位）" 'ag_clean'
fi
if sect 10f2.line after 10f2; then
# Antigravity：cca 的状态栏命令（_agy-statusline，上面推通知的那一个）在状态栏开着时带上 --pid（cca 的进程号）、辅助程序在时直接起它；状态栏上是
# 「本次 $x · 上下文 a/b p% · 5h f% · 周 w%」：本次是 cca 照会话库算的（这次运行开始以后的回复，折合金额的价格表；agy 自己报的 cost.total_usd 不用：订阅的账号它不给），
# 上下文照状态栏 JSON 的 context_window（agy 自己的 used_percentage；还没回复过的不写），5h、周照 quota 里现在这个模型那一组的额度。
# 假 agy 的 agy_states 里 conv= 是 conversation_id、reply 是画以前往这个会话的库里加一次回复（Gemini 4 Neon，4.503 美元）、reply=old 是一小时以前的那一次，
# ctx= / quota= / model= / usd= 是那几项；hold_after 让它画完状态栏以后会话还开着。用过的会话库最后删掉（后面的折合金额从没有它们开始）
sla_d=$(ls -d "$H"/.cca/agy/accounts/alice-example-com-* 2>/dev/null); sla_id=$(basename "$sla_d")
sla_set="$H/.gemini/antigravity-cli/settings.json"; cp "$sla_set" "$T/sla-settings.bak"; printf '{"theme": "dark"}' > "$sla_set"   # 共享的设置里不带用户自己的状态栏（10f2 留下的那一份先放一边，最后放回去）
mv "$T/agy.log" "$T/sla-agy.keep"   # 这几次的日志单看（前面的用例数过 agy.log 里的行），完了接回原来的后面
printf 'working conv=c-1\n' > "$T/agy_states"; : > "$T/agy.log"; touch "$T/hold_after"; printf none > "$T/agy_log"   # 回复不往日志里写会话 id：下面认账号的用例照日志认，别让这几次的落进它们的时间窗
( run CCA_COST_LINE= CCA_AGY_NOTE_WAIT=0 CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1 ) &
sl_bg=$!
sl_wait "AGY-STATUSLINE rc=" "$T/agy.log"; sla_st=$(gj state); sla_doc=$(cat "$sla_d"/live/cli-*.json 2>/dev/null)
rm -f "$T/hold_after"; wait "$sl_bg" 2>/dev/null
sla_cmd=$(sed -n 's/^AGY-STATUSLINE-CMD //p' "$T/agy.log" | tail -n 1)
sla_re="^\[ -x [^ ]+ \] && exec env CCA_TOOL=agy CCA_SELF=[^ ]+ [^ ]+ agy-statusline $sla_id [0-9a-f]{16} --pid [0-9]+; exec [^ ]+ _agy-statusline $sla_id [0-9a-f]{16} --pid [0-9]+\$"
ok "agy：状态栏开着时 cca 的状态栏命令带上 --pid（cca 的进程号），辅助程序在时直接起它（不在时照旧经 cca）；还没回复过：只写本次 \$0（current_usage 是 null 不写上下文，没有额度不写 5h、周），记下的那一份不带 q，_gui state 里这个账号的 cli.usd 是 0" 'printf "%s" "$sla_cmd" | grep -Eq "$sla_re" && grep -qxF "AGY-STATUSLINE rc=0 out=本次 \$0\\n" "$T/agy.log" && printf "%s" "$sla_doc" | jok "d.get(\"q\") is None and d[\"usd\"] == 0" && printf "%s" "$sla_st" | jok "[a[\"cli\"].get(\"usd\") for a in d[\"tools\"][2][\"accounts\"] if (a.get(\"cli\") or {}).get(\"running\")] == [0]"'
# 用户自己配了状态栏（共享的 settings.json）：cca 的命令照样带 --pid（本次照样记、通知照样推），经 --then 原样运行用户的，状态栏上只有用户的
printf '{"theme": "dark", "statusLine": {"command": "printf mine", "padding": 1}}' > "$sla_set"
printf 'working conv=c-1\n' > "$T/agy_states"; : > "$T/agy.log"; touch "$T/hold_after"
( run CCA_COST_LINE= CCA_AGY_NOTE_WAIT=0 CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1 ) &
sl_bg=$!
sl_wait "AGY-STATUSLINE rc=" "$T/agy.log"; slm_doc=$(cat "$sla_d"/live/cli-*.json 2>/dev/null)
rm -f "$T/hold_after"; wait "$sl_bg" 2>/dev/null
slm_cmd=$(sed -n 's/^AGY-STATUSLINE-CMD //p' "$T/agy.log" | tail -n 1); slm_then="--then 'printf mine'"
printf '{"theme": "dark"}' > "$sla_set"
ok "agy：用户自己配了状态栏时 cca 的状态栏命令带着 --pid 和 --then（padding 照用户的），状态栏上只有用户的输出（cca 的那一段不加，不顶掉用户的）；本次照样记下" 'printf "%s" "$slm_cmd" | grep -qF -- " --pid " && printf "%s" "$slm_cmd" | grep -qF -- "$slm_then" && grep -qF "\"padding\": 1" "$T/agy.log" && grep -qx "AGY-STATUSLINE rc=0 out=mine" "$T/agy.log" && ! grep -qF "本次" "$T/agy.log" && printf "%s" "$slm_doc" | jok "d.get(\"q\") is None and d[\"usd\"] == 0"'
AGQ=0a9c0de0-0000-4000-8000-00000000a6c1; AGP=0a9c0de0-0000-4000-8000-00000000a6c0
printf 'working conv=%s reply usd=9\nidle conv=%s reply=old ctx=14.24/1048576 quota=gemini-5h:0.9,gemini-weekly:0.59,3p-5h:0.7,3p-weekly:0.2 model=gemini-4-neon\nidle conv=%s model=claude-opus-5-5 quota=gemini-5h:0.9,gemini-weekly:0.59,3p-5h:0.7,3p-weekly:0.2\n' "$AGQ" "$AGQ" "$AGQ" > "$T/agy_states"; : > "$T/agy.log"; touch "$T/hold_after"
( run CCA_COST_LINE= CCA_AGY_NOTE_WAIT=0 CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1 ) &
sl_bg=$!
sl_wait 'out=本次 $4.50 · 5h 30% · 周 80%' "$T/agy.log"; sla_st=$(gj state)
rm -f "$T/hold_after"; wait "$sl_bg" 2>/dev/null
ok "agy：本次照会话库算（这次运行开始以后的回复按价格表：Gemini 4 Neon 100 万输入、10 万输出、2 万缓存读是 \$4.503；续接的会话以前的那一次不算；agy 自己报的 cost.total_usd 不用）；上下文照 agy 的 used_percentage（14.24% × 1048576），5h、周照这个模型那一组（Gemini 看 gemini-5h 10%、gemini-weekly 41%，Claude 看 3p-5h 30%、3p-weekly 80%）；_gui state 里这个账号的 cli.usd 是 4.503；会话结束后记下的删掉" 'grep -qxF "AGY-STATUSLINE rc=0 out=本次 \$4.50\\n" "$T/agy.log" && grep -qxF "AGY-STATUSLINE rc=0 out=本次 \$4.50 · 上下文 149K/1M 14% · 5h 10% · 周 41%\\n" "$T/agy.log" && grep -qxF "AGY-STATUSLINE rc=0 out=本次 \$4.50 · 5h 30% · 周 80%\\n" "$T/agy.log" && printf "%s" "$sla_st" | jok "[a[\"cli\"].get(\"usd\") for a in d[\"tools\"][2][\"accounts\"] if (a.get(\"cli\") or {}).get(\"running\")] == [4.503]" && ! ls "$sla_d"/live/cli-*.json >/dev/null 2>&1'
printf 'working conv=%s reply\nidle conv=%s\n' "$AGP" "$AGP" > "$T/agy_states"
sl_pty 'cca agy @alice' CCA_AGY_NOTE_WAIT=0 CCA_TTY="$(ans)"
ok "agy 在真的终端里：会话结束时说一句本次花了多少，带着几种 token（照会话库再读一遍到最后）" '[ -f "$T/sl.done" ] && grep -q "本次" "$T/sl.log" && grep -qF "\$4.50" "$T/sl.log" && grep -qF "输入 1M" "$T/sl.log" && grep -qF "输出 100K" "$T/sl.log" && grep -qF "缓存读 20K" "$T/sl.log"'
# 模型检测：账号的上次检测照现在的阈值是疑似降智时，cca 的那一段最前面加一句红的提醒（设了 NO_COLOR 时不上色），没有检测结果时和以前一样
printf '%s' '{"version": 1, "tool": "agy", "checked_epoch": 1, "models": [{"series": "carbon", "label": "Carbon", "verdict": "ok", "share": 0.9, "threshold": 60}, {"series": "neon", "label": "Neon", "verdict": "downgraded", "share": 0.2, "threshold": 60, "alt": {"like": "Argon", "p": 0.7, "dir": "lower", "top": {"id": "a", "name": "A", "p": 0.6}}}]}' > "$sla_d/fingerprint.json"
sla_in='{"conversation_id":"c-9","context_window":{"context_window_size":1048576,"used_percentage":14.24,"current_usage":{"input_tokens":5}}}'
sla_q1=$(printf '%s' "$sla_in" | run cca _agy-statusline "$sla_id" --pid 99999 2>/dev/null)
sla_q2=$(printf '%s' "$sla_in" | run NO_COLOR=1 cca _agy-statusline "$sla_id" --pid 99999 2>/dev/null)
rm -f "$sla_d/fingerprint.json"
sla_q3=$(printf '%s' "$sla_in" | run cca _agy-statusline "$sla_id" --pid 99999 2>/dev/null)
sla_w1=$(printf '\033[31mNeon 疑似降智\033[39m · 上下文 149K/1M 14%%')
ok "agy：账号的模型检测照现在的阈值是疑似降智时，状态栏最前面加一句红的「Neon 疑似降智」（设了 NO_COLOR 时不上色），没有检测结果时和以前一样" '[ "$sla_q1" = "$sla_w1" ] && [ "$sla_q2" = "Neon 疑似降智 · 上下文 149K/1M 14%" ] && [ "$sla_q3" = "上下文 149K/1M 14%" ]'
cp "$T/sla-settings.bak" "$sla_set"; rm -rf "$sla_d/agy-turns"; rm -f "$T/agy_states" "$T/agy_log" "$T/sla-settings.bak" "$T/sl.log" "$T/sl.done" "$G/antigravity-cli/conversations/$AGQ.db" "$G/antigravity-cli/conversations/$AGP.db"
cat "$T/agy.log" >> "$T/sla-agy.keep"; mv "$T/sla-agy.keep" "$T/agy.log"
# 折合金额认账号（cost/agy.rs 的 Traces）：本次金额关着、折合金额开着时（这里是 run 默认带的 CCA_COST_LINE=off，加上 CCA_COST=）状态栏的命令带
# --pid 进程号 --quiet：只记下这次用过的会话（状态栏 JSON 的 conversation_id，记在 live/cli-<进程号>.json 的 s 里、带 q），什么都不显示，agy 退出以后
# 并进 agy-sessions.jsonl 的 convs。同一个账号同一秒起的几个 agy 写同一份日志、互相盖掉（真的见过）：假 agy 的 agy_log 是 none 时不写日志，照样认得出。
# 先放上 cost/last：这几次会话结束时不在后台统计（下面自己 cost sync）；最后删掉 cost/（10g 从还没统计过开始）
AGR=0a9c0de0-0000-4000-8000-00000000a6c2; AGS=0a9c0de0-0000-4000-8000-00000000a6c3
mkdir -m 700 "$H/.cca/cost"; touch "$H/.cca/cost/last"; mv "$T/agy.log" "$T/agr-agy.keep"
printf 'working conv=%s\n' "$AGR" > "$T/agy_states"; printf '%s' "$AGR" > "$T/agy_cost"; printf none > "$T/agy_log"; : > "$T/agy.log"; touch "$T/hold_after"
( run CCA_COST= CCA_AGY_NOTE_WAIT=0 CCA_TTY="$(ans)" cca agy @alice >/dev/null 2>&1 ) &
sl_bg=$!
sl_wait "AGY-STATUSLINE rc=" "$T/agy.log"; agr_st=$(gj state); agr_doc=$(cat "$sla_d"/live/cli-*.json 2>/dev/null)
rm -f "$T/hold_after"; wait "$sl_bg" 2>/dev/null
agr_cmd=$(sed -n 's/^AGY-STATUSLINE-CMD //p' "$T/agy.log" | tail -n 1)
agr_re="^\[ -x [^ ]+ \] && exec env CCA_TOOL=agy CCA_SELF=[^ ]+ [^ ]+ agy-statusline $sla_id [0-9a-f]{16} --pid [0-9]+ --quiet; exec [^ ]+ _agy-statusline $sla_id [0-9a-f]{16} --pid [0-9]+ --quiet\$"
ok "agy：本次金额关着（折合金额开着）时状态栏的命令带 --pid 进程号 --quiet：只记下这次用过的会话（记下的那一份带 q），状态栏上什么都不写、_gui state 里没有 cli.usd；agy 退出以后这个会话记进 agy-sessions.jsonl 的 convs（v 是 2）：这次的日志里一句都没有也认得出" 'printf "%s" "$agr_cmd" | grep -Eq "$agr_re" && grep -qx "AGY-STATUSLINE rc=0 out=" "$T/agy.log" && printf "%s" "$agr_doc" | jok "d[\"q\"] is True and d[\"usd\"] == 0 and list(d[\"s\"]) == [\"$AGR\"]" && printf "%s" "$agr_st" | jok "[\"usd\" in a[\"cli\"] for a in d[\"tools\"][2][\"accounts\"] if (a.get(\"cli\") or {}).get(\"running\")] == [False]" && ! grep -rqF "$AGR" "$AG/antigravity-cli/log" && "$TESTBIN" check -s "a1=$AGD/agy-sessions.jsonl" -s "a2=$AGR" "r=[json.loads(l) for l in open(a1)]; r[-1][\"convs\"] == [a2] and r[-1][\"v\"] == 2" && ! ls "$sla_d"/live/cli-*.json >/dev/null 2>&1'
out=$(run CCA_COST= cca cost sync --json 2>/dev/null </dev/null); rc=$?; out2=$(run CCA_COST= cca _gui state </dev/null 2>/dev/null)
ok "agy 的折合金额：只有状态栏记下的会话（日志里没有）照样认出是 alice 的：4.503 美元，会话用量里这个会话记在 alice 下" '[ $rc -eq 0 ] && printf "%s" "$out2" | jok "abs(d[\"tools\"][2][\"accounts\"][0][\"cost\"][\"summary\"][\"days_usd\"] - 4.503) < 0.001 and [(s[\"id\"], [a[\"account\"] for a in s[\"accounts\"]]) for s in d[\"cost_sessions\"] if s[\"tool\"] == \"agy\"] == [(\"$AGR\", [d[\"tools\"][2][\"accounts\"][0][\"key\"]])]"'
# 打印模式、ACP 没有状态栏，只能靠日志：ACP 的日志是 acp-server-<本地时间>-<进程号>.log；几个 agy 互相盖掉了日志时，开头那几句常被盖掉，每发一条消息
# 都说的几句多半留得下来（假 agy 的 agy_log 是 fwd：只写 Forwarding user message to conversation 那一句）
printf '%s' "$AGS" > "$T/agy_cost"; printf fwd > "$T/agy_log"
run CCA_TTY="$(ans)" cca agy @alice acp >/dev/null 2>&1; rc=$?
ok "agy 的折合金额：也读 ACP 的日志（acp-server-…-进程号.log），也认发消息时说的那一句（Forwarding user message to conversation）：这个会话记进这次运行的 convs" '[ $rc -eq 3 ] && ls "$AG/antigravity-cli/log" | grep -Eq "^acp-server-[0-9]{8}_[0-9]{6}-[0-9]+\.log$" && "$TESTBIN" check -s "a1=$AGD/agy-sessions.jsonl" -s "a2=$AGS" "r=[json.loads(l) for l in open(a1)]; r[-1][\"convs\"] == [a2] and r[-1][\"v\"] == 2"'
# 以前的 cca 记的这一行：没有 v，那时认不出这一句、convs 是空的。统计时照现在的规矩再认一遍，追加一行带 v 的（旧的那一行不动），之后不再追加
sed -i '' '$ s/"convs":\["[^"]*"\],"v":2}$/"convs":[]}/' "$AGD/agy-sessions.jsonl"
agn=$(grep -c . "$AGD/agy-sessions.jsonl")
out=$(run CCA_COST= cca cost sync --json 2>/dev/null </dev/null); rc=$?; out2=$(run CCA_COST= cca _gui state </dev/null 2>/dev/null)
agn2=$(grep -c . "$AGD/agy-sessions.jsonl")
# 再统计一遍：删掉 scan.json，会话库从头重读、记下的运行也都再读一遍（不删的话会话库都没变，根本用不着记下的运行，查不出会不会又追加）
rm -f "$H/.cca/cost/scan.json"; run CCA_COST= cca cost sync >/dev/null 2>&1 </dev/null; rc3=$?; agn3=$(grep -c . "$AGD/agy-sessions.jsonl"); out3=$(run CCA_COST= cca _gui state </dev/null 2>/dev/null)
ok "agy 的折合金额：以前的 cca 记的运行（没有 v、没认出会话）统计时照现在的规矩再认一遍：认出是 alice 的（合计 9.006 美元），追加一行带 v 的、旧的那一行不动；从头再统计一遍不再追加，照样认得出" '[ $rc -eq 0 ] && tail -n 2 "$AGD/agy-sessions.jsonl" | head -n 1 | grep -q "\"convs\":\[\]}$" && [ "$agn2" -eq $((agn + 1)) ] && [ $rc3 -eq 0 ] && [ "$agn3" -eq "$agn2" ] && printf "%s" "$out3" | jok "abs(d[\"tools\"][2][\"accounts\"][0][\"cost\"][\"summary\"][\"days_usd\"] - 9.006) < 0.001" && "$TESTBIN" check -s "a1=$AGD/agy-sessions.jsonl" -s "a2=$AGS" "r=[json.loads(l) for l in open(a1)]; r[-1][\"convs\"] == [a2] and r[-1][\"v\"] == 2" && printf "%s" "$out2" | jok "abs(d[\"tools\"][2][\"accounts\"][0][\"cost\"][\"summary\"][\"days_usd\"] - 9.006) < 0.001 and sorted(s[\"id\"] for s in d[\"cost_sessions\"] if s[\"tool\"] == \"agy\" and [a[\"account\"] for a in s[\"accounts\"]] == [d[\"tools\"][2][\"accounts\"][0][\"key\"]]) == sorted([\"$AGR\", \"$AGS\"])"'
rm -rf "$H/.cca/cost" "$G/antigravity-cli/conversations/$AGR.db" "$G/antigravity-cli/conversations/$AGS.db"; rm -f "$T/agy_states" "$T/agy_cost" "$T/agy_log"
cat "$T/agy.log" >> "$T/agr-agy.keep"; mv "$T/agr-agy.keep" "$T/agy.log"
# 账号浏览器的资料（cca agy browser，docs/dev/browser.md）：Gemini 账号的 Chrome 资料一样能备份、恢复，备份在 agy 的账号目录里（cca agy rm 连它一起删）
mkdir -p "$AGD/chrome/Default"; printf 'agy-one' > "$AGD/chrome/Default/Cookies"; : > "$AGD/chrome/Local State"
out=$(run cca agy browser backup alice 2>&1); rc=$?
AGB=$(ls "$AGD/browser-backups" 2>/dev/null | grep -E '^[0-9]{8}-[0-9]{6}' | head -n 1)
printf 'agy-two' > "$AGD/chrome/Default/Cookies"
out2=$(run CCA_TTY="$(ans y)" cca agy browser restore alice 2>&1); rc2=$?
ok "cca agy browser backup / restore：Gemini 账号的浏览器资料备份在 agy 的账号目录里，恢复前先问、换回那时候的；同一个邮箱的 Claude 账号的不动" '[ $rc -eq 0 ] && [ -n "$AGB" ] && [ -f "$AGD/browser-backups/$AGB/backup.json" ] && printf "%s" "$out" | grep -q "cca agy browser restore alice@example.com $AGB" && [ $rc2 -eq 0 ] && [ "$(cat "$AGD/chrome/Default/Cookies")" = agy-one ] && printf "%s" "$out2" | grep -q "换掉 alice@example.com 现在的浏览器资料吗" && [ ! -e "$AD/browser-backups" ]'
# 官方账号记一把 API key 备查（cca agy key 账号，和 Claude、Codex 的一样）：钥匙串里单独的条目（cca-agy-ref-账号目录名，账户名
# reference），cca 绝不拿它启动 agy；--show 原样打出来，--forget 先问再删，cca agy rm 连它一起删
AGK=AIzaSyAGYREFtest0123456789abcdWXYZ; AGID=$(basename "$AGD")
out=$(run CCA_TTY="$(ans "$AGK")" cca agy key alice 2>&1); rc=$?
v=$(run cca agy key alice --show 2>/dev/null); rc1=$?
run CCA_TTY="$(ans)" cca agy @alice --version >/dev/null 2>&1; rc2=$?
ok "cca agy key 官方账号：记一把备查的 key（钥匙串的 cca-agy-ref-账号目录名，账户名 reference），--show 原样读回来；启动 agy 时不带它（参数、环境里都没有）" '[ $rc -eq 0 ] && [ "$(cat "$T/keychain/cca-agy-ref-$AGID/reference")" = "$AGK" ] && [ $rc1 -eq 0 ] && [ "$v" = "$AGK" ] && [ $rc2 -eq 3 ] && ! grep -qF "$AGK" agy.log'
out=$(runev cca agy key alice --forget 2>&1); rc=$?
ok "cca agy key --forget 先要同意：非交互时发 consent 事件（key_forget:账号目录名，默认不删），key 还在" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"grant\"] == \"key_forget:$AGID\" and e[\"default\"] == \"no\"" && [ -f "$T/keychain/cca-agy-ref-$AGID/reference" ]'
out=$(runev CCA_GRANT="key_forget:$AGID" cca agy key alice --forget 2>&1); rc=$?
ok "cca agy key --forget：同意后钥匙串里的条目没了" '[ $rc -eq 0 ] && [ ! -e "$T/keychain/cca-agy-ref-$AGID" ]'
run CCA_TTY="$(ans "$AGK")" cca agy key alice >/dev/null 2>&1   # 再记一把：下面的 cca agy rm 连它一起删
out=$(run cca help 2>&1)
ok "cca help 有 Gemini 一节（也有 agy 的 settings [fix]）" 'printf "%s" "$out" | grep -q "cca agy add" && printf "%s" "$out" | grep -q "Gemini 账号（Google 的 Antigravity，命令是 agy" && printf "%s" "$out" | grep -qF "cca agy settings [fix]"'
out=$(run CCA_TTY="$(ans y)" cca agy rm alice 2>&1); rc=$?
ok "cca agy rm：退出登录、删掉账号目录和记下备查的 key；~/.gemini 里共享的会话、历史、设置和原来的登录都还在；7902 回到 REJECT；同一个邮箱的 Claude 账号不动" '[ $rc -eq 0 ] && [ ! -e "$AGD" ] && [ -f "$G/antigravity-cli/conversations/from-alice.pb" ] && grep -q "hi from alice" "$G/antigravity-cli/history.jsonl" && grep -q master "$G/antigravity-cli/antigravity-oauth-token" && [ "$(sel CCA-2)" = REJECT ] && [ -d "$(ls -d "$H"/.cca/accounts/alice-example-com-*)" ] && [ "$(cfgv "c[\"ports\"]")" = "{'"'"'alice@example.com'"'"': 7901}" ] && [ ! -e "$T/keychain/cca-agy-ref-$AGID" ]'
rm -rf "$AGJ" "$H/.cca/agy"; "$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c.pop("agy", None)'
run cca ls >/dev/null 2>&1
ok "（收尾）删掉 agy.json：后面的用例照没用过 agy 写" '[ ! -e "$AGJ" ] && [ "$(cfgv "\"agy\" in c")" = False ]'

fi
if sect 10f2.ios after 10f2; then
# 10f2.ios. 通过 Swipt 操控远程 iOS 设备完成登录（Claude Code、Codex、Antigravity 共用）：
# @icloud.com / @me.com / @mac.com 默认走 Safari，其余邮箱走 Chrome；绑定按邮箱记（三种工具共用）；登录网址、state 只走 swipt 的 stdin
run CCA_TTY="$(ans alice@example.com '' 2)" cca codex add >/dev/null 2>&1
run CCA_TTY="$(ans icloud1@icloud.com 苹号 1)" cca add >/dev/null 2>&1
out_bad=$(run cca ios bind alice "http://tok-secret@192.0.2.10:8080" 2>&1); rc_bad=$?
out_b1=$(run cca ios bind 苹号 "iPhone-SE3-1" 2>&1); rc_b1=$?
out_b2=$(run cca ios bind alice "iPhone-SE3-2" --swipt-config "$T/swipt-cfg" 2>&1); rc_b2=$?
out_t=$(run cca ios test 苹号 2>&1); rc_t=$?
st_ios=$(gj state)
ok "cca ios bind / test：拒绝带访问令牌的设备 URL；@icloud.com 默认走 Safari，普通邮箱默认走 Chrome；同一个邮箱在 Claude / Codex / Antigravity 三种工具下共用同一份绑定" '[ $rc_bad -ne 0 ] && printf "%s" "$out_bad" | grep -q "不能直接带访问令牌" && [ $rc_b1 -eq 0 ] && [ $rc_b2 -eq 0 ] && [ $rc_t -eq 0 ] && printf "%s" "$out_t" | grep -qF "已连上 iOS 设备 iPhone-SE3-1（iPhone14,6，iOS 27.2，已锁屏）· 登录默认使用 Safari" && printf "%s" "$st_ios" | jok "d[\"config\"][\"ios_login\"][\"configured\"] is True and all((lambda a: a[\"can\"][\"ios_login\"] is True and a[\"ios_login\"][\"ready\"] is True and a[\"ios_login\"][\"device\"] == \"iPhone-SE3-2\" and a[\"ios_login\"][\"browser\"] == \"chrome\")([x for x in t[\"accounts\"] if x[\"email\"] == \"alice@example.com\"][0]) for t in d[\"tools\"])"'

# 1) Claude Code（@icloud.com → Safari，含人机验证暂停 q=ios.verify 后继续取回授权码）：不开本机浏览器，OAuth URL 不进 swipt 参数
: > "$T/swipt.log"; : > open.log; echo st-ios-claude > "$T/oauth_flow"; touch "$T/swipt_need_human"
out_c=$(run CCA_TTY="$(ans '')" cca login 苹号 2>&1); rc_c=$?
rm -f "$T/oauth_flow" "$T/swipt_need_human"
ok "Claude iOS 远程登录：@icloud.com 自动用 Safari；遇人机验证暂停保持手机亮屏，用户回车确认后继续取回授权码并转交本机回调完成登录；不开本机 Chrome，登录网址不出现在 swipt 参数里" '[ $rc_c -eq 0 ] && printf "%s" "$out_c" | grep -q "人机验证" && printf "%s" "$out_c" | grep -q "苹号（icloud1@icloud.com） 已重新登录" && [ ! -s open.log ] && grep -q "SWIPT-CFG: dev=iPhone-SE3-1 phase=start tool=claude browser=safari email=icloud1@icloud.com " "$T/swipt.log" && grep -q "SWIPT-CFG: dev=iPhone-SE3-1 phase=collect tool=claude browser=safari email=icloud1@icloud.com " "$T/swipt.log" && ! grep -q "oauth/authorize" "$T/swipt.log" && ! grep -q "st-ios-claude" "$T/swipt.log"'

# 2) Codex（alice@example.com → Chrome，共用刚才在 Claude 下绑定的 iPhone-SE3-2 与 --swipt-config）
: > "$T/swipt.log"; : > open.log; echo st-ios-codex > "$T/oauth_flow"
out=$(run cca codex login alice 2>&1); rc_x=$?; out_x=$out
rm -f "$T/oauth_flow"
ok "Codex iOS 远程登录：共用同一个邮箱绑定的 iPhone-SE3-2（Chrome + XDG_CONFIG_HOME），经 app-server 本机回调完成登录，不开本机 Chrome" '[ $rc_x -eq 0 ] && printf "%s" "$out_x" | grep -q "alice@example.com 已重新登录" && [ ! -s open.log ] && grep -q "SWIPT-ARGS: repl run -d iPhone-SE3-2 - XDG=$T/swipt-cfg" "$T/swipt.log" && grep -q "SWIPT-CFG: dev=iPhone-SE3-2 phase=start tool=codex browser=chrome email=alice@example.com " "$T/swipt.log"'

# 2b) 经 SSH 让控机跑 swipt（假 ssh 的 swiptmac 和 sshd 一样把命令交给登录 shell）：控机地址、密钥、每台手机自己的配置目录由解析程序给，或者写在设置里。
#     设备名、目录里带中文和空格；登录网址、state 只走 stdin，不进 ssh 的命令行
cat > "$T/ssh_resolver.sh" <<'RS'
#!/bin/bash
case "$(cat)" in
	*cleanup*) printf '{"ok":true}\n' ;;
	*) printf '{"ok":true,"device":"小明的 iPhone","label":"SE3-9","ssh":"ops@swiptmac:2222","ssh_key":"%s","config_home":"/Users/ops/swipt se3/UDID-9","cleanup":true}\n' "$CCA_T/swipt key" ;;
esac
RS
chmod +x "$T/ssh_resolver.sh"
run cca ios forget --account alice >/dev/null 2>&1
run cca ios setup --resolver "$T/ssh_resolver.sh" >/dev/null 2>&1
: > "$T/swipt.log"; : > "$T/ssh.log"; : > "$T/ssh.env"; : > open.log; echo st-ios-ssh > "$T/oauth_flow"
out_st=$(run cca ios test alice 2>&1); rc_st=$?
out=$(run cca codex login alice 2>&1); rc_sl=$?; out_sl=$out
rm -f "$T/oauth_flow"
ok "iOS 远程登录经 SSH 连控机：照解析程序给的地址、端口、密钥连，配置目录和设备名原样到控机的 swipt 手里（测试连接、完成登录都是），等解析程序之前先说一声可能要几分钟，登录网址和 state 不进 ssh 的命令行" '[ $rc_st -eq 0 ] && printf "%s" "$out_st" | grep -qF "已连上 iOS 设备 小明的 iPhone（" && [ $rc_sl -eq 0 ] && printf "%s" "$out_sl" | grep -q "alice@example.com 已重新登录" && [ ! -s open.log ] && [ "$(grep -cxF "SWIPT-MAC: HOME=$T/swiptmac" "$T/swipt.log")" = 2 ] && [ "$(grep -cxF "SWIPT-ARGS: repl run -d 小明的 iPhone - XDG=/Users/ops/swipt se3/UDID-9" "$T/swipt.log")" = 2 ] && [ "$(printf "%s\n%s\n" "$out_st" "$out_sl" | grep -c "正在找 alice@example.com 的 iOS 设备：.*可能要几分钟")" = 2 ] && [ "$(grep -cF "[-p] [2222] [-i] [$T/swipt key] [--] [ops@swiptmac] " "$T/ssh.env")" = 2 ] && ! grep -qE "oauth/authorize|st-ios-ssh" "$T/ssh.env" "$T/ssh.log" "$T/swipt.log"'
run cca ios setup --resolver "" --ssh ops@swiptmac --swipt-config "~/.config/swipt x" >/dev/null 2>&1
run cca ios bind alice iPhone-SE3-9 >/dev/null 2>&1
: > "$T/swipt.log"
out=$(run cca ios test alice 2>&1); rc_s1=$?
run cca ios setup --ssh "" >/dev/null 2>&1
out=$out$(run cca ios test alice 2>&1); rc_s2=$?
run cca ios setup --swipt-config "" >/dev/null 2>&1; run cca ios forget --account alice >/dev/null 2>&1
ok "Swipt 配置目录写成 ~/…：经 SSH 时是控机上的主目录，本机跑 swipt 时是自己的；单独绑定了设备的不问解析程序，也不说要等" '[ $rc_s1 -eq 0 ] && [ $rc_s2 -eq 0 ] && [ "$(grep -xF -A1 "SWIPT-MAC: HOME=$T/swiptmac" "$T/swipt.log" | tail -n 1)" = "SWIPT-ARGS: repl run -d iPhone-SE3-9 - XDG=$T/swiptmac/.config/swipt x" ] && grep -qxF "SWIPT-ARGS: repl run -d iPhone-SE3-9 - XDG=$H/.config/swipt x" "$T/swipt.log" && ! printf "%s" "$out" | grep -q "正在找"'

# 2c) 登录着的账号重新登录：先找到手机、再退出原来的登录。解析程序没找到时三种工具的账号都还登录着；找到了才退出，换成新的登录
#    （这个解析程序找到时在假 claude、codex 的日志里各记一行 RESOLVED，和它们自己记的 LOGOUT 比先后）
cat > "$T/relogin_resolver.sh" <<'RS'
#!/bin/bash
case "$(cat)" in *cleanup*) printf '{"ok":true}\n'; exit 0 ;; esac
[ -f "$CCA_T/phone_ready" ] || { printf '{"ok":false,"error":"SE3-7 的定位没有对齐"}\n'; exit 1; }
echo RESOLVED >> "$CCA_T/claude.log"; echo RESOLVED >> "$CCA_T/codex.log"
printf '{"ok":true,"device":"iPhone-Resolved-7","label":"SE3-7","browser":"chrome","cleanup":true}\n'
RS
chmod +x "$T/relogin_resolver.sh"
run cca ios forget --account 苹号 >/dev/null 2>&1
run cca ios setup --resolver "$T/relogin_resolver.sh" >/dev/null 2>&1
icu=$(ls -d "$H"/.cca/accounts/icloud1-icloud-com-*)/usage.json; printf '{"login_plan": "pro"}' > "$icu"   # 查用量时记下的“登录时的套餐”：登录换掉了才作废
rm -f "$T/phone_ready"; : > claude.log; : > codex.log; : > "$T/swipt.log"
ev_k() { evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"error\" and e[\"message\"] == \"设备解析失败：SE3-7 的定位没有对齐\""; }   # App 照它说原因
out=$(runev cca login 苹号 --ios 2>&1); rc_k=$?; ev_k; rc_k=$rc_k$?
out=$out$(runev cca codex login alice --ios 2>&1); rc_k=$rc_k$?; ev_k; rc_k=$rc_k$?
out=$out$(runev cca agy login alice --ios 2>&1); rc_k=$rc_k$?; ev_k; rc_k=$rc_k$?
runev cca ios test alice >/dev/null 2>&1; rc_kt=$?; ev_k; rc_kt=$rc_kt$?
st_k=$(gj state); n_k=$(cat claude.log codex.log "$T/swipt.log" | grep -cE "LOGOUT|SWIPT"); pl_k=$(grep -c login_plan "$icu")
ok "登录着的账号在 iOS 设备上重新登录，解析程序没找到手机：三种工具的账号都没退出，说了原因和原来的登录还在（App 收到的 fail 事件也是这个原因，测试连接时一样）" '[ "$rc_k" = 101010 ] && [ "$rc_kt" = 10 ] && [ "$(printf "%s" "$out" | grep -o "设备解析失败：SE3-7 的定位没有对齐" | grep -c .)" = 3 ] && [ "$(printf "%s" "$out" | grep -o "原来的登录还在，没有退出" | grep -c .)" = 3 ] && [ "$n_k" = 0 ] && [ "$pl_k" = 1 ] && printf "%s" "$st_k" | jok "[x[\"login\"] for x in d[\"tools\"][0][\"accounts\"] if x[\"email\"] == \"icloud1@icloud.com\"] == [\"logged_in\"] and [x[\"login\"] for x in d[\"tools\"][1][\"accounts\"] if x[\"email\"] == \"alice@example.com\"] == [\"logged_in\"] and [x[\"login\"] for x in d[\"tools\"][2][\"accounts\"] if x[\"email\"] == \"alice@example.com\"] == [\"logged_in\"]"'
# 说得很长的缩成一句：Python 的 subprocess 把整条 ssh 命令写在异常里，只留程序名；没说原因就崩了的，用 stderr 的最后一行；退出码 0 但说不行的一样
cat > "$T/wordy_resolver.sh" <<'RS'
#!/bin/bash
cat >/dev/null
long="Command '['ssh', '-i', '/Users/x/.ssh/example', 'ops@192.0.2.10', 'python3 -c \"$(printf 'import os; %.0s' $(seq 300))\"']' returned non-zero exit status 1."
case "$(cat "$CCA_T/wordy")" in
	json) printf '{"ok":false,"error":"%s"}\n' "SE3-7 准备没有成功：${long//\"/\\\"}"; exit 1 ;;
	zero) printf '{"ok":false,"error":"%s"}\n' "SE3-7 准备没有成功：${long//\"/\\\"}" ;;
	*) printf 'Traceback (most recent call last):\n  File "x.py", line 3\nValueError: 登记表打不开\n' >&2; exit 1 ;;
esac
RS
chmod +x "$T/wordy_resolver.sh"
run cca ios setup --resolver "$T/wordy_resolver.sh" >/dev/null 2>&1
out=""; for k in json zero crash; do echo "$k" > "$T/wordy"; out=$out$(run cca ios test alice 2>&1 | grep -v "正在找")$'\n'; done
run cca ios setup --resolver "$T/relogin_resolver.sh" >/dev/null 2>&1
ok "设备解析程序说了一大段的，只说一句原因：整条 ssh 命令只留程序名（地址、密钥路径不出来），崩了的是最后一行" '[ "$(printf "%s" "$out" | grep -c "SE3-7 准备没有成功：ssh 没有成功（退出码 1）$")" = 2 ] && printf "%s" "$out" | grep -q "设备解析失败：ValueError: 登记表打不开$" && ! printf "%s" "$out" | grep -qE "192\.0\.2\.10|import os|Traceback|\.ssh"'
touch "$T/phone_ready"; echo st-ios-again > "$T/oauth_flow"
out=$(run cca login 苹号 --ios 2>&1); rc_k=$?
echo st-ios-again > "$T/oauth_flow"
out=$out$(run cca codex login alice --ios 2>&1); rc_k=$rc_k$?
rm -f "$T/oauth_flow"; echo st-ios-agy > "$T/agy_state"; : > agy.log
out=$out$(run cca agy login alice --ios 2>&1); rc_k=$rc_k$?
rm -f "$T/agy_state"
ok "找到手机以后才退出原来的登录，换成新的（三种工具都是）" '[ "$rc_k" = 000 ] && [ "$(printf "%s" "$out" | grep -o "已重新登录" | grep -c .)" = 3 ] && ! grep -q login_plan "$icu" && grep -q "AGY-EXCHANGE code=good-ios-agy " agy.log && [ "$(grep -oE "^(RESOLVED|LOGOUT)" claude.log | tr "\n" " ")" = "RESOLVED LOGOUT RESOLVED RESOLVED " ] && [ "$(grep -oE "^(RESOLVED|LOGOUT)" codex.log | tr "\n" " ")" = "RESOLVED RESOLVED LOGOUT RESOLVED " ]'
runev cca login 苹号 --ios >/dev/null 2>&1; rc_ku=$?   # 这一次假 claude 不给登录网址
rm -f "$T/phone_ready"; run cca ios bind 苹号 "iPhone-SE3-1" >/dev/null 2>&1   # 绑定放回去
ok "在 iOS 设备上登录半路没成（登录命令没给登录网址）：fail 事件里是原因，不只是退出码" '[ $rc_ku -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"error\" and e[\"message\"].startswith(\"没拿到登录网址\")"'

# 3) Antigravity（外部 --resolver 解析设备 + 收尾回调 cleanup）：agy 的 fd 3 保持关闭，授权码写进 stdin 完成登录
cat > "$T/fake_resolver.sh" <<'RS'
#!/bin/bash
req=$(cat)
echo "RESOLVER: $req" >> "$CCA_T/resolver.log"
case "$req" in
	*'"op": "cleanup"'*|*'"op":"cleanup"'*) printf '{"ok":true}\n' ;;
	*) printf '{"ok":true,"device":"iPhone-Resolved-7","label":"SE3-7","browser":"chrome","cleanup":true,"cleanup_state":{"restored":1}}\n' ;;
esac
RS
chmod +x "$T/fake_resolver.sh"
run cca ios forget --account alice >/dev/null 2>&1
run cca ios setup --resolver "$T/fake_resolver.sh" >/dev/null 2>&1
: > "$T/swipt.log"; : > "$T/resolver.log"; : > open.log; echo st-ios-agy > "$T/agy_state"
out=$(run cca agy login alice 2>&1); rc_a=$?; out_a=$out
rm -f "$T/agy_state"
ok "Antigravity iOS 远程登录（外部 --resolver）：经 stdin JSON 解析设备、用手机 Chrome 取回授权码写入 agy 的 stdin（agy 自身 fd3=closed），结束后回调解析器 cleanup" '[ $rc_a -eq 0 ] && printf "%s" "$out_a" | grep -q "alice@example.com 已重新登录" && [ ! -s open.log ] && grep -q "AGY-EXCHANGE code=good-ios-agy " agy.log && alast ENV | grep -q "fd3=closed" && grep -q "SWIPT-CFG: dev=iPhone-Resolved-7 phase=start tool=agy browser=chrome email=alice@example.com " "$T/swipt.log" && grep -Eq "\"op\": ?\"resolve\"" "$T/resolver.log" && grep -Eq "\"op\": ?\"cleanup\"" "$T/resolver.log"'

# 4) 手机的实时画面（控机的 Device Hub，swipt-remote.1；docs/dev/ios-login.md「实时画面」、PROTOCOL 4.15）：登录的整个过程里都看得到。cca 起的辅助程序在本机
#    开一个只活这一次的桥，令牌由它带上（不进事件、网页、命令行）；cca 操作的时候只能看，停下来要人验证的那一段才能点按、输入；拿到授权码先断开
#    画面、再锁屏。假的 Hub（ios_hub.rb）把握手和收到的每一条记在 hub.log，画面断开时在 swipt.log 里记一行 HUB-CLOSED（和锁屏比先后）；看画面的
#    （ios_view.rb）扮演 App：swipt_hold 在时假的 swipt 停在“正在操作”
cat > "$T/ios_hub.rb" <<'RB'
require "socket"; require "digest/sha1"; require "base64"
t = ARGV[0]
log = ->(l) { File.open("#{t}/hub.log", "a") { |f| f.puts(l) } }
srv = TCPServer.new("127.0.0.1", 0)
File.write("#{t}/hub.port", srv.addr[1].to_s)
while (c = srv.accept)
  Thread.new(c) do |s|
    req = ""
    req << s.readpartial(2048) until req.include?("\r\n\r\n")
    log.(req.lines.map(&:strip).join(" | "))
    m = req.match(/^Sec-WebSocket-Key:\s*(\S+)/i)
    unless m   # 开画面前先问一句认不认得这台手机（不升级）
      s.write("HTTP/1.1 426 Upgrade Required\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
      next s.close
    end
    acc = Base64.strict_encode64(Digest::SHA1.digest("#{m[1]}258EAFA5-E914-47DA-95CA-C5AB0DC85B11"))
    s.write("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: #{acc}\r\nSec-WebSocket-Protocol: swipt-remote.1\r\n\r\n")
    hello = "{\"type\":\"hello\",\"name\":\"iPhone SE3-1\",\"model\":\"iPhone14,6\",\"os\":\"27.2\",\"build\":\"24C\",\"screen\":{\"width\":375,\"height\":667,\"scale\":2,\"orientation\":\"portrait\"},\"video\":{\"width\":750,\"height\":1334,\"scale\":2}}"
    s.write([0x81, 126, hello.bytesize].pack("CCn") + hello)
    begin
      while (h = s.read(2)) && (h.bytes[0] & 0x0f) != 8
        n = h.bytes[1] & 0x7f
        n = s.read(2).unpack("n")[0] if n == 126
        mask = s.read(4).bytes
        log.("HUB-IN: " + s.read(n).to_s.bytes.each_with_index.map { |b, i| (b ^ mask[i % 4]).chr }.join)
      end
    rescue SystemCallError, NoMethodError
    end
    File.open("#{t}/swipt.log", "a") { |f| f.puts("HUB-CLOSED") }
    s.close
  end
end
RB
cat > "$T/ios_view.rb" <<'RB'
require "json"; require "socket"; require "uri"
t = ARGV[0]
till = lambda do |what, &ok|   # 最多等 15 秒
  300.times { r = ok.call; return r if r; sleep 0.05 }
  puts "没等到：#{what}"; exit 1
end
screen = lambda do |what, &ok|   # 等 cca 发来这样的 screen 事件
  till.(what) { File.readlines("#{t}/ios_ev.jsonl").map { |l| JSON.parse(l) rescue {} }.find { |x| x["ev"] == "screen" && x["ws"] && ok.call(x) } }
end
ev = screen.("画面的 screen 事件") { true }
puts "SCREEN #{ev["label"]}"
ws, web = URI.parse(ev["ws"]), URI.parse(ev["web"])
get = lambda do |path|
  s = TCPSocket.new(web.host, web.port)
  s.write("GET #{path} HTTP/1.1\r\nHost: #{web.host}:#{web.port}\r\n\r\n")
  r = s.read; s.close; r
end
page = get.("/")
puts "PAGE" if page.include?("200 OK") && page.include?("VideoDecoder") && !page.include?("hub-secret-tok-777") && !page.include?(web.fragment)
s = TCPSocket.new(ws.host, ws.port)
s.write("GET #{ws.path} HTTP/1.1\r\nHost: #{ws.host}:#{ws.port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Protocol: swipt-remote.1\r\n\r\n")
up = ""
up << s.readpartial(2048) until up.include?("iPhone SE3-1")
puts "LIVE" if up.include?("101 Switching Protocols")
say = lambda do |text|
  mask = [0x11, 0x22, 0x33, 0x44]
  s.write([0x81, 0x80 | text.bytesize, *mask].pack("C6") + text.bytes.each_with_index.map { |b, i| (b ^ mask[i % 4]).chr }.join)
end
hub = ->(text) { File.read("#{t}/hub.log").include?("HUB-IN: " + text) }
say.('{"type":"unlock"}')       # cca 还在操作：到不了手机
say.('{"type":"keyframe"}')     # 要一帧完整的画面：什么时候都行（它到了，前面那条也已经判过了）
till.("keyframe 到 Hub") { hub.('{"type":"keyframe"}') }
puts get.("/state/#{web.fragment}")[/\{.*\}/]
File.delete("#{t}/swipt_hold")
screen.("轮到人的 screen 事件") { |x| x["hands"] == true && x["ws"] == ev["ws"] && x["web"] == ev["web"] }
puts get.("/state/#{web.fragment}")[/\{.*\}/]
say.('{"type":"button","name":"home","down":true}')   # 按着不松：轮到 cca 接着操作时由桥替它松开
till.("按键到 Hub") { hub.('{"type":"button","name":"home","down":true}') }
puts "HANDS"; STDOUT.flush
File.write("#{t}/view_done", "")
begin
  loop { s.readpartial(4096) }
rescue EOFError, SystemCallError
  puts "ENDED"
end
RB
printf 'hub-secret-tok-777\n' > "$T/hub-token"
chmod 600 "$T/hub-token"; rm -f "$T/hub.port"
/usr/bin/ruby "$T/ios_hub.rb" "$T" >/dev/null 2>&1 &
hub_pid=$!
for _ in $(seq 1 100); do [ -s "$T/hub.port" ] && break; sleep 0.05; done
run cca ios setup --resolver "" --hub-port "$(cat "$T/hub.port")" --hub-token-file "$T/hub-token" >/dev/null 2>&1
: > "$T/hub.log"; : > "$T/swipt.log"; : > "$T/ios_ev.jsonl"; : > open.log; : > osascript.log; echo st-ios-hub > "$T/oauth_flow"; touch "$T/swipt_need_human" "$T/swipt_hold"
rm -f "$T/ios_ans.fifo" "$T/view_done"; mkfifo "$T/ios_ans.fifo"
/usr/bin/ruby "$T/ios_view.rb" "$T" > "$T/ios_view.out" 2>&1 & view_pid=$!
(
	exec 9<>"$T/ios_ans.fifo"
	run CCA_PROMPT=1 CCA_EVENTS="$T/ios_ev.jsonl" cca login 苹号 </dev/null >"$T/ios_gui.out" 2>&1 3<&9
) &
login_pid=$!
exec 8>"$T/ios_ans.fifo"
for _ in $(seq 1 600); do   # 看画面的点过了再答
	[ -e "$T/view_done" ] && break
	kill -0 "$login_pid" 2>/dev/null && kill -0 "$view_pid" 2>/dev/null || break
	sleep 0.05
done
rm -f "$T/swipt_hold"
printf '1 v \n' >&8
exec 8>&-
wait "$login_pid"; rc_hub=$?
wait "$view_pid"
rm -f "$T/oauth_flow" "$T/swipt_need_human" "$T/ios_ans.fifo" "$T/view_done"
ios_seq() {   # 登录时 App 收到的事件（ios_ev.jsonl），按先后：问、画面（带着哪几项）、结果
	"$TESTBIN" val -s "a1=$T/ios_ev.jsonl" '" ".join([e["ev"] + "".join(["+" + k for k in ["ws", "web", "hands", "why"] if k in e]) for e in map(json.loads, open(a1)) if e["ev"] in ["ask", "screen", "result", "fail"]])'
}
view=$(tr '\n' ' ' < "$T/ios_view.out"); hub_in=$(sed -n 's/^HUB-IN: //p' "$T/hub.log" | tr '\n' '|')
hub_seq=$(grep -oE "phase=(start|collect|lock)|HUB-CLOSED" "$T/swipt.log" | tr "\n" " ")
ok "在 iOS 设备上登录，App 里从头到尾看得到手机的画面：开始找手机时就发 screen 事件（本机的一次性地址，cca 操作时只能看），停下来要人验证时还是那个地址、带着 hands（轮到人操作），锁屏前说画面结束了；令牌只由本机的桥带给 Hub，不在事件、网页里" '[ $rc_hub -eq 0 ] && [ "${view%%\{*}" = "SCREEN iPhone-SE3-1 PAGE LIVE " ] && ios_seq | grep -qxE "screen\+ws\+web (ask screen\+ws\+web\+hands|screen\+ws\+web\+hands ask) (screen\+ws\+web )?screen result" && "$TESTBIN" val -s "a1=$T/ios_ev.jsonl" "(lambda es: [e[\"q\"] for e in es if e[\"ev\"] == \"ask\"] == [\"ios.verify\"] and len(set([e[\"ws\"] + e[\"web\"] for e in es if \"ws\" in e])) == 1 and [e[\"code\"] for e in es if e[\"ev\"] == \"result\"] == [\"ios_logged_in\"])(list(map(json.loads, open(a1))))" | grep -qx True && ! grep -q "hub-secret-tok-777" "$T/ios_ev.jsonl" && [ "$(grep -c "Authorization: Bearer hub-secret-tok-777" "$T/hub.log")" = 2 ] && [ ! -s open.log ] && [ ! -s osascript.log ]'
ok "cca 操作手机时画面只能看（点按、按键拦在本机，到不了手机），停下来要人验证的那一段才放行，人按着没松的由 cca 松开；拿到授权码先断开画面、再锁屏" '[ "${view#*LIVE }" = "{\"hands\": false} {\"hands\": true} HANDS ENDED " ] && [ "$hub_in" = "{\"type\":\"keyframe\"}|{\"type\":\"button\",\"name\":\"home\",\"down\":true}|{\"type\": \"button\", \"name\": \"home\", \"down\": false}|" ] && [ "$hub_seq" = "phase=start phase=collect HUB-CLOSED phase=lock " ]'

# 5) 终端里：打出本机网页的链接、在浏览器里打开（地址里有一次性凭证，经 stdin 交给 osascript，不进命令行）；经 SSH 连过来的不开；
#    cca ios setup --screen off 关掉（停下来要人验证时照样给链接，那时画面是用来操作的）
scr_run() {   # scr_run [环境…]：在终端里登录一次（中途停下来要人验证），输出在 scr_out，打开的网页在 osascript.log
	: > osascript.log; : > "$T/swipt.log"; echo st-ios-scr > "$T/oauth_flow"; touch "$T/swipt_need_human"
	scr_out=$(run "$@" CCA_TTY="$(ans '')" cca login 苹号 2>&1); scr_rc=$?
	rm -f "$T/oauth_flow" "$T/swipt_need_human"
	scr_n=$(printf '%s\n' "$scr_out" | grep -c '实时画面（cca 操作的时候只能看）：http://127\.0\.0\.1:[0-9]*/#[0-9a-f]\{32\}$')
	scr_ask=$(printf '%s\n' "$scr_out" | grep -c '的实时画面里就能点按、输入，完成验证：http://127\.0\.0\.1:')
}
scr_run; scr1="$scr_rc $scr_n $scr_ask $(grep -c '^open location "http://127\.0\.0\.1:[0-9]*/#[0-9a-f]\{32\}"$' osascript.log) $(grep -c '^OSA \[-\]$' osascript.log)"
scr_lock=$(grep -c "phase=lock" "$T/swipt.log")
scr_run SSH_CONNECTION="192.0.2.9 1 192.0.2.8 22"; scr2="$scr_rc $scr_n $scr_ask $(grep -c "open location" osascript.log)"
out=$(runev cca ios setup --screen off 2>&1); rc=$?; st_scr=$(gj state)
scr_run; scr3="$scr_rc $scr_n $scr_ask $(grep -c "open location" osascript.log)"
run cca ios setup --screen on >/dev/null 2>&1; st_scr2=$(gj state)
run cca ios setup --hub-port "" --hub-token-file "" >/dev/null 2>&1
ok "终端里登录：打出手机画面的链接、在浏览器里打开（经 stdin 给 osascript）；经 SSH 连过来的不打开、不提；--screen off 以后也不开（state 的 config.ios_login.screen），要人验证时照样给得出链接" '[ "$scr1" = "0 1 1 1 1" ] && [ "$scr_lock" = 1 ] && [ "$scr2" = "0 0 1 0" ] && [ $rc -eq 0 ] && printf "%s" "$st_scr" | jok "d[\"config\"][\"ios_login\"][\"screen\"] is False" && [ "$scr3" = "0 0 1 0" ] && printf "%s" "$st_scr2" | jok "d[\"config\"][\"ios_login\"][\"screen\"] is True"'
scr_run; ok "这次看不了画面（没有在跑的 Device Hub）：说一声原因，登录照样" '[ "$scr_rc $scr_n $scr_ask" = "0 0 0" ] && printf "%s" "$scr_out" | grep -q "这次没有手机画面：.*Device Hub" && printf "%s" "$scr_out" | grep -q "已重新登录"'

# 6) 手机是 Team 指定的（cca team ios，docs/dev/team.md「iOS 登录」；管理员那一半在 11b3d，两种账号共用、导出导入在 tests/team.rs 的 phones）：这台 Mac 上
#    什么都没配，登录时也照它：经 SSH 问控机上登记了哪些手机，找到设备名和它的配置目录
run cca ios forget --account alice >/dev/null 2>&1; run cca ios forget --default >/dev/null 2>&1
mkdir -p "$T/swiptmac/.config/swipt-t/cli/UDID-A/swipt" "$T/swiptmac/.config/swipt-t/cli/UDID-B/swipt"
printf '{"iPhone-SE3-21": "http://phone-secret-21@192.0.2.61:62078"}\n' > "$T/swiptmac/.config/swipt-t/cli/UDID-A/swipt/devices.json"
printf '{"iPhone-SE3-2": "http://phone-secret-2@192.0.2.62:62078"}\n' > "$T/swiptmac/.config/swipt-t/cli/UDID-B/swipt/devices.json"
cp "$CX" "$T/ph-codex.bak"; cp "$H/.cca/config.json" "$T/ph-config.bak"
ph_team() {   # ph_team 控机 [手机 [别的几项]]：这台设备在 Team「手机组」里，它给 alice 的 ChatGPT 账号指定在这台手机（SE3-2）上登录；别的几项是接在后面的 JSON
	tm_fake 手机组 '{"accounts": {"codex": {"alice@example.com": "US-B"}}, "ios_login": {"devices": {"alice@example.com": "'"${2:-SE3-2}"'"}, "ssh": "'"$1"'", "config_home": "~/.config/swipt-t/cli/*"'"${3:+, $3}"'}}' >/dev/null
}
ph_login() {   # ph_login [参数…]：登录 alice 的 ChatGPT 账号
	: > "$T/swipt.log"; : > "$T/ssh.env"; : > open.log; echo st-ios-team > "$T/oauth_flow"
	ph_out=$(run CCA_TTY="$(ans)" cca codex login alice "$@" 2>&1); ph_rc=$?
	rm -f "$T/oauth_flow"
}
ph_team ops@swiptmac:2222
ph_st=$(gj state); ph_login
ok "Team 指定了在哪台 iPhone 上登录：这台 Mac 上什么都没配，登录也照它——经 SSH 在控机上找到这台手机（只写了后面一截也认得，不会认成 SE3-21）和它的配置目录，不开本机的浏览器；state 说是 Team 指定的" 'printf "%s" "$ph_st" | jok "[(a[\"ios_login\"][\"source\"], a[\"ios_login\"][\"device\"], a[\"ios_login\"][\"ssh\"], a[\"ios_login\"][\"team\"][\"name\"], a[\"can\"][\"ios_login\"]) for a in d[\"tools\"][1][\"accounts\"] if a[\"email\"] == \"alice@example.com\"] == [(\"team\", \"SE3-2\", \"ops@swiptmac:2222\", \"手机组\", True)]" && [ $ph_rc -eq 0 ] && printf "%s" "$ph_out" | grep -q "alice@example.com 已重新登录" && [ ! -s open.log ] && grep -qxF "SWIPT-MAC: HOME=$T/swiptmac" "$T/swipt.log" && grep -qxF "SWIPT-ARGS: repl run -d iPhone-SE3-2 - XDG=$T/swiptmac/.config/swipt-t/cli/UDID-B" "$T/swipt.log" && ! grep -q "UDID-A" "$T/swipt.log"'
ok "控机上手机的令牌不出那台 Mac：不在 cca 说的话、ssh 的命令行、state 里" '! printf "%s%s" "$ph_out" "$ph_st" | grep -q "phone-secret" && [ -s "$T/ssh.env" ] && ! grep -qE "phone-secret|st-ios-team" "$T/ssh.env" "$T/env.log"'
run cca codex ios bind alice iPhone-SE3-1 >/dev/null 2>&1; ph_st=$(gj state)
run cca codex ios forget --account alice >/dev/null 2>&1; ph_st2=$(gj state)
ok "这台 Mac 上自己绑定了的照自己的（state 里还说得出 Team 指定的是哪台），移除绑定就回到 Team 指定的" 'ph_src="[(a[\"ios_login\"][\"source\"], a[\"ios_login\"][\"device\"], a[\"ios_login\"][\"team\"][\"device\"]) for a in d[\"tools\"][1][\"accounts\"] if a[\"email\"] == \"alice@example.com\"]"; printf "%s" "$ph_st" | jok "$ph_src == [(\"account\", \"iPhone-SE3-1\", \"SE3-2\")]" && printf "%s" "$ph_st2" | jok "$ph_src == [(\"team\", \"SE3-2\", \"SE3-2\")]"'
# 新的设备：没有登录那台 Mac 的私钥，也没连过它。Team 的配置带着私钥、主机密钥的（4.1.19 起），什么都不用备；没带主机密钥的，第一次连上时由 ssh 记下
for a in ph-key ph-mac; do ssh-keygen -q -t ed25519 -N '' -C phones -f "$T/$a" </dev/null >/dev/null 2>&1; done
ph_key="\"private_key\": \"$(awk '{ printf "%s\\n", $0 }' "$T/ph-key")\""; ph_mac=$(cut -d' ' -f1,2 "$T/ph-mac.pub"); ph_kh="$H/.ssh/known_hosts"
ph_team ops@swiptmac:2222 SE3-2 "$ph_key, \"known_hosts\": \"$ph_mac\""; ph_login; ph_rc1=$ph_rc; ph_out1=$ph_out
ph_login; ph_file=$(ls "$H"/.cca/teams/*/ios_key 2>/dev/null)
ok "新的设备上什么都没备、没连过手机接着的那台 Mac：Team 的配置带着 SSH 私钥、主机密钥，直接登录得了——主机密钥先记进 ~/.ssh/known_hosts（只记一次，说一声），cca 连它时只认 Team 说的那一把；私钥写成只给自己读写的文件给 ssh 用，不在命令行里、不说出来" '[ "$ph_rc1$ph_rc" = 00 ] && printf "%s" "$ph_out" | grep -q "alice@example.com 已重新登录" && [ "$(printf "%s\n%s\n" "$ph_out1" "$ph_out" | grep -c "「手机组」写了手机接着的 ops@swiptmac:2222 的主机密钥（SHA256:.*）：记进了这台机器的 ~/.ssh/known_hosts")" = 1 ] && [ "$(grep -cxF "[swiptmac]:2222 $ph_mac" "$ph_kh")" = 1 ] && [ "$(cat "$ph_file")" = "$(cat "$T/ph-key")" ] && [ "$(stat -f %Lp "$ph_file")" = 600 ] && [ -s "$T/ssh.env" ] && ! grep "^ARGV" "$T/ssh.env" | grep -vF "[IdentitiesOnly=yes]" | grep -q . && ! grep "^ARGV" "$T/ssh.env" | grep -vF "[StrictHostKeyChecking=yes] [-o] [HostKeyAlias=[swiptmac]:2222] [-o] [UserKnownHostsFile=\"${ph_file%key}host\"]" | grep -q . && [ "$(cat "${ph_file%key}host")" = "[swiptmac]:2222 $ph_mac" ] && grep -qF "[-i] [$ph_file] [--] [ops@swiptmac] " "$T/ssh.env" && ! grep -qF "$(sed -n 5p "$T/ph-key")" "$T/ssh.env" "$T/env.log" "$T/swipt.log" && ! printf "%s" "$ph_out1$ph_out" | grep -qF "$(sed -n 5p "$T/ph-key")"'
ph_team ops@swiptmac:2222 SE3-2 "$ph_key"; touch "$T/ssh_first"; ph_login; ph_team ops@swiptmac:2222
ok "Team 没说主机密钥是哪一把：第一次连上时由 ssh 记下（accept-new：以后变了就不连），说一声" '[ $ph_rc -eq 0 ] && [ ! -e "$T/ssh_first" ] && [ "$(printf "%s\n" "$ph_out" | grep -c "第一次连手机接着的 ops@swiptmac:2222：它的主机密钥记进了这台机器的 known_hosts")" = 1 ] && grep -qF "[StrictHostKeyChecking=accept-new]" "$T/ssh.env"'
rm -f "$ph_file" "${ph_file%key}host" "$ph_kh" "$T"/ph-key* "$T"/ph-mac*
ph_team ops@nohub
out=$(runev cca codex login alice --ios 2>&1); rc=$?; ph_kept=$(gj state)
ok "连不上 Team 说的那台 Mac，写明了 --ios：停下来说原因，原来的登录还在" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and \"nohub\" in e[\"message\"]" && printf "%s" "$out" | grep -q "原来的登录还在，没有退出" && printf "%s" "$ph_kept" | jok "[a[\"login\"] for a in d[\"tools\"][1][\"accounts\"] if a[\"email\"] == \"alice@example.com\"] == [\"logged_in\"]"'
rm -f "$T/oauth_flow"; : > "$T/swipt.log"
ph_out=$(run CCA_TTY="$(ans)" cca codex login alice 2>&1); ph_rc=$?
ok "没写 --ios 时说一声用不了、为什么，照平常的方式登录（用不了手机的人也登录得了）" '[ $ph_rc -eq 0 ] && printf "%s" "$ph_out" | grep -q "「手机组」指定在 SE3-2 上登录：.*nohub.*这次照平常的方式登录" && printf "%s" "$ph_out" | grep -q "alice@example.com 已重新登录" && [ ! -s "$T/swipt.log" ]'

# 6a) Team 写的设备解析程序（4.1.13 起，cca team ios --resolver、--from-here）是在这台机器上运行的程序：这里同意过才运行。登录时遇到了当场问，不同意的照平常的方式
#     登录；App 里先发同意事件；换了路径要再问。范围、自己配的怎么换掉这些细的在 tests/team.rs 的 phone_settings
mkdir -p "$H/phone tools"
for a in find other; do
	printf '#!/bin/bash\n{ echo "PROG %s"; cat; echo; } >> "$CCA_T/ph-prog.log"\nprintf '"'"'{"ok":true,"device":"SE3-2"}\\n'"'"'\n' "$a" > "$H/phone tools/$a"; chmod +x "$H/phone tools/$a"
done
ph_state() { printf "%s" "$1" | jok "(lambda a, t: (a[\"held\"], a[\"prepares\"], t[\"state\"], t[\"resolver\"]) == ($2))([a[\"ios_login\"] for a in d[\"tools\"][1][\"accounts\"] if a[\"email\"] == \"alice@example.com\"][0], d[\"config\"][\"ios_login\"][\"teams\"][0])"; }   # ph_state 快照 'held, prepares, Team 的 state, 它的路径'
ph_own='{k: v for k, v in c["ios"].items() if k != "accounts"}'   # 这台机器上存着的 iOS 登录设置，去掉各个账号绑定的
ph_team ops@swiptmac:2222 SE3-2 '"resolver": "~/phone tools/find"'; rm -f "$T/ph-prog.log"; : > "$T/swipt.log"; : > "$T/ssh.env"
out=$(run CCA_TTY="$(ans)" cca codex login alice 2>&1); rc=$?; ph_st=$(gj state)
ok "Team 写了设备解析程序、这台机器上还没同意过：登录时先问（说是哪个程序、路径是谁写的），直接回车是不同意——一次都不运行它，也不绕过它直接连手机，照平常的方式登录" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "让 cca 在这台机器上运行 ~/phone tools/find 吗" && printf "%s" "$out" | grep -q "路径是「手机组」的管理员写的" && printf "%s" "$out" | grep -q "还没同意运行它.*这次照平常的方式登录" && printf "%s" "$out" | grep -q "alice@example.com 已重新登录" && [ ! -e "$T/ph-prog.log" ] && [ ! -s "$T/swipt.log" ] && [ ! -s "$T/ssh.env" ] && ph_state "$ph_st" "\"ask\", False, \"ask\", \"~/phone tools/find\""'
: > open.log; echo st-ios-team > "$T/oauth_flow"
out=$(run CCA_TTY="$(ans y)" cca codex login alice 2>&1); rc=$?; ph_st=$(gj state); rm -f "$T/oauth_flow"
ok "同意了就经它登录：把 Team 指定的手机告诉它（说的是正在准备哪一台，不说在找），它只说了是哪台，配置目录照 Team 说的那台 Mac 找；这台机器上只记下同意的是哪个 Team 的哪个路径" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "alice@example.com 已重新登录" && printf "%s" "$out" | grep -q "正在准备 alice@example.com 的 iOS 设备 SE3-2：.*可能要几分钟" && ! printf "%s" "$out" | grep -q "正在找" && [ ! -s open.log ] && [ "$(grep -c "^PROG find$" "$T/ph-prog.log")" = 1 ] && grep -q "\"device\": \"SE3-2\"" "$T/ph-prog.log" && grep -qxF "SWIPT-ARGS: repl run -d iPhone-SE3-2 - XDG=$T/swiptmac/.config/swipt-t/cli/UDID-B" "$T/swipt.log" && cfgok "[list(x.values()) for x in $ph_own.values()] == [[{\"resolver\": \"~/phone tools/find\"}]]" && ph_state "$ph_st" "None, True, \"used\", \"~/phone tools/find\""'
ph_team ops@swiptmac:2222 SE3-2 '"resolver": "~/phone tools/other"'; rm -f "$T/ph-prog.log"
out=$(runev cca ios import 2>&1); rc=$?; ph_st=$(gj state)
ph_grant=$("$TESTBIN" val -s "a1=$T/ev.jsonl" 'next(e["grant"] for e in map(json.loads, open(a1)) if e.get("ev") == "consent")' 2>/dev/null)
ok "管理员换了路径要再同意一次；App 里 cca ios import 先发同意事件（ios_import，默认不同意，说清楚是哪个程序），什么都不改" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"ios_import\" and e[\"default\"] == \"no\" and \"~/phone tools/other\" in e[\"question\"] and \"手机组\" in e[\"detail\"]" && ph_state "$ph_st" "\"ask\", False, \"ask\", \"~/phone tools/other\""'
runev CCA_GRANT="${ph_grant%??}00" cca ios import >/dev/null 2>&1; rc=$?
out=$(runev CCA_GRANT="$ph_grant" cca ios import 手机组 2>&1); rc2=$?; ph_res=$(lastres); ph_st=$(gj state)
out2=$(runev cca ios import 2>&1); rc3=$?
ok "带着同意重新运行才记下（结果事件 ios_ready），范围对不上的不算；再导入一次说已经在照它的设置，不问" '[ $rc -ne 0 ] && [ $rc2 -eq 0 ] && [ "$ph_res" = ios_ready ] && ph_state "$ph_st" "None, True, \"used\", \"~/phone tools/other\"" && [ $rc3 -eq 0 ] && printf "%s" "$out2" | grep -q "登录「手机组」给的账号时已经在照它的设置" && [ "$(evn consent)" = 0 ] && [ ! -e "$T/ph-prog.log" ]'
out=$(run cca codex ios forget --team 手机组 2>&1); rc=$?; echo st-ios-team > "$T/oauth_flow"
out2=$(sess '{"consent.ios_import":[{"v":"n"}]}' -- cca codex login alice --ios 2>&1); rc2=$?; ph_asks=$(asks); ph_kept=$(gj state)
out3=$(sess '{"consent.ios_import":[{"v":"y"}]}' -- cca codex login alice --ios 2>&1); rc3=$?; rm -f "$T/oauth_flow"
ok "cca ios forget --team：不再运行它，下次要重新同意；App 里写明了在 iOS 设备上登录的也当场问：不同意就停下（原来的登录还在），同意了接着登录" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "这台机器上不再运行「手机组」的设备解析程序" && [ $rc2 -ne 0 ] && [ "$ph_asks" = consent.ios_import ] && printf "%s" "$out2" | grep -q "原来的登录还在，没有退出" && printf "%s" "$ph_kept" | jok "[a[\"login\"] for a in d[\"tools\"][1][\"accounts\"] if a[\"email\"] == \"alice@example.com\"] == [\"logged_in\"]" && [ $rc3 -eq 0 ] && [ "$(asks)" = consent.ios_import ] && [ "$(lastres)" = ios_logged_in ] && [ "$(grep -c "^PROG other$" "$T/ph-prog.log")" = 1 ]'
run cca ios forget --team 手机组 >/dev/null 2>&1; rm -f "$T/ph-prog.log"
out=$(runev cca codex ios test alice 2>&1); rc=$?; ph_ev=$(evn consent); ph_ran=$(cat "$T/ph-prog.log" 2>/dev/null)
ph_grant=$("$TESTBIN" val -s "a1=$T/ev.jsonl" 'next(e["grant"] for e in map(json.loads, open(a1)) if e.get("ev") == "consent" and e["item"] == "ios_import")' 2>/dev/null)
out2=$(runev CCA_GRANT="$ph_grant" cca codex ios test alice 2>&1); rc2=$?
ok "App 里的「测试 iOS 设备连接」不是提问会话：Team 的设备解析程序还没同意过的，先发同意事件、不去连；带着同意重跑，由它准备好手机再连" '[ $rc -ne 0 ] && [ "$ph_ev" = 1 ] && [ -z "$ph_ran" ] && [ $rc2 -eq 0 ] && [ "$(lastres)" = ios_tested ] && [ "$(grep -c "^PROG other$" "$T/ph-prog.log")" = 1 ]'
run cca ios setup --hub-port 9100 >/dev/null 2>&1; ph_st=$(gj state)
out=$(run CCA_TTY="$(ans '')" cca ios import 2>&1); rc=$?
ok "这台机器上自己配了、和 Team 的不一样：照自己的；cca ios import 问要不要去掉自己配的，直接回车是去掉" 'ph_state "$ph_st" "None, True, \"own\", \"~/phone tools/other\"" && [ $rc -eq 0 ] && printf "%s" "$out" | grep -q "这台机器上自己配的会去掉：.*Device Hub 端口 9100" && cfgok "list($ph_own) == [\"teams\"]"'
ph_team ops@swiptmac:2222 SE3-2 '"resolver": "~/phone tools/gone"'; : > "$T/swipt.log"
out=$(runev cca ios import 2>&1); rc=$?; evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"ios_program\""; ph_ev=$?
out2=$(run CCA_TTY="$(ans)" cca codex login alice 2>&1); rc2=$?; ph_st=$(gj state)
ok "Team 写的设备解析程序这台机器上没有：导入说缺哪个、放在别处的怎么写（fail 事件 ios_program），不问；登录说一声，照平常的方式" '[ $rc -ne 0 ] && [ $ph_ev -eq 0 ] && [ "$(evn consent)" = 0 ] && printf "%s" "$out" | grep -qF "~/phone tools/gone" && [ $rc2 -eq 0 ] && printf "%s" "$out2" | grep -q "这台机器上没有它.*这次照平常的方式登录" && [ ! -s "$T/swipt.log" ] && ph_state "$ph_st" "\"missing\", False, \"missing\", \"~/phone tools/gone\""'
tm_fake 手机组 '{"accounts": {"codex": {"alice@example.com": "US-B"}}}' >/dev/null
out=$(runev cca ios import 2>&1); rc=$?
ok "没有哪个 Team 写了怎么连手机：说清楚谁来写、怎么写（fail 事件 ios_no_team）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"ios_no_team\"" && printf "%s" "$out" | grep -q "cca team ios"'
run cca ios forget --team 手机组 >/dev/null 2>&1; rm -rf "$H/phone tools"
# cca ios setup 的表单：现在的值在里面。终端里直接回车是不改；App 里预填着，清空是去掉
run cca ios setup --ssh ops@swiptmac:2222 --hub-port 9100 >/dev/null 2>&1
out=$(run CCA_TTY="$(ans '' '~/.ssh/phones' '' '' '' '')" cca ios setup 2>&1); rc=$?
cfgok "$ph_own == {\"ssh\": \"ops@swiptmac:2222\", \"ssh_key\": \"~/.ssh/phones\", \"hub_port\": 9100}"; rc=$rc$?
out2=$(sess '{"ios.setup":[{"ssh":"","config_home":"a|b"},{"ssh":"","config_home":"~/.config/x"}]}' --keep -- cca ios setup 2>&1); rc2=$?
ok "cca ios setup：终端里提示着现在的值，直接回车不改；App 里预填着，清空是去掉，不对的带着原因重问" '[ "$rc" = 00 ] && printf "%s" "$out" | grep -qF "现在是 ops@swiptmac:2222，直接回车不改" && [ $rc2 -eq 0 ] && [ "$(asks)" = "ios.setup ios.setup" ] && evq "e.get(\"seq\") == 1 and [f[\"value\"] for f in e[\"fields\"]] == [\"ops@swiptmac:2222\", \"~/.ssh/phones\", \"\", \"\", \"9100\", \"\"]" && evq "e.get(\"seq\") == 2 and e[\"fields\"][2][\"error\"]" && cfgok "$ph_own == {\"ssh_key\": \"~/.ssh/phones\", \"config_home\": \"~/.config/x\", \"hub_port\": 9100}"'
run cca ios forget --default >/dev/null 2>&1

# 6b) 画面开得慢的（控机应得慢，假 ssh 的 hub_hold）：停下来要人验证的那一问先出来，画面后来才开好——告诉人画面在哪、轮到人了，马上能操作
late_run() {   # late_run app|tty 命令…：在 App 里 / 终端里登录一次，中途停下来要人验证；问出来以后控机才应，画面开没开好有了下文再答（LATE_GONE
	            # 不空时先等登录自己没了，late_gone）。输出在 late.out，那时画面里轮没轮到人在 late_hands。swipt_hold 在时先等到头一次说看不了，手机才走到要人验证的那一页，控机也从这时起应得慢
	local how="$1" web lp i; shift
	: > "$T/ios_ev.jsonl"; : > "$T/hub.log"; : > "$T/swipt.log"; : > "$T/ssh.env"; : > osascript.log; : > open.log
	echo st-ios-late > "$T/oauth_flow"; touch "$T/swipt_need_human"
	rm -f "$T/late.fifo"; mkfifo "$T/late.fifo"; exec 8<>"$T/late.fifo"
	if [ "$how" = app ]; then
		run CCA_SCREEN_WAIT=1 CCA_PROMPT=1 CCA_EVENTS="$T/ios_ev.jsonl" "$@" </dev/null >"$T/late.out" 2>&1 3<&8 8>&- & lp=$!
		[ ! -f "$T/swipt_hold" ] || { sl_wait '"why"' "$T/ios_ev.jsonl"; touch "$T/hub_hold"; rm -f "$T/swipt_hold"; }
		sl_wait ios.verify "$T/ios_ev.jsonl"; rm -f "$T/hub_hold"
		for i in $(seq 1 200); do ios_seq | grep -q 'screen+[a-z+]*$' && break; sleep 0.1; done
		web=$("$TESTBIN" val -s "a1=$T/ios_ev.jsonl" '([e["web"] for e in map(json.loads, open(a1)) if "web" in e] or [""])[-1]')
	else
		run CCA_SCREEN_WAIT=1 CCA_TTY="$T/late.fifo" "$@" >"$T/late.out" 2>&1 8>&- & lp=$!
		sl_wait "已在手机上完成验证后直接回车继续" "$T/late.out"; rm -f "$T/hub_hold"
		sl_wait "http://127.0.0.1:" "$T/late.out"
		web=$(grep -o 'http://127\.0\.0\.1:[0-9]*/#[0-9a-f]\{32\}' "$T/late.out" | tail -n 1)
	fi
	late_hands=$(/usr/bin/curl -q -s --noproxy '*' --max-time 5 "${web%%#*}state/${web#*#}")
	[ -z "${LATE_GONE:-}" ] || late_gone
	if [ "$how" = app ]; then printf '1 v \n' >&8; else printf '\n' >&8; fi
	wait "$lp"; late_rc=$?
	exec 8>&-; rm -f "$T/late.fifo" "$T/oauth_flow" "$T/swipt_need_human" "$T/hub_hold"
}
late_gone() {   # 那一问还没答（LATE_GONE），Codex 的登录自己先结束了：真的是等满了 10 分钟，这里是换 token 没换成
	local port; port=$(sed -n 's/^OAUTH-START port=//p' "$T/codex.log" | tail -n 1)
	/usr/bin/curl -q -s --noproxy '*' --max-time 5 "http://127.0.0.1:$port/auth/callback?code=bad&state=st-ios-late" >/dev/null
	gone "login-flow $T/"
}
# 控机上的 Hub 要由解析程序跑起来：它先等 cca 照 Team 说的那台看过一次（那时没有 Hub），再给出 Hub 在哪。手机的名字、配置目录里有中文
mkdir -p "$T/swiptmac/.config/swipt-t/cli/小明 1/swipt"
printf '{"小明的手机": "http://phone-secret-1@192.0.2.63:62078"}\n' > "$T/swiptmac/.config/swipt-t/cli/小明 1/swipt/devices.json"
cat > "$T/hub_resolver.sh" <<'RS'
#!/bin/bash
case "$(cat)" in *cleanup*) printf '{"ok":true}\n'; exit 0 ;; esac
for i in $(seq 1 200); do grep -q "use IO::Socket::INET;" "$CCA_T/ssh.env" && break; sleep 0.05; done
touch "$CCA_T/hub_hold"
printf '{"ok":true,"device":"小明的手机","label":"小明的手机","ssh":"ops@swiptmac:2222","config_home":"~/.config/swipt-t/cli/小明 1","hub_port":%s,"hub_token_file":"%s","cleanup":true}\n' "$(cat "$CCA_T/hub.port")" "$CCA_T/hub-token"
RS
chmod +x "$T/hub_resolver.sh"
ph_team ops@swiptmac:2222 小明的手机
run cca ios setup --resolver "$T/hub_resolver.sh" >/dev/null 2>&1
late_run app cca codex login alice --ios
ok "解析程序还在准备手机时看不了画面（控机上的 Hub 还没跑起来）不算完，也不说：等它给出 Hub 在哪，再看一次就有了" '[ $late_rc -eq 0 ] && [ "$(grep -c "use IO::Socket::INET;" "$T/ssh.env")" = 2 ] && ! grep -q "\"why\"" "$T/ios_ev.jsonl" && grep -q "\"ws\"" "$T/ios_ev.jsonl"'
ok "手机的名字、控机上的目录是中文、带空格的，画面一样连得上：写进网址的名字转成 %XX" '[ "$(grep -c "^GET /devices/%E5%B0%8F%E6%98%8E%E7%9A%84%E6%89%8B%E6%9C%BA/remote HTTP/1.1 | .*Authorization: Bearer hub-secret-tok-777" "$T/hub.log")" = 1 ] && grep -qF "XDG=$T/swiptmac/.config/swipt-t/cli/小明 1" "$T/swipt.log"'
ok "停下来要人验证时画面还没开好：照样问（说画面还在连），开好了再发 screen 事件，带着 hands——那一问还没答，马上就能操作" 'ios_seq | grep -qxE "ask screen\+ws\+web\+hands (screen\+ws\+web )?screen result" && grep "\"ask\"" "$T/ios_ev.jsonl" | grep -q "手机的实时画面还在连" && [ "$late_hands" = "{\"hands\": true}" ]'
# 设置里关了画面：到要人验证的那一问才开
run cca ios setup --resolver "" --hub-port "$(cat "$T/hub.port")" --hub-token-file "$T/hub-token" --screen off >/dev/null 2>&1
touch "$T/hub_hold"; late_run app cca codex login alice --ios
ok "设置里关了画面，到要人验证时才开、又开得慢：App 照样等得到（那一问出来以后发 screen 事件，带着 hands），答完了就收走，不接着看" '[ $late_rc -eq 0 ] && ios_seq | grep -qxE "(screen ask|ask screen) screen\+ws\+web\+hands screen result" && [ "$late_hands" = "{\"hands\": true}" ]'
run cca ios setup --screen on --hub-token-file "$T/no-such-token" >/dev/null 2>&1; touch "$T/swipt_hold"; late_run app cca codex login alice --ios
ok "一开始就看不了（控机上没有 Hub 的令牌），到要人验证时又去看、又连得慢：App 里先收掉前一次的原因（那一问说画面还在连），还是没连上的再说一次，不让人一直等；登录照样" '[ $late_rc -eq 0 ] && ios_seq | grep -qxE "screen\+why (screen ask|ask screen) screen\+why result" && grep "\"ask\"" "$T/ios_ev.jsonl" | grep -q "手机的实时画面还在连"'
run cca ios setup --screen off --hub-token-file "$T/hub-token" >/dev/null 2>&1; touch "$T/hub_hold"; late_run tty cca codex login alice
ok "终端里也是：先说画面还在连，那一问照样出来，开好了在后面补一行网页的链接，不替人打开浏览器" '[ $late_rc -eq 0 ] && [ "$(grep -oE "还在连|直接回车继续|画面开好了" "$T/late.out" | tr "\n" " ")" = "还在连 直接回车继续 画面开好了 " ] && [ "$(grep -c "http://127.0.0.1:" "$T/late.out")" = 1 ] && grep -q "小明的手机 的实时画面开好了：.*完成后回到这里按回车。http://127.0.0.1:" "$T/late.out" && [ "$late_hands" = "{\"hands\": true}" ] && ! grep -q "open location" osascript.log && grep -q "alice@example.com 已重新登录" "$T/late.out"'
# 停下来要人的那一问说为什么停下。Codex 的登录从头到尾只等 10 分钟：还说最晚几点要做完；答的时候登录已经没了的马上说，不再让手机接着走
till_re='请在 [0-9][0-9]:[0-9][0-9] 以前做完：Codex 的登录从头到尾只等 10 分钟。'; till_tty=$(grep -c "$till_re" "$T/late.out")
LATE_GONE=1 late_run app cca codex login alice --ios
ok "停下来要人时说为什么（App 里就在那一问里）；Codex 的还说最晚几点要做完（终端里、App 里都说；没有时限的 Claude 不说）；答得太晚、登录已经自己结束了的，说清楚为什么（fail 事件），不再让手机接着走，照样锁屏" '[ "$till_tty" = 1 ] && grep "\"ask\"" "$T/ios_ev.jsonl" | grep -q "上的登录停下来等人：登录页出现了人机验证.*$till_re" && printf "%s" "$out_c" | grep -q "人机验证" && ! printf "%s" "$out_c" | grep -q "以前做完" && [ $late_rc -ne 0 ] && grep "\"fail\"" "$T/ios_ev.jsonl" | grep -q "登录已经退出了：.*Token exchange failed" && [ "$(grep -oE "phase=(start|collect|lock)" "$T/swipt.log" | tr "\n" " ")" = "phase=start phase=lock " ]'
# 手机还在走的时候登录就没了的：停下来要人（20）、脚本没走完（21）都不再问，直接说为什么
late_said=""
for f in swipt_need_human swipt_stuck; do
	: > "$T/ios_ev.jsonl"; : > "$T/swipt.log"; echo st-ios-late > "$T/oauth_flow"; echo 停住了 > "$T/$f"; touch "$T/swipt_hold"
	run CCA_SCREEN_WAIT=1 CCA_PROMPT=1 CCA_EVENTS="$T/ios_ev.jsonl" cca codex login alice --ios </dev/null >"$T/late.out" 2>&1 3</dev/null & lp=$!
	sl_wait "phase=start" "$T/swipt.log"; late_gone; rm -f "$T/swipt_hold"; wait "$lp"; late_rc=$?
	rm -f "$T/oauth_flow" "$T/$f"
	late_said="$late_said$late_rc $(grep -c "\"ask\"" "$T/ios_ev.jsonl") $(grep "\"fail\"" "$T/ios_ev.jsonl" | grep -c "登录已经退出了：.*Token exchange failed") $(grep -oE "phase=(start|collect|lock)" "$T/swipt.log" | tr "\n" " ")/ "
done
ok "手机还在走的时候登录就自己结束了（过了时限）：走到要人验证的那一页、脚本没走完，都不再叫人来，直接说清楚为什么，照样锁屏" '[ "$late_said" = "1 0 1 phase=start phase=lock / 1 0 1 phase=start phase=lock / " ]'
kill "$hub_pid" 2>/dev/null || :; wait "$hub_pid" 2>/dev/null || :
rm -rf "$H/.cca/teams" "$T/swiptmac/.config"; mv "$T/ph-codex.bak" "$CX"; mv "$T/ph-config.bak" "$H/.cca/config.json"

# 7) 服务器上发起的登录（cca login-page --ios，写明了哪台设备）：在手机上走完，授权码打到 stdout、放进剪贴板
rm -f "$T/clipboard"; : > "$T/swipt.log"; : > open.log; touch "$T/swipt_need_human"
out=$(run CCA_SCREEN_WAIT=1 CCA_TTY="$(ans '')" cca codex login-page alice@example.com --node US-B --ios iPhone-SE3-2 "https://auth.openai.com/oauth/authorize?response_type=code&client_id=app_x&redirect_uri=http%3A%2F%2Flocalhost%3A1455%2Fauth%2Fcallback&code_challenge=CC&code_challenge_method=S256&state=st-ios-page" 2>"$T/lp.err"); rc=$?
rm -f "$T/swipt_need_human"
ok "cca login-page --ios：在写明的 iOS 设备上走完另一台机器发起的登录，授权码（和用浏览器时一样带着 state）打到 stdout、放进剪贴板；不开本机的浏览器，登录网址不进命令行。中途要人验证的只说尽快做完（不知道那边是几点开始的），答完接着走" '[ $rc -eq 0 ] && grep -q "请尽快做完：Codex 的登录从头到尾只等 10 分钟" "$T/lp.err" && ! grep -qE "以前做完|已经退出了" "$T/lp.err" && grep -q "phase=collect" "$T/swipt.log" && [ "$out" = "good-ios-codex#st-ios-page" ] && [ "$(cat "$T/clipboard")" = "$out" ] && [ ! -s open.log ] && grep -q "SWIPT-CFG: dev=iPhone-SE3-2 phase=start tool=codex browser=chrome email=alice@example.com " "$T/swipt.log" && ! grep -q "st-ios-page" "$T/swipt.log"'

fi
if sect 10f2.gem after 10f2; then
# 10f2.gem. 在 iPhone 上登录、脚本没走完：请选的 Gemini 账号看着屏幕接着做（docs/dev/ios-login.md「脚本没走完时」）。手机是假的（fake-swipt：swipt_stuck 是脚本停下的原因，swipt_steps
# 是一步一步做时屏幕上的样子），模型也是（假 agy 的 acp 照 ios_helper 里写的几步用工具，看到什么记在 helper.log）；bash 怎么问、怎么记、怎么起 agy、限制加没加上是真的。
# 一步一步怎么做、做不成时怎样由 suite 的 ios_helper 查。
# 起 agy 的那个 cca 只带白名单里的环境（没有沙箱的 CCA_T 这些）：和 10f5 一样，ios-assist 的 CCA_SELF 换成 $T/gemself，它补上 run 的那一份再运行 cca；$T/gem_broken 在时
# 它的辅助程序换成 $T/gembroken：算启动参数（限制在里面）那一步没跑成
{ echo '#!/bin/bash'; run /bin/bash -c 'export -p' | grep -Ev ' (OLDPWD|PWD|SHLVL|_)(=|$)'; echo '[ ! -f "$CCA_T/gem_broken" ] || export CCA_HELPER="$CCA_T/gembroken"'; echo 'exec cca "$@"'; } > "$T/gemself"
printf '#!/bin/bash\n[ "$1" != ios-assist ] || export CCA_SELF="%s"\nexec "%s" "$@"\n' "$T/gemself" "${HELPERWRAP:-$HELPER_BIN}" > "$T/gemhelper"
printf '#!/bin/bash\n[ "$1" != launch-args ] || exit 134\nexec "%s" "$@"\n' "${HELPERWRAP:-$HELPER_BIN}" > "$T/gembroken"
chmod 755 "$T/gemself" "$T/gemhelper" "$T/gembroken"
gem() { run CCA_HELPER="$T/gemhelper" "$@"; }
run CCA_TTY="$(ans alice@example.com '' 2)" cca codex add >/dev/null 2>&1
run CCA_TTY="$(ans icloud1@icloud.com 苹号 1)" cca add >/dev/null 2>&1
run CCA_TTY="$(ans gem@example.com 小宝石 1)" cca agy add >/dev/null 2>&1
run CCA_TTY="$(ans good-gem)" cca agy login 小宝石 >/dev/null 2>&1
run cca ios bind 苹号 iPhone-SE3-1 >/dev/null 2>&1; run cca ios bind alice iPhone-SE3-2 >/dev/null 2>&1; run cca agy ios bind 小宝石 iPhone-SE3-3 >/dev/null 2>&1
gem_id=$(basename "$(ls -d "$H"/.cca/agy/accounts/gem-example-com-*)")
gem_set() { "$TESTBIN" val -f "c=$H/.cca/config.json" 'c["ios"].get("helper", "")'; }   # 选好的那个（config.json 的 ios.helper）
gem_ready() {   # gem_ready [那一头做的…]：脚本这一次停在找不到按钮；没写做什么的，Gemini 点一下「Continue」登录就完了
	: > "$T/swipt.log"; : > "$T/helper.log"; : > agy.log; : > open.log; echo st-ios-gem | tee "$T/agy_state" > "$T/oauth_flow"
	echo '找不到「Continue」按钮' > "$T/swipt_stuck"
	[ $# -gt 0 ] || set -- '{"use": "look"}' '{"use": "tap", "on": "Continue"}'
	printf '%s\n' "$@" > "$T/ios_helper"
	printf '%s\n' '{"status": "seen", "app": "browser", "host": "claude.ai", "size": [375, 667], "image": [], "items": [{"role": "button", "label": "Continue", "at": [187, 360]}]}' '{"done": true}' > "$T/swipt_steps"
}
gem_n() { grep -c "\"op\":\"$1\"" "$T/helper.log"; }   # 那一头做过几次：start 是起过，used 是用过工具
gem_ready
out=$(gem CCA_TTY="$(ans 2)" ANTHROPIC_BASE_URL=https://gw.example.com GEMINI_API_KEY=evil-1 cca login 苹号 --ios 2>&1); rc=$?; gem_kept=$(gem_set)
ok "脚本没走完：问要不要请 Gemini 接着做、用哪个账号（登录着的都列出来，先说清楚看得到的内容会发给 Google、用哪个账号的额度）；选了就由它做完，登录照样完成，选的记下来" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "脚本没走完：找不到「Continue」按钮" && printf "%s" "$out" | grep -q "用的是这个账号的额度。登录页、信箱里看得到的内容会发给 Google" && printf "%s" "$out" | grep -q "1\. 请 alice@example.com 接着做" && printf "%s" "$out" | grep -q "2\. 请 小宝石 接着做" && printf "%s" "$out" | grep -q "Gemini 第 2 步：点「Continue」" && printf "%s" "$out" | grep -q "苹号（icloud1@icloud.com） 已重新登录" && [ "$gem_kept" = "$gem_id" ] && [ ! -s open.log ]'
ok "接着做的那个 agy 经 cca 起：选的账号自己的登录、自己的端口，继承来的 key 不带；另一份数据目录里的设置只许用手机的那几个工具（命令、读写文件、打开网页都不许）；做完了它的文件都删掉，登录网址、授权码不给它看" 'alast ARGS | grep -qE "^ARGS: --gemini_dir=$H/\.cca/agy/accounts/$gem_id/gemini --gemini_dir=$H/\.cca/ios/[0-9a-f]{8}\.agy acp --sandbox$" && alast ENV | grep -qE "https_proxy=http://192\.0\.2\.10:790[0-9] " && alast ENV | grep -q "GEMINI_API_KEY=unset" && grep "\"op\":\"overlay\"" "$T/helper.log" | jok "d[\"settings\"][\"permissions\"] == {\"allow\": [\"mcp(cca_phone/*)\"], \"deny\": [\"command(*)\", \"read_file(*)\", \"write_file(*)\", \"read_url(*)\", \"execute_url(*)\"]}" && [ -z "$(ls -A "$H/.cca/ios")" ] && ! grep -qE "oauth/authorize|st-ios-gem|good-ios" "$T/helper.log" agy.log'
gem_ready
out=$(gem CCA_TTY="$(ans)" cca codex login alice --ios 2>&1); rc=$?
ok "选过的下次直接用，不再问：ChatGPT 的账号也是它接着做" '[ $rc -eq 0 ] && ! printf "%s" "$out" | grep -q "接着登录吗" && printf "%s" "$out" | grep -q "正在启动 Gemini（账号 小宝石）" && printf "%s" "$out" | grep -q "alice@example.com 已重新登录" && [ "$(gem_n open)" = 1 ]'
gem_ready
out=$(gem CCA_TTY="$(ans 1)" cca agy login 小宝石 --ios 2>&1); rc=$?
ok "正要登录的就是平时请的那个 Gemini 账号：不请它自己，这一次另选一个，选好的不改" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "平时请的就是正要登录的这个账号" && printf "%s" "$out" | grep -q "1\. 请 alice@example.com 接着做" && ! printf "%s" "$out" | grep -q "请 小宝石 接着做" && printf "%s" "$out" | grep -q "小宝石（gem@example.com） 已重新登录" && grep -q "AGY-EXCHANGE code=good-ios-agy " agy.log && [ "$(gem_set)" = "$gem_id" ]'
# 请了才知道它的额度用完了：再问一次，另选的那个接着做
gem_ready '{"broke": "Individual quota reached. Please upgrade your subscription to increase your limits. Resets in 11h53m9s."}' '{"use": "look"}' '{"use": "tap", "on": "Continue"}'
out=$(gem CCA_TTY="$(ans 1)" cca login 苹号 --ios 2>&1); rc=$?
ok "请的账号额度用完了：说什么时候恢复，再问一次请谁（它不在里面），另选的接着做完；平时请谁不变" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qE "小宝石 的 Gemini 额度用完了，11 小时 5[23] 分后恢复：这一次另选一个，平时请谁不变" && printf "%s" "$out" | grep -q "1\. 请 alice@example.com 接着做" && ! printf "%s" "$out" | grep -q "请 小宝石 接着做" && printf "%s" "$out" | grep -q "正在启动 Gemini（账号 alice@example.com）" && printf "%s" "$out" | grep -q "苹号（icloud1@icloud.com） 已重新登录" && [ "$(gem_n open)" = 2 ] && [ "$(gem_set)" = "$gem_id" ]'
# 那一头说要人来（人机验证）：照旧停下来请人，做完接着由脚本取回授权码
run cca ios setup --helper ask >/dev/null 2>&1
gem_sess() {   # 同 sess，辅助程序是上面包了一层的
	: > "$T/ev.jsonl"; printf '%s' "$1" > "$T/sess.answers"; shift
	gem CCA_EVENTS="$T/ev.jsonl" CCA_PROMPT=1 "$TESTBIN" gui-session "$T/ev.jsonl" "$T/sess.answers" -- "$@" </dev/null
}
gem_ready '{"use": "give_up", "with": {"reason": "登录页要证明是真人", "human": true}}'
out=$(gem_sess "{\"ios.helper\":[{\"v\":\"$gem_id\"}],\"ios.verify\":[{\"v\":\"\"}]}" cca login 苹号 --ios 2>&1); rc=$?
ok "App 里：问的是一个选择题（ios.helper：每个 Gemini 账号一项，带着套餐，默认头一个；这次不用、以后都不用）；它说要人来的，照旧问一次（ios.verify）、人在手机上做完接着登录" '[ $rc -eq 0 ] && [ "$(asks)" = "ios.helper ios.verify" ] && evq "e[\"ev\"] == \"ask\" and e[\"q\"] == \"ios.helper\" and \"停住了：找不到「Continue」按钮\" in e[\"message\"] and \"会发给 Google\" in e[\"message\"] and [o[\"value\"] for o in e[\"fields\"][0][\"options\"]][1:] == [\"$gem_id\", \"skip\", \"off\"] and e[\"fields\"][0][\"default\"] == e[\"fields\"][0][\"options\"][0][\"value\"] and \"Pro\" in e[\"fields\"][0][\"options\"][1][\"note\"]" && printf "%s" "$out" | grep -q "Gemini 停在这里：登录页要证明是真人" && grep -q "SWIPT-CFG: dev=iPhone-SE3-1 phase=collect " "$T/swipt.log" && [ "$(lastres)" = ios_logged_in ] && [ "$(gem_set)" = "$gem_id" ]'
# 限制加不上（辅助程序没跑成）、那一头没做成：说清楚两边各是为什么
gem_ready; touch "$T/gem_broken"
out=$(gem CCA_TTY="$(ans)" cca login 苹号 --ios 2>&1); rc=$?; rm -f "$T/gem_broken"
out2=$(run CCA_IOS_HELPER=00000000 CCA_TTY="$(ans)" cca agy @alice -- acp --sandbox 2>&1); rc2=$?
gem_none=$(grep -c "acp --sandbox" agy.log)
gem_ready '{"use": "give_up", "with": {"reason": "账号被停用了"}}'
out3=$(gem CCA_TTY="$(ans)" cca login 苹号 --ios 2>&1); rc3=$?
ok "限制加不上：不启动它，登录没成，说得出是哪一边、为什么；它自己说做不下去的也是" '[ $rc -ne 0 ] && [ $rc2 -ne 0 ] && [ "$gem_none" = 0 ] && printf "%s" "$out" | grep -q "完成登录失败：找不到「Continue」按钮；请 Gemini 接着做也没成：没能加上接着做登录的限制" && printf "%s" "$out2" | grep -q "没有要它接着做的登录" && [ $rc3 -ne 0 ] && printf "%s" "$out3" | grep -q "请 Gemini 接着做也没成：账号被停用了"'
# 没法问的、不请的
run cca ios setup --helper ask >/dev/null 2>&1; gem_ready
out=$(gem CCA_EVENTS="$T/ev.jsonl" cca login 苹号 --ios </dev/null 2>&1); rc=$?
gem_ready; out2=$(gem CCA_TTY="$(ans 3)" cca login 苹号 --ios 2>&1); rc2=$?; gem_kept=$(gem_set)
gem_ready; out3=$(gem CCA_TTY="$(ans 4)" cca login 苹号 --ios 2>&1); rc3=$?; gem_kept=$gem_kept/$(gem_set)
gem_ready; out4=$(gem CCA_TTY="$(ans 2)" cca login 苹号 --ios 2>&1); rc4=$?; st_gem=$(gj state)
ok "没法问的（没有终端、不是提问会话）不请，说一声怎么先选好；这次不用的不记；以后都不用的记下来，下次不再问。都照脚本说的收场，没起过 agy" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "先选好用哪个账号：cca ios setup --helper <Gemini 账号>" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "完成登录失败：找不到「Continue」按钮$" && [ $rc3 -ne 0 ] && [ "$gem_kept" = /off ] && [ $rc4 -ne 0 ] && ! printf "%s" "$out4" | grep -q "接着登录吗" && printf "%s" "$out4" | grep -q "完成登录失败：找不到「Continue」按钮$" && [ "$(gem_n open)" = 0 ] && ! grep -q "acp --sandbox" agy.log && printf "%s" "$st_gem" | jok "d[\"config\"][\"ios_login\"][\"helper\"] == {\"mode\": \"off\", \"key\": None, \"name\": None}"'
rm -f "$T/swipt_stuck"; : > "$T/swipt.log"; echo st-ios-gem > "$T/oauth_flow"
out=$(run CCA_TTY="$(ans)" cca login 苹号 --ios 2>&1); rc=$?
out2=$(run cca ios setup --helper 小宝石 2>&1; run cca ios 2>&1); out3=$(run cca ios setup --helper 没有的 2>&1); rc3=$?
ok "脚本自己走完的和以前一样，不提 Gemini；cca ios setup --helper 选好、改（cca ios 说现在请谁），没有的账号不改、说为什么" '[ $rc -eq 0 ] && ! printf "%s" "$out" | grep -q "Gemini" && printf "%s" "$out2" | grep -q "脚本没走完时：请 Gemini 账号 小宝石 看着屏幕接着做" && [ $rc3 -ne 0 ] && printf "%s" "$out3" | grep -q "没有 没有的 这个 Gemini 账号" && [ "$(gem_set)" = "$gem_id" ]'
rm -f "$T/oauth_flow" "$T/agy_state" "$T/ios_helper" "$T/swipt_steps"

fi
if sect 10f3 after 10f.end; then
# 10f3. 模型检测（docs/dev/fingerprint.md）：cca [codex|agy] fingerprint 经每个账号自己的出口，在工具自己的交互会话里（不用打印模式）
# 给旗舰、次旗舰各出三道题，照 lm-detector 的参考库看回复像哪个模型：更低的系列、认不出系列的旧型号、别家的算降智。参考数据从
# lm-detector 的网站下载（假 curl 从 $T/fpdata 给 cca-test fp-data 造的小参考库：一个模型认一类数），缓存在 ~/.cca/fingerprint；
# 假 claude / codex / agy 照 $T/fp_map 回（tests/tool/fake/fp.rs），每道题在 $T/fp.log 记一行，像真的工具一样留下会话记录、历史、
# 会话库里的行：cca 问完一道就删掉它的会话（不留给统计折合金额、会话用量）。主动检测 2 小时一次：这一节反复检测同一个账号时带
# CCA_FP_GAP=0；自动检测（cca _fp-auto）每天 6 点、18 点以后各一次，run 默认带着 CCA_FP_AUTO=off（要它起的用例设成空的；run 也带着
# CCA_FP_AWAKE=0：这台 Mac 刚醒来、刚开机时跑回归照样起）。回答像要的模型的比例不到阈值（每种工具一个，
# 默认 60%，cca [codex|agy] fingerprint threshold）算疑似降智，改了阈值已有的结果照新的说。这台设备上的检测排一个队、一个一个来，上一个查完
# 随机隔一会儿（run 带着 CCA_FP_PAUSE=0，查间隔的用例另设）。10f3.agy 最后删掉加的 Gemini 账号和 agy.json
"$TESTBIN" fp-data "$T/fpdata"
fgn() { grep -c "^$1" "$T/fp.log" 2>/dev/null; }   # fgn 开头：fp.log 里这样开头的有几行（FP-GET main chunks/、FP claude alice@example.com fable ……）
fgold() { touch -t 202601010000 "$H/.cca/fingerprint/checked"; }   # 上次查新是很久以前：这次要查
fgpk() { jok "len([k for k in d[\"keys\"] if k.startswith(\"$1:\")]) == $2" < "$H/.cca/fingerprint/purged.json"; }   # fgpk 工具 个数：purged.json 里记着这么多个这种工具删掉的会话
FGP="$H/.cca/fingerprint"; FGH=$(hostname -s)   # 检测记下的设备名：不经 Team 的账号记这台的主机名
AD=$(ls -d "$H"/.cca/accounts/alice-example-com-*); AJ="$AD/claude/.claude.json"; KAD=$(ls -d "$H"/.cca/accounts/kimi-*); fgkey=$(kc kimi)
mv claude.log "$T/fg-claude.keep"; : > claude.log; : > "$T/fp.log"; rm -f "$T/fp_map"; mv "$T/claude.key" "$T/fg-claude.key" 2>/dev/null
out=$(run COLUMNS=160 CLAUDECODE=1 ANTHROPIC_API_KEY=sk-inherited-0000 ANTHROPIC_BASE_URL=https://gw.example.com cca fingerprint alice kimi 2>&1); rc=$?
FGW=$(cd "$FGP/work" 2>/dev/null && pwd -P); FGS=$(printf '%s' "$FGW" | sed 's/[^A-Za-z0-9]/-/g')
fga=$(grep "^ARGS: --safe-mode " claude.log | head -n 1); fge=$(grep -A1 "^ARGS: --safe-mode " claude.log | grep "^ENV: " | head -n 1)
fgk=$(grep "^ARGS: --settings .* --session-id " claude.log | head -n 1); fgke=$(grep -A1 "^ARGS: --settings .* --session-id " claude.log | grep "^ENV: " | head -n 1)
ok "cca fingerprint：先下载参考数据（lm-detector 的网站：bundle.json 和两块检测器），解压、核对后缓存在 ~/.cca/fingerprint" '[ "$(fgn "FP-GET main bundle.json")" = 1 ] && [ "$(fgn "FP-GET main chunks/shared_detector.bin.")" = 2 ] && [ -s "$H/.cca/fingerprint/data.bin" ] && [ -f "$H/.cca/fingerprint/checked" ] && printf "%s" "$out" | grep -q "正在下载模型检测的参考数据"'
ok "cca fingerprint：每个账号的旗舰（Fable）、次旗舰（Opus）回复都像要的系列：正常，带着回答像要的模型的比例，说最像参考库里的哪个模型；几个账号一个一个来；注明参考数据的日期和模型数、百分比是什么、阈值多少" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "正在检测模型：2 个账号一个一个来，每个要几分钟，中间随机隔一会儿" && printf "%s" "$out" | grep -qE "^alice@example.com +Fable +正常 100% +像 Claude Fable 5.2$" && printf "%s" "$out" | grep -qE "^ +Opus +正常 100% +像 Claude Opus 5.5$" && printf "%s" "$out" | grep -qE "^kimi +Fable +正常 100%" && printf "%s" "$out" | grep -q "参考数据 2026-11-20（lm-detector，10 个模型）" && printf "%s" "$out" | grep -qF "百分比是回答像要的模型的比例，不到 60% 算疑似降智（cca fingerprint threshold 改）"'
ok "cca fingerprint：一道题一个交互会话，各出三道题；都在 cca 自己的空目录 ~/.cca/fingerprint/work 里开" '[ "$(fgn "FP claude alice@example.com fable ")" = 3 ] && [ "$(fgn "FP claude alice@example.com opus ")" = 3 ] && [ "$(fgn "FP claude kimi ")" = 6 ] && [ -n "$FGW" ] && [ "$(grep "^FP claude " "$T/fp.log" | grep -cvF " cwd=$FGW")" = 0 ]'
ok "检测会话的参数：--safe-mode（不读 CLAUDE.md、技能、钩子）、不给工具、低思考强度、换成检测用的系统提示、--session-id 定会话记录，题目是开场的第一句；不是打印模式" 'printf "%s" "$fga" | grep -qE "^ARGS: --safe-mode --strict-mcp-config --tools  --model fable --effort low --system-prompt You are operating inside a formal reporting workflow\..* --session-id [0-9a-f-]{36} -- .+" && ! printf "%s" "$fga" | grep -qE " (-p|--print) "'
ok "检测会话的环境：账号自己的配置目录、经账号的端口出去；继承来的 ANTHROPIC_*、CLAUDECODE 不带（不然 Claude Code 当成套在别的会话里）" 'printf "%s" "$fge" | grep -qF "CLAUDE_CONFIG_DIR=$AD/claude https_proxy=http://192.0.2.10:7901 " && printf "%s" "$fge" | grep -q "ANTHROPIC_API_KEY=unset" && printf "%s" "$fge" | grep -q "ANTHROPIC_BASE_URL=unset" && printf "%s" "$fge" | grep -q "CLAUDECODE=unset"'
ok "第三方 API 账号也检测：经它自己的地址（--settings 带地址和 apiKeyHelper；直连，不走代理），key 由 apiKeyHelper 交给 Claude Code，不进命令行和环境变量" 'printf "%s" "$fgk" | grep -q "^ARGS: --settings {.* --safe-mode " && printf "%s" "$fgke" | grep -q "https_proxy=unset" && printf "%s" "$fgke" | grep -q "ANTHROPIC_API_KEY=unset" && [ -n "$fgkey" ] && [ "$(cat "$T/claude.key")" = "$fgkey" ] && ! grep -qF "$fgkey" claude.log "$T/env.log"'
ok "检测前像平时起会话一样同步账号的 .claude.json：工作目录记上信任过（Claude Code 不再问）；结论存进账号目录的 fingerprint.json（600），记着在哪台设备上、是主动检测的" 'trust_ok "$AJ" "$FGW" && trust_ok "$KAD/claude/.claude.json" "$FGW" && [ "$(stat -f %Lp "$AD/fingerprint.json")" = 600 ] && [ -f "$KAD/fingerprint.json" ] && jok "d[\"by\"] == \"$FGH\" and d[\"kind\"] == \"manual\"" < "$AD/fingerprint.json"'
ok "问完一道就删掉它的会话（不留给折合金额、会话用量）：共享的 projects 里检测的工作目录那一个整个删掉，history.jsonl 里交的题目去掉；删掉的记进 ~/.cca/fingerprint/purged.json（600），12 个" '[ -n "$FGS" ] && [ ! -e "$H/.claude/projects/$FGS" ] && [ -f "$H/.claude/history.jsonl" ] && ! grep -qF "/fingerprint/work" "$H/.claude/history.jsonl" && [ "$(stat -f %Lp "$FGP/purged.json")" = 600 ] && fgpk claude 12'
# 账号总览（cca ls、选账号的菜单，同一份 py rows）：用量后面是上次模型检测的结论，比出了结论的系列各一句；一行放得下才放，窄的终端里
# 都正常的不说（不挤掉原有的内容；放不下全部时只说不正常的那几个：辅助程序的单元测试 menu_rows_carry_the_last_model_check 查）
fgl=$(run COLUMNS=200 cca ls 2>&1); fgl2=$(run COLUMNS=60 cca ls 2>&1)
ok "cca ls：账号那一行用量后面是上次模型检测的结论（官方账号、第三方 API 账号都有）；窄的终端里放不下：都正常的不说，原有的内容照旧" 'printf "%s" "$fgl" | grep -qE "alice@example.com +已登录 .*   Fable 正常 100% · Opus 正常 100%" && printf "%s" "$fgl" | grep -qE "kimi +api.example.com +API +直连 .*   Fable 正常 100% · Opus 正常 100%" && printf "%s" "$fgl2" | grep -qE "alice@example.com +已登录" && ! printf "%s" "$fgl2" | grep -q "正常 100%"'
# 主动检测 2 小时一次（哪台设备查的、自动的主动的都算）：刚查过的不再查，说上次几点在哪台设备上查的、几点以后可以再查；都不查时不下载参考数据
: > "$T/fp.log"
out=$(runev COLUMNS=160 cca fingerprint alice 2>&1); rc=$?
fgj=$(run cca fingerprint alice --json 2>/dev/null)
fgre='^alice@example.com +([0-9]{2}-[0-9]{2} )?[0-9]{2}:[0-9]{2} 在 .+ 上检测过，([0-9]{2}-[0-9]{2} )?[0-9]{2}:[0-9]{2} 以后可以再检测$'
ok "2 小时内主动检测过：不再检测（不起会话、不下载参考数据），说上次几点在哪台设备上检测的、几点以后可以再检测；一个都没检测时退出码 1，fail 事件是 fp_recent；--json 里是 skipped（recent），带着上次的结论" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -qE "$fgre" && printf "%s" "$out" | grep -qF " 在 $FGH 上检测过，" && [ "$(fgn "FP claude")" = 0 ] && [ "$(fgn FP-GET)" = 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"fp_recent\" and \"以后可以再检测\" in e[\"message\"]" && printf "%s" "$fgj" | jok "d[\"accounts\"][0][\"skipped\"][\"why\"] == \"recent\" and d[\"accounts\"][0][\"result\"] is None and d[\"accounts\"][0][\"last\"][\"models\"][0][\"verdict\"] == \"ok\""'
# 各种结论（两个账号同时检测）：像别家、像同一家更低的系列、工具换了模型、回复前用了工具
printf '%s\n' 'alice@example.com fable like=deepseek-v4' 'alice@example.com opus like=claude-sonnet-5-5' 'kimi fable served=claude-sonnet-5-5' 'kimi opus tools' > "$T/fp_map"
: > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice kimi 2>&1); rc=$?
ok "回复像别家的模型、像同一家更低的系列：像要的模型的比例不到阈值，疑似降智，说阈值和另外的像什么（DeepSeek V4、Claude Sonnet 5.5）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qE "^alice@example.com +Fable +疑似降智 0% +阈值 60%，另有 100% 像 DeepSeek V4$" && printf "%s" "$out" | grep -qE "^ +Opus +疑似降智 0% +阈值 60%，另有 100% 像 Claude Sonnet 5.5$"'
ok "工具记下的模型不是要的系列：账号用不了这个模型，说换成了哪个，不再出这个模型的下一道题；回答前用了工具：判断不了（三道全没问出用得上的回复，凑不齐三份：不补问）" 'printf "%s" "$out" | grep -qE "^kimi +Fable +账号用不了这个模型 +Claude Code 改用了 claude-sonnet-5-5$" && [ "$(fgn "FP claude kimi fable ")" = 1 ] && printf "%s" "$out" | grep -qE "^ +Opus +判断不了 +回答前用了工具$" && [ "$(fgn "FP claude kimi opus ")" = 3 ]'
ok "参考数据当天查过：不再下载" '[ "$(fgn FP-GET)" = 0 ]'
fgj=$(run CCA_FP_GAP=0 cca fingerprint alice --json 2>/dev/null); rc=$?; printf '%s' "$fgj" > "$GF/fingerprint.json"   # App 的契约测试（10h.app）解码它
ok "--json：kind 是 fingerprint，参考数据的日期、模型数，每个系列的结论（要的模型、结论、像要的模型的比例 share、阈值、把握、像什么、最像的模型）" '[ $rc -eq 0 ] && printf "%s" "$fgj" | jok "d[\"kind\"] == \"fingerprint\" and d[\"tool\"] == \"claude\" and d[\"data\"][\"models\"] == 10 and d[\"data\"][\"built_at\"] == \"2026-11-20T08:00:00.000Z\" and d[\"accounts\"][0][\"skipped\"] is None and [[m[\"series\"], m[\"request\"], m[\"verdict\"], m[\"like\"], m[\"top\"][\"id\"], m[\"tentative\"], m[\"threshold\"]] for m in d[\"accounts\"][0][\"result\"][\"models\"]] == [[\"fable\", \"fable\", \"downgraded\", \"DeepSeek\", \"deepseek-v4\", False, 60], [\"opus\", \"opus\", \"downgraded\", \"Sonnet\", \"claude-sonnet-5-5\", False, 60]] and d[\"accounts\"][0][\"result\"][\"models\"][1][\"confidence\"] > 0.99 and all(m[\"share\"] < 0.01 for m in d[\"accounts\"][0][\"result\"][\"models\"])"'
fgs=$(gj state); printf '%s' "$fgs" > "$GF/state_fingerprint.json"
ok "_gui state：账号上有上次检测的结论（fingerprint：在哪台设备上查的 by、是不是自动查的 auto、主动检测要等到 next_epoch，上次以后 2 小时），can.fingerprint 是 true；没在检测时 fingerprint_busy 是 null" 'printf "%s" "$fgs" | jok "(lambda f: f[\"models\"][1][\"verdict\"] == \"downgraded\" and f[\"by\"] == \"$FGH\" and f[\"auto\"] is False and abs(f[\"next_epoch\"] - f[\"checked_epoch\"] - 7200) < 1)(acct(0, \"alice@example.com\")[\"fingerprint\"]) and acct(0, \"alice@example.com\")[\"can\"][\"fingerprint\"] is True and acct(0, \"alice@example.com\")[\"fingerprint_busy\"] is None and acct(0, \"kimi\")[\"fingerprint\"][\"models\"][0][\"verdict\"] == \"unavailable\""'
fgl=$(run COLUMNS=200 cca ls 2>&1)
cp "$AJ" "$T/fg-alice-ls.json"; "$TESTBIN" edit "j=$AJ" 'j.pop("oauthAccount")'; fgl2=$(run COLUMNS=200 cca ls 2>&1); cp "$T/fg-alice-ls.json" "$AJ"; rm -f "$T/fg-alice-ls.json"
ok "cca ls：疑似降智的系列照样跟在用量后面；没比出结论的（账号用不了这个模型、判断不了）不放；没登录的账号只说没登录，以前的结论不放" 'printf "%s" "$fgl" | grep -qE "alice@example.com +已登录 .*   Fable 疑似降智 0% · Opus 疑似降智 0%" && printf "%s" "$fgl" | grep -qE "kimi +api.example.com +API +直连" && ! printf "%s" "$fgl" | grep -E "kimi +api.example.com" | grep -qE "用不了|判断不了|正常|降智" && printf "%s" "$fgl2" | grep -qE "alice@example.com +未登录" && ! printf "%s" "$fgl2" | grep -F "alice@example.com" | grep -q "降智"'
fg_clean() { [ ! -e "$H/.claude/projects/$FGS" ] && [ -z "$(grep -rlF "$FGW" "$H/.codex/sessions" 2>/dev/null)" ]; }   # 检测会话的记录都删掉了（Claude Code、Codex 的）：折合金额、会话用量里不会有它们。下面几份各自跑完都查
fi
if sect 10f3.lim after 10f3; then
# 阈值（每种工具一个，默认 60%）：config.json 的 fp_threshold 只写不是默认的；改了以后已有的结果照新的阈值说（读的时候重新判断，不用再检测）。
# 拿 alice 的 Fable 当例子：把存下的比例改成 65%（60% 时正常，70% 时疑似降智）
"$TESTBIN" edit "j=$AD/fingerprint.json" 'j["models"][0]["share"] = 0.65'
fgt0=$(run cca fingerprint threshold 2>&1); fgs0=$(gj state)
out=$(runev cca fingerprint threshold 70 2>&1); rc=$?; fgs=$(gj state)
ok "cca fingerprint threshold：不写是说现在的阈值（默认 60%）和怎么改；改成 70%：存进 config.json 的 fp_threshold，result 事件 fp_threshold 带着那句话" 'printf "%s" "$fgt0" | grep -qF "Claude 的模型检测：回答像要的模型的比例不到 60% 算疑似降智（默认）" && printf "%s" "$fgt0" | grep -qF "cca fingerprint threshold default" && [ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "已改好：Claude 的回答像要的模型的比例不到 70% 算疑似降智，已有的结果也照这个说" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"fp_threshold\" and \"70%\" in e[\"message\"]" && cfgok "c[\"fp_threshold\"] == {\"claude\": 70}"'
ok "改了阈值，已有的结果照新的说：像要的模型的比例 65%，60% 时正常，70% 时疑似降智（threshold 记着照哪个说的）；_gui state 的 config.fingerprint_threshold 是三种工具各自的阈值、默认的、能选的" 'printf "%s" "$fgs0" | jok "(lambda m: m[\"verdict\"] == \"ok\" and m[\"threshold\"] == 60 and m[\"share\"] == 0.65)(acct(0, \"alice@example.com\")[\"fingerprint\"][\"models\"][0])" && printf "%s" "$fgs" | jok "(lambda m: m[\"verdict\"] == \"downgraded\" and m[\"threshold\"] == 70 and m[\"share\"] == 0.65)(acct(0, \"alice@example.com\")[\"fingerprint\"][\"models\"][0]) and (lambda t: t[\"tools\"] == {\"claude\": 70, \"codex\": 60, \"agy\": 60} and t[\"default\"] == 60 and t[\"min\"] == 1 and t[\"max\"] == 99 and 60 in t[\"choices\"])(d[\"config\"][\"fingerprint_threshold\"])"'
out=$(run cca fingerprint threshold 100 2>&1); rc=$?
ok "阈值不是 1～99 的整数：不改，说能写什么" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "阈值要是 1～99 之间的整数（百分比），比如 70；改回默认的 60% 用 default" && cfgok "c[\"fp_threshold\"] == {\"claude\": 70}"'
run cca codex fingerprint threshold 45% >/dev/null 2>&1
out=$(run cca fingerprint threshold default 2>&1); rc=$?; fgs=$(gj state)
ok "每种工具一个阈值（cca codex fingerprint threshold 45% 只改 ChatGPT 的）；改回默认的：config.json 里不再写，结果照 60% 说" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "已改回默认：Claude 的回答像要的模型的比例不到 60% 算疑似降智" && cfgok "c[\"fp_threshold\"] == {\"codex\": 45}" && printf "%s" "$fgs" | jok "d[\"config\"][\"fingerprint_threshold\"][\"tools\"] == {\"claude\": 60, \"codex\": 45, \"agy\": 60} and acct(0, \"alice@example.com\")[\"fingerprint\"][\"models\"][0][\"verdict\"] == \"ok\""'
run cca codex fingerprint threshold default >/dev/null 2>&1
ok "三种工具都是默认的：config.json 里没有 fp_threshold" 'cfgok "\"fp_threshold\" not in c"'
# 更低的系列、更高的系列，只出一道题（只供参考）；不像模型写的、有效回复不够；额度用完了、一直不答
printf '%s\n' '* fable like=claude-opus-5-5' '* opus like=claude-fable-5-2' > "$T/fp_map"
out=$(run COLUMNS=160 CCA_FP_GAP=0 CCA_FP_ASKS=1 cca fingerprint alice 2>&1)
ok "要 Fable 回复像 Opus：疑似降智；要 Opus 回复像 Fable（更高的系列）：和要的不一样；只有一份有效回复（lm-detector 不给概率）：照参考数据的温度把这一份的排序换成比例，一样比阈值、说阈值和另外的像什么，注明仅供参考" 'printf "%s" "$out" | grep -qE "^alice@example.com +Fable +疑似降智 [0-9]+% +阈值 60%，另有 [0-9]+% 像 Claude Opus 5.5，仅供参考$" && printf "%s" "$out" | grep -qE "^ +Opus +和要的不一样 [0-9]+% +阈值 60%，另有 [0-9]+% 像 Claude Fable 5.2，仅供参考$"'
# 4.0.0 及以前存的、有效回复不到三份的结论没有比例（那时只看第一名）：读的时候补上。这一次两个系列都只有一份有效回复，同一次检测里没有
# 打出分的系列记下的温度：用缓存的参考数据的（同一份才用）。拿掉存着的比例再读，应该和检测时算的一模一样；参考数据对不上时照存着的说
fgm() { printf '%s' "$1" | "$TESTBIN" val -f d=- --json '[a["fingerprint"]["models"] for a in d["tools"][0]["accounts"] if "alice@example.com" in a["key"]][0]'; }   # fgm state 的 JSON：alice 上次检测的各个系列
fgm1=$(fgm "$(gj state)")
"$TESTBIN" edit "j=$AD/fingerprint.json" 'del j["models"][0]["share"]; del j["models"][0]["own"]; del j["models"][0]["alt"]; del j["models"][0]["threshold"]; del j["models"][1]["share"]; del j["models"][1]["own"]; del j["models"][1]["alt"]; del j["models"][1]["threshold"]'
fgm2=$(fgm "$(gj state)")
"$TESTBIN" edit "j=$AD/fingerprint.json" 'j["data"]["sha256"] = "0" * 64'
fgm3=$(fgm "$(gj state)")
ok "4.0.0 及以前存的有效回复不到三份的结论（没有比例）：读的时候照缓存的参考数据的温度补上，和检测时算的一样，存着的文件不改；不是同一份参考数据时照存着的说、不显示比例" '[ -n "$fgm1" ] && [ "$fgm1" = "$fgm2" ] && printf "%s" "$fgm2" | "$TESTBIN" check -f m=- "[(x[\"verdict\"], x[\"tentative\"], x[\"threshold\"]) for x in m] == [(\"downgraded\", True, 60), (\"mismatch\", True, 60)] and all(x[\"share\"] >= 0 and x[\"share\"] < 0.6 for x in m)" && "$TESTBIN" check -f j="$AD/fingerprint.json" "\"share\" not in j[\"models\"][0]" && printf "%s" "$fgm3" | "$TESTBIN" check -f m=- "[(x[\"verdict\"], x.get(\"share\")) for x in m] == [(\"downgraded\", None), (\"mismatch\", None)]"'
printf '%s\n' '* fable sorted' '* opus short' > "$T/fp_map"; : > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice 2>&1)
ok "回复里的数排过序（不像模型直接写的）、写得太少：判断不了，说明为什么" 'printf "%s" "$out" | grep -qE "^alice@example.com +Fable +判断不了 +回答不像模型直接写的$" && printf "%s" "$out" | grep -qE "^ +Opus +判断不了 +有效的回答不够$"'
ok "写得太少的回复检测器不要：三道全是这样，凑不齐三份，不补问；valid 数的是检测器用上的（0 份，不是答出来的 3 份）。排过序的它读得出来：照常三道" '[ "$(fgn "FP claude alice@example.com fable ")" = 3 ] && [ "$(fgn "FP claude alice@example.com opus ")" = 3 ] && jok "[[m[\"verdict\"], m[\"valid\"], m[\"asked\"]] for m in d[\"models\"]] == [[\"not_model\", 3, 3], [\"unscorable\", 0, 3]] and [[s[\"numbers\"], s[\"minimum\"] > 150, s[\"used\"]] for s in d[\"detail\"][1][\"samples\"]] == [[50, True, False]] * 3" < "$AD/fingerprint.json"'
# 没问出检测器用得上的回复的题补问（docs/dev/fingerprint.md「出题」的「补问」）。每行开头标着「RowN:」的回复（2026-12-07 真账号上 Opus 的
# 一份：lm-detector 的解析遇到字母就断开，哪一段都不够长）：Fable 只有第一道这样回，补问一道就有三份用得上的，结论和平时一样；Opus 每一道
# 都这样回，再补也凑不齐三份（不补问），拿去掉行首标号读得出来的三份去比，结论只供参考。问了几道、用上几份记在结果里（asked、valid）
printf '%s\n' '* fable rows=1' '* opus rows' > "$T/fp_map"; : > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice 2>&1); rc=$?
fgs=$(gj state); printf '%s' "$fgs" > "$GF/state_fingerprint_reask.json"   # App 的契约测试（10h.app）解码它：问了不止三道的
ok "三道里有一道的回复检测器不要（每行开头标着 RowN:）：补问一道，用补问来的那一份，三份都是它照原样读的，结论和平时一样（不是仅供参考）；一共问了四道" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qE "^alice@example.com +Fable +正常 100% +像 Claude Fable 5.2$" && [ "$(fgn "FP claude alice@example.com fable ")" = 4 ] && jok "[[s[\"used\"], s.get(\"unlabeled\") is True, s[\"numbers\"] >= s[\"minimum\"]] for s in d[\"detail\"][0][\"samples\"]] == [[False, False, False], [True, False, True], [True, False, True], [True, False, True]] and d[\"detail\"][0][\"samples\"][0][\"numbers\"] == 21 and d[\"detail\"][0][\"analysis\"][\"decision\"] == \"scored\"" < "$AD/fingerprint.json"'
ok "每一道都这样回：再补也凑不齐三份照原样读得出来的，不补问（三道）；用去掉行首标号读得出来的，结论注明仅供参考；细节里记着哪几份是去掉标号用上的，回复留着模型写的原样" 'printf "%s" "$out" | grep -qE "^ +Opus +正常 100% +像 Claude Opus 5.5，仅供参考$" && [ "$(fgn "FP claude alice@example.com opus ")" = 3 ] && jok "[[s[\"used\"], s.get(\"unlabeled\") is True, s[\"numbers\"]] for s in d[\"detail\"][1][\"samples\"]] == [[True, True, 21]] * 3 and d[\"detail\"][1][\"analysis\"][\"used_outputs\"] == 3 and d[\"detail\"][1][\"samples\"][0][\"text\"].startswith(\"Need 340 numbers\")" < "$AD/fingerprint.json"'
ok "_gui state：asked 是问了几道（补问的也算），valid 是检测器用上几份，用了去掉标号的那一个 tentative 是 true" 'printf "%s" "$fgs" | jok "[[m[\"verdict\"], m[\"asked\"], m[\"valid\"], m[\"tentative\"]] for m in acct(0, \"alice@example.com\")[\"fingerprint\"][\"models\"]] == [[\"ok\", 4, 3, False], [\"ok\", 3, 3, True]]"'
printf '%s\n' '* fable error=API Error: Rate limit reached for requests' '* opus hang' > "$T/fp_map"; : > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 CCA_FP_WAIT=1 cca fingerprint alice 2>&1)
ok "工具记下额度用完了：额度用完了，不再出下一道题；一直不答：到时间就结束（CCA_FP_WAIT），没检测成；会话都关掉了" 'printf "%s" "$out" | grep -qE "^alice@example.com +Fable +额度用完了 +API Error: Rate limit reached for requests" && [ "$(fgn "FP claude alice@example.com fable ")" = 1 ] && printf "%s" "$out" | grep -qE "^ +Opus +没检测成 +等了 [0-9]+ 秒没答完" && [ "$(fgn "FP claude alice@example.com opus ")" = 1 ] && gone "$T/fake_fp"'
# Claude Code 交题目以前问要不要换个模型（要的模型要另外付费：真账号上看到的那个框；这周的额度用完了：程序里的「Credits」框）：
# 不替用户选、一个键都不按（选了就换成别的模型或者另外花钱；按 Ctrl+C、Esc 它当成换成默认的模型，接着就把题目交出去了），马上结束
# 会话（不等到 CCA_FP_WAIT）
printf '%s\n' '* fable credits' '* opus credits=week' > "$T/fp_map"; : > "$T/fp.log"
t0=$(date +%s); out=$(run COLUMNS=160 CCA_FP_GAP=0 CCA_FP_WAIT=60 cca fingerprint alice 2>&1); t1=$(date +%s)
ok "Claude Code 问要不要换个模型：一个键都不按、马上结束会话；要另外付费：账号用不了这个模型；这周的额度用完了：额度用完了；照框里的原话说（不带「Switch models?」），不再出下一道题" 'printf "%s" "$out" | grep -qE "^alice@example.com +Fable +账号用不了这个模型 +要另外付费：Fable 5.2 runs on usage credits, purchased separately from your plan\." && grep -q "You don.t have usage credits yet\." "$AD/fingerprint.json" && printf "%s" "$out" | grep -qE "^ +Opus +额度用完了 +You.ve reached your Opus limit for this week\." && ! printf "%s" "$out" | grep -q "Switch models" && [ "$(fgn "FP claude alice@example.com fable ")" = 1 ] && [ "$(fgn "FP claude alice@example.com opus ")" = 1 ] && [ "$(fgn FP-KEY)" = 0 ] && [ $((t1 - t0)) -lt 30 ] && gone "$T/fake_fp"'
ok "检测会话的记录都删掉了（阈值、补问、没问出来的）" 'fg_clean'
fi
if sect 10f3.skip after 10f3; then
# 跳过的：没登录、出口在受限地区、端口不通（一个都没检测时退出码 1）
rm -f "$T/fp_map"; cp "$AJ" "$T/fg-alice.json"; "$TESTBIN" edit "j=$AJ" 'j.pop("oauthAccount")'; : > "$T/fp.log"
out=$(runev COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice 2>&1); rc=$?
cp "$T/fg-alice.json" "$AJ"
ok "没登录的账号：不检测，说没登录；一个都没检测时退出码 1，fail 事件说为什么（not_logged_in：App、手机照它给「登录」）" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -qE "^alice@example.com +没登录" && [ "$(fgn "FP claude")" = 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"not_logged_in\" and \"没登录\" in e[\"message\"]"'
mkdir -p "$T/loc"; printf CN > "$T/loc/7901"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice 2>&1); rc=$?
rm -f "$T/loc/7901"
ok "出口在受限地区：不拿账号去问，照出口检测的说法说明" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -qE "^alice@example.com +出口在中国大陆.*，不检测" && [ "$(fgn "FP claude")" = 0 ]'
cp "$R/listening" "$T/fg-listening"; unlisten 7901
fgj=$(runev CCA_FP_GAP=0 cca fingerprint alice --json 2>/dev/null); rc=$?; printf '%s' "$fgj" > "$GF/fingerprint_skipped.json"
cp "$T/fg-listening" "$R/listening"
ok "端口不通：说明；--json 里是 skipped（原因、说法），带着上次的结论（last）；fail 事件是 port_closed" '[ $rc -eq 1 ] && printf "%s" "$fgj" | jok "d[\"accounts\"][0][\"skipped\"][\"why\"] == \"port\" and \"7901\" in d[\"accounts\"][0][\"skipped\"][\"text\"] and d[\"accounts\"][0][\"result\"] is None and d[\"accounts\"][0][\"last\"][\"models\"][0][\"series\"] == \"fable\"" && [ "$(fgn "FP claude")" = 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"port_closed\""'
# 参考数据：一天看一次有没有新的；有新的才下载检测器；网站连不上换镜像；都连不上时用旧的；一份都没有时报错
fgold; : > "$T/fp.log"
run CCA_FP_GAP=0 cca fingerprint alice >/dev/null 2>&1
ok "上次查新是一天以前：只取 bundle.json 看一眼，检测器没变就不下载，记下这次查过" '[ "$(fgn "FP-GET main bundle.json")" = 1 ] && [ "$(fgn "FP-GET main chunks/")" = 0 ] && [ -n "$(find "$H/.cca/fingerprint/checked" -mmin -5)" ]'
# 新版本刚出来（像 2026-12-22 的 Opus 5.6）：工具记下的那一版参考数据里还没有。检测完再看一次有没有新的参考数据（上次看是一小时以前就看，
# 不等满一天）；还是没有的不说疑似降智、和要的不一样，有了的同一次检测里就照新的比
fgago() { touch -t "$(date -v-2H +%Y%m%d%H%M.%S)" "$FGP/checked"; }   # 两个小时以前看过有没有新的
printf '%s\n' '* opus served=claude-opus-5-6 like=claude-sonnet-5-5' > "$T/fp_map"; fgago; : > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice 2>&1); rc=$?; fgs=$(gj state); fgl=$(run COLUMNS=200 cca ls 2>&1)
ok "账号用的新版本参考数据里还没有（Opus 5.6，回复像 Sonnet）：检测完再看一次有没有新的参考数据，还是没有：判断不了，说参考数据里还没有它，不说疑似降智；别的系列照常；cca ls 里不放它" '[ $rc -eq 0 ] && [ "$(fgn "FP-GET main bundle.json")" = 1 ] && [ "$(fgn "FP-GET main chunks/")" = 0 ] && printf "%s" "$out" | grep -qE "^alice@example.com +Fable +正常 100% +像 Claude Fable 5.2$" && printf "%s" "$out" | grep -qE "^ +Opus +判断不了 +参考数据里还没有 claude-opus-5-6$" && printf "%s" "$fgs" | jok "(lambda m: [m[\"verdict\"], m[\"served\"], m[\"note\"]] == [\"unscorable\", \"claude-opus-5-6\", \"参考数据里还没有 claude-opus-5-6\"])(acct(0, \"alice@example.com\")[\"fingerprint\"][\"models\"][1])" && printf "%s" "$fgl" | grep -qE "alice@example.com +已登录 .*   Fable 正常 100%" && ! printf "%s" "$fgl" | grep -F "alice@example.com" | grep -q Opus'
: > "$T/fp.log"; fgj=$(run CCA_FP_GAP=0 cca fingerprint alice --json 2>/dev/null); printf '%s' "$fgj" > "$GF/fingerprint_unlisted.json"   # App 的契约测试（10h.app）解码它
ok "一小时以内看过有没有新的参考数据：不再看；--json 里这个系列没有比例、阈值、像什么，比出来的留在账号目录的打分细节里" '[ "$(fgn FP-GET)" = 0 ] && printf "%s" "$fgj" | jok "(lambda m: [m[\"verdict\"], m[\"valid\"], m[\"share\"], m[\"threshold\"], m[\"like\"], m[\"top\"]] == [\"unscorable\", 3, None, None, None, None])(d[\"accounts\"][0][\"result\"][\"models\"][1])" && jok "d[\"detail\"][1][\"analysis\"][\"results\"][0][\"model\"] == \"claude-sonnet-5-5\"" < "$AD/fingerprint.json"'
"$TESTBIN" fp-data "$T/fpdata" 2026-11-26T08:00:00.000Z claude-opus-5-5=claude-opus-5-6; printf '%s\n' '* opus served=claude-opus-5-6' > "$T/fp_map"; fgago; : > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice 2>&1); rc=$?
rm -f "$T/fp_map"
ok "lm-detector 收录了这个新版本：同一次检测里下载新的参考数据（上次看不到一天），照它比：正常，像 Opus 5.6" '[ $rc -eq 0 ] && [ "$(fgn "FP-GET main bundle.json")" = 1 ] && [ "$(fgn "FP-GET main chunks/")" = 2 ] && printf "%s" "$out" | grep -q "参考数据 2026-11-26" && printf "%s" "$out" | grep -qE "^ +Opus +正常 100% +像 claude-opus-5-6$"'
"$TESTBIN" fp-data "$T/fpdata" 2026-11-27T08:00:00.000Z; fgold; : > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice 2>&1)
ok "lm-detector 发布了新的参考数据：下载新的检测器，结论照新的" '[ "$(fgn "FP-GET main chunks/")" = 2 ] && printf "%s" "$out" | grep -q "参考数据 2026-11-27"'
"$TESTBIN" fp-data "$T/fpdata" 2026-11-28T08:00:00.000Z; fgold; touch "$T/fp_down"; : > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice 2>&1)
ok "lm-detector 的网站连不上：换它在国内的镜像（cdn.jsdmirror.com）" '[ "$(fgn "FP-GET main")" = 0 ] && [ "$(fgn "FP-GET mirror bundle.json")" = 1 ] && [ "$(fgn "FP-GET mirror chunks/")" = 2 ] && printf "%s" "$out" | grep -q "参考数据 2026-11-28"'
"$TESTBIN" fp-data "$T/fpdata" 2026-11-29T08:00:00.000Z; fgold; touch "$T/fp_mirror_down"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice 2>&1); rc=$?
ok "网站和镜像都连不上：接着用缓存的旧数据，下次还会再查" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "参考数据 2026-11-28" && [ -z "$(find "$H/.cca/fingerprint/checked" -mmin -5)" ]'
rm -f "$H/.cca/fingerprint/data.bin"; : > "$T/fp.log"
out=$(runev CCA_FP_GAP=0 cca fingerprint alice --json 2>&1); rc=$?
ok "一份参考数据都没有又下载不了：退出码非 0，说下载不了（fail 事件的 code 是 fp_data），不起检测会话" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "下载不了模型检测的参考数据" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"fp_data\"" && [ "$(fgn "FP claude")" = 0 ]'
rm -f "$T/fp_down" "$T/fp_mirror_down"
# 检测途中：_gui state 的 fingerprint_busy 说正在检测（here：在这台设备上）；再检测一次（App、手机上又点了一次）不起第二个，说正在检测。
# 按 Ctrl-C、关掉终端：后台的检测连同它起的会话马上停掉，退出码 130；没问完的那一道的会话留下了，下一次检测完补删（下面 Codex 那次）。
# 假会话收到 Ctrl+C 以后还要 1 秒才退（linger）：cca 等它和 fp-sample 都退了、删了临时目录才退，不然 cca 退出时它们还在
printf '%s\n' '* fable hang linger' > "$T/fp_map"; : > "$T/fp.log"
run CCA_FP_GAP=0 CCA_FP_WAIT=60 cca fingerprint alice >/dev/null 2>&1 & fgp=$!
for i in $(seq 1 100); do [ "$(fgn "FP claude alice")" -gt 0 ] && ls "$H/.claude/projects/$FGS"/*.jsonl >/dev/null 2>&1 && break; sleep 0.1; done
fgst=$(gj state); fghs=$(grep -c "/fingerprint/work" "$H/.claude/history.jsonl"); fgsid=$(ls "$H/.claude/projects/$FGS" 2>/dev/null | sed -n 's/\.jsonl$//p' | head -n 1); fgn0=$(fgn "FP claude")
out=$(runev COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice 2>&1); rc=$?
ok "检测途中：_gui state 的 fingerprint_busy 说这台设备上正在检测这个账号（here、by、开始的时间）；再检测一次不起第二个，说这个账号正在检测（fail 事件是 fp_busy）；没问完的这一道的会话这时还在" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -qE "^alice@example.com +这个账号正在检测$" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"fp_busy\"" && [ "$(fgn "FP claude")" = "$fgn0" ] && printf "%s" "$fgst" | jok "(lambda b: b[\"here\"] is True and b[\"by\"] == \"$FGH\" and b[\"since\"] > 0 and \"queued\" not in b)(acct(0, \"alice@example.com\")[\"fingerprint_busy\"]) and acct(0, \"kimi\")[\"fingerprint_busy\"] is None" && [ "$fghs" -ge 1 ] && [ -n "$fgsid" ]'
fgcp=$fgp; ps -o command= -p "$fgp" | grep -q 'cca fingerprint' || fgcp=$(pgrep -P "$fgp" | head -n 1)
t0=$(date +%s); kill -TERM "${fgcp:-$fgp}"; wait "$fgp"; rc=$?
fgnow=$(pgrep -f "$T/fake_fp"; pgrep -f "$H/.cca/fingerprint/run[.]"); fgrun=$(ls -d "$H"/.cca/fingerprint/run.* 2>/dev/null)
gone "$T/fake_fp"; fgleft=$(pgrep -f "$T/fake_fp"); t1=$(date +%s); sleep 0.5
ok "检测途中按 Ctrl-C、关掉终端：后台的检测连同它起的会话马上停掉（不等 60 秒），cca 等它们都退出了、删了临时目录才退（退出码 130）" '[ "$rc" = 130 ] && [ "$(fgn "FP claude alice")" -gt 0 ] && [ -z "$fgnow" ] && [ -z "$fgrun" ] && [ -z "$fgleft" ] && [ $((t1 - t0)) -lt 6 ] && [ -z "$(ls -d "$H"/.cca/fingerprint/run.* 2>/dev/null)" ]'
pkill -f "$T/fake_fp"; rm -f "$T/fp_map"
# 套餐不含的模型不检测（docs/dev/fingerprint.md「套餐和模型」，照三家的官方文档）：Claude 的 Pro 用 Fable 要另外付费，只问 Opus；
# 说明里说是哪个套餐不含，结果里记着 not_in_plan。用量缓存先挪开（它的套餐会顶替账号资料里的）
cp "$AJ" "$T/fg-oa.bak"; [ ! -f "$AD/usage.json" ] || mv "$AD/usage.json" "$T/fg-usage.bak"
setoa "$AJ" organizationType=claude_pro organizationRateLimitTier=default_claude_ai planDisplayName=
: > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca fingerprint alice 2>&1); rc=$?; fgs=$(gj state)
fgj=$(run CCA_FP_GAP=0 cca fingerprint alice --json 2>/dev/null); printf '%s' "$fgj" > "$GF/fingerprint_plan.json"
cp "$T/fg-oa.bak" "$AJ"; [ ! -f "$T/fg-usage.bak" ] || mv "$T/fg-usage.bak" "$AD/usage.json"
ok "套餐不含的模型不检测：Claude 的 Pro 用 Fable 要另外付费，只问 Opus；Fable 说账号用不了这个模型、Pro 套餐不含（要另外付费），_gui state、--json 里一道都没问、记着 not_in_plan" '[ $rc -eq 0 ] && [ "$(fgn "FP claude alice@example.com fable ")" = 0 ] && [ "$(fgn "FP claude alice@example.com opus ")" = 6 ] && printf "%s" "$out" | grep -qE "^alice@example.com +Fable +账号用不了这个模型 +Pro 套餐不含 Fable（要另外付费），不检测$" && printf "%s" "$out" | grep -qE "^ +Opus +正常 100% +像 Claude Opus 5.5$" && printf "%s" "$fgs" | jok "(lambda m: m[\"verdict\"] == \"unavailable\" and m[\"asked\"] == 0 and m[\"not_in_plan\"] == \"Pro\" and m[\"note\"] == \"Pro 套餐不含 Fable（要另外付费），不检测\")(acct(0, \"alice@example.com\")[\"fingerprint\"][\"models\"][0])" && printf "%s" "$fgj" | jok "[\"not_in_plan\" in m for m in d[\"accounts\"][0][\"result\"][\"models\"]] == [True, False]"'
ok "检测会话的记录都删掉了（跳过的、换了参考数据、中途停掉的）" 'fg_clean'
fi
if sect 10f3.codex after 10f3.skip; then
# Codex：dave（官方账号，7903）。回复像认不出系列的旧型号算降智；额度用完了
printf '%s\n' '* gpt-6.3-astra like=gpt-5.4' "* gpt-6.2-sol error=You've hit your usage limit." > "$T/fp_map"
mv codex.log "$T/fg-codex.keep"; : > codex.log; : > "$T/fp.log"
out=$(run COLUMNS=160 cca codex fingerprint dave 2>&1); rc=$?
DD=$(ls -d "$H"/.cca/codex/accounts/dave-example-com-*)
fgc=$(grep "^ARGS: .*model_instructions_file=" codex.log | head -n 1); fgce=$(grep -A1 "^ARGS: .*model_instructions_file=" codex.log | grep "^ENV: " | head -n 1)
ok "cca codex fingerprint：旗舰 Astra、次旗舰 Sol；回复像认不出系列的旧型号：疑似降智（像 GPT-5.4）；Codex 记下额度用完了：额度用完了" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qE "^dave@example.com +Astra +疑似降智 0% +阈值 60%，另有 100% 像 GPT-5.4$" && printf "%s" "$out" | grep -qE "^ +Sol +额度用完了 +You.ve hit your usage limit" && [ "$(fgn "FP codex dave@example.com gpt-6.3-astra ")" = 3 ] && [ "$(fgn "FP codex dave@example.com gpt-6.2-sol ")" = 1 ]'
ok "Codex 的检测会话：-m 要的模型、低思考强度、换成检测用的说明文件、工作目录事先信任、题目不记进输入历史，题目是开场的第一句（不是 codex exec）；经账号的端口，CODEX_HOME 是账号的" 'printf "%s" "$fgc" | grep -qF -- "-m gpt-6.3-astra -c model_reasoning_effort=\"low\" -c model_instructions_file=\"$H/.cca/fingerprint/system.md\" -c projects={\"$FGW\"={trust_level=\"trusted\"}}" && printf "%s" "$fgc" | grep -qF -- "-c history.persistence=\"none\"" && printf "%s" "$fgc" | grep -qE " -- .+" && ! printf "%s" "$fgc" | grep -qE "^ARGS: (.* )?exec " && printf "%s" "$fgce" | grep -qF "CODEX_HOME=$DD/codex " && printf "%s" "$fgce" | grep -qF "https_proxy=http://192.0.2.10:7903 " && grep -qF "You are operating inside a formal reporting workflow." "$H/.cca/fingerprint/system.md"'
ok "问完一道就删掉 Codex 的会话：会话记录、session_index.jsonl 里的那一行、会话库（threads）和日志库（logs）里的行；purged.json 记下 4 个" '[ -z "$(grep -rlF "$FGW" "$H/.codex/sessions" 2>/dev/null)" ] && ! grep -qF "\"fp\"" "$H/.codex/session_index.jsonl" && [ "$(sqlite3 "$H/.codex/state_5.sqlite" "select count(*) from threads where title = '"'"'fp'"'"'")" = 0 ] && [ "$(sqlite3 "$H/.codex/logs_1.sqlite" "select count(*) from logs")" = 0 ] && fgpk codex 4'
ok "检测被打断时没问完的那一道留下的会话：下一次检测（哪种工具的都行）完了补删" '[ ! -e "$H/.claude/projects/$FGS" ] && ! grep -qF "/fingerprint/work" "$H/.claude/history.jsonl" && [ -f "$FGP/swept" ] && grep -qF "\"claude:$fgsid\"" "$FGP/purged.json"'
out=$(run COLUMNS=200 cca codex ls 2>&1)
ok "cca codex ls：用量后面是上次模型检测的结论，只有比出了结论的系列（Astra 疑似降智；额度用完了的 Sol 不放）" 'printf "%s" "$out" | grep -qE "dave@example.com +已登录 .*   Astra 疑似降智 0%" && ! printf "%s" "$out" | grep -F "dave@example.com" | grep -qE "Sol|额度用完了"'
cat codex.log >> "$T/fg-codex.keep"; mv "$T/fg-codex.keep" codex.log
# ChatGPT 的 Free、Go 没有 Astra、Sol（照官方文档）：两个都不问，不排队、不起会话，也不等上一个检测后的间隔（CCA_FP_PAUSE=30）；
# 结论照样存下、算一次检测（2 小时内不再查）。dave 的用量缓存里写上 free（套餐从这里来，同 _gui state 的 plan）
[ ! -f "$DD/usage.json" ] || cp "$DD/usage.json" "$T/fg-dave-usage.bak"
"$TESTBIN" run 'print(json.dumps({"fetchedAtMs": int(time.time() * 1000), "utilization": {"plan": "free"}}), end="")' > "$DD/usage.json"
: > "$T/fp.log"
t0=$(date +%s); out=$(run COLUMNS=160 CCA_FP_GAP=0 CCA_FP_PAUSE=30 cca codex fingerprint dave 2>&1); rc=$?; t1=$(date +%s); fgs=$(gj state)
fgj=$(run CCA_FP_GAP=0 CCA_FP_PAUSE=30 cca codex fingerprint dave --json 2>/dev/null); printf '%s' "$fgj" > "$GF/fingerprint_plan_free.json"
out2=$(runev COLUMNS=160 cca codex fingerprint dave 2>&1); rc2=$?
rm -f "$DD/usage.json"; [ ! -f "$T/fg-dave-usage.bak" ] || mv "$T/fg-dave-usage.bak" "$DD/usage.json"
ok "ChatGPT 的 Free：Astra、Sol 都不检测（不起 Codex 的会话、不排队，不等上一个检测后的间隔），说 Free 套餐不含；结论照样存下（记着设备、一道都没问），--json 里两个都记着 not_in_plan" '[ $rc -eq 0 ] && [ $((t1 - t0)) -lt 15 ] && [ "$(fgn "FP codex")" = 0 ] && printf "%s" "$out" | grep -qE "^dave@example.com +Astra +账号用不了这个模型 +Free 套餐不含 Astra，不检测$" && printf "%s" "$out" | grep -qE "^ +Sol +账号用不了这个模型 +Free 套餐不含 Sol，不检测$" && jok "d[\"by\"] == \"$FGH\" and [[m[\"asked\"], m[\"not_in_plan\"]] for m in d[\"models\"]] == [[0, \"Free\"], [0, \"Free\"]]" < "$DD/fingerprint.json" && printf "%s" "$fgs" | jok "acct(1, \"dave@example.com\")[\"plan\"] == \"Free\" and [m[\"verdict\"] for m in acct(1, \"dave@example.com\")[\"fingerprint\"][\"models\"]] == [\"unavailable\", \"unavailable\"]" && printf "%s" "$fgj" | jok "[m[\"not_in_plan\"] for m in d[\"accounts\"][0][\"result\"][\"models\"]] == [\"Free\", \"Free\"]"'
ok "套餐不含的结论也算一次检测：2 小时内再检测说上次几点在哪台设备上检测过（fp_recent），不起会话" '[ $rc2 -eq 1 ] && printf "%s" "$out2" | grep -qF " 在 $FGH 上检测过，" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"fp_recent\"" && [ "$(fgn "FP codex")" = 0 ]'
# 补问两道（三种工具一个口径，这里拿 Codex 测）：Astra 前两道的回复每行开头标着「RowN:」，后面的照常。原定的三道只问出一份，补问的两道
# 都问出来了：一共五道，用上的三份都是检测器照原样读的，结论不是仅供参考
printf '%s\n' '* gpt-6.3-astra rows=2' > "$T/fp_map"; : > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca codex fingerprint dave 2>&1); rc=$?; fgs=$(gj state)
ok "Codex：原定的三道里两道的回复检测器不要，补问的两道都问出来了（一共五道），用上的三份都是它照原样读的，结论不是仅供参考；Sol 照常三道" '[ $rc -eq 0 ] && [ "$(fgn "FP codex dave@example.com gpt-6.3-astra ")" = 5 ] && [ "$(fgn "FP codex dave@example.com gpt-6.2-sol ")" = 3 ] && printf "%s" "$out" | grep -qE "^dave@example.com +Astra +正常 100% +像 " && printf "%s" "$fgs" | jok "[[m[\"verdict\"], m[\"asked\"], m[\"valid\"], m[\"tentative\"]] for m in acct(1, \"dave@example.com\")[\"fingerprint\"][\"models\"]] == [[\"ok\", 5, 3, False], [\"ok\", 3, 3, False]]" && jok "[s[\"used\"] for s in d[\"detail\"][0][\"samples\"]] == [False, False, True, True, True]" < "$DD/fingerprint.json"'
# 工具说答完了，可是一个字都没有（真账号上 ChatGPT 的 Free 账号就是这样：Codex 记下这一轮完了，没有回复，也没记下模型）：
# 不算有效回复（4.0.0 及以前算，结果是「有效的回答不够」），判断不了，说回复是空的；三道照样问完（像回答前用了工具），算一次检测
printf '%s\n' '* gpt-6.3-astra empty' '* gpt-6.2-sol empty' > "$T/fp_map"; : > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca codex fingerprint dave 2>&1); rc=$?; fgs=$(gj state)
rm -f "$T/fp_map"
ok "工具说答完了却一个字都没有：不算有效回复（0/3），判断不了，说回复是空的；三道照样问完，全没问出来、不补问；结论存下（算一次检测）" '[ $rc -eq 0 ] && [ "$(fgn "FP codex dave@example.com gpt-6.3-astra ")" = 3 ] && [ "$(fgn "FP codex dave@example.com gpt-6.2-sol ")" = 3 ] && printf "%s" "$out" | grep -qE "^dave@example.com +Astra +判断不了 +回复是空的$" && printf "%s" "$out" | grep -qE "^ +Sol +判断不了 +回复是空的$" && printf "%s" "$fgs" | jok "[[m[\"verdict\"], m[\"valid\"], m[\"asked\"], m[\"note\"]] for m in acct(1, \"dave@example.com\")[\"fingerprint\"][\"models\"]] == [[\"unscorable\", 0, 3, \"回复是空的\"], [\"unscorable\", 0, 3, \"回复是空的\"]]"'
ok "检测会话的记录都删掉了（Codex 的）" 'fg_clean'
fi
if sect 10f3.queue after 10f3; then
# 排队：这台设备上一次只检测一个账号（三种工具的、自动的主动的、终端里和 App、手机上点的排同一个队，先来的先查），上一个查完随机隔一会儿
# 再开始下一个。排着队的：_gui state 的 fingerprint_busy 带 queued，再检测一次说在排队；按 Ctrl-C 收回号、不再算在排队
fgqgone() { for i in $(seq 1 40); do [ -z "$(ls "$FGP/queue" 2>/dev/null | grep '^[0-9]')" ] && return 0; sleep 0.1; done; return 1; }   # 排着的号都没了
fgqhas() { for i in $(seq 1 100); do ls "$FGP/queue" 2>/dev/null | grep -q '^[0-9]' && return 0; sleep 0.1; done; return 1; }   # 有人排着
fgkill() { local p=$1 c=$1; ps -o command= -p "$p" | grep -q 'cca fingerprint' || c=$(pgrep -P "$p" | head -n 1); kill -TERM "${c:-$p}"; wait "$p"; }   # 停掉后台的 cca fingerprint，返回它的退出码
printf '%s\n' 'alice@example.com fable hang' > "$T/fp_map"; : > "$T/fp.log"
run CCA_FP_GAP=0 CCA_FP_WAIT=60 cca fingerprint alice >/dev/null 2>&1 & fgp=$!
for i in $(seq 1 100); do [ "$(fgn "FP claude alice")" -gt 0 ] && break; sleep 0.1; done
run CCA_FP_GAP=0 cca fingerprint kimi > "$T/fgq.out" 2>&1 & fgq=$!
fgqhas; fgst=$(gj state); fgn0=$(fgn "FP claude kimi")
out=$(runev COLUMNS=160 CCA_FP_GAP=0 cca fingerprint kimi 2>&1); rc=$?
ok "前面有检测在做：后来的排着队（不起会话）；_gui state 的 fingerprint_busy 带 queued（正在做的那个不带）；排着队的账号再检测一次，说在排队（fail 事件是 fp_busy）" '[ "$fgn0" = 0 ] && printf "%s" "$fgst" | jok "acct(0, \"kimi\")[\"fingerprint_busy\"][\"queued\"] is True and acct(0, \"kimi\")[\"fingerprint_busy\"][\"here\"] is True and \"queued\" not in acct(0, \"alice@example.com\")[\"fingerprint_busy\"]" && [ $rc -eq 1 ] && printf "%s" "$out" | grep -qE "^kimi +这个账号在排队等着检测$" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"fp_busy\""'
fgkill "$fgq"; rc=$?; fgqgone; fgst=$(gj state)
ok "排着队时按 Ctrl-C：不等了，退出码 130，号收回，这个账号不再算在排队、一道题都没问" '[ "$rc" = 130 ] && fgqgone && printf "%s" "$fgst" | jok "acct(0, \"kimi\")[\"fingerprint_busy\"] is None" && [ "$(fgn "FP claude kimi")" = 0 ]'
run CCA_FP_GAP=0 cca fingerprint kimi > "$T/fgq.out" 2>&1 & fgq=$!
fgqhas; fgkill "$fgp"; wait "$fgq"; rc=$?; pkill -f "$T/fake_fp"
ok "前面的检测结束了：排着的接着检测（没有和它一起问）；开始前说要排在几个检测后面" '[ $rc -eq 0 ] && [ "$(fgn "FP claude kimi")" = 6 ] && grep "^FP claude " "$T/fp.log" | head -n 1 | grep -q " alice@example.com " && grep -qF "这台设备上还有 1 个模型检测在做或排着队，排在它们后面" "$T/fgq.out" && grep -qE "^kimi +Fable +正常 100%" "$T/fgq.out"'
rm -f "$T/fp_map"; : > "$T/fp.log"
run CCA_FP_GAP=0 CCA_FP_PAUSE=2 cca fingerprint alice >/dev/null 2>&1 & fgp=$!
run CCA_FP_GAP=0 CCA_FP_PAUSE=2 cca fingerprint kimi >/dev/null 2>&1 & fgq=$!
wait "$fgp"; fgr1=$?; wait "$fgq"; fgr2=$?
fgseq=$(grep "^FP claude " "$T/fp.log" | awk '{ print $3 }' | uniq | wc -l | tr -d ' ')
fggap=$(grep "^FP claude " "$T/fp.log" | awk '{ for (i = 1; i <= NF; i++) if ($i ~ /^t=/) t = substr($i, 3); if (NR > 1 && $3 != a) print t - p; a = $3; p = t }')
ok "两条命令同时检测两个账号：一个一个来（问题不交错），上一个查完随机隔一会儿（CCA_FP_PAUSE=2）再开始下一个" '[ $fgr1 -eq 0 ] && [ $fgr2 -eq 0 ] && [ "$(grep -c "^FP claude " "$T/fp.log")" = 12 ] && [ "$fgseq" = 2 ] && awk "BEGIN { exit !($fggap >= 2) }"'
# 几个账号一起检测：检测完一个就打分、存下（fp-store），不等后面的都检测完。以前最后才一起存：后面的卡住、被停掉了，检测完的也没留下
rm -f "$AD/fingerprint.json" "$KAD/fingerprint.json"; printf '%s\n' 'kimi fable hang' > "$T/fp_map"; : > "$T/fp.log"
run CCA_FP_GAP=0 CCA_FP_WAIT=60 cca fingerprint alice kimi >/dev/null 2>&1 & fgp=$!
for i in $(seq 1 300); do [ "$(fgn "FP claude kimi")" -gt 0 ] && break; sleep 0.1; done
fgst=$(gj state); fgkill "$fgp"; rc=$?; pkill -f "$T/fake_fp"; rm -f "$T/fp_map"
ok "几个账号一起检测：检测完一个就存下，后面的还在检测时已经看得到它的结论；这时按 Ctrl-C（退出码 130），检测完的留着，没检测完的没有结论，临时目录删干净" '[ "$rc" = 130 ] && [ "$(fgn "FP claude alice")" = 6 ] && printf "%s" "$fgst" | jok "acct(0, \"alice@example.com\")[\"fingerprint\"][\"models\"][0][\"verdict\"] == \"ok\" and acct(0, \"alice@example.com\")[\"fingerprint_busy\"] is None and acct(0, \"kimi\")[\"fingerprint\"] is None and acct(0, \"kimi\")[\"fingerprint_busy\"][\"here\"] is True" && [ -f "$AD/fingerprint.json" ] && [ ! -e "$KAD/fingerprint.json" ] && [ -z "$(ls -d "$FGP"/run.* 2>/dev/null)" ]'
run CCA_FP_GAP=0 cca fingerprint kimi >/dev/null 2>&1   # 停掉时没问完的那一道留下的会话：下一次检测完了补删
ok "检测会话的记录都删掉了（排队的）" 'fg_clean'
fi
if sect 10f3.auto after 10f3; then
# 自动检测没检测成的（工具出错、网断了、电脑睡着了……）这半天里隔半小时、2 小时、4 小时各再试一次，还不成就等下一个钟点：auto.json 的 missed
# 记着试过几次、什么时候再试（null：不再试了）。ChatGPT 的 dave 还没检测过，工具一直出错；Claude 的 alice 上次的往前挪一天，照常
fgk="codex:$(basename "$DD")"; "$TESTBIN" edit "j=$AD/fingerprint.json" 'j["checked_epoch"] = j["checked_epoch"] - 86400'
fgau() { : > "$T/fp.log"; run CCA_FP_AUTO= CCA_FP_ASKS=1 cca _fp-auto >/dev/null 2>&1; fgt=$(date +%s); }   # 自动检测来一轮（一个系列只问一道；出错的补问两道）
fgms() { jok "d[\"settled\"] is $1 and len(d[\"missed\"]) == 1 and d[\"missed\"][\"$fgk\"][\"n\"] == $2 and $3" < "$FGP/auto.json"; }   # fgms 查完了没有 试过几次 下次（m）
printf '%s\n' 'dave@example.com gpt-6.3-astra error=stream disconnected before completion' 'dave@example.com gpt-6.2-sol error=stream disconnected before completion' > "$T/fp_map"
rm -f "$FGP/auto.json"; fgau
ok "自动检测没检测成（Codex 出错）：不存结论，记进 auto.json（试过 1 次，半小时后再试），这半天还没查完；检测成了的（Claude 的 alice）不记" '[ "$(fgn "FP claude alice@example.com ")" = 2 ] && [ "$(fgn "FP codex dave@example.com ")" = 6 ] && [ ! -e "$DD/fingerprint.json" ] && jok "d[\"kind\"] == \"auto\"" < "$AD/fingerprint.json" && fgms False 1 "abs(d[\"missed\"][\"$fgk\"][\"next\"] - $fgt - 1800) < 60"'
fgau
ok "没到再试的时候：再来一轮什么都不查，记着的不变" '[ "$(fgn "FP ")" = 0 ] && fgms False 1 "abs(d[\"missed\"][\"$fgk\"][\"next\"] - $fgt - 1800) < 60"'
"$TESTBIN" edit "j=$FGP/auto.json" "j[\"missed\"][\"$fgk\"][\"next\"] = 1"; fgau
ok "到时候了只再试没检测成的那一个，还不成：2 小时后再试" '[ "$(fgn "FP codex dave@example.com ")" = 6 ] && [ "$(fgn "FP claude")" = 0 ] && fgms False 2 "abs(d[\"missed\"][\"$fgk\"][\"next\"] - $fgt - 7200) < 60"'
"$TESTBIN" edit "j=$FGP/auto.json" "j[\"missed\"][\"$fgk\"] = {\"n\": 3, \"next\": 1}"; fgau; fgn4=$(fgn "FP codex dave@example.com "); fgau
ok "第四次还不成：这半天不再试了，算查完了" '[ "$fgn4" = 6 ] && [ "$(fgn "FP ")" = 0 ] && fgms True 4 "d[\"missed\"][\"$fgk\"][\"next\"] is None"'
"$TESTBIN" edit "j=$FGP/auto.json" 'j["slot"] = j["slot"] - 43200'; rm -f "$T/fp_map"; fgau
ok "到了下一个钟点：上半天没检测成的不算数，照常检测；检测成了，存下结论，不再记着" '[ "$(fgn "FP codex dave@example.com ")" = 2 ] && jok "d[\"kind\"] == \"auto\" and [m[\"verdict\"] for m in d[\"models\"]] == [\"ok\", \"ok\"]" < "$DD/fingerprint.json" && jok "d[\"settled\"] is True and len(d[\"missed\"]) == 0" < "$FGP/auto.json"'
ok "检测会话的记录都删掉了（自动检测的）" 'fg_clean'

fi
if sect 10f3.agy after 10f3; then
# Antigravity：加一个账号、登录（和 10f2 一样），检测 Carbon、Neon。对话在共享的 ~/.gemini 里：问完一道删掉那一个对话（对话记录、会话库、
# 批注、「最近的会话」里的、账号的摘要库里的一行），原来有的不碰
G="$H/.gemini"; mkdir -p "$G/antigravity-cli/conversations" "$G/antigravity-cli/cache"   # 用户自己的一个对话、最近的会话：检测完还在
: > "$G/antigravity-cli/conversations/mine.pb"; echo '{}' > "$G/antigravity-cli/cache/last_conversations.json"
rm -f "$T/fp_map"; mv agy.log "$T/fg-agy.keep" 2>/dev/null; : > agy.log; : > "$T/fp.log"
run CCA_TTY="$(ans alice@example.com '' 1)" cca agy add >/dev/null 2>&1
run CCA_TTY="$(ans good-ag1)" cca agy @alice --version >/dev/null 2>&1
AGD=$(ls -d "$H"/.cca/agy/accounts/alice-example-com-* 2>/dev/null); AG="$AGD/gemini"
fgb0=$(ls "$G/antigravity-cli/brain" 2>/dev/null); fgv0=$(ls "$G/antigravity-cli/conversations" 2>/dev/null)   # 检测以前有的对话
out=$(run COLUMNS=160 cca agy fingerprint alice 2>&1); rc=$?
fgg=$(grep "^ARGS: .*--prompt-interactive=" agy.log | head -n 1); fgge=$(grep -A1 "^ARGS: .*--prompt-interactive=" agy.log | grep "^ENV: " | head -n 1)
ok "cca agy fingerprint：旗舰 Carbon、次旗舰 Neon，回复像要的系列：正常" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qE "^alice@example.com +Carbon +正常 100% +像 Gemini 4 Carbon$" && printf "%s" "$out" | grep -qE "^ +Neon +正常 100% +像 Gemini 4 Neon$" && [ "$(fgn "FP agy alice@example.com gemini-4-carbon ")" = 3 ] && [ "$(fgn "FP agy alice@example.com gemini-4-neon ")" = 3 ]'
ok "Antigravity 的检测会话：账号自己的数据目录，--settings 信任工作目录（也挡住 ~/.cca 里的登录凭证），要的模型、低思考强度，题目经 --prompt-interactive 给（交互的会话，不是 -p）；登录存成文件、不自动更新、经账号的端口" 'printf "%s" "$fgg" | grep -qF "ARGS: --gemini_dir=$AG --settings {" && printf "%s" "$fgg" | grep -qF "\"trustedWorkspaces\": [\"$FGW\"]" && printf "%s" "$fgg" | grep -qF "\"permissions\": {" && printf "%s" "$fgg" | grep -qF -- "--model gemini-4-carbon --effort low --prompt-interactive=" && ! printf "%s" "$fgg" | grep -qE " (-p|--prompt|--print)( |=)" && printf "%s" "$fgge" | grep -q "AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1 AGY_CLI_DISABLE_AUTO_UPDATE=true " && printf "%s" "$fgge" | grep -qF "https_proxy=http://192.0.2.10:7902 "'
fgav=$(grep -o '"agy:[0-9a-f-]*"' "$FGP/purged.json" | tr -d '"' | sed 's/^agy://')
fgal=""; for c in $fgav; do for p in "$G/antigravity-cli/brain/$c" "$G/antigravity-cli/conversations/$c.db" "$AG/antigravity-cli/annotations/$c.pbtxt"; do [ ! -e "$p" ] || fgal="$fgal $p"; done; ! grep -qsF "$c" "$AG/antigravity-cli/cache/last_conversations.json" || fgal="$fgal last:$c"; done
ok "问完一道就删掉 Antigravity 的对话：对话记录（brain）、会话库、批注、「最近的会话」里的、账号的摘要库里的那一行；原来有的对话照旧在；purged.json 记下 6 个" '[ -z "$fgal" ] && fgpk agy 6 && [ "$(ls "$G/antigravity-cli/brain" 2>/dev/null)" = "$fgb0" ] && [ "$(ls "$G/antigravity-cli/conversations" 2>/dev/null)" = "$fgv0" ] && [ -f "$AG/antigravity-cli/cache/last_conversations.json" ] && [ "$(sqlite3 "$AG/antigravity-cli/conversation_summaries.db" "select count(*) from conversation_summaries")" = 0 ]'
fgs=$(gj state)
ok "_gui state：Gemini 账号上也有上次检测的结论" 'printf "%s" "$fgs" | jok "acct(2, \"alice@example.com\")[\"fingerprint\"][\"models\"][0][\"series\"] == \"carbon\" and acct(2, \"alice@example.com\")[\"can\"][\"fingerprint\"] is True"'
out=$(run COLUMNS=200 cca agy ls 2>&1)
ok "cca agy ls：用量后面是上次模型检测的结论（Carbon、Neon）" 'printf "%s" "$out" | grep -qE "alice@example.com +已登录 .*   Carbon 正常 100% · Neon 正常 100%"'
# 补问在 Antigravity 上也一样：Carbon 第一道的回复每行开头标着「RowN:」，补问一道；补问的那个对话问完也删掉
printf '%s\n' '* gemini-4-carbon rows=1' > "$T/fp_map"; : > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca agy fingerprint alice 2>&1); rc=$?
rm -f "$T/fp_map"
ok "Antigravity：三道里有一道的回复检测器不要，补问一道（Carbon 一共四道），结论和平时一样；补问的对话问完也删掉（purged.json 又记下 7 个，原来有的对话照旧在）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qE "^alice@example.com +Carbon +正常 100% +像 Gemini 4 Carbon$" && [ "$(fgn "FP agy alice@example.com gemini-4-carbon ")" = 4 ] && [ "$(fgn "FP agy alice@example.com gemini-4-neon ")" = 3 ] && fgpk agy 13 && [ "$(ls "$G/antigravity-cli/brain" 2>/dev/null)" = "$fgb0" ] && [ "$(ls "$G/antigravity-cli/conversations" 2>/dev/null)" = "$fgv0" ] && jok "[[m[\"asked\"], m[\"valid\"], m[\"tentative\"]] for m in d[\"models\"]] == [[4, 3, False], [3, 3, False]]" < "$AGD/fingerprint.json"'
# Gemini 的 Free、Plus 没有 Carbon、Neon（照官方文档）：两个都不问。档位照登录 token 里的 user_tier
"$TESTBIN" edit "j=$AG/antigravity-cli/antigravity-oauth-token" 'j["user_tier"] = "g1-plus-tier"'
: > "$T/fp.log"
out=$(run COLUMNS=160 CCA_FP_GAP=0 cca agy fingerprint alice 2>&1); rc=$?; fgs=$(gj state)
"$TESTBIN" edit "j=$AG/antigravity-cli/antigravity-oauth-token" 'j["user_tier"] = "g1-pro-tier"'
ok "Gemini 的 Plus：Carbon、Neon 都不检测（不起 Antigravity 的会话），说 Plus 套餐不含" '[ $rc -eq 0 ] && [ "$(fgn "FP agy")" = 0 ] && printf "%s" "$out" | grep -qE "^alice@example.com +Carbon +账号用不了这个模型 +Plus 套餐不含 Carbon，不检测$" && printf "%s" "$out" | grep -qE "^ +Neon +账号用不了这个模型 +Plus 套餐不含 Neon，不检测$" && printf "%s" "$fgs" | jok "acct(2, \"alice@example.com\")[\"plan\"] == \"Plus\" and [m[\"not_in_plan\"] for m in acct(2, \"alice@example.com\")[\"fingerprint\"][\"models\"]] == [\"Plus\", \"Plus\"]"'
# 自动检测（cca _fp-auto：上报进程、查用量、会话结束时在后台起）：每天 6 点、18 点以后各一次，这台设备上登录着的官方账号这半天还没
# 查过的都查一遍（第三方 API 账号按用量付费，不自动查）；自动查的也算进主动检测的 2 小时
# 检测过的都往前挪一天（这半天没查过）。dave（ChatGPT）在这一节里还没检测过（它的检测在 10f3.codex，这一节接着 10f3）：没有记录，照样要查
for f in "$AD" "$KAD" "$DD" "$AGD"; do [ ! -f "$f/fingerprint.json" ] || "$TESTBIN" edit "j=$f/fingerprint.json" 'j["checked_epoch"] = j["checked_epoch"] - 86400'; done
: > "$T/fp.log"; rm -f "$T/fp_map" "$FGP/auto.json"
run CCA_FP_AUTO= cca _fp-auto >/dev/null 2>&1; rc=$?
fgs=$(gj state)
ok "cca _fp-auto：这半天还没查过的官方账号（Claude 的 alice、ChatGPT 的 dave、Gemini 的 alice）各查一遍，第三方 API 账号（kimi）不查；结论记着是自动检测的（_gui state 的 auto），记下这半天查完了（auto.json）" '[ $rc -eq 0 ] && [ "$(fgn "FP claude alice@example.com ")" = 6 ] && [ "$(fgn "FP claude kimi")" = 0 ] && [ "$(fgn "FP codex dave@example.com ")" = 6 ] && [ "$(fgn "FP agy alice@example.com ")" = 6 ] && jok "d[\"kind\"] == \"auto\" and d[\"by\"] == \"$FGH\"" < "$AD/fingerprint.json" && printf "%s" "$fgs" | jok "acct(0, \"alice@example.com\")[\"fingerprint\"][\"auto\"] is True and acct(1, \"dave@example.com\")[\"fingerprint\"][\"auto\"] is True and acct(2, \"alice@example.com\")[\"fingerprint\"][\"auto\"] is True and acct(0, \"kimi\")[\"fingerprint\"][\"auto\"] is False" && jok "d[\"settled\"] is True" < "$FGP/auto.json" && [ -z "$(grep -rlF "$FGW" "$H/.codex/sessions" 2>/dev/null)" ] && [ ! -e "$H/.claude/projects/$FGS" ]'
: > "$T/fp.log"
run CCA_FP_AUTO= cca _fp-auto >/dev/null 2>&1
out=$(runev COLUMNS=160 cca fingerprint alice 2>&1); rc=$?
ok "这半天都查过了：再起 cca _fp-auto 什么都不查；刚自动检测过的，主动检测也要等 2 小时" '[ "$(fgn "FP ")" = 0 ] && [ $rc -eq 1 ] && printf "%s" "$out" | grep -qE "$fgre" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"fp_recent\""'
rm -f "$FGP/auto.json"
run CCA_FP_AUTO= CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1
for i in $(seq 1 200); do [ -f "$FGP/auto.json" ] && jok "d[\"settled\"] is True" < "$FGP/auto.json" && break; sleep 0.1; done
ok "会话结束时（链接共享目录那一步）在后台起 cca _fp-auto：这半天都查过了，什么都不查，记下查完了" '[ -f "$FGP/auto.json" ] && jok "d[\"settled\"] is True" < "$FGP/auto.json" && [ "$(fgn "FP ")" = 0 ]'
# 和别的设备对一遍检测结果（cca _fp-sync，后台起的；真的对法在 tests/presence.rs 的 fingerprint_synced）：这台设备不在哪个 Team 里，没什么要问的
rm -f "$FGP/sync.json"; fgj=$(cat "$AD/fingerprint.json"); out=$(run CCA_FP_AUTO= cca _fp-sync 2>&1); rc=$?
ok "cca _fp-sync：没有 Team 时什么都不问、不说话，记下对过了（sync.json），存着的结论不动" '[ $rc -eq 0 ] && [ -z "$out" ] && jok "d[\"synced\"] > 0 and \"failed\" not in d" < "$FGP/sync.json" && [ "$(cat "$AD/fingerprint.json")" = "$fgj" ]'
# 收尾：删掉加的 Gemini 账号和 agy.json
run CCA_TTY="$(ans y)" cca agy rm alice >/dev/null 2>&1
rm -rf "$AGJ" "$H/.cca/agy"; "$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c.pop("agy", None)'
run cca ls >/dev/null 2>&1
cat agy.log >> "$T/fg-agy.keep"; mv "$T/fg-agy.keep" agy.log
cat claude.log >> "$T/fg-claude.keep"; mv "$T/fg-claude.keep" claude.log
rm -f "$T/fg-alice.json" "$T/fg-listening"; mv "$T/fg-claude.key" "$T/claude.key" 2>/dev/null
fgb1=$(ls "$G/antigravity-cli/brain" 2>/dev/null)
ok "（收尾）检测会话的记录都删掉了（Claude Code、Codex、Antigravity 的：后面统计折合金额、会话用量的几节从没有检测会话开始），agy.json 也删了" 'fg_clean && [ "$fgb1" = "$fgb0" ] && [ ! -e "$AGJ" ] && [ "$(cfgv "\"agy\" in c")" = False ]'

fi
if sect 10f4 after 10f.end; then
# 10f4. 多账号协作（docs/dev/swarm.md）：cca [codex] swarm @领队 --allow 工具:账号,… 开一次协作。用户圈定队员能用的账号（终端里按编号
# 多选，附登录、套餐和额度；App 用 --allow）、同意一次（consent swarm，范围是圈定的账号和上限的摘要），领队照常起（run_account），多带 cca 的
# MCP 服务（Claude Code 的 --mcp-config、--allowedTools；Codex 的 -c mcp_servers.cca_swarm.*）；Antigravity 当不了领队；领队退出时记下协作
# 结束了。cca swarm list / stop / clean。队员是 MCP 服务起的（cca [codex|agy] @账号 -- …，带着 CCA_SWARM_WORKER）：这里查它们启动时多出来的
# （信任工作目录、Claude Code 的 StopFailure 钩子）；MCP 服务、队员的会话宿主、等结果、看改动在 tests/swarm.rs（unit 一节）。
# 账号：Claude 的 alice（领队）、kimi（第三方 API），ChatGPT 的 kimi（第三方 API）、dave，这一节加的 Gemini 的 alice（最后删掉）
SWR="$T/swr"; SWW="$T/swr-w1"; mkdir -p "$SWR" "$SWW"
run git -C "$SWR" init -q -b main && run git -C "$SWR" -c user.name=t -c user.email=t@example.com commit -q --allow-empty -m 起头
SWRP=$(cd "$SWR" && pwd -P); SWWP=$(cd "$SWW" && pwd -P)
swd() { ls -d "$H"/.cca/swarm/*/ 2>/dev/null | sed 's:/$::'; }   # 记着的协作的目录（一个一行）
swhooks() { local ev; for ev in SessionStart UserPromptSubmit PostToolUse; do printf "%s" "$1" | grep -qF " swarm-hook $2 $ev; exec env " || return 1; done; }   # 启动参数 $1 里有看板的三个钩子（$2 是「编号 成员 工具」）
run CCA_TTY="$(ans alice@example.com '' 1)" cca agy add >/dev/null 2>&1
run CCA_TTY="$(ans good-ag1)" cca agy @alice --version >/dev/null 2>&1
AGD=$(ls -d "$H"/.cca/agy/accounts/alice-example-com-* 2>/dev/null); AG="$AGD/gemini"
out=$(run cca help 2>&1)
ok "cca help 有「协作」一节：cca swarm 的参数、领队和队员、list / stop / clean" 'printf "%s" "$out" | grep -q "^协作（几个账号一起做一件事）" && printf "%s" "$out" | grep -qF "cca swarm [@领队] [--allow 工具:账号,…] [--max N]" && printf "%s" "$out" | grep -qF "cca swarm list [--json] | stop <协作> [队员] | clean <协作>"'
# 不开的：都不起领队、不记协作
: > claude.log
o1=$(run cca agy swarm @alice --allow claude:alice 2>&1); r1=$?
o2=$(runev cca swarm @alice 2>&1); r2=$?; e2=$(evq 'e["ev"] == "fail" and "要圈定队员能用的账号" in e["message"]' && echo y)
o3=$(runev cca swarm --allow codex:dave 2>&1); r3=$?
o4=$(run CCA_TTY="$(ans)" cca swarm @alice --allow codex:dave --max 9 2>&1); r4=$?
o5=$(run CCA_TTY="$(ans)" cca swarm @alice --allow claude:alice 2>&1); r5=$?
o6=$(run CCA_TTY="$(ans)" cca swarm @alice --allow gpt:dave 2>&1); r6=$?
ok "cca swarm 不开的：Antigravity 当领队（说用 Claude Code 或 Codex）、App 里没说圈哪些账号（fail 事件）、没说领队、上限不在 1 到 8、圈了领队自己的账号、不认识的工具；都不起领队、不记协作" '[ $r1 -eq 1 ] && printf "%s" "$o1" | grep -q "Antigravity 当不了领队" && [ $r2 -eq 1 ] && printf "%s" "$o2" | grep -qF "要圈定队员能用的账号：--allow 工具:账号" && [ "$e2" = y ] && [ $r3 -eq 1 ] && printf "%s" "$o3" | grep -q "要说领队用哪个账号" && [ $r4 -eq 1 ] && printf "%s" "$o4" | grep -q "队员最多几个要在 1 到 8 之间" && [ $r5 -eq 1 ] && printf "%s" "$o5" | grep -q "领队自己的账号不能当队员" && [ $r6 -eq 1 ] && printf "%s" "$o6" | grep -q "没有 gpt 这种工具" && [ ! -s claude.log ] && [ -z "$(swd)" ]'
# 在终端里开：没给 --allow 时按编号圈（三种工具的账号，领队自己的不列；不是编号、没有的编号再问），说清能用哪几个，问一次同意（默认同意）。
# 假的领队（claude_swarm）照 --mcp-config 里的命令起协作的 MCP 服务：往看板上贴两条（一条几行）、问一次判别器
: > claude.log
printf '%s\n' '{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}' \
	'{"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "swarm_post", "arguments": {"text": "大家先别动 Cargo.lock"}}}' \
	'{"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "swarm_post", "arguments": {"text": "接口：\n- parse() -> Result\n- 错误放进 src/error.rs"}}}' \
	'{"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "swarm_route", "arguments": {"task": "把 README 翻译成英文"}}}' > "$T/claude_swarm"
out=$(cd "$SWR" && run COLUMNS=160 CCA_TTY="$(ans x 9 '3 4' y)" cca swarm @alice -- --version 2>&1); rc=$?
swa=$(lastline ARGS); SD=$(swd); SID=$(basename "$SD"); SID8=${SID:0:8}; rm -f "$T/claude_swarm"
ok "在终端里开协作：没给 --allow 时列出三种工具的账号（第三方 API 账号注明，领队自己的不列）按编号圈，不是编号、没有的编号再问；说清领队、上限、能用哪几个账号，问一次同意" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "队员能用哪几个账号" && printf "%s" "$out" | grep -qE "^ +1\. Claude：kimi +第三方 API" && printf "%s" "$out" | grep -qE "^ +2\. ChatGPT：kimi +第三方 API" && printf "%s" "$out" | grep -qE "^ +3\. ChatGPT：dave" && printf "%s" "$out" | grep -qE "^ +4\. Gemini：alice@example.com" && ! printf "%s" "$out" | grep -q "Claude：alice" && printf "%s" "$out" | grep -q "「x」不是编号" && printf "%s" "$out" | grep -q "没有编号 9" && printf "%s" "$out" | grep -q "（Claude Code），队员最多 4 个，能用：" && printf "%s" "$out" | grep -qE "^ +ChatGPT dave" && printf "%s" "$out" | grep -qE "^ +Gemini alice@example.com$" && printf "%s" "$out" | grep -q "让领队用这几个账号开队员吗"'
ok "领队照常起（经它自己的出口、配置目录），多带 cca 的 MCP 服务：--mcp-config（内联的 JSON：sh 起 swarm-mcp 编号 封记，CCA_HOME，alwaysLoad）和免确认的 --allowedTools=mcp__cca_swarm__*，用户的参数在最后" 'printf "%s" "$swa" | grep -qF -- "--mcp-config={\"mcpServers\": {\"cca_swarm\": {\"type\": \"stdio\", \"command\": \"/bin/sh\", \"args\": [\"-c\", " && printf "%s" "$swa" | grep -qF " swarm-mcp $SID " && printf "%s" "$swa" | grep -qF "\"env\": {\"CCA_HOME\": \"$H/.cca\"}, \"alwaysLoad\": true}}}" && printf "%s" "$swa" | grep -qE " --allowedTools=mcp__cca_swarm__\* --version$"'
ok "领队的 --settings 带着看板的三个钩子（SessionStart 给快照，UserPromptSubmit、PostToolUse 给新的；辅助程序直接起 swarm-hook 编号 lead claude 事件，不在了退回 cca _swarm-hook），和 cca 别的钩子并在一起" 'swhooks "$swa" "$SID lead claude" && printf "%s" "$swa" | grep -qF " _swarm-hook $SID lead claude PostToolUse\"" && printf "%s" "$swa" | grep -qF "\"PostToolUse\": [{\"hooks\": [{\"type\": \"command\", \"command\": "'
ok "协作记在 ~/.cca/swarm/<编号>/swarm.json（目录 700、文件 600）：领队、仓库、圈定的账号、上限、起会话要的环境（别的不记）；领队退出时记下结束了，没有队员时什么都不说" '[ "$(printf "%s\n" "$SD" | grep -c .)" = 1 ] && [ "$(stat -f %Lp "$SD")" = 700 ] && [ "$(stat -f %Lp "$SD/swarm.json")" = 600 ] && jok "d[\"lead\"][\"tool\"] == \"claude\" and d[\"ended\"] is True and [a[\"tool\"] for a in d[\"allow\"]] == [\"codex\", \"agy\"] and d[\"max\"] == 4 and d[\"repo\"] == \"$SWRP\" and d[\"workers\"] == [] and \"HOME\" in d[\"env\"] and \"CCA_HELPER\" in d[\"env\"] and \"CCA_T\" not in d[\"env\"]" < "$SD/swarm.json" && ! printf "%s" "$out" | grep -q "队员都结束了"'
# 注入的 MCP 服务能起（照 --mcp-config 里的命令）：不是从领队下面起的，工具都不给用
swm=$(printf "%s" "${swa#*--mcp-config=}" | sed 's/ --allowedTools=.*//' | "$TESTBIN" val -f d=- -- 'd["mcpServers"]["cca_swarm"]["args"][1]')
swo=$(printf '%s\n' '{"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}' '{"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "swarm_accounts", "arguments": {}}}' | run /bin/sh -c "$swm" 2>&1)
ok "--mcp-config 里的命令起得来（辅助程序的 swarm-mcp）：握手说自己是 cca-swarm；不是从起领队的那个 cca 下面起的（冒充的），工具都不给用" 'printf "%s\n" "$swo" | head -n 1 | grep -qF "\"serverInfo\": {\"name\": \"cca-swarm\"" && printf "%s\n" "$swo" | sed -n 2p | grep -qF "\"isError\": true" && printf "%s\n" "$swo" | sed -n 2p | grep -q "不是这次协作的领队"'
# 看板（PROTOCOL 9.6）：领队经它的 MCP 服务贴的记在协作的看板上；cca swarm board 只读（人在四端只看、不贴）
swmo=$(cat "$T/claude_swarm.out" 2>/dev/null); rm -f "$T/claude_swarm.out"
sb=$(run cca swarm board "$SID8" 2>&1); sbj=$(run cca swarm board "$SID8" --json 2>/dev/null); sbe=$(run cca swarm board "$SID8" --entry 2 --json 2>/dev/null)
sbt=$(run cca swarm board "$SID8" --entry 2 2>&1); sb9=$(run cca swarm board "$SID8" --entry 9 2>&1); r9=$?; sbs=$(run cca swarm board "$SID8" --since 2 2>&1)
printf '%s' "$sbj" > "$GF/swarm_board.json"; printf '%s' "$sbe" > "$GF/swarm_board_entry.json"   # App 的契约测试（10h.app）解码它们
ok "领队经注入的 MCP 服务（领队的进程在它上面）用得了看板的工具：贴的两条是 #1、#2，判别器只给建议（不贴看板）" '[ "$(printf "%s\n" "$swmo" | grep -c .)" = 4 ] && ! printf "%s" "$swmo" | grep -qF "\"isError\": true" && printf "%s\n" "$swmo" | sed -n 4p | grep -qF "advice_only"'
ok "cca swarm board 协作：给人看的一条一行（几点几分、#编号、谁 → 给谁；几行的压成一行，说全文另存着）；--entry N 是那一条的全文，没有的编号说清楚；--since N 以后没有新的照实说" 'printf "%s" "$sb" | grep -qE "^[0-9]{2}:[0-9]{2}  #1 lead：大家先别动 Cargo.lock$" && printf "%s" "$sb" | grep -qE "^[0-9]{2}:[0-9]{2}  #2 lead：接口： ?- parse\(\) -> Result ?- 错误放进 src/error.rs（全文 swarm_board #2）$" && [ "$(printf "%s\n" "$sb" | grep -c .)" = 2 ] && [ "$sbt" = "$(printf "接口：\n- parse() -> Result\n- 错误放进 src/error.rs")" ] && [ $r9 -eq 1 ] && printf "%s" "$sb9" | grep -q "看板上没有 #9" && [ "$sbs" = "看板上 #2 以后没有新的" ]'
ok "cca swarm board --json 给 App（kind swarm_board、latest、entries 照先后）；--entry N --json 包着那一条和它的全文（kind swarm_board_entry）" 'printf "%s" "$sbj" | jok "d[\"kind\"] == \"swarm_board\" and d[\"id\"] == \"$SID\" and d[\"latest\"] == 2 and [e[\"n\"] for e in d[\"entries\"]] == [1, 2] and [e[\"by\"] for e in d[\"entries\"]] == [\"lead\", \"lead\"] and [e[\"full\"] for e in d[\"entries\"]] == [False, True] and d[\"entries\"][0][\"to\"] == \"\"" && printf "%s" "$sbe" | jok "d[\"kind\"] == \"swarm_board_entry\" and d[\"entry\"][\"n\"] == 2 and d[\"entry\"][\"full_text\"].startswith(\"接口：\n- parse()\")"'
# 判别器（只读，不贴看板）、偏好表（改的不用同意：result 事件 swarm_updated）
srh=$(run cca swarm route "把 README 翻译成英文" --swarm "$SID8" 2>&1); srj=$(run cca swarm route "修 parse() 的 bug" --kind code --swarm "$SID8" --json 2>/dev/null)
sbl=$(run cca swarm board "$SID8" --json 2>/dev/null | "$TESTBIN" val -f d=- -- 'd["latest"]' 2>/dev/null)
srs=$(run cca swarm route --show --json 2>/dev/null); printf '%s' "$srs" > "$GF/swarm_route.json"
o1=$(runev cca swarm route --set text codex:gpt-6.2-sol,claude:fable 2>&1); r1=$?; e1=$(evq 'e["ev"] == "result" and e["code"] == "swarm_updated" and "（text）先 Codex · " in e["message"]' && echo y)
srs2=$(run cca swarm route --show --json 2>/dev/null); o2=$(run cca swarm route --set poetry claude:fable 2>&1); r2=$?
o3=$(run cca swarm route --reset 2>&1); r3=$?; srs3=$(run cca swarm route --show --json 2>/dev/null)
ok "cca swarm route 活：照关键词归类（给人看的几行：归为哪一类、适不适合 Claude Code、圈定的账号排好的先后）；--kind 给类、--json 给 App（只是建议）；看板上什么都没贴" 'printf "%s" "$srh" | head -n 1 | grep -qF "归为「纯文字（写、改、翻译、总结、抽取）」（text） · 照关键词猜的" && printf "%s" "$srh" | grep -qE "^  1\. " && printf "%s" "$srj" | jok "d[\"kind\"] == \"code\" and d[\"kind_by\"] == \"lead\" and d[\"claude_code\"] == \"yes\" and d[\"advice_only\"] is True and d[\"judge\"] == \"builtin\" and sorted(c[\"tool\"] for c in d[\"candidates\"]) == [\"agy\", \"codex\"]" && [ "$sbl" = 2 ]'
ok "cca swarm route --show --json：六类、cca 默认的那一份（code 先 Claude Code 的 Fable、Opus，text 先 Antigravity 的 Gemini 4 Carbon）；--set 改一类（App 里是 result 事件 swarm_updated）、认不出的类不改、--reset 回到默认的" 'printf "%s" "$srs" | jok "d[\"kind\"] == \"swarm_route\" and d[\"custom\"] is False and [k[\"kind\"] for k in d[\"kinds\"]] == [\"code\", \"review\", \"text\", \"research\", \"vision\", \"reason\"] and [m[\"model\"] for m in d[\"kinds\"][0][\"models\"]] == [\"fable\", \"opus\"] and [m[\"model\"] for m in d[\"kinds\"][2][\"models\"]] == [\"gemini-4-carbon\"]" && [ $r1 -eq 0 ] && [ "$e1" = y ] && printf "%s" "$srs2" | jok "d[\"custom\"] is True and [m[\"tool\"] for m in d[\"kinds\"][2][\"models\"]] == [\"codex\", \"claude\"]" && [ $r2 -eq 1 ] && printf "%s" "$o2" | grep -q "没有 poetry 这一类" && [ $r3 -eq 0 ] && printf "%s" "$o3" | grep -q "回到 cca 默认的了" && printf "%s" "$srs3" | jok "d[\"custom\"] is False" && [ ! -e "$H/.cca/swarm-route.json" ]'
# App 里开（runev：不在终端里）：先回 consent 事件（范围是圈定的账号和上限的摘要），App 带着 CCA_GRANT 再来一次才起领队
: > claude.log
o1=$(cd "$SWR" && runev cca swarm @alice --allow codex:dave,agy:alice --max 2 -- --version 2>&1); r1=$?
swsc=$("$TESTBIN" val -l e="$T/ev.jsonl" -- '[x["scope"] for x in e if x["ev"] == "consent" and x["item"] == "swarm"][0]' 2>/dev/null)
e1=$(evq 'e["ev"] == "consent" and e["item"] == "swarm" and e["default"] == "yes" and "能用的账号：ChatGPT dave" in e["detail"] and "最多同时开 2 个" in e["detail"]' && echo y)
o2=$(cd "$SWR" && runev CCA_GRANT="swarm:$swsc" cca swarm @alice --allow agy:alice,codex:dave --max 2 -- --version 2>&1); r2=$?
ok "App 里开协作：先回 consent 事件（item swarm，范围是圈定的账号和上限的摘要，说明里列着能用的账号和上限），不起领队；带着 CCA_GRANT（圈的先后不同也是同一个范围）再来一次才起" '[ $r1 -eq 1 ] && [ "$e1" = y ] && printf "%s" "$swsc" | grep -Eqx "[0-9a-f]{16}" && [ "$(grep -c "^ARGS: " claude.log)" = 1 ] && [ $r2 -eq 3 ] && lastline ARGS | grep -qF -- "--allowedTools=mcp__cca_swarm__*" && [ "$(swd | grep -c .)" = 2 ]'
# Codex 当领队（交互的会话，像 0.175.0：认 -c hooks={…}，带上看板的钩子和它们的信任记录；codex_nosession：只记参数、不写会话）
: > codex.log; echo 0.175.0 > "$T/codex_version"; touch "$T/codex_nosession"; rm -f "$H/.cca/codex/probe.json"
out=$(cd "$SWR" && run CCA_TTY="$(ans y)" cca codex swarm @dave --allow claude:kimi --max 1 -- 修一下 parse 2>&1)
swc=$(lastline ARGS codex.log); CID=$(printf "%s" "$swc" | sed -n 's/.* swarm-mcp \([0-9a-f]\{16\}\) .*/\1/p')
swcp=$("$TESTBIN" val -f "j=$H/.cca/codex/probe.json" 'j["hooks"]' 2>/dev/null); rm -f "$T/codex_version" "$T/codex_nosession" "$H/.cca/codex/probe.json"
ok "Codex 当领队：一样问过同意后照常起，多带 cca 的 MCP 服务（-c mcp_servers.cca_swarm.*：sh 起 swarm-mcp、CCA_HOME、一次调用的时限比等队员最长的久、它的工具不用批准）" 'printf "%s" "$swc" | grep -qF -- "-c mcp_servers.cca_swarm.command=\"/bin/sh\" -c mcp_servers.cca_swarm.args=[\"-c\", " && printf "%s" "$swc" | grep -qF -- "-c mcp_servers.cca_swarm.env={CCA_HOME=\"$H/.cca\"} -c mcp_servers.cca_swarm.tool_timeout_sec=3700 -c mcp_servers.cca_swarm.default_tools_approval_mode=\"approve\"" && printf "%s" "$swc" | grep -q " swarm-mcp [0-9a-f]\{16\} [0-9a-f]\{16\}"'
ok "Codex 的领队：认 -c hooks 的版本（探测时带着它问 features list，探测结果里 hooks 是 true）带上看板的三个钩子和算好的信任记录（不弹「Hooks need review」），只管这一次、不写进 config.toml" '[ -n "$CID" ] && [ "$swcp" = True ] && printf "%s" "$swc" | grep -qF -- "-c hooks={SessionStart=[{hooks=[{type=\"command\",command=\"" && swhooks "$swc" "$CID lead codex" && printf "%s" "$swc" | grep -qF ",state={\"/<session-flags>/config.toml:post_tool_use:0:0\"={trusted_hash=\"sha256:" && ! grep -q "swarm-hook" "$H/.codex/config.toml" 2>/dev/null'
# 列出来、结束、清掉
sl=$(run COLUMNS=200 cca swarm list 2>&1); slj=$(run cca swarm list --json 2>/dev/null)
printf '%s' "$slj" > "$GF/swarm_list.json"   # App 的契约测试（10h.app）解码它（PROTOCOL 9.6）
ok "cca swarm list：记着的协作（编号、已结束、领队和它的程序、文件夹）；--json 给 App（swarms 一项一次协作）" 'printf "%s" "$sl" | grep -qE "^$SID  已结束  领队 .+ · Claude Code  $SWRP$" && printf "%s" "$sl" | grep -qE "^[0-9a-f]{16}  已结束  领队 .+ · Codex  $SWRP$" && printf "%s" "$slj" | jok "len(d[\"swarms\"]) == 3 and [s[\"active\"] for s in d[\"swarms\"]] == [False, False, False] and \"$SID\" in [s[\"id\"] for s in d[\"swarms\"]]"'
o1=$(runev cca swarm stop "$SID8" 2>&1); r1=$?; e1=$(evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"swarm_stop\" and e[\"scope\"] == \"$SID\" and e[\"default\"] == \"no\" and \"协作 ${SID8}（已结束；领队 \" in e[\"detail\"]" && echo y)
o2=$(run CCA_TTY="$(ans '')" cca swarm stop "$SID8" 2>&1); r2=$?
o3=$(runev CCA_GRANT="swarm_stop:$SID" cca swarm stop "$SID8" 2>&1); r3=$?; e3=$(evq 'e["ev"] == "result" and e["code"] == "swarm_updated"' && echo y)
o4=$(run cca swarm stop zzzz 2>&1); r4=$?
ok "cca swarm stop 协作：先问（默认不结束，App 里是 consent 事件 swarm_stop、范围是完整的编号）；同意了结束（result 事件 swarm_updated）；没有这个编号的说清楚" '[ $r1 -eq 1 ] && [ "$e1" = y ] && [ $r2 -eq 1 ] && printf "%s" "$o2" | grep -q "没有结束" && [ $r3 -eq 0 ] && [ "$e3" = y ] && [ $r4 -eq 1 ] && printf "%s" "$o4" | grep -q "没有编号以 zzzz 开头的协作"'
o1=$(runev cca swarm clean "$SID8" 2>&1); r1=$?; e1=$(evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"swarm_clean\" and e[\"scope\"] == \"$SID\" and e[\"default\"] == \"yes\"" && echo y)
o2=$(run CCA_TTY="$(ans y)" cca swarm clean "$SID8" 2>&1); r2=$?
ok "cca swarm clean 协作：先问（App 里是 consent 事件 swarm_clean）；没有队员的协作清掉记录" '[ $r1 -eq 1 ] && [ "$e1" = y ] && [ $r2 -eq 0 ] && printf "%s" "$o2" | grep -q "清好了：协作 $SID 的记录也删了" && [ ! -e "$SD" ] && [ "$(swd | grep -c .)" = 2 ]'
# 队员：MCP 服务起的 cca [codex|agy] @账号 -- …，带着 CCA_SWARM_WORKER=编号:名字[:sf]（在 worktree 里，无头的会话没人点「信任这个文件夹」）
run CCA_TTY="$(ans)" cca @kimi --version >/dev/null 2>&1; swl0=$(cfgv 'c.get("last")')   # 用户自己上次起的是 kimi
: > claude.log; : > agy.log
sw0=$(trust_ok "$AJ" "$SWWP" && echo y)
(cd "$SWW" && run CCA_REMOTE=1 CCA_SWARM_WORKER=0123456789abcdef:w1:sf CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1)
swa=$(lastline ARGS)
(cd "$SWW" && run CCA_REMOTE=1 CCA_SWARM_WORKER=0123456789abcdef:w1 CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1)
swa2=$(lastline ARGS)
# Antigravity 的队员像 MCP 服务起的那样（-- --mode accept-edits …）：干活的会话才带 --settings，--version 不算
(cd "$SWW" && run CCA_SWARM_WORKER=0123456789abcdef:w2 CCA_TTY="$(ans)" cca agy @alice -- --mode accept-edits >/dev/null 2>&1)
swg=$(lastline ARGS agy.log)
swl1=$(cfgv 'c.get("last")')
ok "队员不记上次用的（账号是领队点的，不是用户挑的）：Claude 上次用的还是用户自己起的 kimi，队员的 alice 不算" 'printf "%s" "$swl0" | grep -q kimi && [ "$swl1" = "$swl0" ]'
ok "Claude Code 的队员：工作目录先记上信任过（平常起会话不记）；认 StopFailure 的版本（CCA_SWARM_WORKER 最后是 :sf）多带这个钩子（额度用完时 Claude Code 发它、不发 Stop），不认的不带（不认识的事件会挡住启动）" '[ -z "$sw0" ] && trust_ok "$AJ" "$SWWP" && printf "%s" "$swa" | grep -qF "\"StopFailure\": [{\"hooks\": " && printf "%s" "$swa2" | grep -qF "\"Stop\": [{\"hooks\": " && ! printf "%s" "$swa2" | grep -q "StopFailure"'
ok "Antigravity 的队员：--settings 的 trustedWorkspaces 里加上工作目录（不然 agy 在 worktree 里先问信任不信任）；permissions.allow 里放行 worktree 里看板插件的 MCP 服务（accept-edits 下 MCP 工具也要确认）" 'printf "%s" "$swg" | grep -qF "\"trustedWorkspaces\": [\"$SWWP\"]" && printf "%s" "$swg" | grep -qF "\"mcp(cca-swarm_cca_swarm/*)\""'
ok "Claude Code 的队员：--settings 带着看板的三个钩子（成员是它的名字），和 StopFailure 并在一起" 'swhooks "$swa" "0123456789abcdef w1 claude" && swhooks "$swa2" "0123456789abcdef w1 claude"'
# 收尾：删掉加的 Gemini 账号、agy.json 和协作的记录；Claude 上次用的换回 alice（这一节以前是它）
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1
run CCA_TTY="$(ans y)" cca agy rm alice >/dev/null 2>&1
rm -rf "$AGJ" "$H/.cca/agy" "$H/.cca/swarm" "$SWR" "$SWW"; "$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c.pop("agy", None)'
run cca ls >/dev/null 2>&1

fi
if sect 10f5 after 10f.end; then
# 10f5. 并行评审（docs/dev/review.md）：cca reviewer 选好由哪个 ChatGPT / Gemini 账号评审，启动时加了 --review 的交互的 Claude Code 会话带上 cca 的 mod
# （--plugin-dir）和这台机器上的接收进程（CCA_REVIEW_SOCK），每做完一轮由它经 cca codex|agy @账号 -- app-server|acp 请那个账号看。这里查真的 cca 起的两头：会话多带的
# 参数和环境、评审的那个进程的限制（命令在沙箱里，只写得了项目的副本和它的 TMPDIR；加不上就不启动）。假的 claude 扮演 mod（$T/review_post 里一行一个请求，收到的回话记进 claude.log），假的
# Codex、agy 照记录里写的说（tests/tool/fake/reviewer.rs，收到的记在 review.log）。接收进程自己的行为在 tests/review.rs（unit 一节）。
# 账号：Claude 的 alice（被评审的），ChatGPT 的 dave，这一节加的 Gemini 的 alice（最后删掉，同 10f4）。
# 评审的那个进程只带白名单里的环境（没有沙箱的 CCA_T 这些）：review-open 的 CCA_SELF 换成 $T/rvself，它补上 run 的那一份再运行 cca；$T/rv_broken 在时
# 它的辅助程序换成 $T/rvbroken：算启动参数（限制在里面）那一步没跑成
{ echo '#!/bin/bash'; run /bin/bash -c 'export -p' | grep -Ev ' (OLDPWD|PWD|SHLVL|_)(=|$)'; echo '[ ! -f "$CCA_T/rv_broken" ] || export CCA_HELPER="$CCA_T/rvbroken"'; echo 'echo "TMPDIR=${TMPDIR-unset}" >> "$CCA_T/rvself.log"'; echo 'exec cca "$@"'; } > "$T/rvself"
printf '#!/bin/bash\n[ "$1" != review-open ] || export CCA_SELF="%s"\nexec "%s" "$@"\n' "$T/rvself" "${HELPERWRAP:-$HELPER_BIN}" > "$T/rvhelper"
printf '#!/bin/bash\n[ "$1" != launch-args ] || exit 134\nexec "%s" "$@"\n' "${HELPERWRAP:-$HELPER_BIN}" > "$T/rvbroken"
chmod 755 "$T/rvself" "$T/rvhelper" "$T/rvbroken"
rvf=--review
rv() {   # rv 说的话 [环境…]：起一个 alice 的会话（带着 $rvf：--review，空的是没要评审），做完一轮（用户说了这句话），等评审的结果。cca 说的在 $rvo、
	# 退出码 $rvrc；评审的结果在 $rvn（一行 JSON，没有评审是空的）；$rva 是 claude 的参数，$rvs 是接收进程的 socket
	local say="$1"; shift
	: > claude.log; : > codex.log; : > agy.log; rm -f review.log claude-validate.log
	printf '%s\n' '{"v":1,"op":"hello"}' "{\"v\":1,\"op\":\"turn\",\"rows\":[{\"u\":\"1\",\"r\":\"user\",\"t\":\"$say\"},{\"u\":\"2\",\"r\":\"assistant\",\"t\":\"做完了\"}]}" next > "$T/review_post"
	rvo=$(run CCA_HELPER="$T/rvhelper" "$@" CCA_TTY="$(ans)" cca @alice $rvf 2>&1); rvrc=$?
	rva=$(lastline ARGS); rvn=$(sed -n 's/^next 200 //p' claude.log); rvs=$(sed -n 's/^REVIEW: \(.*\) CCA_REVIEWER=unset$/\1/p' claude.log)
}
rv_gone() { local i; for i in $(seq 1 150); do [ "$(ls -A "$H/.cca/review" 2>/dev/null)" = checked.json ] && [ ! -e "$rvs" ] && return 0; sleep 0.1; done; return 1; }   # 接收进程收场了（说明最后删）：这个会话的一点都不剩
out=$(run cca help 2>&1); o1=$(run cca reviewer 2>&1); rvl=$(cfgv 'c["codex"].get("last")')
o2=$(runev cca reviewer codex:dave 2>&1); r2=$?; e2=$(evq 'e["ev"] == "result" and e["code"] == "reviewer" and "由 ChatGPT（dave@example.com）评审" in e["message"] and "启动时打开了的会话才评审（终端里是 cca --review）" in e["message"] and "发给 OpenAI" in e["message"]' && echo y)
rvj=$(run cca reviewer --json 2>/dev/null); rvid=$(basename "$(ls -d "$H"/.cca/codex/accounts/dave-example-com-*)")
o3=$(runev cca reviewer claude:alice 2>&1); r3=$?; e3=$(evq 'e["ev"] == "fail" and "用法：cca reviewer codex[:账号]" in e["message"]' && echo y)
o4=$(run cca reviewer codex:nobody 2>&1); r4=$?
ok "cca reviewer：不写是看现在的（还没选）；codex:账号 选它（说清楚用什么模型、启动时怎么打开、对话会发给谁，result 事件 reviewer），存进 config.json 的 reviewer（工具:账号目录名）；--json 给 App；同一种工具的（Claude Code 的会话不请 Claude）、没有的账号不改" 'printf "%s" "$out" | grep -qF "cca [codex|agy] reviewer [claude|codex|agy[:账号]] [--model 模型] [--effort 强度] [--fast on|off]" && printf "%s" "$o1" | grep -qx "Claude Code 的会话由谁评审：还没选" && [ $r2 -eq 0 ] && [ "$e2" = y ] && cfgok "c[\"reviewer\"] == \"codex:$rvid\" and \"reviewer_knobs\" not in c" && printf "%s" "$rvj" | jok "d[\"kind\"] == \"reviewer\" and has(d[\"reviewer\"], {\"tool\": \"codex\", \"id\": \"$rvid\", \"key\": \"dave@example.com\", \"name\": \"dave@example.com\", \"model\": \"gpt-6.3-astra\", \"effort\": \"xhigh\", \"fast\": True}) and d[\"sessions\"] == []" && [ $r3 -eq 1 ] && [ "$e3" = y ] && [ $r4 -ne 0 ] && [ -n "$o4" ]'
o1=$(runev cca reviewer --effort high --fast off 2>&1); r1=$?; e1=$(evq 'e["ev"] == "result" and e["code"] == "reviewer" and "评审改用 gpt-6.3-astra · high" in e["message"]' && echo y); k1=$(cfgv 'c.get("reviewer_knobs")'); o2=$(run cca reviewer log 2>&1)
o3=$(runev cca reviewer --effort ultra 2>&1); r3=$?; e3=$(evq 'e["ev"] == "fail" and "没有这个思考强度：ultra" in e["message"]' && echo y); run cca reviewer --effort default --fast default >/dev/null 2>&1; r4=$?
ok "cca reviewer --model / --effort / --fast：改评审用的模型、思考强度、快速模式（config.json 的 reviewer_knobs，只记改过的，default 换回默认的）；不认得的不改、说为什么；cca reviewer log 看评审过的会话" '[ $r1 -eq 0 ] && [ "$e1" = y ] && printf "%s" "$o2" | grep -qF "没有评审过的会话" && [ $r3 -eq 1 ] && [ "$e3" = y ] && [ $r4 -eq 0 ] && printf "%s" "$k1" | grep -q "high" && cfgok "\"reviewer_knobs\" not in c"'
# Codex 来评审：像 0.172 以后那样认权限配置（codex_perm）；共享的 config.toml 里有一个 MCP 服务
touch "$T/codex_perm"; rm -f "$H/.cca/codex/probe.json"; cp "$H/.codex/config.toml" "$T/rv-config.bak"; printf '\n[mcp_servers.docs]\ncommand = "docs-mcp"\n' >> "$H/.codex/config.toml"
run CCA_TTY="$(ans)" cca codex @kimi --version >/dev/null 2>&1
rv '改 a.txt SAY{a.txt:1 写错了}'; rvp=$(pwd -P)
rvc=$(grep '^ARGS: .* app-server$' codex.log | tail -n 1); rve=$(grep -A1 '^ARGS: .* app-server$' codex.log | grep '^ENV: ' | tail -n 1); rvv=$(cat claude-validate.log 2>/dev/null)
rvtmp=$(printf '%s\n' "$rvc" | sed -n 's/.*"\([^"]*\.tmp\)\/work" = "write".*/\1/p')
rv_gone; rvg=$?
ok "启动时加了 --review：交互的 Claude Code 会话带着 cca 的 mod（--plugin-dir 是 ~/.cca/review 里这个会话自己的一份，启动前在临时的家目录里核对过）和接收进程的 socket；做完一轮请 ChatGPT 的账号看，它的意见交回会话" '[ $rvrc -eq 3 ] && ! printf "%s" "$rva" | grep -q -- "--review" && printf "%s" "$rva" | grep -qE -- "--plugin-dir=$H/\.cca/review/[0-9a-f]{8}\.mod( |$)" && printf "%s" "$rvs" | grep -qE "/[0-9a-f]{8}\.sock$" && [ "$(printf "%s\n" "$rvv" | grep -c "^VALIDATE $H/.cca/review/[0-9a-f]*\.mod HOME=$H/.cca/review/\.check-[0-9]* CCA_T=unset ")" = 1 ] && grep "^ev 200 " claude.log | tail -n 1 | grep -qF "评审中（ChatGPT · dave@example.com）…" && printf "%s" "$rvn" | jok "d[\"busy\"] is False and [x[\"kind\"] for x in d[\"items\"]] == [\"finding\"] and d[\"items\"][0][\"text\"] == \"- 写错了\" and \"a.txt:1 写错了\" in d[\"items\"][0][\"claude\"]"'
ok "评审的 Codex 照平时那样经 cca 启动（它自己的出口、配置目录），命令在沙箱里：在内置的 :read-only 上只放行项目的副本和它的 TMPDIR（都在 ~/.cca 之外、只给自己的文件夹里，收场删掉；TMPDIR 是 bash 到最后启动它时才换上的，前面那一路 cca、辅助程序用原来的），副本的 .git 照样不许写，~/.cca 里的登录凭证和评审自己的目录都是 deny；MCP 服务关掉，副本当成没信任的，网页只查存好的，不弹通知、不记输入历史" '[[ "$rvc" == "ARGS: --no-daemon --disable system_proxy_fallback "* ]] && printf "%s" "$rve" | grep -qF "CODEX_HOME=$H/.cca/codex/accounts/$rvid/codex " && printf "%s" "$rve" | grep -qF "HTTPS_PROXY=http://192.0.2.10:7903 " && printf "%s" "$rvtmp" | grep -qE "/cca-review-[0-9a-f]{8}(-u[0-9]+)?/[0-9a-f]{8}\.tmp$" && [[ "$rvtmp" != "$H/.cca/"* ]] && [ ! -e "$rvtmp" ] && [[ "$rvc" == *" -c permissions.cca.extends=\":read-only\" -c permissions.cca.filesystem={"*"\"$H/.cca/secrets/**\" = \"deny\""*"\"$H/.cca/review/**\" = \"deny\""*"\"$rvtmp/work\" = \"write\", \"$rvtmp/t\" = \"write\", \"$rvtmp/work/.git\" = \"read\"}"*" -c default_permissions=\"cca\" "* ]] && [[ "$rvc" == *" -c mcp_servers={"*"\"docs\"={enabled=false}"* ]] && [[ "$rvc" == *" -c projects={"*"\"$rvtmp/work\"={trust_level=\"untrusted\"}"* ]] && [[ "$rvc" == *" -c notify=[] "* ]] && [[ "$rvc" == *" -c web_search=\"cached\" "* ]] && [[ "$rvc" == *" -c history.persistence=\"none\" "* ]] && ! printf "%s" "$rvc" | grep -q "_remote-hook" && printf "%s" "$rve" | grep -qF " TMPDIR=$rvtmp/t " && [ -s "$T/rvself.log" ] && ! grep -q "cca-review-" "$T/rvself.log"'
ok "会话结束：评审的对话收进 Codex 的归档（不留在 codex resume 的列表里），接收进程收场、这个会话的文件都删掉；Codex 上次用的账号不变（这个账号不是用户这次挑的）" '[ $rvg -eq 0 ] && "$TESTBIN" check -l "l=$T/review.log" "[x[\"op\"] for x in l] == [\"open\", \"turn\", \"archive\"] and l[0][\"params\"][\"approvalPolicy\"] == \"never\" and l[1][\"thread\"] == l[2][\"thread\"] and \"改 a.txt\" in l[1][\"text\"]" && cfgok "c[\"codex\"][\"last\"] == \"kimi\""'
# 限制加不上：旧版的 Codex（不认权限配置）、配置里已经有一份叫 cca 的、辅助程序没跑成（一样限制都没打印出来）
rm -f "$T/codex_perm" "$H/.cca/codex/probe.json"; rv '再改一下'; rvn1=$rvn; n1=$(grep -c ' app-server$' codex.log); rv_gone
touch "$T/codex_perm"; rm -f "$H/.cca/codex/probe.json"; printf '\n[permissions.cca]\nextends = ":read-only"\n' >> "$H/.codex/config.toml"; rv '再改一下'; rvn2=$rvn; n2=$(grep -c ' app-server$' codex.log); rv_gone
mv "$T/rv-config.bak" "$H/.codex/config.toml"; touch "$T/rv_broken"; rv '再改一下'; rvn3=$rvn; n3=$(grep -c ' app-server$' codex.log); rv_gone
rm -f "$T/rv_broken" "$T/codex_perm" "$H/.cca/codex/probe.json"
ok "限制加不上（旧版的 Codex、用户自己有一份叫 cca 的权限配置、辅助程序没跑成）：不启动它，会话里说为什么没评成，会话照常" '[ $n1 -eq 0 ] && [ $n2 -eq 0 ] && [ $n3 -eq 0 ] && printf "%s" "$rvn3" | jok "d[\"items\"] == [] and d[\"say\"].endswith(\"没能加上评审的限制\")" && [ $rvrc -eq 3 ] && printf "%s" "$rvn1" | jok "d[\"items\"] == [] and d[\"say\"].startswith(\"评审没成（ChatGPT · dave@example.com）：这一版 Codex 不支持权限配置\")" && printf "%s" "$rvn2" | jok "d[\"items\"] == [] and \"已经有一份叫 cca 的权限配置\" in d[\"say\"]"'
# Antigravity 来评审：acp 不认 --settings，限制写在这个会话自己的数据目录里（--gemini_dir）
run CCA_TTY="$(ans alice@example.com '' 1)" cca agy add >/dev/null 2>&1
run CCA_TTY="$(ans good-ag1)" cca agy @alice --version >/dev/null 2>&1; o2=$(grep '^ENV: ' agy.log | tail -n 1)
touch "$T/agy_acp"; o1=$(run cca reviewer agy 2>&1); rv '改 b.txt ASK SAY{b.txt:2 漏了}'; rvc=$(grep '^ARGS: .* acp --sandbox$' agy.log | tail -n 1); rve=$(grep -A1 '^ARGS: .* acp --sandbox$' agy.log | grep '^ENV: ' | tail -n 1)
rv_gone; rvg=$?; rm -f "$T/agy_acp"
ok "请 Gemini 的账号评审：经 cca agy 启动 agy acp --sandbox，数据目录换成这个会话自己的（~/.cca/review/<编号>.agy，权限写在里面）；对话开在一个空的文件夹里，用默认的模型，它问能不能写文件时不许、叫它接着来；意见一样交回会话，结束后都删掉" 'printf "%s" "$o1" | grep -qF "发给 Google" && [ $rvrc -eq 3 ] && printf "%s" "$rvc" | grep -qE -- " --gemini_dir=$H/\.cca/review/[0-9a-f]{8}\.agy acp --sandbox$" && printf "%s" "$rvn" | jok "[x[\"text\"] for x in d[\"items\"]] == [\"- 漏了\"] and \"b.txt:2 漏了\" in d[\"items\"][0][\"claude\"] and d[\"items\"][0][\"title\"].startswith(\"评审（Gemini · alice@example.com）\")" && "$TESTBIN" check -l "l=$T/review.log" "[x[\"op\"] for x in l] == [\"open\", \"model\", \"turn\", \"permission\", \"turn\"] and l[0][\"params\"][\"cwd\"].endswith(\".cwd\") and l[1][\"id\"] == \"gemini-4-neon-xhigh\" and l[3][\"answer\"][\"optionId\"] == \"no\"" && [ $rvg -eq 0 ]'
ok "评审的 agy 到模型窗口的八成才自己压缩对话（默认的上限有的型号很低，压缩在一轮中间，给它看的记录就没了），TMPDIR 是副本旁边的 t；平时的会话照 agy 自己的" '[[ "$rve" == *" AGY_CLI_AUTO_COMPACT_OVERRIDE=80% "* ]] && [[ "$o2" == *" AGY_CLI_AUTO_COMPACT_OVERRIDE=unset "* ]] && printf "%s" "$rve" | grep -qE " TMPDIR=[^ ]*/cca-review-[0-9a-f]{8}(-u[0-9]+)?/[0-9a-f]{8}\.tmp/t " && ! printf "%s" "$o2" | grep -q "cca-review-" && ! grep -q "cca-review-" "$T/rvself.log"'
# 带了 --review 也评审不了的（说一句，会话照常）：不是交互的会话、加载不了 mod 的 Claude Code。没带的：选好了由谁评审也不评，别的会话里留下的环境不带进去
o1=$(run CCA_HELPER="$T/rvhelper" CCA_TTY="$(ans)" cca @alice --review --version 2>&1); a1=$(lastline ARGS)
touch "$T/claude_nomod"; rm -f "$H/.cca/review/checked.json"; rv '甲'; o2=$rvo; r2=$rvrc; a2=$rva; rm -f "$T/claude_nomod" "$H/.cca/review/checked.json"   # 核对的结果照程序文件记着：换回认 mod 的，重新核对
rvf=; rv '乙' CCA_REVIEW_SOCK=/elsewhere.sock CCA_REVIEW_JOB=/elsewhere.job; o4=$rvo; a4=$rva; r4=$rvrc; s4=$rvs$rvn; g4=$(grep -c "^REVIEW: " claude.log)
ok "选好了由谁评审，启动时没带 --review 的会话也不评审：不带 mod，别的会话的 CCA_REVIEW_SOCK、CCA_REVIEW_JOB 也不带进去，什么都不说" 'cfgok "c[\"reviewer\"].startswith(\"agy:\")" && ! printf "%s" "$a4" | grep -q -- "--plugin-dir" && [ $r4 -eq 3 ] && [ -z "$s4" ] && [ "$g4" = 0 ] && ! printf "%s" "$o4" | grep -q "评审"'
# --review 写在哪都认（@账号 的前面、后面，codex 的前面，cca swarm 的领队），不交给工具；-- 后面的是给工具的，原样交。Codex 的会话是启动参数里的两个钩子
#（codex_version、codex_nosession 同 10f4）；协作的领队在当前文件夹里开，记的那一份最后删掉
rm -f "$T/review_post"; : > claude.log; : > codex.log
run CCA_HELPER="$T/rvhelper" CCA_TTY="$(ans)" cca --review @alice -- --review >/dev/null 2>&1; a5=$(lastline ARGS); g5=$(grep -c "^REVIEW: " claude.log)
run CCA_HELPER="$T/rvhelper" CCA_TTY="$(ans y)" cca swarm @alice --review --allow codex:dave -- 你好 >/dev/null 2>&1; a6=$(lastline ARGS); g6=$(grep -c "^REVIEW: " claude.log)
echo 0.175.0 > "$T/codex_version"; touch "$T/codex_nosession"; rm -f "$H/.cca/codex/probe.json"; run cca codex reviewer claude:alice >/dev/null 2>&1
run CCA_TTY="$(ans)" cca codex @dave >/dev/null 2>&1; c0=$(lastline ARGS codex.log)
run CCA_TTY="$(ans)" cca --review codex @dave >/dev/null 2>&1; c1=$(lastline ARGS codex.log)
run CCA_TTY="$(ans)" cca codex @dave --review -- --review >/dev/null 2>&1; c2=$(lastline ARGS codex.log)
rvh() { printf '%s' "$1" | grep -qF "review-hook codex UserPromptSubmit" && printf '%s' "$1" | grep -qF "review-hook codex Stop"; }   # 参数里有评审的两个钩子
ok "--review 写在 @账号 的前面、后面都认，协作的领队也能带；不交给 Claude Code，-- 后面的那一个原样交" '[ "$g5" = 1 ] && printf "%s" "$a5" | grep -qE -- "--plugin-dir=[^ ]+\.mod .*--review$" && [ "$(printf "%s" "$a5" | grep -o -- "--review" | grep -c .)" = 1 ] && [ "$g6" = 2 ] && printf "%s" "$a6" | grep -qF -- "--plugin-dir=" && printf "%s" "$a6" | grep -qF -- "--allowedTools=mcp__cca_swarm__*" && ! printf "%s" "$a6" | grep -q -- "--review"'
ok "Codex 的会话一样：带了 --review（写在 codex 前面也认）的启动参数里才有评审的两个钩子，没带的没有" '[ -n "$c0" ] && ! printf "%s" "$c0" | grep -q "review-hook" && rvh "$c1" && ! printf "%s" "$c1" | grep -q -- "--review" && rvh "$c2" && [[ "$c2" == *" --review" ]]'
run cca codex reviewer off >/dev/null 2>&1; rm -f "$T/codex_version" "$T/codex_nosession" "$H/.cca/codex/probe.json"
# 没选由谁评审：带 --review 的不启动，说怎么选（不等登录、检测出口以后）
o3=$(runev cca reviewer off 2>&1); r3=$?; e3=$(evq 'e["ev"] == "result" and e["code"] == "reviewer" and "不请评审了" in e["message"]' && echo y); : > claude.log; : > codex.log
o6=$(runev cca @alice --review 2>&1); r6=$?; e6=$(evq 'e["ev"] == "fail" and e["message"].startswith("还没选 Claude Code 的会话由谁评审：先运行 cca reviewer codex[:账号]")' && echo y)
o7=$(run CCA_TTY="$(ans)" cca codex @dave --review 2>&1); r7=$?; o8=$(run CCA_TTY="$(ans)" cca swarm @alice --review --allow codex:dave 2>&1); r8=$?
ok "没选由谁评审时（off 以后，result 事件 reviewer）带 --review 启动：不启动，说先用哪条命令选（App 里是 fail 事件）；Codex 的会话、协作的领队一样" '[ $r3 -eq 0 ] && [ "$e3" = y ] && cfgok "\"reviewer\" not in c and \"reviewer_codex\" not in c" && [ $r6 -eq 1 ] && [ "$e6" = y ] && [ $r7 -eq 1 ] && printf "%s" "$o7" | grep -qF "还没选 Codex 的会话由谁评审：先运行 cca codex reviewer claude[:账号]" && [ $r8 -eq 1 ] && printf "%s" "$o8" | grep -qF "还没选 Claude Code 的会话由谁评审" && [ ! -s claude.log ] && ! grep -q "^ARGS: .*notify" codex.log'
# 带着 CCA_REVIEWER 的是评审的那个进程（agent.rs 起的；工具的环境里 child_env 去掉了它，别的会话漏不进来）：找不到它干活的副本就是加不上限制，
# 不启动（Claude Code 也能当评审以后，三种工具一样）
rv '丙' CCA_REVIEWER=0a1b2c3d; o5=$rvo; r5=$rvrc; n5=$(grep -c "^ARGS: " claude.log)
ok "带了 --review 也评审不了的会话照常启动，说一句为什么没有：--version 这类不是交互的、不支持 mod 的 Claude Code；带着 CCA_REVIEWER（评审的那个进程才有）、找不到它干活的副本的不启动，说为什么" '! printf "%s" "$a1$a2" | grep -qE -- "--plugin-dir|--review" && printf "%s" "$o1" | grep -q "这个会话没有并行评审：它不是交互的会话" && [ $r2 -eq 3 ] && printf "%s" "$o2" | grep -q "这个会话没有并行评审：这一版 Claude Code 不支持 mod" && [ $r5 -eq 1 ] && [ "$n5" = 0 ] && printf "%s" "$o5" | grep -qF "没有给它干活的文件夹"'
# 收尾：同 10f4
run CCA_TTY="$(ans y)" cca agy rm alice >/dev/null 2>&1
rm -rf "$AGJ" "$H/.cca/agy" "$H/.cca/review" "$H/.cca/swarm" "$T/rvself" "$T/rvself.log" "$T/rvhelper" "$T/rvbroken" "$T/review_post" "$T/review.log" "$T/review_talks" "$T/claude-validate.log"
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c.pop("agy", None); c["codex"]["last"] = "'"$rvl"'"'
run cca ls >/dev/null 2>&1

fi
if sect 10g after 10f.end; then
# 10g. 图形界面（cca App）的接口（macos/PROTOCOL.md）：只读的 cca _gui hello / state / live（JSON；不写文件、不经过自动更新），
#      事件文件和带范围的同意（CCA_EVENTS / CCA_GRANT），出口检测结果（health.json、check --json），usage --json 的新字段。
#      输出存进 $GF，10h.app 交给 App 的契约测试解码（macos/test.sh；没有 swiftc 时跳过并说明）
AD=$(ls -d "$H"/.cca/accounts/alice-example-com-*)
s0=$(snap)
out=$(gj hello); printf '%s' "$out" > "$GF/hello.json"
ok "_gui hello：接口版本 1、cca 的版本、开发模式、装好了、Codex 已启用、找到了 claude 和 codex、还没装 App" 'printf "%s" "$out" | jok "d[\"kind\"] == \"hello\" and d[\"api\"] == 1 and d[\"cca_version\"] == \"$VER\" and d[\"dev_mode\"] is True and d[\"installed\"] is True and d[\"tools\"][\"codex\"][\"enabled\"] is True and d[\"tools\"][\"claude\"][\"bin\"] and d[\"tools\"][\"codex\"][\"bin\"] and d[\"gui\"][\"app_version\"] is None"'
out=$(gj state); rc=$?; printf '%s' "$out" > "$GF/state.json"
ok "_gui state：Claude、Codex 的账号和账号表一样（顺序也一样），端口和 config.json 一样，账号目录名是 cca 算的" '[ $rc -eq 0 ] && jok "[a[\"key\"] for a in d[\"tools\"][0][\"accounts\"]] == list(tab(\"accounts.json\")) and [a[\"key\"] for a in d[\"tools\"][1][\"accounts\"]] == list(tab(\"codex.json\")) and all(a[\"port\"] == cfg[\"ports\"].get(a[\"key\"]) for a in d[\"tools\"][0][\"accounts\"]) and all(a[\"port\"] == cfg[\"codex\"][\"ports\"].get(a[\"key\"]) for a in d[\"tools\"][1][\"accounts\"]) and acct(0, \"alice@example.com\")[\"id\"] == \"${AD##*/}\"" < "$GF/state.json"'
ok "_gui state：alice 登录着、套餐 Max、有上次的用量（缓存），槽位 1；Codex 的 dave 在槽位 3；路由器已同步" 'jok "(lambda a, x: a[\"login\"] == \"logged_in\" and a[\"plan\"] == \"Max\" and a[\"slot\"] == 1 and a[\"group\"] == \"CCA-1\" and a[\"usage\"][\"source\"] == \"cache\" and a[\"usage\"][\"five_hour\"][\"utilization\"] >= 0 and isinstance(a[\"usage\"][\"five_hour\"][\"resets_epoch\"], float) and a[\"badge\"][\"label\"] == \"A\" and has(a[\"app\"], {\"running\": False, \"pid\": None}) and x[\"login\"] == \"logged_in\" and x[\"slot\"] == 3)(acct(0, \"alice@example.com\"), acct(1, \"dave@example.com\")) and d[\"routing\"][\"sync\"] == \"ok\" and d[\"routing\"][\"slots\"][2][\"tool\"] == \"codex\" and d[\"routing\"][\"pool_size\"] % 8 == 0" < "$GF/state.json"'
ok "_gui hello 没有 hub 了（3.5.3 去掉了自己的同步服务器），说有 Team（team 是 1）、所有账号的浏览器能一起备份和同步（browser_sync 是 1）、备份和同步分开（browser_sync_now 是 1）；_gui state：共享关着、不在 Team 里时 config.hubs 是空的，账号都不经服务器同步（hub 是 null，没有「设备」）" 'jok "\"hub\" not in d and d[\"team\"] == 1 and d[\"team_config\"] == 1 and d[\"team_upgrade\"] == 1 and d[\"browser_sync\"] == 1 and d[\"browser_sync_now\"] == 1" < "$GF/hello.json" && jok "d[\"config\"][\"hubs\"] == [] and all(a[\"hub\"] is None and not a[\"can\"][\"devices\"] for t in d[\"tools\"] for a in t[\"accounts\"])" < "$GF/state.json"'
ok "_gui hello 有账号风控（risk 是 1）；_gui state 的 config.risk：哪种工具的账号查，默认只有 Claude，启动前默认不查（value 是现在的，default 是默认的）" 'jok "d[\"risk\"] == 1" < "$GF/hello.json" && jok "has(d[\"config\"][\"risk\"], {\"claude\": {\"value\": True, \"default\": True}, \"codex\": {\"value\": False, \"default\": False}, \"agy\": {\"value\": False, \"default\": False}, \"intercept\": {\"value\": False, \"default\": False}})" < "$GF/state.json"'
ok "_gui hello：公开版（edition 是 public），能在 App 里换成私有版（edition_switch 是 1）；_gui state：还没有私有仓库的 GitHub 令牌（config.private_token 只有记下的，不带令牌）" 'jok "d[\"edition\"] == \"public\" and d[\"edition_switch\"] == 1" < "$GF/hello.json" && jok "d[\"config\"][\"private_token\"] == {\"saved\": False, \"hint\": None, \"saved_epoch\": None, \"bad\": False}" < "$GF/state.json"'
ok "_gui hello：远程会话里能定评审的意见交不交（remote_review 是 1）、三种工具的会话各选评审（reviewers 是 1）、启动时打开了的会话才评审（review_launch 是 1）；_gui state：config.reviewers 三种工具各一项，config.reviewer 和其中 Claude Code 的那一项一样（旧版的 App 只认它）" 'jok "d[\"remote_review\"] == 1 and d[\"reviewers\"] == 1 and d[\"review_launch\"] == 1" < "$GF/hello.json" && jok "sorted(d[\"config\"][\"reviewers\"]) == [\"agy\", \"claude\", \"codex\"] and d[\"config\"][\"reviewer\"] == d[\"config\"][\"reviewers\"][\"claude\"]" < "$GF/state.json"'
ok "_gui state：不联网、不写文件（~/.cca 里一个文件都没变），也不经过自动更新" '[ "$(snap)" = "$s0" ] && ! grep -q "GH " gh.log 2>/dev/null'
fi
if sect 10g.helper after 10g; then
# 辅助程序（cca-core）在哪：仓库里的 cca 用 cli/target/release 里编出来的；发布的 cca 把它接在文件后面（cca-core pack），第一次用时解到
# 这个用户的临时目录（TMPDIR 在 /var/folders 下时 cca 把缓存放在它里面）的 cca-helper 里，文件名是它的 SHA-256。
# 缓存目录单独建一个（HC，退出时删），不碰真的。CCA_HELPER（TIMING、release.sh 跑回归时带着）只对仓库里的 cca 管用，发布的不认
HC=$(mktemp -d "$(getconf DARWIN_USER_TEMP_DIR)cca-test-helper.XXXXXX"); HC=$(cd "$HC" && pwd -P); HCL=${HC#/private}
hrun() { run CCA_HELPER= TMPDIR="$HCL/" "$@"; }   # hrun 命令…：缓存目录是 $HC，不指定辅助程序
HSUM=$(shasum -a 256 "$HELPER_BIN" | cut -d' ' -f1)
mkdir -p "$T/hc/dev"; cp "$CCA" "$T/hc/dev/cca"; : > "$T/hc/dev/.git"
out=$(hrun "$T/hc/dev/cca" version 2>&1); rc=$?
ok "辅助程序：仓库里的 cca（没接辅助程序）还没编出来时说清楚怎么编，不往下走" '[ $rc -eq 1 ] && [ "$out" = "cca: 这一份 cca 是仓库里的源码，没带辅助程序：先编出来（cd $T/hc/dev/cli && cargo build --release）" ]'
out=$(run CCA_HELPER="$HELPER_BIN" "$T/hc/dev/cca" version 2>&1); rc=$?
ok "辅助程序：仓库里的 cca 认 CCA_HELPER（指定用哪一份，测试用）" '[ $rc -eq 0 ] && [ "$out" = "$VER" ]'
run "$HELPER_BIN" pack "$CCA" "$T/hc/cca" --only "$HOST_TARGET=$HELPER_BIN" >/dev/null
ok "辅助程序：接上以后（cca-core pack）还是一个语法正确的 bash 文件，校验值写在 HELPER_SUMS 里" 'bash -n "$T/hc/cca" && grep -qx "HELPER_SUMS=\"$HOST_TARGET=$HSUM\"" "$T/hc/cca" && [ "$(tail -n 1 "$T/hc/cca")" = CCA-HELPER-END ]'
out=$(hrun "$T/hc/cca" version 2>&1); rc=$?
ok "辅助程序：发布的 cca 第一次运行时解到缓存目录的 cca-helper 里（文件名是 SHA-256，校验过，只有自己能读写执行）" '[ $rc -eq 0 ] && [ "$out" = "$VER" ] && [ "$(ls "$HC/cca-helper")" = "$HSUM" ] && [ "$(stat -f %Lp "$HC/cca-helper/$HSUM")" = 700 ] && [ "$(stat -f %Lp "$HC/cca-helper")" = 700 ] && [ "$(shasum -a 256 "$HC/cca-helper/$HSUM" | cut -d" " -f1)" = "$HSUM" ]'
out=$(run CCA_HELPER=/nonexistent/cca-core TMPDIR="$HCL/" "$T/hc/cca" _gui hello 2>&1); rc=$?
ok "辅助程序：发布的 cca 不认 CCA_HELPER（环境变量不能让它去运行别的程序），照旧用自己解出来的那一份" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"kind\"] == \"hello\" and d[\"cca_version\"] == \"$VER\""'
i1=$(stat -f '%i %m' "$HC/cca-helper/$HSUM")
tr=$(hrun bash -x "$T/hc/cca" version 2>&1 >/dev/null)
ok "辅助程序：以后每次直接用解好的那一份，不再解，也不为它起任何进程" '[ "$(stat -f "%i %m" "$HC/cca-helper/$HSUM")" = "$i1" ] && ! printf "%s" "$tr" | grep -qE "^\++ (sed|base64|gunzip|shasum|mkdir|chmod|find|mv) "'
rm -rf "$HC/cca-helper"; mkdir -m 700 "$HC/cca-helper"
for n in aaaa1 aaaa2.4242 bbbb1; do echo x > "$HC/cca-helper/$n"; done
touch -t "$(date -v-32d +%Y%m%d%H%M)" "$HC/cca-helper/aaaa1"; touch -t "$(date -v-90d +%Y%m%d%H%M)" "$HC/cca-helper/aaaa2.4242"; touch -t "$(date -v-28d +%Y%m%d%H%M)" "$HC/cca-helper/bbbb1"
hrun "$T/hc/cca" version >/dev/null 2>&1
ok "辅助程序：解新的一份时顺手删掉 30 天前解出来的（旧版本的、没解完的临时文件），30 天内的留着" '[ "$(ls "$HC/cca-helper" | LC_ALL=C sort | tr "\n" " ")" = "$(printf "%s\n" "$HSUM" bbbb1 | LC_ALL=C sort | tr "\n" " ")" ]'
rm -rf "$HC/cca-helper"
head -c $(( $(wc -c < "$T/hc/cca") - 20000 )) "$T/hc/cca" > "$T/hc/cut"; chmod 755 "$T/hc/cut"
out=$(hrun "$T/hc/cut" version 2>&1); rc=$?
sed "s/^HELPER_SUMS=\"$HOST_TARGET=$HSUM\"$/HELPER_SUMS=\"$HOST_TARGET=${HSUM%????}0000\"/" "$T/hc/cca" > "$T/hc/bad"; chmod 755 "$T/hc/bad"
out2=$(hrun "$T/hc/bad" version 2>&1); rc2=$?
ok "辅助程序：文件不完整（下载到一半）、校验值对不上时不用，说清楚，缓存目录里不留东西" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -q "解不出辅助程序" && [ $rc2 -eq 1 ] && printf "%s" "$out2" | grep -q "解不出辅助程序" && [ -z "$(ls "$HC/cca-helper")" ]'
rm -rf "$HC/cca-helper"; mkdir "$HC/elsewhere"; ln -s "$HC/elsewhere" "$HC/cca-helper"
out=$(hrun "$T/hc/cca" version 2>&1); rc=$?
ok "辅助程序：缓存目录是个链接时不用它" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -q "缓存目录 $HCL/cca-helper 用不了" && [ -z "$(ls "$HC/elsewhere")" ]'
rm -f "$HC/cca-helper"
mkdir -p "$T/hc/oddcpu"; printf '#!/bin/sh\n[ "$1" = -m ] && { echo riscv64; exit 0; }\nexec /usr/bin/uname "$@"\n' > "$T/hc/oddcpu/uname"; chmod +x "$T/hc/oddcpu/uname"
out=$(hrun HOSTTYPE=riscv64 PATH="$T/hc/oddcpu:$T/bin:/usr/bin:/bin:/usr/sbin:/sbin" "$T/hc/cca" version 2>&1); rc=$?
out2=$(hrun OSTYPE=linux-gnu "$T/hc/cca" version 2>&1); rc2=$?   # bash 认环境里的 HOSTTYPE、OSTYPE，这里借它模拟；这一份只接了这台 Mac 的
out3=$(hrun HOSTTYPE=armv7l "$T/hc/cca" version 2>&1)   # 32 位的 bash 跑在 64 位的系统上：HOSTTYPE 认不出来时问 uname -m
ok "辅助程序：没有这种机器用的（别的芯片；这一份没接 Linux 的）时说清楚；bash 的 HOSTTYPE 认不出来时照 uname -m" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -q "没有这种机器用的辅助程序（riscv64 " && [ $rc2 -eq 1 ] && printf "%s" "$out2" | grep -q "没有这种机器用的辅助程序" && [ "$out3" = "$VER" ]'
rm -rf "$HC/cca-helper"
mkdir -p "$T/hc/nogz"; for n in bash sed base64 shasum getconf mkdir chmod mv rm find cat locale grep dirname basename readlink; do ln -sf "$(PATH=/usr/bin:/bin command -v "$n")" "$T/hc/nogz/$n"; done
out=$(hrun PATH="$T/hc/nogz" /bin/bash "$T/hc/cca" version 2>&1); rc=$?
ok "辅助程序：解的时候缺命令（gunzip）说缺什么" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -q "缺少命令 gunzip（解出辅助程序要用）"'
# PATH 里排在前面的是 GNU 的 base64（Homebrew 的 coreutils：不认 -D）、别的 shasum：macOS 上解的时候用系统自带的那两个
mkdir -p "$T/hc/gnu"; printf '#!/bin/sh\necho "base64: invalid option -- D" >&2\nexit 1\n' > "$T/hc/gnu/base64"; printf '#!/bin/sh\nexit 1\n' > "$T/hc/gnu/shasum"; chmod +x "$T/hc/gnu/base64" "$T/hc/gnu/shasum"
out=$(hrun PATH="$T/hc/gnu:$T/bin:/usr/bin:/bin:/usr/sbin:/sbin" "$T/hc/cca" version 2>&1); rc=$?
ok "辅助程序：PATH 里排在前面的 base64 不认 -D（GNU 的）也解得出来：用系统自带的" '[ $rc -eq 0 ] && [ "$out" = "$VER" ] && [ -x "$HC/cca-helper/$HSUM" ]'
# 解好的那一份中途没了：py 自己再解一次。把发布的 cca 里找辅助程序的那一段和 py 取出来单独跑（就像一个开了很久的会话收尾时那样）：
# ① 系统清了临时目录；② 这一份 cca 已经被新版本换掉了（新版本的辅助程序是另一份），上一个版本在 update/cca.prev；③ 哪里都没有了
printf '#!/bin/sh\n[ "$1" = sh-re-escape ] && echo "$2"\n' > "$T/hc/other-helper"; chmod +x "$T/hc/other-helper"
run "$HELPER_BIN" pack "$CCA" "$T/hc/newer" --only "$HOST_TARGET=$T/hc/other-helper" >/dev/null
mkdir -p "$T/hc/heal/home/.cca/update"; cp "$T/hc/cca" "$T/hc/heal/cca"; cp "$T/hc/cca" "$T/hc/heal/home/.cca/update/cca.prev"
cat > "$T/hc/heal.sh" <<'S'
SELF="$1"; CCA_HOME="$2"; UPDATE_REPO=x; TOOL=claude; TOOL_BIN=""; CACHE_DIR="${TMPDIR%/}"; HELPER=""
eval "$(sed -n '/^HELPER_SUMS=/,/^helper_find || exit 1$/p' "$SELF")"
eval "$(grep '^py() ' "$SELF")"
py sh-re-escape one || exit 11
rm -f "$HELPER"; py sh-re-escape two || exit 12
rm -f "$HELPER"; cp "$3" "$SELF.tmp" && mv -f "$SELF.tmp" "$SELF"; py sh-re-escape three || exit 13
[ -x "$HELPER" ] || exit 14
rm -f "$HELPER" "$CCA_HOME/update/cca.prev"; py sh-re-escape four 2>/dev/null; echo "rc=$?"
S
rm -rf "$HC/cca-helper"
out=$(hrun /bin/bash "$T/hc/heal.sh" "$T/hc/heal/cca" "$T/hc/heal/home/.cca" "$T/hc/newer" 2>&1); rc=$?
ok "辅助程序：解好的那一份中途没了（系统清了临时目录）自己再解；这一份 cca 已经被新版本换掉时从 update/cca.prev 里解；都没有了才失败（127）" '[ $rc -eq 0 ] && [ "$out" = "$(printf "%s\n" one two three rc=127)" ]'
rm -rf "$HC/cca-helper"
( hrun "$T/hc/cca" version > "$T/hc/p1" 2>&1 & hrun "$T/hc/cca" version > "$T/hc/p2" 2>&1 & wait )
ok "辅助程序：两个 cca 同时第一次运行，都成功，只留下一份" '[ "$(cat "$T/hc/p1")" = "$VER" ] && [ "$(cat "$T/hc/p2")" = "$VER" ] && [ "$(ls "$HC/cca-helper")" = "$HSUM" ]'
rm -rf "$HC" "$T/hc"; HC=""
fi
if sect 10g.state after 10g; then
edit_table 'j["ports"].pop("alice@example.com")' "$H/.cca/config.json"
out=$(gj state)
ok "_gui state 只在内存里对账：config.json 里少了的端口照样算出来（7901），文件不改；下一次真正运行 cca 时才写回去" 'printf "%s" "$out" | jok "acct(0, \"alice@example.com\")[\"port\"] == 7901" && cfgok "\"alice@example.com\" not in c[\"ports\"]" && run cca ls >/dev/null 2>&1 && cfgok "c[\"ports\"][\"alice@example.com\"] == 7901"'
mv "$H/.cca/codex.json" "$T/codex.gui"
out=$(gj state); printf '%s' "$out" > "$GF/state_nocodex.json"; out2=$(gj hello)
ok "_gui state / hello：没有 codex.json 时 Codex 算没启用，也不会把它建出来" 'printf "%s" "$out" | jok "d[\"tools\"][1][\"enabled\"] is False and d[\"tools\"][1][\"accounts\"] == []" && printf "%s" "$out2" | jok "d[\"tools\"][\"codex\"][\"enabled\"] is False" && [ ! -e "$H/.cca/codex.json" ]'
mv "$T/codex.gui" "$H/.cca/codex.json"
edit_table 'j["kimi2"] = {"base_url": "https://api.example.com/anthropic", "model": "m1", "node": "", "key": "sk-GUI-SECRET-1234", "id": "kimi2"}'
out=$(gj state)
ok "_gui state：第三方 API 账号只给接口的域名和模型，绝不带 key；没有 App、网页版、用量、邮箱助手；有折合金额（can.cost：经第一个 Team 同步，这里不在 Team 里）；设备统计不同步（can.devices）" '! printf "%s" "$out" | grep -q sk-GUI-SECRET && printf "%s" "$out" | jok "(lambda a: a[\"kind\"] == \"api\" and a[\"login\"] == \"api\" and a[\"api\"] == {\"host\": \"api.example.com\", \"model\": \"m1\"} and a[\"port\"] is None and a[\"usage\"] is None and has(a[\"can\"], {\"app\": False, \"web\": False, \"billing\": False, \"limit_resets\": False, \"usage\": False, \"check\": True, \"cli\": True, \"policy_lock\": False, \"devices\": False, \"api_key\": True, \"fingerprint\": True, \"mail\": False, \"mail_code\": False, \"cost\": True, \"custom_proxy\": True, \"exit_tz\": False}) and a[\"can_why\"][\"app\"] == \"api_account\" and a[\"mail\"] is None and has(a[\"api_key\"], {\"saved\": True, \"hint\": \"\", \"source\": \"table\", \"shared\": False, \"saved_epoch\": None, \"from_device\": None, \"sync_error\": None}))(acct(0, \"kimi2\"))"'
ok "_gui state：能不能打开账单页，条件和网页版一样（入口的显示由 cca 说了算）" 'printf "%s" "$out" | jok "all(a[\"can\"][\"billing\"] == a[\"can\"][\"web\"] for t in d[\"tools\"] for a in t[\"accounts\"])"'
ok "_gui state：用量页入口只给 Claude 账号，其余条件和网页版一样" 'printf "%s" "$out" | jok "all(a[\"can\"][\"limit_resets\"] == (i == 0 and a[\"can\"][\"web\"]) for i, t in enumerate(d[\"tools\"]) for a in t[\"accounts\"])"'
# 账号页的「邮箱」一节（PROTOCOL 4.11）：配了默认 Gmail（直接写 config.json，不用连 Gmail），state 只读 config.json、不碰钥匙串
edit_table 'j["mail"] = {"user": "team-login@example.com"}' "$H/.cca/config.json"
nfp=$(grep -c "find-generic-password" "$T/security.log" 2>/dev/null || echo 0)
stm=$(gj state)
ok "_gui state：官方账号 can.mail、account.mail 说走默认 / 单独配 / 没配置（只读 config.json，不碰钥匙串），gives 照账号的工具（Claude 的是 link，同一个进程里列的 Codex 账号是 code）；Codex 账号的是 can.mail_code（can.mail 还是只给 Claude 的：3.8.0 的 App 只看它）；第三方 API 账号没有" 'printf "%s" "$stm" | jok "(lambda a: a[\"can\"][\"mail\"] is True and a[\"can\"][\"mail_code\"] is False and has(a[\"mail\"], {\"configured\": True, \"user\": \"team-login@example.com\", \"source\": \"default\", \"auto\": True, \"forwarder\": None, \"team_forwarders\": None, \"team_gmail\": None, \"gives\": \"link\"}))(acct(0, \"alice@example.com\")) and acct(0, \"kimi2\")[\"can\"][\"mail\"] is False and acct(0, \"kimi2\")[\"can\"][\"mail_code\"] is False and acct(0, \"kimi2\")[\"mail\"] is None and (lambda x: x[\"can\"][\"mail\"] is False and x[\"can\"][\"mail_code\"] is True and x[\"mail\"][\"gives\"] == \"code\" and x[\"mail\"][\"source\"] == \"default\" and x[\"mail\"][\"user\"] == \"team-login@example.com\")(acct(1, \"dave@example.com\"))" && [ "$(grep -c "find-generic-password" "$T/security.log" 2>/dev/null || echo 0)" = "$nfp" ]'
edit_table 'j.pop("mail", None)' "$H/.cca/config.json"
mv "$T/bin/claude" "$T/claude.off"
out=$(run PATH="$T/bin:$H/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin" cca _gui state </dev/null 2>/dev/null)
mv "$T/claude.off" "$T/bin/claude"
ok "_gui state：没装 claude 命令时不能在终端里打开（第三方 API 账号也一样）" 'printf "%s" "$out" | jok "all(a[\"can\"][\"cli\"] is False and a[\"can_why\"][\"cli\"] == \"tool_missing\" for a in d[\"tools\"][0][\"accounts\"])"'
edit_table 'j.pop("kimi2")'; run cca ls >/dev/null 2>&1
# API key 的掩码（PROTOCOL 2.2）：存的时候算好记在 config.json 里，_gui state 照它说，不读钥匙串；短于 24 个字符的 key 没有掩码；
# 第三方 API 账号换了服务商（域名和存的时候不一样）算没存
K1=sk-proj-GUItest0123456789abcdEFGH
run CCA_TTY="$(ans "$K1")" cca key alice >/dev/null 2>&1
edit_table 'j["kimi3"] = {"base_url": "https://api.example.com/anthropic", "model": "m1", "node": "", "key": "sk-GUI-SECRET-0123456789wxyz", "id": "kimi3"}'
n_find=$(grep -c "find-generic-password" security.log); out=$(gj state); printf '%s' "$out" > "$GF/state_api_keys.json"
ok "_gui state 的 api_key：官方账号记的 key 只给掩码（sk-proj-…EFGH），账号表里写的 key 也只给掩码（sk-GUI-…wxyz），没存的是空的；不读钥匙串" '! printf "%s" "$out" | grep -qF "$K1" && ! printf "%s" "$out" | grep -q sk-GUI-SECRET && [ "$(grep -c "find-generic-password" security.log)" = "$n_find" ] && printf "%s" "$out" | jok "(lambda k: has(k, {\"saved\": True, \"hint\": \"sk-proj-…EFGH\", \"source\": \"keychain\", \"shared\": False, \"from_device\": None, \"sync_error\": None}) and k[\"saved_epoch\"] > 1.7e9)(acct(0, \"alice@example.com\")[\"api_key\"]) and has(acct(0, \"kimi3\")[\"api_key\"], {\"saved\": True, \"hint\": \"sk-GUI-…wxyz\", \"source\": \"table\", \"shared\": False, \"saved_epoch\": None, \"from_device\": None, \"sync_error\": None}) and has(acct(1, \"dave@example.com\")[\"api_key\"], {\"saved\": False, \"hint\": \"\", \"source\": \"\", \"shared\": False, \"saved_epoch\": None, \"from_device\": None, \"sync_error\": None}) and all(a[\"can\"][\"api_key\"] for t in d[\"tools\"] for a in t[\"accounts\"])"'
edit_table 'j.pop("kimi3")'; run CCA_GRANT="key_forget:${AD##*/}" cca key alice --forget >/dev/null 2>&1; run cca ls >/dev/null 2>&1
# 短的 key（kimi 的 sk-test-CCCC3333）没有掩码，也记着存的时候的域名：换了服务商同样算没存
edit_table 'j["kimi"]["base_url"] = j["kimi"]["base_url"].replace("//api.example.com", "//api9.example.com")'; out=$(gj state)
edit_table 'j["kimi"]["base_url"] = j["kimi"]["base_url"].replace("//api9.example.com", "//api.example.com")'; out2=$(gj state)
ok "_gui state 的 api_key：第三方 API 账号换了服务商（域名和存的时候不一样）算没存，短的 key（没有掩码）也一样；换回来又算存了" 'printf "%s" "$out" | jok "has(acct(0, \"kimi\")[\"api_key\"], {\"saved\": False, \"hint\": \"\", \"source\": \"\", \"shared\": False, \"saved_epoch\": None, \"from_device\": None, \"sync_error\": None})" && printf "%s" "$out2" | jok "has(acct(0, \"kimi\")[\"api_key\"], {\"saved\": True, \"hint\": \"\", \"source\": \"keychain\", \"shared\": False, \"saved_epoch\": None, \"from_device\": None, \"sync_error\": None})"'
cp "$AD/claude/.claude.json" "$T/alice.claude.json"; printf '{"oauthAccount": ' > "$AD/claude/.claude.json"
out=$(gj state); rc=$?; printf '%s' "$out" > "$GF/state_account_unreadable.json"
cp "$T/alice.claude.json" "$AD/claude/.claude.json"
ok "_gui state：某个账号的 .claude.json 坏了也照样输出：这个账号当作没登录，errors 里说是哪个文件" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "acct(0, \"alice@example.com\")[\"login\"] == \"logged_out\" and any(e[\"code\"] == \"account_unreadable\" and e[\"tool\"] == \"claude\" and \".claude.json\" in e[\"message\"] for e in d[\"errors\"])"'
# 实况：在家看路由器，在外面看本机内置代理
s1=$(snap); out=$(gj live); printf '%s' "$out" > "$GF/live_router.json"
ok "_gui live（在家）：看路由器（OpenClash 在运行，钩子、cron 都在），分到账号的槽位都是 ok，空槽位是 empty；只读" '[ "$(snap)" = "$s1" ] && printf "%s" "$out" | jok "d[\"route\"] == \"router\" and d[\"at_home\"] is True and d[\"router\"][\"backend\"] == \"OpenClash\" and d[\"router\"][\"running\"] is True and d[\"router\"][\"hook\"] is True and d[\"router\"][\"cron\"] is True and d[\"router\"][\"error\"] is None and all(s[\"state\"] == (\"ok\" if s[\"key\"] else \"empty\") for s in d[\"slots\"]) and d[\"slots\"][0][\"selected\"] == d[\"slots\"][0][\"expected\"] and d[\"slots\"][0][\"listening\"] is True"'
oth=US-D; [ "$(sel CCA-1)" = US-D ] && oth=US-B
printf %s "$oth" > "$R/sel/CCA-1"; unlisten 7903
out=$(gj live); printf '%s' "$out" > "$GF/live_router_drift.json"
ok "_gui live：仪表盘里被手动切走的槽位是 drift（选中的不是应选的），连不上的端口是 closed" 'printf "%s" "$out" | jok "d[\"slots\"][0][\"state\"] == \"drift\" and d[\"slots\"][0][\"selected\"] == \"$oth\" and d[\"slots\"][2][\"state\"] == \"closed\" and d[\"summary\"][\"drift\"] == 1 and d[\"summary\"][\"closed\"] == 1"'
echo 7903 >> "$R/listening"; run cca router sync >/dev/null 2>&1
ok "（还原）同步一次就纠正回来" '[ "$(sel CCA-1)" != "$oth" ]'
touch "$T/away"
out=$(run CCA_ROUTE=router cca _gui live </dev/null 2>/dev/null); printf '%s' "$out" > "$GF/live_unreachable.json"
out2=$(gj live); printf '%s' "$out2" > "$GF/live_local.json"
rm -f "$T/away"
ok "_gui live（在外面）：指定看路由器时说连不上（槽位 closed）；默认看本机出口（还没配置内置代理）" 'printf "%s" "$out" | jok "d[\"route\"] == \"router\" and d[\"at_home\"] is False and d[\"router\"][\"error\"][\"code\"] == \"unreachable\" and all(s[\"state\"] in (\"closed\", \"empty\") for s in d[\"slots\"])" && printf "%s" "$out2" | jok "d[\"route\"] == \"local\" and d[\"local\"][\"configured\"] is False"'
# 出口检测结果：启动、cca check 都记进账号目录的 health.json
run cca @alice --version >/dev/null 2>&1
ok "启动时记下出口检测结果（health.json，只给自己读）：来源 launch、结果 ok、出口 IP、泄露检测的状态" '[ "$(stat -f %Lp "$AD/health.json")" = 600 ] && jok "d[\"source\"] == \"launch\" and d[\"result\"] == \"ok\" and d[\"ip\"] == \"203.0.113.1\" and d[\"trust\"] == 97 and d[\"port\"] == 7901 and d[\"leak\"][\"dns\"] == \"ok\"" < "$AD/health.json"'
out=$(gj state)
ok "_gui state 里的 health：就是这次的结果，加上多久前、是不是旧了、换没换节点" 'printf "%s" "$out" | jok "(lambda h: h[\"result\"] == \"ok\" and h[\"age_seconds\"] < 120 and h[\"stale\"] is False and h[\"applies\"] is True)(acct(0, \"alice@example.com\")[\"health\"])"'
out=$(run cca check alice --json 2>/dev/null); rc=$?; printf '%s' "$out" > "$GF/check.json"
ok "cca check --json：stdout 只有 JSON（每个账号的检测结果），结果也记进 health.json（来源 check）" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"kind\"] == \"check\" and d[\"tool\"] == \"claude\" and d[\"route\"] == \"router\" and d[\"accounts\"][0][\"key\"] == \"alice@example.com\" and d[\"accounts\"][0][\"health\"][\"result\"] == \"ok\" and d[\"shared_exit_ips\"] == []" && grep -q "\"source\": \"check\"" "$AD/health.json"'
# 没拿到出口 IP：再试一次；两次都没成的说原因。经路由器的只有 curl 的退出码（35：连接被断开了），也记进 health.json 的 why，用量那一行也说
mkdir -p "$T/trace_fail"; echo 1 > "$T/trace_fail/7901"; : > curl.log
out=$(run cca check alice --json 2>/dev/null)
ok "出口检测头一次没成、第二次成了：照成了的算（result 是 ok，why 是 null）" '[ "$(grep -c "CURL via :7901 https://claude.ai/cdn-cgi/trace" curl.log)" = 2 ] && printf "%s" "$out" | jok "d[\"accounts\"][0][\"health\"][\"result\"] == \"ok\" and d[\"accounts\"][0][\"health\"][\"why\"] is None"'
echo 9 > "$T/trace_fail/7901"; : > curl.log
out=$(run cca check alice --json 2>"$T/check.err"); printf '%s' "$out" > "$GF/check_no_exit.json"
ok "出口检测两次都没成：只试两次，说出原因，后面不留一对空括号；health.json 里 result 是 no_exit，why 是原因" '[ "$(grep -c "CURL via :7901 https://claude.ai/cdn-cgi/trace" curl.log)" = 2 ] && grep -q "拿不到 claude.ai 看到的出口 IP：连接被断开了，多半是路由器连不上节点$" "$T/check.err" && printf "%s" "$out" | jok "has(d[\"accounts\"][0][\"health\"], {\"result\": \"no_exit\", \"why\": \"连接被断开了，多半是路由器连不上节点\", \"message\": \"拿不到 claude.ai 看到的出口 IP：连接被断开了，多半是路由器连不上节点\", \"note\": \"\"})"'
echo 9 > "$T/trace_fail/7901"
out=$(run cca usage alice --json 2>/dev/null)
ok "查用量以前看出口没成：不查，原因里带着为什么" 'printf "%s" "$out" | jok "d[\"accounts\"][0][\"error_code\"] == \"trace\" and d[\"accounts\"][0][\"error\"] == \"出口连不上 claude.ai：连接被断开了，多半是路由器连不上节点\""'
rm -rf "$T/trace_fail"; run cca check alice --json >/dev/null 2>&1
out=$(run cca check kimi alice --json 2>/dev/null); rc=$?; out1=$(run cca check kimi --json 2>/dev/null)
ok "cca check 可以写几个账号：只测写了的这几个（App 定时检测只测到期的）" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "[a[\"key\"] for a in d[\"accounts\"]] == [\"kimi\", \"alice@example.com\"]" && printf "%s" "$out1" | jok "[a[\"key\"] for a in d[\"accounts\"]] == [\"kimi\"]"'
out=$(run cca check 没有这个账号 --json 2>/dev/null); rc=$?
ok "cca check 写错账号：报错退出" '[ $rc -ne 0 ]'
# 调整账号表的顺序（cca reorder，图形界面拖动账号时用）：只改先后，端口池、摘要、启动器的颜色都按调整之前的顺序（base_order）
out=$(gj hello); ok "_gui hello：说明能写回账号表的顺序（旧版 cca 没有，App 就不写）" 'printf "%s" "$out" | jok "d[\"reorder\"] == 1"'
edit_table 'j["zed@example.com"] = "US-B"'; run cca router sync >/dev/null 2>&1
gj state > "$T/order0.json"
order_same() { jok "(lambda v: v(d) == v(json.load(open(\"$T/order0.json\"))) and d[\"routing\"][\"sync\"] == \"ok\")(lambda s: {(t[\"id\"], a[\"key\"]): (a[\"port\"], a[\"slot\"], a[\"badge\"]) for t in s[\"tools\"] for a in t[\"accounts\"]})"; }
keys_now='[a["key"] for a in d["tools"][0]["accounts"]]'
out=$(run cca reorder zed kimi 2>&1); rc=$?; st=$(gj state)
ok "cca reorder：按写的顺序排，没写到的账号接在后面，账号的内容不变，什么都不输出；_gui state 也是这个顺序" '[ $rc -eq 0 ] && [ -z "$out" ] && printf "%s" "$st" | jok "list(tab(\"accounts.json\")) == [\"zed@example.com\", \"kimi\", \"alice@example.com\"] and tab(\"accounts.json\")[\"zed@example.com\"] == \"US-B\" and $keys_now == list(tab(\"accounts.json\"))"'
ok "调整顺序不牵连别的：不用同步路由器（摘要不变），端口、槽位、头像的颜色都不变" 'printf "%s" "$st" | order_same'
n0=$(wc -l < ssh.log); out=$(run cca reorder 2>&1); rc=$?
ok "cca reorder 不写账号：说明用法" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "用法"'
out=$(run cca reorder 没有这个账号 2>&1); rc=$?; st=$(gj state)
ok "cca reorder 写错账号：报错，账号表不动" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "没有匹配的账号" && printf "%s" "$st" | jok "list(tab(\"accounts.json\"))[0] == \"zed@example.com\""'
run cca reorder alice zed kimi >/dev/null 2>&1; st=$(gj state)
ok "再调整一次：基准顺序还是第一次调整之前的，不用同步路由器" 'printf "%s" "$st" | order_same && [ "$(wc -l < ssh.log)" = "$n0" ]'
edit_table 'j.pop("zed@example.com")'; edit_table 'j.pop("order_base", None)' "$H/.cca/config.json"; run cca router sync >/dev/null 2>&1
fi
if sect 10g.ev after 10f.end; then
# 同意：出口纯净度偏低时问要不要照样启动；授权要带出口 IP，换了 IP 不算
printf '{"countryCode":"US","trust_score":30}' > "$T/risk/203.0.113.1.json"; : > open.log
out=$(run cca app alice 2>&1 </dev/null); rc_plain=$?
out_ev=$(runev cca app alice 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/events_consent.jsonl"
ok "图形界面：纯净度偏低时记一条 consent（low_purity，范围是出口 IP，默认不同意），照旧不启动；有没有事件文件，stderr 和退出码都一样" '[ $rc -ne 0 ] && [ $rc -eq $rc_plain ] && [ "$out" = "$out_ev" ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"low_purity\" and e[\"grant\"] == \"low_purity:203.0.113.1\" and e[\"default\"] == \"no\" and \"纯净度 30\" in e[\"detail\"]" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"low_purity\"" && ! grep -q "user-data-dir=$AD/desktop" open.log'
runev CCA_GRANT=low_purity:203.0.113.9 cca app alice >/dev/null 2>&1; rc=$?
ok "图形界面：同意的是别的出口 IP：不算" '[ $rc -ne 0 ] && ! grep -q "user-data-dir=$AD/desktop" open.log'
runev CCA_GRANT=low_purity:203.0.113.1 cca app alice >/dev/null 2>&1; rc=$?; cp "$T/ev.jsonl" "$GF/events_open.jsonl"
ok "图形界面：同意了这个出口 IP：照样打开 App，事件里有每一步和结果" '[ $rc -eq 0 ] && grep -q "user-data-dir=$AD/desktop" open.log && evq "e[\"ev\"] == \"step\" and e[\"code\"] == \"preflight\"" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"opened\" and e[\"node\"] and e[\"port\"] == 7901" && jok "d[\"result\"] == \"low_purity\"" < "$AD/health.json"'
rm -f "$T/risk/203.0.113.1.json"
: > open.log; rm -f "$T/clipboard"
runev cca billing alice >/dev/null 2>&1; rc=$?
ok "cca billing：用账号专属的浏览器和出口打开控制台的账单页，步骤和结果事件和网页版一样" '[ $rc -eq 0 ] && grep -F "https://platform.claude.com/settings/billing" open.log | grep -F -- "--user-data-dir=$AD/chrome" | grep -qF -- "--proxy-server=http://" && evq "e[\"ev\"] == \"step\" and e[\"code\"] == \"preflight\"" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"opened\" and e[\"port\"] == 7901 and \"控制台的账单页\" in e[\"message\"] and \"邮箱 alice@example.com 已经复制好\" in e[\"message\"]" && [ "$(cat "$T/clipboard")" = alice@example.com ]'
: > open.log; rm -f "$T/clipboard"
runev cca limit-resets alice >/dev/null 2>&1; rc=$?
ok "cca limit-resets：用账号专属的浏览器和出口打开 claude.ai 的用量页，步骤和结果事件和网页版一样" '[ $rc -eq 0 ] && grep -F "https://claude.ai/settings/usage" open.log | grep -F -- "--user-data-dir=$AD/chrome" | grep -qF -- "--proxy-server=http://" && evq "e[\"ev\"] == \"step\" and e[\"code\"] == \"preflight\"" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"opened\" and e[\"port\"] == 7901 and \"用量页\" in e[\"message\"] and \"已经复制好\" in e[\"message\"]" && [ "$(cat "$T/clipboard")" = alice@example.com ]'
# 失败的原因、要在终端里做的事
unlisten 7901; n_cli=$(grep -c '^ARGS:' claude.log)
out=$(run cca @alice --version 2>&1 </dev/null); rc_plain=$?
out_ev=$(runev cca @alice --version 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/events_fail.jsonl"
echo 7901 >> "$R/listening"
ok "图形界面：端口池缺失、未授权重载时 sync_failed 并且不启动；stderr 和退出码和不设事件文件时一样" '[ $rc -ne 0 ] && [ $rc -eq $rc_plain ] && [ "$out" = "$out_ev" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"sync_failed\"" && [ "$(grep -c "^ARGS:" claude.log)" = "$n_cli" ]'
edit_table 'j["测试(zed@example.com)"] = "US-B"'
out=$(runev cca @zed --version 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/events_terminal.jsonl"
ok "图形界面：还没登录的账号：terminal 事件给出在终端里登录的命令（argv 里是原样的键，给人看的命令加了引号，能直接复制进终端），fail 原因 not_logged_in" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"terminal\" and e[\"code\"] == \"login\" and e[\"argv\"] == [\"login\", \"测试(zed@example.com)\"] and e[\"display\"] == \"cca login '"'"'测试(zed@example.com)'"'"'\"" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"not_logged_in\""'
edit_table 'j.pop("测试(zed@example.com)")'; run cca router sync >/dev/null 2>&1
run cca @alice --version >/dev/null 2>&1 </dev/null   # 先跑一次：上一条删掉的账号，它的启动器在这次启动时才删（会多一行说明）
out=$(run cca @alice --version 2>&1 </dev/null); rc=$?
out2=$(run CCA_EVENTS=/nonexistent/dir/ev.jsonl cca @alice --version 2>&1 </dev/null); rc2=$?
ok "事件文件指向写不了的地方：命令照常，输出和不设事件文件时一样（bash 打不开文件的报错也不漏出来）" '[ $rc -eq 3 ] && [ $rc2 -eq 3 ] && [ "$out" = "$out2" ]'
run cca tz alice off >/dev/null 2>&1; runev CCA_LOCALTIME="$T/localtime.tpe" cca app alice >/dev/null 2>&1; rc=$?; cp "$T/ev.jsonl" "$GF/events_exit_mismatch.jsonl"; run cca tz alice on >/dev/null 2>&1
ok "打开 App 以前时区跟出口对不上：记一条 consent（exit_mismatch，默认不打开，同意的办法在 choices 里），没打开（给契约测试的那一份）" '[ $rc -eq 1 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"exit_mismatch\" and e[\"default\"] == \"no\" and len(e[\"choices\"]) == 3" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"exit_mismatch\""'
# Claude Code 记的套餐过时了（outdated_login_plan）：契约测试要解码不是 null 的（下面查用量时 alice 又回到 max）
canned alice@example.com 13 41 pro
out=$(run cca usage --json 2>/dev/null); printf '%s' "$out" > "$GF/usage_claude_outdated.json"
out2=$(gj state); printf '%s' "$out2" > "$GF/state_outdated_plan.json"
ok "usage --json / _gui state：Claude Code 记的套餐和账号资料对不上时 outdated_login_plan 是记下的那个（Pro）；Codex 的条目没有这个字段" 'printf "%s" "$out" | jok "uacct(\"alice@example.com\")[\"outdated_login_plan\"] == \"Pro\"" && printf "%s" "$out2" | jok "acct(0, \"alice@example.com\")[\"usage\"][\"outdated_login_plan\"] == \"Pro\" and all(\"outdated_login_plan\" not in (a[\"usage\"] or {}) for a in d[\"tools\"][1][\"accounts\"])"'
# usage --json 的新字段（alice 带着 Fable 的每周额度：契约测试要解码它占本周总额度的份额）
canned alice@example.com 13 41 max "{$fable, \"limits\": [{\"kind\": \"weekly_all\", \"scope\": null}, {\"kind\": \"weekly_scoped\", \"scope\": {\"model\": {\"id\": null, \"display_name\": \"Fable\"}}}]}"
out=$(run cca usage --json 2>/dev/null); printf '%s' "$out" > "$GF/usage_claude.json"
ok "usage --json：新字段 kind / generated_epoch / error_code / fetched_epoch / stale，窗口有 resets_epoch（Unix 秒）" 'printf "%s" "$out" | jok "d[\"kind\"] == \"usage\" and isinstance(d[\"generated_epoch\"], float) and (lambda a: a[\"source\"] == \"live\" and a[\"error_code\"] is None and a[\"stale\"] is False and isinstance(a[\"fetched_epoch\"], float) and isinstance(a[\"five_hour\"][\"resets_epoch\"], float) and a[\"five_hour\"][\"resets_epoch\"] > a[\"fetched_epoch\"])(uacct(\"alice@example.com\"))"'
cp "$AD/usage.json" "$T/usage.keep"
printf '{"subscription_type": "max", "rate_limits_available": true, "rate_limits": {"five_hour": null, "seven_day": null}}' > "$T/usage/alice@example.com.json"
out=$(run cca usage --json 2>/dev/null)
ok "usage：查到的数据里一个窗口都认不出时不算查到（nolimits），不把好好的缓存换掉" 'printf "%s" "$out" | jok "(lambda a: a[\"source\"] == \"cache\" and a[\"error_code\"] == \"nolimits\" and a[\"five_hour\"][\"utilization\"] == 13)(uacct(\"alice@example.com\"))" && cmp -s "$AD/usage.json" "$T/usage.keep"'
unlisten 7901
out=$(run cca usage --json 2>/dev/null)
echo 7901 >> "$R/listening"
ok "usage --json：端口不通时 error_code 是 port，error_detail 是端口" 'printf "%s" "$out" | jok "(lambda a: a[\"error_code\"] == \"port\" and a[\"error_detail\"] == \"7901\" and a[\"source\"] == \"cache\")(uacct(\"alice@example.com\"))"'
out=$(run cca codex usage --json 2>/dev/null); printf '%s' "$out" > "$GF/usage_codex.json"
ok "codex usage --json：同样的新字段（Codex 的重置时间本来就是 Unix 秒）" 'printf "%s" "$out" | jok "d[\"tool\"] == \"codex\" and all(\"error_code\" in a and \"stale\" in a for a in d[\"accounts\"])"'
# 重置额度（App 的「重置额度…」）：要同意（reset_credit:账号目录名，默认不同意），同意后带着授权重跑，stdout 是 kind=reset 的文档
ccanned dave@example.com 100 41 pro 1; nc=$(grep -c "RPC resetConsume" codex.log)
out=$(runev cca codex reset dave --json 2>/dev/null); rc=$?; cp "$T/ev.jsonl" "$GF/events_reset_consent.jsonl"
ok "图形界面：重置额度先记一条 consent（reset_credit，范围是账号目录名，默认不同意，说明里有还剩几次），stdout 什么都没有，不重置" '[ $rc -ne 0 ] && [ -z "$out" ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"reset_credit\" and e[\"grant\"] == \"reset_credit:${DD##*/}\" and e[\"default\"] == \"no\" and \"还剩 1 次\" in e[\"detail\"]" && [ "$(grep -c "RPC resetConsume" codex.log)" = "$nc" ]'
wb=$(gj state | "$TESTBIN" run -f d=- 'w=next(a for a in d["tools"][1]["accounts"] if a["key"] == "dave@example.com")["usage_weeks"]["weeks"][-1]; print(w["resets"], w["used_percent"])')
out=$(runev CCA_GRANT="reset_credit:${DD##*/}" cca codex reset dave --json 2>/dev/null); rc=$?; printf '%s' "$out" > "$GF/reset.json"
ok "图形界面：同意之后重置，stdout 是 kind=reset 的文档（结果、说明、重置后的用量）" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"kind\"] == \"reset\" and d[\"tool\"] == \"codex\" and d[\"key\"] == \"dave@example.com\" and d[\"outcome\"] == \"reset\" and \"已重置\" in d[\"message\"] and d[\"usage\"][\"five_hour\"][\"utilization\"] == 0 and d[\"usage\"][\"reset_credits\"][\"availableCount\"] == 0" && [ "$(grep -c "RPC resetConsume" codex.log)" = $((nc + 1)) ]'
ok "重置之后：每周用量里这一周记一次重置，用到的还是重置前的那么多（清零的不减掉）" 'gj state | jok "(lambda w: w[\"resets\"] == ${wb%% *} + 1 and w[\"used_percent\"] == ${wb#* } and w[\"current\"] is True)(acct(1, \"dave@example.com\")[\"usage_weeks\"][\"weeks\"][-1])"'
out=$(runev CCA_GRANT="reset_credit:${DD##*/}" cca codex reset dave --json 2>/dev/null); rc=$?
ok "图形界面：没有重置机会了：fail 事件的原因是 no_reset_credit，不再去重置" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"no_reset_credit\"" && [ "$(grep -c "RPC resetConsume" codex.log)" = $((nc + 1)) ]'
# 检查更新（App 的「检查更新…」）：cca update --check --json，按现在的版本挑（这里是开发模式下的测试版：正式版、测试版都看）
mkdir -p "$T/gh/v99.0.0"; printf x > "$T/gh/v99.0.0/cca"; printf 'cca 99.0.0：更新说明的第一行\n第二行\n' > "$T/gh/v99.0.0/notes"
out=$(run cca update --check --json 2>/dev/null </dev/null); rc=$?; printf '%s' "$out" > "$GF/update.json"
rm -rf "$T/gh" "$T/gh.log"   # 11b 的自动更新从空的假 GitHub 开始
ok "update --check --json：stdout 只有 JSON（kind=update：最新版本、有没有新的、更新说明、发布页），开发模式下也能查" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"kind\"] == \"update\" and d[\"cca_version\"] == \"$VER\" and d[\"latest\"] == \"99.0.0\" and d[\"available\"] is True and \"dev_mode\" not in d and d[\"source\"] == \"releases\" and d[\"notes\"].startswith(\"cca 99.0.0\") and d[\"url\"].endswith(\"/releases/tag/v99.0.0\")"'
ok "update --check：记下这次查到的（update/check.json，同一份文档，只有自己读得了：手机上这台电脑的一栏照它说有没有新版本，不再联网）" '"$TESTBIN" check -f "d=$H/.cca/update/check.json" "d[\"kind\"] == \"update\" and d[\"latest\"] == \"99.0.0\" and d[\"available\"] is True" && [ "$(stat -f %Lp "$H/.cca/update/check.json")" = 600 ]'
fi
if sect 10g.team after 10f.end; then
# 改别名（cca rename；App 的“改别名…”用它）：只换账号表里的键，账号目录、端口、“上次使用”、路由器的摘要都不变，启动器跟着改名
edit_table 'j["kimi9"] = {"base_url": "https://api.example.com/anthropic", "model": "m1", "node": "", "id": "kimi9"}'; run cca ls >/dev/null 2>&1 </dev/null
sb=$(gj state | "$TESTBIN" val -f d=- 'd["routing"]["sync"]')
out=$(runev cca rename alice@example.com 主号 2>/dev/null); rc=$?
ok "rename：alice 改名为「主号」：stdout 是新键、在表里的位置不变，端口还是 7901，账号目录没换，启动器改名，路由器的同步状态不变" '[ $rc -eq 0 ] && [ "$out" = "主号(alice@example.com)" ] && tblok "list(t)[0] == \"主号(alice@example.com)\" and \"alice@example.com\" not in t" && cfgok "c[\"ports\"][\"主号(alice@example.com)\"] == 7901 and \"alice@example.com\" not in c[\"ports\"]" && [ "$(ls -d "$H"/.cca/accounts/alice-example-com-*)" = "$AD" ] && [ -d "$L/Claude 主号.app" ] && [ ! -e "$L/Claude alice.app" ] && gj state | jok "d[\"routing\"][\"sync\"] == \"$sb\" and acct(0, \"主号(alice@example.com)\")[\"port\"] == 7901"'
out=$(runev cca rename 主号 "有 空格" 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/events_rename_fail.jsonl"
ok "rename：别名里有空格：不改，fail 事件的原因是 alias_invalid，说明里写清楚" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"alias_invalid\" and \"空格\" in e[\"message\"]" && tblok "\"主号(alice@example.com)\" in t"'
out=$(runev cca rename kimi9 主号 2>&1); rc=$?
ok "rename：别名和别的账号重了：不改（alias_invalid）" '[ $rc -ne 0 ] && evq "e[\"code\"] == \"alias_invalid\" and \"已经用在\" in e[\"message\"]" && tblok "\"kimi9\" in t"'
out=$(runev cca rename nobody 新名 2>&1); rc=$?
ok "rename：没有这个账号：account_missing" '[ $rc -ne 0 ] && evq "e[\"code\"] == \"account_missing\""'
out=$(run cca rename kimi9 kimi8 2>/dev/null </dev/null); rc=$?
ok "rename：第三方 API 账号改名：键换了，id 还是 kimi9（账号目录、钥匙串里的 key 都按 id 认）" '[ $rc -eq 0 ] && [ "$out" = kimi8 ] && tblok "t[\"kimi8\"][\"id\"] == \"kimi9\" and \"kimi9\" not in t"'
out=$(runev cca rename kimi8 - 2>&1); rc=$?
ok "rename：第三方 API 账号不能去掉别名" '[ $rc -ne 0 ] && evq "e[\"code\"] == \"alias_invalid\"" && tblok "\"kimi8\" in t"'
edit_table 'j.pop("kimi8")'; run cca ls >/dev/null 2>&1 </dev/null
out=$(run cca rename 主号 - 2>/dev/null </dev/null); rc=$?
ok "rename：写 - 去掉别名，只留邮箱：端口、启动器都回到原来的样子" '[ $rc -eq 0 ] && [ "$out" = alice@example.com ] && tblok "list(t)[0] == \"alice@example.com\"" && cfgok "c[\"ports\"][\"alice@example.com\"] == 7901" && [ -d "$L/Claude alice.app" ] && [ ! -e "$L/Claude 主号.app" ]'
edit_table 'j["onlyalias"] = "US-A"'
out=$(runev cca rename onlyalias 新名 2>&1); rc=$?
ok "rename：只写了别名、没有邮箱的官方账号不能改（改了会换掉账号目录），让用 cca edit 补上邮箱" '[ $rc -ne 0 ] && evq "e[\"code\"] == \"alias_invalid\" and \"edit\" in e[\"message\"]" && tblok "\"onlyalias\" in t"'
edit_table 'j.pop("onlyalias")'
out=$(run cca codex rename dave@example.com 二号 2>/dev/null </dev/null); rc=$?
ok "codex rename：Codex 的账号表同样改，端口不变" '[ $rc -eq 0 ] && [ "$out" = "二号(dave@example.com)" ] && tblok "\"二号(dave@example.com)\" in t" "$H/.cca/codex.json" && cfgok "c[\"codex\"][\"ports\"][\"二号(dave@example.com)\"] == 7903"'
run cca codex rename 二号 - >/dev/null 2>&1 </dev/null
# 恢复默认别名（cca rename 账号 --team、cca team reset-aliases，3.8.6 起；锁定、撞名的细处、管理员这台这些在 tests/team.rs 的 alias_reset）：
# tm_fake 写两个都给了 alice（Claude）、dave（Codex）别名的 Team（没接服务器），测完删掉、三份文件还原
cp "$H/.cca/accounts.json" "$T/ar-accounts.bak"; cp "$H/.cca/codex.json" "$T/ar-codex.bak"; cp "$H/.cca/config.json" "$T/ar-config.bak"
anode=$("$TESTBIN" val -f "t=$H/.cca/accounts.json" 't["alice@example.com"]'); dnode=$("$TESTBIN" val -f "t=$H/.cca/codex.json" 't["dave@example.com"]')
arteam() {   # arteam 名字 别名 [编号]：写一个给了 alice、dave 这个别名的 Team，打印编号
	tm_fake "$1" "{\"accounts\": {\"claude\": {\"alice@example.com\": \"$anode\"}, \"codex\": {\"dave@example.com\": \"$dnode\"}}, \"tool_aliases\": {\"claude\": {\"alice@example.com\": \"$2\"}, \"codex\": {\"dave@example.com\": \"$2\"}}}" ${3:+"$3"}
}
AR1=$(arteam 客厅组 客厅-1); AR2=$(arteam 书房组 书房-1 5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a)
run cca ls >/dev/null 2>&1 </dev/null
ok "（两个 Team 都给了 alice、dave 别名：只有邮箱的照加入的先后补上「客厅组」给的）" '[ "$AR2" = 5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a ] && tblok "\"客厅-1(alice@example.com)\" in t" && tblok "\"客厅-1(dave@example.com)\" in t" "$H/.cca/codex.json"'
out=$(sess '{"alias.team":[{"v":"'"$AR2"'"}]}' -- cca rename 客厅-1 --team 2>/dev/null); rc=$?
ok "rename 账号 --team（App 的「恢复默认别名」）：在两个 Team 里时问用哪个的（alias.team：选项是这两个 Team，说明是各自给的别名、哪个是现在用的，默认现在照的那个）；选「书房组」：改成它给的，stdout 是新键，启动器跟着改名，result 的 alias_reset 带着新键，记下选的 Team" '[ $rc -eq 0 ] && [ "$out" = "书房-1(alice@example.com)" ] && [ "$(asks)" = alias.team ] && evq "e.get(\"q\") == \"alias.team\" and e[\"title\"] == \"恢复默认别名\" and e[\"fields\"][0][\"kind\"] == \"choice\" and e[\"fields\"][0][\"default\"] == \"$AR1\" and [(o[\"value\"], o[\"label\"]) for o in e[\"fields\"][0][\"options\"]] == [(\"$AR1\", \"客厅组\"), (\"$AR2\", \"书房组\")] and e[\"fields\"][0][\"options\"][0][\"note\"] == \"别名 客厅-1（现在用的就是它）\" and e[\"message\"].startswith(\"客厅-1（alice@example.com）在「客厅组」、「书房组」里都有别名\")" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"alias_reset\" and e[\"key\"] == \"书房-1(alice@example.com)\"" && tblok "\"书房-1(alice@example.com)\" in t and \"客厅-1(alice@example.com)\" not in t" && [ -d "$L/Claude 书房-1.app" ] && cfgok "[r.get(\"tid\") for r in c[\"team_alias\"].values()] == [\"$AR2\"]"'
out=$(run CCA_TTY="$(ans 1)" cca rename 书房-1 --team 2>&1); rc=$?
ok "rename 账号 --team（终端里）：列出两个 Team 给的别名（现在照的是选过的「书房组」：默认它），选第 1 个：改回「客厅组」给的" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "用哪个 Team 给的别名？" && printf "%s" "$out" | grep -qF "1. 客厅组：别名 客厅-1" && printf "%s" "$out" | grep -qF "2. 书房组：别名 书房-1（现在用的就是它）" && printf "%s" "$out" | grep -qF "选择编号 [2]" && printf "%s" "$out" | grep -qF "已改回「客厅组」给的别名：书房-1(alice@example.com) → 客厅-1(alice@example.com)" && tblok "\"客厅-1(alice@example.com)\" in t" && [ -d "$L/Claude 客厅-1.app" ] && [ ! -e "$L/Claude 书房-1.app" ]'
out=$(run cca codex rename dave@example.com --team 书房组 2>/dev/null </dev/null); rc=$?
ok "codex rename 账号 --team Team：写了是哪个 Team 的就不问；Codex 的账号表同样改，记在 Codex 的状态里" '[ $rc -eq 0 ] && [ "$out" = "书房-1(dave@example.com)" ] && tblok "\"书房-1(dave@example.com)\" in t" "$H/.cca/codex.json" && cfgok "[r.get(\"tid\") for r in c[\"codex\"][\"team_alias\"].values()] == [\"$AR2\"]"'
out=$(runev cca rename 客厅-1 --team 没有的组 2>&1); rc=$?
ok "rename 账号 --team Team：没有这个 Team：不改（fail 事件 alias_no_team，说有哪几个）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"alias_no_team\" and \"没有叫「没有的组」的 Team\" in e[\"message\"]" && tblok "\"客厅-1(alice@example.com)\" in t"'
edit_table 'j["onlyalias"] = "US-A"'
out=$(runev cca rename onlyalias --team 2>&1); rc=$?
ok "rename 账号 --team：没有 Team 给它别名（fail 事件 alias_no_team）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"alias_no_team\" and e[\"message\"] == \"onlyalias 没有 Team 给的别名\""'
edit_table 'j.pop("onlyalias")'
out=$(run cca rename 客厅-1 --team 客厅组 多余 2>&1 </dev/null); rc=$?
ok "rename 账号 --team 后面多写了：说用法" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF -- "rename <账号> --team [Team]"'
out=$(sess '{"alias.team_all":[{"v":"'"$AR2"'"}],"alias.reset_all":[{"v":"y"}]}' -- cca team reset-aliases 2>&1); rc=$?
ok "team reset-aliases（App 的「恢复默认别名…」）：有账号在几个 Team 里：先问优先哪个 Team 的（alias.team_all：选项是这两个 Team、各给了其中几个，说是哪几个账号），再列出要改的、问过（alias.reset_all，默认是）才改；选「书房组」：alice 改成它给的，dave 本来就是；result 的 alias_reset" '[ $rc -eq 0 ] && [ "$(asks)" = "alias.team_all alias.reset_all" ] && evq "e.get(\"q\") == \"alias.team_all\" and e[\"fields\"][0][\"default\"] == \"$AR1\" and [(o[\"value\"], o[\"label\"], o[\"note\"]) for o in e[\"fields\"][0][\"options\"]] == [(\"$AR1\", \"客厅组\", \"给了其中 2 个别名\"), (\"$AR2\", \"书房组\", \"给了其中 2 个别名\")] and e[\"message\"].startswith(\"有 2 个账号（Claude 账号 客厅-1（alice@example.com）、ChatGPT 账号 书房-1（dave@example.com））在几个 Team 里都有别名\")" && evq "e.get(\"q\") == \"alias.reset_all\" and e[\"fields\"][0][\"kind\"] == \"confirm\" and e[\"fields\"][0][\"default\"] == \"y\" and e[\"fields\"][0][\"detail\"].startswith(\"要改的：Claude 账号 客厅-1（alice@example.com） → 书房-1。以后跟着 Team 改别名\")" && [ "$(lastres)" = alias_reset ] && tblok "\"书房-1(alice@example.com)\" in t" && tblok "\"书房-1(dave@example.com)\" in t" "$H/.cca/codex.json"'
out=$(sess '{"alias.team_all":[{"v":"'"$AR1"'"}],"alias.reset_all":[{"v":"n"}]}' -- cca team reset-aliases 2>&1); rc=$?
ok "team reset-aliases：答否：什么都不改（cancelled）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cancelled\"" && tblok "\"书房-1(alice@example.com)\" in t" && tblok "\"书房-1(dave@example.com)\" in t" "$H/.cca/codex.json"'
out=$(run CCA_TTY="$(ans y)" cca team reset-aliases 客厅组 2>&1); rc=$?
ok "team reset-aliases Team（终端里）：写了优先哪个就不问它；先列出要改的，答 y 才改：两个都改回「客厅组」给的，启动器跟着改名" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "Claude 账号 书房-1（alice@example.com） → 客厅-1" && printf "%s" "$out" | grep -qF "ChatGPT 账号 书房-1（dave@example.com） → 客厅-1" && printf "%s" "$out" | grep -q "2 个账号的别名改回了 Team 给的" && tblok "\"客厅-1(alice@example.com)\" in t" && tblok "\"客厅-1(dave@example.com)\" in t" "$H/.cca/codex.json" && [ -d "$L/Claude 客厅-1.app" ]'
out=$(runev cca team reset-aliases 客厅组 2>&1); rc=$?
ok "team reset-aliases：都已经是 Team 给的：不问，说一声（result 的 alias_reset）" '[ $rc -eq 0 ] && ! evq "e[\"ev\"] == \"ask\"" && [ "$(lastres)" = alias_reset ] && printf "%s" "$out" | grep -q "2 个账号的别名本来就是 Team 给的"'
edit_table 'j["书房-1(eve@example.com)"] = "'"$dnode"'"' "$H/.cca/codex.json"
out=$(sess '{"alias.reset_all":[{"v":"y"}]}' -- cca team reset-aliases 书房组 2>&1); rc=$?
ok "team reset-aliases：新的别名被别的账号占着的这次不改（问的时候说了），别的照改；做完说哪个没改（fail 事件 alias_invalid 在 result 前面）" '[ $rc -eq 0 ] && [ "$(asks)" = alias.reset_all ] && evq "e.get(\"q\") == \"alias.reset_all\" and \"这次不改的：ChatGPT 账号 客厅-1（dave@example.com）：「书房-1」已经是 书房-1（eve@example.com） 的别名。\" in e[\"fields\"][0][\"detail\"]" && evbefore fail:alias_invalid result:alias_reset && tblok "\"书房-1(alice@example.com)\" in t" && tblok "\"客厅-1(dave@example.com)\" in t" "$H/.cca/codex.json"'
ok "_gui state：alice、dave 的 team_aliases 是两个 Team 给的（照加入的先后），别的账号是空的" 'gj state | jok "[(x[\"team\"], x[\"name\"], x[\"alias\"]) for x in acct(0, \"书房-1(alice@example.com)\")[\"team_aliases\"]] == [(\"$AR1\", \"客厅组\", \"客厅-1\"), (\"$AR2\", \"书房组\", \"书房-1\")] and [x[\"alias\"] for x in acct(1, \"客厅-1(dave@example.com)\")[\"team_aliases\"]] == [\"客厅-1\", \"书房-1\"] and all(a[\"team_aliases\"] == [] for t in d[\"tools\"] for a in t[\"accounts\"] if a[\"email\"] not in (\"alice@example.com\", \"dave@example.com\"))"'
# 手机上的「恢复默认别名…」（远程管理：启动器替它运行 cca team reset-aliases Team --hub 那台服务器，不交互）：只算会话经那台服务器中转的账号；
# 要改的那张单子问的是同意 alias_reset（范围是单子的编号），同意了带着 CCA_GRANT 重跑才改，范围对不上（单子变了）照样只问不改
out=$(runev cca team reset-aliases 客厅组 --hub "$AR1" 2>&1); rc=$?
arsum=$("$TESTBIN" val -s "a1=$T/ev.jsonl" '([e["scope"] for e in map(json.loads, open(a1)) if e.get("ev") == "consent"] or [""])[-1]')
ok "team reset-aliases --hub（不交互）：要改的那张单子记成一条 consent（alias_reset，范围是 16 个十六进制字符的编号，默认同意，detail 列出要改的），不改" '[ $rc -ne 0 ] && printf "%s" "$arsum" | grep -Eq "^[0-9a-f]{16}$" && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"alias_reset\" and e[\"grant\"] == \"alias_reset:$arsum\" and e[\"default\"] == \"yes\" and e[\"question\"] == \"把这 1 个账号的别名改回 Team 给的？\" and e[\"detail\"].startswith(\"要改的：Claude 账号 书房-1（alice@example.com） → 客厅-1。以后跟着 Team 改别名\")" && ! evq "e[\"ev\"] == \"ask\"" && tblok "\"书房-1(alice@example.com)\" in t"'
out=$(runev CCA_GRANT="alias_reset:0000000000000000" cca team reset-aliases 客厅组 --hub "$AR1" 2>&1); rc=$?
ok "team reset-aliases --hub：带着别的单子的同意：照样只问不改" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"scope\"] == \"$arsum\"" && tblok "\"书房-1(alice@example.com)\" in t"'
out=$(runev CCA_GRANT="alias_reset:$arsum" cca team reset-aliases 客厅组 --hub "$AR1" 2>&1); rc=$?
ok "team reset-aliases --hub：带着这张单子的同意：照它改（alice 改回「客厅组」给的，dave 本来就是），result 的 alias_reset 说改了几个" '[ $rc -eq 0 ] && ! evq "e[\"ev\"] == \"consent\"" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"alias_reset\" and e[\"message\"].startswith(\"1 个账号的别名改回了 Team 给的\") and \"另有 1 个本来就是\" in e[\"message\"]" && tblok "\"客厅-1(alice@example.com)\" in t" && tblok "\"客厅-1(dave@example.com)\" in t" "$H/.cca/codex.json"'
out=$(runev cca team reset-aliases --hub "$AR2" 2>&1); rc=$?
ok "team reset-aliases --hub：会话都不经这台服务器中转（这两个账号是先加入的「客厅组」的）：一个都不算（alias_no_team）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"alias_no_team\" and \"经这个 Team 的服务器中转\" in e[\"message\"]"'
out=$(run cca team reset-aliases --hub 不是编号 2>&1 </dev/null); rc=$?
ok "team reset-aliases --hub 后面不是 Team 的编号：说用法" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF -- "--hub 后面要写 Team 的编号"'
# 别名是 Team 起的、现在没有 Team 给它别名了的账号（eve：本来就有、只写邮箱，「阁楼组」给了它「书房-1」补上，之后这个 Team 没了）：没人要就留着；
# 恢复默认别名时「书房组」的「书房-1」给 dave：eve 让出来、改回只写邮箱（单子里单独一段「让出别名的」）
edit_table 'j.pop("书房-1(eve@example.com)"); j["eve@example.com"] = "'"$dnode"'"' "$H/.cca/codex.json"
AR3=$(tm_fake 阁楼组 "{\"accounts\": {\"codex\": {\"eve@example.com\": \"$dnode\"}}, \"tool_aliases\": {\"codex\": {\"eve@example.com\": \"书房-1\"}}}" 6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b)
run cca ls >/dev/null 2>&1 </dev/null
rm -rf "$H/.cca/teams/$AR3"
run cca ls >/dev/null 2>&1 </dev/null
ok "（eve 只写邮箱：「阁楼组」给了它「书房-1」就补上，这个 Team 没了以后别名还留着）" '[ "$AR3" = 6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b6b ] && tblok "\"书房-1(eve@example.com)\" in t and \"客厅-1(dave@example.com)\" in t" "$H/.cca/codex.json"'
out=$(sess '{"alias.reset_all":[{"v":"y"}]}' -- cca team reset-aliases 书房组 2>&1); rc=$?
ok "team reset-aliases：新的别名被一个别名是 Team 起的、现在没有 Team 给它别名了的账号用着：那个账号让出来、改回只写邮箱（问的时候单独列出「让出别名的」，做完说让了几个）" '[ $rc -eq 0 ] && [ "$(asks)" = alias.reset_all ] && evq "e.get(\"q\") == \"alias.reset_all\" and \"让出别名的：ChatGPT 账号 书房-1（eve@example.com）：别名「书房-1」原本由 Team 设置，现在没有 Team 再为它设置别名，让给 客厅-1（dave@example.com）后只显示邮箱。\" in e[\"fields\"][0][\"detail\"]" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"alias_reset\" and \"1 个账号的别名原本由 Team 设置、现在没有 Team 再为它设置别名，已让出并改为只显示邮箱\" in e[\"message\"]" && tblok "\"书房-1(dave@example.com)\" in t and \"eve@example.com\" in t" "$H/.cca/codex.json" && tblok "\"书房-1(alice@example.com)\" in t"'
rm -rf "$H/.cca/teams"; edit_table 'j.pop("eve@example.com")' "$H/.cca/codex.json"
run cca rename 书房-1 - >/dev/null 2>&1 </dev/null; run cca codex rename 书房-1 - >/dev/null 2>&1 </dev/null
cp "$T/ar-accounts.bak" "$H/.cca/accounts.json"; cp "$T/ar-codex.bak" "$H/.cca/codex.json"; cp "$T/ar-config.bak" "$H/.cca/config.json"
ok "（还原：不在 Team 里了，alice、dave 只有邮箱，启动器回到原来的样子）" 'tblok "list(t)[0] == \"alice@example.com\"" && tblok "\"dave@example.com\" in t" "$H/.cca/codex.json" && [ -d "$L/Claude alice.app" ] && [ ! -e "$L/Claude 书房-1.app" ] && [ ! -e "$L/Claude 客厅-1.app" ]'
# Team 不再给这台设备本来就有的账号（3.9.6 起；对账的细处在 tests/team.rs 的 dropped_accounts、team_order）：留着、说一声，_gui state 账号的
# team_dropped；App 的「保留」是不交互的 cca team dropped keep，「删除」是 cca team dropped delete（3.9.18 起：和 cca rm 一样，先要同意 dropped_delete，
# 范围是这几个账号目录名，用 + 连起来），result 的 team_dropped；终端里 cca team dropped 列出来问（直接回车是以后再说），选账号以前问这个工具的。
# tm_fake 写一个给了 alice、zoe、yan（Claude，zoe、yan 是这一段加在最后的）和 dave（Codex）的 Team，再改成都不给；测完删掉、三份文件还原
cp "$H/.cca/accounts.json" "$T/td-accounts.bak"; cp "$H/.cca/codex.json" "$T/td-codex.bak"; cp "$H/.cca/config.json" "$T/td-config.bak"
edit_table 'j["zoe@example.com"] = "'"$anode"'"; j["yan@example.com"] = "'"$anode"'"'
TD=$(tm_fake 阁楼组 "{\"accounts\": {\"claude\": {\"alice@example.com\": \"$anode\", \"zoe@example.com\": \"$anode\", \"yan@example.com\": \"$anode\"}, \"codex\": {\"dave@example.com\": \"$dnode\"}}}")
out=$(run cca ls 2>&1 </dev/null)
ok "Team 给的账号照 Team 的列表排在一起（team_sorted）：zoe、yan 挪到 alice 后面，这台设备自己的账号（第三方 API 的）跟在后面" '[ "$TD" = 4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f ] && printf "%s" "$out" | grep -qF "• 已按 Team 的列表重新排列 Claude 账号（Team 分配的账号排在一起）" && tblok "list(t)[:3] == [\"alice@example.com\", \"zoe@example.com\", \"yan@example.com\"] and len(t) > 3" && cfgok "len(c[\"team_given\"]) == 3 and len(c[\"codex\"][\"team_given\"]) == 1"'
tm_fake 阁楼组 '{"accounts": {}}' >/dev/null
out=$(run cca ls 2>&1 </dev/null); out2=$(run cca ls 2>&1 </dev/null)
ok "Team 不再给 alice、zoe、yan、dave（原本就在这台设备上）：不自动移出，留在账号表里、说一声（只说一次）" 'printf "%s" "$out" | grep -qF "! 「阁楼组」不再为这台设备分配 Claude 账号 alice@example.com。它原本就在这台设备上，暂时留在账号列表中；运行 cca team dropped 可以选择删除或保留" && printf "%s" "$out" | grep -qF "! 「阁楼组」不再为这台设备分配 Claude 账号 zoe@example.com。它原本就在这台设备上" && printf "%s" "$out" | grep -qF "! 「阁楼组」不再为这台设备分配 Claude 账号 yan@example.com。它原本就在这台设备上" && printf "%s" "$out" | grep -qF "! 「阁楼组」不再为这台设备分配 ChatGPT 账号 dave@example.com。它原本就在这台设备上" && ! printf "%s" "$out2" | grep -q "不再为这台设备分配" && tblok "\"alice@example.com\" in t and \"zoe@example.com\" in t and \"yan@example.com\" in t" && tblok "\"dave@example.com\" in t" "$H/.cca/codex.json"'
s1=$(snap); st=$(gj state); printf '%s' "$st" > "$GF/state_team_dropped.json"
ok "_gui state：这四个账号带 team_dropped（Team 的编号、名字），别的账号没有；读 state 不写文件" 'printf "%s" "$st" | jok "has(acct(0, \"alice@example.com\")[\"team_dropped\"], {\"team\": \"$TD\", \"name\": \"阁楼组\"}) and has(acct(0, \"zoe@example.com\")[\"team_dropped\"], {\"team\": \"$TD\", \"name\": \"阁楼组\"}) and has(acct(0, \"yan@example.com\")[\"team_dropped\"], {\"team\": \"$TD\", \"name\": \"阁楼组\"}) and has(acct(1, \"dave@example.com\")[\"team_dropped\"], {\"team\": \"$TD\", \"name\": \"阁楼组\"}) and sum(1 for t in d[\"tools\"] for a in t[\"accounts\"] if \"team_dropped\" in a) == 4" && [ "$(snap)" = "$s1" ]'
out=$(runev cca team dropped keep claude:Alice@Example.com 2>&1); rc=$?
ok "team dropped keep（App 的「保留」，不交互）：alice 留着、以后不再问（记上 kept），result 的 team_dropped 说保留了哪个" '[ $rc -eq 0 ] && [ "$(lastres)" = team_dropped ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_dropped\" and e[\"message\"] == \"已保留 Claude 账号 alice@example.com\"" && cfgok "len(c[\"team_dropped\"]) == 3 and sum(1 for v in c[\"team_dropped\"].values() if v.get(\"kept\")) == 1" && gj state | jok "\"team_dropped\" not in acct(0, \"alice@example.com\") and \"team_dropped\" in acct(0, \"zoe@example.com\")"'
out=$(runev cca team dropped keep claude:alice@example.com 2>&1); rc=$?
ok "team dropped keep：不是还没定的账号（alice 定过了）：什么都不改（fail 的 team_no_account）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_no_account\"" && ! evq "e[\"ev\"] == \"result\""'
out=$(runev cca team dropped drop all 2>&1); rc=$?
ok "team dropped 写法不对：说用法（fail 的 team_usage）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_usage\"" && printf "%s" "$out" | grep -qF "用法: cca team dropped [delete|keep all|工具:邮箱…]"'
out=$(run cca team dropped 2>&1 </dev/null); rc=$?; tdl=$(printf "%s\n" "$out" | grep "之前由「阁楼组」分配")
tdw=$(printf '    Claude 账号 zoe@example.com（之前由「阁楼组」分配）\n    Claude 账号 yan@example.com（之前由「阁楼组」分配）\n    ChatGPT 账号 dave@example.com（之前由「阁楼组」分配）')
ok "team dropped（不能交互）：列出还没定的（zoe、yan、dave：照工具、账号表的先后，说之前是哪个 Team 分配的），说怎么定" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "Team 不再为这台设备分配以下账号。它们原本就在这台设备上，目前仍留在账号列表中：" && [ "$tdl" = "$tdw" ] && printf "%s" "$out" | grep -qF "全部删除运行 cca team dropped delete all，全部保留运行 cca team dropped keep all；只处理其中一个时，把 all 换成 工具:邮箱"'
zid="zoe-example-com-$(printf %s zoe@example.com | shasum | cut -c1-6)"; yid="yan-example-com-$(printf %s yan@example.com | shasum | cut -c1-6)"; did="dave-example-com-$(printf %s dave@example.com | shasum | cut -c1-6)"
mkdir -p "$H/.cca/accounts/$zid" "$H/.cca/accounts/$yid"; : > "$H/.cca/accounts/$zid/td-mark"; : > "$H/.cca/accounts/$yid/td-mark"
out=$(runev cca team dropped delete all 2>&1); rc=$?
ok "team dropped delete（App 的「删除」，还没同意）：记一条 consent（dropped_delete，范围是这几个账号目录名用 + 连起来，默认不删，说明里列出账号、删掉什么），什么都不删" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"dropped_delete\" and e[\"scope\"] == \"$zid+$yid+$did\" and e[\"grant\"] == \"dropped_delete:$zid+$yid+$did\" and e[\"default\"] == \"no\" and e[\"question\"] == \"删除这 3 个账号？\" and \"Claude 账号 zoe@example.com、Claude 账号 yan@example.com、ChatGPT 账号 dave@example.com\" in e[\"detail\"] and \"共享的会话、记忆和设置不受影响\" in e[\"detail\"]" && ! evq "e[\"ev\"] == \"result\"" && [ -f "$H/.cca/accounts/$zid/td-mark" ] && [ -f "$H/.cca/accounts/$yid/td-mark" ] && tblok "\"zoe@example.com\" in t and \"yan@example.com\" in t" && tblok "\"dave@example.com\" in t" "$H/.cca/codex.json"'
out=$(runev CCA_GRANT="dropped_delete:$yid" cca team dropped delete all 2>&1); rc=$?
ok "team dropped delete：同意的只是删 yan，要删的是三个：不算数，照样只记 consent、什么都不删" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"grant\"] == \"dropped_delete:$zid+$yid+$did\"" && ! evq "e[\"ev\"] == \"result\"" && [ -f "$H/.cca/accounts/$yid/td-mark" ] && tblok "\"yan@example.com\" in t"'
out=$(runev CCA_GRANT="dropped_delete:$yid" cca team dropped delete claude:yan@example.com 2>&1); rc=$?
ok "team dropped delete（带着同意再运行）：照 cca rm 删掉 yan（退出登录、删账号目录、从账号表去掉，记录跟着去掉），result 的 team_dropped 说删了哪个；zoe、dave 不动" '[ $rc -eq 0 ] && [ "$(lastres)" = team_dropped ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_dropped\" and e[\"message\"] == \"已删除 Claude 账号 yan@example.com\"" && [ ! -e "$H/.cca/accounts/$yid" ] && [ -f "$H/.cca/accounts/$zid/td-mark" ] && tblok "\"yan@example.com\" not in t and \"zoe@example.com\" in t" && cfgok "not any(\"yan\" in k for k in c[\"team_dropped\"]) and len(c[\"team_dropped\"]) == 2" && [ ! -e "$L/Claude yan.app" ]'
m=$(run CCA_TTY="$(ans "" q)" cca codex 2>&1); out=$m
ok "cca codex（终端里选账号以前）：先问这个工具里 Team 不再给的（dave，不问 Claude 的 zoe），直接回车是以后再说（什么都不改），接着是选账号的菜单" 'printf "%s" "$m" | grep -qF "Team 不再为这台设备分配以下账号。它原本就在这台设备上，目前仍留在账号列表中：" && printf "%s" "$m" | grep -qF "ChatGPT 账号 dave@example.com（之前由「阁楼组」分配）" && ! printf "%s" "$m" | grep -qF "Claude 账号 zoe@example.com（之前由「阁楼组」分配）" && printf "%s" "$m" | grep -qF "这个账号要删除还是保留？" && printf "%s" "$m" | grep -qF "3. 以后再说：下次再问" && printf "%s" "$m" | grep -qF "选择编号 [3]" && printf "%s" "$m" | grep -q "选择 ChatGPT 账号" && tblok "\"dave@example.com\" in t" "$H/.cca/codex.json" && cfgok "len(c[\"codex\"][\"team_dropped\"]) == 1 and not any(v.get(\"kept\") for v in c[\"codex\"][\"team_dropped\"].values())"'
out=$(run CCA_TTY="$(ans 3 1 2 y)" cca team dropped 2>&1); rc=$?
ok "team dropped（终端里）：两个账号时问全部删除 / 全部保留 / 逐个选择 / 以后再说（默认以后再说）；逐个：zoe 删除（再确认一次，默认不删：答 y 才照 cca rm 删掉），dave 保留" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "这 2 个账号要删除还是保留？" && printf "%s" "$out" | grep -qF "3. 逐个选择" && printf "%s" "$out" | grep -qF "选择编号 [4]" && printf "%s" "$out" | grep -qF "Claude 账号 zoe@example.com（之前由「阁楼组」分配）：删除还是保留？" && printf "%s" "$out" | grep -qF "已保留 ChatGPT 账号 dave@example.com，以后作为这台设备自己的账号，不再询问" && printf "%s" "$out" | grep -qF "删除 Claude 账号 zoe@example.com？" && printf "%s" "$out" | grep -qF "已删除 Claude 账号 zoe@example.com" && [ ! -e "$H/.cca/accounts/$zid" ] && tblok "\"zoe@example.com\" not in t and \"alice@example.com\" in t" && tblok "\"dave@example.com\" in t" "$H/.cca/codex.json" && cfgok "\"parked\" not in c and not any(\"zoe\" in k for k in c[\"team_dropped\"]) and [v.get(\"kept\") for v in c[\"codex\"][\"team_dropped\"].values()] == [True]"'
out=$(run CCA_TTY="$(ans)" cca team dropped 2>&1); rc=$?
ok "team dropped（终端里）：都定了：说没有" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "没有需要处理的账号" && ! printf "%s" "$out" | grep -q "删除还是保留？"'
rm -rf "$H/.cca/teams" "$H"/.cca/accounts/zoe-example-com-* "$H"/.cca/accounts/yan-example-com-*
cp "$T/td-accounts.bak" "$H/.cca/accounts.json"; cp "$T/td-codex.bak" "$H/.cca/codex.json"; cp "$T/td-config.bak" "$H/.cca/config.json"
run cca ls >/dev/null 2>&1 </dev/null
ok "（还原：不在 Team 里了，没有 zoe、yan，alice 在最前，dave 还在）" 'tblok "list(t)[0] == \"alice@example.com\" and \"zoe@example.com\" not in t and \"yan@example.com\" not in t" && tblok "\"dave@example.com\" in t" "$H/.cca/codex.json" && cfgok "\"team_dropped\" not in c and \"team_given\" not in c and \"parked\" not in c" && [ ! -e "$L/Claude zoe.app" ] && [ ! -e "$L/Claude yan.app" ]'
run cca router sync >/dev/null 2>&1
fi
if sect 10g.sess after 10f.end; then
# 办公室（App 的首页）要的两样：套餐档位（plan_tier：cca 按结构化的账号信息算，App 不按套餐名猜）和命令行会话的登记（cli）
ok "_gui state：每个账号都有 cli（没有会话：不在运行、0 个、since_epoch 为 null）；alice（Max）的档位是 advanced；第三方 API 账号的档位是空的" 'gj state | jok "all(has(a[\"cli\"], {\"running\": False, \"sessions\": 0, \"since_epoch\": None}) for t in d[\"tools\"] for a in t[\"accounts\"]) and acct(0, \"alice@example.com\")[\"plan_tier\"] == \"advanced\" and all(a[\"plan_tier\"] == \"\" for t in d[\"tools\"] for a in t[\"accounts\"] if a[\"kind\"] == \"api\")"'
touch "$T/hold"; t0=$(date +%s)   # 假 claude / codex 在 hold 存在时一直不退出：会话开着
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1 & SP1=$!
waitmark "$AD"; mp=$(marks "$AD"); s1=$(snap)
out=$(gj state); printf '%s' "$out" > "$GF/state_cli.json"
ok "命令行会话：cca 启动 claude 前在账号目录登记 cli-<cca 的进程号>.json（只给自己读；记着工具、账号目录名、进程号和它的启动时间）" '[ -n "$mp" ] && [ "$(stat -f %Lp "$AD/cli-$mp.json")" = 600 ] && "$TESTBIN" check -f "j=$AD/cli-$mp.json" -s "a2=${AD##*/}" -s "a3=$mp" -s "a4=$(pstart "$mp")" -s "a5=$t0" "j[\"v\"] == 1 and j[\"tool\"] == \"claude\" and j[\"id\"] == a2 and j[\"pid\"] == int(a3) and j[\"started\"] == int(a4) and j[\"since\"] >= int(a5) - 1"'
ok "_gui state：会话开着时 alice 的 cli 是在运行、1 个、从登记的时刻算起，别的账号都没有；读 state 不写文件" 'printf "%s" "$out" | jok "(lambda a: a[\"cli\"][\"running\"] is True and a[\"cli\"][\"sessions\"] == 1 and $t0 - 1 <= a[\"cli\"][\"since_epoch\"] <= $t0 + 60 and a[\"app\"][\"running\"] is False)(acct(0, \"alice@example.com\")) and sum(a[\"cli\"][\"sessions\"] for t in d[\"tools\"] for a in t[\"accounts\"]) == 1" && [ "$(snap)" = "$s1" ]'
kill -HUP "$mp" 2>/dev/null; kill -TERM "$mp" 2>/dev/null; sleep 0.5
ok "命令行会话：cca 收到 HUP、TERM（关终端、Ctrl-C）时等工具退出才收尾，登记还在" 'kill -0 "$mp" 2>/dev/null && [ -f "$AD/cli-$mp.json" ] && gj state | jok "acct(0, \"alice@example.com\")[\"cli\"][\"running\"] is True"'
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1 & SP2=$!
waitmark "$AD" 2; mp2=$(marks "$AD" | grep -vx "$mp")
out=$(gj state)
ok "_gui state：同一个账号开着两个会话：2 个，since_epoch 是先开的那个的登记时刻" 'printf "%s" "$out" | jok "acct(0, \"alice@example.com\")[\"cli\"][\"sessions\"] == 2 and acct(0, \"alice@example.com\")[\"cli\"][\"since_epoch\"] == tab(\"accounts/${AD##*/}/cli-$mp.json\")[\"since\"]"'
pkill -KILL -P "$mp2"; wait "$SP2" 2>/dev/null
ok "命令行会话：工具被 kill -9 时 cca 照样删掉自己的登记，另一个会话的还在" '[ -n "$mp2" ] && [ ! -e "$AD/cli-$mp2.json" ] && [ -f "$AD/cli-$mp.json" ] && gj state | jok "acct(0, \"alice@example.com\")[\"cli\"][\"sessions\"] == 1"'
rm -f "$T/hold"; wait "$SP1"; rc=$?
ok "命令行会话：工具退出后登记马上删掉（退出码照旧透传），state 里不在运行" '[ $rc -eq 3 ] && [ -z "$(ls "$AD"/cli-*.json 2>/dev/null)" ] && gj state | jok "has(acct(0, \"alice@example.com\")[\"cli\"], {\"running\": False, \"sessions\": 0, \"since_epoch\": None})"'
touch "$T/hold"; run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1 & SP3=$!
waitmark "$AD"; mp3=$(marks "$AD"); tp=$(pgrep -P "$mp3")
kill -KILL "$mp3"; sleep 0.3; s2=$(snap); out=$(gj state)
ok "命令行会话：cca 自己被 kill -9（来不及删登记）：state 核对出进程没了，不算在运行，也不删文件（只读）" '[ -f "$AD/cli-$mp3.json" ] && printf "%s" "$out" | jok "acct(0, \"alice@example.com\")[\"cli\"][\"running\"] is False" && [ "$(snap)" = "$s2" ]'
rm -f "$T/hold"; wait "$SP3" 2>/dev/null; for i in $(seq 1 50); do kill -0 "$tp" 2>/dev/null || break; sleep 0.1; done
DEAD=$(sh -c 'echo $$'); mark "$AD" claude "${AD##*/}" "$DEAD" "$(date +%s)"   # 进程没了
echo '{bad json' > "$AD/cli-4242.json"; mark "$AD" codex "${AD##*/}" 4243 "$(date +%s)"   # 格式坏的；别的工具的登记放错了地方
sleep 300 & SL=$!; mark "$AD" claude "${AD##*/}" "$SL" $(( $(pstart "$SL") - 3600 ))   # 进程号被别的进程用了（启动时间对不上）
out=$(gj state)
ok "_gui state：对不上的旧登记（进程没了、格式坏、别的工具的、进程号被别的进程重用了）都不算在运行" 'printf "%s" "$out" | jok "acct(0, \"alice@example.com\")[\"cli\"][\"running\"] is False" && [ "$(ls "$AD"/cli-*.json | wc -l)" -ge 5 ]'
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1
ok "命令行会话：下一次启动这个账号时清掉对不上的旧登记（自己的登记也随退出删了）" '[ -z "$(ls "$AD"/cli-*.json 2>/dev/null)" ]'
mark "$AD" claude "${AD##*/}" "$SL" "$(pstart "$SL")"
ok "_gui state：进程号和启动时间都对得上的登记算在运行（对照）" 'gj state | jok "acct(0, \"alice@example.com\")[\"cli\"][\"sessions\"] == 1"'
kill "$SL" 2>/dev/null; wait "$SL" 2>/dev/null; rm -f "$AD/cli-$SL.json"
touch "$T/hold"; run CCA_TTY="$(ans)" cca codex @dave --version >/dev/null 2>&1 & SP4=$!
waitmark "$DD"; mp4=$(marks "$DD"); out=$(gj state); printf '%s' "$out" > "$GF/state_cli_codex.json"
ok "命令行会话：Codex 的会话登记在 Codex 的账号目录里，state 里算在 Codex 的 dave 上" '[ -n "$mp4" ] && "$TESTBIN" check -f "j=$DD/cli-$mp4.json" "j[\"tool\"] == \"codex\"" && printf "%s" "$out" | jok "acct(1, \"dave@example.com\")[\"cli\"][\"running\"] is True and sum(a[\"cli\"][\"sessions\"] for a in d[\"tools\"][0][\"accounts\"]) == 0"'
rm -f "$T/hold"; wait "$SP4"
ok "命令行会话：Codex 的会话退出后登记删掉" '[ -z "$(ls "$DD"/cli-*.json 2>/dev/null)" ]'
# 官方账号会话并发上限与双层滑动窗口新建限流（三种工具统一适用，第三方 API 账号豁免）
rm -f "$H/.cca/session-limit.json" "$H/.cca/session-limit.lock"
SL_CAP="max=2,gap=0,acct_win=0:0,burst=0:0,global_win=0:0,smooth=0"
slc_n0=$(grep -c "^ARGS: " claude.log)
touch "$T/hold"
run CCA_SESSION_LIMIT="$SL_CAP" CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1 & SLC1=$!
waitmark "$AD" 1
run CCA_SESSION_LIMIT="$SL_CAP" CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1 & SLC2=$!
waitmark "$AD" 2
out=$(runev CCA_SESSION_LIMIT="$SL_CAP" CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
run CCA_SESSION_LIMIT="$SL_CAP" CCA_TTY="$(ans)" cca codex @dave --version >/dev/null 2>&1 & SLC_CX=$!
waitmark "$DD" 1
rm -f "$T/hold"; wait "$SLC1" "$SLC2" "$SLC_CX" 2>/dev/null
slc_n1=$(grep -c "^ARGS: " claude.log)
SL_API="max=1,gap=60,acct_win=60:1,burst=60:1,global_win=60:1,smooth=0"
run CCA_SESSION_LIMIT="$SL_API" CCA_TTY="$(ans)" cca @kimi --version >/dev/null 2>&1; api_rc1=$?
run CCA_SESSION_LIMIT="$SL_API" CCA_TTY="$(ans)" cca @kimi --version >/dev/null 2>&1; api_rc2=$?
slc_n2=$(grep -c "^ARGS: " claude.log)
api_env=$(lastline ENV)
ok "官方账号单账号并发上限：满额时提前拦截（session_limit 事件、不起客户端进程），别的官方账号与第三方 API 账号不受影响，CCA_SESSION_LIMIT 不传给客户端" '[ $rc -eq 1 ] && [ "$slc_n1" -eq $((slc_n0 + 2)) ] && [ "$slc_n2" -eq $((slc_n0 + 4)) ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"session_limit\" and \"已有 2 个在运行的会话（单账号上限 2 个）\" in e[\"message\"]" && [ $api_rc1 -eq 3 ] && [ $api_rc2 -eq 3 ] && ! printf "%s" "$api_env" | grep -q "CCA_SESSION_LIMIT"'
rm -f "$H/.cca/session-limit.json" "$H/.cca/session-limit.lock"
SL_WIN="max=10,gap=0.4,acct_win=60:2,burst=10:3,global_win=60:4,smooth=0.8" SL_WIN2="max=10,gap=0,acct_win=60:4,burst=10:1,global_win=60:4,smooth=0"
run CCA_SESSION_LIMIT="$SL_WIN" CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1; slw_rc1=$?
slt0=$(perl -MTime::HiRes=time -e 'printf "%.3f", time')
run CCA_SESSION_LIMIT="$SL_WIN" CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1; slw_rc2=$?
slt1=$(perl -MTime::HiRes=time -e 'printf "%.3f", time')
out_aw=$(runev CCA_SESSION_LIMIT="$SL_WIN" CCA_TTY="$(ans)" cca @alice --version 2>&1); slw_rc3=$?; ev_aw=$(cat "$T/ev.jsonl")
run CCA_SESSION_LIMIT="$SL_WIN2" CCA_TTY="$(ans)" cca codex @dave --version >/dev/null 2>&1; slw_rc4=$?   # Claude 的刚起了两个：不占 ChatGPT、Gemini 的
out_gb=$(runev CCA_SESSION_LIMIT="$SL_WIN2" CCA_TTY="$(ans)" cca codex @dave --version 2>&1); slw_rc5=$?; ev_gb=$(cat "$T/ev.jsonl")
sl_perm=$(stat -f %Lp "$H/.cca/session-limit.json" 2>/dev/null)
sl_clean=ok; grep -qE "alice|bob|dave|example\.com" "$H/.cca/session-limit.json" 2>/dev/null && sl_clean=leaked
rm -f "$H/.cca/session-limit.json" "$H/.cca/session-limit.lock"
ok "官方账号新建频率窗口：短间隔（<= smooth）自动平滑等待放行，单账号窗口、一组所有账号的突发超限立即拦截（session_rate），Claude 的和 ChatGPT、Gemini 的各算各的，窗口文件 600 且不落邮箱和别名" '[ $slw_rc1 -eq 3 ] && [ $slw_rc2 -eq 3 ] && awk "BEGIN { exit !($slt1 - $slt0 >= 0.3) }" && [ $slw_rc3 -eq 1 ] && printf "%s" "$ev_aw" | grep -qF "\"session_rate\"" && printf "%s" "$out_aw" | grep -qF "单账号 60 秒内最多 2 个" && [ $slw_rc4 -eq 3 ] && [ $slw_rc5 -eq 1 ] && printf "%s" "$ev_gb" | grep -qF "\"session_rate\"" && printf "%s" "$out_gb" | grep -qF "所有 ChatGPT、Gemini 官方账号 10 秒内最多 1 个" && [ "$sl_perm" = 600 ] && [ "$sl_clean" = ok ]'
# 会话限制的设置（cca session-limits，config.json 的 session_limits：Mac App 设置里的「会话限制」、手机经远程管理改的也是它；docs/dev/usage.md）
slt0=$(run cca session-limits 2>&1); sls0=$(gj state)
out=$(runev cca session-limits claude_max 1 2>&1); rc=$?
out2=$(run cca session-limits claude_max 1 2>&1)
ok "cca session-limits：不写是说现在的几项（都是默认的，Claude 的比 ChatGPT、Gemini 的严）和怎么改；改 Claude 的单账号上限：存进 config.json 的 session_limits（只写和默认不一样的），result 事件 session_limits 带着那句话，同样的再改一次说本来就是" 'printf "%s" "$slt0" | grep -qF "官方账号的会话限制（第三方 API 账号不限" && printf "%s" "$slt0" | grep -qE "^  claude_max +Claude 单账号同时运行的会话最多 5 个（默认）$" && printf "%s" "$slt0" | grep -qE "^  max +ChatGPT、Gemini 单账号同时运行的会话最多 10 个（默认）$" && printf "%s" "$slt0" | grep -qF "所有 Claude 官方账号 10 秒内最多启动 2 个会话（默认）" && printf "%s" "$slt0" | grep -qF "所有 ChatGPT、Gemini 官方账号 10 秒内最多启动 4 个会话（默认）" && printf "%s" "$slt0" | grep -qF "cca session-limits 项 default" && [ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "已改好：Claude 单账号同时运行的会话最多 1 个" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"session_limits\" and \"最多 1 个\" in e[\"message\"]" && cfgok "c[\"session_limits\"] == {\"claude_max\": 1}" && printf "%s" "$out2" | grep -qF "本来就是：Claude 单账号同时运行的会话最多 1 个"'
for slk in gap acct burst global; do run cca session-limits "claude_$slk" 0 >/dev/null 2>&1; done
rm -f "$H/.cca/session-limit.json" "$H/.cca/session-limit.lock"
sls_n0=$(grep -c "^ARGS: " claude.log)
touch "$T/hold"
run CCA_SESSION_LIMIT= CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1 & SLS1=$!
waitmark "$AD" 1
out=$(runev CCA_SESSION_LIMIT= CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
rm -f "$T/hold"; wait "$SLS1" 2>/dev/null
sls_n1=$(grep -c "^ARGS: " claude.log)
rm -f "$H/.cca/session-limit.json" "$H/.cca/session-limit.lock"
sls=$(gj state)
ok "设置里的限制照样生效（没有 CCA_SESSION_LIMIT 时读 config.json）：Claude 的单账号上限改成 1 个、别的几项改成不限，开着一个时再启动被拦下（session_limit）；_gui state 的 config.session_limits 是每一项现在的、默认的、最大的、能选的，按时间窗口算的带着窗口多长，ChatGPT、Gemini 的不跟着变" '[ $rc -eq 1 ] && [ "$sls_n1" -eq $((sls_n0 + 1)) ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"session_limit\" and \"单账号上限 1 个\" in e[\"message\"]" && cfgok "c[\"session_limits\"] == {\"claude_max\": 1, \"claude_gap\": 0, \"claude_acct\": 0, \"claude_burst\": 0, \"claude_global\": 0}" && printf "%s" "$sls0" | jok "(lambda s: s[\"max\"][\"value\"] == 10 and s[\"max\"][\"default\"] == 10 and s[\"max\"][\"max\"] == 99 and 0 in s[\"max\"][\"choices\"] and \"window\" not in s[\"max\"] and s[\"acct\"][\"window\"] == 60 and s[\"burst\"][\"window\"] == 10 and s[\"global\"][\"window\"] == 60 and s[\"global\"][\"max\"] == 999 and s[\"claude_max\"][\"value\"] == 5 and s[\"claude_max\"][\"default\"] == 5 and s[\"claude_acct\"][\"window\"] == 60)(d[\"config\"][\"session_limits\"])" && printf "%s" "$sls" | jok "(lambda s: s[\"claude_max\"][\"value\"] == 1 and s[\"claude_gap\"][\"value\"] == 0 and s[\"claude_gap\"][\"default\"] == 5 and s[\"max\"][\"value\"] == 10 and s[\"gap\"][\"value\"] == 3)(d[\"config\"][\"session_limits\"])"'
# 4.1.18 及以前只有不带 claude_ 的、三种工具一起用：那时改过的 Claude 照旧用它；以后改哪一组的只动那一组
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c["session_limits"] = {"max": 8}'; slo=$(gj state)
run cca session-limits max 12 >/dev/null 2>&1; slo2=$(run cca session-limits 2>&1)
ok "cca session-limits：4.1.18 及以前改过的（三种工具一起用一份）Claude 照旧用它；改 ChatGPT、Gemini 的那一项时 Claude 的留着原来的，写进 claude_max" 'printf "%s" "$slo" | jok "(lambda s: s[\"claude_max\"][\"value\"] == 8 and s[\"max\"][\"value\"] == 8 and s[\"claude_gap\"][\"value\"] == 5)(d[\"config\"][\"session_limits\"])" && cfgok "c[\"session_limits\"] == {\"max\": 12, \"claude_max\": 8}" && printf "%s" "$slo2" | grep -qE "^  claude_max +Claude 单账号同时运行的会话最多 8 个$" && printf "%s" "$slo2" | grep -qE "^  max +ChatGPT、Gemini 单账号同时运行的会话最多 12 个$"'
out=$(run cca session-limits claude_gap 61 2>&1); rc=$?
out2=$(run cca session-limits smooth 1 2>&1); rc2=$?
out3=$(runev cca session-limits default 2>&1); rc3=$?
ok "cca session-limits：超出范围的、不能调的项不改（说能填什么，退出码不是 0）；default 全部改回默认：config.json 里不再写 session_limits" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "gap（0～60）" && printf "%s" "$out" | grep -qF "Claude 的前面加 claude_" && printf "%s" "$out" | grep -qF "0 是不限" && [ $rc2 -ne 0 ] && [ $rc3 -eq 0 ] && printf "%s" "$out3" | grep -qF "已全部改回默认：Claude 单账号同时运行的会话最多 5 个；ChatGPT、Gemini 单账号同时运行的会话最多 10 个" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"session_limits\"" && cfgok "\"session_limits\" not in c"'
# 并行评审由谁评审（config.json 的 reviewer：Mac App 设置里的「并行评审」、手机经远程管理换的也是它；cca reviewer 自己的和会话里怎么评在 10f5）
rvw0=$(gj state); run cca reviewer codex:dave >/dev/null 2>&1; rvw1=$(gj state); rvwid=$(basename "$(ls -d "$H"/.cca/codex/accounts/dave-example-com-*)")
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c["reviewer"] = "agy:nobody-000000"'; rvw2=$(gj state)
run cca reviewer off >/dev/null 2>&1; rvw3=$(gj state)
ok "_gui state 的 config.reviewer：每项总在，没选时都是 null；选了的是工具、账号目录名、账号表的键和名字，用的模型、强度、快速模式（default 是没改过时的，choices 是能选的）；那个账号不在账号表里了：键和名字是 null" 'printf "%s" "$rvw0" | jok "has(d[\"config\"][\"reviewer\"], {\"tool\": None, \"id\": None, \"key\": None, \"name\": None, \"model\": None, \"effort\": None, \"fast\": None, \"default\": None, \"choices\": None})" && printf "%s" "$rvw1" | jok "(lambda r: has(r, {\"tool\": \"codex\", \"id\": \"$rvwid\", \"key\": \"dave@example.com\", \"name\": \"dave@example.com\", \"model\": \"gpt-6.3-astra\", \"effort\": \"xhigh\", \"fast\": True, \"default\": {\"model\": \"gpt-6.3-astra\", \"effort\": \"xhigh\", \"fast\": True}}) and r[\"model\"] in r[\"choices\"][\"models\"] and r[\"effort\"] in r[\"choices\"][\"efforts\"] and r[\"choices\"][\"fast\"] is True)(d[\"config\"][\"reviewer\"])" && printf "%s" "$rvw2" | jok "has(d[\"config\"][\"reviewer\"], {\"tool\": \"agy\", \"id\": \"nobody-000000\", \"key\": None, \"name\": None})" && printf "%s" "$rvw3" | jok "d[\"config\"][\"reviewer\"][\"tool\"] is None" && cfgok "\"reviewer\" not in c"'
fi
if sect 10g.cost after 10f.end; then
# 套餐档位的表：Claude 改 alice 的 oauthAccount（种类;额度档位;官方套餐名;应为 套餐|档位），用量缓存先挪开（它的 subscription_type 会顶替空的种类）
tier_of() { gj state | "$TESTBIN" val -f d=- -s "a1=$1" -s "a2=$2" 'a=next(a for a in d["tools"][int(a1)]["accounts"] if a["key"] == a2); a["plan"] + "|" + a["plan_tier"]'; }
cp "$AJ" "$T/alice.oa.bak"; [ ! -f "$AD/usage.json" ] || mv "$AD/usage.json" "$T/alice.usage.bak"; bad=""
while IFS=';' read -r ot tr nm want; do
	setoa "$AJ" "organizationType=$ot" "organizationRateLimitTier=$tr" "planDisplayName=$nm"
	got=$(tier_of 0 alice@example.com); [ "$got" = "$want" ] || bad="$bad [${ot};${tr};${nm} → ${got}，应为 ${want}]"
done <<'EOF'
claude_free;;;Free|entry
claude_pro;default_claude_ai;;Pro|standard
claude_max;default_claude_max_5x;;Max|advanced
claude_max;default_claude_max_20x;;Ultra|premium
claude_team;default_claude_ai;;Team|standard
claude_team;default_claude_max_5x;;Team Premium|advanced
claude_enterprise;default_claude_ai;;Enterprise|standard
claude_max;default_claude_max_20x;Ultra Plus;Ultra Plus|premium
claude_max;default_claude_max_5x;Ultra;Ultra|advanced
claude_max;;Ultra;Ultra|premium
claude_max;;;Max|advanced
claude_team;;Team Premium;Team Premium|advanced
;;Ultra;Ultra|premium
;;Max 20x;Max 20x|premium
;;Team Premium;Team Premium|advanced
;;Ultra Plus;Ultra Plus|
claude_zeta;;Zeta Plan;Zeta Plan|
EOF
ok "套餐档位（Claude）：先看种类和额度倍数（Max 20x 起 premium、Team 5x 起 advanced），倍数缺失才看官方的套餐名，名字认不出就不猜；冲突时种类和倍数赢${bad}" '[ -z "$bad" ]'
setoa "$AJ" organizationType=claude_max organizationRateLimitTier=default_claude_max_20x planDisplayName=Ultra; gj state > "$GF/state_tiers.json"
setoa "$AJ" emailAddress=other@example.com
ok "套餐档位：登录的不是这个账号时套餐和档位都是空的" '[ "$(tier_of 0 alice@example.com)" = "|" ]'
cp "$T/alice.oa.bak" "$AJ"; [ ! -f "$T/alice.usage.bak" ] || mv "$T/alice.usage.bak" "$AD/usage.json"
# ChatGPT：dave 的用量缓存里写原始套餐值（原始值;应为 套餐|档位）；最后一行是缓存里没有套餐，用登录信息里的（plus）
[ ! -f "$DD/usage.json" ] || mv "$DD/usage.json" "$T/dave.usage.bak"; bad=""
while IFS=';' read -r raw want; do
	"$TESTBIN" run -s "a2=$raw" 'print(json.dumps({"fetchedAtMs": int(time.time() * 1000), "utilization": {"plan": a2} if a2 else {}}), end="")' > "$DD/usage.json"
	got=$(tier_of 1 dave@example.com); [ "$got" = "$want" ] || bad="$bad [${raw} → ${got}，应为 ${want}]"
done <<'EOF'
free;Free|entry
go;Go|entry
plus;Plus|standard
team;Business|standard
business;Enterprise|standard
edu;Edu|standard
prolite;Pro 100|advanced
pro;Pro 200|advanced
PRO;Pro 200|advanced
self_serve_business_prolite;Business Premium|advanced
promax;Pro 500|premium
zz_future;Zz_future|
;Plus|standard
EOF
rm -f "$DD/usage.json"; [ ! -f "$T/dave.usage.bak" ] || mv "$T/dave.usage.bak" "$DD/usage.json"
ok "套餐档位（ChatGPT）：按原始套餐值查表（Pro 100 / 200 是 advanced，Pro 500 是 premium），表里没有的新套餐不猜；用量缓存里没有套餐时用登录信息里的${bad}" '[ -z "$bad" ]'
# 折合金额（PROTOCOL 2.2 的 cost、cost_total，3.5 的 cca cost sync --json）：共享的会话记录（~/.claude/projects、~/.codex/sessions）里每次请求的
# 用量按官方 API 的标价折算，按登录的账号身份（Claude 的 accountUuid、Codex id_token 的 chatgpt_user_id）认是谁的；App 定时跑 cca cost sync --json，
# _gui state 只读统计好的。alice 登录的身份换成 u-alice-0001，dave 的 id_token 里补上用户 id（假 codex 写的没有），这一段结束时还原
cp -p "$AJ" "$T/cost.aj.json"; cp -p "$DD/codex/auth.json" "$T/cost.dave.json"
setoa "$AJ" accountUuid=u-alice-0001
costreq() { "$TESTBIN" check -f "j=$H/.cca/cost/local.json" -s "a2=$1" 'sum(r[1] for r in j["acc"]["claude:u-alice-0001"].values()) == int(a2)' 2>/dev/null; }   # 统计好的 alice 有这么多次请求
costlog "$H" init dave "$DD/codex/auth.json"
out=$(gj state)
ok "_gui state：还没统计过：账号的 cost 是 null，cost_total 说还没统计；Claude、Codex 有这个功能（features.cost），官方账号和第三方 API 账号都 can.cost" 'printf "%s" "$out" | jok "has(d[\"cost_total\"][\"scan\"], {\"state\": \"never\", \"updated_epoch\": None}) and d[\"tools\"][0][\"features\"][\"cost\"] is True and d[\"tools\"][1][\"features\"][\"cost\"] is True and all(a[\"cost\"] is None and a[\"can\"][\"cost\"] is True for t in d[\"tools\"] for a in t[\"accounts\"]) and any(a[\"kind\"] == \"api\" for t in d[\"tools\"] for a in t[\"accounts\"])" && [ ! -e "$H/.cca/cost" ]'
ok "_gui hello：cost 是 1（App 据此定时运行 cca cost sync，读 state 里的 cost、cost_total）" 'gj hello | jok "d[\"cost\"] == 1"'
out=$(run cca cost sync --json 2>/dev/null </dev/null); rc=$?; printf '%s' "$out" > "$GF/cost_sync.json"
ok "cost sync --json：第一次全读会话记录，算进来 5 次请求（同一条回复写了两行的只算一次）；没开设备统计时不同步" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"version\"] == 1 and d[\"kind\"] == \"cost_sync\" and d[\"scan\"][\"state\"] == \"ready\" and d[\"scan\"][\"first\"] is True and d[\"scan\"][\"records\"] == 5 and isinstance(d[\"scan\"][\"updated_epoch\"], float) and has(d[\"sync\"], {\"state\": \"skipped\", \"message\": None, \"checked_epoch\": None, \"hubs\": []})"'
ok "统计好的只给自己读（cost/ 700，里面的文件 600），只有用量的数字，没有会话的内容" '[ "$(stat -f %Lp "$H/.cca/cost")" = 700 ] && [ "$(stat -f %Lp "$H/.cca/cost/local.json")" = 600 ] && [ "$(stat -f %Lp "$H/.cca/cost/scan.json")" = 600 ] && ! grep -rq SECRET-PROMPT-TEXT "$H/.cca/cost"'
s2=$(snap); out=$(gj state); printf '%s' "$out" > "$GF/state_cost.json"
ok "_gui state：alice 三次请求（一次没有标价）折合 0.02 美元、dave 0.053；只有这台设备（没开设备统计），按周 13 项、按天 30 项；读 state 不写文件" '[ "$(snap)" = "$s2" ] && printf "%s" "$out" | jok "(lambda a, x: a[\"summary\"][\"days_usd\"] == 0.02 and a[\"summary\"][\"requests\"] == 3 and a[\"summary\"][\"unpriced_requests\"] == 1 and a[\"unpriced_models\"] == [\"claude-new-9\"] and [(v[\"id\"], v[\"me\"]) for v in a[\"devices\"]] == [(cfg.get(\"device_id\") or \"local\", True)] and a[\"sync\"][\"state\"] == \"local_only\" and len(a[\"weeks\"]) == 13 and len(a[\"days\"]) == 30 and a[\"currency\"] == \"USD\" and x[\"summary\"][\"days_usd\"] == 0.053)(acct(0, \"alice@example.com\")[\"cost\"], acct(1, \"dave@example.com\")[\"cost\"])"'
ok "_gui state：cost_total 把各账号加起来、按工具分开；认不出是谁的（没有 session-owner 的旧会话）单列、不算进合计（counted 是 false：3.9.13 起；3.9.8～3.9.12 算了）；没有不在账号表里的账号（removed 是空的）" 'printf "%s" "$out" | jok "(lambda t: t[\"days_usd\"] == 0.073 and t[\"removed\"] == [] and t[\"by_tool\"][\"claude\"][\"days_usd\"] == 0.02 and t[\"by_tool\"][\"codex\"][\"days_usd\"] == 0.053 and has(t[\"unattributed\"], {\"days_usd\": 0.006, \"requests\": 1, \"claude_code\": None, \"claude_code_old\": False, \"app_hook\": \"off\", \"counted\": False}) and [w[\"code\"] for w in t[\"unattributed\"][\"why\"]] == [\"unknown\"] and t[\"scan\"][\"state\"] == \"ready\" and len(t[\"days\"]) == 30)(d[\"cost_total\"])"'
ok "_gui state：按天也有平均（average_day_usd、average_days；账号、设备都有，设备的平均按整个账号的那几周、那几天算）；cost_total.me 是各账号里这台设备的那一份（只有这台设备时和顶层一样）" 'printf "%s" "$out" | jok "(lambda t, a: set(t[\"me\"]) >= {\"current_usd\", \"weeks_usd\", \"average_usd\", \"average_day_usd\", \"days_usd\", \"today_usd\", \"weeks_cache_hit\", \"days_cache_hit\", \"days\", \"by_tool\", \"models\"} and all(t[\"me\"][k] == t[k] for k in t[\"me\"]) and \"average_day_usd\" in t and all(k in a[\"summary\"] for k in (\"average_day_usd\", \"average_days\")) and all(v[\"summary\"][k] == a[\"summary\"][k] for v in a[\"devices\"] for k in (\"average_weeks\", \"average_days\", \"average_day_usd\")))(d[\"cost_total\"], acct(0, \"alice@example.com\")[\"cost\"])"'
ok "_gui state：cost_total.devices（App 的设备菜单）只有这台设备（没开设备统计；id 是 config.json 的 device_id，没有时是 local），数字和 me 一样；账号里的设备都标着用过（used）" 'printf "%s" "$out" | jok "(lambda t: [(x[\"id\"], x[\"me\"], x[\"revoked\"], x[\"stale\"]) for x in t[\"devices\"]] == [(cfg.get(\"device_id\") or \"local\", True, False, False)] and all(t[\"devices\"][0][k] == t[\"me\"][k] for k in t[\"me\"]))(d[\"cost_total\"]) and all(x[\"used\"] is True for t in d[\"tools\"] for a in t[\"accounts\"] if a[\"cost\"] for x in a[\"cost\"][\"devices\"])"'
ok "_gui state：设备的诊断（PROTOCOL 2.2 的 devices[].diag）：这台设备的 cca 版本、命令行里最近用的 Claude Code（会话记录里没写版本：null）、认不出账号的原因（没有 session-owner、也没有会话开始的记录：unknown，没有条数）" 'printf "%s" "$out" | jok "(lambda g: set(g) >= {\"cca\", \"claude_code\", \"claude_code_old\", \"why\"} and g[\"cca\"] == \"$VER\" and g[\"claude_code\"] is None and g[\"claude_code_old\"] is False and [sorted(w) for w in g[\"why\"]] == [[\"claude_code\", \"code\", \"last_epoch\"]] and g[\"why\"][0][\"code\"] == \"unknown\" and isinstance(g[\"why\"][0][\"last_epoch\"], float))(acct(0, \"alice@example.com\")[\"cost\"][\"devices\"][0][\"diag\"])"'
ok "_gui state：按模型（3.6.8 起，PROTOCOL 2.2 的 models）：alice 三个模型（名字小写、去掉 [1m]；没有标价的只计请求数，排在最后；价格表里还没有的新版本按同系列的估算，带 priced_as），加起来是合计；账号的、设备的都带 tokens（只有这台设备：设备的和账号的一样）；cost_total、me、设备菜单的也有（只有这台设备时一样）" 'printf "%s" "$out" | jok "(lambda a, t: sorted(m[\"model\"] for m in a[\"models\"]) == [\"claude-new-9\", \"claude-opus-5-5\", \"claude-sonnet-5-4\"] and [(m[\"model\"], m.get(\"priced_as\")) for m in a[\"models\"]] == [(\"claude-sonnet-5-4\", \"claude-sonnet-5\"), (\"claude-opus-5-5\", None), (\"claude-new-9\", None)] and a[\"models\"][0][\"weeks\"][\"usd\"] == 0.014 and [(m[\"model\"], m[\"weeks\"][\"usd\"], m[\"weeks\"][\"requests\"], m[\"weeks\"][\"unpriced_requests\"]) for m in a[\"models\"]][-1] == (\"claude-new-9\", 0, 1, 1) and sum(m[\"weeks\"][\"requests\"] for m in a[\"models\"]) == 3 and abs(sum(m[\"weeks\"][\"usd\"] for m in a[\"models\"]) - a[\"summary\"][\"weeks_usd\"]) < 0.0101 and all(set(m[x][\"tokens\"]) >= {\"input\", \"output\", \"cache_read\", \"cache_write\"} for m in a[\"models\"] for x in (\"weeks\", \"days\")) and a[\"devices\"][0][\"models\"] == a[\"models\"] and sorted(m[\"model\"] for m in t[\"models\"]) == [\"claude-new-9\", \"claude-opus-5-5\", \"claude-sonnet-5-4\", \"gpt-6-astra\"] and t[\"me\"][\"models\"] == t[\"models\"] == t[\"devices\"][0][\"models\"])(acct(0, \"alice@example.com\")[\"cost\"], d[\"cost_total\"])"'
ok "_gui state：认不出是谁的那些（3.6.8 起 unattributed.cost，所有设备的；没开设备统计时只有这台设备）：和账号的一样的样子，按日历周切、按模型，诊断是这台设备的；不算进合计（3.9.13 起 counted 是 false）；unsynced 是空的" 'printf "%s" "$out" | jok "(lambda u, a: u[\"counted\"] is False and u[\"unsynced\"] == [] and u[\"cost\"][\"summary\"][\"days_usd\"] == 0.006 and u[\"cost\"][\"summary\"][\"requests\"] == 1 and [(v[\"id\"], v[\"me\"]) for v in u[\"cost\"][\"devices\"]] == [(cfg.get(\"device_id\") or \"local\", True)] and len(u[\"cost\"][\"weeks\"]) == 13 and {w[\"basis\"] for w in u[\"cost\"][\"weeks\"]} == {\"calendar\"} and len(u[\"cost\"][\"days\"]) == 30 and u[\"cost\"][\"sync\"][\"state\"] == a[\"sync\"][\"state\"] and u[\"cost\"][\"sync\"][\"missing\"] == [] and [(m[\"model\"], m[\"weeks\"][\"requests\"]) for m in u[\"cost\"][\"models\"]] == [(\"claude-opus-5-5\", 1)] and u[\"cost\"][\"devices\"][0][\"diag\"] == a[\"devices\"][0][\"diag\"])(d[\"cost_total\"][\"unattributed\"], acct(0, \"alice@example.com\")[\"cost\"])"'
ok "_gui state：缓存命中率（3.7.6 起，PROTOCOL 2.2 的 weeks_cache_hit、days_cache_hit、models[].cache_hit）：缓存读 ÷（输入 + 缓存读 + 缓存写），各项的 token 先加起来再算；dave 的 Codex 进 10000（缓存 8000）是 0.8，alice、认不出是谁的没有缓存读是 0，cost_total 是 8000 / 13010（认不出是谁的那 1000 输入不算）；设备、按模型、按工具、me 的也有" 'printf "%s" "$out" | jok "(lambda a, x, t: a[\"summary\"][\"weeks_cache_hit\"] == 0.0 and a[\"summary\"][\"days_cache_hit\"] == 0.0 and x[\"summary\"][\"days_cache_hit\"] == 0.8 and x[\"devices\"][0][\"summary\"][\"weeks_cache_hit\"] == 0.8 and [(m[\"model\"], m[\"weeks\"][\"cache_hit\"], m[\"days\"][\"cache_hit\"]) for m in x[\"models\"]] == [(\"gpt-6-astra\", 0.8, 0.8)] and t[\"weeks_cache_hit\"] == 0.6149 and t[\"days_cache_hit\"] == 0.6149 and t[\"by_tool\"][\"codex\"][\"days_cache_hit\"] == 0.8 and t[\"by_tool\"][\"claude\"][\"weeks_cache_hit\"] == 0.0 and t[\"me\"][\"days_cache_hit\"] == 0.6149 and t[\"unattributed\"][\"cost\"][\"summary\"][\"days_cache_hit\"] == 0.0)(acct(0, \"alice@example.com\")[\"cost\"], acct(1, \"dave@example.com\")[\"cost\"], d[\"cost_total\"])"'
ok "_gui state：每个会话的用量（PROTOCOL 2.2 的 cost_sessions，只在这台设备上、不同步）：各工具的会话放在一起，最后一条回复新的在前：alice 的 s-cost-1（3 次请求，一次没有标价；按模型最多 3 个，估算的带 priced_as）、dave 的 Codex 会话（命中率 0.8）、认不出是谁的旧会话（账号、邮箱是 null）；会话记录里没写目录：cwd 是 null；金额和账号的对得上；session-usage.json 600，经 Team 同步的 local.json 里没有会话" 'printf "%s" "$out" | jok "(lambda s, a, x, u: [(v[\"tool\"], v[\"id\"], v[\"requests\"], v[\"unpriced_requests\"], v[\"cwd\"], [(w[\"account\"], w[\"email\"], w[\"requests\"]) for w in v[\"accounts\"]]) for v in s] == [(\"claude\", \"s-cost-1\", 3, 1, None, [(a[\"key\"], \"alice@example.com\", 3)]), (\"codex\", \"th-cost\", 1, 0, None, [(x[\"key\"], \"dave@example.com\", 1)]), (\"claude\", \"s-cost-0\", 1, 0, None, [(None, None, 1)])] and abs(s[0][\"usd\"] - a[\"cost\"][\"summary\"][\"days_usd\"]) < 0.0011 and abs(s[1][\"usd\"] - x[\"cost\"][\"summary\"][\"days_usd\"]) < 0.0011 and abs(s[2][\"usd\"] - u) < 0.0011 and s[1][\"cache_hit\"] == 0.8 and has(s[1][\"tokens\"], {\"input\": 2000, \"output\": 500, \"cache_read\": 8000, \"cache_write\": 0}) and [(m[\"model\"], m.get(\"priced_as\")) for m in s[0][\"models\"]] == [(\"claude-sonnet-5-4\", \"claude-sonnet-5\"), (\"claude-opus-5-5\", None), (\"claude-new-9\", None)] and abs(s[0][\"last_epoch\"] - s[0][\"first_epoch\"] - 169200) <= 1 and s[0][\"gap_usd\"] == 0)(d[\"cost_sessions\"], acct(0, \"alice@example.com\"), acct(1, \"dave@example.com\"), d[\"cost_total\"][\"unattributed\"][\"days_usd\"])" && [ "$(stat -f %Lp "$H/.cca/cost/session-usage.json")" = 600 ] && ! grep -q s-cost "$H/.cca/cost/local.json"'
ok "_gui state：按金额挑的会话用量（cost_sessions_by_usd，会话用量页的「按金额」）：同样这几个会话（每种工具都不到 100 个）、每一项和 cost_sessions 里的一模一样，金额多的在前" 'printf "%s" "$out" | jok "(lambda s, u: len(u) == len(s) == 3 and all(x in s for x in u) and all(a[\"usd\"] >= b[\"usd\"] for a, b in zip(u, u[1:])))(d[\"cost_sessions\"], d[\"cost_sessions_by_usd\"])"'
costlog "$H" more
run CCA_COST= CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1
for i in $(seq 1 300); do costreq 4 && break; sleep 0.1; done   # 后台优先级起的（spawn_background：只用能效核），全量时几十节同时跑，10 秒不一定轮得到它
ok "命令行会话结束后在后台统计一次（cca _cost-sync，最多 5 分钟一次）：新的请求算进来了" 'costreq 4 && [ -f "$H/.cca/cost/last" ] && gj state | jok "acct(0, \"alice@example.com\")[\"cost\"][\"summary\"][\"requests\"] == 4"'
"$TESTBIN" touch-ago "$H/.cca/cost/last" 60   # 上次起是 1 分钟以前
run CCA_COST= CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1
ok "后台统计最多 5 分钟一次：1 分钟以前起过就不再起" '[ $(( $(date +%s) - $(stat -f %m "$H/.cca/cost/last") )) -ge 50 ]'
# --- 在终端里看（cca [codex|agy] cost，辅助程序的 cost-show；docs/dev/cost.md「在终端里看」）：数字就是 _gui state 的那一份；表格的样子、
# 窄终端、按天、只有补上的用量在 tests/cost_view.rs 的 terminal_view。这里是 bash 那一层：参数、账号、三种工具、只读、--json、退出码
s2=$(snap); n_cx=$(grep -c . codex.log); out=$(run COLUMNS=120 cca cost 2>&1); rc=$?
ok "cca cost：Claude 的官方账号一个一行（alice 没有别名，只写邮箱；4 次请求）、按模型的（估算的新模型标 ≈ 并说一句、没有公开价格的照写）、说明；只读；第三方 API 账号也列（kimi 还没有记录）" '[ $rc -eq 0 ] && [ "$(snap)" = "$s2" ] && printf "%s\n" "$out" | head -n 1 | grep -q "^Claude 账号的折合金额（按周）· " && printf "%s" "$out" | grep -qE "^alice@example\.com +[^ ]+ +[^ ]+ +4 " && printf "%s" "$out" | grep -qxF "按模型 · 近 12 周" && printf "%s" "$out" | grep -q "^claude-sonnet-5-4 .*≈ " && printf "%s" "$out" | grep -qF "检测到新模型 claude-sonnet-5-4：cca 的价格表中还没有它，暂按 claude-sonnet-5 的价格估算（≈）" && printf "%s" "$out" | grep -q "^claude-new-9 .*没有公开价格" && printf "%s" "$out" | grep -qE "^还没有记录：(.*、)?kimi(、.*)?。$" && printf "%s\n" "$out" | tail -n 1 | grep -q "^按 Anthropic 官方 API 的价格折算（价格表 "'
out=$(run COLUMNS=120 cca cost alice --days 2>&1); rc=$?
ok "cca cost 账号 --days：这个账号每天一行（开始有记录的那天标 *、说一句；以前的不列）、按模型的、从哪天开始有记录" '[ $rc -eq 0 ] && printf "%s\n" "$out" | head -n 1 | grep -q "^alice@example\.com 的折合金额（按天）· " && printf "%s\n" "$out" | sed -n 2p | grep -q "^今天 .* · 近 30 天合计 " && printf "%s" "$out" | grep -q "^今天 " && printf "%s" "$out" | grep -q " \*  " && printf "%s" "$out" | grep -qxF "* 这一项开始时还没有记录，可能偏小" && printf "%s" "$out" | grep -qxF "按模型 · 近 30 天" && [ "$(printf "%s\n" "$out" | grep -c " 周[一二三四五六日]")" -le 3 ] && printf "%s" "$out" | grep -qE "^从 .*开始有记录。$"'
run cca cost --json > "$T/cost_show.json" 2>/dev/null; rc=$?; gj state > "$T/cost_state.json"
ok "cca cost --json（给脚本，PROTOCOL 3.5）：就是 _gui state 里这几个账号的 cost 和 cost_total" '[ $rc -eq 0 ] && "$TESTBIN" check -f "s=$T/cost_show.json" -f "g=$T/cost_state.json" "s[\"version\"] == 1 and s[\"kind\"] == \"cost\" and s[\"tool\"] == \"claude\" and s[\"cost_total\"] == g[\"cost_total\"] and len(s[\"accounts\"]) > 0 and [(a[\"email\"], a[\"cost\"]) for a in s[\"accounts\"]] == [(a[\"email\"], a[\"cost\"]) for t in g[\"tools\"] if t[\"id\"] == \"claude\" for a in t[\"accounts\"] if a[\"can\"][\"cost\"]]"'
out=$(run COLUMNS=120 cca codex cost 2>&1); rc=$?; out2=$(run COLUMNS=120 cca agy cost 2>&1); rc2=$?
ok "cca codex cost、cca agy cost：ChatGPT 的账号（dave 一行，按 OpenAI 的价格）；Gemini 的账号前面删掉了：说还没有；不当成启动参数交给 codex" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && printf "%s\n" "$out" | head -n 1 | grep -q "^ChatGPT 账号的折合金额（按周）· " && printf "%s" "$out" | grep -qE "^dave( |@)" && printf "%s" "$out" | grep -q "^gpt-6-astra " && printf "%s\n" "$out" | tail -n 1 | grep -q "^按 OpenAI 官方 API 的价格折算" && printf "%s\n" "$out2" | head -n 1 | grep -q "^Gemini 账号的折合金额（按周）" && printf "%s" "$out2" | grep -qxF "还没有 Gemini 的账号（cca agy add）。" && [ "$(grep -c . codex.log)" = "$n_cx" ]'
out=$(run cca cost kimi 2>&1); rc=$?; out2=$(run cca cost nobody-here 2>&1); rc2=$?; out3=$(run cca cost --weekly 2>&1); rc3=$?; out4=$(run cca cost -h 2>&1); rc4=$?
ok "cca cost 第三方 API 账号：和官方账号一样看（kimi 还没有记录）；不认识的账号、参数说清楚，不出表格；-h 说用法" '[ $rc -eq 0 ] && printf "%s\n" "$out" | head -n 1 | grep -q "^kimi 的折合金额（按周）· " && printf "%s" "$out" | grep -qxF "还没有记录：用 Claude Code 工作后会显示在这里。" && [ $rc2 -ne 0 ] && ! printf "%s" "$out2" | grep -q "的折合金额（按" && [ $rc3 -ne 0 ] && printf "%s" "$out3" | grep -qF "不认识的参数: --weekly（用法: cca cost [账号…] [--days] [--json]（另有 cca cost sessions | sync | hook | line | review））" && [ $rc4 -eq 0 ] && printf "%s" "$out4" | grep -qF "用法: cca cost [账号…] [--days] [--json]"'
# --- 每个会话的用量（cca [codex|agy] cost sessions，辅助程序的 cost-sessions；docs/dev/cost.md「每个会话的用量」）：数字就是 _gui state 的
# cost_sessions；表格的样子、窄终端、目录、用过几个账号的会话在 tests/cost_view.rs 的 sessions_index。这里是 bash 那一层：参数、账号、三种工具、只读、--json、退出码
s2=$(snap); out=$(run COLUMNS=160 cca cost sessions 2>&1); rc=$?
ok "cca cost sessions：这台设备上 Claude 的会话用量，一个会话一行，最后一条回复新的在前（alice 的；认不出是谁的写「无法识别账号」）；金额最多的模型，估算的新模型金额标 ≈ 并说一句；会话记录里没写目录就没有目录那一列；只读" '[ $rc -eq 0 ] && [ "$(snap)" = "$s2" ] && printf "%s\n" "$out" | head -n 1 | grep -q "^Claude 账号的会话用量（这台设备，近 30 天）· " && printf "%s\n" "$out" | sed -n 2p | grep -qE "^最后使用 +账号 +金额 +请求 " && printf "%s\n" "$out" | sed -n 3p | grep -qE " alice@example\.com +≈ .* claude-sonnet-5-4$" && printf "%s\n" "$out" | sed -n 4p | grep -q " 无法识别账号 " && printf "%s" "$out" | grep -qxF "检测到新模型 claude-sonnet-5-4：cca 的价格表中还没有它，暂按 claude-sonnet-5 的价格估算（≈）" && printf "%s\n" "$out" | tail -n 1 | grep -q "^按 Anthropic 官方 API 的价格折算" && ! printf "%s" "$out" | grep -q dave'
out=$(run COLUMNS=160 cca cost sessions alice 2>&1); rc=$?; out2=$(run COLUMNS=160 cca cost sessions --limit 1 2>&1); rc2=$?
ok "cca cost sessions 账号：只列用过这个账号的会话；--limit 1：只列最新的那个，说还有几个没列出、怎么列全" '[ $rc -eq 0 ] && printf "%s\n" "$out" | head -n 1 | grep -q "^alice@example\.com 的会话用量（这台设备，近 30 天）· " && printf "%s\n" "$out" | sed -n 3p | grep -q " alice@example\.com " && ! printf "%s" "$out" | grep -q "无法识别账号" && [ $rc2 -eq 0 ] && printf "%s\n" "$out2" | sed -n 3p | grep -q " alice@example\.com " && ! printf "%s" "$out2" | grep -q "无法识别账号" && printf "%s" "$out2" | grep -qxF "还有 1 个会话没列出（--limit 2 列出全部）。"'
run cca cost sessions --json > "$T/cost_sessions.json" 2>/dev/null; rc=$?; gj state > "$T/cost_sessions_state.json"
ok "cca cost sessions --json（给脚本，PROTOCOL 3.5）：sessions 就是 _gui state 的 cost_sessions 里 Claude 的那几个（alice 的 4 次请求在前），more 是没列出的个数" '[ $rc -eq 0 ] && "$TESTBIN" check -f "s=$T/cost_sessions.json" -f "g=$T/cost_sessions_state.json" "s[\"version\"] == 1 and s[\"kind\"] == \"cost_sessions\" and s[\"tool\"] == \"claude\" and s[\"more\"] == 0 and s[\"sessions\"] == [x for x in g[\"cost_sessions\"] if x[\"tool\"] == \"claude\"] and [(x[\"id\"], x[\"requests\"]) for x in s[\"sessions\"]] == [(\"s-cost-1\", 4), (\"s-cost-0\", 1)]"'
run cca cost sessions --sort usd --json > "$T/cost_sessions_usd.json" 2>/dev/null; rc=$?; out=$(run COLUMNS=160 cca cost sessions --sort usd 2>&1); rc2=$?
ok "cca cost sessions --sort usd：近 30 天的会话里金额多的在前（_gui state 的 cost_sessions_by_usd 里 Claude 的那几个），标题说金额多的在前；--json 的 sort 写着 usd（默认 time）" '[ $rc -eq 0 ] && "$TESTBIN" check -f "s=$T/cost_sessions_usd.json" -f "g=$T/cost_sessions_state.json" -f "t=$T/cost_sessions.json" "s[\"sort\"] == \"usd\" and t[\"sort\"] == \"time\" and s[\"sessions\"] == [x for x in g[\"cost_sessions_by_usd\"] if x[\"tool\"] == \"claude\"] and len(s[\"sessions\"]) == 2" && [ $rc2 -eq 0 ] && printf "%s\n" "$out" | head -n 1 | grep -q "^Claude 账号的会话用量（这台设备，近 30 天，金额多的在前）· "'
out=$(run COLUMNS=160 cca codex cost sessions 2>&1); rc=$?; out2=$(run COLUMNS=160 cca agy cost sessions 2>&1); rc2=$?
ok "cca codex cost sessions：dave 的 Codex 会话一行（命中率 80%，gpt-6-astra）；cca agy cost sessions：近 30 天没有会话时说一句" '[ $rc -eq 0 ] && printf "%s\n" "$out" | head -n 1 | grep -q "^ChatGPT 账号的会话用量（这台设备，近 30 天）· " && printf "%s\n" "$out" | sed -n 3p | grep -qE " dave.* 80% +gpt-6-astra$" && [ -z "$(printf "%s\n" "$out" | sed -n 4p)" ] && [ $rc2 -eq 0 ] && printf "%s" "$out2" | grep -qxF "近 30 天这台设备上还没有 Antigravity 的会话。"'
out=$(run cca cost sessions kimi 2>&1); rc=$?; out2=$(run cca cost sessions --limit 0 2>&1); rc2=$?; out3=$(run cca cost sessions --sideways 2>&1); rc3=$?; out4=$(run cca codex cost sessions --limit 2>&1); rc4=$?; out5=$(run cca cost sessions --sort cost 2>&1); rc5=$?
ok "cca cost sessions 第三方 API 账号：和官方账号一样看（kimi 近 30 天没有会话：说一句）；--limit 不是正整数、--sort 不是 time 或 usd、不认识的参数：说用法；都不出表格" '[ $rc -eq 0 ] && printf "%s\n" "$out" | head -n 1 | grep -q "^kimi 的会话用量（这台设备，近 30 天）· " && printf "%s" "$out" | grep -qxF "近 30 天这台设备上还没有这个账号的会话。" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -qF -- "--limit 要大于 0" && [ $rc3 -ne 0 ] && printf "%s" "$out3" | grep -qF "不认识的参数: --sideways（用法: cca cost sessions [账号…] [--limit N] [--sort time|usd] [--json]）" && [ $rc4 -ne 0 ] && printf "%s" "$out4" | grep -qF -- "--limit 后面要写个数（用法: cca codex cost sessions" && [ $rc5 -ne 0 ] && printf "%s" "$out5" | grep -qF -- "--sort 后面写 time（最后使用的在前）或 usd（金额多的在前）（用法: cca cost sessions" && ! printf "%s%s%s%s" "$out2" "$out3" "$out4" "$out5" | grep -q "会话用量"'
# --- 会话的标题和并行评审（PROTOCOL 2.2 的 cost_sessions 的 topic、reviewed、review_of 和顶层的 reviews）：s-cost-1 的会话记录里补上 Claude Code 起的
# 标题，再照接收进程写的样子放一份评审的记录（review/log/<会话>.json；真的评审在 10f5、tests/review.rs），dave 的那个 Codex 会话当成评审自己的对话
printf '%s\n' '{"type":"ai-title","aiTitle":"给登录页加上短信验证码","sessionId":"s-cost-1"}' >> "$H/.claude/projects/-cost/s-cost-1.jsonl"
rvt=$(date +%s); mkdir -p "$H/.cca/review/log"
printf '{"v":1,"topic":"给登录页加上短信验证码","cwd":"/w/app","account":"%s","name":"alice@example.com","at":%s,"by":[{"tool":"codex","id":"%s","name":"dave@example.com","thread":"th-cost","model":"gpt-6.3-astra","effort":"xhigh","fast":true,"count":3,"found":1,"rounds":[[%s,40,"found",2,1],[%s,60,"ok",0,0]]}]}' \
	"$(basename "$AD")" "$((rvt - 60))" "$(basename "$DD")" "$((rvt - 600))" "$((rvt - 60))" > "$H/.cca/review/log/s-cost-1.json"
run cca cost sync --json >/dev/null 2>&1 </dev/null; s2=$(snap); out=$(gj state); printf '%s' "$out" > "$GF/state_review.json"
ok "_gui state：会话的标题（topic：会话记录里的 ai-title，没有的是 null）；评审过的会话（reviews：请过谁、用什么模型、最后几次的结果）；被评审的 Claude Code 会话带 reviewed，评审自己的对话带 review_of（自己的 topic 是 null，目录写被评审的会话的）；两处都说被评审的是哪种工具的（tool：记录里没写的是旧版记下的 Claude Code 的会话）；读 state 不写文件" '[ "$(snap)" = "$s2" ] && printf "%s" "$out" | jok "(lambda s, r: s[\"s-cost-1\"][\"topic\"] == \"给登录页加上短信验证码\" and has(s[\"s-cost-1\"][\"reviewed\"], {\"count\": 3, \"found\": 1, \"last\": \"ok\"}) and \"review_of\" not in s[\"s-cost-1\"] and s[\"s-cost-0\"][\"topic\"] is None and \"reviewed\" not in s[\"s-cost-0\"] and has(s[\"th-cost\"][\"review_of\"], {\"session\": \"s-cost-1\", \"tool\": \"claude\", \"topic\": \"给登录页加上短信验证码\"}) and s[\"th-cost\"][\"topic\"] is None and s[\"th-cost\"][\"cwd\"] == \"/w/app\" and len(r) == 1 and has(r[0], {\"session\": \"s-cost-1\", \"tool\": \"claude\", \"topic\": \"给登录页加上短信验证码\", \"cwd\": \"/w/app\", \"account\": \"alice@example.com\", \"name\": \"alice@example.com\"}) and len(r[0][\"by\"]) == 1 and has(r[0][\"by\"][0], {\"tool\": \"codex\", \"account\": \"dave@example.com\", \"session\": \"th-cost\", \"model\": \"gpt-6.3-astra\", \"effort\": \"xhigh\", \"fast\": True, \"count\": 3, \"found\": 1}) and [(x[\"result\"], x[\"confirmed\"], x[\"suspects\"]) for x in r[0][\"by\"][0][\"rounds\"]] == [(\"found\", 2, 1), (\"ok\", 0, 0)])({x[\"id\"]: x for x in d[\"cost_sessions\"]}, d[\"reviews\"])"'
out=$(run COLUMNS=160 cca cost sessions 2>&1); out2=$(run COLUMNS=160 cca codex cost sessions 2>&1); out3=$(run cca reviewer log 2>&1); rc=$?; run cca reviewer log --json > "$T/review_log.json" 2>/dev/null; rc2=$?
ok "cca cost sessions：有标题的多一列「内容」，评审自己的对话写评的是哪个会话；cca reviewer log：一个会话下面是请过的评审、各自评的结果，--json 的 sessions 就是 _gui state 的 reviews" 'printf "%s\n" "$out" | sed -n 2p | grep -qE "^最后使用 +账号 +内容 +金额 +请求 " && printf "%s\n" "$out" | sed -n 3p | grep -qE " alice@example\.com +给登录页加上短信验证码 " && printf "%s\n" "$out2" | sed -n 3p | grep -qE " dave.* 评审：给登录页加上短信验证码 " && [ $rc -eq 0 ] && printf "%s" "$out3" | grep -qxF "给登录页加上短信验证码" && printf "%s" "$out3" | grep -qF "Codex（dave@example.com）  gpt-6.3-astra · xhigh · Fast：评了 3 次，1 次有问题" && printf "%s" "$out3" | grep -qE " 有问题（2 条，另有 1 条待核实）$" && [ $rc2 -eq 0 ] && "$TESTBIN" check -f "l=$T/review_log.json" -f "g=$GF/state_review.json" "l[\"version\"] == 1 and l[\"kind\"] == \"review_log\" and l[\"sessions\"] == g[\"reviews\"]"'
rm -rf "$H/.cca/review"
# --- Claude App 里的 Code 会话记下账号（cca cost hook，PROTOCOL 3.5）：共享的 ~/.claude/settings.json 里加一条 SessionStart hook，
# App 里的会话开始时 cca _session-start --desktop 把会话 id 和 App 登录的账号（CLAUDE_CODE_ACCOUNT_UUID）记进 cost/desktop-sessions.jsonl。
# 统计时照记录认账号在 tests/cost_view.rs 的 desktop_marks（这里真算进 alice 的话，下面几条照 alice 4 次请求、0.026 美元算的都要改）
cp "$H/.claude/settings.json" "$T/settings.hook.bak"
out=$(run cca cost hook 2>&1); rc=$?
ok "cca cost hook：说现在关着、怎么打开" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "关着" && printf "%s" "$out" | grep -qF "cca cost hook on"'
out=$(runev cca cost hook on 2>/dev/null); rc=$?
ok "cost hook on（界面 App 这样调：非交互）：先要同意（consent 的 cost_hook，范围为空、默认同意，说了怎么去掉），共享的设置没动" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"cost_hook\" and e[\"scope\"] == \"\" and e[\"grant\"] == \"cost_hook\" and e[\"default\"] == \"yes\" and \"cca cost hook off\" in e[\"detail\"]" && cmp -s "$H/.claude/settings.json" "$T/settings.hook.bak"'
out=$(runev CCA_GRANT=cost_hook cca cost hook on 2>/dev/null); rc=$?
hookcmd=$("$TESTBIN" val -f "j=$H/.claude/settings.json" '[h["command"] for g in j["hooks"]["SessionStart"] for h in g["hooks"] if "_session-start --desktop" in h["command"]][0]' 2>/dev/null)
ok "同意了再跑：加上了（result 的 cost_hook），原来的设置都还在；hook 只在 Claude App 里的会话（CLAUDE_CODE_ENTRYPOINT 是 claude-desktop）回调 cca；_gui state 的 app_hook 是 on" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"cost_hook\"" && printf "%s" "$hookcmd" | grep -qF "\"\$CLAUDE_CODE_ENTRYPOINT\" = claude-desktop" && printf "%s" "$hookcmd" | grep -qF " _session-start --desktop" && "$TESTBIN" check -f "a=$H/.claude/settings.json" -f "b=$T/settings.hook.bak" "{k: v for k, v in a.items() if k != \"hooks\"} == {k: v for k, v in b.items() if k != \"hooks\"}" && gj state | jok "d[\"cost_total\"][\"unattributed\"][\"app_hook\"] == \"on\""'
printf '{"session_id":"s-desk-1","source":"startup"}' | run CLAUDE_CODE_ENTRYPOINT=cli CLAUDE_CODE_ACCOUNT_UUID=u-alice-0001 /bin/sh -c "$hookcmd" > "$T/hook.out" 2>&1; rc1=$?
rc2=1; [ ! -e "$H/.cca/cost/desktop-sessions.jsonl" ] && rc2=0
printf '{"session_id":"s-desk-1","source":"startup"}' | run CLAUDE_CODE_ENTRYPOINT=claude-desktop CLAUDE_CODE_ACCOUNT_UUID=u-alice-0001 /bin/sh -c "$hookcmd" >> "$T/hook.out" 2>&1; rc=$?
ok "hook：命令行里的会话什么都不做；Claude App 里的会话开始时把会话 id 和 App 登录的账号记进 cost/desktop-sessions.jsonl（600），什么都不说、总是成功" '[ $rc1 -eq 0 ] && [ $rc2 -eq 0 ] && [ $rc -eq 0 ] && [ ! -s "$T/hook.out" ] && [ "$(stat -f %Lp "$H/.cca/cost/desktop-sessions.jsonl")" = 600 ] && "$TESTBIN" check -s "a1=$H/.cca/cost/desktop-sessions.jsonl" "r=[json.loads(l) for l in open(a1)]; [(x[\"sid\"], x[\"uuid\"]) for x in r] == [(\"s-desk-1\", \"u-alice-0001\")]"'
out=$(runev cca cost hook off 2>/dev/null); rc=$?
ok "cost hook off：不用同意，去掉了（result 的 cost_hook），共享的设置回到原样；再去一次：本来就没有；_gui state 的 app_hook 是 off" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"cost_hook\"" && "$TESTBIN" check -f "j1=$H/.claude/settings.json" -f "j2=$T/settings.hook.bak" "j1 == j2" && run cca cost hook off 2>&1 | grep -qF "本来就没有" && gj state | jok "d[\"cost_total\"][\"unattributed\"][\"app_hook\"] == \"off\""'
run CCA_GRANT=cost_hook cca cost hook on >/dev/null 2>&1   # 下面关掉折合金额：统计时顺手去掉它
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c["cost"]=False'
out=$(runev cca cost sync --json 2>/dev/null); rc=$?; out2=$(gj state)
ok "config.json 里写着 \"cost\": false：cost sync 不统计（退出码 2，fail 事件 cost_off），_gui state 没有折合金额" '[ $rc -eq 2 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cost_off\"" && printf "%s" "$out2" | jok "d[\"cost_total\"] is None and d[\"cost_sessions\"] is None and d[\"cost_sessions_by_usd\"] is None and all(a[\"cost\"] is None and a[\"can\"][\"cost\"] is False for t in d[\"tools\"] for a in t[\"accounts\"])"'
out=$(runev cca cost 2>&1); rc=$?
ok "关掉了折合金额：cca cost 说关掉了（退出码 2，fail 事件 cost_off），不出表格" '[ $rc -eq 2 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cost_off\"" && printf "%s" "$out" | grep -qF "折合金额关掉了（config.json 里写着 \"cost\": false）" && ! printf "%s" "$out" | grep -q "账号的折合金额"'
out=$(runev cca cost sessions 2>&1); rc=$?
ok "关掉了折合金额：cca cost sessions 也说关掉了（退出码 2，fail 事件 cost_off），不出表格" '[ $rc -eq 2 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cost_off\"" && printf "%s" "$out" | grep -qF "折合金额关掉了（config.json 里写着 \"cost\": false）" && ! printf "%s" "$out" | grep -q "会话用量"'
ok "关掉了折合金额：这次统计顺手去掉了 cca cost hook 加的 hook" '! grep -qF "_session-start --desktop" "$H/.claude/settings.json"'
out=$(runev CCA_GRANT=cost_hook cca cost hook on 2>/dev/null); rc=$?
ok "关掉了折合金额：cost hook on 不打开（fail 事件 cost_off），什么都不改" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cost_off\"" && ! grep -qF "_session-start --desktop" "$H/.claude/settings.json"'
# 关掉以后 App 不再跑 cost sync：会话结束时 cca 在后台起的那一次（cca _cost-sync）不统计，只去掉还在的 hook
"$TESTBIN" edit -s "a2=$hookcmd" --indent 2 "j=$H/.claude/settings.json" 'j.setdefault("hooks", {}).setdefault("SessionStart", []).append({"hooks": [{"type": "command", "command": a2, "timeout": 10}]})'
"$TESTBIN" touch-ago "$H/.cca/cost/last" 600
hk_scan=$(stat -f %m "$H/.cca/cost/scan.json")
run CCA_COST= CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1
for i in $(seq 1 100); do grep -qF "_session-start --desktop" "$H/.claude/settings.json" || break; sleep 0.1; done
ok "关掉了折合金额：会话结束后在后台起的那一次不统计，去掉了还在的 hook（关掉以后 App 不再跑 cost sync）" '! grep -qF "_session-start --desktop" "$H/.claude/settings.json" && [ "$(stat -f %m "$H/.cca/cost/scan.json")" = "$hk_scan" ]'
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c.pop("cost")'
for i in $(seq 1 50); do [ -f "$H/.cca/cost/worker.json" ] || break; sleep 0.1; done   # 后台的统计跑完了（跑完删掉 worker.json）
mv "$H/.cca/cost" "$T/cost.dir"; : > "$H/.cca/cost"
out=$(runev cca cost sync --json 2>/dev/null); rc=$?
rm -f "$H/.cca/cost"; mv "$T/cost.dir" "$H/.cca/cost"
ok "统计不成（~/.cca/cost 不是目录）：退出码 1，fail 事件 cost_unavailable，stdout 不出 JSON" '[ $rc -eq 1 ] && [ -z "$out" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cost_unavailable\""'
cp -p "$T/cost.aj.json" "$AJ"; cp -p "$T/cost.dave.json" "$DD/codex/auth.json"
fi
if sect 10g2 after 10c; then
# 10g2. 状态栏里的本次金额（docs/dev/cost.md「状态栏里的本次金额」）：cca 启动的 Claude Code 会话的 --settings 带 statusLine（命令是
# cca _claude-status），假 claude 照 $T/status_feed（一行一份状态栏的 JSON）像 Claude Code 一样用 bash 运行它、输出记进 claude.log。
# 本次从这个会话第一次看到的合计算起，上下文照 context_window（回复过以后才有），5h、周照 rate_limits；会话开着时 _gui state 的 cli.usd；
# 结束时删掉记下的、终端里说一句；项目里用户自己配了状态栏时不加（开着的会话里看到用户的只原样运行用户的）；cost line off、折合金额关着、
# 第三方 API 账号不带。Codex、Antigravity 的在 10f、10f2 的最后（账号删掉以前）。
# 别的用例的 run 都带着 CCA_COST_LINE=off
mkdir -p "$T/slp/.claude"
sl_fp="$(ls -d "$H"/.cca/accounts/alice-example-com-* | head -n 1)/fingerprint.json"; mv "$sl_fp" "$T/sl-fp.keep" 2>/dev/null   # 检测过的结论先放一边（这几条照没检测过的写），这一段最后放回去
sl_in() { printf '{"session_id":"sl-%s","transcript_path":"","cwd":"%s","workspace":{"project_dir":"%s"},"cost":{"total_cost_usd":%s},"context_window":%s,"rate_limits":{"five_hour":{"used_percentage":31.6},"seven_day":{"used_percentage":41}}}\n' "$1" "$T/slp" "$T/slp" "$2" "$3"; }
# context_window 照 Claude Code 2.1.334：还没回复过时 current_usage 是 null；回复过以后上下文是它的输入 + 缓存写 + 缓存读（6 + 2450 + 310000）
sl_c0='{"total_input_tokens":0,"total_output_tokens":0,"context_window_size":1000000,"current_usage":null,"used_percentage":null,"remaining_percentage":null}'
sl_c1='{"total_input_tokens":312456,"total_output_tokens":120,"context_window_size":1000000,"current_usage":{"input_tokens":6,"output_tokens":120,"cache_creation_input_tokens":2450,"cache_read_input_tokens":310000},"used_percentage":31,"remaining_percentage":69}'
{ sl_in 1 0.5 "$sl_c0"; sl_in 1 1.75 "$sl_c1"; } > "$T/status_feed"
: > "$T/claude.log"; touch "$T/hold"
( cd "$T/slp" && run CCA_COST_LINE= CCA_TTY="$(ans)" cca @alice -p hi >/dev/null 2>&1 ) &
sl_bg=$!
waitfor 'out=本次 $1.25' "$T/claude.log"
sl_live=$(ls "$H"/.cca/accounts/*/live/cli-*.json 2>/dev/null | head -1)
sl_st=$(gj state)
ok "状态栏：--settings 带 cca 的 statusLine；本次从这个会话第一次看到的合计算起（\$0 照写），回复过以后写上下文用了多少、占上限的百分比，5h、周四舍五入" 'grep -qF "_claude-status" "$T/claude.log" && grep -qxF "STATUS: rc=0 out=本次 \$0 · 5h 32% · 周 41%" "$T/claude.log" && grep -qxF "STATUS: rc=0 out=本次 \$1.25 · 上下文 312K/1M 31% · 5h 32% · 周 41%" "$T/claude.log"'
ok "会话开着：记在账号目录下的 live/cli-<进程号>.json（600，目录 700：账号目录本身不动，不叫醒盯着它的上报进程）；_gui state 里这个账号的 cli.usd 是 1.25、usd_sessions 是 1" '[ -n "$sl_live" ] && [ "$(stat -f %Lp "$sl_live")" = 600 ] && [ "$(stat -f %Lp "$(dirname "$sl_live")")" = 700 ] && printf "%s" "$sl_st" | jok "[(a[\"cli\"].get(\"usd\"), a[\"cli\"].get(\"usd_sessions\")) for t in d[\"tools\"] for a in t[\"accounts\"] if (a.get(\"cli\") or {}).get(\"running\")] == [(1.25, 1)] and d[\"config\"][\"cost_line\"] is True"'
rm -f "$T/hold"; wait "$sl_bg" 2>/dev/null
ok "会话结束：记下的删掉了" '! ls "$H"/.cca/accounts/*/live/cli-*.json >/dev/null 2>&1'
# 在真的终端里（stderr 是终端）：会话结束时说一句本次花了多少
rm -f "$T/sl.done"
{ for i in $(seq 1 300); do [ -f "$T/sl.done" ] && break; sleep 0.1; done; } |
	script -q "$T/sl.log" env -i LANG=en_US.UTF-8 HOME="$H" CCA_T="$T" CCA_LOCALTIME="$T/localtime" CCA_COST=off CCA_FP_AUTO=off CCA_SESSION_LIMIT=off CCA_RISK=off CCA_GATEWAY= CCA_HELPER="$HELPERWRAP" CCA_CLAUDE_APP="$T/Claude.app" CCA_CODEX_APP="$T/ChatGPT.app" CCA_GEMINI_APP="$T/Gemini.app" CCA_AGY_APP="$T/Antigravity.app" CCA_RETRY_WAIT=0 \
	PATH="$T/bin:$H/.local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" TERM=dumb /bin/bash -c 'cd "$CCA_T/slp" && cca @alice -p hi; touch "$CCA_T/sl.done"' >/dev/null 2>&1
ok "在真的终端里：会话结束时说一句本次花了多少（状态栏记下的；会话记录里没有 cost-state 时只说金额）" '[ -f "$T/sl.done" ] && grep -q "本次" "$T/sl.log" && grep -qF "\$1.25" "$T/sl.log" && ! grep -qF "输入" "$T/sl.log"'
# 用户自己配了状态栏（这里是项目里的 .claude/settings.json）：cca 不加自己的 statusLine（--settings 里的会顶掉用户的），照 Claude Code 自己的
# 规矩运行用户的，这样的会话不记本次；在那以前、或者由旧版 cca 启动的会话里状态栏的命令还是 cca 的，看到用户的只原样运行用户的（本次照样记）
printf '%s\n' '{"statusLine": {"type": "command", "command": "echo mine; echo; echo second; exit 3", "padding": 2}}' > "$T/slp/.claude/settings.json"
: > "$T/claude.log"
( cd "$T/slp" && run CCA_COST_LINE= CCA_TTY="$(ans)" cca @alice -p hi >/dev/null 2>&1 )
sl_adn=$(basename "$(ls -d "$H"/.cca/accounts/alice-example-com-* | head -n 1)")
sl_pt=$(sl_in 2 0.5 "$sl_c0" | run cca _claude-status "$sl_adn" 99999 2>/dev/null); sl_ptrc=$?
sl_want=$(printf 'mine\n\nsecond')
rm -f "$T/slp/.claude/settings.json"
ok "用户自己配了状态栏（项目里的 settings.json）：会话不带 cca 的 statusLine（不顶掉用户的）；开着的会话里 cca _claude-status 照会话的项目看到用户的：只原样运行用户的，输出、退出码照它（cca 的那一段不输出）" 'grep -q "^ARGS: " "$T/claude.log" && ! grep -qF "_claude-status" "$T/claude.log" && ! grep -q "^STATUS:" "$T/claude.log" && [ "$sl_pt" = "$sl_want" ] && [ $sl_ptrc -eq 3 ]'
# 模型检测（docs/dev/fingerprint.md「界面」）：账号的上次检测照现在的阈值是疑似降智时，cca 的那一段最前面加一句红的提醒（设了 NO_COLOR 时
# 不上色）；阈值改松了、没有检测结果时和以前一样
printf '%s' '{"version": 1, "tool": "claude", "checked_epoch": 1, "models": [{"series": "fable", "label": "Fable", "verdict": "downgraded", "share": 0.3, "threshold": 60, "alt": {"like": "Opus", "p": 0.6, "dir": "lower", "top": {"id": "o", "name": "O", "p": 0.5}}}, {"series": "opus", "label": "Opus", "verdict": "ok", "share": 0.92, "threshold": 60}]}' > "$sl_fp"
sl_q1=$(sl_in 3 0.5 "$sl_c0" | run cca _claude-status "$sl_adn" 99999 2>/dev/null)
sl_q2=$(sl_in 3 0.5 "$sl_c0" | run NO_COLOR=1 cca _claude-status "$sl_adn" 99999 2>/dev/null)
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c["fp_threshold"] = {"claude": 25}'
sl_q3=$(sl_in 3 0.5 "$sl_c0" | run cca _claude-status "$sl_adn" 99999 2>/dev/null)
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c.pop("fp_threshold")'; rm -f "$sl_fp"
sl_q4=$(sl_in 3 0.5 "$sl_c0" | run cca _claude-status "$sl_adn" 99999 2>/dev/null)
sl_w1=$(printf '\033[31mFable 疑似降智\033[39m · 5h 32%% · 周 41%%')
ok "状态栏：账号的模型检测照现在的阈值是疑似降智时，cca 的那一段最前面加一句红的「Fable 疑似降智」（设了 NO_COLOR 时不上色）；阈值改松了（25%）、没有检测结果时和以前一样" '[ "$sl_q1" = "$sl_w1" ] && [ "$sl_q2" = "Fable 疑似降智 · 5h 32% · 周 41%" ] && [ "$sl_q3" = "5h 32% · 周 41%" ] && [ "$sl_q4" = "5h 32% · 周 41%" ]'
# 第三方 API 账号：不带
: > "$T/claude.log"
( cd "$T/slp" && run CCA_COST_LINE= CCA_TTY="$(ans)" cca @kimi -p hi >/dev/null 2>&1 )
ok "第三方 API 账号的会话不带 cca 的状态栏" 'grep -q "^ARGS: " "$T/claude.log" && ! grep -qF "_claude-status" "$T/claude.log" && ! grep -q "^STATUS:" "$T/claude.log"'
# 开关：cca cost line on|off（App、手机的远程管理也是它）
out=$(runev cca cost line off 2>/dev/null); rc=$?
: > "$T/claude.log"
( cd "$T/slp" && run CCA_COST_LINE= CCA_TTY="$(ans)" cca @alice -p hi >/dev/null 2>&1 )
ok "cca cost line off（App 这样调）：config.json 写上 cost_line: false（result 事件 cost_line），之后启动的会话不带 statusLine；_gui state 的 config.cost_line 是 false" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"cost_line\" and \"已关掉\" in e[\"message\"]" && cfgok "c[\"cost_line\"] is False" && grep -q "^ARGS: " "$T/claude.log" && ! grep -qF "_claude-status" "$T/claude.log" && gj state | jok "d[\"config\"][\"cost_line\"] is False"'
out=$(run cca cost line 2>&1)
ok "cca cost line：说关着、怎么打开" 'printf "%s" "$out" | grep -qF "关着" && printf "%s" "$out" | grep -qF "cost line on"'
out=$(run cca cost line on 2>&1); rc=$?
ok "cca cost line on：去掉 config.json 里的 cost_line（默认开着）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "已打开" && cfgok "\"cost_line\" not in c"'
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c["cost"]=False'
out=$(run cca cost line on 2>&1); rc=$?
: > "$T/claude.log"
( cd "$T/slp" && run CCA_COST_LINE= CCA_TTY="$(ans)" cca @alice -p hi >/dev/null 2>&1 )
ok "折合金额关着：cost line on 照实说状态栏里照样不显示，会话不带 statusLine" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "折合金额关着" && grep -q "^ARGS: " "$T/claude.log" && ! grep -qF "_claude-status" "$T/claude.log"'
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c.pop("cost")'
ok "_gui hello 的 cost_line 是 1（有这个开关）" 'gj hello | jok "d[\"cost_line\"] == 1"'
out=$(run cca cost line sideways 2>&1); rc=$?
ok "cca cost line 别的：说用法" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "cost line [on | off]"'
# Codex 的自动审查按哪个模型折算：cca cost review [模型 | default]（App 的设置、手机的远程管理也是它；docs/dev/cost.md「自动审查的等效模型」）
out=$(run cca cost review 2>&1); rc=$?
ok "cca cost review：说现在按哪个（默认 gpt-6-luna）、能换成哪些" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "现在按 gpt-6-luna 的价格折算（默认）" && printf "%s" "$out" | grep -qF "可以换成：gpt-6.3-astra、gpt-6.2-astra、"'
ok "_gui state 的 config.cost_review：自动审查的模型名、现在按哪个、默认的、能选的（照价格表，名字是好读的）" 'gj state | jok "d[\"config\"][\"cost_review\"][\"model\"] == \"codex-auto-review\" and d[\"config\"][\"cost_review\"][\"as\"] == \"gpt-6-luna\" and d[\"config\"][\"cost_review\"][\"default\"] == \"gpt-6-luna\" and [x[\"name\"] for x in d[\"config\"][\"cost_review\"][\"choices\"] if x[\"id\"] == \"gpt-6-luna\"] == [\"GPT-6 Luna\"]"'
out=$(runev cca cost review gpt-6-astra 2>/dev/null); rc=$?
ok "cca cost review gpt-6-astra（App 这样调）：config.json 写上 cost_review_as（result 事件 cost_review），_gui state 跟着变" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"cost_review\" and \"已改成按 gpt-6-astra 的价格折算\" in e[\"message\"]" && cfgok "c[\"cost_review_as\"] == \"gpt-6-astra\"" && gj state | jok "d[\"config\"][\"cost_review\"][\"as\"] == \"gpt-6-astra\""'
out=$(run cca cost review gpt-9-nova 2>&1); rc=$?
ok "cca cost review 价格表里没有的模型：说能选哪些、不改" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "不认识的模型：gpt-9-nova。可以选：" && cfgok "c[\"cost_review_as\"] == \"gpt-6-astra\""'
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c["cost"]=False'
out=$(run cca cost review gpt-6-sol 2>&1); rc=$?
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c.pop("cost")'
ok "折合金额关着：cost review 照样改、照实说不统计" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "折合金额关着" && cfgok "c[\"cost_review_as\"] == \"gpt-6-sol\""'
out=$(run cca codex cost review default 2>&1); rc=$?
ok "cca codex cost review default：改回默认（去掉 config.json 里的 cost_review_as）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "已改回默认：按 gpt-6-luna 的价格折算" && cfgok "\"cost_review_as\" not in c"'
out=$(run cca cost review gpt-6-sol extra 2>&1); rc=$?
ok "cca cost review 多给了参数：说用法、不改" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "cost review [模型 | default]" && cfgok "\"cost_review_as\" not in c"'
rm -rf "$T/slp" "$T/status_feed" "$T/sl.log" "$T/sl.done"; mv "$T/sl-fp.keep" "$sl_fp" 2>/dev/null
fi
if sect 10h after 10f.end; then
# 10h. 提问会话（macos/PROTOCOL.md 4.6）：App 开的封闭流程，提问发成 ask 事件，答案从 fd 3 的管道读（cca-test gui-session 扮演 App：tests/kit/gui_session.rs）
ok "提问会话：hello 说明支持（App 据此决定用不用它）；forms：配置路由器、本机 Clash、账号表能在 App 里填表" 'gj hello | jok "d[\"prompt\"] == 1 and d[\"forms\"] == 1"'
out=$(run CCA_EVENTS="$T/ev.jsonl" CCA_PROMPT=1 cca add 2>&1 </dev/null); rc=$?
ok "提问会话：设了 CCA_PROMPT 却没有答案管道：和非交互一样，不提问" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "需要在终端里交互运行"'
N2=$("$TESTBIN" val -f "j=$H/.cca/config.json" 'j["nodes"][1]')
before=$(tsum)
out=$(sess '{}' --eof-at add.basic -- cca add 2>&1); rc=$?
ok "提问会话：中途取消（App 关掉答案管道）：账号表不变，退出码不是 0，原因是 cancelled" '[ $rc -ne 0 ] && [ "$(tsum)" = "$before" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cancelled\""'
out=$(sess '{"add.basic":[{"email":"x@example.com","alias":""}]}' --wrong-field add.basic -- cca add 2>&1); rc=$?
ok "提问会话：一页的答案字段对不上：停下，不把值放错地方" '[ $rc -ne 0 ] && [ "$(tsum)" = "$before" ]'
out=$(sess '{"add.basic":[{"email":"x@example.com","alias":""}],"add.node":[{"v":"1"}]}' --wrong-field add.node -- cca add 2>&1); rc=$?
ok "提问会话：只有一个字段的题，字段对不上也停下，不干等" '[ $rc -ne 0 ] && [ "$(tsum)" = "$before" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cancelled\""'
a='{"add.basic":[{"email":"不是邮箱","alias":"图一"},{"email":"Gui1@Example.com","alias":"图一"}],"add.node":[{"v":"2"}]}'
out=$(sess "$a" --stale -- cca add 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_add.jsonl"
ok "提问会话：添加官方账号：邮箱和别名一页，节点一页；邮箱不合格带着原因重问，已填的带回去；过期的重复答案被丢弃" '[ $rc -eq 0 ] && [ "$(asks)" = "add.basic add.basic add.node" ] && evq "e.get(\"seq\") == 2 and e[\"fields\"][0][\"error\"] and e[\"fields\"][0][\"value\"] == \"不是邮箱\" and e[\"fields\"][1][\"value\"] == \"图一\"" && tblok "t.get(\"图一(gui1@example.com)\") == \"$N2\""'
ok "提问会话：节点的选项有编号、节点名和“已被谁使用”，结果带账号的键" 'evq "e.get(\"q\") == \"add.node\" and e[\"fields\"][0][\"kind\"] == \"choice\" and e[\"fields\"][0][\"options\"][1][\"value\"] == \"2\" and e[\"fields\"][0][\"options\"][1][\"label\"] == \"$N2\" and any(\"已被\" in o[\"note\"] for o in e[\"fields\"][0][\"options\"])" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"added\" and e[\"key\"] == \"图一(gui1@example.com)\" and e[\"tool\"] == \"claude\""'
S1=sk-GUI-PROMPT-SENTINEL-0123456789 S2=sk-GUI-PROMPT-SENTINEL2-9876543210
: > env.log; : > security.log; : > ssh.log; : > curl.log; : > open.log; : > claude.log
a='{"api.basic":[{"alias":"gui2","url":"https://api.example.com/anthropic","key":"S3NT","model":""},{"alias":"gui2","url":"https://api.example.com/anthropic","key":"'$S1'","model":"m-1"}],"api.node":[{"v":"1"}]}'
out=$(sess "$a" -- cca add api 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_add_api.jsonl"
KC2=$(echo "$T"/keychain/cca-api-gui2-*)
ok "提问会话：添加第三方 API 账号：一页填完，key 不合格时带着原因重问（填过的 key 不带回去），选直连，key 进了钥匙串" '[ $rc -eq 0 ] && [ "$(asks)" = "api.basic api.basic api.node" ] && evq "e.get(\"seq\") == 2 and e[\"fields\"][2][\"kind\"] == \"secret\" and e[\"fields\"][2][\"error\"] and not e[\"fields\"][2][\"value\"] and e[\"fields\"][1][\"value\"] == \"https://api.example.com/anthropic\"" && [ "$(cat "$KC2/api.example.com")" = "$S1" ] && tblok "t[\"gui2\"][\"model\"] == \"m-1\" and \"node\" in t[\"gui2\"] and not t[\"gui2\"][\"node\"]"'
ok "提问会话：key 不进事件文件、输出和任何命令行（假 security / ssh / curl / open / claude / env 都记着命令行）" '! printf "%s" "$out" | grep -qF "$S1" && ! grep -qF "$S1" "$T/ev.jsonl" env.log security.log ssh.log curl.log open.log claude.log && ! grep -qF S3NT "$T/ev.jsonl"'
out=$(sess '{"key.secret":[{"s":"'$S2'"}]}' -- cca key gui2 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_key.jsonl"
ok "提问会话：换 key：一个密文框，存进钥匙串，key 不进事件文件" '[ $rc -eq 0 ] && [ "$(asks)" = key.secret ] && [ "$(cat "$KC2/api.example.com")" = "$S2" ] && ! grep -qF "$S2" "$T/ev.jsonl" env.log security.log && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"key_saved\" and e[\"key\"] == \"gui2\""'
AAID=$(basename "$(ls -d "$H"/.cca/accounts/alice-example-com-*)"); K2=sk-ant-api03-SESSref0123456789abcdJKLM
out=$(sess '{"key.secret":[{"s":"'$K2'"}]}' -- cca key alice 2>&1); rc=$?
ok "提问会话：官方账号记一把 API key：同一个密文框（页上说明 cca 不拿它启动），存进 cca-ref- 条目，key 不进事件文件和命令行" '[ $rc -eq 0 ] && [ "$(asks)" = key.secret ] && evq "e.get(\"q\") == \"key.secret\" and \"记录\" in e[\"title\"] and \"不会拿它登录或启动\" in e.get(\"message\", \"\")" && [ "$(cat "$T/keychain/cca-ref-$AAID/reference")" = "$K2" ] && ! grep -qF "$K2" "$T/ev.jsonl" env.log security.log && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"key_saved\" and e[\"key\"] == \"alice@example.com\""'
run CCA_GRANT="key_forget:$AAID" cca key alice --forget >/dev/null 2>&1
out=$(sess '{"rm.confirm":[{"v":"n"}]}' -- cca rm gui2 2>&1); rc=$?
ok "提问会话：删除账号答否：什么都不动，没有结果事件" '[ $rc -eq 0 ] && tblok "\"gui2\" in t" && [ "$(evn result)" = 0 ] && evq "e.get(\"q\") == \"rm.confirm\" and e[\"fields\"][0][\"default\"] == \"n\" and e[\"fields\"][0][\"severity\"] == \"warn\""'
out=$(sess '{"rm.confirm":[{"v":"y"}]}' -- cca rm gui2 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_rm.jsonl"
ok "提问会话：删除账号答是：账号和钥匙串里的 key 都删了" '[ $rc -eq 0 ] && tblok "\"gui2\" not in t" && [ ! -e "$KC2/api.example.com" ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"removed\""'
out=$(sess '{"rm.confirm":[{"v":"y"}]}' -- cca rm 图一 2>&1); rc=$?
ok "提问会话：删除官方账号" '[ $rc -eq 0 ] && tblok "not any(\"gui1@\" in k for k in t)"'
# 配置向导（_onboard，App 首次运行引导：① 加入 Team → ② 网络出口 → ③ 添加账号；做完记下 onboarded，以后不再弹）。
# 这里都不在 Team 里：都有第 1 步（已经在 Team 里的那一条在 11b3d：加入了两个 Team 以后）；已经有账号的不问第 3 步
cp "$H/.cca/config.json" "$T/cfg.onb.bak"; cp "$H/.cca/accounts.json" "$T/tbl.onb.bak"
out=$(sess '{}' -- cca _onboard --skip 2>&1); rc=$?
ok "配置向导：--skip（App「以后再说」）只记下 onboarded、不提问" '[ $rc -eq 0 ] && [ -z "$(asks)" ] && gj state | jok "cfg.get(\"onboarded\") is True and d[\"config\"][\"onboarded\"] is True"'
cp "$T/cfg.onb.bak" "$H/.cca/config.json"
onb_before=$(tsum)
onb_teams() { ls "$H/.cca/teams" 2>/dev/null | grep -cE '^[0-9a-f]{32}$'; }   # 这台设备在几个 Team 里（本机记着的）
out=$(sess '{"onboard.team":[{"v":"n"}]}' -- cca _onboard 2>&1); rc=$?
ok "配置向导：路由器已配好、已有账号 → 只问有没有 Team 的邀请链接（只有这一步：标题不写第几步，默认没有）；答没有：记下 onboarded、给完成事件、不动账号表" '[ $rc -eq 0 ] && [ "$(asks)" = onboard.team ] && evq "e.get(\"q\") == \"onboard.team\" and e[\"title\"] == \"加入 Team\" and e[\"fields\"][0][\"kind\"] == \"confirm\" and e[\"fields\"][0][\"default\"] == \"n\"" && [ "$(tsum)" = "$onb_before" ] && gj state | jok "cfg.get(\"onboarded\") is True" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"onboarded\"" && [ "$(onb_teams)" = 0 ]'
cp "$T/cfg.onb.bak" "$H/.cca/config.json"
ssh-keygen -q -t ed25519 -N '' -C onb -f "$T/onb-root" </dev/null >/dev/null 2>&1
TL9=$("$TESTBIN" spec invite-encode "https://127.0.0.1:9" "sha256//$(printf 'A%.0s' $(seq 1 43))=" "$T/onb-root.pub" "$(printf '7e%.0s' $(seq 1 16))" 向导组)   # 照文档拼的邀请（指纹是 32 个零字节的）：服务器连不上
out=$(sess "{\"onboard.team\":[{\"v\":\"y\"}],\"team.join\":[{\"v\":\"$TL9\"}]}" -- cca _onboard 2>&1); rc=$?
ok "配置向导第 1 步答有、加入没成（服务器连不上）：不重问，向导照样做完、记下 onboarded；没加入成的原因留作提醒（fail 事件 team_unreachable），最后的结果还是 onboarded；事件里没有邀请链接" '[ $rc -eq 0 ] && [ "$(asks)" = "onboard.team team.join" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_unreachable\"" && [ "$(lastres)" = onboarded ] && [ "$(onb_teams)" = 0 ] && gj state | jok "cfg.get(\"onboarded\") is True" && ! grep -qF "$TL9" "$T/ev.jsonl"'
cp "$T/cfg.onb.bak" "$H/.cca/config.json"
out=$(sess "{\"onboard.team\":[{\"v\":\"y\"}],\"team.join\":[{\"v\":\"${TL9%???}\"},{\"v\":\"\"}]}" -- cca _onboard 2>&1); rc=$?
ok "配置向导第 1 步答有、贴的链接不对：带着原因重问（说留空是先不加入）；留空交上来：先不加入，向导照样做完，没有失败事件" '[ $rc -eq 0 ] && [ "$(asks)" = "onboard.team team.join team.join" ] && evq "e.get(\"q\") == \"team.join\" and e[\"fields\"][0][\"optional\"] is True and \"留空\" in e[\"fields\"][0][\"hint\"]" && evq "e.get(\"seq\") == 3 and e[\"fields\"][0][\"error\"].endswith(\"（先不加入的话留空，点继续）\")" && ! evq "e[\"ev\"] == \"fail\"" && [ "$(lastres)" = onboarded ] && [ "$(onb_teams)" = 0 ] && gj state | jok "cfg.get(\"onboarded\") is True"'
cp "$T/cfg.onb.bak" "$H/.cca/config.json"
"$TESTBIN" edit "c=$H/.cca/config.json" 'c["router"]={}'
out=$(sess '{"onboard.team":[{"v":"n"}],"onboard.net":[{"v":"skip"}]}' -- env CCA_GUI_OS=26 cca _onboard 2>&1); rc=$?
ok "配置向导：没配过路由器、探不到局域网里的路由器、能用内置代理 → 上网方式默认内置代理（自动模式：探不到就内置代理）；选项仍是路由器/内置代理/跳过；选跳过：记下 onboarded、不配置" '[ $rc -eq 0 ] && [ "$(asks)" = "onboard.team onboard.net" ] && evq "e.get(\"q\") == \"onboard.net\" and e[\"fields\"][0][\"kind\"] == \"choice\" and e[\"fields\"][0][\"options\"][0][\"value\"] == \"router\" and e[\"fields\"][0][\"options\"][-1][\"value\"] == \"skip\" and e[\"fields\"][0][\"default\"] == \"builtin\"" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"onboarded\""'
cp "$T/cfg.onb.bak" "$H/.cca/config.json"
"$TESTBIN" edit "c=$H/.cca/config.json" 'c["router"]={}'
out=$(sess '{"onboard.team":[{"v":"n"}],"onboard.net":[{"v":"skip"}]}' -- env CCA_GUI_OS=15 cca _onboard 2>&1); rc=$?
ok "配置向导：macOS 26 以下也能用内置代理（内核由 cca 在后台无头运行）→ 探不到路由器时默认也选内置代理" '[ $rc -eq 0 ] && evq "e.get(\"q\") == \"onboard.net\" and e[\"fields\"][0][\"default\"] == \"builtin\""'
cp "$T/cfg.onb.bak" "$H/.cca/config.json"
"$TESTBIN" edit "c=$H/.cca/config.json" 'c["router"]={}'
echo "192.168.9.1:9090" > "$T/clash_router"   # 假局域网：192.168.9.1:9090 上有个 Clash 控制口
out=$(sess '{"onboard.team":[{"v":"n"}],"onboard.net":[{"v":"router"}]}' --eof-at router.basic -- env CCA_GATEWAY=192.168.9.1 cca _onboard 2>&1); rc=$?
rm -f "$T/clash_router"
ok "配置向导：自动探到局域网里装了 Clash 的路由器 → 上网方式默认「路由器」、页说明带探到的地址，选路由器后配置表单里地址已预填" '[ "$(asks)" = "onboard.team onboard.net router.basic" ] && evq "e.get(\"q\") == \"onboard.net\" and e[\"fields\"][0][\"default\"] == \"router\" and \"192.168.9.1\" in e.get(\"message\", \"\")" && evq "e.get(\"q\") == \"router.basic\" and e[\"fields\"][0][\"value\"] == \"192.168.9.1\""'
cp "$T/cfg.onb.bak" "$H/.cca/config.json"
"$TESTBIN" edit "c=$H/.cca/config.json" 'c["router"]={}'
out=$(sess '{"onboard.team":[{"v":"n"}],"onboard.net":[{"v":"router"}]}' --eof-at router.basic -- cca _onboard 2>&1); rc=$?
ok "配置向导：选「路由器」→ 接着走配置路由器表单（router.basic）；在那页取消就不记 onboarded" '[ $rc -ne 0 ] && [ "$(asks)" = "onboard.team onboard.net router.basic" ] && gj state | jok "not cfg.get(\"onboarded\")"'
cp "$T/cfg.onb.bak" "$H/.cca/config.json"
# 有别的工具的账号也算有账号（三种工具一样）：Claude 没有、Codex 有时不问第 3 步。3.7.12 及以前只看 Claude 的，只有 Codex 账号的 Mac 还会问
printf '{}' > "$H/.cca/accounts.json"
out=$(sess '{"onboard.team":[{"v":"n"}]}' -- cca _onboard 2>&1); rc=$?
cp "$T/tbl.onb.bak" "$H/.cca/accounts.json"; cp "$T/cfg.onb.bak" "$H/.cca/config.json"
ok "配置向导：Claude 没有账号、Codex 有 → 算已经有账号，不问第 3 步（三种工具一样算）" '[ $rc -eq 0 ] && [ "$(asks)" = "onboard.team" ] && "$TESTBIN" check -f "j=$H/.cca/codex.json" "len(j) > 0"'
# 三种工具都还没有账号（Codex 的表也清空，测完还原）
cp "$H/.cca/codex.json" "$T/cdx.onb0.bak"; printf '{}' > "$H/.cca/accounts.json"; printf '{}' > "$H/.cca/codex.json"
out=$(sess '{"onboard.team":[{"v":"n"}],"onboard.add":[{"v":"y"}],"onboard.tool":[{"v":"claude"}]}' --eof-at add.basic -- cca _onboard 2>&1); rc=$?
cp "$T/tbl.onb.bak" "$H/.cca/accounts.json"; cp "$T/cfg.onb.bak" "$H/.cca/config.json"; cp "$T/cdx.onb0.bak" "$H/.cca/codex.json"
ok "配置向导：路由器配好、还没有账号 → 问加不加账号（confirm），答是再问加哪种（choice，三种都列，默认 Claude Code；三个命令都装着时说明里不提安装），选 Claude Code 接着走 add.basic（在那页取消就不加）" '[ $rc -ne 0 ] && [ "$(asks)" = "onboard.team onboard.add onboard.tool add.basic" ] && evq "e.get(\"q\") == \"onboard.add\" and e[\"fields\"][0][\"kind\"] == \"confirm\" and e[\"fields\"][0][\"default\"] == \"y\"" && evq "e.get(\"q\") == \"onboard.tool\" and e[\"fields\"][0][\"kind\"] == \"choice\" and e[\"fields\"][0][\"default\"] == \"claude\" and [o[\"value\"] for o in e[\"fields\"][0][\"options\"]] == [\"claude\", \"codex\", \"agy\"] and not [o for o in e[\"fields\"][0][\"options\"] if \"还没装\" in o[\"note\"]] and e[\"title\"].endswith(\"添加账号\")" && evq "e.get(\"q\") == \"add.basic\" and \"Codex\" not in e.get(\"title\", \"\")"'
# 选 Codex：在 Codex 的账号表里加（还没有 codex.json 时建出来），结果事件带 tool=codex；没装 agy 时照样列它，说明里说加好以后在账号页安装
cp "$H/.cca/codex.json" "$T/cdx.onb.bak" 2>/dev/null; rm -f "$H/.cca/codex.json"; mv "$T/bin/agy" "$T/agy.off"
printf '{}' > "$H/.cca/accounts.json"
out=$(sess '{"onboard.team":[{"v":"n"}],"onboard.add":[{"v":"y"}],"onboard.tool":[{"v":"codex"}],"add.basic":[{"email":"onbcx@example.com","alias":""}],"add.node":[{"v":"1"}]}' -- cca _onboard 2>&1); rc=$?
mv "$T/agy.off" "$T/bin/agy"
ok "配置向导：选 Codex → 在 Codex 的账号表里加（没有 codex.json 时建出来），结果带 tool=codex；没装 agy 时选项里照样有它，它的说明里说加好以后在账号页安装（装着的 codex 不说）；做完记下 onboarded" '[ $rc -eq 0 ] && [ "$(asks)" = "onboard.team onboard.add onboard.tool add.basic add.node" ] && evq "e.get(\"q\") == \"onboard.tool\" and [o[\"value\"] for o in e[\"fields\"][0][\"options\"]] == [\"claude\", \"codex\", \"agy\"] and \"还没装 agy 命令，加好以后在账号页安装\" in e[\"fields\"][0][\"options\"][2][\"note\"] and \"还没装\" not in e[\"fields\"][0][\"options\"][1][\"note\"]" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"added\" and e[\"tool\"] == \"codex\"" && [ "$(lastres)" = onboarded ] && "$TESTBIN" check -f "j=$H/.cca/codex.json" "any(k.endswith(\"(onbcx@example.com)\") or k == \"onbcx@example.com\" for k in j)" && [ "$(cat "$H/.cca/accounts.json")" = "{}" ]'
cp "$T/tbl.onb.bak" "$H/.cca/accounts.json"; cp "$T/cfg.onb.bak" "$H/.cca/config.json"; rm -f "$H/.cca/codex.json"; [ -f "$T/cdx.onb.bak" ] && cp "$T/cdx.onb.bak" "$H/.cca/codex.json"
# 没装 agy 命令也能选 Antigravity：在 agy 的账号表里加（10f2 删掉了 agy.json，这里建出来），结果事件带 tool=agy；加账号用不着 agy 命令（登录、启动时才要）。
# 以前没装 agy 时不列它，一个账号都没有的 Mac 上就没有地方添加 Antigravity 账号。做完照「没用过 agy」还原（后面的用例照它写）
mv "$T/bin/agy" "$T/agy.off"
cp "$H/.cca/codex.json" "$T/cdx.onb0.bak"; printf '{}' > "$H/.cca/accounts.json"; printf '{}' > "$H/.cca/codex.json"   # 三种工具都还没有账号
out=$(sess '{"onboard.team":[{"v":"n"}],"onboard.add":[{"v":"y"}],"onboard.tool":[{"v":"agy"}],"add.basic":[{"email":"onbag@example.com","alias":""}],"add.node":[{"v":"1"}]}' -- cca _onboard 2>&1); rc=$?
mv "$T/agy.off" "$T/bin/agy"
ok "配置向导：没装 agy 命令也能选 Gemini → 在 agy 的账号表里加（没有 agy.json 时建出来），结果带 tool=agy，Claude、Codex 的账号表不动；做完记下 onboarded" '[ $rc -eq 0 ] && [ "$(asks)" = "onboard.team onboard.add onboard.tool add.basic add.node" ] && evq "e.get(\"q\") == \"add.basic\" and \"Gemini\" in e.get(\"title\", \"\")" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"added\" and e[\"tool\"] == \"agy\"" && [ "$(lastres)" = onboarded ] && "$TESTBIN" check -f "j=$H/.cca/agy.json" "any(k.endswith(\"(onbag@example.com)\") or k == \"onbag@example.com\" for k in j)" && [ "$(cat "$H/.cca/accounts.json")" = "{}" ] && [ "$(cat "$H/.cca/codex.json")" = "{}" ]'
cp "$T/tbl.onb.bak" "$H/.cca/accounts.json"; cp "$T/cfg.onb.bak" "$H/.cca/config.json"; cp "$T/cdx.onb0.bak" "$H/.cca/codex.json"; rm -rf "$H/.cca/agy.json" "$H/.cca/agy"
# 没有路由器笔记本：向导「没有路由器（内置代理）」。有可选节点 → 配好内置代理、接着加账号；没有可选节点 → 加账号时粘贴自定义代理（下面）
cp "$H/.cca/config.json" "$T/cfg.b2.bak"; cp "$H/.cca/accounts.json" "$T/tbl.b2.bak"; [ -f "$H/.cca/codex.json" ] && cp "$H/.cca/codex.json" "$T/cdx.b2.bak"
"$TESTBIN" edit "c=$H/.cca/config.json" 'c["router"]={}'
printf '{}' > "$H/.cca/accounts.json"; [ -f "$H/.cca/codex.json" ] && printf '{}' > "$H/.cca/codex.json"   # 端口池清空(Claude+Codex)→ LOCAL_SLOTS=0,core_setup 早返回不下载/不起内核
out=$(sess '{"onboard.team":[{"v":"n"}],"onboard.net":[{"v":"builtin"}],"onboard.add":[{"v":"y"}],"onboard.tool":[{"v":"claude"}]}' --eof-at add.basic -- cca _onboard 2>&1); rc=$?
ok "没有路由器笔记本：选「没有路由器（内置代理）」、有可选节点 → 配好内置代理（local.client=builtin）、接着问加账号（onboard.net 第二项就是它）" '[ $rc -ne 0 ] && [ "$(asks)" = "onboard.team onboard.net onboard.add onboard.tool add.basic" ] && evq "e.get(\"q\") == \"onboard.net\" and e[\"fields\"][0][\"options\"][1][\"value\"] == \"builtin\"" && gj state | jok "cfg.get(\"local\", {}).get(\"client\") == \"builtin\""'
# 没有路由器、没有可选节点、不在 Team 里：加账号不要求先配置路由器（以前会接着走配置路由器的表单），选节点那步可以粘贴自定义代理
cp "$T/cfg.b2.bak" "$H/.cca/config.json"
"$TESTBIN" edit "c=$H/.cca/config.json" 'c["router"]={}; c["nodes"]=[]; c.pop("node_ids", None)'
printf '{}' > "$H/.cca/accounts.json"; [ -f "$H/.cca/codex.json" ] && printf '{}' > "$H/.cca/codex.json"
out=$(sess '{"onboard.team":[{"v":"n"}],"onboard.net":[{"v":"builtin"}],"onboard.add":[{"v":"y"}],"onboard.tool":[{"v":"claude"}],"add.basic":[{"email":"nr@example.com","alias":""}]}' --eof-at add.node -- cca _onboard 2>&1); rc=$?
ok "没有路由器、没有可选节点、不在 Team 里：选内置代理后加账号不要求配置路由器，选节点那步只有「自定义代理…」，页上说明怎么办" '[ $rc -ne 0 ] && [ "$(asks)" = "onboard.team onboard.net onboard.add onboard.tool add.basic add.node" ] && evq "e.get(\"q\") == \"add.node\" and [o[\"label\"][:5] for o in e[\"fields\"][0][\"options\"]] == [\"自定义代理\"] and \"还没有可选的出口节点\" in e.get(\"message\", \"\")" && ! evq "e.get(\"q\") == \"router.basic\"" && gj state | jok "cfg.get(\"local\", {}).get(\"client\") == \"builtin\""'
# 三步都问（还没有账号、没配过路由器、不在 Team 里）：各页标题写第几步（共 3 步）
cp "$T/cfg.b2.bak" "$H/.cca/config.json"
"$TESTBIN" edit "c=$H/.cca/config.json" 'c["router"]={}'
printf '{}' > "$H/.cca/accounts.json"; [ -f "$H/.cca/codex.json" ] && printf '{}' > "$H/.cca/codex.json"
out=$(sess '{"onboard.team":[{"v":"n"}],"onboard.net":[{"v":"skip"}],"onboard.add":[{"v":"n"}]}' -- cca _onboard 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_onboard.jsonl"
ok "配置向导：还没有账号、没配过路由器、不在 Team 里 → 三步（加入 Team、网络出口、添加账号：第 1～3 步（共 3 步））；做完记下 onboarded" '[ $rc -eq 0 ] && [ "$(asks)" = "onboard.team onboard.net onboard.add" ] && evq "e.get(\"q\") == \"onboard.team\" and e[\"title\"] == \"第 1 步（共 3 步）：加入 Team\"" && evq "e.get(\"q\") == \"onboard.net\" and e[\"title\"] == \"第 2 步（共 3 步）：网络出口\"" && evq "e.get(\"q\") == \"onboard.add\" and e[\"title\"] == \"第 3 步（共 3 步）：添加账号\" and e[\"fields\"][0][\"default\"] == \"y\"" && cfgok "c.get(\"onboarded\") is True" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"onboarded\""'
cp "$T/cfg.b2.bak" "$H/.cca/config.json"; cp "$T/tbl.b2.bak" "$H/.cca/accounts.json"; [ -f "$T/cdx.b2.bak" ] && cp "$T/cdx.b2.bak" "$H/.cca/codex.json"
fi
if sect 10h.form after 10f.end; then
unlisten 7901; n=$(reloads)
out=$(sess '{}' --eof-at consent.router_reload -- cca router sync 2>&1); rc=$?
ok "提问会话：默认“是”的同意，问的时候 App 关掉管道：按取消，不重载" '[ $rc -ne 0 ] && [ "$(reloads)" = "$n" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cancelled\""'
out=$(sess '{"consent.router_reload":[{"v":"n"}]}' -- cca router sync 2>&1); rc=$?
ok "提问会话：同意答否：不重载" '[ "$(reloads)" = "$n" ] && [ "$(evn consent)" = 0 ]'
out=$(sess '{"consent.router_reload":[{"v":"y"}]}' -- cca router sync 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_consent.jsonl"
ok "提问会话：同意当场问（不用重跑），带标题和完整的说明（路由器的说明有好几行，最后一行也在），答是就重载" '[ $rc -eq 0 ] && [ "$(reloads)" = "$((n + 1))" ] && evq "e.get(\"q\") == \"consent.router_reload\" and e[\"title\"] and e[\"fields\"][0][\"kind\"] == \"confirm\" and \"约 20 秒\" in e[\"fields\"][0][\"detail\"] and e[\"fields\"][0][\"default\"] == \"y\""'
mv "$H/.cca/router_ed25519" "$T/rk.bak"
before=$(tsum)
out=$(sess '{}' -- cca add 2>&1); rc=$?
ok "提问会话：添加账号不要求路由器能用（路由器的密钥不在了）：有可选节点就直接填账号，不先配置路由器；取消时什么都不改" '[ $rc -ne 0 ] && [ "$(asks)" = add.basic ] && [ "$(evn terminal)" = 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cancelled\"" && [ "$(tsum)" = "$before" ]'
cp "$H/.cca/config.json" "$T/cfg.rk.bak"
"$TESTBIN" edit "c=$H/.cca/config.json" 'c["nodes"]=[]'
out=$(sess '{}' -- cca add 2>&1); rc=$?
cp "$T/cfg.rk.bak" "$H/.cca/config.json"; mv "$T/rk.bak" "$H/.cca/router_ed25519"
ok "提问会话：配置过路由器、只是现在用不了，又一个可选节点都没有：先重新配置路由器（说明为什么），取消时什么都不改" '[ $rc -ne 0 ] && [ "$(asks)" = router.basic ] && evq "e.get(\"q\") == \"router.basic\" and \"还没有可选的出口节点\" in e[\"message\"]" && [ "$(evn terminal)" = 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cancelled\"" && [ "$(tsum)" = "$before" ]'
# 配置路由器（router.basic / router.password / router.nodes）：地址不通的重问；密码经 askpass 交给 ssh，不进命令行、环境变量、事件文件；
# 取消时不盖掉原来的配置
cp "$H/.cca/accounts.json" "$T/tbl.bak"; cp "$H/.cca/config.json" "$T/cfg.bak"; RPW='rtr-PW-SENTINEL-1 with space'
cfg_router() { "$TESTBIN" val -f "j=$H/.cca/config.json" 'j["router"]["port"]'; }
printf '%s' "$RPW" > "$T/router_needs_password"
: > ssh.log; : > env.log
out=$(sess '{"router.basic":[{"host":"-oProxyCommand=x","user":"root","port":"22"},{"host":"192.0.2.10","user":"bad user","port":"0"},{"host":"192.0.2.10","user":"root","port":"2222"}]}' -- cca router setup 2>&1); rc=$?
ok "提问会话：配置路由器：地址、用户、端口一页（预填现在的），不合格的带着原因重问，连不上的说明白；取消时 config.json 不变" '[ $rc -ne 0 ] && [ "$(asks)" = "router.basic router.basic router.basic router.basic" ] && evq "e.get(\"seq\") == 1 and e[\"fields\"][0][\"value\"] == \"192.0.2.10\" and e[\"fields\"][1][\"value\"] == \"root\" and e[\"fields\"][2][\"value\"] == \"22\"" && evq "e.get(\"seq\") == 2 and \"不带\" in e[\"fields\"][0][\"error\"]" && evq "e.get(\"seq\") == 3 and e[\"fields\"][1][\"error\"] and e[\"fields\"][2][\"error\"]" && evq "e.get(\"seq\") == 4 and \"连不上 192.0.2.10:2222\" in e[\"fields\"][0][\"error\"]" && [ "$(cfg_router)" = 22 ] && cmp -s "$H/.cca/config.json" "$T/cfg.bak"'
out=$(sess '{"router.basic":[{"host":"192.0.2.10","user":"root","port":"22"}],"router.password":[{"v":"wrong-one"}]}' -- cca router setup 2>&1); rc=$?
ok "提问会话：配置路由器：密码不对带着原因重问，取消时公钥没装、config.json 不变" '[ $rc -ne 0 ] && [ "$(asks)" = "router.basic router.password router.password" ] && evq "e.get(\"seq\") == 3 and e[\"fields\"][0][\"kind\"] == \"secret\" and \"密码不对\" in e[\"fields\"][0][\"error\"] and not e[\"fields\"][0][\"value\"]" && [ -f "$T/router_needs_password" ] && cmp -s "$H/.cca/config.json" "$T/cfg.bak"'
touch "$T/askpass_twice"; : > ssh.log
out=$(sess '{"router.basic":[{"host":"192.0.2.10","user":"root","port":"22"}],"router.password":[{"v":"'"$RPW"'"}],"router.nodes":[{"v":"1"},{"v":"1 2 3 4"}]}' -- cca router setup 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_router.jsonl"
rm -f "$T/askpass_twice"
ok "提问会话：配置路由器：密码经 askpass 交给 ssh，读完就没了（ssh 再问一遍也不会卡住）；公钥装上了" '[ $rc -eq 0 ] && [ ! -f "$T/router_needs_password" ] && grep -q "^ASKPASS rc=0" ssh.log && grep -q "^ASKPASS2 rc=1" ssh.log && grep -q "cca@" "$R/root/.ssh/authorized_keys"'
ok "提问会话：密码不进事件文件、输出、任何命令行（假 ssh / env 都记着命令行），临时目录不留" '! grep -qF "$RPW" "$T/ev.jsonl" ssh.log env.log && ! printf "%s" "$out" | grep -qF "$RPW" && ! ls "$T"/tmp/cca-askpass.* >/dev/null 2>&1 && ! ls /tmp/cca-askpass.* >/dev/null 2>&1'
ok "提问会话：配置路由器：节点多选一页（现在的预先选好），还有账号在用的不能去掉，说明是谁在用；配好了有结果事件" '[ "$(asks)" = "router.basic router.password router.nodes router.nodes" ] && evq "e.get(\"q\") == \"router.nodes\" and e[\"fields\"][0][\"kind\"] == \"multi\" and e[\"fields\"][0][\"min\"] == 1 and e[\"fields\"][0][\"default\"] and e[\"fields\"][0][\"options\"][0][\"label\"] == \"US-A\"" && evq "e.get(\"seq\") == 4 and \"还有账号在用\" in e[\"fields\"][0][\"error\"]" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"router_ready\" and \"root@192.0.2.10\" in e[\"message\"]"'
out=$(sess '{"router.basic":[{"host":"192.0.2.10","user":"root","port":"22"}],"router.nodes":[{"v":"1 2 3 4"}]}' -- cca router setup 2>&1); rc=$?
ok "提问会话：配置路由器：密钥已经能登录时不问密码，可选节点没变也不多同步一次" '[ $rc -eq 0 ] && [ "$(asks)" = "router.basic router.nodes" ] && [ "$(evn result)" = 1 ]'
cp "$T/tbl.bak" "$H/.cca/accounts.json"; cp "$T/cfg.bak" "$H/.cca/config.json"
# 配置本机出口（local.builtin）：问用不用内置代理
out=$(sess '{"local.builtin":[{"v":"n"}]}' -- cca local setup 2>&1); rc=$?
ok "提问会话：配置本机出口：问用不用内置代理，答否按取消收场，什么都不改" '[ $rc -ne 0 ] && [ "$(asks)" = local.builtin ] && evq "e.get(\"q\") == \"local.builtin\" and e[\"fields\"][0][\"kind\"] == \"confirm\"" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cancelled\"" && cmp -s "$H/.cca/config.json" "$T/cfg.bak"'
run cca local off >/dev/null 2>&1
cp "$T/tbl.bak" "$H/.cca/accounts.json"; cp "$T/cfg.bak" "$H/.cca/config.json"
# 账号表表单（edit.form）：节点、接口地址、模型、环境变量；cca 校验，不显示 key；表坏了才去终端
cp "$H/.cca/accounts.json" "$T/tbl.bak"; cp "$H/.cca/config.json" "$T/cfg.bak"
edit_table 'j["form1"] = {"base_url": "https://api.example.com/anthropic", "model": "m-1", "node": "", "env": {"FOO_LEVEL": 3, "BAR_NAME": "a b"}, "key": "sk-FORM-TABLE-KEY-0123456789", "id": "form1"}'
: > ssh.log
out=$(sess '{}' --eof-at edit.form -- cca edit 2>&1); rc=$?; tb=$(tsum)
fid() { "$TESTBIN" val -s "a1=$T/ev.jsonl" -s "a2=$1" -s "a3=${2:-}" 'f=[x for e in map(json.loads, open(a1)) if e.get("q") == "edit.form" for x in e["fields"] if x["label"] == a2 and (not a3 or a3 in x.get("section", ""))]; f[0]["id"]'; }
U=$(fid 接口地址 form1); M=$(fid "模型（可选）" form1); NO=$(fid 出口 form1); EV=$(fid "环境变量（可选）" form1); AL=$(fid "alice@example.com")
ok "提问会话：账号表表单：一页里每个账号一行节点菜单，第三方 API 账号有地址、模型、出口、环境变量，保存按钮；不显示 key；取消什么都不改" '[ $rc -ne 0 ] && [ "$(asks)" = edit.form ] && evq "e.get(\"q\") == \"edit.form\" and e[\"submit\"] == \"保存\"" && evq "e.get(\"q\") == \"edit.form\" and any(f[\"id\"] == \"$AL\" and f[\"kind\"] == \"choice\" and f[\"style\"] == \"menu\" and f[\"value\"] for f in e[\"fields\"])" && evq "e.get(\"q\") == \"edit.form\" and any(f[\"id\"] == \"$EV\" and f[\"value\"] == \"FOO_LEVEL=3 BAR_NAME=\x27a b\x27\" and \"form1\" in f[\"section\"] for f in e[\"fields\"])" && evq "e.get(\"q\") == \"edit.form\" and any(f[\"id\"] == \"$NO\" and f[\"optional\"] and f[\"skip\"] for f in e[\"fields\"])" && ! grep -qF "sk-FORM-TABLE-KEY" "$T/ev.jsonl" && [ "$tb" = "$(tsum)" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cancelled\""'
out=$(sess '{"edit.form":[{}]}' --keep -- cca edit 2>&1); rc=$?
ok "提问会话：账号表表单：什么都没改：账号表一个字节不动，没有结果事件" '[ $rc -eq 0 ] && [ "$tb" = "$(tsum)" ] && [ "$(evn result)" = 0 ]'
a='{"edit.form":[{"'$U'":"http://api.example.com/x","'$M'":"bad model","'$EV'":"MY_API_KEY=1"},{"'$U'":"https://api.example.com/anthropic","'$M'":"m-2","'$NO'":"US-B","'$EV'":"FOO_LEVEL=3 BAR_NAME=\u0027a b\u0027 NEW_ONE=x"}]}'
out=$(sess "$a" --keep -- cca edit 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_edit.jsonl"
ok "提问会话：账号表表单：不合格的写在对应的字段下面（已填的带回去），都合格才写" '[ $rc -eq 0 ] && [ "$(asks)" = "edit.form edit.form" ] && evq "e.get(\"seq\") == 2 and any(f[\"id\"] == \"$U\" and \"https\" in f[\"error\"] and f[\"value\"] == \"http://api.example.com/x\" for f in e[\"fields\"])" && evq "e.get(\"seq\") == 2 and any(f[\"id\"] == \"$M\" and f[\"error\"] for f in e[\"fields\"])" && evq "e.get(\"seq\") == 2 and any(f[\"id\"] == \"$EV\" and \"密钥\" in f[\"error\"] for f in e[\"fields\"])"'
ok "提问会话：账号表表单：保存后改好了（模型、出口、环境变量），key 不动，分到了端口，同步了路由器；有结果事件" 'tblok "t[\"form1\"][\"model\"] == \"m-2\" and t[\"form1\"][\"node\"] == \"US-B\" and t[\"form1\"][\"env\"] == {\"FOO_LEVEL\": \"3\", \"BAR_NAME\": \"a b\", \"NEW_ONE\": \"x\"} and t[\"form1\"][\"key\"].startswith(\"sk-FORM\")" && cfgok "\"form1\" in c[\"ports\"]" && grep -q "sh -s" ssh.log && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"saved\"" && ! grep -qF "sk-FORM-TABLE-KEY" "$T/ev.jsonl"'
KC3=$(echo "$T"/keychain/cca-api-form1-*); S3=sk-FORM-NEW-KEY-9876543210
a='{"edit.form":[{"'$U'":"https://api2.example.com/anthropic"}],"key.secret":[{"s":"'$S3'"}]}'
out=$(sess "$a" --keep -- cca edit 2>&1); rc=$?
KC3=$(echo "$T"/keychain/cca-api-form1-*)
ok "提问会话：账号表表单：换了服务商（域名变了）：账号表里旧的 key 删掉，当场问新的 key，存进钥匙串（不进事件文件）" '[ $rc -eq 0 ] && [ "$(asks)" = "edit.form key.secret" ] && tblok "\"key\" not in t[\"form1\"] and t[\"form1\"][\"base_url\"] == \"https://api2.example.com/anthropic\"" && [ "$(cat "$KC3/api2.example.com")" = "$S3" ] && ! grep -qF "$S3" "$T/ev.jsonl" env.log security.log'
EN=$(fid "alice@example.com")
out=$(sess '{"edit.form":[{"'$EN'":"US-D"}]}' --keep -- cca edit 2>&1); rc=$?
ok "提问会话：账号表表单：改官方账号的节点" '[ $rc -eq 0 ] && tblok "t[\"alice@example.com\"] == \"US-D\""'
out=$(sess '{}' --eof-at edit.form -- cca codex edit 2>&1); rc=$?
ok "提问会话：账号表表单：ChatGPT（Codex）的账号表一样能改，没有环境变量这一项" '[ "$(asks)" = edit.form ] && evq "e.get(\"q\") == \"edit.form\" and any(\"dave@example.com\" in f[\"label\"] and f[\"kind\"] == \"choice\" for f in e[\"fields\"]) and not any(f[\"label\"].startswith(\"环境变量\") for f in e[\"fields\"])"'
edit_table 'j["alice@example.com"] = "NOT-ALLOWED"'
out=$(sess '{}' --eof-at edit.form -- cca edit 2>&1); rc=$?
ok "提问会话：账号表表单：节点不在可选列表：表单里要重选（没有预选值，说明原因），不用去终端" '[ "$(asks)" = edit.form ] && [ "$(evn terminal)" = 0 ] && evq "e.get(\"q\") == \"edit.form\" and any(f[\"id\"] == \"$EN\" and not f[\"value\"] and \"NOT-ALLOWED\" in f[\"error\"] for f in e[\"fields\"])"'
edit_table 'j["bad key with space"] = "US-A"'
out=$(sess '{}' -- cca edit 2>&1); rc=$?
ok "提问会话：账号表表单：表单改不了的问题（键写错了）：一个问题都不问，交给终端" '[ $rc -ne 0 ] && [ "$(evn ask)" = 0 ] && evq "e[\"ev\"] == \"terminal\" and e[\"code\"] == \"edit\" and e[\"argv\"] == [\"edit\"]"'
cp "$H/.cca/accounts.json" "$T/tbl.broken"; printf '{不是 JSON' > "$H/.cca/accounts.json"
out=$(sess '{}' -- cca edit 2>&1); rc=$?
ok "提问会话：账号表表单：账号表不是 JSON：交给终端" '[ $rc -ne 0 ] && [ "$(evn ask)" = 0 ] && evq "e[\"ev\"] == \"terminal\" and e[\"code\"] == \"edit\""'
cp "$T/tbl.bak" "$H/.cca/accounts.json"; cp "$T/cfg.bak" "$H/.cca/config.json"; rm -rf "$T"/keychain/cca-api-form1-*; run CCA_YES=1 cca router sync -y >/dev/null 2>&1 </dev/null
# 节点在路由器上不见了（也认不出改成了哪个）：选一个代替，没有默认项，可以先不换
cp "$H/.cca/accounts.json" "$T/tbl.bak"; cp "$H/.cca/config.json" "$T/cfg.bak"
edit_table 'j["图四(gui4@example.com)"] = "US-D"'; run cca router sync >/dev/null 2>&1 </dev/null
node_rn US-D 192.0.2.4 US-Z9 192.0.2.44; oc_restart
out=$(sess '{"node.replace":[{"v":""}]}' -- cca router sync 2>&1); rc=$?
pick=$("$TESTBIN" val -s "a1=$T/ev.jsonl" 'next(o["value"] for e in map(json.loads, open(a1)) if e.get("q") == "node.replace" for o in e["fields"][0]["options"] if o["label"] == "US-B")')
ok "提问会话：节点不见了：选择题，没有默认项，可以先不换（账号表不变）" 'evq "e.get(\"q\") == \"node.replace\" and e[\"fields\"][0][\"kind\"] == \"choice\" and e[\"fields\"][0][\"optional\"] and e[\"fields\"][0][\"skip\"] and not e[\"fields\"][0][\"default\"] and \"US-D\" in e[\"message\"]" && tblok "t.get(\"图四(gui4@example.com)\") == \"US-D\""'
out=$(sess '{"node.replace":[{"v":"'$pick'"}]}' -- cca router sync 2>&1); rc=$?
ok "提问会话：节点不见了：选了哪个就换成哪个" 'tblok "t.get(\"图四(gui4@example.com)\") == \"US-B\""'
cp "$T/tbl.bak" "$H/.cca/accounts.json"; cp "$T/cfg.bak" "$H/.cca/config.json"
node_rn US-Z9 192.0.2.44 US-D 192.0.2.4; oc_restart; run CCA_YES=1 cca router sync -y >/dev/null 2>&1 </dev/null
fi
if sect 10h.web after 10f.end; then
# 账号浏览器的资料与 CCA-Chromium 内核（cca browser，docs/dev/browser.md）：看、备份、恢复（要同意：终端里问，App 带着 CCA_GRANT 重跑）、导出和导入
#（口令：终端里问两遍，App 里是提问会话、一页问完；CCA-Chromium 下走钥匙串主密钥纯离线 SQLite v11 重加密，零 CDP 进程）以及内核安装/热升级/回滚
# 用 CCA-Chromium 的是占着 Team 名额的账号（别的用这台 Mac 上的 Google Chrome，像 3c 里的副号）：起一台真的授权网关，给 alice 启用。
# 凭证要网关的公钥才验得过：CS_KEY 有字时 run 带着它
CS="$T/comm_srv"
rm -rf "$CS" "$H/.cca/kernels" "$H/.cca/teams"
mkdir -p "$CS/data" "$CS/kernels"
openssl ecparam -name prime256v1 -genkey -noout -out "$CS/key.pem" 2>/dev/null
openssl req -new -x509 -sha256 -key "$CS/key.pem" -subj /CN=cca-commercial -days 2 -out "$CS/cert.pem" 2>/dev/null
CS_PIN=$(tm_pin "$CS")
printf '11223344556677889900aabbccddeeff11223344556677889900aabbccddeeff\n' > "$CS/signing.key"
chmod 600 "$CS/signing.key"
CS_PUB=$("$HELPER_BIN" commercial-issue pubkey < "$CS/signing.key")
ssh-keygen -q -t ed25519 -N '' -C cca-owner-test -f "$CS/owner_ed25519"
ssh-keygen -q -t ed25519 -N '' -C cca-wrong-test -f "$CS/wrong_ed25519"
printf '{"MAX-1": {"plan": "max"}}\n' > "$CS/codes.json"; chmod 600 "$CS/codes.json"
cs_srv() {   # cs_srv 端口（0 是随便挑一个） [别的参数…]：授权网关起来（CS_PID），实际的端口写在 $CS/port
	local i p="$1"
	shift; rm -f "$CS/port"
	"$HELPER_BIN" commercial-server --cert "$CS/cert.pem" --key "$CS/key.pem" --signing-key "$CS/signing.key" \
		--owner-pubkey "$CS/owner_ed25519.pub" --data-dir "$CS/data" --kernel-dir "$CS/kernels" --codes-file "$CS/codes.json" \
		--listen "127.0.0.1:$p" --port-file "$CS/port" "$@" >>"$CS/log" 2>&1 &
	CS_PID=$!; TMPIDS="$TMPIDS $CS_PID"
	for i in $(seq 1 50); do [ -s "$CS/port" ] && break; sleep 0.1; done
}
cs_srv 0
CS_URL="https://127.0.0.1:$(cat "$CS/port")"
CS_KEY="$CS_PUB"
CST=$(run "${HELPERWRAP:-$HELPER_BIN}" team-new 个人组 --accounts claude:alice@example.com | sed -n 1p)
run "${HELPERWRAP:-$HELPER_BIN}" team-activate free "$CST" --want claude:alice@example.com --endpoint "$CS_URL" --pins "$CS_PIN" >/dev/null
: > open.log; rm -f "$H/fake-chrome.log" oscrypt.log
run CCA_TTY="$(ans)" cca web alice >/dev/null 2>&1   # 打开过一次：资料目录、偏好、固定指纹记录与冷启动身份文件都有了
bid_a=${AD##*/}; ACD=$(cd "$AD/chrome" && pwd -P); PW='correct horse battery'
DD=$(ls -d "$H"/.cca/codex/accounts/dave-example-com-* | head -n 1)
ok "经 cca 打开过账号的 CCA-Chromium：定下资料编号与固定 Apple Silicon 硬件指纹（browser.json），写出 0600 的 cca-identity.json（默认干净隔离不注入 Web API 噪声，对齐账号出口公网 IP 与标题栏标识），一次性 .oscrypt-*.key 等浏览器读走了（它自己删）才交付网址，新建的资料关掉浏览器自己的登录同步" '"$TESTBIN" check -f "r=$AD/browser.json" "len(r[\"id\"]) == 16 and r[\"from\"] is None and r[\"device\"] and r[\"fingerprint\"][\"seed\"] != 0 and (r[\"fingerprint\"][\"chip\"].startswith(\"Apple M\") or r[\"fingerprint\"][\"chip\"].startswith(\"Apple A\")) and r[\"fingerprint\"][\"anti_tamper_mode\"] is True and not any(r[\"fingerprint\"][k] for k in (\"canvas_noise\", \"audio_noise\", \"client_rects_noise\", \"fonts_noise\"))" && [ "$(stat -f %Lp "$AD/chrome/cca-identity.json")" = 600 ] && "$TESTBIN" check -f "i=$AD/chrome/cca-identity.json" "i[\"enabled\"] is True and i[\"anti_tamper_mode\"] is True and not any(i[k] for k in (\"canvas_noise\", \"audio_noise\", \"client_rects_noise\", \"fonts_noise\")) and i[\"webrtc_public_ip\"] == \"203.0.113.1\" and \"alice\" in i[\"window_label\"]" && grep -F "[about:blank]" open.log | grep -qF -- "--cca-identity-file=$AD/chrome/cca-identity.json" && grep -F "[about:blank]" open.log | grep -qF "CCA_OS_CRYPT_PASSWORD_FILE=" && [ "$(cat oscrypt.log)" = taken ] && ! ls "$AD/chrome"/.oscrypt-*.key >/dev/null 2>&1 && "$TESTBIN" check -f "p=$AD/chrome/Default/Preferences" "p[\"signin\"][\"allowed\"] is False and p[\"signin\"][\"allowed_on_next_startup\"] is False"'
: > open.log; : > oscrypt.log; : > oscrypt_stuck
out=$(run CCA_APP_WAIT=1 CCA_TTY="$(ans)" cca web alice 2>&1); rc=$?; rm -f oscrypt_stuck; waitfor refused oscrypt.log
ok "浏览器卡住了、一直没读走密钥：说清楚，不交付网址，密钥文件不留在磁盘上；它缓过来时读不到，自己退出，不会改用自己的一把接着开（存着的登录会全丢）" '[ "$(cat oscrypt.log)" = refused ] && [ $rc -ne 0 ] && printf "%s" "$out" | grep -q "浏览器没有拿到保存登录状态用的密钥，未打开目标网址" && [ "$(grep -c "^OPEN" open.log)" = 1 ] && grep -qF "[about:blank]" open.log && ! ls "$AD/chrome"/.oscrypt-*.key >/dev/null 2>&1'
: > open.log; : > oscrypt.log; : > browser_quits
run CCA_TTY="$(ans)" cca web alice >/dev/null 2>&1; waitfor refused oscrypt.log; rm -f browser_quits
ok "交网址的那一下，开着的浏览器刚好退出了（⌘Q 以后马上又打开）：换成新起的那个来开，没有密钥可给它，它也不打开" '[ "$(tr "\n" " " < oscrypt.log)" = "taken refused " ]'
run "$T/cca-test" chrome-jar put "$AD/chrome" '[{"name":"sessionKey","value":"sk-BROWSER-REGRESS-1","domain":".claude.example.com","path":"/","expires":-1,"httpOnly":true,"secure":true,"sameSite":"Lax"}]'
printf one > "$AD/chrome/Default/marker"
out=$(run cca browser alice 2>&1); rc=$?
ok "cca browser 账号：资料的编号、在哪台设备上建的；还没有备份时说怎么备份" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "Claude 账号「alice@example.com」的浏览器资料" && printf "%s" "$out" | grep -q "资料编号  [0-9a-f]\{16\}（" && printf "%s" "$out" | grep -qF "还没有（cca browser backup alice@example.com）"'
out=$(runev cca browser backup alice 2>&1); rc=$?
B1=$(ls "$AD/browser-backups" 2>/dev/null | grep -E '^[0-9]{8}-[0-9]{6}(-[0-9]+)?$' | tail -n 1)
ok "cca browser backup：不用同意、不交互，备份在账号目录的 browser-backups 里，说编号、大小、怎么换回来；App 收到 result 事件 browser_backup（带着账号）" '[ $rc -eq 0 ] && [ -n "$B1" ] && [ "$(cat "$AD/browser-backups/$B1/profile/Default/marker")" = one ] && printf "%s" "$out" | grep -q "在这台 Mac 上备份好了 alice@example.com 的浏览器资料：${B1}（" && printf "%s" "$out" | grep -qF "要换回这一份：cca browser restore alice@example.com $B1" && ! printf "%s" "$out" | grep -q "和云端同步" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"browser_backup\" and e[\"key\"] == \"alice@example.com\""'
mkdir -p "$T/app-open"; printf '%s\n' "$$" "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome --user-data-dir=$ACD --no-first-run" "$ACD" 0 > "$T/app-open/900000778"
out=$(runev cca browser backup alice 2>&1); rc=$?
ok "账号的 Chrome 还开着（假的 pgrep 认 app-open 里的记录）：不备份，fail 事件 browser_open 说先退出它" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"browser_open\" and \"先退出它\" in e[\"message\"]" && [ "$(ls "$AD/browser-backups" | grep -c "^[0-9]")" = 1 ]'
printf two > "$AD/chrome/Default/marker"
out=$(runev CCA_GRANT="browser_restore:$bid_a:$B1" cca browser restore alice "$B1" 2>&1); rc=$?
rm -f "$T/app-open/900000778"
ok "Chrome 开着时也不恢复（同意了也一样），资料不动" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"browser_open\"" && [ "$(cat "$AD/chrome/Default/marker")" = two ]'
out=$(run CCA_TTY="$(ans n)" cca browser restore alice 2>&1); rc=$?
ok "cca browser restore（终端里）：先说用哪一份（什么时候的、手动备份、多大）换掉现在的，答否不动" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "用 .* 的这份手动备份（.*）换掉 alice@example.com 现在的浏览器资料吗" && printf "%s" "$out" | grep -q "没有恢复" && [ "$(cat "$AD/chrome/Default/marker")" = two ]'
out=$(runev cca browser restore alice 2>&1); rc=$?
ok "App 里恢复：先不换，发一条同意事件（browser_restore，范围是账号目录名:备份的编号，默认同意，说明里说现在的会先备份）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"browser_restore\" and e[\"scope\"] == \"$bid_a:$B1\" and e[\"grant\"] == \"browser_restore:$bid_a:$B1\" and e[\"default\"] == \"yes\" and \"先自动备份\" in e[\"detail\"]" && [ "$(cat "$AD/chrome/Default/marker")" = two ]'
out=$(runev CCA_GRANT="browser_restore:$bid_a:20200101-000000" cca browser restore alice "$B1" 2>&1); rc=$?
ok "别的备份的同意不算数" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"grant\"] == \"browser_restore:$bid_a:$B1\"" && [ "$(cat "$AD/chrome/Default/marker")" = two ]'
out=$(runev CCA_GRANT="browser_restore:$bid_a:$B1" cca browser restore alice "$B1" 2>&1); rc=$?
B2=$(ls "$AD/browser-backups" | grep -E '^[0-9]{8}-[0-9]{6}(-[0-9]+)?$' | grep -vx "$B1" | tail -n 1)
ok "同意以后（CCA_GRANT）：换回那一份，现在的先自动备份（恢复前自动备份，换错了还能换回来）；result 事件 browser_restore" '[ $rc -eq 0 ] && [ "$(cat "$AD/chrome/Default/marker")" = one ] && [ -n "$B2" ] && [ "$(cat "$AD/browser-backups/$B2/profile/Default/marker")" = two ] && "$TESTBIN" check -f "b=$AD/browser-backups/$B2/backup.json" "b[\"auto\"] == \"restore\"" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"browser_restore\"" && printf "%s" "$out" | grep -qF "要换回去用 cca browser restore alice@example.com $B2"'
mv "$H/.cca/teams" "$T/cst.teams"   # 在 Team 里的用 Team 的密钥加密、不问口令（tests/browser_data.rs）：这几条要的是设口令的那一种
out=$(run CCA_TTY="$(ans short short "$PW" "$PW-x" "$PW" "$PW")" cca browser export alice "$T/alice.ccab" 2>&1); rc=$?
ok "cca browser export（终端里）：口令问两遍（太短、两次不一样都重问），Cookie 和书签、Local Storage 一起用口令加密成文件（只给自己读写、里面没有明文），说要像密码一样保管" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "口令至少 8 个字符：再来一次" && printf "%s" "$out" | grep -q "两次输入的不一样：再来一次" && printf "%s" "$out" | grep -qF "导出好了 alice@example.com 的浏览器资料：$T/alice.ccab（1 条 Cookie" && [ "$(head -c 4 "$T/alice.ccab")" = CCAB ] && [ "$(stat -f %Lp "$T/alice.ccab")" = 600 ] && ! grep -q sk-BROWSER-REGRESS-1 "$T/alice.ccab" && printf "%s" "$out" | grep -q "和密码一样保管"'
ok "CCA-Chromium 纯离线导出：直接用钥匙串主密钥解密 SQLite v11 Cookie，不起任何无界面 CDP 浏览器进程；主密钥经 security -i 存入钥匙串，不进命令行" '[ ! -s "$H/fake-chrome.log" ] && [ "$(head -c 15 "$AD/chrome/Default/Cookies")" = "SQLite format 3" ] && [ -s "$T/keychain/cca-browser-safe-storage/master-key-v1" ] && ! grep -qF "$(cat "$T/keychain/cca-browser-safe-storage/master-key-v1")" security.log "$T/env.log"'
out=$(run CCA_TTY="$(ans)" cca browser export alice "$T/alice.ccab" 2>&1); rc=$?
ok "导出到已经有了的文件：不加 --force 不覆盖（输口令之前就说）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "已经有了：换个名字，或者加 --force 覆盖"'
a='{"browser.export":[{"pw":"short","pw2":"short"},{"pw":"'"$PW"'","pw2":"'"$PW"'"}]}'
out=$(sess "$a" -- cca browser export alice "$T/alice2.ccab" --force 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_browser_export.jsonl"
ok "App 里导出（提问会话）：口令一页问完（两个密文框），太短的带着原因重问；口令不进事件文件和输出；result 事件 browser_export" '[ $rc -eq 0 ] && [ "$(asks)" = "browser.export browser.export" ] && evq "e.get(\"seq\") == 2 and e[\"fields\"][0][\"kind\"] == \"secret\" and e[\"fields\"][0][\"error\"] == \"口令至少 8 个字符\"" && [ "$(lastres)" = browser_export ] && ! grep -qF "$PW" "$T/ev.jsonl" && ! printf "%s" "$out" | grep -qF "$PW" && [ -f "$T/alice2.ccab" ]'
mv "$T/cst.teams" "$H/.cca/teams"
run "$T/cca-test" chrome-jar put "$AD/chrome" '[{"name":"other","value":"v","domain":".example.com","path":"/","expires":-1,"secure":true}]'
a='{"browser.pass":[{"pw":"wrong horse battery"},{"pw":"'"$PW"'"}],"browser.import":[{"v":"y"}]}'
out=$(sess "$a" -- cca browser import alice "$T/alice2.ccab" 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_browser_import.jsonl"
ok "App 里导入（提问会话）：先问口令（不对的带着原因重问），再问要不要换掉（说是哪台设备上导出的、几条 Cookie）；口令不进事件文件；result 事件 browser_import" '[ $rc -eq 0 ] && [ "$(asks)" = "browser.pass browser.pass browser.import" ] && evq "e.get(\"q\") == \"browser.pass\" and e.get(\"seq\") == 2 and \"口令不对\" in e[\"fields\"][0][\"error\"]" && grep -q "1 条 Cookie" "$T/ev.jsonl" && [ "$(lastres)" = browser_import ] && ! grep -qF "$PW" "$T/ev.jsonl"'
jar=$(run "$T/cca-test" chrome-jar get "$AD/chrome" | "$TESTBIN" val -f d=- '",".join(c["name"] + "=" + c["value"] for c in d)')
gj state > "$GF/state_browser.json"
ok "导入以后：Cookie 用这台的钥匙串主密钥纯离线重加密回 SQLite v11（这台的 CCA-Chromium 读得出，零 CDP 进程），没导出的（历史这些）不带过来；原来的先自动备份（导入前自动备份）；_gui state 里记着固定芯片档位与导入来源" '[ "$jar" = sessionKey=sk-BROWSER-REGRESS-1 ] && [ ! -s "$H/fake-chrome.log" ] && [ ! -e "$AD/chrome/Default/marker" ] && jok "(lambda b: b[\"backups\"][0][\"auto\"] == \"import\" and (b[\"chip\"].startswith(\"Apple M\") or b[\"chip\"].startswith(\"Apple A\")) and b[\"from\"][\"device\"] and b[\"from\"][\"at_epoch\"] > 0 and len(b[\"id\"]) == 16 and b[\"used\"] and b[\"keep\"] == 5)(acct(0, \"alice@example.com\")[\"browser\"]) and acct(0, \"alice@example.com\")[\"can\"][\"browser\"]" < "$GF/state_browser.json"'
edit_table 'j["bob@example.com"] = "US-C"'   # 另一个 Claude 账号（这时候的账号表里只有 alice 和第三方 API 的 kimi）：用完就去掉，不同步路由器
out=$(run CCA_TTY="$(ans "$PW")" cca browser import bob@example.com "$T/alice2.ccab" 2>&1); rc=$?
edit_table 'j.pop("bob@example.com")'
out2=$(run CCA_TTY="$(ans "$PW")" cca codex browser import dave "$T/alice2.ccab" 2>&1); rc2=$?
ok "导入到别的账号、别的工具的账号：不收，说这是谁的、该用哪个命令" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "这份是 alice@example.com 的浏览器资料，不是 " && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "用 cca browser import 导入"'
out=$(run CCA_TTY="$(ans "$PW" y)" cca browser import "$T/alice.ccab" 2>&1); rc=$?
ok "cca browser import 文件（终端里，不写账号）：照文件里的邮箱找到这台的账号，问口令、问要不要换" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "导入好了：alice@example.com 的浏览器换成了 .* 上导出的那一份（1 条 Cookie）"'
mkdir -p "$DD/chrome/Default"; printf dave-one > "$DD/chrome/Default/Cookies"; : > "$DD/chrome/Local State"
out=$(runev cca codex browser backup dave 2>&1); rc=$?
ok "cca codex browser backup：ChatGPT 账号的一样（备份在 Codex 的账号目录里），result 事件带着 Codex 的账号" '[ $rc -eq 0 ] && ls "$DD/browser-backups" | grep -qE "^[0-9]{8}-[0-9]{6}" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"browser_backup\" and e[\"tool\"] == \"codex\""'
out=$(run cca help 2>&1)
ok "cca help 有浏览器资料与内核管理这几条" 'printf "%s" "$out" | grep -qF "cca browser backup [账号] | restore [账号] [编号]" && printf "%s" "$out" | grep -qF "cca browser export <账号> <文件> | import [账号] <文件>" && printf "%s" "$out" | grep -qF "cca browser kernel"'
# CCA-Chromium 内核管理与维护者 --owner 直签 Pro（统一经 Team 商业网关预签名 HTTPS 分发，不再走任何 GitHub 方案）。前面给 alice 启用用的那个 Team 不要了
CS_KEY=""; rm -rf "$H/.cca/kernels" "$H/.cca/teams"
mk_cr_rel() {   # 版本 Chromium的版本 [real]：授权网关现在发布的内核。real：真的 DMG（后台的自动更新在空环境里用系统自己的 hdiutil，不认沙箱里假的那个）
	local ver="$1" crv="$2" dmg="CCA-Chromium-$1-macos-arm64.dmg" sz sha d="$T/cr-dmg"
	if [ "${3:-}" = real ]; then
		rm -rf "$d"; mkdir -p "$d"; "$TESTBIN" chromium-app "$d" "$crv" >/dev/null
		cp "$TESTBIN" "$d/CCA Chromium.app/Contents/MacOS/Chromium"; chmod 755 "$d/CCA Chromium.app/Contents/MacOS/Chromium"
		/usr/bin/codesign --force --sign - "$d/CCA Chromium.app" >/dev/null 2>&1
		/usr/bin/hdiutil create -quiet -ov -srcfolder "$d" -format UDZO "$CS/kernels/$dmg"
	else
		printf 'FAKE-CCA-CHROMIUM-DMG %s\n' "$crv" > "$CS/kernels/$dmg"
	fi
	sz=$(wc -c < "$CS/kernels/$dmg" | tr -d ' ')
	sha=$(shasum -a 256 "$CS/kernels/$dmg" | awk '{print $1}')
	printf '{"version":"%s","chromium_version":"%s","dmg":"%s","size":%s,"sha256":"%s"}\n' "$ver" "$crv" "$dmg" "$sz" "$sha" > "$CS/kernels/release.json"
}
out=$(run cca browser kernel install 2>&1); rc=$?
ok "没激活浏览器服务时单独装内核：不装，说去运行安装引导（cca browser setup）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "cca browser setup"'
out=$(run CCA_COMMERCIAL_PUBKEY="$CS_PUB" cca team activate --owner --owner-key "$CS/wrong_ed25519" --endpoint "$CS_URL" --pins "$CS_PIN" 2>&1); rc=$?
ok "cca team activate --owner：伪造的私钥无法通过商业网关挑战签名核验" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "私钥签名校验未通过"'
out=$(runev env CCA_COMMERCIAL_PUBKEY="$CS_PUB" cca team activate --owner --owner-key "$CS/owner_ed25519" --endpoint "$CS_URL" --pins "$CS_PIN" 2>&1); rc=$?
ok "cca team activate --owner：维护者离线私钥完成一次性挑战签名，直接激活 Pro 套餐（表上的十倍：200 个独立浏览器）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "激活好了「个人组」：● Pro，独立浏览器 [0-9]*/200" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_activated\""'
rm -f "$T/app-open/$((900000000 + $$))"
mk_cr_rel 159.0.8154.108-cca.1 159.0.8154.108
out=$(sess '{"browser.kernel_install":[{"v":"y"}]}' -- /usr/bin/env CCA_COMMERCIAL_PUBKEY="$CS_PUB" CCA_BROWSER_ARCH=arm64 CCA_CHROMIUM_APP= CCA_CHROME_APP= CCA_SYSTEM_CHROME_APP= cca web alice 2>&1); rc=$?
ok "首次打开浏览器未装 CCA-Chromium：提问会话问 browser.kernel_install，经 Team 预签名 HTTPS 下载校验 SHA-256 与签名一键装入 ~/.cca/kernels/cca-chromium 并继续打开" '[ $rc -eq 0 ] && [ "$(asks)" = "browser.kernel_install" ] && [ -d "$H/.cca/kernels/cca-chromium/versions/159.0.8154.108-cca.1/CCA Chromium.app" ] && "$TESTBIN" check -f "p=$H/.cca/kernels/cca-chromium/current.json" "p[\"version\"] == \"159.0.8154.108-cca.1\""'
mk_cr_rel 159.0.8154.108-cca.2 159.0.8154.108
out=$(runev env CCA_COMMERCIAL_PUBKEY="$CS_PUB" cca browser kernel update 2>&1); rc=$?
ok "cca browser kernel update：零停机热升级到新版本目录并切换 current.json（保留 previous_version 供回滚），发 result 事件 browser_kernel" '[ $rc -eq 0 ] && "$TESTBIN" check -f "p=$H/.cca/kernels/cca-chromium/current.json" "p[\"version\"] == \"159.0.8154.108-cca.2\" and p[\"previous_version\"] == \"159.0.8154.108-cca.1\"" && [ -d "$H/.cca/kernels/cca-chromium/versions/159.0.8154.108-cca.1/CCA Chromium.app" ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"browser_kernel\""'
out=$(runev env CCA_COMMERCIAL_PUBKEY="$CS_PUB" cca browser kernel rollback 2>&1); rc=$?
st_k=$(run CCA_COMMERCIAL_PUBKEY="$CS_PUB" cca browser kernel status 2>&1)
ok "cca browser kernel rollback & status：一键原子回滚到上一版，status 显示当前激活的内核版本、经哪个 Team 的浏览器服务下载和它的档位" '[ $rc -eq 0 ] && "$TESTBIN" check -f "p=$H/.cca/kernels/cca-chromium/current.json" "p[\"version\"] == \"159.0.8154.108-cca.1\"" && printf "%s" "$st_k" | grep -qF "159.0.8154.108-cca.1" && printf "%s" "$st_k" | grep -qF "「个人组」 ● Pro"'
# 安装引导（cca browser setup）：开免费版（不用注册）、下载、给账号启用，一次做完，什么都不用填；各档的徽标；Team 给账号定的配置
#（docs/dev/browser.md「安装引导」「套餐」「配置的同步」）。网关只认 $CSE 里的这一台：别的命令都不带它，绝不连线上的
rm -rf "$H/.cca/kernels" "$H/.cca/teams"; rm -f "$T/app-open/$((900000000 + $$))"
CSE=(CCA_COMMERCIAL_ENDPOINT="$CS_URL" CCA_COMMERCIAL_PINS="$CS_PIN" CCA_COMMERCIAL_PUBKEY="$CS_PUB" CCA_BROWSER_ARCH=arm64 CCA_CHROMIUM_APP= CCA_CHROME_APP= CCA_SYSTEM_CHROME_APP=)
cp "$H/.cca/accounts.json" "$T/tbl.bak"; cp "$H/.cca/config.json" "$T/cfg.bak"
edit_table 'j["bob@example.com"] = "US-C"; j["carol@example.com"] = "US-D"; j["erin@example.com"] = "US-B"'; run CCA_YES=1 cca router sync -y >/dev/null 2>&1 </dev/null
cp "$H/.cca/accounts.json" "$T/tbl.setup"
out=$(runev "${CSE[@]}" cca web alice 2>&1); rc=$?
run "${CSE[@]}" cca _gui state > "$T/st.setup" 2>/dev/null </dev/null
ok "浏览器还没准备好时打开网页版（不能问的时候）：不退回系统的浏览器，说差哪一步；App 收到 terminal 事件 browser_setup（在 App 里接着装）；_gui state 里说下一步是下载、不用注册" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"no_chrome\" and \"还没准备好\" in e[\"message\"]" && evq "e[\"ev\"] == \"terminal\" and e[\"code\"] == \"browser_setup\" and e[\"argv\"] == [\"browser\", \"setup\", \"alice@example.com\"]" && jok "(lambda s: s[\"ready\"] is False and s[\"step\"] == \"kernel\" and s[\"action\"] == \"install\" and s[\"team\"] is None and \"不用注册\" in s[\"why\"] and [x[\"id\"] for x in s[\"steps\"]] == [\"kernel\", \"slot\"])(acct(0, \"alice@example.com\")[\"browser\"][\"setup\"])" < "$T/st.setup"'
out=$(run "${CSE[@]}" CCA_TTY="$(ans n)" cca web alice 2>&1); rc=$?
sess '{}' -- /usr/bin/env "${CSE[@]}" cca web alice >/dev/null 2>&1; rc2=$?; cp "$T/ev.jsonl" "$GF/prompts_browser_setup.jsonl"
ok "打开网页版时才走到安装引导的先问一句：不装（终端里答不、App 里取消）的话什么都不建、不下载，说以后怎么接着做" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "没有安装：以后运行 cca browser setup 接着做" && [ $rc2 -ne 0 ] && [ "$(asks)" = browser.kernel_install ] && evq "e.get(\"q\") == \"browser.kernel_install\" and \"不用注册\" in e[\"fields\"][0][\"detail\"]" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cancelled\"" && [ ! -e "$H/.cca/teams/index.json" ] && [ ! -e "$H/.cca/kernels" ]'
out=$(sess '{}' -- /usr/bin/env "${CSE[@]}" cca browser setup alice 2>&1); rc=$?
ok "安装引导（提问会话）：什么都不问，开免费版、下载、启用一次走完，只启用点名的这个账号；建的「个人组」不动账号表；result 事件 browser_setup" '[ $rc -eq 0 ] && [ -z "$(asks)" ] && [ "$(lastres)" = browser_setup ] && printf "%s" "$out" | grep -q "激活好了「个人组」：○ Free，独立浏览器 1/3" && [ -d "$H/.cca/kernels/cca-chromium/versions/159.0.8154.108-cca.2/CCA Chromium.app" ] && cmp -s "$H/.cca/accounts.json" "$T/tbl.setup"'
out=$(run "${CSE[@]}" CCA_TTY="$(ans)" cca browser setup alice 2>&1); rc=$?
ls_t=$(run "${CSE[@]}" cca team ls 2>&1); pl_t=$(run "${CSE[@]}" cca team plans 2>&1)
st_t=$(run "${CSE[@]}" cca team activate 2>&1); fr_t=$(run "${CSE[@]}" cca team activate 个人组 --free 2>&1)
ok "都好了再运行一次：什么都不问，说怎么打开；cca team ls 和 cca team plans 说现在是哪一档（不上色时靠记号也分得开）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "准备好了：打开网页版运行 cca web alice@example.com" && printf "%s" "$ls_t" | grep -q "^○ Free  个人组（[0-9a-f]\{8\}）  你创建的$" && printf "%s" "$ls_t" | grep -q "^  独立浏览器 1/3 个账号$" && printf "%s" "$pl_t" | grep -q "○ Free.*● Pro.*◆ Max.*✦ Ultra" && printf "%s" "$pl_t" | grep -qF "▲ 现在" && printf "%s" "$pl_t" | grep -q "设备都不限"'
ok "cca team activate：激活过的什么都不写是说现在怎样；--free 再来一遍还是它，说名额不够用的时候怎么办" 'printf "%s" "$st_t" | grep -q "^○ Free  个人组  你创建的$" && printf "%s" "$st_t" | grep -q "◆ Max\|● Pro" && printf "%s" "$fr_t" | grep -q "激活好了「个人组」：○ Free，独立浏览器 1/3" && printf "%s" "$fr_t" | grep -q "名额不够用的时候：cca team upgrade [0-9a-f]*（"'
mn_t=$(run "${CSE[@]}" CCA_TTY="$(ans q)" cca 2>&1); bn_t=$(run "${CSE[@]}" CCA_TTY="$(ans)" cca @alice --version 2>&1)
ok "选账号的菜单标题下面、启动时的横幅里说这台设备的 Team 是哪一档" 'printf "%s" "$mn_t" | grep -A1 "选择 Claude 账号" | grep -q "^○ Free 个人组$" && printf "%s" "$bn_t" | grep -q "^  Team  ○ Free 个人组$"'
for e in bob carol; do run "${CSE[@]}" cca team browser-profile 个人组 add "claude:$e@example.com" >/dev/null 2>&1; done   # 免费版的三个名额占满
run "${CSE[@]}" cca _gui state > "$GF/state_browser_setup.json" 2>/dev/null </dev/null
ok "_gui state：alice 都好了，配置和 Team 的一致（这台先用着的那一份定给了 Team）；没轮到名额的 erin 差「启用」这一步、说满了；config.teams 里是哪一档、哪些账号启用了、还有哪些没有；config.browser_plans 是四档" 'jok "(lambda a, b, p: a[\"setup\"][\"ready\"] and a[\"config\"][\"state\"] == \"synced\" and a[\"config\"][\"rev\"] == 1 and b[\"setup\"][\"step\"] == \"slot\" and b[\"setup\"][\"action\"] == \"upgrade\" and \"3/3\" in b[\"setup\"][\"why\"] and p[\"plan\"] == \"free\" and p[\"tier\"] == \"entry\" and p[\"next\"][\"id\"] == \"pro\" and \"alice@example.com\" in p[\"browser_profiles\"][\"claude\"] and \"erin@example.com\" in p[\"idle_profiles\"][\"claude\"])(acct(0, \"alice@example.com\")[\"browser\"], acct(0, \"erin@example.com\")[\"browser\"], d[\"config\"][\"teams\"][0][\"browser_plan\"]) and [p[\"id\"] for p in d[\"config\"][\"browser_plans\"]] == [\"free\", \"pro\", \"max\", \"ultra\"]" < "$GF/state_browser_setup.json"'
a='{"browser.setup_full":[{"v":"upgrade"}],"team.activate_code":[{"code":"NOPE"},{"code":"MAX-1"}]}'
out=$(sess "$a" -- /usr/bin/env "${CSE[@]}" cca browser setup erin@example.com 2>&1); rc=$?
ok "名额满了（免费版）：问怎么办，升级（这台授权网关没有开通在线付款：直接问激活码；没有这个码的当场重输，码不进事件文件和输出）到 Max，接着就给这个账号启用" '[ $rc -eq 0 ] && [ "$(asks)" = "browser.setup_full team.activate_code team.activate_code" ] && evq "e.get(\"q\") == \"browser.setup_full\" and [o[\"value\"] for o in e[\"fields\"][0][\"options\"]] == [\"upgrade\", \"rm\"]" && evq "e.get(\"q\") == \"team.activate_code\" and e[\"fields\"][0][\"kind\"] == \"secret\" and e[\"fields\"][0][\"error\"]" && [ "$(lastres)" = browser_setup ] && printf "%s" "$out" | grep -q "激活好了「个人组」：◆ Max，独立浏览器 [0-9]*/60" && printf "%s" "$out" | grep -q "用到 20[0-9-]*" && ! grep -q "MAX-1" "$T/ev.jsonl" && ! printf "%s" "$out" | grep -q "MAX-1"'
out=$(runev "${CSE[@]}" cca team browser-profile 个人组 rm claude:alice@example.com 2>&1); rc=$?; rv=$(lastres)
out2=$(runev "${CSE[@]}" cca web alice 2>&1); rc2=$?
ok "移出一个账号（result 事件 team_browser_profile）：它的网页版不打开，说还没给它启用，App 里接着启用" '[ $rc -eq 0 ] && [ "$rv" = team_browser_profile ] && [ $rc2 -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"browser_quota\"" && evq "e[\"ev\"] == \"terminal\" and e[\"code\"] == \"browser_setup\""'
out=$(sess '{"browser.setup_slot":[{"v":"y"}]}' -- /usr/bin/env "${CSE[@]}" cca web alice 2>&1); rc=$?
ok "App 里打开还没准备好的账号的网页版（提问会话）：先问要不要启用，弄好了接着打开，不顺带登录" '[ $rc -eq 0 ] && [ "$(asks)" = browser.setup_slot ] && [ "$(lastres)" = opened ] && [ "$(evn terminal)" = 0 ]'
rm -f "$T/app-open/$((900000000 + $$))"
(exec -a "$AD/chrome" sleep 60) & hp=$!; ln -sfn "$(hostname)-$hp" "$AD/chrome/SingletonLock"   # alice 的浏览器开着：SingletonLock 指着一个命令行里带着这份资料的进程
out=$(sess '{"team.browser_model":[{"v":"any"}]}' -- /usr/bin/env "${CSE[@]}" cca team browser-config 个人组 new claude:alice@example.com 2>&1); rc=$?; rv=$(lastres)
cf_t=$(run "${CSE[@]}" cca browser config alice 2>&1)
kill "$hp" 2>/dev/null; wait "$hp" 2>/dev/null; rm -f "$AD/chrome/SingletonLock"
ok "给账号重新定一份浏览器的配置：问要什么样的电脑（result 事件 team_browser_config）；这台开着它的浏览器：开着的不动，说下次打开时换上（没开着的当场换上，在 suite 的 browser_plans）" '[ $rc -eq 0 ] && [ "$(asks)" = team.browser_model ] && [ "$rv" = team_browser_config ] && printf "%s" "$cf_t" | grep -q "「个人组」换了新的一版，下次打开时换上"'
"$TESTBIN" edit --indent 2 --unicode "j=$AD/browser.json" 'j.pop("cfg")'   # 像以前的 cca 建的、别处导入的：一直用着自己的那一份
cp "$AD/browser.json" "$T/bj.before"
out=$(runev "${CSE[@]}" cca browser config team alice 2>&1); rc=$?
ok "在用自己那一份的不悄悄换：改用 Team 的要先同意（browser_config，范围是账号目录名:team，说网站会当成换了一台电脑），没同意什么都不动" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"browser_config\" and e[\"scope\"] == \"$bid_a:team\" and e[\"grant\"] == \"browser_config:$bid_a:team\" and \"换了一台电脑\" in e[\"detail\"]" && cmp -s "$AD/browser.json" "$T/bj.before"'
out=$(runev "${CSE[@]}" CCA_GRANT="browser_config:$bid_a:team" cca browser config team alice 2>&1); rc=$?; rv=$(lastres)
run "${CSE[@]}" cca _gui state > "$T/st.cfg" 2>/dev/null </dev/null
out2=$(runev "${CSE[@]}" CCA_GRANT="browser_config:$bid_a:own" cca browser config own alice 2>&1); rc2=$?
run "${CSE[@]}" cca _gui state > "$T/st.cfg2" 2>/dev/null </dev/null
ok "同意以后换成 Team 的（自己原来的留着）；再同意一次换回自己的（和 Team 的不一样，照实说）" '[ $rc -eq 0 ] && [ "$rv" = browser_config ] && jok "(lambda c: c[\"state\"] == \"synced\" and c[\"own_kept\"])(acct(0, \"alice@example.com\")[\"browser\"][\"config\"])" < "$T/st.cfg" && [ $rc2 -eq 0 ] && [ "$(lastres)" = browser_config ] && jok "(lambda c: c[\"state\"] == \"differs\" and c[\"theirs\"][\"chip\"])(acct(0, \"alice@example.com\")[\"browser\"][\"config\"])" < "$T/st.cfg2"'
# 指定机型和系统（cca browser config set，docs/dev/browser.md「指定机型和系统」）：App 里问着选，手机的远程管理、脚本带着参数来
out=$(sess '{"browser.config_model":[{"v":"apple-m5-mbp14"}],"browser.config_os":[{"v":"26.6.2"}]}' -- /usr/bin/env "${CSE[@]}" cca browser config set alice 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_browser_config.jsonl"
run "${CSE[@]}" cca _gui state > "$T/st.cfg" 2>/dev/null </dev/null
ok "给账号的浏览器指定机型和系统（App 里）：先问哪一款、再问哪一版，系统只列这一款装得上的、新的在前；自己选的不另外要同意；用着自己那一份的只改这台 Mac" '[ $rc -eq 0 ] && [ "$(asks)" = "browser.config_model browser.config_os" ] && [ "$(evn consent)" = 0 ] && [ "$(lastres)" = browser_config ] && evq "e.get(\"q\") == \"browser.config_model\" and \"只改这台 Mac\" in e[\"message\"]" && evq "e.get(\"q\") == \"browser.config_os\" and e[\"fields\"][0][\"options\"][-1][\"value\"] == \"26.5.1\" and e[\"fields\"][0][\"options\"][0][\"value\"] > \"26.6.2\"" && jok "acct(0, \"alice@example.com\")[\"browser\"][\"config\"][\"pick\"] == {\"model\": \"apple-m5-mbp14\", \"os\": \"26.6.2\", \"team\": False}" < "$T/st.cfg"'
cp "$AD/browser.json" "$T/bj.before"
runev "${CSE[@]}" cca browser config set alice --model apple-m6-mini-12c --macos 26.7.4 >/dev/null 2>&1; rc2=$?
bad=$(evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"browser_config_bad\" and \"27.0.0\" in e[\"message\"]" && echo 1)
out=$(runev "${CSE[@]}" cca browser config set alice --model apple-m6-mini-12c --macos 27.0 2>&1); rc=$?
ok "带着机型和系统来的先要同意（browser_config，范围里有机型和系统，说从什么换成什么），没同意什么都不动；这一款装不了的系统不收（browser_config_bad，说它最早的是哪一版）" '[ $rc -ne 0 ] && [ $rc2 -ne 0 ] && [ "$bad" = 1 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"browser_config\" and e[\"scope\"] == \"$bid_a:set:apple-m6-mini-12c:27.0\" and \"Apple M6\" in e[\"question\"] and \"Apple M5\" in e[\"detail\"] and \"换了一台电脑\" in e[\"detail\"]" && cmp -s "$AD/browser.json" "$T/bj.before"'
out=$(runev "${CSE[@]}" CCA_GRANT="browser_config:$bid_a:set:apple-m6-mini-12c:27.0" cca browser config set alice --model apple-m6-mini-12c --macos 27.0 2>&1); rc=$?; rv=$(lastres)
cf_t=$(run "${CSE[@]}" cca browser config alice 2>&1)
ok "同意以后换上：只改了机型、系统那几样，种子不动，cca browser config 说的就是它" '[ $rc -eq 0 ] && [ "$rv" = browser_config ] && printf "%s" "$cf_t" | grep -q "Mac mini (2026) · Apple M6 · 12 核" && printf "%s" "$cf_t" | grep -q "macOS 27\.0" && "$TESTBIN" check -f "a=$T/bj.before" -f "b=$AD/browser.json" "a[\"fingerprint\"][\"seed\"] == b[\"fingerprint\"][\"seed\"] and a[\"id\"] == b[\"id\"] and b[\"fingerprint\"][\"os_version\"] == \"27.0.0\""'
out=$(sess '{"browser.config_model":[{"v":"apple-m4-air15"}],"browser.config_os":[{"v":"26.7.3"}]}' -- /usr/bin/env "${CSE[@]}" cca browser config set erin@example.com 2>&1); rc=$?
run "${CSE[@]}" cca _gui state > "$T/st.cfg" 2>/dev/null </dev/null
ok "用着 Team 那一份、这台又管得了这个 Team 的：改的是 Team 给它定的，版本加一，说拿到它的每台 Mac 下次打开时换上" '[ $rc -eq 0 ] && [ "$(lastres)" = browser_config ] && evq "e.get(\"q\") == \"browser.config_model\" and \"「个人组」给它定的那一份\" in e[\"message\"]" && printf "%s" "$out" | grep -q "「个人组」给它定的第 2 版" && jok "(lambda c: c[\"rev\"] == 2 and c[\"pick\"] == {\"model\": \"apple-m4-air15\", \"os\": \"26.7.3\", \"team\": True})(acct(0, \"erin@example.com\")[\"browser\"][\"config\"])" < "$T/st.cfg"'
# 用这台 Mac 的真实硬件（过验证，默认的；读得出硬件时是第一项，docs/dev/browser.md「真实硬件」）：CCA_HOST_MAC 是假的一台（沙箱里才认，别处是 none）
HM=(CCA_HOST_MAC='Apple M4|10|16|494|26.7.4')
cp "$AD/browser.json" "$T/bj.before"
out=$(runev "${CSE[@]}" "${HM[@]}" cca browser config set alice --model host 2>&1); rc=$?
ok "带着 host 来的也先要同意（范围是账号目录名:set:host:-，不带系统），说换成真实硬件（不写这台的芯片和系统）；没同意什么都不动" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"browser_config\" and e[\"scope\"] == \"$bid_a:set:host:-\" and \"的浏览器换成 真实硬件 吗？\" in e[\"question\"] and \"换了一台电脑\" in e[\"detail\"]" && cmp -s "$AD/browser.json" "$T/bj.before"'
out=$(sess '{"browser.config_model":[{"v":"host"}]}' -- /usr/bin/env "${CSE[@]}" "${HM[@]}" cca browser config set alice 2>&1); rc=$?
run "${CSE[@]}" "${HM[@]}" cca _gui state > "$T/st.cfg" 2>/dev/null </dev/null
ok "读得出这台 Mac 的硬件：第一项是它的真实硬件（说默认用它；这里写着这台的芯片和系统，好和别的机型比），选了它不问系统、不另外要同意；_gui state 说用的就是它（config.now.host，pick 的机型是 host、系统是这台的）" '[ $rc -eq 0 ] && [ "$(asks)" = browser.config_model ] && [ "$(evn consent)" = 0 ] && [ "$(lastres)" = browser_config ] && evq "e.get(\"q\") == \"browser.config_model\" and e[\"fields\"][0][\"options\"][0][\"value\"] == \"host\" and e[\"fields\"][0][\"options\"][0][\"note\"] == \"Apple M4 · 10 核 · macOS 26.7.4\" and \"默认用这台 Mac 的真实硬件\" in e[\"message\"]" && jok "(lambda c: has(c[\"now\"], {\"host\": True, \"chip\": \"Apple M4\", \"os\": \"26.7.4\"}) and c[\"pick\"] == {\"model\": \"host\", \"os\": \"26.7.4\", \"team\": False})(acct(0, \"alice@example.com\")[\"browser\"][\"config\"])" < "$T/st.cfg"'
runev "${CSE[@]}" "${HM[@]}" cca browser config set alice --model host --macos 26.6.2 >/dev/null 2>&1; rc=$?
bad=$(evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"browser_config_bad\"" && echo 1)
runev "${CSE[@]}" cca browser config set alice --model host >/dev/null 2>&1; rc2=$?
ok "真实硬件的系统就是这台的：写了系统的不收；读不出这台的硬件时不给选它（都是 browser_config_bad）" '[ $rc -ne 0 ] && [ "$bad" = 1 ] && [ $rc2 -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"browser_config_bad\" and \"读不出\" in e[\"message\"]"'
runev "${CSE[@]}" CCA_GRANT="browser_config:$bid_a:set:apple-m6-mini-12c:27.0" cca browser config set alice --model apple-m6-mini-12c --macos 27.0 >/dev/null 2>&1   # 换回上面那一款，下面接着用
# 内核的自动更新（docs/dev/browser.md「内核的自动更新」）：_kernel-update 是启动时 kernel_hook 在后台起的那一个（开发模式不起，11b 里测）
rm -f "$T/app-open/$((900000000 + $$))"
out=$(runev "${CSE[@]}" cca browser kernel auto off alice 2>&1); rc=$?; rv=$(lastres)
mk_cr_rel 159.0.8154.108-cca.3 159.0.8154.108 real
run "${CSE[@]}" cca _kernel-update >/dev/null 2>&1 </dev/null
run "${CSE[@]}" cca _gui state > "$T/st.cfg" 2>/dev/null </dev/null
: > open.log; run "${CSE[@]}" cca web alice >/dev/null 2>&1 </dev/null; op_t=$(cat open.log)
ok "有账号跟着自动更新：后台查到新内核就装好、换上，不用点；关掉了的账号停在原来那一版（_gui state 说已经有哪一版，打开的还是它）" '[ $rc -eq 0 ] && [ "$rv" = browser_kernel ] && printf "%s" "$out" | grep -q "停在 CCA-Chromium 159.0.8154.108-cca.2" && "$TESTBIN" check -f "p=$H/.cca/kernels/cca-chromium/current.json" "p[\"version\"] == \"159.0.8154.108-cca.3\"" && jok "acct(0, \"alice@example.com\")[\"browser\"][\"kernel\"] == {\"version\": \"159.0.8154.108-cca.2\", \"auto\": False, \"newer\": \"159.0.8154.108-cca.3\"} and acct(0, \"erin@example.com\")[\"browser\"][\"kernel\"] == {\"version\": \"159.0.8154.108-cca.3\", \"auto\": True, \"newer\": None}" < "$T/st.cfg" && printf "%s" "$op_t" | grep -q "versions/159.0.8154.108-cca.2/CCA Chromium.app"'
rm -f "$T/app-open/$((900000000 + $$))"
out=$(run "${CSE[@]}" cca browser kernel auto on alice 2>&1); : > open.log; run "${CSE[@]}" cca web alice >/dev/null 2>&1 </dev/null; op_t=$(cat open.log)
ok "重新打开自动更新：下次打开就用最新的" 'printf "%s" "$out" | grep -q "跟着自动更新内核：现在是 CCA-Chromium 159.0.8154.108-cca.3" && printf "%s" "$op_t" | grep -q "versions/159.0.8154.108-cca.3/CCA Chromium.app"'
rm -f "$T/app-open/$((900000000 + $$))"; mk_cr_rel 159.0.8154.108-cca.2 159.0.8154.108
rm -rf "$H/.cca/kernels"
out=$(run "${CSE[@]}" CCA_TTY="$(ans)" cca browser setup alice 2>&1); rc=$?
ok "终端里自己运行 cca browser setup：先列两步各好了没有，差下载就直接下载，不再逐步问；第一次装的不说有上一版" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "› 下载浏览器  从「个人组」的通道下载" && printf "%s" "$out" | grep -q "CCA-Chromium 159.0.8154.108-cca.2 装好了（/.*CCA Chromium.app）" && ! printf "%s" "$out" | grep -q "上一版" && printf "%s" "$out" | grep -qF "准备好了"'
printf '{"MAX-1": {"plan": "max", "revoked": true}}\n' > "$CS/codes.json"
run "${CSE[@]}" cca _team-sync >/dev/null 2>&1; ls_t=$(run "${CSE[@]}" cca team ls 2>&1)
ok "激活码退了款：后台同步 Team 时顺带和授权网关对一遍，换回免费版" 'printf "%s" "$ls_t" | grep -q "^○ Free  个人组（"'
out=$(runev "${CSE[@]}" cca browser push erin@example.com 2>&1); rc=$?   # 名额里的一个：alice 排在三个名额后面，先碰到的是名额
run "${CSE[@]}" cca _gui state > "$T/st.cfg" 2>/dev/null </dev/null
ok "免费版没有云端备份：cca browser push 说要付费的套餐（browser_no_cloud），App 里也没有存、取的（browser.cloud 是 null）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"browser_no_cloud\" and \"没有云端备份\" in e[\"message\"]" && jok "(lambda b: b[\"cloud\"] is None and b[\"sync\"] is None)(acct(0, \"erin@example.com\")[\"browser\"])" < "$T/st.cfg"'
# 在线付款（cca team upgrade，docs/dev/browser.md「在线付款」）：授权网关在原来的端口上、接着假的 Stripe 重新起来。付款的人：$SF/pay_after 里的数是
# cca 问过几次以后算付好了（0 是早就付好了），没有这个文件就是一直没付
SF="$T/stripe"; mkdir -p "$SF"
"$TESTBIN" stripe-fake "$SF" >>"$SF/log" 2>&1 &
SF_PID=$!; TMPIDS="$TMPIDS $SF_PID"
for i in $(seq 1 50); do [ -s "$SF/url" ] && break; sleep 0.1; done
tm_stop "$CS_PID"
cs_srv "${CS_URL##*:}" --stripe-key-file "$SF/stripe.key" --stripe-test --stripe-endpoint "$(cat "$SF/url")" --stripe-ca-cert "$SF/ca.pem"
CST=$(ls "$H/.cca/teams" | grep -E '^[0-9a-f]{32}$'); CSO="$H/.cca/teams/$CST/order.json"
: > open.log; echo 1 > "$SF/pay_after"
out=$(sess '{"team.upgrade":[{"v":"cny"},{"v":"pro:30"}],"team.pay":[null]}' -- /usr/bin/env "${CSE[@]}" cca team upgrade 2>&1); rc=$?; cp "$T/ev.jsonl" "$GF/prompts_team_upgrade.jsonl"
ok "cca team upgrade（App 里）：选一种（能换成人民币标价，也能输激活码），用系统默认的浏览器打开付款页；这边那一页只显示链接，付好了自己换上、收场" '[ $rc -eq 0 ] && [ "$(asks)" = "team.upgrade team.upgrade team.pay" ] && evq "e.get(\"q\") == \"team.upgrade\" and \"○ Free\" in e[\"message\"] and [o[\"value\"] for o in e[\"fields\"][0][\"options\"]][-2:] == [\"usd\", \"code\"] and \"¥\" in e[\"fields\"][0][\"options\"][0][\"label\"]" && evq "e.get(\"q\") == \"team.pay\" and e[\"fields\"][0][\"kind\"] == \"code\"" && grep -q "^OPEN \[https://checkout.stripe.com/c/pay/cs_test_" open.log && grep -q "https://checkout.stripe.com/c/pay/cs_test_" "$T/ev.jsonl" && [ "$(lastres)" = team_activated ] && printf "%s" "$out" | grep -q "激活好了「个人组」：● Pro，独立浏览器 [0-9]*/20" && [ ! -e "$CSO" ]'
rm -f "$SF/pay_after"
out=$(sess '{"team.upgrade":[{"v":"max:30"}]}' --eof-at team.pay -- /usr/bin/env "${CSE[@]}" cca team upgrade 2>&1); rc=$?
for i in $(seq 1 30); do /usr/bin/pgrep -f "team-pay wait $CST" >/dev/null || break; sleep 0.1; done
ok "付款页开着时在 App 里关掉这一页：按取消收场，等着的那个进程跟着停；这一笔还记着" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cancelled\"" && [ -s "$CSO" ] && ! /usr/bin/pgrep -f "team-pay wait $CST" >/dev/null'
echo 0 > "$SF/pay_after"; touch -t "$(date -v-3M +%Y%m%d%H%M.%S)" "$H/.cca/teams/checked"; run "${CSE[@]}" cca ls >/dev/null 2>&1
for i in $(seq 1 100); do [ -e "$CSO" ] || break; sleep 0.1; done
ls_t=$(run "${CSE[@]}" cca team ls 2>&1)
ok "后来付好了：下一次运行 cca 时在后台换上（有一笔在等结果的，两分钟就看一次，不等一个小时）" '[ ! -e "$CSO" ] && printf "%s" "$ls_t" | grep -q "^◆ Max  个人组（"'
run "${CSE[@]}" "${HELPERWRAP:-$HELPER_BIN}" team-pay start "$CST" ultra:30 usd >/dev/null 2>&1
out=$(sess '{}' -- /usr/bin/env "${CSE[@]}" cca team upgrade 2>&1); rc=$?
ok "再来升级时上一笔已经付好了：换上就行，不再问买什么（免得买两次）" '[ $rc -eq 0 ] && [ -z "$(asks)" ] && [ "$(lastres)" = team_activated ] && printf "%s" "$out" | grep -q "上一笔已经付好了" && printf "%s" "$out" | grep -q "激活好了「个人组」：✦ Ultra"'
out=$(run "${CSE[@]}" CCA_TTY="$(ans 1)" cca team upgrade 个人组 --currency cny 2>&1); rc=$?
out2=$(run "${CSE[@]}" CCA_TTY="$(ans 99)" cca team upgrade 2>&1); rc2=$?
ok "cca team upgrade（终端里）：先说现在怎样、怎么收钱，正在用的那一档排在最前面；付款链接单独一行好复制；选「先不买」什么都不动" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「个人组」现在是 ✦ Ultra.*一次付清，到期不会自动扣款" && printf "%s" "$out" | grep -q " 1\. 续 Ultra 30 天  ¥" && printf "%s" "$out" | grep -q "^https://checkout.stripe.com/c/pay/cs_test_[0-9a-zA-Z]*$" && printf "%s" "$out" | grep -q "天数加上了" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "没有改动" && [ ! -e "$CSO" ]'
# 自动同步、一键备份（docs/dev/browser.md「自动同步」「一键备份」）：打开 → 用完 → 在后台存到云端 → 资料没了（换了一台、重装过）的打开就换上。这几条的
# 浏览器是真的进程（假的 open 照 $T/app_real 起它）：cca 等的是它退出。两台设备谁的为准、登录状态不丢、网关出什么事都不挡着打开，在 suite 的 browser_sync
cat > "$T/app_real" <<'SH'
#!/bin/bash
# 开着的浏览器：开着资料目录里的文件，SingletonLock 指着自己；收到 TERM（⌘Q）像真的那样再写一遍资料才走。没人收拾时两分钟后自己走
for a in "$@"; do case "$a" in --user-data-dir=*) d="${a#*=}" ;; esac; done
exec 8<"$d/Local State"
ln -sfn "$(hostname)-$$" "$d/SingletonLock"
trap 'touch "$d/Local State"; rm -f "$d/SingletonLock"; exit 0' TERM
for i in $(seq 1 1200); do [ -d "$CCA_T" ] || break; sleep 0.1; done
SH
chmod 755 "$T/app_real"; rm -f "$T/app-open/$((900000000 + $$))"
CSE+=(CCA_SYNC_PAUSE=0)   # 没存上的马上再试，不隔几十秒
bs_pid() { ours "Contents/MacOS/Chromium .*--user-data-dir=[^ ]*${AD##*/}/chrome( |\$)" | head -n 1; }   # 只要这一份沙箱的：同时在跑的别的回归里也有 alice 的浏览器
bs_rev() { "$TESTBIN" val -f "j=$AD/browser.json" 'j.get("cloud", {}).get("rev", "")' 2>/dev/null; }   # 和云端的哪一份同步过
bs_jar() { run "$T/cca-test" chrome-jar put "$AD/chrome" '[{"name":"sessionKey","value":"'"$1"'","domain":".claude.ai","path":"/","expires":-1,"httpOnly":true,"secure":true}]'; }
bs_login() { run "$T/cca-test" chrome-jar get "$AD/chrome" | "$TESTBIN" val -f d=- '",".join(c["name"] + "=" + c["value"] for c in d)'; }   # 资料里现在的 Cookie
bs_quit() {   # bs_quit 进程号：退出浏览器，等在后台存的那个也走完
	[ -z "$1" ] || kill -TERM "$1" 2>/dev/null
	local i; for i in $(seq 1 150); do kill -0 "$1" 2>/dev/null || [ -n "$(ours "_browser-sync claude alice@example.com|browser-sync store alice@example.com")" ] || return 0; sleep 0.1; done
}
r0=$(bs_rev); run "${CSE[@]}" cca web alice >/dev/null 2>&1 </dev/null; P=$(bs_pid)
run "${CSE[@]}" cca web alice >/dev/null 2>&1 </dev/null; sleep 0.5; n_w=$(/usr/bin/pgrep -f "sh-dock-wait --every 3600 $P " | wc -l | tr -d ' ')
bs_jar sk-SYNC-REGRESS-1; bs_quit "$P"; r1=$(bs_rev); cl_t=$(run "${CSE[@]}" cca browser cloud alice 2>&1)
run "${CSE[@]}" cca _gui state > "$GF/state_browser_sync.json" 2>/dev/null </dev/null
ok "自动同步：cca 打开的浏览器退出以后在后台存到云端（加密了再存；开着时又打开一次，等它退出的还是一个）；_gui state 里说自动同步开着、没有没存的，这台是建 Team 的设备、给它备份（owner）" '[ -n "$P" ] && [ "$n_w" = 1 ] && [ -n "$r1" ] && [ "$r1" != "$r0" ] && printf "%s" "$cl_t" | grep -qF "${r1#*-}" && ! grep -rqaF "sk-SYNC-REGRESS-1" "$CS/data" && jok "(lambda b: b[\"cloud\"] == \"save\" and has(b[\"sync\"], {\"auto\": True, \"pending\": False, \"note\": None}) and b[\"cloud_synced_epoch\"] > 0 and b[\"owner\"] == True)(acct(0, \"alice@example.com\")[\"browser\"])" < "$GF/state_browser_sync.json"'
rm -rf "$AD/chrome" "$AD/browser.json"
out=$(runev "${CSE[@]}" cca web alice 2>&1); rc=$?; P=$(bs_pid); jar=$(bs_login)
ok "资料没了（换了一台、重装过）再打开：先换上云端的那一份，登录状态回来了，说是哪台设备什么时候存的" '[ $rc -eq 0 ] && [ -n "$P" ] && printf "%s" "$out" | grep -q "alice@example.com 的浏览器换上了云端的新一份：.* 上 .* 存的" && [ "$jar" = sessionKey=sk-SYNC-REGRESS-1 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"opened\" and \"先用这台\" not in e[\"message\"]"'
run "$T/cca-test" chrome-jar put "$DD/chrome" '[{"name":"__Secure-next-auth.session-token","value":"dave-REGRESS","domain":".chatgpt.com","path":"/","expires":-1,"httpOnly":true,"secure":true}]'
out=$(runev "${CSE[@]}" cca browser backup --all 2>&1); rc=$?; rv=$(lastres); n_b=$(ls "$AD/browser-backups" | wc -l)
bs_quit "$P"; bs_jar sk-SYNC-REGRESS-2; r1=$(bs_rev)
out2=$(runev "${CSE[@]}" cca browser backup --all 2>&1); rc2=$?
ok "cca browser backup --all：三种工具用过浏览器的都备份，有云端备份的也存上去；开着的先跳过、说一声；result 事件 browser_backup_all" '[ $rc -eq 0 ] && [ "$rv" = browser_backup_all ] && printf "%s" "$out" | grep -q "备份好了 1 个账号的浏览器，2 个在云端也有了；1 个的浏览器开着，退出以后再备份" && printf "%s" "$out" | grep -q "ChatGPT 账号「dave@example.com」：备份好了" && [ $rc2 -eq 0 ] && [ "$(ls "$AD/browser-backups" | wc -l)" -ge "$n_b" ] && printf "%s" "$out2" | grep -q "Claude 账号「alice@example.com」：备份好了（.*），云端也有了" && ! printf "%s" "$out2" | grep -q "开着" && [ "$(bs_rev)" != "$r1" ]'
out=$(runev "${CSE[@]}" cca browser sync off alice 2>&1); rc=$?; rv=$(lastres); evq "e[\"ev\"] == \"result\" and e[\"tool\"] == \"claude\" and e[\"key\"] == \"alice@example.com\"" && rv="$rv alice"
bs_jar sk-SYNC-REGRESS-3; r1=$(bs_rev); run "${CSE[@]}" cca _team-sync >/dev/null 2>&1 </dev/null; r2=$(bs_rev)
ls_b=$(run "${CSE[@]}" cca browser list 2>&1); out2=$(runev "${CSE[@]}" cca browser sync on --all 2>&1); rc2=$?; rv2=$(lastres)
run "${CSE[@]}" cca _team-sync >/dev/null 2>&1 </dev/null; r3=$(bs_rev)
ok "cca browser sync off 账号：这个账号用过了也不存；on --all 一起打开，没赶上存的在后台同步 Team 时补上；result 事件 browser_sync" '[ $rc -eq 0 ] && [ "$rv" = "browser_sync alice" ] && printf "%s" "$out" | grep -q "在这台 Mac 上不自动同步：要存、要取回时自己来（cca browser push / pull）" && [ "$r2" = "$r1" ] && [ $rc2 -eq 0 ] && [ "$rv2" = browser_sync ] && printf "%s" "$out2" | grep -q "[1-9][0-9]* 个账号的浏览器和云端自动同步" && [ "$r3" != "$r1" ]'
ok "cca browser list：每个账号的浏览器是什么样的电脑（机型、芯片、macOS 的版本）、自动同步开没开、上次备份，按工具分开列" 'printf "%s" "$ls_b" | grep -q "^  alice@example.com  [i]*Mac.* · Apple [AM][0-9].* · macOS [0-9][0-9.]*$" && printf "%s" "$ls_b" | grep -q "^    自动同步关着；.* 和云端同步过；这台 Mac 上 .* 备份过$" && printf "%s" "$ls_b" | grep -A2 "^ChatGPT$" | grep -q "^  dave@example.com  [i]*Mac.* · macOS [0-9][0-9.]*$" && printf "%s" "$ls_b" | grep -q "^    自动同步开着；这台 Mac 上还没和云端同步过；这台 Mac 上没有备份$"'
bs_jar sk-SYNC-REGRESS-5; r1=$(bs_rev); out=$(runev "${CSE[@]}" cca browser sync now --all 2>&1); rc=$?; rv=$(lastres)
ok "cca browser sync now --all（「全部同步」）：存得了云端、开着自动同步的现在就和云端同步一遍，用过的存上去，没用过的另外说；result 事件 browser_sync_now" '[ $rc -eq 0 ] && [ "$rv" = browser_sync_now ] && printf "%s" "$out" | grep -q "[1-9][0-9]* 个账号的浏览器和云端同步好了；[1-9][0-9]* 个还没在这台 Mac 上用过，没有要存的$" && [ "$(bs_rev)" != "$r1" ]'
bs_one() { runev "${CSE[@]}" cca browser sync now "$1" > "$T/bs.out" 2>&1 && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"browser_sync_now\" and e[\"tool\"] == \"claude\" and e[\"key\"] == \"$1\" and \"$2\" in e[\"message\"]" && ! grep -q "个账号" "$T/bs.out"; }   # 只同步这一个，结果里说的是这一句
bs_jar sk-SYNC-REGRESS-6; bs_one alice@example.com "alice@example.com：存到云端了（1 条 Cookie，"; rc=$?
bs_one alice@example.com "alice@example.com：云端已经是最新的"; rc2=$?
bs_one erin@example.com "erin@example.com：这台 Mac 上还没用过它的浏览器，没有要存的"; rc3=$?
rm -rf "$AD/chrome" "$AD/browser.json"; bs_one alice@example.com "alice@example.com 的浏览器换上了云端的新一份："; rc4=$?; out=$(cat "$T/bs.out")
ok "cca browser sync now 账号（账号页的「立即同步」）：只同步这一个，说它做成了什么——存上去了、已经是最新的、还没用过（不说成已经是最新的）、换上了云端的新一份；result 事件带着账号" '[ "$rc$rc2$rc3$rc4" = 0000 ] && [ "$(bs_login)" = sessionKey=sk-SYNC-REGRESS-6 ]'
rm -rf "$AD/chrome" "$AD/browser.json"; out=$(run "${CSE[@]}" cca _browser-sync fetch 2>&1 </dev/null); rc=$?; jar=$(bs_login)
rm -rf "$AD/chrome" "$AD/browser.json"; run "${CSE[@]}" cca _team-sync >/dev/null 2>&1 </dev/null; jar2=$(bs_login)
ok "还没在这台 Mac 上用过的账号，浏览器的资料一开始就用云端的：后台先取下来（_browser-sync fetch，Team 刚给了账号时起的；每小时的 _team-sync 也取），什么都不说" '[ $rc -eq 0 ] && [ -z "$out" ] && [ "$jar" = sessionKey=sk-SYNC-REGRESS-6 ] && [ "$jar2" = "$jar" ]'
rm -rf "$AD/chrome" "$AD/browser.json"; run "${CSE[@]}" cca _browser-sync fetch >/dev/null 2>&1 </dev/null & fe=$!
out=$(run "${CSE[@]}" cca web alice 2>&1 </dev/null); rc=$?; P=$(bs_pid); wait "$fe"; jar=$(bs_login); bs_quit "$P"
ok "后台正在取的时候就打开它：不管谁先谁后，打开的都是登录着的" '[ $rc -eq 0 ] && [ -n "$P" ] && [ "$jar" = sessionKey=sk-SYNC-REGRESS-6 ]'
rm -f "$T/bl.held"; ( exec 9>"$AD/browser-launch.lock"; "$HELPER_BIN" sh-flock 9 && : > "$T/bl.held"; sleep 2; rm -f "$T/bl.held" ) & fe=$!
for i in $(seq 1 100); do [ ! -e "$T/bl.held" ] || break; sleep 0.05; done; n_h=$(ls "$T/bl.held" 2>/dev/null)
out=$(run "${CSE[@]}" cca web alice 2>&1 </dev/null); rc=$?; P=$(bs_pid); wait "$fe"; bs_quit "$P"
ok "别处正拿着这个账号的启动锁（后台正把云端的资料放进去、另一条命令正在打开它）：等它几秒再打开，不是马上说正在启动" '[ -n "$n_h" ] && [ $rc -eq 0 ] && [ -n "$P" ] && ! printf "%s" "$out" | grep -q "正在启动"'
out=$(run "${CSE[@]}" cca browser backup alice 2>&1); rc=$?; out2=$(run "${CSE[@]}" cca browser cloud erin@example.com 2>&1); rc2=$?
ok "有云端的账号在本机备份：说这一份只在这台 Mac 上、怎么和云端同步；云端还没有的说怎么才会有（不叫人去运行 push：建 Team 的设备才能用它）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "这一份只在这台 Mac 上。现在就和云端同步：cca browser sync now alice@example.com" && [ $rc2 -eq 0 ] && printf "%s" "$out2" | grep -q "还没有存过：.*退出它的浏览器，就会自动存上去.*cca browser sync now erin@example.com" && ! printf "%s" "$out2" | grep -q push'
UNS="$H/.cca/teams/$CST/unsettled"; ago() { touch -t "$(date -v"-$1M" +%Y%m%d%H%M.%S)" "$H/.cca/teams/checked"; }
ago 3; run "${CSE[@]}" cca ls >/dev/null 2>&1; n_o=$(find "$H/.cca/teams/checked" -mmin +2 | wc -l | tr -d ' '); : > "$UNS"
ago 1; run "${CSE[@]}" cca ls >/dev/null 2>&1; [ ! -e "$UNS" ] || n_o="$n_o 1"
ago 3; run "${CSE[@]}" cca ls >/dev/null 2>&1; for i in $(seq 1 100); do [ -e "$UNS" ] || break; sleep 0.1; done
ok "往云端存、取的时候自己和 Team 同步过（unsettled）：下一次运行 cca 时在后台把账号表、路由器照新的配置改好，两分钟就做，不等一个小时；没有这样的照旧一个小时" '[ "$n_o" = "1 1" ] && [ ! -e "$UNS" ]'
ok "授权网关发给 Stripe 的请求都照它的文档写" '[ ! -e "$SF/complaints" ]'
tm_stop "$SF_PID" "$CS_PID"
bs_jar sk-SYNC-REGRESS-4; out=$(runev "${CSE[@]}" cca browser backup --all 2>&1); rc=$?; bad=$(evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"browser_backup_part\" and \"没备份成的：alice@example.com：\" in e[\"message\"]" && echo 1)
runev "${CSE[@]}" cca browser sync now alice >/dev/null 2>&1; rc3=$?; bad2=$(evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"browser_sync_part\" and e[\"message\"].startswith(\"没同步成。alice@example.com：\")" && echo 1)
mkdir -p "$T/webtmp"; out2=$(runev "${CSE[@]}" TMPDIR="$T/webtmp" cca web alice 2>&1); rc2=$?; P=$(bs_pid)
w_n=$(evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"opened\" and \"没问到云端有没有新的一份\" in e[\"message\"] and \"先用这台 Mac 上的\" in e[\"message\"]" && echo 1); bs_quit "$P"
ok "授权网关连不上：一键备份照样在本机都备份，最后说哪个账号没存到云端、为什么（browser_backup_part，退出码不是 0）；浏览器照常打开" '[ $rc -ne 0 ] && [ "$bad" = 1 ] && printf "%s" "$out" | grep -q "备份好了 2 个账号的浏览器，1 个在云端也有了。没备份成的：alice@example.com：" && [ $rc2 -eq 0 ] && [ -n "$P" ]'
ok "授权网关连不上时打开的：终端里和给 App 的结果里都说没问到云端有没有新的一份、用的是这台 Mac 上的，不留临时文件；「立即同步」没同步成的说为什么（browser_sync_part）" '[ "$w_n" = 1 ] && printf "%s" "$out2" | grep -q "没问到云端有没有新的一份.*先用这台 Mac 上的" && ! ls "$T/webtmp" | grep -q "^cca-web" && [ $rc3 -ne 0 ] && [ "$bad2" = 1 ]'
# 还没在这台 Mac 上登录过、又没取到云端的：打开就是没登录的，先停一次（App 只看最后一条 fail：要是这一条，不是笼统的一句）；再来一次照样打开
lastfail() { "$TESTBIN" val -s "a1=$T/ev.jsonl" '([e["code"] + " " + e["message"] for e in map(json.loads, open(a1)) if e.get("ev") == "fail"] or [""])[-1]'; }
rm -rf "$AD/chrome" "$AD/browser.json"; runev "${CSE[@]}" cca web alice >/dev/null 2>&1; rc=$?; P=$(bs_pid); bad=$(lastfail)
out2=$(runev "${CSE[@]}" cca web alice 2>&1); rc2=$?; P2=$(bs_pid); w_n=$(evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"opened\" and \"打开是没登录的\" in e[\"message\"]" && echo 1); bs_quit "$P2"
ok "没登录过它的 Mac 上没取到云端的资料：第一次先不打开，说清楚为什么、再试一次会怎样（fail 是 browser_cloud）；第二次照样打开，结果里说打开是没登录的" '[ $rc -ne 0 ] && [ -z "$P" ] && case "$bad" in "browser_cloud 没问到云端有没有它的备份（"*"alice@example.com 在这台 Mac 上还没登录过，先没有打开"*"再试一次会重新取"*) true ;; *) false ;; esac && [ $rc2 -eq 0 ] && [ -n "$P2" ] && [ "$w_n" = 1 ]'
rm -rf "$AD/chrome" "$AD/browser.json"; : > open.log; : > claude.log
out=$(run "${CSE[@]}" CCA_TTY="$(ans)" cca login alice 2>&1); rc=$?; op_n=$(grep -c "^OPEN" open.log); lo_n=$(grep -c "^LOGOUT\|^LOGIN" claude.log)
out2=$(run "${CSE[@]}" CCA_TTY="$(ans)" cca login alice 2>&1); rc2=$?
ok "登录以前也一样：先停在退出现在的登录以前（原来的登录还在），再登录一次照样往下走" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "先没有打开" && printf "%s" "$out" | grep -q "原来的登录还在，没有退出" && [ "$op_n $lo_n" = "0 0" ] && [ $rc2 -eq 0 ] && printf "%s" "$out2" | grep -q "打开是没登录的" && printf "%s" "$out2" | grep -q "已重新登录" && grep -q "^LOGIN alice@example.com" claude.log'
bs_quit "$(bs_pid)"; rm -rf "$AD/chrome" "$AD/browser.json"; : > open.log
out=$(printf '%s\n' "https://claude.ai/magic-link#tok-anyway" | run "${CSE[@]}" cca _mail-open alice@example.com 2>&1); rc=$?; P=$(bs_pid); bs_quit "$P"
rm -rf "$AD/chrome" "$AD/browser.json"
out2=$(run "${CSE[@]}" CCA_ACCOUNT=alice@example.com cca _browser "https://claude.ai/oauth/authorize?response_type=code&code_challenge=x&state=anyway&redirect_uri=http%3A%2F%2Flocalhost%3A54545%2Fcallback" 2>&1 </dev/null); rc2=$?; P2=$(bs_pid)
ok "正登录着、等不得的不停：登录邮件里的链接、登录命令打开的登录页，没取到云端的那一份也照样打开，说为什么" '[ "$rc $rc2" = "0 0" ] && [ -n "$P" ] && [ -n "$P2" ] && grep -q "magic-link#tok-anyway" open.log && grep -q "state=anyway" open.log && for x in "$out" "$out2"; do printf "%s" "$x" | grep -q "没问到云端有没有它的备份（.*打开是没登录的" && ! printf "%s" "$x" | grep -q "先没有打开" || exit 1; done'
bs_quit "$P2"; rm -f "$T/app_real"
cp "$T/tbl.bak" "$H/.cca/accounts.json"; cp "$T/cfg.bak" "$H/.cca/config.json"; rm -rf "$H/.cca/teams"; run CCA_YES=1 cca router sync -y >/dev/null 2>&1 </dev/null
rm -rf "$H/.cca/kernels" "$H/.cca/teams" "$CS" "$SF"
fi
if sect 10h.app after 3 with swift 3e 10f.use 10f2.app 10f2.note 10f3 10f3.lim 10f3.skip 10f3.codex 10f4 10g 10g.state 10g.ev 10g.team 10g.sess 10g.cost 10h 10h.form 10h.web; then
# 10h.app. 上面各节存在 $GF 里的 cca 的真实输出交给 App 的契约测试解码；App 真正的答案管道、伪终端对真的 cca 各走一遍
if picked all; then   # 全量时各节该存的都要在：少一份（改了名、没走到那一步），契约测试就少查一份，不会说
	gfm=$(grep -oE '\$GF/[a-z0-9_]+\.jsonl?' "$D/regress.sh" | sed 's/.*\///' | sort -u | while IFS= read -r f; do [ -s "$GF/$f" ] || printf ' %s' "$f"; done)
	ok "各节存下的 cca 的真实输出一份不少${gfm:+：没有${gfm}}" '[ -z "$gfm" ]'
fi
if command -v swiftc >/dev/null 2>&1 && [ -f "$D/../macos/test.sh" ]; then
	ok "App 的契约测试：Swift 模型解码上面几节存下的 cca 的真实输出（macos/test.sh）" 'bash "$D/../macos/test.sh" "$GF" > "$T/contract.log" 2>&1'
	S3=sk-GUI-PROMPT-SENTINEL3-1357924680
	printf '%s' '{"api.basic":[{"alias":"gui3","url":"https://api.example.com/anthropic","key":"'$S3'","model":""}],"api.node":[{"v":"1"}],"rm.confirm":[{"v":"y"}]}' > "$T/sess.answers"
	: > env.log; : > security.log
	out=$(run "$D/../macos/build/contract-tests" --session-smoke "$H/.local/bin/cca" "$T/sess.answers" add api 2>&1 </dev/null); rc=$?
	KC3=$(echo "$T"/keychain/cca-api-gui3-*)
	ok "提问会话：App 真正的答案管道（ProcessTransport）对真的 cca：添加第三方 API 账号，key 进了钥匙串，不进命令行" '[ $rc -eq 0 ] && [ "$(cat "$KC3/api.example.com")" = "$S3" ] && ! grep -qF "$S3" env.log security.log && ! printf "%s" "$out" | grep -qF "$S3"'
	run "$D/../macos/build/contract-tests" --session-smoke "$H/.local/bin/cca" "$T/sess.answers" rm gui3 >/dev/null 2>&1 </dev/null
	ok "提问会话：真的答案管道：删除账号" 'tblok "\"gui3\" not in t"'
	# 界面里的终端（PROTOCOL 9.3）：App 真正的伪终端（ProcessTransport.startTerminal）对真的 cca remote attach。会话是直接起在宿主里的
	# 一个小脚本（先说一句、之后收到一行回一行），启动它的终端是 script 开的。rt.end 出现了脚本自己退出、会话结束（不能指望 script
	# 读到头时送的 ^D：宿主把这个终端设成了原始模式，script 只在行模式下送）
	rm -rf "$H/.cca/remote" "$T"/rt.*   # 会话目录先清空：下面取到的一定是这一个会话
	{ for i in $(seq 1 600); do [ -f "$T/rt.end" ] && break; sleep 0.1; done; } |
		script -q "$T/rt.log" env -i LANG=en_US.UTF-8 HOME="$H" CCA_T="$T" CCA_LOCALTIME="$T/localtime" CCA_HELPER="$HELPERWRAP" PATH="/usr/bin:/bin" TERM=dumb "$HELPER_BIN" remote-host claude alice@example.com alice@example.com -- \
		/bin/bash -c 'trap "echo size:\$(stty size)" WINCH; echo SMOKE-READY; while [ ! -e "$CCA_T/rt.end" ]; do IFS= read -r -t 1 l && echo "got:$l"; done; exit 0' >/dev/null 2>&1 &
	rt_bg=$!
	rt_id=""; for i in $(seq 1 150); do rt_id=$(run cca remote list --json 2>/dev/null </dev/null | "$TESTBIN" val -f d=- 's=d["sessions"]; s[0]["id"] if s else ""' 2>/dev/null); [ -n "$rt_id" ] && break; sleep 0.1; done
	run "$D/../macos/build/contract-tests" --terminal-smoke "$H/.local/bin/cca" "$rt_id" "$T/rt.stop" SMOKE-READY ping-from-app got:ping-from-app "size:30 100" filled-from-app got:filled-from-app > "$T/rt.out" 2>&1 </dev/null & rt_sm=$!
	for i in $(seq 1 200); do run cca remote list --json 2>/dev/null </dev/null | jok 'd["sessions"][0]["viewers"] == 1' && break; kill -0 "$rt_sm" 2>/dev/null || break; sleep 0.1; done
	ok "界面里的终端：App 的伪终端上运行 cca remote attach，接上了：会话多了一处接入（启动它的终端也还在）" 'run cca remote list --json 2>/dev/null </dev/null | jok "len(d[\"sessions\"]) == 1 and d[\"sessions\"][0][\"id\"] == \"$rt_id\" and d[\"sessions\"][0][\"viewers\"] == 1 and d[\"sessions\"][0][\"local_terminal\"] is True"'
	touch "$T/rt.stop"; wait "$rt_sm"; rc=$?
	# 冒烟程序退出码 0：先看到了接入之前的输出（SMOKE-READY），App 里敲的那一行会话收到并回了（got:…，只有会话里的脚本会这样回），
	# 像全屏时那样叫会话照 App 的终端排以后会话变成 30 行 100 列（脚本收到 SIGWINCH 说 size:…；启动它的终端是 script 开的，大小是 0，
	# 不叫的话宿主不改大小），再敲的一行原样回了（那一句没送给会话），断开后接入端退出码 0
	ok "界面里的终端：先看到之前的输出，App 里敲的字会话收到、回的字 App 看得到；全屏时会话照 App 的终端排（那一句不送给会话）；App 断开（给进程组发 SIGTERM）：接入端退出码 0，会话照常运行，没有人接着了" '[ $rc -eq 0 ] && grep -q "^exit=0 bytes=[1-9]" "$T/rt.out" && run cca remote list --json 2>/dev/null </dev/null | jok "len(d[\"sessions\"]) == 1 and d[\"sessions\"][0][\"viewers\"] == 0"'
	touch "$T/rt.end"
	for i in $(seq 1 100); do kill -0 "$rt_bg" 2>/dev/null || break; sleep 0.1; done
	kill "$rt_bg" 2>/dev/null; wait "$rt_bg" 2>/dev/null   # 10 秒还没走的不等了（下面那条会挂，后面的章节照常）
	ok "会话结束：列表里没有了" 'run cca remote list --json 2>/dev/null </dev/null | jok "d[\"sessions\"] == []"'
	rm -rf "$H/.cca/remote" "$T"/rt.*
else
	echo "SKIP  App 的契约测试（没有 swiftc 或 macos/test.sh）"
fi

fi
if sect 11 after 3; then
# 11. 文字和编码
out=$(run cca router sync 2>&1); m=$(run CCA_TTY="$(ans q)" cca 2>&1)
ok "UTF-8 下中文提示完整" 'printf "%s" "$out" | grep -q "正在同步账号到路由器 192.0.2.10" && printf "%s" "$m" | grep -q "继续使用 alice@example.com" && printf "%s%s" "$out" "$m" | "$TESTBIN" utf8'
lint_dollar() {   # $变量 紧跟非 ASCII 字符：macOS 的 bash 3.2 在 UTF-8 下会把多字节字符的首字节吞进变量名，要写 ${变量}。
	# 查哪些文件（发出去的 bash、App 里拼出来的 bash、Claude Code 的 hook）见 tests/lint_dollar.sh：.claude/hooks/quick-lint.sh 也用这一份名单
	bash "$D/lint_dollar.sh" "$TESTBIN" "$D/.." "$CCA"
}
ld=$(lint_dollar)
ok "lint：lint_dollar 列的脚本、App 里拼的 bash 都没有 \$变量 紧跟非 ASCII 字符${ld#ok}" '[ "$ld" = ok ]'
# 给 Claude 看的规矩（CLAUDE.md、.claude/rules/*.md）有大小上限：超了就把只跟某一块有关的挪进 .claude/rules/ 或者 docs/dev/（见 tests/claude_md_size.sh）
lcm=$(bash "$D/claude_md_size.sh" "$D/..")
ok "lint：CLAUDE.md、.claude/rules/*.md 都没有超过各自的大小上限${lcm#ok}" '[ "$lcm" = ok ]'
# 仓库里不再有 Python 的程序（辅助程序、服务端、测试、小工具都是 Rust）：.py 这类文件、python 的 shebang 都算（见 tests/tool/lint.rs）
lpy=$("$TESTBIN" lint nopython "$D/..")
ok "lint：仓库里没有 Python 的程序（.py 文件、第一行是 python 的脚本）${lpy#ok}" '[ "$lpy" = ok ]'
lint_helper_env() {   # 回归里自己拼环境运行 cca 的地方（不经 run 的那几处）都要带着 CCA_HELPER="$HELPERWRAP"：不带的话那一处用的是
	# 仓库里 cli/target/release 下的那一份，release.sh 跑回归时（CCA_HELPER 指着要发布的那一份）它可能是以前编的、甚至没有
	local bad
	bad=$(grep -n 'env -i ' "$D/regress.sh" | grep -v 'CCA_HELPER=' | cut -d: -f1 | tr '\n' ' ')
	[ -z "$bad" ] && echo ok || echo "：第 ${bad}行"
}
lh=$(lint_helper_env)
ok "lint：回归里自己拼环境运行 cca 的地方都带着 CCA_HELPER（release.sh 跑回归时，整套用的才都是要发布的那一份辅助程序）${lh#ok}" '[ "$lh" = ok ]'
lint_prompts() {   # 提问只能经基元：别的地方直接读 fd 3，图形界面就收不到这个问题；每个题号都要写进 PROTOCOL 的映射表
	"$TESTBIN" lint prompts "$CCA" "$D/../macos/PROTOCOL.md"   # 能读 fd 3 的函数、题号的两种写法见 tests/tool/lint.rs
}
lp=$(lint_prompts)
ok "lint：提问只经基元（别处不读 fd 3），每个题号都在 PROTOCOL 的映射表里${lp#ok}" '[ "$lp" = ok ]'
lint_ifaces() {   # 虚拟网卡的名单：bash 的 VIRTUAL_IFACE_RE（at_home）和辅助程序的（内置代理的出站绑定，cli/src/cmd/corenet/bind.rs）是同一份
	"$TESTBIN" lint ifaces "$CCA" "$D/../cli/src/cmd/corenet/bind.rs"   # 辅助程序那边等号后面可以折行（rustfmt 排的：这一行超过行宽）
}
lv=$(lint_ifaces)
ok "虚拟网卡的名单：bash 的 VIRTUAL_IFACE_RE 和辅助程序的一样${lv#ok}" '[ "$lv" = ok ]'
lse=$("$TESTBIN" lint sects "$D/regress.sh")
ok "lint：回归各节用到的函数、变量，它自己、它接着的那几节或者开头那一段里都有定义（没有的话，取反的断言会悄悄通过）${lse#ok}" '[ "$lse" = ok ]'
out=$(run cca router status 2>&1)
ok "router status：列出槽位、端口和选中节点" 'printf "%s" "$out" | grep -q "槽位 CCA-1 :7901 监听中 → US-A" && printf "%s" "$out" | grep -q "槽位 CCA-2 :7902 监听中 → REJECT"'

fi
if sect 11a2 after 3; then
# 11a2. 多设备共用一个路由器（owners 认所有权；只在 macOS 上）：现在路由器上只有 alice@槽位 1（owner = 这台）
cp "$R/etc/cca/accounts.yaml" "$T/md_acc.bak"; cp "$R/etc/cca/owners" "$T/md_own.bak"
cp "$H/.cca/config.json" "$T/md_cfg.bak"; cp "$H/.cca/accounts.json" "$T/md_tbl.bak"
cp "$R/etc/dropbear/authorized_keys" "$T/md_keys.bak" 2>/dev/null
deva=$(cfgv 'c.get("device_id")')
# 直接写路由器的 accounts.yaml + owners，扮演"另一台设备"占了槽位 2（owner bbbb…，节点 US-B）
"$TESTBIN" edit --unicode acc="$R/etc/cca/accounts.yaml" 'acc["slots"] = max(acc.get("slots", 0), 8)
acc["accounts"] = [a for a in acc["accounts"] if a["slot"] != 2] + [{"slot": 2, "name": "carol-dev2", "node": "US-B"}]
acc["nodes"] = list({n: None for n in acc["nodes"] + ["US-B"]})' &&
"$TESTBIN" edit own="$R/etc/cca/owners" 'own["2"] = "bbbb1111bbbb1111"'
edit_table 'j["bob@example.com"] = "US-C"'
out=$(run CCA_YES=1 cca router sync -y 2>&1)
ok "多设备共用：同步保留别的设备的账号（carol@2），自己的 bob 排到空槽位 3，不互相覆盖" '[ "$(sel CCA-2)" = US-B ] && [ "$(sel CCA-3)" = US-C ] && grep -q "carol-dev2" "$R/etc/cca/accounts.yaml" && "$TESTBIN" check -f "o=$R/etc/cca/owners" -s "a2=$deva" "o.get(\"2\")==\"bbbb1111bbbb1111\" and o.get(\"3\")==a2"'
# 卸载按 owner：路由器还有别的设备（carol）→ 只撤这台（alice、bob），保留 carol，/etc/cca 不整体删
out=$(run CCA_YES=1 CCA_TTY="$(ans y)" cca router uninstall 2>&1)
ok "多设备共用：卸载时路由器还有别的设备，只撤这台的账号、保留别的设备的（carol），不整体拆除" 'grep -q "carol-dev2" "$R/etc/cca/accounts.yaml" && ! grep -q "alice-example-com" "$R/etc/cca/accounts.yaml" && ! grep -q "bob-example-com" "$R/etc/cca/accounts.yaml" && [ -e "$R/etc/cca" ] && printf "%s" "$out" | grep -q "还有别的设备在用"'
# 还原路由器和账号表，后面的用例照旧
cp "$T/md_acc.bak" "$R/etc/cca/accounts.yaml"; cp "$T/md_own.bak" "$R/etc/cca/owners"
cp "$T/md_cfg.bak" "$H/.cca/config.json"; cp "$T/md_tbl.bak" "$H/.cca/accounts.json"
[ -f "$T/md_keys.bak" ] && cp "$T/md_keys.bak" "$R/etc/dropbear/authorized_keys"
run CCA_YES=1 cca router sync -y >/dev/null 2>&1

fi
if sect 11b after 10f.end; then
# 11b. 自动更新：假的 GitHub Releases + 测试用发布密钥
G="$T/gh"; mkdir -p "$G"
ssh-keygen -q -t ed25519 -N '' -C test-release -f "$T/relkey"; ssh-keygen -q -t ed25519 -N '' -f "$T/evilkey"
TESTPUB=$(cut -d' ' -f1,2 "$T/relkey.pub")
mkver() {   # mkver 版本 输出文件 [路由器脚本标记]：换成测试密钥、改版本号，可在路由器脚本里加个标记
	# 内置代理的内核换成假的 mihomo（setup.sh 打包、算好的校验值）。像发布的那样接着辅助程序（只接这台机器的那一份；$T/cca.packed
	# 是仓库里的 cca 接好的：第一次用时做一份，之后只在它上面改这几行）。
	# MKVER_LINUX=1 mkver …：另外接上 Linux 的那两份，都拿这台机器的辅助程序冒充（11b3d：cca team deploy、cca team hosted 传到服务器上
	# 的服务端程序就是发布的 cca 接着的这两份，假服务器是这台 Mac）；单做一份 $T/cca.packed-linux，平时那一份不变
	local packed="$T/cca.packed"
	if [ -n "${MKVER_LINUX:-}" ]; then
		packed="$T/cca.packed-linux"
		{ [ "$packed" -nt "$CCA" ] && [ "$packed" -nt "$HELPER_BIN" ]; } || run "$HELPER_BIN" pack "$CCA" "$packed" --only "$HOST_TARGET=$HELPER_BIN" "x86_64-unknown-linux-musl=$HELPER_BIN" "aarch64-unknown-linux-musl=$HELPER_BIN" >/dev/null || return 1
	else
		{ [ "$packed" -nt "$CCA" ] && [ "$packed" -nt "$HELPER_BIN" ]; } || run "$HELPER_BIN" pack "$CCA" "$packed" --only "$HOST_TARGET=$HELPER_BIN" >/dev/null || return 1
	fi
	sed -e "s|^VERSION=\".*\"$|VERSION=\"$1\"|" -e "s|^RELEASE_KEY=\".*\"$|RELEASE_KEY=\"$TESTPUB test-release\"|" \
		-e "s|^CORE_SHA256_ARM64=\".*\"$|CORE_SHA256_ARM64=\"$(cat "$T/mihomo/sha256")\"|" -e "s|^CORE_SHA256_AMD64=\".*\"$|CORE_SHA256_AMD64=\"$(cat "$T/mihomo/sha256")\"|" "$packed" > "$2"
	[ -n "${3:-}" ] && sed -i '' "s|^# cca-router：|# cca-router（$3）：|" "$2"
	chmod 755 "$2"
}
publish() {   # publish 版本 [路由器脚本标记] [签名密钥]；测试版（-beta.N）像 GitHub 的 pre-release，不成为 latest
	mkdir -p "$G/v$1"; mkver "$1" "$G/v$1/cca" "${2:-}"; rm -f "$G/v$1/cca.sig"
	ssh-keygen -Y sign -q -n cca-release -f "${3:-$T/relkey}" "$G/v$1/cca" 2>/dev/null
	case "$1" in *-beta.*) ;; *) echo "$1" > "$G/latest" ;; esac
}
wait_next() { local i; for i in $(seq 1 50); do [ -f "$H/.cca/update/cca.next" ] && [ ! -d "$H/.cca/update/lock" ] && return 0; sleep 0.2; done; return 1; }
wait_log() { local i; for i in $(seq 1 50); do grep -q "$1" "$H/.cca/update/log" 2>/dev/null && [ ! -d "$H/.cca/update/lock" ] && return 0; sleep 0.2; done; return 1; }   # 后台检查不下载时：等它在日志里写下原因（不用等满 wait_next 的 10 秒）
ver() { run cca version; }
CD="$T/core"; CN="$H/.cca/core"   # 假的 mihomo 的状态、内置代理的目录（11b4 起的几节用）
csel() { cat "$CD/sel/$1" 2>/dev/null || echo -; }   # 内置代理的这个槽位选着哪个节点
core_stop() { [ -f "$CD/up" ] && kill "$(cat "$CD/pid")" 2>/dev/null; local i; for i in $(seq 1 30); do [ -f "$CD/up" ] || return 0; sleep 0.1; done; }
fi
if sect 11b.up after 11b; then
if [ -e "$(dirname "$CCA")/.git" ]; then
	out=$(run bash "$CCA" update 2>&1)
	ok "开发模式（git 仓库里的 cca）：不自动更新" 'printf "%s" "$out" | grep -q "开发模式" && [ ! -e "$G/latest" ] && ! grep -q "GH " gh.log 2>/dev/null'
fi
# 换代的那一次更新：还内嵌着 Python 的旧版本（cli/PORTED_FROM 记的那个主干提交的 cca）用它自己的更新流程装上接着辅助程序的
# 新版本——下载、验签（旧版本要求新文件 bash -n 通过、有 VERSION 那一行）、换上；新版本第一次运行自己解出辅助程序。在另一个 HOME 里
# 做（不动下面用的更新状态）。旧版本的 cca 从 git 里取（CCA_OLD_CCA=文件 可以另指一份）；取不到（不在 git 仓库里）就跳过。
# 等没有还内嵌 Python 的版本在用了，这个用例就可以删掉。回归里只有这一处还要 python3（旧版本自己要它；别处调了 Python 最后有一条
# 用例说）：这台机器上没有就跳过
OLDCCA="$T/old-cca"
if [ -n "${CCA_OLD_CCA:-}" ]; then cp "$CCA_OLD_CCA" "$OLDCCA"
else git -C "$D/.." show "$(cut -d' ' -f1 "$D/../cli/PORTED_FROM" 2>/dev/null):cca" > "$OLDCCA" 2>/dev/null || rm -f "$OLDCCA"; fi
if [ -s "$OLDCCA" ] && grep -q "^PY_SRC=" "$OLDCCA" && run CCA_PY_REAL=1 python3 -c pass >/dev/null 2>&1; then
	OH="$T/oldhome"; mkdir -p "$OH/.cca/bin" "$G/v9.9.1"
	oldv=$(sed -n 's/^VERSION="\(.*\)"$/\1/p' "$OLDCCA")
	sed "s|^RELEASE_KEY=\".*\"$|RELEASE_KEY=\"$TESTPUB test-release\"|" "$OLDCCA" > "$OH/.cca/bin/cca"; chmod 755 "$OH/.cca/bin/cca"
	mkver 9.9.1 "$G/v9.9.1/cca"; ssh-keygen -Y sign -q -n cca-release -f "$T/relkey" "$G/v9.9.1/cca" 2>/dev/null
	ro() { run HOME="$OH" CCA_HELPER= CCA_PY_REAL=1 "$@"; }   # 旧版本用 PATH 里的 python3（CCA_PY_REAL：沙箱里那个记账的假 python3 交给真的）；新版本自己解辅助程序（不指定）
	v0=$(ro "$OH/.cca/bin/cca" version 2>&1)
	out=$(ro "$OH/.cca/bin/cca" update 9.9.1 2>&1); rc=$?
	out2=$(ro "$OH/.cca/bin/cca" _gui hello 2>/dev/null)
	ok "换代的更新：内嵌 Python 的旧版本（${oldv}）自己更新到接着辅助程序的新版本，新版本第一次运行解出辅助程序、照常工作，旧版本留作回退" '[ "$v0" = "$oldv" ] && [ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已更新到 9.9.1（原来是 ${oldv}）" && [ "$(ro "$OH/.cca/bin/cca" version)" = 9.9.1 ] && grep -q "^HELPER_SUMS=\"$HOST_TARGET=" "$OH/.cca/bin/cca" && ! grep -q "^PY_SRC=" "$OH/.cca/bin/cca" && printf "%s" "$out2" | jok "d[\"kind\"] == \"hello\" and d[\"cca_version\"] == \"9.9.1\" and d[\"dev_mode\"] is False" && grep -q "^PY_SRC=" "$OH/.cca/update/cca.prev"'
	out=$(ro "$OH/.cca/bin/cca" update --rollback 2>&1)
	ok "换代的更新：退得回去（cca update --rollback 换回内嵌 Python 的那一版）" '[ "$(ro "$OH/.cca/bin/cca" version)" = "$oldv" ] && printf "%s" "$out" | grep -q "已退回 ${oldv}"'
	rm -rf "$OH" "$G/v9.9.1"
else
	echo "SKIP  换代的更新（取不到内嵌 Python 的旧版本：不在 git 仓库里，CCA_OLD_CCA=文件 可以指一份；或者这台机器上没有 python3，旧版本要它）"
fi
rm -f "$OLDCCA"
mkdir -p "$T/dl"; mkver 2.0.0 "$T/dl/cca"
run CCA_TTY="$(ans)" bash "$T/dl/cca" install >/dev/null 2>&1
ok "发布版安装：复制到 ~/.cca/bin/cca 并链接，open-url 也指向它" '[ "$(readlink "$H/.local/bin/cca")" = "$H/.cca/bin/cca" ] && grep -q "$H/.cca/bin/cca _browser" "$H/.cca/bin/open-url" && [ "$(ver)" = 2.0.0 ]'
publish 9.9.9
out=$(run cca update --check 2>&1)
ok "update --check：发现新版本但不安装" 'printf "%s" "$out" | grep -q "有新版本 9.9.9（当前 2.0.0）" && [ "$(ver)" = 2.0.0 ]'
out=$(run cca update 2>&1)
ok "update：下载、验签、原子替换，旧版本留作回退" '[ "$(ver)" = 9.9.9 ] && printf "%s" "$out" | grep -q "已更新到 9.9.9（原来是 2.0.0）" && [ -f "$H/.cca/update/cca.prev" ]'
out=$(run cca update --rollback 2>&1)
ok "update --rollback：退回 2.0.0，之后不再自动装 9.9.9" '[ "$(ver)" = 2.0.0 ] && [ "$(cat "$H/.cca/update/skip")" = 9.9.9 ] && printf "%s" "$out" | grep -q "已退回 2.0.0"'
rm -f "$H/.cca/update/checked"; run cca ls >/dev/null 2>&1; wait_log "9.9.9 被回退过"
ok "后台检查：被回退的 9.9.9 不会再下载" '[ ! -f "$H/.cca/update/cca.next" ] && grep -q "9.9.9 被回退过" "$H/.cca/update/log"'
publish 9.9.10 r2
rm -f "$H/.cca/update/checked"; run cca ls >/dev/null 2>&1; wait_next
ok "后台检查：每天一次，下载并校验好放着，这次启动不替换" '[ -f "$H/.cca/update/cca.next" ] && [ "$(ver)" = 2.0.0 ] && [ -f "$H/.cca/update/checked" ]'
n0=$(reloads)
out=$(run cca @alice --version 2>&1); rc=$?
ok "下次启动：自动换上 9.9.10，并用新版本执行这次命令" 'printf "%s" "$out" | grep -q "cca 已自动更新：2.0.0 → 9.9.10" && [ "$(ver)" = 9.9.10 ] && [ $rc -eq 3 ] && lastline ARGS | grep -q -- " --version$"'
ok "新版本改了路由器脚本：启动时自动重新部署，不重载" 'grep -q "cca-router（r2）" "$R/etc/cca/cca-router.sh" && [ "$(reloads)" = "$n0" ] && printf "%s" "$out" | grep -q "路由器端脚本有变化"'
n_gh=$(grep -c "GH latest" gh.log); run cca ls >/dev/null 2>&1
ok "一天之内不重复检查" '[ "$n_gh" = "$(grep -c "GH latest" gh.log)" ] && sleep 1 && [ "$n_gh" = "$(grep -c "GH latest" gh.log)" ]'
# 启动时顺带在后台查新的 CCA-Chromium（kernel_hook，docs/dev/browser.md「内核的自动更新」）：装着它才查，6 小时一次。查到了装不装在 10h 里测；这里不在 Team 里、
# 授权网关指着连不上的地址，什么都不会下载
KD="$H/.cca/kernels/cca-chromium"; kh() { run CCA_COMMERCIAL_ENDPOINT=https://127.0.0.1:9 cca ls >/dev/null 2>&1; }
kh; k0=$([ -e "$KD" ] && echo 有)
mkdir -p "$KD"; printf '{"version": "159.0.8154.108-cca.1"}\n' > "$KD/current.json"
kh; k1=$([ -f "$KD/checked" ] && echo 查了)
touch -t "$(date -v-5H +%Y%m%d%H%M.%S)" "$KD/checked"; kh; k2=$([ -n "$(find "$KD/checked" -mmin +60)" ] && echo 没查)
touch -t "$(date -v-7H +%Y%m%d%H%M.%S)" "$KD/checked"; kh; k3=$([ -z "$(find "$KD/checked" -mmin +60)" ] && echo 又查了)
for i in $(seq 1 100); do /usr/bin/pgrep -f "$H/.cca/bin/cca _kernel-update" >/dev/null || break; sleep 0.1; done
ok "启动时顺带在后台查新的 CCA-Chromium：没装的不查，装着的 6 小时查一次" '[ -z "$k0" ] && [ "$k1$k2$k3" = 查了没查又查了 ]'
rm -rf "$H/.cca/kernels"
publish 9.9.11; echo "# 篡改" >> "$G/v9.9.11/cca"
out=$(run cca update 2>&1)
ok "被篡改的发布：签名不对，拒绝安装" 'printf "%s" "$out" | grep -q "签名校验没通过" && [ "$(ver)" = 9.9.10 ]'
publish 9.9.12 "" "$T/evilkey"
out=$(run cca update 2>&1)
ok "别的密钥签名的发布：拒绝安装" 'printf "%s" "$out" | grep -q "签名校验没通过" && [ "$(ver)" = 9.9.10 ]'
publish 1.0.0
out=$(run cca update 2>&1)
ok "旧版本（防降级）：不安装" 'printf "%s" "$out" | grep -q "已是最新版本 9.9.10" && [ "$(ver)" = 9.9.10 ]'
run cca update notify >/dev/null 2>&1; publish 9.9.13
rm -f "$H/.cca/update/checked"; run cca ls >/dev/null 2>&1; wait_next
out=$(run cca ls 2>&1)
ok "notify：只提示有新版本，不自动安装" 'printf "%s" "$out" | grep -q "cca 有新版本 9.9.13（当前 9.9.10）" && [ "$(ver)" = 9.9.10 ]'
run cca update auto >/dev/null 2>&1
# 测试版：GitHub 上是 pre-release（releases/latest 不指向它），自动更新不装，只能 cca update 版本号 手动装，能退回
run cca ls >/dev/null 2>&1   # auto：换上已经下载好的 9.9.13
publish 9.9.14-beta.1
rm -f "$H/.cca/update/checked" "$H/.cca/update/log"; run cca ls >/dev/null 2>&1
for i in $(seq 1 50); do grep -q "已是最新" "$H/.cca/update/log" 2>/dev/null && break; sleep 0.2; done
ok "测试版：自动更新看不到它（releases/latest 还是正式版），不下载也不装" '[ "$(ver)" = 9.9.13 ] && grep -q "已是最新（9.9.13）" "$H/.cca/update/log" && [ ! -f "$H/.cca/update/cca.next" ]'
out=$(run cca update 9.9.14-beta.1 2>&1)
ok "cca update 版本号：手动装测试版（照样验签），说明之后怎么更新、怎么退回" '[ "$(ver)" = 9.9.14-beta.1 ] && printf "%s" "$out" | grep -q "这是测试版" && printf "%s" "$out" | grep -q "cca update --rollback"'
out=$(run cca update 9.9.12 2>&1); rc=$?
out2=$(run cca update 9.9.14-beta.2 2>&1); rc2=$?
ok "cca update 版本号：不比现在新的不装（退回用 --rollback），没有这个版本时说明" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "不比现在的 9.9.14-beta.1 新" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "没有这个版本" && [ "$(ver)" = 9.9.14-beta.1 ]'
out=$(run cca update --rollback 2>&1)
ok "测试版 → 退回原来的正式版" '[ "$(ver)" = 9.9.13 ] && printf "%s" "$out" | grep -q "已退回 9.9.13"'
out=$(run cca update v9.9.14-beta.1 2>&1); rc=$?
ok "cca update 的版本号照 GitHub 上 tag 的样子写成 v9.9.14-beta.1 也认" '[ $rc -eq 0 ] && [ "$(ver)" = 9.9.14-beta.1 ]'
publish 9.9.14-beta.3; printf 'cca 9.9.14-beta.3：修好了一个问题\n\n第二行\n' > "$G/v9.9.14-beta.3/notes"
out=$(run cca update --check 2>&1); out2=$(run cca update --check --json 2>/dev/null)
ok "update --check：装着测试版时也看更新的测试版（告诉你用版本号装，不装），带着更新说明的前几行；--json 是给图形界面的" 'printf "%s" "$out" | grep -q "有新的测试版 9.9.14-beta.3（当前 9.9.14-beta.1），运行 cca update 9.9.14-beta.3 安装" && printf "%s" "$out" | grep -q "│ cca 9.9.14-beta.3：修好了一个问题" && printf "%s" "$out" | grep -q "│ 第二行" && printf "%s" "$out2" | jok "d[\"channel\"] == \"beta\" and d[\"latest\"] == \"9.9.14-beta.3\" and d[\"available\"] is True and d[\"published_epoch\"] > 0" && [ "$(ver)" = 9.9.14-beta.1 ]'
touch "$T/gh_api_down"; out=$(run cca update --check --json 2>/dev/null); rc=$?; rm -f "$T/gh_api_down"
ok "update --check：发布列表拿不到（被限流、连不上 api.github.com）时退回 releases/latest：只看得到正式版，没有更新说明" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"source\"] == \"latest\" and d[\"latest\"] == \"9.9.13\" and d[\"available\"] is False and d[\"notes\"] is None"'
publish 9.9.14
rm -f "$H/.cca/update/checked"; run cca ls >/dev/null 2>&1; wait_next
out=$(run CCA_TTY="$(ans)" cxa @dave --version 2>&1); rc=$?
ok "装了测试版之后，出了更新的正式版照常自动更新；这次是用 cxa 启动的，换上新版本重新执行后启动的照样是 Codex" 'printf "%s" "$out" | grep -q "cca 已自动更新：9.9.14-beta.1 → 9.9.14" && [ "$(ver)" = 9.9.14 ] && [ $rc -eq 3 ] && clast ARGS | grep -q -- " --version$" && clast ENV | grep -q "CODEX_HOME=$DD/codex "'
publish 9.9.15-beta.1; out=$(run cca update --check --json 2>/dev/null); out2=$(run cca update --check 2>&1); rm -rf "$G/v9.9.15-beta.1"
ok "update --check：正式版上只看正式版（更新的 9.9.15-beta.1 不算），已是最新" 'printf "%s" "$out" | jok "d[\"channel\"] == \"stable\" and d[\"latest\"] == \"9.9.14\" and d[\"available\"] is False" && printf "%s" "$out2" | grep -q "已是最新版本 9.9.14"'
# 私有版（docs/dev/release.md「私有版」）：私有仓库 rivia7/cca 的发布，版本号多一段编号；要能读它的 GitHub 令牌（假 curl 认 $GP/token，
# 令牌只经 curl 的 stdin）。换过去、照常从私有仓库自动更新、令牌失效、重新输入、换回来；最后回到 9.9.14（公开版）
GP="$T/gh_priv"; mkdir -p "$GP"
publish_priv() {   # publish_priv 版本：放进假的私有仓库（发布列表、文件的编号由 cca-test gh-releases / gh-asset 生成）
	mkdir -p "$GP/v$1"; mkver "$1" "$GP/v$1/cca"; rm -f "$GP/v$1/cca.sig"
	ssh-keygen -Y sign -q -n cca-release -f "$T/relkey" "$GP/v$1/cca" 2>/dev/null
}
PTOK=github_pat_11TEST0000cca0private0token0000000000000000000000000001
PTOK2=github_pat_11TEST0000cca0private0token0000000000000000000000000002
PBAD=ghp_0000000000000000000000000000000000wrong
printf '%s' "$PTOK" > "$GP/token"
publish_priv 9.9.14.1
out=$(run cca update 9.9.14.1 2>&1); rc=$?
ok "cca update 私有版的版本号：公开版上不装，说怎么换" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "9.9.14.1 是私有版：换成私有版运行 cca update private" && [ "$(ver)" = 9.9.14 ]'
: > "$T/curl.argv"
out=$(run CCA_TTY="$(ans not-a-token "$PBAD" "$PTOK")" cca update private 2>&1); rc=$?
ok "cca update private：问令牌（不像令牌的、GitHub 不认的带着原因重问），核对过存进钥匙串，换成私有仓库最新的私有版" '[ $rc -eq 0 ] && [ "$(ver)" = 9.9.14.1 ] && printf "%s" "$out" | grep -q "这不像 GitHub 的令牌" && printf "%s" "$out" | grep -q "GitHub 不认这个令牌" && printf "%s" "$out" | grep -q "已换成私有版 9.9.14.1（原来是公开版 9.9.14）" && [ "$(cat "$T/keychain/cca-update-token/github.com")" = "$PTOK" ] && grep -q "GHP /releases/assets/" gh.log'
ok "令牌不进命令行（curl 从 stdin 读 -K -）、不进日志；发布的签名照样验" '! grep -qF "$PTOK" "$T/curl.argv" && ! grep -qF "$PBAD" "$T/curl.argv" && grep -q -- "-K -" "$T/curl.argv" && ! grep -rqF "$PTOK" "$H/.cca/update" && grep -q "^VERSION=\"9.9.14.1\"$" "$H/.cca/bin/cca"'
out=$(gj hello); out2=$(gj state)
ok "_gui hello、state：私有版，令牌只给掩码" 'printf "%s" "$out" | jok "d[\"edition\"] == \"private\" and d[\"edition_switch\"] == 1 and d[\"cca_version\"] == \"9.9.14.1\"" && printf "%s" "$out2" | jok "d[\"config\"][\"private_token\"][\"saved\"] is True and d[\"config\"][\"private_token\"][\"bad\"] is False and d[\"config\"][\"private_token\"][\"hint\"] == \"github_pat_…0001\"" && ! printf "%s" "$out2" | grep -qF "$PTOK"'
publish_priv 9.9.14.2; printf 'cca 9.9.14.2：私有的改动\n' > "$GP/v9.9.14.2/notes"
publish 9.9.15   # 公开仓库也出了新的正式版：私有版不跟它
out=$(run cca update --check --json 2>/dev/null)
ok "update --check --json：私有版上只看私有仓库的私有版（公开的 9.9.15 不算），带着更新说明" 'printf "%s" "$out" | jok "d[\"edition\"] == \"private\" and d[\"latest\"] == \"9.9.14.2\" and d[\"available\"] is True and d[\"notes\"].startswith(\"cca 9.9.14.2：私有的改动\") and d[\"url\"] == \"https://github.com/rivia7/cca/releases/tag/v9.9.14.2\""'
rm -f "$H/.cca/update/checked"; run cca ls >/dev/null 2>&1; wait_next
out=$(run cca ls 2>&1)
ok "私有版：后台每天从私有仓库检查、下载（带着令牌），下次启动换上；公开仓库的 9.9.15 不下载" 'printf "%s" "$out" | grep -q "cca 已自动更新：9.9.14.1 → 9.9.14.2" && [ "$(ver)" = 9.9.14.2 ] && ! grep -q "GH get v9.9.15" gh.log'
out=$(run cca update 9.9.15 2>&1); rc=$?
ok "cca update 公开版的版本号：私有版上不装，说怎么换回去" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "9.9.15 是公开版：换回公开版运行 cca update public" && [ "$(ver)" = 9.9.14.2 ]'
rm -rf "$G/v9.9.15"; echo 9.9.14 > "$G/latest"   # 公开仓库回到 9.9.14：换回去时比私有版旧也换
printf '%s' "$PTOK2" > "$GP/token"   # GitHub 上换了令牌（存着的那个撤销了）
rm -f "$H/.cca/update/checked" "$H/.cca/update/log"; run cca ls >/dev/null 2>&1; wait_log "拿不到私有版"
out=$(run cca ls 2>&1); out2=$(run cca ls 2>&1); out3=$(gj state)
ok "私有版：GitHub 不认存着的令牌了，后台检查记下来；之后的命令提醒（一天一次），state 里 bad" 'grep -q "GitHub 不认这个令牌" "$H/.cca/update/log" && [ -f "$H/.cca/update/token_bad" ] && printf "%s" "$out" | grep -q "私有版收不到更新：GitHub 不认存着的令牌" && ! printf "%s" "$out2" | grep -q "私有版收不到更新" && printf "%s" "$out3" | jok "d[\"config\"][\"private_token\"][\"bad\"] is True"'
out=$(run CCA_TTY="$(ans "$PTOK2")" cca update private --token 2>&1); rc=$?
ok "cca update private --token：重新输入令牌，GitHub 认了，记号清掉，版本不变" '[ $rc -eq 0 ] && [ "$(cat "$T/keychain/cca-update-token/github.com")" = "$PTOK2" ] && [ ! -f "$H/.cca/update/token_bad" ] && [ "$(ver)" = 9.9.14.2 ] && printf "%s" "$out" | grep -q "令牌换好了"'
sess '{"update.token":[{"v":"'"$PTOK2"'"}]}' -- cca update private --token >/dev/null 2>&1; rc=$?
ok "App 里重新输入令牌（提问会话 update.token，secret），做完是 result 的 edition" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"ask\" and e[\"q\"] == \"update.token\" and e[\"fields\"][0][\"kind\"] == \"secret\"" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"edition\"" && ! grep -qF "$PTOK2" "$T/ev.jsonl"'
touch "$T/gh_priv_down"; out=$(runev cca update --check --json 2>&1); rc=$?; rm -f "$T/gh_priv_down"
ok "私有版连不上 GitHub：查更新没成（error），不当作令牌坏了" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"error\"" && [ ! -f "$H/.cca/update/token_bad" ]'
touch "$T/gh_priv_noaccess"; out=$(runev cca update --check --json 2>&1); rc=$?; rm -f "$T/gh_priv_noaccess"
ok "令牌对、看不到私有仓库了（被移出协作者）：查更新没成，原因码 update_token" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"update_token\""'
out=$(run cca update public --forget 2>&1); rc=$?
ok "cca update public --forget：换回公开仓库最新的正式版（比私有版旧也换），删掉存着的令牌" '[ $rc -eq 0 ] && [ "$(ver)" = 9.9.14 ] && printf "%s" "$out" | grep -q "已换回公开版 9.9.14（原来是私有版 9.9.14.2）" && [ ! -e "$T/keychain/cca-update-token/github.com" ] && [ ! -f "$H/.cca/update/private.json" ]'
out=$(gj hello); out2=$(run cca update --check --json 2>/dev/null)
ok "换回来以后：hello 是公开版，检查更新看公开仓库（私有仓库的 9.9.14.2 不算）" 'printf "%s" "$out" | jok "d[\"edition\"] == \"public\"" && printf "%s" "$out2" | jok "d[\"edition\"] == \"public\" and d[\"latest\"] == \"9.9.14\" and d[\"available\"] is False"'
rm -rf "$GP"

fi
if sect 11b.rel after 11b; then
# 装着发布版（接着辅助程序、换成测试密钥的 9.9.14，假 GitHub 上最新的也是它）：11b1 起的几节从这里接着（不测什么）
mkdir -p "$T/dl"; mkver 9.9.14 "$T/dl/cca"; run CCA_TTY="$(ans)" bash "$T/dl/cca" install >/dev/null 2>&1
publish 9.9.14; mkdir -p "$H/.cca/update"; touch "$H/.cca/update/checked"
fi
if sect 11b1 after 11b.rel; then
# 11b1. 图形界面 App（cca gui）：Release 附带的 cca-app.zip（命名空间 cca-app 签名），只装和 cca 同版本的；App 开着时先下载放着，
#       退出后再换；cca 更新后，下一次运行 cca 时在后台跟着更新；开发模式从源码编译（这里用假的 build.sh）
GA="$H/Applications/cca.app"
publish_app() {   # publish_app 版本 [签名的命名空间] [Info.plist 里写的版本] [--self-check 的退出码]：假的 cca.app 打包签名，放进假 GitHub
	local d="$T/appsrc/$1"
	rm -rf "$d"; mkdir -p "$d/cca.app/Contents/MacOS"
	cat > "$d/cca.app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>local.cca.app</string><key>CFBundleExecutable</key><string>cca</string>
<key>CFBundlePackageType</key><string>APPL</string><key>CFBundleShortVersionString</key><string>${3:-$1}</string>
</dict></plist>
EOF
	printf '#!/bin/sh\n[ "$1" = --self-check ] && { echo ok; exit %s; }\nsleep 30\n' "${4:-0}" > "$d/cca.app/Contents/MacOS/cca"
	chmod 755 "$d/cca.app/Contents/MacOS/cca"
	codesign --force --sign - "$d/cca.app" 2>/dev/null
	mkdir -p "$G/v$1"; rm -f "$G/v$1/cca-app.zip" "$G/v$1/cca-app.zip.sig"
	( cd "$d" && ditto -c -k --keepParent cca.app "$G/v$1/cca-app.zip" )
	ssh-keygen -Y sign -q -n "${2:-cca-app}" -f "$T/relkey" "$G/v$1/cca-app.zip" 2>/dev/null
}
gver() { plutil -extract CFBundleShortVersionString raw "$GA/Contents/Info.plist" 2>/dev/null; }
refused() { [ $rc -ne 0 ] && printf "%s" "$out" | grep -q "$1" && [ ! -e "$GA" ]; }   # 这次 cca gui 没装：说了原因，App 也没有
: > open.log
out=$(run cca gui 2>&1); rc=$?
ok "cca gui：这个版本的 Release 没附带 App：说明，不装" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "没能装上界面 App" && [ ! -e "$GA" ] && grep -q "GH get v9.9.14/cca-app.zip" gh.log'
publish_app 9.9.14
out=$(run cca gui 2>&1); rc=$?
ok "cca gui：下载和 cca 同版本（9.9.14）的 App，按 cca-app 验签、自检后装进 ~/Applications 并打开" '[ $rc -eq 0 ] && [ "$(gver)" = 9.9.14 ] && grep -qxF "OPEN [$GA] [--args] [--window]" open.log && [ -f "$H/.cca/gui/enabled" ] && [ ! -e "$H/.cca/gui/next" ] && ! ls -d "$H/.cca/gui"/dl.* >/dev/null 2>&1 && printf "%s" "$out" | grep -q "已装好界面 App"'
n_gh=$(grep -c "cca-app.zip" gh.log)
out=$(run cca gui 2>&1)
ok "cca gui：已经是同一个版本：直接打开，不再下载" '[ "$(grep -c "cca-app.zip" gh.log)" = "$n_gh" ] && [ "$(grep -cxF "OPEN [$GA] [--args] [--window]" open.log)" = 2 ]'
out=$(run cca _gui hello 2>/dev/null)
ok "_gui hello：装着的 App 的版本" 'printf "%s" "$out" | jok "d[\"gui\"][\"app_version\"] == \"9.9.14\" and d[\"gui\"][\"staged_version\"] is None and d[\"dev_mode\"] is False"'
rm -rf "$GA"; publish_app 9.9.14; echo "# 篡改" >> "$G/v9.9.14/cca-app.zip"
out=$(run cca gui 2>&1); rc=$?
ok "cca gui：被篡改的 App：签名校验不过，不装" 'refused "签名校验没通过"'
publish_app 9.9.14 cca-release
out=$(run cca gui 2>&1); rc=$?
ok "cca gui：用 cca 本身的命名空间（cca-release）签的 zip 不算：两种签名不能互相顶替" 'refused "签名校验没通过"'
publish_app 9.9.14 cca-app 9.9.13
out=$(run cca gui 2>&1); rc=$?
ok "cca gui：签名对、里面却是别的版本（拿旧版本冒充）：不装" 'refused "不是 9.9.14 版的 cca App"'
publish_app 9.9.14 cca-app "" 1
out=$(run cca gui 2>&1); rc=$?
ok "cca gui：这台 Mac 跑不了这个 App（自检不过）：不装" 'refused "运行不了这个 App"'
mkdir -p "$GA/Contents"; printf '<plist><dict><key>CFBundleIdentifier</key><string>com.example.other</string></dict></plist>' > "$GA/Contents/Info.plist"
publish_app 9.9.14
out=$(run cca gui 2>&1); rc=$?
ok "cca gui：~/Applications 里已经有一个不是 cca 装的 cca.app：不覆盖" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "不是 cca 装的" && grep -q com.example.other "$GA/Contents/Info.plist"'
rm -rf "$GA"
out=$(run CCA_GUI_OS=15 cca gui 2>&1); rc=$?
ok "cca gui：macOS 26 以前的系统：说明要 macOS 26，不下载" 'refused "要 macOS 26 或更新"'
run cca gui >/dev/null 2>&1
"$GA/Contents/MacOS/cca" & GUIPID=$!   # App 开着
sleep 0.3
publish 9.9.15; publish_app 9.9.15
run cca update >/dev/null 2>&1; run cca ls >/dev/null 2>&1   # 换上 9.9.15 后的第一次运行：后台下载对应版本的 App
for i in $(seq 1 50); do [ -d "$H/.cca/gui/next/cca.app" ] && [ ! -d "$H/.cca/gui/lock" ] && break; sleep 0.2; done
ok "cca 更新后第一次运行：后台下载同版本的 App；App 开着就先放着，不换" '[ "$(ver)" = 9.9.15 ] && [ "$(gver)" = 9.9.14 ] && [ "$(plutil -extract CFBundleShortVersionString raw "$H/.cca/gui/next/cca.app/Contents/Info.plist")" = 9.9.15 ] && run cca _gui hello 2>/dev/null | grep -q "\"staged_version\":\"9.9.15\""'
( sleep 1; kill $GUIPID 2>/dev/null ) &
out=$(run cca gui update --relaunch $GUIPID 2>&1); rc=$?
wait $GUIPID 2>/dev/null
ok "cca gui update --relaunch：等 App 退出后换上新版本（不再下载）并重新打开" '[ $rc -eq 0 ] && [ "$(gver)" = 9.9.15 ] && [ ! -e "$H/.cca/gui/next" ] && [ "$(grep -c "^GH get v9.9.15/cca-app.zip$" gh.log)" = 1 ] && [ "$(tail -n 1 open.log)" = "OPEN [$GA] [--args] [--window]" ] && printf "%s" "$out" | grep -q "界面 App 已更新到 9.9.15"'
rm -rf "$GA"; publish 9.9.16; publish_app 9.9.16
run cca update >/dev/null 2>&1; run cca ls >/dev/null 2>&1; sleep 1
ok "自己删掉了 App：cca 更新后不再装回来" '[ ! -e "$GA" ] && ! grep -q "v9.9.16/cca-app.zip" gh.log'
run cca gui >/dev/null 2>&1
# App 自己留在 ~/Library 里的（内核日志、窗口状态、设置）跟着删；设置先 defaults delete（假的：真的不看 HOME，见 setup.sh）
mkdir -p "$H/Library/Caches/local.cca.app/runs" "$H/Library/Saved Application State/local.cca.app.savedState" "$H/Library/Preferences"
: > "$H/Library/Caches/local.cca.app/core.log"; : > "$H/Library/Preferences/local.cca.app.plist"; : > "$H/Library/Preferences/com.example.other.plist"; : > "$T/defaults.log"
out=$(run cca gui remove 2>&1); rc=$?
ok "cca gui remove：删掉 App 和下载目录" '[ $rc -eq 0 ] && [ ! -e "$GA" ] && [ ! -e "$H/.cca/gui" ]'
ok "cca gui remove：App 留在 ~/Library 里的缓存、窗口状态、设置也删掉，别的 App 的不动" '[ ! -e "$H/Library/Caches/local.cca.app" ] && [ ! -e "$H/Library/Saved Application State/local.cca.app.savedState" ] && [ ! -e "$H/Library/Preferences/local.cca.app.plist" ] && [ -f "$H/Library/Preferences/com.example.other.plist" ] && grep -qx "delete local.cca.app" "$T/defaults.log"'
# cca install --gui（install.sh 在 macOS 上传的）：基础安装后装好并打开图形界面 App，剩下的配置在 App 的引导向导里走；
# 老 macOS（26 以前）或 App 装不上时自动回退到终端引导。不带 --gui 的 cca install 仍是终端引导
IGV=$(ver); publish_app "$IGV"
cp "$H/.cca/config.json" "$T/cfg.ig.bak"; cp "$H/.cca/accounts.json" "$T/tbl.ig.bak"; : > open.log
out=$(run CCA_TTY="$(ans)" cca install --gui 2>&1); rc=$?
ok "cca install --gui：macOS 26+ 装好并打开 App，剩下的配置交给 App 的引导向导——不在终端里问路由器/账号" '[ $rc -eq 0 ] && grep -qxF "OPEN [$GA] [--args] [--window]" open.log && [ "$(gver)" = "$IGV" ] && printf "%s" "$out" | grep -q "基础安装完成" && printf "%s" "$out" | grep -q "在打开的 cca App 里按引导" && ! printf "%s" "$out" | grep -qE "现在配置路由器|没找到 Claude Code|新增第一个账号"'
run cca gui remove >/dev/null 2>&1; : > open.log
out=$(run CCA_GUI_OS=15 CCA_TTY="$(ans)" cca install --gui 2>&1); rc=$?
ok "cca install --gui：macOS 26 以前自动回退到终端引导（不装 App、不提图形界面）" '[ $rc -eq 0 ] && [ ! -e "$GA" ] && ! grep -q OPEN open.log && ! printf "%s" "$out" | grep -q "正在安装图形界面"'
run cca gui remove >/dev/null 2>&1
cp "$T/cfg.ig.bak" "$H/.cca/config.json"; cp "$T/tbl.ig.bak" "$H/.cca/accounts.json"
mkdir -p "$T/devgui/Sources" "$T/devgui/tools"
cat > "$T/devgui/build.sh" <<'EOF'
#!/bin/bash
# 假的 macos/build.sh：记下参数，按 --version 写出一个 App
echo "BUILD $*" >> "$CCA_T/build.log"
v="" o=""; while [ $# -gt 0 ]; do case "$1" in --version) v="$2"; shift ;; --out) o="$2"; shift ;; esac; shift; done
mkdir -p "$o/Contents/MacOS"; printf '#!/bin/sh\n' > "$o/Contents/MacOS/cca"; chmod 755 "$o/Contents/MacOS/cca"
printf '<plist><dict><key>CFBundleIdentifier</key><string>local.cca.app</string><key>CFBundleShortVersionString</key><string>%s</string></dict></plist>' "$v" > "$o/Contents/Info.plist"
echo "$o"
EOF
: > "$T/build.log"; CCAP=$(cd -P "$(dirname "$CCA")" && pwd)/cca
out=$(run CCA_GUI_SRC="$T/devgui" bash "$CCA" gui 2>&1); rc=$?
out2=$(run CCA_GUI_SRC="$T/devgui" bash "$CCA" gui 2>&1)
ok "开发模式（git 仓库里的 cca）：cca gui 从源码编译（源码没变不再编），用仓库里的 cca 打开编好的 App，不装进 ~/Applications" '[ $rc -eq 0 ] && [ "$(grep -c "^BUILD .*--arch native" "$T/build.log")" = 1 ] && grep -qF "OPEN [--env] [CCA_GUI_CCA=$CCAP] [$T/devgui/build/cca.app]" open.log && [ ! -e "$GA" ]'

fi
if sect 11b2 after 11b.rel; then
# 11b2. Team 给这台设备的账号怎么和账号表合并。3.6.0 去掉了维护者的映射（cca policy、每台机器一把 deploy key、policy.sh），Team 是唯一的通道；
#       以前映射的那一套照旧：节点由 Team 定、没有的加进来、别名、删掉的不再自动加回来，Team 不再给了移出账号列表。Team「阁楼组」：管理员是
#       照 server/README.md 独立实现的那一头（tm_spec，根密钥 $GLROOT），服务器是真的（辅助程序的 team-server --mode team，127.0.0.1 上
#       固定的端口 $GLPORT）。这一节加入它，alice 由它定在 US-B；接着它的几节同时在跑，各自 gl_move 换一个端口再起服务器。
#       config.json 里写着 "presence": false（设备统计、记下的 key、折合金额不经它同步，后台不起上报进程），11b3c 再打开
# --- Team「阁楼组」：管理员给这台 Mac 的配置里 alice 走 US-C
GLD="$T/gl"; tm_cert "$GLD"; ssh-keygen -q -t ed25519 -N '' -C root -f "$GLD/root" </dev/null >/dev/null 2>&1
ssh-keygen -q -t ed25519 -N '' -C evil -f "$GLD/evil" </dev/null >/dev/null 2>&1
GLROOT="$GLD/root"; GLPUB=$(cut -d' ' -f1,2 "$GLD/root.pub")
GLPORT=$("$TESTBIN" port)
gl_up() { tm_srv "$GLD" "$GLPUB" "$GLPORT" "$@"; GLPID=$TMPID; }   # gl_up [服务器的别的参数…]：在原来的端口上起阁楼组的服务器（状态文件接着用；限流从头算）
gl_down() { tm_stop "$GLPID"; GLPID=""; }
gl_move() {   # gl_move：阁楼组的服务器换一个端口（接着这一节的几节同时在跑，不能抢同一个），这台 Mac 存着的地址一起改
	local old=$GLPORT
	GLPORT=$("$TESTBIN" port); GLURL="https://127.0.0.1:$GLPORT"
	sed -i '' "s/127\.0\.0\.1:$old/127.0.0.1:$GLPORT/g" "$H/.cca/teams/$GLTID/team.json" "$H/.cca/teams/$GLTID/doc.json"
}
gl_put() {   # gl_put 'JSON' [签名的密钥]：管理员给这台 Mac 发布新的一版配置（序号接着往上加；accounts、aliases、nodes……照 JSON），这台 Mac 还没同步
	GLSEQ=$((GLSEQ + 1)); tm_spec put "$GLROOT" "$GLPORT" "$GLURL" "$GLPIN" "$GLS" "$GLSEQ" 阁楼组 "$@" >/dev/null
}
gl_have() { "$TESTBIN" val -f "j=$H/.cca/teams/$GLTID/doc.json" 'j["seq"]' 2>/dev/null; }   # 这台 Mac 手里的是第几版
gl_up; GLPIN=$(tm_pin "$GLD"); GLURL="https://127.0.0.1:$GLPORT"; GLS=$(printf '6b%.0s' $(seq 1 16)); GLSEQ=1
GLLINK=$(tm_spec put "$GLROOT" "$GLPORT" "$GLURL" "$GLPIN" "$GLS" 1 阁楼组 '{"accounts": {"claude": {"alice@example.com": "US-C"}}}')
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c["presence"]=False'
n0=$(reloads)
out=$(run CCA_TTY="$(ans "$GLLINK")" cca team join --name alice-mbp 2>&1); rc=$?
GLTID=$(ls "$H/.cca/teams" | grep -E '^[0-9a-f]{32}$')
touch "$H/.cca/teams/checked"   # 这几节不让启动时的后台同步（team_hook，一个小时一次）插进来：同步都是测试自己做的
ok "加入「阁楼组」：马上照它的配置改账号表（alice 的节点由它定，说一声），同步到路由器（只换节点、不重载）；本机存的配置只有自己能读" '[ $rc -eq 0 ] && [ ${#GLTID} -eq 32 ] && printf "%s" "$out" | grep -q "已加入「阁楼组」（127.0.0.1:${GLPORT}）：这台设备叫 alice-mbp" && printf "%s" "$out" | grep -q "alice@example.com 的出口按「阁楼组」的配置固定为 US-C（账号表里写的是 US-A，已改回）" && tblok "t[\"alice@example.com\"] == \"US-C\"" && [ "$(sel CCA-1)" = US-C ] && [ "$(reloads)" = "$n0" ] && [ "$(stat -f %Lp "$H/.cca/teams/$GLTID/doc.json")" = 600 ]'
gl_put '{"accounts": {"claude": {"alice@example.com": "US-B"}}}'; n0=$(reloads); run cca _team-sync >/dev/null 2>&1   # 后台同步到了新的一版（_team-sync 就是 team_hook 在后台起的那一个）
ok "后台同步到了新的一版（alice 换了节点）：马上照它改账号表、同步到路由器（只换节点，不重载），不等下次启动账号" '[ "$(gl_have)" = "$GLSEQ" ] && tblok "t[\"alice@example.com\"] == \"US-B\"" && [ "$(sel CCA-1)" = US-B ] && [ "$(reloads)" = "$n0" ] && cfgok "c[\"synced\"]" '
: > ssh.log; out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "之后启动照常：路由器已经跟上了，不再同步" '[ $rc -eq 3 ] && [ "$(sel CCA-1)" = US-B ] && ! printf "%s" "$out" | grep -q "先同步到路由器"'
gl_put '{"accounts": {"claude": {"alice@example.com": "US-C"}}}'; run "${HELPERWRAP:-$HELPER_BIN}" team-sync >/dev/null 2>&1   # 只换了手里的那一份、还没对账（后台同步正做到一半）
n0=$(reloads); out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "手里的配置换了、账号表还没跟上：启动前照它改账号表（说一声）、同步到路由器，照常启动" '[ $rc -eq 3 ] && tblok "t[\"alice@example.com\"] == \"US-C\"" && [ "$(sel CCA-1)" = US-C ] && [ "$(reloads)" = "$n0" ] && printf "%s" "$out" | grep -q "按「阁楼组」的配置固定为 US-C（账号表里写的是 US-B，已改回）"'
gl_put '{"accounts": {"claude": {"alice@example.com": "US-B"}}}'; run cca _team-sync >/dev/null 2>&1
out=$(run CCA_TTY="$(ans)" EDITOR="$T/edit.sh" CCA_TEST_EDIT='j["alice@example.com"] = "US-D"' cca edit 2>&1)
ok "cca edit 把 Team 给的账号改成别的节点：改回 Team 的配置定的节点并说明" 'tblok "t[\"alice@example.com\"] == \"US-B\"" && printf "%s" "$out" | grep -q "按「阁楼组」的配置固定为 US-B（账号表里写的是 US-D，已改回）"'
gl_down
fi
if sect 11b2.gone after 11b2; then
# 3.6.0 去掉的命令，和升级上来的设备上留下的东西：先是还在 Team 里的，再退出「阁楼组」看不在 Team 里的
gl_move; gl_up
GLCANARY="team.$(printf '9e%.0s' $(seq 1 16)).status.json"   # Team 的同步状态（有 team.<编号>. 前缀）：不动
lo_make() {   # lo_make 开着|关着：摆出 3.5.x 打开过（关掉过）维护者共享的设备上留下的：映射、参考节点、deploy key、拉取的记录和临时目录，经维护者的
	            # 服务器同步的状态（设备统计、记下的 API key、折合金额），映射里的 Team 邀请，config.json 里的开关
	local f
	mkdir -p "$H/.cca/policy/tmp.Ab12cd" "$H/.cca/presence" "$H/.cca/cost" "$H/.cca/teams"
	for f in policy.json policy.json.sig nodes.json nodes.json.sig id_ed25519 id_ed25519.pub known_hosts checked log tmp.Ab12cd/nodes.json; do printf 'x\n' > "$H/.cca/policy/$f"; done
	for f in presence/status.json presence/keys.json presence/keys.lock presence/keys-sync.lock cost/sync.json cost/remote.json teams/adopt.json teams/adopt.lock "presence/$GLCANARY"; do printf '{}\n' > "$H/.cca/$f"; done
	"$TESTBIN" edit -s "a2=$1" --indent 2 --unicode "c=$H/.cca/config.json" 'c.update({"policy": "example/cca-policy", "policy_declined": True} if a2 == "开着" else {"policy_was": "example/cca-policy"})'
}
lo_gone() { [ ! -e "$H/.cca/policy" ] && for f in presence/status.json presence/keys.json presence/keys.lock presence/keys-sync.lock cost/sync.json cost/remote.json teams/adopt.json teams/adopt.lock; do [ ! -e "$H/.cca/$f" ] || return 1; done && [ -f "$H/.cca/presence/$GLCANARY" ] && cfgok "not ({\"policy\", \"policy_was\", \"policy_declined\"} & set(c))"; }   # 都清掉了（Team 的同步状态还在）
# 已经在 Team 里的设备升级上来：留下的照样清掉，不再说怎么加入
lo_make 开着; out=$(run cca ls 2>&1)
ok "已经在 Team 里的设备（迁过来了）升级上来：留下的照样清掉，不说怎么加入" 'lo_gone && ! printf "%s" "$out" | grep -q "3.6.0 起去掉了"'
run CCA_TTY="$(ans y)" cca team leave >/dev/null 2>&1; gl_down
lo_make 开着; edit_table 'j["alice@example.com"] = "US-C"'   # 以前照映射固定的节点：账号表里照旧
out=$(gj state)
ok "_gui state（只读）：config.policy 总是关着的样子（3.6.0 起没有映射：接口只加不删），账号的 can.policy_lock 都是 false；留下的不动" 'printf "%s" "$out" | jok "d[\"config\"][\"policy\"] == {\"configured\": False, \"repo\": None, \"next_check_epoch\": None, \"state\": \"off\", \"accounts\": 0, \"parked\": 0} and all(a[\"can\"][\"policy_lock\"] is False for t in d[\"tools\"] for a in t[\"accounts\"])" && [ -f "$H/.cca/policy/policy.json" ] && cfgok "c.get(\"policy\") == \"example/cca-policy\""'
out=$(run cca ls 2>&1); rc=$?; out2=$(run cca ls 2>&1)
ok "升级上来的设备（以前打开着维护者的共享、不在 Team 里）：第一条命令删掉留下的映射、参考节点、deploy key、拉取的记录，经维护者的服务器同步的状态和映射里的 Team 邀请（Team 的同步状态不动），去掉 config.json 里的开关；说一声怎么加入 Team（只说这一次）；账号表里的照旧" '[ $rc -eq 0 ] && lo_gone && printf "%s" "$out" | grep -q "维护者共享的账号（cca policy）3.6.0 起去掉了，改用 Team：这台设备还没加入 Team，向管理员要一个邀请链接，运行 cca team join 加入（账号表里的账号照旧能用）" && ! printf "%s" "$out2" | grep -q "3.6.0 起去掉了" && tblok "t[\"alice@example.com\"] == \"US-C\""'
lo_make 关着; out=$(run cca ls 2>&1)
ok "以前关掉了共享的（config.json 里只有 policy_was）：一样清掉，不说" 'lo_gone && ! printf "%s" "$out" | grep -q "3.6.0 起去掉了"'
rm -f "$H/.cca/presence/$GLCANARY"
# --- 3.6.0 去掉的命令
out=$(run cca policy 2>&1); rc=$?
out2=$(runev cca codex policy pull --json 2>&1); rc2=$?
ok "cca policy（3.6.0 去掉了维护者共享的账号）：说改用 Team（向管理员要邀请链接、cca team join；自己的几台设备之间：cca team new），退出码非 0；cca codex policy、以前 App 定时运行的 --json 一样（fail 事件，stdout 没有 JSON）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "维护者共享的账号（cca policy）3.6.0 起去掉了，改用 Team：向 Team 的管理员要一个邀请链接，运行 cca team join 加入；自己的几台设备之间同步：cca team new" && [ $rc2 -ne 0 ] && ! printf "%s" "$out2" | grep -q "^{" && evq "e[\"ev\"] == \"fail\" and \"3.6.0 起去掉了\" in e[\"message\"]"'
out=$(run cca _policy-check "$T/no-policy.json" 2>&1); rc=$?; out2=$(run cca _team-handoff 2>&1); rc2=$?
out3=$(run cca _policy-fetch 2>&1); rc3=$?
ok "以前 policy.sh 调的内部命令（_policy-check、_team-handoff……）说 3.6.0 起去掉了；以前的版本在后台起的 _policy-fetch（跑到这里已经换成新版）什么都不做、不说" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "这条命令 3.6.0 起去掉了：维护者的映射（连同 policy.sh）改用 Team" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "这条命令 3.6.0 起去掉了" && [ $rc3 -eq 0 ] && [ -z "$out3" ]'
out=$(run CCA_TTY="$(ans y)" cca remote pair 2>&1); rc=$?; out2=$(run CCA_TTY="$(ans y)" cca remote pair --maintainer 2>&1); rc2=$?
ok "还不在 Team 里：cca remote pair 先说要加入或新建一个 Team（远程会话经 Team 的服务器中转；不先问同意、不出配对码）；以前的 --maintainer 没有了（说用法）" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -q "先加入或者新建一个 Team：远程会话经 Team 的服务器中转" && ! printf "%s" "$out" | grep -q "配对码\|显示配对码吗" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "用法：cca remote pair \[--web\] \[--team 名字\]"'
fi
if sect 11b2.sync after 11b2; then
gl_move; gl_up
# 服务器要更新（3.7.1 起）：同步成了顺便问服务器的级别（GET /v1/version），记进 sync.json；比这一版 cca 要的低（假装记着的是旧服务器的 0）时
# team ls 说一声、--json 给 server_update；再同步一次问到这台服务器的（真的服务器：这一版），提示就没了。服务器怎么回、旧服务器照 health
# 认是不是 3.7.0：tests/team.rs 的 server_level。取值放在断言外面（断言里的命令替换套转义引号，bash 3.2 解析不对）。这台服务器的级别是几
# 不写死在这里（服务端的 LEVEL 加了一这条不用跟着改）：只看记下的比 3.7.0 的 1 高、team ls 给的就是记下的；cca 要的级别（need）和原因的字是一起改的，照写
glsync="$H/.cca/teams/$GLTID/sync.json"
svnow() { run cca team ls --json 2>/dev/null | "$TESTBIN" val -s "lv=$lv1" -f j=- 'j["teams"][0]["server_level"] == int(lv) and j["teams"][0]["server_update"] is None' 2>/dev/null; }   # team ls --json 给的就是记下的级别（lv1），不用更新
run cca team sync >/dev/null 2>&1; lv1=$("$TESTBIN" val -f "j=$glsync" 'j["level"]' 2>/dev/null); sv1=$(svnow)
edit_table 'j["level"] = 0' "$glsync"
out=$(run cca team ls 2>&1)
sv2=$(run cca team ls --json 2>/dev/null | "$TESTBIN" val -f j=- 'j["teams"][0]["server_level"] == 0 and j["teams"][0]["server_update"]["level"] == 0 and j["teams"][0]["server_update"]["need"] == 3 and "100" in j["teams"][0]["server_update"]["why"]' 2>/dev/null)
run cca team sync >/dev/null 2>&1; sv3=$(svnow)
ok "服务器要更新：同步时记下服务器的级别；记着的是旧服务器的（级别 0）时 cca team ls 说请管理员更新、--json 给 server_update（级别、要的、原因）；再同步问到这台服务器的就没了" '[ "$lv1" -gt 1 ] && [ "$sv1" = True ] && [ "$sv2" = True ] && printf "%s" "$out" | grep -q "「阁楼组」的服务器要更新：3.7.10 以前的服务器一台设备最多只能开 8 个远程会话（更新以后能开 100 个）。请建这个 Team 的管理员更新服务器" && [ "$sv3" = True ]'
gl_put '{"accounts": {"claude": {"alice@example.com": "US-D"}}}' "$GLD/evil"; out=$(run cca team sync 2>&1); rc=$?
gl_put '{"accounts": {"claude": {"Not-An-Email": "US-D", "alice@example.com": "US-D"}}}'; out2=$(run cca team sync 2>&1); rc2=$?
gl_down; out3=$(run cca team sync 2>&1); rc3=$?; gl_up
ok "管理员发布的那一版不是 Team 的根密钥签的（像服务器被人冒充）、内容不对、服务器连不上：cca team sync 说出来（退出码非 0），不用它，接着用手里的那一版" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "阁楼组：配置的签名不是这个 Team 的根密钥签的（可能有人冒充服务器）：不用它" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "阁楼组：配置的内容不对（accounts.claude 里的 Not-An-Email 不对）：不用它" && [ $rc3 -ne 0 ] && printf "%s" "$out3" | grep -q "阁楼组：连不上 Team 的同步服务器（127.0.0.1:${GLPORT}）" && [ "$(gl_have)" = $((GLSEQ - 2)) ] && tblok "t[\"alice@example.com\"] == \"US-B\""'
# 账号表表单里，Team 的配置固定了节点的账号不能改（只有一个选项），答案不算数
edit_table 'j["自己(self1@example.com)"] = "US-D"'; rm -f "$T/ev.jsonl"
out=$(sess '{}' --eof-at edit.form -- cca edit 2>&1)
ok "账号表表单：Team 的配置固定了节点的账号只有一个选项，说是 Team 的配置固定的；自己的账号照常能选" 'evq "e.get(\"q\") == \"edit.form\" and any(f[\"label\"] == \"alice@example.com\" and len(f[\"options\"]) == 1 and f[\"options\"][0][\"value\"] == \"US-B\" and \"Team 的配置固定\" in f[\"hint\"] for f in e[\"fields\"])" && evq "e.get(\"q\") == \"edit.form\" and any(f[\"label\"] == \"自己（self1@example.com）\" and len(f[\"options\"]) > 1 for f in e[\"fields\"])"'
FP=$("$TESTBIN" val -s "a1=$T/ev.jsonl" '[x["id"] for e in map(json.loads, open(a1)) if e.get("q") == "edit.form" for x in e["fields"] if x["label"] == "alice@example.com"][0]')
sess '{"edit.form":[{"'$FP'":"US-D"}]}' --keep -- cca edit >/dev/null 2>&1
ok "账号表表单：Team 的配置固定了节点的账号：答案不算数，账号表不变" 'tblok "t[\"alice@example.com\"] == \"US-B\""'
gl_down
fi
if sect 11b2.merge after 11b2; then
gl_move; gl_up
# Team 的配置和这台机器的账号表合并：配置里有、这台机器上还没有的官方账号加进来（别名用 Team 给的；和这台机器上的别名撞了换成
# 「Team 的名字-别名」），这台机器自己的账号不动；删掉的不再自动加回来（cca add 加回来）
edit_table 'j["自己(own@example.com)"] = "US-A"'
GLA='"alice@example.com": "US-B", "erin@example.com": "US-D"'   # 下面几版配置里都有的
gl_put '{"accounts": {"claude": {'"$GLA"', "frank@example.com": "US-B", "gina@example.com": "HK-A"}}, "aliases": {"erin@example.com": "Erin", "frank@example.com": "kimi"}}'
out=$(run cca team sync 2>&1); rc=$?
ok "合并：Team 给的、这台机器上还没有的账号加进账号表、分到端口（别名用 Team 给的；frank 的 kimi 和这台机器上的第三方 API 账号撞了，换成「阁楼组-kimi」）；这台机器自己的账号不动" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "阁楼组：配置已同步" && tblok "t.get(\"Erin(erin@example.com)\") == \"US-D\" and t.get(\"阁楼组-kimi(frank@example.com)\") == \"US-B\" and t.get(\"自己(own@example.com)\") == \"US-A\" and \"kimi\" in t" && cfgok "\"Erin(erin@example.com)\" in c[\"ports\"] and \"阁楼组-kimi(frank@example.com)\" in c[\"ports\"]" && printf "%s" "$out" | grep -q "按「阁楼组」的配置添加了 Claude 账号 Erin（erin@example.com），出口 US-D"'
ok "Team 要的节点不在这台机器的可选节点里（也不是它的配置带的节点）：先不加（加进来整张表就校验不过）" '! grep -q gina "$H/.cca/accounts.json"'
gl_put '{"accounts": {"claude": {'"$GLA"', "frank@example.com": "US-B", "gina@example.com": "HK-A", "hank@example.com": "US-B"}}, "aliases": {"erin@example.com": "Erin", "frank@example.com": "kimi"}}'
run "${HELPERWRAP:-$HELPER_BIN}" team-sync >/dev/null 2>&1; cp -p "$H/.cca/accounts.json" "$T/gl.tbl"; cp -p "$H/.cca/config.json" "$T/gl.cfg"   # 只换了手里的那一份（后台同步正做到一半）：账号表还没改
out=$(gj state)
ok "_gui state（只读）：后台同步到的那一版里新给的账号算进快照，notices 里说本来会加（policy_added），账号表和 config.json 都不改" 'printf "%s" "$out" | jok "any(n[\"code\"] == \"policy_added\" and n[\"key\"] == \"hank@example.com\" and n[\"node\"] == \"US-B\" for n in d[\"notices\"]) and \"hank@example.com\" in [a[\"key\"] for a in d[\"tools\"][0][\"accounts\"]]" && cmp -s "$H/.cca/accounts.json" "$T/gl.tbl" && cmp -s "$H/.cca/config.json" "$T/gl.cfg"'
gl_put '{"accounts": {"claude": {'"$GLA"', "frank@example.com": "US-B", "gina@example.com": "HK-A"}}, "aliases": {"erin@example.com": "Erin", "frank@example.com": "kimi"}}'; run cca _team-sync >/dev/null 2>&1
p=$(cfgv 'c["ports"]["Erin(erin@example.com)"]')
out=$(run CCA_TTY="$(ans)" cca @erin --version 2>&1); rc=$?
ok "加进来的账号照常启动：先用它的邮箱登录，路由器同步到 Team 定的节点" '[ $rc -eq 3 ] && grep -q "ARGS: auth login --claudeai --email erin@example.com" claude.log && [ "$(sel "CCA-$((p - 7900))")" = US-D ]'
out=$(run CCA_TTY="$(ans y)" cca rm frank@example.com 2>&1); rc=$?; out2=$(run cca ls 2>&1)
ok "删掉 Team 给的账号：记下来，以后不再自动加回来（说怎么加回来）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "阁楼组-kimi（frank@example.com） 在「阁楼组」的配置里：这台机器上不会再自动加回来（要加回来：cca add）" && ! grep -q frank "$H/.cca/accounts.json" && ! printf "%s" "$out2" | grep -q "按「阁楼组」的配置添加了" && cfgok "c.get(\"policy_skip\") == [\"frank@example.com\"]"'
out=$(run CCA_TTY="$(ans frank@example.com '')" cca add 2>&1); rc=$?
ok "用 cca add 加回来：出口直接用 Team 定的节点，不让选（别名照 Team 给的补上）；以后照常跟着 Team 的配置" '[ $rc -eq 0 ] && tblok "[v for k, v in t.items() if \"(frank@example.com)\" in k or k == \"frank@example.com\"] == [\"US-B\"]" && printf "%s" "$out" | grep -q "frank@example.com 的出口按 Team 的配置固定为 US-B" && ! printf "%s" "$out" | grep -q "选择节点编号" && cfgok "\"policy_skip\" not in c"'
run CCA_TTY="$(ans "$R1")" cca key frank@example.com >/dev/null 2>&1; FAID=$(cd "$T/keychain" && ls -d cca-ref-frank-example-com-* 2>/dev/null); FAID=${FAID#cca-ref-}
out=$(run CCA_TTY="$(ans)" EDITOR="$T/edit.sh" CCA_TEST_EDIT='[j.pop(k) for k in list(j) if "frank@example.com" in k]' cca edit 2>&1)
ok "cca edit 里删掉官方账号：它记下备查的 API key 一起删（钥匙串的条目和 config.json 里的记录）；删了找不回来，说一声" '[ -n "$FAID" ] && [ ! -e "$T/keychain/cca-ref-$FAID" ] && cfgok "\"$FAID\" not in c.get(\"ref_keys\", []) and \"$FAID\" not in c.get(\"key_hints\", {})" && printf "%s" "$out" | grep -qF "已从钥匙串删掉 $FAID 记下的 API key（sk-ant-…WXYZ）：账号表里已经没有这个账号了"'
ok "cca edit 里删掉 Team 给的账号：同样记下来，不会马上又照 Team 的配置加回来" '! grep -q frank "$H/.cca/accounts.json" && printf "%s" "$out" | grep -q "frank@example.com 在「阁楼组」的配置里：删掉了就不再自动加回来（要加回来：cca add）" && ! printf "%s" "$out" | grep -q "按「阁楼组」的配置添加了" && cfgok "c.get(\"policy_skip\") == [\"frank@example.com\"]"'
gl_down
fi
if sect 11b2.alias after 11b2; then
gl_move; gl_up
GLA='"alice@example.com": "US-B", "erin@example.com": "US-D"'   # 下面几版配置里都有的
# 别名：先照没写别名的配置加进来的 hank，Team 后来给它起了别名（这台机器上还没有别名：补上）；管理员把 erin 的 Erin 改成 E2（没自己
# 改过：跟着改）；自己改过的不再跟着改
gl_put '{"accounts": {"claude": {'"$GLA"', "hank@example.com": "US-B"}}, "aliases": {"erin@example.com": "Erin"}}'
run cca team sync >/dev/null 2>&1; p0=$(cfgv 'c["ports"].get("hank@example.com")')
run CCA_TTY="$(ans)" cca @erin --version >/dev/null 2>&1   # erin 登录一次：下面移出账号列表以后它的账号目录要留着
gl_put '{"accounts": {"claude": {'"$GLA"', "hank@example.com": "US-B"}}, "aliases": {"erin@example.com": "E2", "hank@example.com": "Hank"}}'
out=$(run cca team sync 2>&1); rc=$?; out2=$(run cca ls 2>&1)
ok "Team 给账号起了别名：这台机器上还没有别名的补上（端口不变，只说一次）；管理员改了 Team 给的别名（Erin → E2）：这台机器上没自己改过的跟着改" '[ $rc -eq 0 ] && [ "$p0" != None ] && tblok "\"Hank(hank@example.com)\" in t and \"hank@example.com\" not in t and \"E2(erin@example.com)\" in t" && [ "$(cfgv "c[\"ports\"].get(\"Hank(hank@example.com)\")")" = "$p0" ] && printf "%s" "$out" | grep -qF "• 已按「阁楼组」的配置，为 Claude 账号 hank@example.com 设置别名 Hank" && printf "%s" "$out" | grep -qF "• 已按「阁楼组」的配置，将 Claude 账号 Erin（erin@example.com）的别名改为 E2" && ! printf "%s" "$out2" | grep -q "设置别名\|的别名改为"'
run cca rename erin@example.com 二号 >/dev/null 2>&1 </dev/null
gl_put '{"accounts": {"claude": {'"$GLA"', "hank@example.com": "US-B"}}, "aliases": {"erin@example.com": "E3", "hank@example.com": "Hank"}}'
out=$(run cca team sync 2>&1)
ok "这台机器上自己改过别名的（cca rename）：管理员再改也不跟着改" 'tblok "\"二号(erin@example.com)\" in t" && ! printf "%s" "$out" | grep -q "E3"'
# Team 不再给的账号：Team 加进来的移出账号列表（登录留着），这台机器本来就有的留着、不再固定出口；再给回来时照原来的键加回来
gl_put '{"accounts": {"claude": {"hank@example.com": "US-B"}}, "aliases": {"hank@example.com": "Hank"}}'
out=$(run cca team sync 2>&1); rc=$?
ok "Team 不再给这台设备的账号：Team 加进来的（erin）移出账号列表（从账号表去掉、记进 parked，账号目录留着），这台机器本来就有的（alice）留着" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "• 「阁楼组」不再为这台设备分配 Claude 账号 二号（erin@example.com），已从账号列表中移除（登录信息仍保留，重新分配时无需再次登录）" && ! grep -q erin "$H/.cca/accounts.json" && cfgok "[v for v in c[\"parked\"].values() if \"erin\" in v[\"key\"]] == [{\"key\": \"二号(erin@example.com)\", \"node\": \"US-D\", \"team\": \"$GLTID\"}]" && tblok "t[\"alice@example.com\"] == \"US-B\"" && ls -d "$H"/.cca/accounts/erin-example-com-* >/dev/null 2>&1'
edit_table 'j["alice@example.com"] = "US-A"'; out=$(run cca ls 2>&1)
ok "Team 不再给 alice：出口不再固定（改成 US-A 不被改回）" 'tblok "t[\"alice@example.com\"] == \"US-A\"" && ! printf "%s" "$out" | grep -q "固定为"'
gl_put '{"accounts": {"claude": {'"$GLA"', "hank@example.com": "US-B"}}, "aliases": {"hank@example.com": "Hank"}}'
out=$(run cca team sync 2>&1)
ok "再给回来：照移出时的键加回来（同一个账号目录，不用重新登录），不再算移出的" 'tblok "t.get(\"二号(erin@example.com)\") == \"US-D\" and t[\"alice@example.com\"] == \"US-B\"" && cfgok "not [v for v in c.get(\"parked\", {}).values() if \"erin\" in v[\"key\"]]"'
# Team 给的 Codex 账号马上加进来，和 Claude 的一样（模拟还没用过 Codex 的机器：先把 Codex 的账号表挪开，测完还原）：还没有 Codex 的账号表时
# 建出来。3.7.12 及以前要到第一次用 cca codex 时才加
cp "$H/.cca/config.json" "$T/config.pre"; mv "$H/.cca/codex.json" "$T/codex.pre"
gl_put '{"accounts": {"claude": {'"$GLA"', "hank@example.com": "US-B"}, "codex": {"gina@example.com": "US-A"}}, "aliases": {"hank@example.com": "Hank", "gina@example.com": "Gina"}}'
out=$(run cca team sync 2>&1); rc=$?
out2=$(run cca codex ls 2>&1)
ok "Team 给的 Codex 账号：这台机器还没用过 cca codex 也马上加进来（建出 Codex 的账号表），之后不再说一遍" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "按「阁楼组」的配置添加了 ChatGPT 账号 Gina（gina@example.com），出口 US-A" && tblok "t == {\"Gina(gina@example.com)\": \"US-A\"}" "$H/.cca/codex.json" && ! printf "%s" "$out2" | grep -q "按「阁楼组」的配置添加了"'
gl_put '{"accounts": {"claude": {'"$GLA"', "hank@example.com": "US-B"}}, "aliases": {"hank@example.com": "Hank"}}'; run cca _team-sync >/dev/null 2>&1
mv "$T/codex.pre" "$H/.cca/codex.json"; cp "$T/config.pre" "$H/.cca/config.json"
# 收尾：这台机器上删掉 erin、hank（Team 还给着的先删掉：记进 policy_skip，不会被移出账号列表），Team 只给 alice
for a in erin@example.com hank@example.com; do run CCA_TTY="$(ans y)" cca rm "$a" >/dev/null 2>&1; done
gl_put '{"accounts": {"claude": {"alice@example.com": "US-B"}}}'; run cca team sync >/dev/null 2>&1
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c.pop('policy_skip', None)"
ok "（这一节结束：账号表里没有 Team 加进来的了，没有移出账号列表的）" '! grep -q "erin\|hank\|own@" "$H/.cca/accounts.json" && cfgok "not c.get(\"parked\")"'
gl_down
fi
if sect 11b2.auto after 11b2; then
gl_move; gl_up
# 后台同步到了新的一版（账号表在下一条命令里才改）：cca web / check 要先让路由器跟上
gl_put '{"accounts": {"claude": {"alice@example.com": "US-D", "erin@example.com": "US-D", "hank@example.com": "US-B"}}, "aliases": {"hank@example.com": "Hank"}}'; run cca _team-sync >/dev/null 2>&1
run CCA_TTY="$(ans)" cca web alice >/dev/null 2>&1; s1=$(sel CCA-1)
gl_put '{"accounts": {"claude": {"alice@example.com": "US-C", "erin@example.com": "US-D", "hank@example.com": "US-B"}}, "aliases": {"hank@example.com": "Hank"}}'; run cca _team-sync >/dev/null 2>&1
run cca check alice >/dev/null 2>&1; s2=$(sel CCA-1)
ok "后台同步到了新的一版之后，cca web、cca check 先把路由器同步到 Team 定的节点，不经旧的节点出去" '[ "$s1" = US-D ] && [ "$s2" = US-C ]'
# 启动时的后台同步：距上次超过一个小时就在后台同步一次（关了自动更新也同步）
gl_put '{"accounts": {"claude": {"alice@example.com": "US-A", "erin@example.com": "US-D", "hank@example.com": "US-B"}}, "aliases": {"hank@example.com": "Hank"}}'
run cca update off >/dev/null 2>&1; touch -t "$(date -v-2H +%Y%m%d%H%M.%S)" "$H/.cca/teams/checked"; run cca ls >/dev/null 2>&1
for i in $(seq 1 50); do [ "$(gl_have)" = "$GLSEQ" ] && break; sleep 0.2; done
for i in $(seq 1 100); do pgrep -f "$H/.* _team-sync" >/dev/null 2>&1 || break; sleep 0.1; done   # 后台那一个做完（对账、同步路由器）
s1=$(sel CCA-1)
run cca update auto >/dev/null 2>&1; run cca ls >/dev/null 2>&1
ok "距上次同步配置超过一个小时：启动时在后台同步一次（关了自动更新也同步），拿到新的一版就在后台照它改账号表、同步到路由器" '[ "$(gl_have)" = "$GLSEQ" ] && [ -n "$(find "$H/.cca/teams/checked" -mmin -1)" ] && tblok "t[\"alice@example.com\"] == \"US-A\"" && [ "$s1" = US-A ]'
gl_down
fi
if sect 11b2.node after 11b2; then
gl_move; gl_up
# Team 要的节点不在这台机器的可选节点里（路由器上有 HK-A，装的时候只选了 US-A…US-D）
gl_put '{"accounts": {"claude": {"alice@example.com": "HK-A"}}}'
run cca team sync >/dev/null 2>&1
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "Team 要的节点不在可选节点里：不启动，说明 cca edit 改不了、要用 cca router setup 重新选可选节点" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "「阁楼组」的配置要求它走「HK-A」，可这个节点不在可选列表" && printf "%s" "$out" | grep -q "运行 cca router setup 重新选可选节点"'
n0=$(reloads)
out=$(run CCA_TTY="$(ans '' '' '' '1 2 3 4 5' y)" cca router setup 2>&1); rc=$?
out2=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc2=$?
ok "这时 cca router setup 不会因为账号表有错误就退出：直接让重新选可选节点，选上 HK-A 后同步（端口池变了，问过再重载），照常启动" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "先重新选可选节点" && [ "$(cfgv "c[\"nodes\"] == [\"US-A\", \"US-B\", \"US-C\", \"US-D\", \"HK-A\"]")" = True ] && [ "$(sel CCA-1)" = HK-A ] && [ "$(reloads)" -gt "$n0" ] && [ $rc2 -eq 3 ]'
# 路由器上 HK-A 改名叫 HK-A2（地址不变），Team 的配置还写着 HK-A：账号表跟着改名，配置里的旧名字按记下的改名换算，不会被改回去
node_rn HK-A 192.0.2.5 HK-A2 192.0.2.5; oc_restart
out=$(run CCA_TTY="$(ans y)" cca @alice --version 2>&1); rc=$?
ok "Team 定的节点在路由器上改了名、管理员还没更新配置：账号表跟着改成 HK-A2，不会被 Team 的配置改回旧名字，照常启动" '[ $rc -eq 3 ] && grep -q "\"alice@example.com\": \"HK-A2\"" "$H/.cca/accounts.json" && [ "$(sel CCA-1)" = HK-A2 ] && ! printf "%s" "$out" | grep -q "固定为"'
gl_put '{"accounts": {"claude": {"alice@example.com": "HK-A2"}}}'
out=$(run cca team sync 2>&1); rc=$?
ok "管理员把配置更新成新名字之后：照常" '[ $rc -eq 0 ] && grep -q "\"alice@example.com\": \"HK-A2\"" "$H/.cca/accounts.json" && ! printf "%s" "$out" | grep -q "固定为"'
# 11b2b、11b2c 接着这里：alice 在 HK-A2 上，可选节点多了它
rget() {   # rget 配置 'Ruby 表达式'：c 是读出来的配置，g 是它的 OpenAi 组成员，px 是节点名
	ruby -ryaml -e 'c = YAML.load_file(ARGV[0]) || {}; g = ((c["proxy-groups"] || []).find { |x| x["name"] == "OpenAi" } || {})["proxies"]; px = (c["proxies"] || []).map { |p| p["name"] }; exit(eval(ARGV[1]) ? 0 : 1)' "$1" "$2"
}
added() {   # added 原来的 现在的：现在的只是在原来的基础上加了行（原来的一行没删、没改）；输出加的行里带 # cca 的有几行
	          # （块写法的节点只有 name 那一行带，组成员每行都带）
	diff "$1" "$2" | awk '/^</ || /^---/ { bad = 1 } /^>/ && / # cca$/ { n++ } END { if (bad) print "x"; else print n + 0 }'
}
gl_down
fi
if sect 11b2b after 11b2.node; then
# 11b2b. Team 的配置带的节点写进路由器：管理员发布的配置里可以带一个策略组（OpenAi）和它引用的节点（nodes），设备同步配置时一起拿到、
#        和账号一起验签；缺的直接写进路由器的配置文件（OpenClash 选用的配置、ShellCrash 的订阅配置，行尾带 # cca），名字补进同名策略组。
#        路由器端的说法（「维护者参考配置里的节点」）没改：改了路由器端的代码，已安装的机器都要重新部署一次。
#        这一节结束时路由器、config.json、账号表还原，Team 的配置回到只给 alice（HK-A2）、不带节点
gl_up; touch "$H/.cca/teams/checked"   # 同步都是测试自己做的：不让启动时的后台同步插进来
rm -rf "$T/router.snap"; cp -R "$R" "$T/router.snap"; cp "$H/.cca/config.json" "$T/config.snap"; cp "$H/.cca/accounts.json" "$T/accounts.snap"
one_line() {   # one_line 配置文件 节点 一行写法 [缩进]：把 cca 写成块写法的节点换回 2.8.0-beta.5～7 写的一行（模拟旧版本写的）
	"$TESTBIN" text-sub "$1" "(?m)^${4:-}- name: \\Q$2\\E # cca\\n(?:${4:-}  .*\\n)*" "${4:-}- $3 # cca"$'\n'
}
fill_tmp() { ls "$R"/tmp/cca.src.* "$R"/tmp/cca.fill.* 2>/dev/null; }   # 参考节点用过的临时文件（应该都删了）
GLN="$T/gl.nodes.json"   # 管理员放进配置里的节点：策略组 OpenAi 引用的（从他自己的配置里挑的；LAN-ONLY 这类别的节点、规则不带）
cat > "$GLN" <<'J'
{"group": "OpenAi", "proxies": [
  {"name": "AI-A", "type": "ss", "server": "192.0.2.21", "port": 8388, "cipher": "aes-128-gcm", "password": "x"},
  {"name": "AI-B", "type": "vless", "server": "192.0.2.22", "port": 443, "uuid": "00000000-0000-4000-8000-000000000001", "tls": true,
   "servername": "www.example.com", "flow": "xtls-rprx-vision", "reality-opts": {"public-key": "-test-public-key", "short-id": "0a1b2c3d4e5f6789"}},
  {"name": "US-A", "type": "ss", "server": "192.0.2.1", "port": 8388, "cipher": "aes-128-gcm", "password": "other"},
  {"name": "AI-B2", "type": "ss", "server": "192.0.2.2", "port": 8388, "cipher": "aes-128-gcm", "password": "x"}
]}
J
GLACC='"alice@example.com": "HK-A2"'   # 这一节配置里给的账号（最后加上 bea）
gl_nodes() {   # gl_nodes ['Python 语句']：管理员发布带节点的一版（先照语句改 GLN 里的节点：n 是节点的列表），这台 Mac 还没同步
	[ -z "${1:-}" ] || "$TESTBIN" edit "j=$GLN" "n=j[\"proxies\"]; $1"
	gl_put "{\"accounts\": {\"claude\": {$GLACC}}, \"nodes\": $(cat "$GLN")}"
}
gl_nodes
# 用户路由器上的配置：有 OpenAi 组（块写法，只有 US-A），没有 AI-A、AI-B；AI-B2 和 US-B 是同一个节点（地址一样）
awk '{ print } /^proxy-groups:$/ { print "  - name: OpenAi"; print "    type: select"; print "    proxies:"; print "      - US-A" }' "$SRC" > "$T/src.tmp" && cat "$T/src.tmp" > "$SRC"; oc_restart
cp "$SRC" "$T/src.fill"; n0=$(reloads); r0=$(restarts)
out=$(run CCA_TTY="$(ans y)" cca team sync 2>&1); rc=$?
ok "同步到带节点的配置（和账号一起验签）：马上同步路由器：缺的直接写进 OpenClash 选用的配置文件，说明要重启一次才用得上，问过后重启（不热加载）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "阁楼组：配置已同步" && printf "%s" "$out" | grep -qF "已把维护者参考配置里的节点写进 OpenClash 的配置文件 ${SRC}：补上节点 AI-A、AI-B；策略组 OpenAi 里加上 AI-A、AI-B、US-B（行尾带 # cca；改之前的在 $R/etc/cca/source.bak.yaml）" && printf "%s" "$out" | grep -q "OpenClash 的配置文件里新写了维护者参考配置里的节点，要用上只能重启一次 OpenClash" && printf "%s" "$out" | grep -q "现在重启 OpenClash 吗" && [ "$(restarts)" = $((r0 + 1)) ] && [ "$(reloads)" = "$n0" ]'
ok "OpenClash 的配置文件：AI-A、AI-B 一个一行插在 proxies 开头，名字接在 OpenAi 组后面，行尾都带 # cca，别的一个字节不动；US-A 是用户自己的（定义不动、不重复）；AI-B2 地址和 US-B 一样，组里加的是 US-B；原来的留了备份" '[ "$(added "$T/src.fill" "$SRC")" = 5 ] && rget "$SRC" "px.count(\"AI-A\") == 1 && px.include?(\"AI-B\") && !px.include?(\"AI-B2\") && px.count(\"US-A\") == 1 && c[\"proxies\"].find { |p| p[\"name\"] == \"US-A\" }[\"password\"] == \"x\" && c[\"proxies\"].find { |p| p[\"name\"] == \"AI-B\" }[\"reality-opts\"][\"short-id\"] == \"0a1b2c3d4e5f6789\" && g == %w[US-A AI-A AI-B US-B]" && cmp -s "$R/etc/cca/source.bak.yaml" "$T/src.fill"'
ok "写之前用内核 -t 校验过（拿正在用的运行配置加上这些节点），记下了这一版的 id；重启后按写好的配置文件生成运行配置，里面就有；临时文件都删了" 'grep -q "^CORE .* -t -d $R/etc/openclash -f $R/tmp/cca.fill\." router.log && [ -s "$R/etc/cca/fill.ok" ] && grep -qF "\"id\": \"$(cat "$R/etc/cca/fill.ok")\"" "$R/etc/cca/accounts.yaml" && rget "$RC" "px.include?(\"AI-A\") && px.include?(\"AI-B\") && g == %w[US-A AI-A AI-B US-B]" && [ ! -e "$R/etc/cca/fill.pending" ] && [ -z "$(fill_tmp)" ]'
out=$(run cca router nodes 2>&1); out2=$(run cca router status 2>&1)
ok "cca router nodes 列得出写进去的节点；cca router status 说明参考节点" 'printf "%s" "$out" | grep -qx AI-A && printf "%s" "$out" | grep -qx AI-B && printf "%s\n" "$out2" | grep -qx "参考节点：维护者参考配置里策略组 OpenAi 的 4 个节点，OpenClash 的配置文件里都有"'
cp "$SRC" "$T/src.filled"; c0=$(grep -c '^CORE' router.log); r0=$(restarts); n0=$(reloads)
out=$(run cca router sync 2>&1); rc=$?
ok "再同步一次：配置文件里都有了，不再写、不重启也不重载，也不再拿内核校验" '[ $rc -eq 0 ] && cmp -s "$SRC" "$T/src.filled" && [ "$(restarts)" = "$r0" ] && [ "$(reloads)" = "$n0" ] && [ "$(grep -c "^CORE" router.log)" = "$c0" ] && ! printf "%s" "$out" | grep -q "写进 OpenClash 的配置文件"'
one_line "$SRC" AI-A '{name: "AI-A", type: "ss", server: "192.0.2.21", port: 8388, cipher: "aes-128-gcm", password: "x"}' '  '
out=$(run cca router sync 2>&1); rc=$?
ok "2.8.0-beta.5～7 写成一行的参考节点：同步时改成和别的节点一样的块写法（内容没变：不重启、不重载、不再拿内核校验）" '[ $rc -eq 0 ] && cmp -s "$SRC" "$T/src.filled" && [ "$(restarts)" = "$r0" ] && [ "$(reloads)" = "$n0" ] && [ "$(grep -c "^CORE" router.log)" = "$c0" ] && [ ! -e "$R/etc/cca/fill.pending" ]'
edit_table 'j["nodes"].append("AI-A")' "$H/.cca/config.json"; edit_table 'j["ai@example.com"] = "AI-A"'
out=$(run cca router sync -y 2>&1); rc=$?; fs=$(( $(cfgv 'c["ports"]["ai@example.com"]') - 7900 ))
ok "写进去的节点可以当账号的出口：选进可选节点、账号用它，端口切到 AI-A" '[ $rc -eq 0 ] && [ "$(sel "CCA-$fs")" = AI-A ]'
c0=$(grep -c '^CORE' router.log); r0=$(restarts); oc_restart
ok "OpenClash 重启：配置文件里本来就有，钩子不用再写（也不拿内核试），账号的端口照常走 AI-A" '[ "$(restarts)" = $((r0 + 1)) ] && [ "$(grep -c "^CORE" router.log)" = "$c0" ] && rget "$RC" "px.include?(\"AI-A\") && g == %w[US-A AI-A AI-B US-B]" && [ "$(sel "CCA-$fs")" = AI-A ] && cmp -s "$SRC" "$T/src.filled"'
cp "$T/src.fill" "$SRC"; r0=$(restarts); oc_restart
out=$(run cca router sync 2>&1); rc=$?
ok "订阅更新把配置文件整个换掉了：OpenClash 启动时钩子写回去，这次生成的运行配置里也照样带上，不用为这个再重启一次" '[ "$(added "$T/src.fill" "$SRC")" = 5 ] && rget "$RC" "px.include?(\"AI-A\") && px.include?(\"AI-B\") && g == %w[US-A AI-A AI-B US-B]" && [ "$(sel "CCA-$fs")" = AI-A ] && [ ! -e "$R/etc/cca/fill.pending" ] && grep -q "【cca】已把维护者参考配置里的节点写进配置文件 $SRC" "$R/tmp/openclash.log" && [ $rc -eq 0 ] && [ "$(restarts)" = $((r0 + 1)) ]'
echo 192.0.2.22 > "$R/core_reject"; rm -f "$R/etc/cca/fill.ok"; cp "$T/src.fill" "$SRC"; oc_restart
ok "这台路由器的内核不认参考配置里的节点（还没校验过的这一版）：启动时钩子先拿内核试，不通过就不写（OpenClash 照常起来，端口池照常），用它的账号宁可断开" 'cmp -s "$SRC" "$T/src.fill" && ! rget "$RC" "px.include?(\"AI-A\")" && [ "$(nl_)" -gt 0 ] && [ "$(sel "CCA-$fs")" = REJECT ] && grep -q "维护者参考配置里的节点没通过 OpenClash 内核的校验，没有写进配置文件" "$R/tmp/cca-router.log" && [ ! -e "$R/etc/cca/fill.ok" ] && [ -z "$(fill_tmp)" ]'
c0=$(grep -c '^CORE' router.log); out=$(run cca router status 2>&1); oc_restart
ok "没通过校验的记下了：再启动不再拿内核试；cca router status 说还缺什么、为什么" '[ "$(grep -c "^CORE" router.log)" = "$c0" ] && printf "%s" "$out" | grep -q "OpenClash 的配置文件里还要补上节点 AI-A、AI-B；策略组 OpenAi 里加上 AI-A、AI-B、US-B（这一版还没在这台路由器的内核上校验过）" && printf "%s" "$out" | grep -q "上次没写成：维护者参考配置里的节点没通过 OpenClash 内核的校验"'
out=$(run cca router sync -y 2>&1); rc=$?
ok "同步时照样再校验一次，内核还是不认：说明没写，配置文件不动，用它的账号断开" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "维护者参考配置里的节点没通过 OpenClash 内核的校验，没有写进配置文件" && cmp -s "$SRC" "$T/src.fill" && [ "$(sel "CCA-$fs")" = REJECT ] && [ ! -e "$R/etc/cca/fill.ok" ]'
rm -f "$R/core_reject"; r0=$(restarts); n0=$(reloads)
out=$(run cca router sync -y 2>&1); rc=$?
ok "内核认了（比如升级了）：同步时写进配置文件，重启一次用上，账号的端口回到 AI-A" '[ $rc -eq 0 ] && [ "$(restarts)" = $((r0 + 1)) ] && [ "$(reloads)" = "$n0" ] && [ "$(added "$T/src.fill" "$SRC")" = 5 ] && rget "$RC" "px.include?(\"AI-A\") && g == %w[US-A AI-A AI-B US-B]" && [ "$(sel "CCA-$fs")" = AI-A ] && [ -s "$R/etc/cca/fill.ok" ]'
gl_nodes '[x.update(port=8443) for x in n if x["name"] == "AI-B"]'
cp "$SRC" "$T/src.prev"; r0=$(restarts); out=$(run CCA_TTY="$(ans y)" cca team sync 2>&1); rc=$?
ok "管理员改了配置里的节点：cca 写进去的那一行跟着改（不会多出一个），问过后重启" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "按参考配置更新了节点 AI-B" && [ "$(restarts)" = $((r0 + 1)) ] && [ "$(diff "$T/src.prev" "$SRC" | grep -c "^[<>]")" = 2 ] && rget "$SRC" "px.count(\"AI-B\") == 1 && c[\"proxies\"].find { |p| p[\"name\"] == \"AI-B\" }[\"port\"] == 8443" && rget "$RC" "c[\"proxies\"].find { |p| p[\"name\"] == \"AI-B\" }[\"port\"] == 8443"'
gl_nodes '[x.update(password="changed") for x in n if x["name"] == "US-A"]'
cp "$SRC" "$T/src.prev"; r0=$(restarts); out=$(run CCA_TTY="$(ans y)" cca team sync 2>&1); rc=$?
ok "配置里和用户自己的节点同名的改了：用户的那个不动（不是 cca 写的），也不用重启" '[ $rc -eq 0 ] && cmp -s "$SRC" "$T/src.prev" && [ "$(restarts)" = "$r0" ] && rget "$SRC" "c[\"proxies\"].find { |p| p[\"name\"] == \"US-A\" }[\"password\"] == \"x\""'
gl_nodes '[x.update(password="y2") for x in n if x["name"] == "AI-A"]'
r0=$(restarts); out=$(run cca team sync 2>&1); rc=$?
out2=$(run cca router status 2>&1)
ok "非交互时要重启也不重启：配置文件照样写好，说清楚这次的改动要等 OpenClash 下次重启；cca router status 也这么说" '[ "$(restarts)" = "$r0" ] && printf "%s" "$out" | grep -q "没有重启：这次的改动要等 OpenClash 下次重启" && [ -e "$R/etc/cca/fill.pending" ] && rget "$SRC" "c[\"proxies\"].find { |p| p[\"name\"] == \"AI-A\" }[\"password\"] == \"y2\"" && rget "$RC" "c[\"proxies\"].find { |p| p[\"name\"] == \"AI-A\" }[\"password\"] == \"x\"" && printf "%s\n" "$out2" | grep -qx "参考节点：维护者参考配置里策略组 OpenAi 的 4 个节点，OpenClash 的配置文件里都有（新写进去的要等 OpenClash 重启后才用上）"'
r0=$(restarts); n_cli=$(grep -c '^ARGS:' claude.log); out=$(run CCA_TTY="$(ans n)" cca @ai --version 2>&1); rc=$?
ok "在家启动账号：必要重启只问一次；拒绝后即使节点同名也阻断，不调用客户端" '[ $rc -eq 1 ] && [ "$(printf "%s" "$out" | grep -c "现在重启 OpenClash 吗")" = 1 ] && [ "$(restarts)" = "$r0" ] && [ "$(sel "CCA-$fs")" = AI-A ] && printf "%s" "$out" | grep -q "路由器账号节点未能核实" && [ "$(grep -c "^ARGS:" claude.log)" = "$n_cli" ]'
out=$(run CCA_TTY="$(ans y)" cca router sync 2>&1); rc=$?
ok "再同步时同意重启：用上配置文件里新写的" '[ $rc -eq 0 ] && [ "$(restarts)" = $((r0 + 1)) ] && rget "$RC" "c[\"proxies\"].find { |p| p[\"name\"] == \"AI-A\" }[\"password\"] == \"y2\"" && [ ! -e "$R/etc/cca/fill.pending" ] && [ "$(sel "CCA-$fs")" = AI-A ]'
cp "$GLN" "$T/gl.nodes.good"; cp "$SRC" "$T/src.prev"; s0=$(gl_have)
gl_nodes 'n[0].pop("server")'
out=$(run cca team sync 2>&1); rc=$?
ok "管理员发布的配置里节点的格式不对：整份配置都不用（账号、节点接着用手里的那一版），路由器的配置文件不动" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "阁楼组：配置的内容不对（nodes：第 1 个节点「AI-A」：server 不对）：不用它" && [ "$(gl_have)" = "$s0" ] && cmp -s "$SRC" "$T/src.prev"'
cp "$T/gl.nodes.good" "$GLN"
gl_nodes 'n.append({"name": "SC-X", "type": "ss", "server": "192.0.2.29", "port": 8388, "cipher": "aes-128-gcm", "password": "x"})'
# ShellCrash：订阅配置里有 OpenAi 组（块写法）；配置带的节点里的 SC-X 和它的自定义节点重名，不写
rm -rf "$R"; cp -R "$T/router.snap" "$R"; cp -R "$T/shellcrash/." "$R/"; echo CrashCore > "$R/core"
awk '{ sub(/^  - name: HK-A$/, "  - name: HK-A2") } /^rules:$/ { print "  - name: OpenAi"; print "    type: select"; print "    proxies:"; print "      - US-A" } { print }' "$T/shellcrash/etc/ShellCrash/yamls/config.yaml" > "$SCD/yamls/config.yaml"
cp "$SCD/yamls/config.yaml" "$T/sc_base.fill"; sc_restart; n0=$(reloads); r0=$(restarts)
out=$(run CCA_TTY="$(ans y)" cca team sync 2>&1); rc=$?
ok "ShellCrash：缺的写进订阅配置、名字补进 OpenAi 组，问过后重启一次（不热加载）；和它的自定义节点重名的 SC-X 不写（说明原因，只有一个 SC-X）" '[ $rc -eq 0 ] && [ "$(reloads)" = "$n0" ] && [ "$(restarts)" = $((r0 + 1)) ] && [ "$(added "$T/sc_base.fill" "$SCD/yamls/config.yaml")" = 5 ] && rget "$SCR" "px.include?(\"AI-A\") && px.include?(\"AI-B\") && px.count(\"SC-X\") == 1 && g == %w[US-A AI-A AI-B US-B]" && printf "%s" "$out" | grep -q "参考节点「SC-X」和这里的策略组（或内置出站、ShellCrash 的自定义节点）重名，没有写" && printf "%s" "$out" | grep -q "现在重启 ShellCrash 吗" && [ "$(sel "CCA-$fs")" = AI-A ] && ! grep -q SCBAD router.log'
out=$(run cca router sync 2>&1); rc=$?
out2=$(run cca router nodes 2>&1)
ok "ShellCrash 再同步：配置文件里都有了，不用重启也不用重载；cca router nodes 列得出参考节点，不列自定义节点" '[ $rc -eq 0 ] && [ "$(reloads)" = "$n0" ] && [ "$(restarts)" = $((r0 + 1)) ] && printf "%s" "$out2" | grep -qx AI-A && ! printf "%s" "$out2" | grep -q SC-X'
cp "$T/sc_base.fill" "$SCD/yamls/config.yaml"; r0=$(restarts); sc_restart
ok "ShellCrash 的订阅更新把订阅配置换掉了：启动时钩子在它拼运行配置之前写回去，这次启动就用上" '[ "$(added "$T/sc_base.fill" "$SCD/yamls/config.yaml")" = 5 ] && rget "$SCR" "px.include?(\"AI-A\") && g == %w[US-A AI-A AI-B US-B]" && [ "$(sel "CCA-$fs")" = AI-A ] && [ ! -e "$R/etc/cca/fill.pending" ] && ! grep -q SCBAD router.log'
"$TESTBIN" text-replace "$T/sc_base.fill" --once $'  - name: OpenAi\n    type: select\n    proxies:\n      - US-A\n' $'  - {name: OpenAi, type: select, proxies: [US-A]}\n'
cp "$T/sc_base.fill" "$SCD/yamls/config.yaml"; sc_restart; n0=$(reloads); r0=$(restarts)
out=$(run cca router sync 2>&1); rc=$?
ok "订阅配置里 OpenAi 组写成一行的：只写节点、组不动（说明为什么）；同步时不用再重载、重启" 'grep -q "策略组 OpenAi 不是一行一项的写法" "$R/tmp/cca-router.log" && [ "$(added "$T/sc_base.fill" "$SCD/yamls/config.yaml")" = 2 ] && rget "$SCR" "px.include?(\"AI-A\") && g == %w[US-A]" && ! grep -q SCBAD router.log && [ $rc -eq 0 ] && [ "$(reloads)" = "$n0" ] && [ "$(restarts)" = "$r0" ]'
# Team 的配置要某个账号走它带的节点，这台机器的可选节点里还没有它：自动加进可选节点（记下摘要），账号随后照常加进来（新端口问过后生效）
GLACC='"alice@example.com": "HK-A2", "bea@example.com": "AI-B"'; gl_nodes
out=$(run CCA_TTY="$(ans y y)" cca team sync 2>&1); rc=$?
ok "Team 的配置要的节点是它带的节点、还不在可选节点里：自动加进可选节点（说一声），配置里的账号照常加进来" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「阁楼组」的配置要 bea@example.com 走节点 AI-B：它在 Team 的配置带的节点里（同步时写进路由器的配置），已加进可选节点" && printf "%s" "$out" | grep -q "按「阁楼组」的配置添加了 Claude 账号 bea@example.com，出口 AI-B" && cfgok "\"AI-B\" in c[\"nodes\"] and c[\"node_ids\"].get(\"AI-B\")" && tblok "t.get(\"bea@example.com\") == \"AI-B\""'
# 还原：路由器、config.json、账号表回到这一节开头。管理员不再在配置里带节点：同步以后这台机器上也没有了
rm -rf "$R"; cp -R "$T/router.snap" "$R"; cp "$T/config.snap" "$H/.cca/config.json"; cp "$T/accounts.snap" "$H/.cca/accounts.json"
gl_put '{"accounts": {"claude": {"alice@example.com": "HK-A2"}}}'
out=$(run cca team sync 2>&1); rc=$?; out2=$(run cca router status 2>&1)
ok "Team 的配置不再带节点：同步以后这台机器上也没有了（cca router status 不再说参考节点），bea 也不会加回来" '[ $rc -eq 0 ] && [ "$(gl_have)" = "$GLSEQ" ] && ! printf "%s" "$out2" | grep -q "参考节点" && ! grep -q bea "$H/.cca/accounts.json"'
cp "$T/config.snap" "$H/.cca/config.json"; cp "$T/accounts.snap" "$H/.cca/accounts.json"
gl_down
fi
if sect 11b2c after 11b2.node; then
# 11b2c. 自定义节点写进路由器（cca node add / node use，App 账号页的「自定义代理…」）：和参考节点同一套写法（行尾带 # cca、先拿内核
#        校验、写了要重启才用上，问过才重启），只是不进任何策略组；分享链接以外也认 socks5:// 和 http(s)://。Team 的配置固定了节点的
#        账号不能换（alice：「阁楼组」给的，HK-A2）。这一节结束时路由器、config.json、账号表、自定义节点都还原
touch "$H/.cca/teams/checked"   # 不让启动时的后台同步插进来（这一节不起阁楼组的服务器，用手里的那一版配置）
rm -rf "$T/router.snap2" "$T/core.snap2"; cp -R "$R" "$T/router.snap2"; cp "$H/.cca/config.json" "$T/config.snap2"; cp "$H/.cca/accounts.json" "$T/accounts.snap2"
[ ! -d "$H/.cca/core" ] || cp -Rp "$H/.cca/core" "$T/core.snap2"   # 校验节点要下载内置代理的内核：这一节结束时还原
CNF="$H/.cca/core/custom-nodes.json"
ckof() {   # ckof '节点 JSON'：自定义节点的身份摘要 ck（辅助程序的 custom_ck、路由器端 apply.rb 的 fnv(ckey(…)) 是同一个算法，这里另写一份核对）
	"$TESTBIN" ckof "$1"
}
out=$(run CCA_TTY="$(ans 'socks5://u:p@198.51.100.7:1080' .)" cca node use alice 2>&1); rc=$?
ok "cca node use：Team 的配置固定了节点的账号不能换（不问链接，什么都不存）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "「阁楼组」的配置固定了 alice@example.com 的出口节点，不能换成自定义代理" && ! printf "%s" "$out" | grep -q "粘贴" && [ ! -e "$CNF" ]'
edit_table 'j["cu@example.com"] = "US-B"'; run cca router sync -y >/dev/null 2>&1
cs=$(( $(cfgv 'c["ports"]["cu@example.com"]') - 7900 )); cp "$SRC" "$T/src.cu"; n0=$(reloads); r0=$(restarts); : > ssh.log
out=$(run CCA_TTY="$(ans y)" cca node use cu 'socks5://u%40x:p%3Aw@198.51.100.7:1080#Home%20IP' 2>&1); rc=$?
ok "cca node use 账号 socks5 链接（配置了路由器、在家）：解析、本机内核校验、存成自定义节点（600），账号改走它；同步时写进 OpenClash 选用的配置文件（行尾带 # cca，不进任何策略组），问过后重启一次（不热加载），账号的端口切到它" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "cu@example.com 改走自定义代理「Home IP」" && printf "%s" "$out" | grep -qF "已把自定义节点写进 OpenClash 的配置文件 ${SRC}：补上自定义节点 Home IP（行尾带 # cca" && printf "%s" "$out" | grep -q "OpenClash 的配置文件里新写了自定义节点，要用上只能重启一次 OpenClash" && printf "%s" "$out" | grep -q "现在重启 OpenClash 吗" && [ "$(restarts)" = $((r0 + 1)) ] && [ "$(reloads)" = "$n0" ] && [ "$(stat -f %Lp "$CNF")" = 600 ] && [ "$(added "$T/src.cu" "$SRC")" = 1 ] && rget "$SRC" "c[\"proxies\"].find { |p| p[\"name\"] == \"Home IP\" } == {\"name\" => \"Home IP\", \"type\" => \"socks5\", \"server\" => \"198.51.100.7\", \"port\" => 1080, \"username\" => \"u@x\", \"password\" => \"p:w\"} && c[\"proxy-groups\"].none? { |x| x[\"proxies\"].to_a.include?(\"Home IP\") }" && tblok "t[\"cu@example.com\"] == \"Home IP\"" && [ "$(sel "CCA-$cs")" = "Home IP" ] && rget "$RC" "px.include?(\"Home IP\")"'
ok "节点的用户名、密码只经 ssh 的 stdin 交给路由器（不进命令行）；它进了可选节点，记下了节点指纹" '! grep -q "p:w\|p%3Aw\|u@x" ssh.log && grep -q "\"custom\": {\"id\": " "$R/etc/cca/accounts.yaml" && cfgok "\"Home IP\" in c[\"nodes\"] and c[\"node_ids\"].get(\"Home IP\")"'
ckh=$("$TESTBIN" val -f "j=$R/etc/cca/accounts.yaml" -s "a2=$cs" 'next((a.get("ck", "") for a in j["accounts"] if a["slot"] == int(a2)), "")')
ckw=$(ckof '{"type": "socks5", "server": "198.51.100.7", "port": 1080, "username": "u@x", "password": "p:w"}')   # 期望值在断言外面算：bash 3.2 解析双引号里的 $(… "{\"…\"}") 会把参数拆碎
ok "用自定义节点的槽位带着节点的身份摘要 ck（连用户名、密码一起算），别的槽位不带" '[ -n "$ckh" ] && [ "$ckh" = "$ckw" ] && "$TESTBIN" check -f "j=$R/etc/cca/accounts.yaml" -s "a2=$cs" "all(\"ck\" not in a for a in j[\"accounts\"] if a[\"slot\"] != int(a2))"'
out=$(run cca router status 2>&1); out2=$(run cca router nodes 2>&1); c0=$(grep -c '^CORE' router.log); r0=$(restarts); n0=$(reloads); cp "$SRC" "$T/src.cu2"
out3=$(run cca router sync 2>&1); rc=$?
ok "cca router status 说明自定义节点，cca router nodes 列得出它；再同步：配置文件里有了，不再写、不重启也不重载、不再拿内核校验" 'printf "%s\n" "$out" | grep -qx "自定义节点：1 个，OpenClash 的配置文件里都有" && printf "%s" "$out2" | grep -qx "Home IP" && [ $rc -eq 0 ] && cmp -s "$SRC" "$T/src.cu2" && [ "$(restarts)" = "$r0" ] && [ "$(reloads)" = "$n0" ] && [ "$(grep -c "^CORE" router.log)" = "$c0" ] && [ "$(sel "CCA-$cs")" = "Home IP" ]'
cp "$T/src.cu" "$SRC"; r0=$(restarts); oc_restart
ok "订阅更新把配置文件整个换掉了：OpenClash 启动时钩子写回去，这次的运行配置里也照样带上（不用再重启），账号的端口照常走它" '[ "$(added "$T/src.cu" "$SRC")" = 1 ] && rget "$RC" "px.include?(\"Home IP\")" && [ "$(sel "CCA-$cs")" = "Home IP" ] && [ "$(restarts)" = $((r0 + 1)) ] && [ ! -e "$R/etc/cca/fill.pending" ] && grep -q "【cca】已把自定义节点写进配置文件 $SRC" "$R/tmp/openclash.log"'
r0=$(restarts)
out=$(sess '{"node.custom":[{"link":"这不是链接"},{"link":"http://a:b@198.51.100.10:3128#Office"}],"consent.router_restart":[{"v":"y"}]}' -- cca node use cu 2>&1); rc=$?
ok "App 的「自定义代理…」（提问会话 cca node use）：粘贴代理链接，认不出的带着原因重问；同步时要重启 OpenClash 在会话里问（consent.router_restart），同意后重启；做完 result 是 saved、带账号" '[ $rc -eq 0 ] && [ "$(asks)" = "node.custom node.custom consent.router_restart" ] && evq "e.get(\"q\") == \"node.custom\" and \"认不出\" in (e[\"fields\"][0].get(\"error\") or \"\")" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"saved\" and e[\"key\"] == \"cu@example.com\" and \"Office\" in e[\"message\"]" && [ "$(restarts)" = $((r0 + 1)) ] && tblok "t[\"cu@example.com\"] == \"Office\"" && [ "$(sel "CCA-$cs")" = Office ] && rget "$SRC" "c[\"proxies\"].find { |p| p[\"name\"] == \"Office\" } == {\"name\" => \"Office\", \"type\" => \"http\", \"server\" => \"198.51.100.10\", \"port\" => 3128, \"username\" => \"a\", \"password\" => \"b\"}"'
out=$(run cca _gui state 2>/dev/null)
ok "_gui state：can.custom_proxy——Team 的配置固定了节点的账号是 false，别的是 true" 'printf "%s" "$out" | jok "[a[\"can\"][\"custom_proxy\"] for a in d[\"tools\"][0][\"accounts\"] if a[\"key\"] in (\"alice@example.com\", \"cu@example.com\")] == [False, True]"'
# 多设备共用一个路由器：扮演另一台设备（owner bbbb…，直接写路由器的 accounts.yaml + owners，见 11a2），它的账号 dave-dev2
# 用它那台的节点。路由器按槽位带着的 ck 核对自定义节点，同名却不是同一个的宁可断开。这几个用例结束时还原到这里
rm -rf "$T/router.md"; cp -R "$R" "$T/router.md"; cp "$H/.cca/config.json" "$T/config.md"; cp "$H/.cca/accounts.json" "$T/acct.md"; cp -p "$CNF" "$T/cnf.md"
mdslot() {   # mdslot 节点 ck [custom]：另一台设备的账号占第一个空槽位（输出槽位号）；ck 空着就不带。custom 是节点 JSON 时
	          # 账号表的 custom 换成只有它（像那台最后同步过），是 - 时去掉（像旧版 cca 最后同步过）
	"$TESTBIN" fx router-occupy "$R/etc/cca/accounts.yaml" "$R/etc/cca/owners" dave-dev2 bbbb1111bbbb1111 "$@"
}
s2=$(mdslot 'Home IP' 0123456789abcdef)
out=$(run cca router sync -y 2>&1)
ok "多设备：另一台的账号用它自己的「Home IP」（同名，ck 不一样）：它的槽位宁可断开（REJECT），不走这台写进去的；这台的账号照常；它的槽位和 ck 原样保留" '[ "$(sel "CCA-$s2")" = REJECT ] && [ "$(sel "CCA-$cs")" = Office ] && printf "%s" "$out" | grep -q "槽位 $s2 的「Home IP」和账号要的自定义节点不是同一个" && grep -q "\"name\": \"dave-dev2\", \"node\": \"Home IP\", \"ck\": \"0123456789abcdef\"" "$R/etc/cca/accounts.yaml"'
s2=$(mdslot 'Home IP' "$ckh")
out=$(run cca router sync -y 2>&1)
ok "多设备：另一台的「Home IP」和这台写进去的是同一个（ck 一样）：它的槽位照常走它" '[ "$(sel "CCA-$s2")" = "Home IP" ] && [ "$(sel "CCA-$cs")" = Office ] && grep -q "\"name\": \"dave-dev2\", \"node\": \"Home IP\", \"ck\": \"$ckh\"" "$R/etc/cca/accounts.yaml"'
SB='{"name": "Spare B", "type": "http", "server": "198.51.100.20", "port": 8080, "username": "dave", "password": "pw"}'
s2=$(mdslot 'Spare B' "$(ckof "$SB")" "$SB")
out=$(run cca router sync -y 2>&1)
ok "多设备：另一台在用的自定义节点（账号表的 custom 里有、它的槽位的 ck 是它）这台同步时照样带着：写进配置文件，它的槽位走它" '[ "$(sel "CCA-$s2")" = "Spare B" ] && [ "$(sel "CCA-$cs")" = Office ] && rget "$SRC" "c[\"proxies\"].any? { |p| p[\"name\"] == \"Spare B\" && p[\"username\"] == \"dave\" }" && "$TESTBIN" check -f "j=$R/etc/cca/accounts.yaml" "[p[\"name\"] for p in j[\"custom\"][\"proxies\"]] == [\"Home IP\", \"Office\", \"Spare B\"]"'
cp "$T/src.cu" "$SRC"; oc_restart
ok "订阅更新把配置文件整个换掉了：钩子照账号表把另一台在用的自定义节点也写回去，它的槽位照常（不用等那台再同步）" '[ "$(added "$T/src.cu" "$SRC")" = 3 ] && [ "$(sel "CCA-$s2")" = "Spare B" ] && [ "$(sel "CCA-$cs")" = Office ]'
# 这台在外面改了「Office」（密码换了，名字没变；直接改 custom-nodes.json）
ofc_b2() { "$TESTBIN" edit --unicode "j=$CNF" "[q.update(password='b2') for q in j['proxies'] if q['name'] == 'Office']"; }
ofc_b2; cp "$SRC" "$T/src.md"
OFC='{"name": "Office", "type": "http", "server": "198.51.100.10", "port": 3128, "username": "a", "password": "b"}'
s2=$(mdslot Office '' -)
out=$(run cca router sync -y 2>&1)
ok "多设备：另一台的槽位没带 ck（旧版 cca 同步过，账号表里也没有 custom）：当它用着路由器上的「Office」，路由器端不换成这台改过的、说为什么；这台用它的槽位断开，另一台的照常" 'cmp -s "$SRC" "$T/src.md" && printf "%s" "$out" | grep -q "自定义节点「Office」和这里的同名节点不是同一个、那个还有账号在用（可能是别的设备的），没有写" && [ "$(sel "CCA-$cs")" = REJECT ] && [ "$(sel "CCA-$s2")" = Office ]'
# 这台上内置代理也在跑：自定义节点改了名，它的端口池跟着换
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['local'] = {'client': 'builtin'}"
( run cca _core run >/dev/null 2>&1 </dev/null & ); for i in $(seq 1 50); do [ -f "$T/core/up" ] && break; sleep 0.1; done
s2=$(mdslot Office "$(ckof "$OFC")" "$OFC"); r0=$(restarts)
out=$(run cca router sync -y 2>&1)
ok "多设备：这台的自定义节点改了名时内置代理在跑：端口池马上换成「Office-2」，_gui state 的本机端口池还是同步好的" '[ -f "$T/core/up" ] && "$TESTBIN" check -f "c=$H/.cca/core/config.yaml" "any(p[\"name\"] == \"Office-2\" for p in c[\"proxies\"]) and all(p[\"name\"] != \"Office\" for p in c[\"proxies\"])" && gj state | jok "d[\"routing\"][\"local_sync\"] == \"ok\""'
kill "$(cat "$T/core/pid")" 2>/dev/null; for i in $(seq 1 50); do [ -f "$T/core/up" ] || break; sleep 0.1; done
ok "多设备：路由器上的「Office」另一台正用着（账号表的 custom 里有、它的槽位的 ck 是原来的那个）：这台改过的那个改名为「Office-2」（出口不变）再同步，两台都照常" 'printf "%s" "$out" | grep -q "自定义节点「Office」和别的设备在路由器上正用着的同名节点不是同一个：这台的改名为「Office-2」" && tblok "t[\"cu@example.com\"] == \"Office-2\"" && cfgok "\"Office-2\" in c[\"nodes\"] and \"Office\" not in c[\"nodes\"] and c[\"node_ids\"].get(\"Office-2\")" && [ "$(sel "CCA-$cs")" = Office-2 ] && [ "$(sel "CCA-$s2")" = Office ] && [ "$(restarts)" = $((r0 + 1)) ] && rget "$SRC" "c[\"proxies\"].any? { |p| p[\"name\"] == \"Office-2\" && p[\"password\"] == \"b2\" } && c[\"proxies\"].any? { |p| p[\"name\"] == \"Office\" && p[\"password\"] == \"b\" }"'
# 只有这台：路由器、config.json、账号表回到上面那几个用例之前，这台的「Office」照样是改过的
rm -rf "$R"; cp -R "$T/router.md" "$R"; cp "$T/config.md" "$H/.cca/config.json"; cp "$T/acct.md" "$H/.cca/accounts.json"; cp -p "$T/cnf.md" "$CNF"; ofc_b2; r0=$(restarts)
out=$(run cca router sync -y 2>&1)
ok "只有这台在用：改过的「Office」照新的更新进配置文件（问过后重启一次），账号的端口走它" 'rget "$SRC" "c[\"proxies\"].any? { |p| p[\"name\"] == \"Office\" && p[\"password\"] == \"b2\" }" && [ "$(restarts)" = $((r0 + 1)) ] && [ "$(sel "CCA-$cs")" = Office ] && printf "%s" "$out" | grep -q "更新了自定义节点 Office"'
rm -rf "$R"; cp -R "$T/router.md" "$R"; cp "$T/config.md" "$H/.cca/config.json"; cp "$T/acct.md" "$H/.cca/accounts.json"; cp -p "$T/cnf.md" "$CNF"
# 用户在 OpenClash 的配置里把 cca 写的「Office」换成了自己的（去掉记号、换了服务器）：同名不同的节点不写，用它的端口断开（不换出口）
"$TESTBIN" text-replace "$SRC" --once $'  - name: Office # cca\n' $'  - name: Office\n' 'server: 198.51.100.10' 'server: 192.0.2.77'
oc_restart; cp "$SRC" "$T/src.cu3"
out=$(run cca router sync -y 2>&1); rc=$?; out2=$(run cca router status 2>&1)
ok "配置文件里有同名、却不是同一个节点（用户自己的）：不写、不改用户的，用它的端口宁可断开（REJECT）；cca router status 说为什么" 'cmp -s "$SRC" "$T/src.cu3" && [ "$(sel "CCA-$cs")" = REJECT ] && grep -q "槽位 $cs 的「Office」和账号要的自定义节点不是同一个" "$R/tmp/cca-router.log" && printf "%s" "$out2" | grep -q "自定义节点「Office」和这里的同名节点不是同一个，没有写"'
out=$(run cca node rm Office 2>&1); rc=$?
ok "cca node rm：还有账号在用时不删" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "还有账号在用「Office」"'
# 还原：路由器、config.json、账号表、内置代理的目录（自定义节点、下载的内核）回到这一节开头
rm -rf "$R" "$H/.cca/core"; cp -R "$T/router.snap2" "$R"; cp "$T/config.snap2" "$H/.cca/config.json"; cp "$T/accounts.snap2" "$H/.cca/accounts.json"
[ ! -d "$T/core.snap2" ] || cp -Rp "$T/core.snap2" "$H/.cca/core"

fi
if sect 11b3c after 11b2 with swift; then
# 11b3c. 设备统计、记下的 API key、折合金额、远程会话的配对：Team 给的账号经这个 Team 的同步服务器和别的设备同步（「阁楼组」：真的
#        辅助程序的 team-server --mode team，ttl 是 STTL 秒，开着中转和网页端）。alice 是阁楼组给的：经 cca 用的时候这台 Mac 在后台起一个
#        上报进程，把开着的会话报给服务器；cca devices 问服务器这个账号连着哪些设备。另一台设备 dan-air 是照 server/README.md 独立实现的
#        那一头（拿管理员给的邀请加入）。测试里的会话没有终端：在跑就算在用。这一节结束时这台 Mac 退出阁楼组、停掉服务器，配置还原
STTL=10   # 服务器这么多秒没收到上报就算离线。上报进程 60 秒才一次心跳，所以「在用」只在每次上报后的这几秒里看得到：
          # 以前是 3 秒，机器慢时（xprotectd 忙着扫新文件，cca 每次运行慢好几倍）看到在用以后再问一两次就过了
gl_upr() { gl_up --ttl "$STTL" --relay-listen 127.0.0.1:0 --web-url https://relay.example.com:18445/; }   # 网页端开着（页面是仓库里的 server/web/；cca remote pair --web 3.7.0 起给的是 App 的链接，不要它）
gl_move; gl_upr; touch "$H/.cca/teams/checked"
gl_put '{"accounts": {"claude": {"alice@example.com": "US-B"}}}'; run cca team sync >/dev/null 2>&1   # 配置里的服务器地址也换成新的
PRD="$H/.cca/presence"; ME=alice-mbp   # 这台 Mac 加入阁楼组时起的名字
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c.pop("presence", None)'   # 打开设备统计（11b2 起关着）
cp -p "$H/.cca/config.json" "$T/pres.config.json"; cp -p "$H/.cca/accounts.json" "$T/pres.accounts.json"
cp -p "$AJ" "$T/pres.aj.json"   # 下面 API key 的同步按登录身份（accountUuid）认，用完还原
dv() { run cca devices alice@example.com --json 2>/dev/null; }   # 问服务器：alice 连着哪些设备
dstate() { dv > "$T/dv.json"; "$TESTBIN" val -f "d=$T/dv.json" '",".join("%s:%s:%d" % (x["name"], x["state"], x["cli"]) for x in d["accounts"][0]["devices"])' 2>/dev/null; }   # 问到的留在 dv.json
# 等服务器上 alice 的设备变成这样。一秒左右问一次：服务器给每台设备限了流（每秒 0.5 个请求、最多攒 30 个，上报进程的上报和这里的查询
# 算在一起）。cca 还内嵌着 Python 的时候问一次就要大半秒，后面只歇 0.2 秒正好；换成辅助程序以后问一次不到 0.2 秒，还歇 0.2 秒的话
# 十几秒就把配额问光了，上报进程报不上去（请求太频繁），状态一直不变
dwait() { local i; for i in $(seq 1 60); do [ "$(dstate)" = "$1" ] && return 0; sleep 0.8; done; return 1; }
apid() { "$TESTBIN" val -f "j=$PRD/agent.json" 'j["pid"]' 2>/dev/null; }   # 上报进程的进程号
alive() { [ -n "$1" ] && kill -0 "$1" 2>/dev/null; }
out=$(gj state)
ok "_gui state：Team 给的官方账号 can.devices 为真（账号页有「设备」），第三方 API 账号没有" 'printf "%s" "$out" | jok "acct(0, \"alice@example.com\")[\"can\"][\"devices\"] is True and not any(a[\"can\"].get(\"devices\") for t in d[\"tools\"] for a in t[\"accounts\"] if a[\"kind\"] == \"api\")"'
cp -p "$H/.cca/config.json" "$T/own.cfg"; cp -p "$H/.cca/accounts.json" "$T/own.tbl"; edit_table 'j["mine@example.com"] = j["alice@example.com"]'   # 节点和 alice 的一样（一定在可选节点里）
out=$(runev cca devices mine@example.com --json); rc=$?
cp -p "$T/own.cfg" "$H/.cca/config.json"; cp -p "$T/own.tbl" "$H/.cca/accounts.json"
ok "这台设备自己的官方账号（不是 Team 给的）：不统计，说只统计 Team 给的账号、要统计怎么办（fail 事件 devices_off）" '[ $rc -ne 0 ] && [ -z "$out" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"devices_off\" and \"mine@example.com 是这台设备自己的账号：只统计 Team 给的账号\" in e[\"message\"]"'
out=$(run cca devices alice@example.com --json 2>&1); rc=$?
ok "cca devices：还没有设备经 cca 用过 alice（这台 Mac 是阁楼组里的 alice-mbp）" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"kind\"] == \"devices\" and d[\"me\"] == \"$ME\" and d[\"accounts\"][0][\"key\"] == \"alice@example.com\" and d[\"accounts\"][0][\"devices\"] == []"'
# 会话开着：上报进程在后台报（假 claude 在 hold 存在时不退出）
touch "$T/hold"; run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1 & SS1=$!
waitmark "$AD"; m1=$(marks "$AD")
dwait "$ME:in_use:1"; rc=$?; a1=$(apid)
mkdir -p "$T/guifx3"; cp "$T/dv.json" "$T/guifx3/devices.json"   # 契约测试解码的是 dwait 看到在用的那一份
out=$(run cca devices 2>&1)   # 看到在用就马上问：过了 STTL 秒（下一次心跳之前）服务器就算离线了
dvall=$(run cca devices --json 2>/dev/null); dvrc=$?   # App 的总览不写账号问全部（标出别的设备上在用的）
ok "Team 给的账号开着会话：后台的上报进程马上报给服务器（在用、1 个会话、这台 Mac 排第一）；上报进程只有一个，后台优先级" '[ $rc -eq 0 ] && alive "$a1" && ps -o command= -p "$a1" | grep -q presence-agent && [ "$(ps -o pri= -p "$a1" | tr -d " ")" -le 20 ] && dv | jok "(lambda x: x[\"me\"] is True and x[\"since_epoch\"] and x[\"last_used_epoch\"] and x[\"last_active_epoch\"])(d[\"accounts\"][0][\"devices\"][0])"'
ok "cca devices（给人看的）：每个 Team 给的账号连着哪些设备，这台 Mac 标出来" 'printf "%s" "$out" | grep -q "Claude 账号连着的设备" && printf "%s" "$out" | grep -qF "${ME}（这台 Mac）  在用 · 命令行里 1 个会话"'
ok "cca devices --json 不写账号（App 的总览用它）：经服务器同步的账号都在，这台 Mac 在用" '[ $dvrc -eq 0 ] && printf "%s" "$dvall" | jok "d[\"kind\"] == \"devices\" and any(a[\"key\"] == \"alice@example.com\" and a[\"devices\"][0][\"me\"] is True and a[\"devices\"][0][\"state\"] == \"in_use\" for a in d[\"accounts\"])"'
touch "$T/hold"; run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1 & SS2=$!
waitmark "$AD" 2
dwait "$ME:in_use:2"; rc=$?
ok "又开一个会话：同一个上报进程马上报 2 个（账号目录里的登记一变就醒，不用等心跳）" '[ $rc -eq 0 ] && [ "$(apid)" = "$a1" ]'
m2=$(marks "$AD" | grep -vx "$m1"); t2=$(pgrep -P "$m2")
kill -KILL "$m2"
dwait "$ME:in_use:1"; rc=$?
ok "cca 被 kill -9（来不及删登记）：上报进程看到它退出，马上改报 1 个" '[ $rc -eq 0 ]'
kill -KILL "$a1"; sleep 4   # dwait 接着等到过了 STTL 秒；服务器回的 seen_age 是取整的秒数，所以下面比 STTL - 1
dwait "$ME:offline:1"; rc=$?
ok "上报进程被 kill -9（就像这台 Mac 睡着了、断网了）：服务器 ttl 秒收不到心跳，算离线（最后看到时开着 1 个会话）" '[ $rc -eq 0 ] && dv | jok "d[\"accounts\"][0][\"devices\"][0][\"seen_epoch\"] < d[\"generated_epoch\"] - $((STTL - 1))"'
run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1 & SS3=$!
dwait "$ME:in_use:2"; rc=$?; a2=$(apid)
ok "再启动一次：上报进程重新起来，报全部开着的（2 个）" '[ $rc -eq 0 ] && alive "$a2" && [ "$a2" != "$a1" ]'
rm -f "$T/hold"; wait "$SS1" "$SS3" 2>/dev/null; for i in $(seq 1 30); do alive "$t2" || break; sleep 0.1; done
dwait "$ME:none:0"; rc=$?
for i in $(seq 1 30); do alive "$a2" || break; sleep 0.1; done
ok "会话都关了：马上报“没在用”（留着上次使用），上报进程自己退出，这台 Mac 上不再有它" '[ $rc -eq 0 ] && ! alive "$a2" && dv | jok "d[\"accounts\"][0][\"devices\"][0][\"last_used_epoch\"] is not None"'
ok "上报不经账号的出口：直连（钉住证书公钥），不经路由器和本机 Clash" '! grep -q "127.0.0.1:$GLPORT" curl.log 2>/dev/null'
AK=$("$TESTBIN" val -f "j=$H/.cca/accounts.json" 'next(k for k, v in j.items() if isinstance(v, dict))')
out=$(runev cca devices "$AK" --json); rc=$?
ok "第三方 API 账号：不统计（说只统计官方账号），fail 事件 devices_off" '[ $rc -ne 0 ] && [ -z "$out" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"devices_off\" and \"是第三方 API 账号：只统计官方账号\" in e[\"message\"]"'
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" 'c["presence"]=False'
out=$(runev cca devices alice@example.com --json); rc=$?
touch "$T/hold"; run CCA_TTY="$(ans)" cca @alice --version >/dev/null 2>&1 & SS4=$!
waitmark "$AD"; sleep 1; a3=$(apid)
out2=$(gj state)
ok "config.json 里写着 \"presence\": false：这台 Mac 不报告（没起上报进程）、也不查，账号页没有「设备」" '[ $rc -ne 0 ] && evq "e[\"code\"] == \"devices_off\" and \"关掉了设备统计\" in e[\"message\"]" && ! alive "$a3" && printf "%s" "$out2" | jok "acct(0, \"alice@example.com\")[\"can\"][\"devices\"] is False"'
rm -f "$T/hold"; wait "$SS4" 2>/dev/null; cp -p "$T/pres.config.json" "$H/.cca/config.json"
gl_down
out=$(runev cca devices alice@example.com --json); rc=$?
ok "服务器连不上：退出码 1，fail 事件 devices_unavailable 说连不上 Team 的同步服务器" '[ $rc -ne 0 ] && evq "e[\"code\"] == \"devices_unavailable\" and \"连不上 Team 的同步服务器（127.0.0.1:${GLPORT}）\" in e[\"message\"]"'
gl_upr
ok "服务器重启后照样认得这台设备、记得上次使用" '[ "$(dstate)" = "$ME:none:0" ]'
gl_down; mkdir -p "$GLD/real"; mv "$GLD/cert.pem" "$GLD/key.pem" "$GLD/real/"; tm_cert "$GLD"; gl_upr   # 同一个地址上换了一张证书（像被人冒充）
out=$(runev cca devices alice@example.com --json); rc=$?
gl_down; mv "$GLD/real/cert.pem" "$GLD/real/key.pem" "$GLD/"; gl_upr
ok "服务器的证书不是加入时钉住的那张（被冒充）：不发请求，说清楚" '[ $rc -ne 0 ] && evq "e[\"code\"] == \"devices_unavailable\" and \"钉住的指纹对不上\" in e[\"message\"]"'
# 另一台设备 dan-air：管理员给它发邀请（它也用 alice），它照文档加入阁楼组、用自己在 Team 里的密钥和服务器说话
ssh-keygen -q -t ed25519 -N '' -C dan-air -f "$T/dan" </dev/null >/dev/null 2>&1
DANS=$(printf '7d%.0s' $(seq 1 16))
DLINK=$(tm_spec put "$GLROOT" "$GLPORT" "$GLURL" "$GLPIN" "$DANS" 1 阁楼组 '{"accounts": {"claude": {"alice@example.com": "US-B"}}}')
dj=$(tm_spec join "$DLINK" "$T/dan" "$GLPORT" dan-air); rc=$?
ok "（准备）管理员邀请 dan-air（也给它 alice），它照文档加入「阁楼组」、取到自己的配置" '[ $rc -eq 0 ] && printf "%s" "$dj" | jok "d[\"accounts\"] == {\"claude\": {\"alice@example.com\": \"US-B\"}}"'
# 记下的 API key 同步给登录了 alice 的其他设备：dan-air 也登录着 alice（身份 u-alice-0001：真的 accountUuid 是 UUID，cca 只认 8 个字符以上的），照 server/README.md 写的格式解开、封好，用自己
# 在 Team 里的密钥和服务器交换（盐是阁楼组的配置里的）。这台 Mac 记下、删掉后马上在后台同步；之后的 cca _key-sync force 是同一件事，测试里直接跑
dkey() {   # dkey get | junk | put KEY|- 时间：dan-air 取 alice 现在的（打印 JSON；none：没有；bad：认证不过）/ 传一份伪造的 / 传一份
	"$TESTBIN" spec dkey "$T/dan" "$GLPORT" "$@"   # 照 server/README.md 的格式独立实现的（tests/kit/spec.rs，不用 cca 的代码）
}
dkval() { dkey get | "$TESTBIN" val -t s=- 'd=s.strip(); json.loads(d)["key"] if d.startswith("{") else d'; }   # 服务器上 alice 现在的 key（None：删掉了）
dkwait() { local i; for i in $(seq 1 40); do [ "$(dkval)" = "$1" ] && return 0; sleep 0.5; done; return 1; }   # 后台的同步是 background 优先级：最多等 20 秒
setoa "$AJ" accountUuid=u-alice-0001
KS1="sk-ant-api03-REGRESSshare$(printf 'a%.0s' $(seq 1 20))"; KS2="sk-ant-api03-REGRESSdan$(printf 'b%.0s' $(seq 1 24))"
out=$(run CCA_TTY="$(ans "$KS1")" cca key alice 2>&1); rc=$?
dkwait "$KS1"; rc2=$?; L1=$(dkey get | "$TESTBIN" val -f d=- 'd["len"]' 2>/dev/null)
ok "记下 alice 的 API key（Team 给的账号、开着设备统计）：说登录了这个账号的其他设备也能看到，马上在后台加密传给服务器；dan-air 照文档的格式解得开；服务器上没有 key、邮箱、登录身份（600）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "登录了这个账号的其他设备也能看到" && [ $rc2 -eq 0 ] && [ "$(stat -f %Lp "$GLD/keys.json")" = 600 ] && ! grep -q "REGRESSshare\|example.com\|u-alice" "$GLD/keys.json" && [ "$(stat -f %Lp "$PRD/team.$GLTID.keys.json")" = 600 ] && ! grep -q "REGRESSshare" "$PRD/team.$GLTID.keys.json"'
out=$(gj state)
ok "_gui state：alice 记下的 key 会同步（shared），这台 Mac 自己记下的没有来源、有记下的时间；第三方 API 账号不同步" 'printf "%s" "$out" | jok "(lambda k: k[\"shared\"] is True and k[\"saved\"] and k[\"from_device\"] is None and k[\"saved_epoch\"] > d[\"generated_at\"] - 300 and k[\"sync_error\"] is None)(acct(0, \"alice@example.com\")[\"api_key\"]) and not any(a[\"api_key\"][\"shared\"] for t in d[\"tools\"] for a in t[\"accounts\"] if a[\"kind\"] == \"api\")"'
dkey put "$KS2" "$("$TESTBIN" val -f "j=$H/.cca/config.json" -s "a2=$AAID" 'j["key_hints"][a2]["at"] + 0.5')"; rc=$?   # 比这台 Mac 记下的晚半秒（不用将来的时间：之后在这台 Mac 上删掉，删掉的那一下才是新的）
run cca _key-sync force >/dev/null 2>&1
v=$(run cca key alice --show 2>/dev/null); out=$(gj state); printf "%s" "$out" > "$T/guifx3/state_keys.json"
ok "dan-air 换了一把（比这台 Mac 记下的新）：同步后这台 Mac 的钥匙串里换成它（--show 给新的），_gui state 说是从 dan-air 同步来的" '[ $rc -eq 0 ] && [ "$v" = "$KS2" ] && [ "$(cat "$T/keychain/cca-ref-$AAID/reference")" = "$KS2" ] && printf "%s" "$out" | jok "(lambda k: k[\"from_device\"] == \"dan-air\" and k[\"saved\"] and k[\"hint\"] == \"sk-ant-…bbbb\")(acct(0, \"alice@example.com\")[\"api_key\"])"'
dkey junk; run cca _key-sync force >/dev/null 2>&1
ok "服务器上的被换成认证不过的（伪造的、坏了）：这台 Mac 不认，把自己的传回去" '[ "$(cat "$T/keychain/cca-ref-$AAID/reference")" = "$KS2" ] && [ "$(dkval)" = "$KS2" ]'
out=$(run CCA_TTY="$(ans y)" cca key alice --forget 2>&1); rc=$?
dkwait None; rc2=$?; L2=$(dkey get | "$TESTBIN" val -f d=- 'd["len"]' 2>/dev/null)
ok "cca key alice --forget：说登录了这个账号的其他设备上的也会删掉；删掉也同步（dan-air 解开是删除，密文和 key 一样长）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "其他设备上的也会删掉" && [ $rc2 -eq 0 ] && [ ! -e "$T/keychain/cca-ref-$AAID" ] && [ -n "$L1" ] && [ "$L1" = "$L2" ]'
dkey put "$KS2" "$("$TESTBIN" val 'time.time()')"
v=$(run cca key alice --show 2>/dev/null); rc=$?
ok "这台 Mac 上没有、dan-air 又记下了：cca key alice --show 先同步一次再给（App 的「显示」「复制」同样）" '[ $rc -eq 0 ] && [ "$v" = "$KS2" ]'
# 折合金额经服务器交换：各台设备只写自己的那一份，密文（3.6.6 起密钥整个 Team 共用，只由盐派生，标签是 cca-cost-v2；认证里带着账号摘要和设备指纹）。
# 会话记录和 10g.cost 的一样：alice 在这台 Mac 上 4 次请求、折合 0.026 美元，dave（ChatGPT）0.053，认不出是谁的 0.006。dan-air 照
# server/README.md 写的格式封好、解开
dcost() {   # dcost get | put 时间 美元：dan-air 解开这台 Mac 传的 alice 的那一份（打印 JSON；none：没有；bad：认证不过；明文没补齐到 1024 字节的整数倍时出错）/ 传自己的那一份
	# 照 server/README.md 的格式独立实现的（tests/kit/spec.rs，不用 cca 的代码）。oget / oput：认不出是哪个账号的那一份（3.6.8 起：固定的账号摘要，同一把密钥）
	"$TESTBIN" spec dcost "$T/dan" "$GLPORT" "$H/.cca/teams/$GLTID/id_ed25519.pub" "$@"
}
costlog "$H" init dave "$DD/codex/auth.json"; costlog "$H" more
out=$(run cca cost sync --now --json 2>/dev/null </dev/null); rc=$?
ok "cost sync --now --json：开了设备统计、alice 是 Team 给的：加密传给服务器（服务器上没有邮箱、登录身份、金额，600）" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"sync\"][\"state\"] == \"ok\" and isinstance(d[\"sync\"][\"checked_epoch\"], float)" && [ "$(stat -f %Lp "$GLD/cost-slots.json")" = 600 ] && ! grep -q "example.com\|u-alice\|26000" "$GLD/cost-slots.json"'
v=$(dcost get)
ok "dan-air 照文档的格式解得开这台 Mac 传的（密钥只由 Team 的盐派生，不用登录 alice）：4 次请求、折合 0.026 美元，按模型的也在，明文补齐到 1024 字节的整数倍" 'printf "%s" "$v" | jok "d == {\"usd\": 0.026, \"requests\": 4, \"name\": \"$ME\", \"models\": [\"claude-new-9\", \"claude-opus-5-5\", \"claude-sonnet-5-4\"]}"'
v=$(dcost oget)
ok "认不出是哪个账号的那一份（3.6.8 起）也传了：固定的账号摘要、同一把密钥，dan-air 解得开：1 次请求、折合 0.006 美元，按模型的也在" 'printf "%s" "$v" | jok "d == {\"usd\": 0.006, \"requests\": 1, \"name\": \"$ME\", \"models\": [\"claude-opus-5-5\"]}"'
dcost put "$("$TESTBIN" val 'time.time() - 86400')" 2.5; rc=$?
run cca cost sync --now --json >/dev/null 2>&1 </dev/null; out=$(gj state); printf '%s' "$out" > "$T/guifx3/state_cost_sync.json"
ok "dan-air 传了自己的那一份（2.5 美元）：同步后 alice 有两台设备（这台在前），合计 2.526 美元（全部账号 2.579：还有 dave 的 Codex；这台设备认不出是谁的 0.006 不算），同步好了" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "(lambda a: [(x[\"name\"], x[\"me\"], x[\"revoked\"]) for x in a[\"devices\"]] == [(\"$ME\", True, False), (\"dan-air\", False, False)] and a[\"summary\"][\"days_usd\"] == 2.526 and a[\"sync\"][\"state\"] == \"ok\" and isinstance(a[\"sync\"][\"checked_epoch\"], float))(acct(0, \"alice@example.com\")[\"cost\"]) and d[\"cost_total\"][\"by_tool\"][\"claude\"][\"days_usd\"] == 2.526 and d[\"cost_total\"][\"days_usd\"] == 2.579"'
ok "cost_total.me 只算这台设备的那一份：全部账号 2.579 减去 dan-air 的 2.5 是 0.079（alice 0.026，dave 0.053）" 'printf "%s" "$out" | jok "(lambda m: m[\"days_usd\"] == 0.079 and m[\"by_tool\"][\"claude\"][\"days_usd\"] == 0.026 and m[\"by_tool\"][\"codex\"][\"days_usd\"] == 0.053 and len(m[\"days\"]) == 30)(d[\"cost_total\"][\"me\"])"'
ok "cost_total.devices（设备菜单）：这台设备在前（和 me 一样），dan-air 只用过 alice（2.5 美元，id 和账号里的一样）；各台加起来是顶层的" 'printf "%s" "$out" | jok "(lambda t, a: [(x[\"name\"], x[\"me\"], x[\"days_usd\"]) for x in t[\"devices\"]] == [(\"$ME\", True, 0.079), (\"dan-air\", False, 2.5)] and [x[\"id\"] for x in t[\"devices\"]] == [x[\"id\"] for x in a[\"devices\"]] and t[\"devices\"][1][\"by_tool\"][\"codex\"][\"days_usd\"] == 0 and abs(sum(x[\"days_usd\"] for x in t[\"devices\"]) - t[\"days_usd\"]) < 1e-9)(d[\"cost_total\"], acct(0, \"alice@example.com\")[\"cost\"])"'
ok "认不出账号的（3.6.8 起）：dan-air 还没传它的那一份（cca 太旧，或者还没同步）：unsynced 里有它，unattributed.cost 只有这台设备的，同步好了" 'printf "%s" "$out" | jok "(lambda u: [x[\"name\"] for x in u[\"unsynced\"]] == [\"dan-air\"] and [(x[\"name\"], x[\"me\"]) for x in u[\"cost\"][\"devices\"]] == [(\"$ME\", True)] and u[\"cost\"][\"summary\"][\"days_usd\"] == 0.006 and u[\"cost\"][\"sync\"][\"state\"] == \"ok\" and u[\"cost\"][\"sync\"][\"hub\"] == \"team\")(d[\"cost_total\"][\"unattributed\"])"'
dcost oput "$("$TESTBIN" val 'time.time() - 7200')" 1.5; rc=$?
run cca cost sync --now --json >/dev/null 2>&1 </dev/null; out=$(gj state); printf '%s' "$out" > "$T/guifx3/state_cost_orphan.json"
ok "dan-air 传了它认不出账号的那一份（1.5 美元）：unattributed.cost 两台设备（这台在前），合计 1.506，按模型合起来；都传了，unsynced 空了；顶层、me、设备菜单的合计都不含它（3.9.13 起；3.9.8～3.9.12 含过）" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "(lambda t, u: [(x[\"name\"], x[\"me\"]) for x in u[\"devices\"]] == [(\"$ME\", True), (\"dan-air\", False)] and u[\"summary\"][\"days_usd\"] == 1.506 and u[\"summary\"][\"requests\"] == 2 and [(m[\"model\"], m[\"days\"][\"requests\"]) for m in u[\"models\"]] == [(\"claude-opus-5-5\", 2)] and [(m[\"model\"], m[\"days\"][\"usd\"]) for m in u[\"devices\"][1][\"models\"]] == [(\"claude-opus-5-5\", 1.5)] and t[\"unattributed\"][\"unsynced\"] == [] and t[\"days_usd\"] == 2.579 and t[\"me\"][\"days_usd\"] == 0.079 and [x[\"days_usd\"] for x in t[\"devices\"]] == [0.079, 2.5])(d[\"cost_total\"], d[\"cost_total\"][\"unattributed\"][\"cost\"])"'
# 远程会话的配对（docs/dev/remote.md；服务器开着中转）：这里只测 cca remote pair / join / peers / allow / unpair 这几条命令怎么问、怎么说，
# 配对、列表、接入、加密本身在 tests/remote_relay.rs（unit 一节）。另一台机器还是 dan-air，照 server/README.md 的格式自己说话
dpair() {   # dpair join 配对码 | show 文件：dan-air 输入这台 Mac 显示的配对码 / 自己显示一个（写进文件），等对方输入。配好打印“配对编号 密钥”
	          # dpair web 配对码（DPAIR_KEY=密钥）：手机上的网页端——一把不在设备清单里的密钥输入这台 Mac 给网页端开的配对码，公钥带在请求里
	"$TESTBIN" spec dpair "${DPAIR_KEY:-$T/dan}" "$GLPORT" "$@"   # 照 server/README.md 的格式独立实现的（tests/kit/spec.rs，不用 cca 的代码）
}
out=$(runev cca remote pair 2>&1); rc=$?
out2=$(run CCA_TTY="$(ans n)" cca remote pair 2>&1); rc2=$?
ok "cca remote pair：要在终端里；先问（说清楚输入配对码的那台机器能做什么），不同意就不显示配对码" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "需要在终端里交互运行" && [ $rc2 -eq 1 ] && printf "%s" "$out2" | grep -q "那台机器可以看和操作这台机器上开着远程会话的会话" && printf "%s" "$out2" | grep -q "已取消" && ! printf "%s%s" "$out" "$out2" | grep -q "配对码：" && [ ! -e "$H/.cca/remote/peers.json" ]'
run CCA_TTY="$(ans y)" cca remote pair > "$T/rp.out" 2>&1 & RPP=$!
for i in $(seq 1 100); do grep -q "配对码：" "$T/rp.out" 2>/dev/null && break; sleep 0.1; done
RCODE=$(sed -n 's/.*配对码：\([0-9A-Z-]*\).*/\1/p' "$T/rp.out" | head -n 1)
dj=$(dpair join "$RCODE" 2>&1); rc2=$?; wait "$RPP"; rc=$?
RPID=${dj%% *}; RKEY=${dj#* }
out=$(run cca remote peers 2>&1); out2=$(run cca remote 2>&1)
ok "cca remote pair：显示配对码，dan-air 输入后配好：两边算出同一把密钥，存进钥匙串（经 security -i 的十六进制，不进命令行）；配对表里是它在 Team 里的名字，让它看和操作" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && grep -q "已经和「dan-air」配对" "$T/rp.out" && grep -q "cca remote allow dan-air view" "$T/rp.out" && [ "$(cat "$T/keychain/cca-remote-$RPID/pair")" = "$RKEY" ] && ! grep -qF "$RKEY" security.log "$T/env.log" && [ "$(stat -f %Lp "$H/.cca/remote/peers.json")" = 600 ] && ! grep -qF "$RKEY" "$H/.cca/remote/peers.json" && printf "%s" "$out" | grep -q "^${RPID:0:8}  dan-air  对方可以看和操作这台机器的会话" && printf "%s" "$out2" | grep -q "配对过 1 台机器"'
ok "配对码、密钥都没有发给服务器（它只记着是哪两台设备配了对，600）" '[ "$(stat -f %Lp "$GLD/remote.json")" = 600 ] && grep -q "\"$RPID\"" "$GLD/remote.json" && ! grep -qF "$RKEY" "$GLD"/*.json && ! grep -qF "${RCODE//-/}" "$GLD"/*.json'
out=$(run cca remote list --json 2>/dev/null </dev/null); rc=$?; printf '%s' "$out" > "$T/guifx3/remote_list.json"
ok "cca remote list --json：中转用得了（只有阁楼组的服务器：team 是它的编号），配对过的机器（配对的编号、名字、它能做什么、配对码是这台显示的、服务器上还在、不是手机、记在阁楼组的服务器上）；它上面没有会话" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"relay\"][\"available\"] is True and d[\"relay\"][\"message\"] is None and [h[\"team\"] for h in d[\"relay\"][\"hubs\"]] == [\"$GLTID\"] and d[\"errors\"] == [] and d[\"sessions\"] == [] and len(d[\"peers\"]) == 1 and (lambda p: p[\"id\"] == \"$RPID\" and p[\"short\"] == \"${RPID:0:8}\" and p[\"name\"] == \"dan-air\" and p[\"incoming\"] == \"control\" and p[\"shown\"] is True and p[\"state\"] == \"ok\" and p[\"web\"] is False and p[\"team\"] == \"$GLTID\" and isinstance(p[\"paired_epoch\"], (int, float)))(d[\"peers\"][0])"'
ok "cca remote list --local --json：不问服务器，配对的状态是 unknown" 'run cca remote list --local --json 2>/dev/null </dev/null | jok "d[\"peers\"][0][\"state\"] == \"unknown\" and d[\"errors\"] == []"'
out=$(runev cca remote allow "$RPID" none 2>&1); rc=$?
ok "界面 App 改对方能做什么（按配对的编号，不问）：result 事件 remote_updated 带着那句话" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"remote_updated\" and \"不能接入这台机器了\" in e[\"message\"]" && run cca remote list --local --json 2>/dev/null </dev/null | jok "d[\"peers\"][0][\"incoming\"] == \"none\""'
out=$(runev cca remote allow "${RPID%????}0000" view 2>&1); rc=$?
ok "没有这个配对：fail 事件说原因，配对表不动" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and \"没有\" in e[\"message\"]" && run cca remote list --local --json 2>/dev/null </dev/null | jok "d[\"peers\"][0][\"incoming\"] == \"none\""'
out=$(run cca remote allow dan-air view 2>&1); rc=$?
out2=$(run cca remote allow dan-air sideways 2>&1); rc2=$?
ok "cca remote allow：改成只让看（说清楚正操作着的会被断开）；写错了给用法" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「dan-air」只能看这台机器上的会话" && run cca remote peers 2>/dev/null | grep -q "dan-air  对方只能看这台机器的会话" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "用法：cca remote allow 名字 control|view|none"'
rm -f "$T/dan.code"; dpair show "$T/dan.code" > "$T/dan.pair" 2>&1 & DPP=$!
for i in $(seq 1 100); do [ -s "$T/dan.code" ] && break; sleep 0.1; done
out=$(run CCA_TTY="$(ans "$(tr 'A-Z' 'a-z' < "$T/dan.code")")" cca remote join 2>&1); rc=$?; wait "$DPP"; rc2=$?
RPID2=$(cut -d' ' -f1 "$T/dan.pair")
ok "cca remote join：输入 dan-air 显示的配对码（小写也行；从 stdin 交给辅助程序）；同两台机器再配一次换成新的一把密钥，以前让它做的照旧" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && printf "%s" "$out" | grep -q "已经和「dan-air」配对：这台机器可以接入它上面的会话" && [ -n "$RPID2" ] && [ "$RPID2" != "$RPID" ] && [ ! -e "$T/keychain/cca-remote-$RPID" ] && [ "$(cat "$T/keychain/cca-remote-$RPID2/pair")" = "$(cut -d" " -f2 "$T/dan.pair")" ] && run cca remote peers 2>/dev/null | grep -q "^${RPID2:0:8}  dan-air  对方只能看这台机器的会话" && ! grep -q "\"$RPID\"" "$GLD/remote.json" && grep -q "\"$RPID2\"" "$GLD/remote.json"'
out=$(run cca remote list 2>&1); rc=$?
ok "cca remote list：配对过的机器上没有会话时什么都不列（问过服务器了，没报错）" '[ $rc -eq 0 ] && [ -z "$out" ]'
out=$(run CCA_TTY="$(ans 0000-0000-0000-0000)" cca remote join 2>&1); rc=$?
ok "cca remote join：配对码不对时说清楚，配对表不动" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "没有这个配对码：输错了，或者过期了" && [ -e "$T/keychain/cca-remote-$RPID2" ]'
out=$(run cca remote unpair dan-air 2>&1); rc=$?
out2=$(run cca remote peers 2>&1)
ok "cca remote unpair：配对表、钥匙串里的密钥、服务器上的记录都删掉" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已经取消和「dan-air」的配对" && [ ! -e "$T/keychain/cca-remote-$RPID2" ] && ! grep -q "\"$RPID2\"" "$GLD/remote.json" && printf "%s" "$out2" | grep -q "还没有配对过的机器"'
# 界面 App 里配对（提问会话，PROTOCOL 9.2）：先问，再一页只显示配对码（不用回答），dan-air 输入后 cca 自己收场
sess '{"consent.remote_pair":[{"v":"y"}],"remote.pair":[null]}' -- cca remote pair > "$T/rp.out" 2>&1 & RPP=$!
RCODE=""; for i in $(seq 1 150); do RCODE=$("$TESTBIN" run -s "a1=$T/ev.jsonl" '[print(e["fields"][0]["value"]) for e in (json.loads(l) if l.strip() else {} for l in open(a1)) if e.get("q") == "remote.pair"]' 2>/dev/null); [ -n "$RCODE" ] && break; sleep 0.1; done
dj=$(dpair join "$RCODE" 2>&1); rc2=$?; wait "$RPP"; rc=$?
cp "$T/ev.jsonl" "$T/guifx3/prompts_remote_pair.jsonl"
ok "界面 App 里显示配对码：同意当场问，配对码在一页只显示的字段里（不用回答），对方输入后 result 事件 remote_paired" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && [ "$(asks)" = "consent.remote_pair remote.pair" ] && printf "%s" "$RCODE" | grep -Eq "^[0-9A-Z]{4}(-[0-9A-Z]{4}){3}$" && evq "e.get(\"q\") == \"remote.pair\" and [(f[\"id\"], f[\"kind\"]) for f in e[\"fields\"]] == [(\"code\", \"code\")]" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"remote_paired\" and \"「dan-air」\" in e[\"message\"]" && ! grep -qF "$RCODE" "$T/rp.out" && [ -e "$T/keychain/cca-remote-${dj%% *}" ]'
# 和手机配对（cca remote pair --web，docs/dev/ios.md）：手机不是 Team 里的设备，是一把不在名单里的密钥（照 server/README.md「手机（访客）」自己说话）。
# 先把上一个配对的结果留着（dj），这一段用自己的变量。服务器按设备限流（每秒 0.5 个、最多攒 30 个），上面配对的那些把这台 Mac 的
# 配额用得差不多了：先重启它（状态文件留着，记下的配对都在），配额从头算
gl_down; gl_upr
ssh-keygen -q -t ed25519 -N '' -C phone -f "$T/phone" >/dev/null 2>&1
out=$(run CCA_TTY="$(ans y)" cca remote pair --phone 2>&1); rc3=$?
sess '{"consent.remote_pair":[{"v":"y"}],"remote.pair_web":[null]}' -- cca remote pair --web > "$T/rpw.out" 2>&1 & RPP=$!
WCODE=""; for i in $(seq 1 150); do WCODE=$("$TESTBIN" run -s "a1=$T/ev.jsonl" '[print(e["fields"][1]["value"]) for e in (json.loads(l) if l.strip() else {} for l in open(a1)) if e.get("q") == "remote.pair_web"]' 2>/dev/null); [ -n "$WCODE" ] && break; sleep 0.1; done
[ -n "$WCODE" ] || kill "$RPP" 2>/dev/null   # 没等到那一页（出毛病了）：别让下面干等到配对码过期
wj=$(DPAIR_KEY="$T/phone" dpair web "$WCODE" 2>&1); rc2=$?; wait "$RPP"; rc=$?
cp "$T/ev.jsonl" "$T/guifx3/prompts_remote_pair_web.jsonl"
out2=$(run cca remote list --json 2>/dev/null </dev/null); printf '%s' "$out2" > "$T/guifx3/remote_list_web.json"
ok "界面 App 里和手机配对（cca remote pair --web）：同意的范围是 web；一页里是给 iPhone 上的 App 扫的链接（kind 是 qr，cca-remote://，带着服务器的地址、配对码和 Team 的名字）和配对码，都不用回答；不在 Team 的名单里的密钥输入配对码后配好，配对表里记着它是手机、让它看和操作；参数写错给用法" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && [ $rc3 -ne 0 ] && printf "%s" "$out" | grep -q "用法：cca remote pair \[--web\]" && [ "$(asks)" = "consent.remote_pair remote.pair_web" ] && evq "e.get(\"q\") == \"consent.remote_pair\" and \"那台手机可以看和操作\" in e[\"fields\"][0][\"detail\"]" && evq "e.get(\"q\") == \"remote.pair_web\" and [(f[\"id\"], f[\"kind\"]) for f in e[\"fields\"]] == [(\"url\", \"qr\"), (\"code\", \"code\")] and e[\"fields\"][0][\"value\"].startswith(\"cca-remote://pair?v=1&u=https%3A%2F%2F127.0.0.1%3A\") and (\"&c=\" + e[\"fields\"][1][\"value\"].replace(\"-\", \"\") + \"&\") in e[\"fields\"][0][\"value\"] and e[\"fields\"][0][\"value\"].endswith(\"&t=%E9%98%81%E6%A5%BC%E7%BB%84\")" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"remote_paired\" and \"「phone」\" in e[\"message\"]" && printf "%s" "$out2" | "$TESTBIN" check -f d=- "p = [x for x in d[\"peers\"] if x[\"name\"] == \"phone\"]; len(p) == 1 and p[0][\"web\"] is True and p[0][\"incoming\"] == \"control\" and p[0][\"state\"] == \"ok\"" && grep -q "\"guests\"" "$GLD/remote.json" && [ -e "$T/keychain/cca-remote-${wj%% *}" ]'
# 配好了手机就在后台放一轮这台 Mac 上账号的状态（cca _remote-status，docs/dev/remote.md「手机上的账号」）：它也在问服务器，等它放完再往下
WPID="${wj%% *}"; for i in $(seq 1 100); do grep -q '"put"' "$H/.cca/remote/status.json" 2>/dev/null && break; sleep 0.1; done
ok "配好了手机：在后台给它放一轮这台 Mac 上账号的状态（cca _remote-status），服务器收下了；这台 Mac 记着的（remote/status.json，600）只有摘要和时间，没有邮箱" '"$TESTBIN" check -f "j=$H/.cca/remote/status.json" "j[\"pids\"][\"$WPID\"][\"put\"] > 0" && [ "$(stat -f %Lp "$H/.cca/remote/status.json")" = 600 ] && ! grep -q "example.com" "$H/.cca/remote/status.json"'
# 放给手机的账号状态里「装没装」照 bash 找到的说（gui_env 交给辅助程序的快照，和 _gui state 一样）：以前后台的 _remote-status 没带上，
# 手机上说那台电脑没装 Claude App、没装命令。手机那一头照 server/README.md 自己解开（cca-test spec dstatus）
out=$("$TESTBIN" spec dstatus "$T/phone" "$GLPORT" "$WPID" "${wj#* }" 2>&1); rc=$?
ok "放给手机的账号状态照这台 Mac 找到的说装没装：Claude 账号不说没装 Claude App、没装 claude 命令（后台的 _remote-status 经 gui_env 带上 bash 找到的）" '[ $rc -eq 0 ] && printf "%s" "$out" | "$TESTBIN" check -f d=- "a = [x for x in d[\"accounts\"] if x[\"tool\"] == \"claude\" and x[\"kind\"] == \"oauth\"]; len(a) > 0 and all(x.get(\"why\", {}).get(\"app\") != \"app_missing\" and x.get(\"why\", {}).get(\"cli\") != \"tool_missing\" for x in a)"'
# 远程启动（docs/dev/launch.md）：模板（cca remote template）、让配对的设备能用模板新建会话（cca remote allow 名字 launch on，先同意）、等它来的
# 后台进程（macOS 上是用户的 LaunchAgent：假的 launchctl 照 launchd 那样起它，它连着阁楼组的服务器）。手机怎么起会话、启动器拒绝什么在
# tests/remote_launch.rs、tests/ios_kit.rs（unit 一节）；这里测命令行这一层。lal：这台机器上的配对、启动器（--local：不问服务器，它按设备限流）
LAF="$H/Library/LaunchAgents/local.cca.remote-launcher.plist"; LAG="gui/$(id -u)/local.cca.remote-launcher"; LAP="$T/launchd/gui.local.cca.remote-launcher.pid"
DPID="${dj%% *}"
lal() { run cca remote list --local --json 2>/dev/null </dev/null; }
la_up() { local i; for i in $(seq 1 100); do run cca remote launcher 2>/dev/null | grep -q "后台进程：在运行" && return 0; sleep 0.1; done; return 1; }
out=$(run cca remote template 2>&1); rc=$?
ok "cca remote template：还没有模板时说怎么加" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "还没有模板（加一个：cca remote template add）"'
mkdir -p "$H/work"
out=$(run CCA_TTY="$(ans "修 bug" "" "$H/work")" cca remote template add -- --model opus 2>&1); rc=$?
LT1=$(printf '%s' "$out" | sed -n 's/.*（编号 \([0-9a-f]\{8\}\)）.*/\1/p')
ok "cca remote template add：没写的在终端里问（名字、工具——默认 claude、文件夹；账号不问：起会话时挑；Team 不问：模板不分 Team），-- 后面的是模板的参数；说编号，还没有配对的设备能用时说怎么打开；存在 remote/templates.json（600）" '[ $rc -eq 0 ] && [ -n "$LT1" ] && printf "%s" "$out" | grep -q "已存好模板「修 bug」（编号 ${LT1}）" && ! printf "%s" "$out" | grep -q "归属" && printf "%s" "$out" | grep -q "cca remote allow 配对的名字 launch on" && [ "$(stat -f %Lp "$H/.cca/remote/templates.json")" = 600 ] && "$TESTBIN" check -f "j=$H/.cca/remote/templates.json" "[\"team\" in t for t in j[\"templates\"]] == [False]"'
out=$(runev cca remote template add --name 审代码 --tool claude --account alice@example.com --dir "$H/work" --team 没有这个组 -- --permission-mode plan 2>&1); rc=$?
LT2=$(run cca remote template list --json 2>/dev/null </dev/null | "$TESTBIN" val -f d=- '[t["id"] for t in d["templates"] if t["name"] == "审代码"][0]' 2>/dev/null)
ok "界面 App 存模板（都给全，不问）：result 事件 remote_updated；3.7.9 及以前的 App 还给 --account、3.7.12～3.9.0 的还给 --team（这台机器不在的也一样）：收下、不存（账号起会话时挑，模板不分 Team）" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"remote_updated\" and \"审代码\" in e[\"message\"]" && [ -n "$LT2" ] && [ "$LT2" != "$LT1" ] && ! grep -q "alice" "$H/.cca/remote/templates.json" && ! grep -q "\"team\"" "$H/.cca/remote/templates.json"'
out=$(runev cca remote template add --name 打印 --tool claude --dir "$H/work" -- -p hi 2>&1); rc=$?
out2=$(runev cca remote template add --name 别的 --tool vim --dir "$H/work" -- 2>&1); rc2=$?
out3=$(runev cca remote template add --name 别的 --tool claude --dir "$H/no-such-dir" -- 2>&1); rc3=$?
ok "模板只能起交互的会话（-p 这类跑完就退出的不行）、工具只能是 claude / codex / agy、文件夹要已经在：说原因，什么都不存" '[ $rc -ne 0 ] && [ $rc2 -ne 0 ] && [ $rc3 -ne 0 ] && printf "%s" "$out" | grep -q "模板只能起交互的会话" && printf "%s" "$out2" | grep -q "工具只能是 claude、codex、agy" && printf "%s" "$out3" | grep -q "没有这个文件夹" && [ "$(run cca remote template list 2>/dev/null | grep -c .)" = 2 ]'
out=$(runev cca remote template add --name 审代码 --tool claude --dir "$H/work" --replace "$LT2" --effort high --fast off -- --permission-mode plan --model sonnet 2>&1); rc=$?
out2=$(run cca remote template 2>&1)
ok "--replace 编号：改那一个（编号、位置不变）；cca remote template 一行一个（编号、名字、工具、文件夹、参数、另外设的思考强度这些——3.9.5 起），还没有配对的设备能用时说怎么打开" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已存好模板「审代码」（编号 ${LT2}）" && printf "%s" "$out2" | sed -n 1p | grep -q "^${LT1}  修 bug  Claude Code  ~/work  --model opus$" && printf "%s" "$out2" | sed -n 2p | grep -q "^${LT2}  审代码  Claude Code  ~/work  --permission-mode plan --model sonnet  思考强度 high · 快速模式 关$" && printf "%s" "$out2" | grep -q "还没有配对的设备能用它们"'
want="--model opus --append-system-prompt '说中文，别改测试' ''"
out=$(runev cca remote template add --name 一行 --tool claude --dir "$H/work" --args-line "$want" 2>&1); rc=$?
LT3=$(run cca remote template list --json 2>/dev/null </dev/null | "$TESTBIN" val -f d=- '[t["id"] for t in d["templates"] if t["name"] == "一行"][0]' 2>/dev/null)
la_line=$(run cca remote template list --json 2>/dev/null </dev/null | "$TESTBIN" val -f d=- '[t["args_line"] for t in d["templates"] if t["name"] == "一行"][0]' 2>/dev/null)
out2=$(runev cca remote template add --name 一行二 --tool claude --dir "$H/work" --args-line "--append-system-prompt '说中文" 2>&1); rc2=$?
out3=$(runev cca remote template add --name 一行三 --tool claude --dir "$H/work" --args-line "--model opus" -- --model opus 2>&1); rc3=$?
ok "--args-line（界面 App 用它）：照 shell 的写法写成的一行，cca 拆成一项一项（单引号里的原样，'' 也是一项）；list --json 的 args_line 是同一种写法，拆回去是原样；拆不开说原因，和 -- 只能用一种：都不存" '[ $rc -eq 0 ] && [ -n "$LT3" ] && [ "$la_line" = "$want" ] && run cca remote template list --json 2>/dev/null </dev/null | jok "[t[\"args\"] for t in d[\"templates\"] if t[\"name\"] == \"一行\"] == [[\"--model\", \"opus\", \"--append-system-prompt\", \"说中文，别改测试\", \"\"]] and [t[\"name\"] for t in d[\"templates\"]] == [\"修 bug\", \"审代码\", \"一行\"]" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "参数里的引号没有配对" && [ $rc3 -ne 0 ] && printf "%s" "$out3" | grep -q "用法：cca remote template"'
out=$(runev cca remote template add --name 快 --tool agy --dir "$H/work" --fast on -- 2>&1); rc=$?
out2=$(runev cca remote template add --name 快 --tool claude --dir "$H/work" --effort ultra -- 2>&1); rc2=$?
out3=$(runev cca remote template add --name 快 --tool codex --dir "$H/work" --model gpt-6.2-sol --args-line "-m gpt-6-luna" 2>&1); rc3=$?
ok "模板另外设的模型、思考强度、快速模式（3.9.5 起）不对的：说原因，什么都不存（Antigravity 没有快速模式，思考强度只认那几档，和参数里已经写了的重复）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "Antigravity 没有快速模式" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "思考强度只能是 low、medium、high、xhigh、max" && [ $rc3 -ne 0 ] && printf "%s" "$out3" | grep -q "参数里已经设了模型" && [ "$(run cca remote template list 2>/dev/null | grep -c .)" = 3 ]'
run cca remote template rm "$LT3" >/dev/null 2>&1
out=$(run cca remote template list --json 2>/dev/null </dev/null); rc=$?; printf '%s' "$out" > "$T/guifx3/remote_templates.json"
ok "cca remote template list --json（给界面 App，PROTOCOL 9.4）：模板的编号、名字、工具、文件夹（绝对路径）、参数（一项一项的、拼成的那一行）、能不能带开场白、摘要、用得了、另外设的模型、思考强度、快速模式（没设是 null，3.9.5 起）和各个工具能设的（choices：Antigravity 没有快速模式）；不分 Team（team、team_name、teams 总是 null）；账号不在模板里（account 是空的、account_key / account_name 是 null：给 3.7.9 及以前的 App）；还没有配对的设备能用：后台进程没在跑、0 台" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "d[\"kind\"] == \"remote_templates\" and [t[\"id\"] for t in d[\"templates\"]] == [\"$LT1\", \"$LT2\"] and (lambda a, b: a[\"name\"] == \"修 bug\" and a[\"tool\"] == \"claude\" and a[\"account\"] == \"\" and a[\"account_key\"] is None and a[\"account_name\"] is None and a[\"dir\"] == \"$H/work\" and a[\"args\"] == [\"--model\", \"opus\"] and a[\"args_line\"] == \"--model opus\" and a[\"line\"] is True and a[\"problem\"] is None and len(a[\"digest\"]) == 16 and b[\"args\"] == [\"--permission-mode\", \"plan\", \"--model\", \"sonnet\"] and b[\"args_line\"] == \"--permission-mode plan --model sonnet\" and b[\"digest\"] != a[\"digest\"] and (a[\"model\"], a[\"effort\"], a[\"fast\"]) == (None, None, None) and (b[\"model\"], b[\"effort\"], b[\"fast\"]) == (None, \"high\", False) and a[\"team\"] is None and b[\"team\"] is None and a[\"team_name\"] is None)(d[\"templates\"][0], d[\"templates\"][1]) and d[\"teams\"] is None and has(d[\"launcher\"], {\"running\": False, \"templates\": 2, \"peers\": 0}) and list(d[\"choices\"]) == [\"claude\", \"codex\", \"agy\"] and [d[\"choices\"][k][\"fast\"] for k in d[\"choices\"]] == [True, True, False] and d[\"choices\"][\"claude\"][\"efforts\"] == [\"low\", \"medium\", \"high\", \"xhigh\", \"max\"] and \"opus\" in d[\"choices\"][\"claude\"][\"models\"]"'
# 带着「协作」的模板（docs/dev/swarm.md「从模板开」）：圈的账号存成「工具:账号的编号」、排好，摘要连协作也算；Antigravity 的模板带不了。
# 存一份给 App 的契约测试解码，再删掉（后面照两个模板写）
swdv=$(basename "$(ls -d "$H"/.cca/codex/accounts/dave-example-com-* 2>/dev/null | head -n 1)")
out=$(runev cca remote template add --name 协作 --tool claude --dir "$H/work" --swarm-allow codex:dave@example.com --swarm-max 2 -- --model opus 2>&1); rc=$?
swtl=$(run cca remote template list --json 2>/dev/null </dev/null); printf '%s' "$swtl" > "$T/guifx3/remote_templates_swarm.json"
swtt=$(run cca remote template 2>&1)
LT4=$(printf '%s' "$swtl" | "$TESTBIN" val -f d=- '[t["id"] for t in d["templates"] if t["name"] == "协作"][0]' 2>/dev/null)
out2=$(runev cca remote template add --name 协作二 --tool agy --dir "$H/work" --swarm-allow codex:dave@example.com -- 2>&1); rc2=$?
run cca remote template rm "$LT4" >/dev/null 2>&1
ok "带着「协作」的模板（--swarm-allow、--swarm-max）：list --json 的 swarm 是圈的账号（工具:账号的编号）和上限，没带的是 null；参数一样时摘要也不一样（连协作也算）；cca remote template 那一行说协作；Antigravity 的模板带不了" '[ $rc -eq 0 ] && [ -n "$LT4" ] && [ -n "$swdv" ] && printf "%s" "$swtl" | jok "(lambda a, s: s[\"swarm\"] == {\"allow\": [\"codex:${swdv}\"], \"max\": 2} and s[\"problem\"] is None and a[\"swarm\"] is None and s[\"args\"] == a[\"args\"] and s[\"digest\"] != a[\"digest\"])(d[\"templates\"][0], [t for t in d[\"templates\"] if t[\"name\"] == \"协作\"][0])" && printf "%s" "$swtt" | grep -q "^${LT4}  协作  Claude Code  ~/work  --model opus  协作：队员用 ChatGPT .*（最多 2 个）$" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "Antigravity 当不了协作的领队" && [ "$(run cca remote template list 2>/dev/null | grep -c "协作")" = 0 ]'
out=$(runev cca remote allow "$DPID" launch on 2>&1); rc=$?
ok "cca remote allow … launch on：另一台机器（dan-air）也能打开（2026-11-27 起；3.7.6 只给手机）：一样先发同意事件（对着它的配对编号），没同意不打开" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"remote_launch\" and e[\"scope\"] == \"$DPID\" and \"「dan-air」可以用这台机器上的模板新建会话\" in e[\"detail\"] and \"用它挑的账号\" in e[\"detail\"] and \"它起的会话也不问就执行命令\" in e[\"detail\"]" && lal | jok "[p[\"launch\"] for p in d[\"peers\"] if p[\"id\"] == \"$DPID\"] == [False]" && [ ! -e "$LAF" ]'
out=$(runev cca remote allow "$WPID" launch on 2>&1); rc=$?
ok "界面 App 打开远程启动：先不打开，发一条同意事件（对着这台手机的配对编号，默认不同意；说明里是能做什么、几个模板、--dangerously-skip-permissions 这类参数也照带、要装一个后台进程）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"remote_launch\" and e[\"scope\"] == \"$WPID\" and e[\"grant\"] == \"remote_launch:$WPID\" and e[\"default\"] == \"no\" and \"现在有 2 个\" in e[\"detail\"] and \"--dangerously-skip-permissions\" in e[\"detail\"] and \"后台进程\" in e[\"detail\"]" && lal | jok "[p[\"launch\"] for p in d[\"peers\"] if p[\"id\"] == \"$WPID\"] == [False]" && [ ! -e "$LAF" ]'
out=$(run CCA_TTY="$(ans n)" cca remote allow phone launch on 2>&1); rc=$?
ok "终端里：先说清楚再问（按名字），答否不打开" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -q "打开以后，「phone」可以用这台机器上的模板新建会话" && printf "%s" "$out" | grep -q "已取消" && [ ! -e "$LAF" ]'
: > "$T/launchctl.log"
out=$(runev CCA_GRANT="remote_launch:$WPID" cca remote allow "$WPID" launch on 2>&1); rc=$?
la_up; la_rc=$?
ok "同意以后（CCA_GRANT）：打开了（result 事件 remote_updated），装上用户的 LaunchAgent（~/Library/LaunchAgents，launchctl bootstrap gui/<uid>、kickstart），launchd 起的后台进程在运行" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"remote_updated\" and \"「phone」可以用这台机器上的模板新建会话了\" in e[\"message\"]" && [ -f "$LAF" ] && grep -qx "LAUNCHCTL bootstrap gui/$(id -u) $LAF" "$T/launchctl.log" && grep -qx "LAUNCHCTL kickstart $LAG" "$T/launchctl.log" && [ "$(grep -c "^START local.cca.remote-launcher$" "$T/launchctl.log")" = 1 ] && [ $la_rc -eq 0 ]'
ok "LaunchAgent 的配置：照 cca 自己的路径运行 cca remote launcher serve，登录以后起来，出错退出了才再起（30 秒一次），PATH、LANG 是装的时候的" '"$TESTBIN" plist-json "$LAF" | jok "d[\"Label\"] == \"local.cca.remote-launcher\" and d[\"ProgramArguments\"][1:] == [\"remote\", \"launcher\", \"serve\"] and d[\"ProgramArguments\"][0].endswith(\"/cca\") and d[\"RunAtLoad\"] is True and d[\"KeepAlive\"] == {\"SuccessfulExit\": False} and d[\"ThrottleInterval\"] == 30 and d[\"EnvironmentVariables\"][\"PATH\"].startswith(\"$T/bin:\") and d[\"EnvironmentVariables\"][\"LANG\"] == \"en_US.UTF-8\""'
la_pid=$(cat "$LAP" 2>/dev/null)
out=$(run cca remote launcher 2>&1); rc=$?
out2=$(run cca remote 2>&1)
ok "cca remote launcher：哪几台配对的设备能远程启动、后台进程在运行、几个模板；cca remote 也说开着" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "远程启动开着：1 台配对的设备能用模板新建会话（phone）" && printf "%s" "$out" | grep -q "后台进程：在运行（进程号 ${la_pid}）" && printf "%s" "$out" | grep -q "模板：2 个" && printf "%s" "$out2" | grep -q "远程启动开着："'
out=$(run cca remote launcher serve 2>&1); rc=$?
out2=$(run cca remote launcher serve --if-down 2>&1); rc2=$?
ok "已经有一个在跑：cca remote launcher serve 说一句就退出，--if-down（Linux 上 cron 每 10 分钟那一行）什么都不说" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "远程启动的后台进程已经在运行了" && [ $rc2 -eq 0 ] && [ -z "$out2" ] && kill -0 "$la_pid"'
out=$(lal); printf '%s' "$out" > "$T/guifx3/remote_list_launch.json"
ok "cca remote list --json：手机那一行 launch 是 true（dan-air 的是 false）；launcher 说后台进程在跑、几个模板、几台配对的设备" 'printf "%s" "$out" | jok "[p[\"launch\"] for p in d[\"peers\"] if p[\"id\"] == \"$WPID\"] == [True] and [p[\"launch\"] for p in d[\"peers\"] if p[\"id\"] == \"$DPID\"] == [False] and has(d[\"launcher\"], {\"running\": True, \"templates\": 2, \"peers\": 1})"'
ok "界面 App 的 hello 说能远程启动（没有这个字段的旧版 cca，App 不显示模板、开关）；remote_launch_machines：配对的电脑也能打开，这台 Mac 也能用别的机器上的模板（cca remote launch --json，PROTOCOL 9.5）" 'gj hello | jok "d[\"remote_launch\"] == 1 and d[\"remote_launch_machines\"] == 1"'
: > "$T/launchctl.log"
out=$(runev CCA_GRANT="remote_launch:$WPID" cca remote allow "$WPID" launch on 2>&1); rc=$?
ok "再打开一次：LaunchAgent 没变就不换（不 bootout），在跑的后台进程不重起" '[ $rc -eq 0 ] && ! grep -q bootout "$T/launchctl.log" && ! grep -q "^START" "$T/launchctl.log" && [ "$(cat "$LAP")" = "$la_pid" ] && kill -0 "$la_pid"'
# 装的时候的 LANG 和这一次的不一样（在 App 里、ssh 进来时装的）：改别的配对（allow、unpair）不重写 LaunchAgent，只有开关远程启动才换
dinc=$(lal | "$TESTBIN" val -f d=- "[p[\"incoming\"] for p in d[\"peers\"] if p[\"id\"] == \"$DPID\"][0]" 2>/dev/null)
sed -i '' 's|<string>en_US.UTF-8</string>|<string>C</string>|' "$LAF"; laf_sum=$(cksum < "$LAF")
: > "$T/launchctl.log"
out=$(run cca remote allow "$DPID" view 2>&1); rc=$?
out2=$(run cca remote allow "$DPID" "$dinc" 2>&1); rc2=$?
ok "改别的配对能做什么（cca remote allow 别的机器 …）：照配对表装上 / 卸掉，但装着的 LaunchAgent 不重写——内容和这一次的 PATH、LANG 对不上也不 bootout（会打断正在起的会话），在跑的后台进程不动" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && [ -n "$dinc" ] && grep -q "<string>C</string>" "$LAF" && [ "$(cksum < "$LAF")" = "$laf_sum" ] && ! grep -q bootout "$T/launchctl.log" && ! grep -q "^START" "$T/launchctl.log" && [ "$(cat "$LAP")" = "$la_pid" ] && kill -0 "$la_pid"'
: > "$T/launchctl.log"
out=$(runev CCA_GRANT="remote_launch:$WPID" cca remote allow "$WPID" launch on 2>&1); rc=$?
la_up; la_rc=$?
ok "打开远程启动：LaunchAgent 的内容和这一次的对不上就换（先 bootout 再 bootstrap），后台进程重起" '[ $rc -eq 0 ] && grep -qx "LAUNCHCTL bootout $LAG" "$T/launchctl.log" && ! grep -q "<string>C</string>" "$LAF" && "$TESTBIN" plist-json "$LAF" | jok "d[\"EnvironmentVariables\"][\"LANG\"] == \"en_US.UTF-8\"" && [ "$(grep -c "^START local.cca.remote-launcher$" "$T/launchctl.log")" = 1 ] && [ $la_rc -eq 0 ]'
la_pid=$(cat "$LAP" 2>/dev/null)
out=$(run cca remote allow phone view 2>&1); rc=$?
ok "改成只让看：远程启动跟着关掉（不能操作的手机不能起会话）；没有能远程启动的手机了：LaunchAgent 卸掉（bootout、删掉配置），后台进程停了" '[ $rc -eq 0 ] && lal | jok "[p[\"launch\"] for p in d[\"peers\"] if p[\"id\"] == \"$WPID\"] == [False] and d[\"launcher\"][\"running\"] is False and d[\"launcher\"][\"peers\"] == 0" && [ ! -e "$LAF" ] && grep -qx "LAUNCHCTL bootout $LAG" "$T/launchctl.log" && ! kill -0 "$la_pid" 2>/dev/null'
out=$(run cca remote allow phone control 2>&1); rc=$?
out2=$(run cca remote allow phone launch on 2>&1 </dev/null); rc2=$?
ok "改回看和操作：远程启动不跟着回来；不在终端里、又没有同意时不打开" '[ $rc -eq 0 ] && [ $rc2 -ne 0 ] && lal | jok "[p[\"launch\"] for p in d[\"peers\"] if p[\"id\"] == \"$WPID\"] == [False]" && [ ! -e "$LAF" ]'
out=$(run CCA_TTY="$(ans y)" cca remote allow phone launch on 2>&1); rc=$?
la_up; la_rc=$?; la_pid=$(cat "$LAP" 2>/dev/null)
ok "终端里答是：打开，LaunchAgent 又装上、后台进程起来" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「phone」可以用这台机器上的模板新建会话了" && [ -f "$LAF" ] && [ $la_rc -eq 0 ] && [ -n "$la_pid" ]'
# 远程管理（docs/dev/launch.md「远程管理」）：手机让这台机器马上查用量、统计折合金额、开关远程会话和状态栏里的本次金额、改别名、排序、重置额度，同一个后台进程替它
# 运行同样的 cca 命令（手机那头怎么让它做、启动器怎么答在 tests/remote_launch.rs）；这里测开关：只给能看和操作的手机，先同意，和远程启动共用后台进程
out=$(runev cca remote allow "$DPID" manage on 2>&1); rc=$?
ok "cca remote allow … manage on：只给手机（dan-air 是电脑：说原因，不问同意、不打开）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "「dan-air」不是手机" && ! evq "e[\"ev\"] == \"consent\"" && lal | jok "[p[\"manage\"] for p in d[\"peers\"] if p[\"id\"] == \"$DPID\"] == [False]"'
out=$(runev cca remote allow "$WPID" manage on 2>&1); rc=$?
ok "界面 App 打开远程管理：先不打开，发一条同意事件（对着这台手机的配对编号，默认不同意；说明里是能做什么、重置额度每次先在手机上问、和远程启动是同一个后台进程）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"remote_manage\" and e[\"scope\"] == \"$WPID\" and e[\"grant\"] == \"remote_manage:$WPID\" and e[\"default\"] == \"no\" and \"马上查一次用量\" in e[\"detail\"] and \"每次重置都先在手机上问\" in e[\"detail\"] and \"和远程启动是同一个\" in e[\"detail\"]" && lal | jok "[p[\"manage\"] for p in d[\"peers\"] if p[\"id\"] == \"$WPID\"] == [False]"'
: > "$T/launchctl.log"
out=$(runev CCA_GRANT="remote_manage:$WPID" cca remote allow "$WPID" manage on 2>&1); rc=$?
out2=$(run cca remote launcher 2>&1)
ok "同意以后：打开了（result 事件 remote_updated）；后台进程已经在跑（远程启动的那一个）：不重装、不重起；cca remote launcher 说远程管理开着" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"remote_updated\" and \"「phone」可以在手机上管理这台机器了\" in e[\"message\"]" && ! grep -q bootout "$T/launchctl.log" && ! grep -q "^START" "$T/launchctl.log" && [ "$(cat "$LAP")" = "$la_pid" ] && kill -0 "$la_pid" && printf "%s" "$out2" | grep -q "远程管理开着：1 台手机.*（phone）"'
out=$(lal); printf '%s' "$out" > "$T/guifx3/remote_list_manage.json"
ok "cca remote list --json：手机那一行 manage 是 true（dan-air 的是 false），launcher 的 peers 只算远程启动的；hello 说有远程管理（没有这个字段的旧版 cca，App 不给「允许远程管理」）" 'printf "%s" "$out" | jok "[p[\"manage\"] for p in d[\"peers\"] if p[\"id\"] == \"$WPID\"] == [True] and [p[\"manage\"] for p in d[\"peers\"] if p[\"id\"] == \"$DPID\"] == [False] and d[\"launcher\"][\"peers\"] == 1" && gj hello | jok "d[\"remote_manage\"] == 1"'
out=$(run cca remote allow phone launch off 2>&1); rc=$?
ok "关掉远程启动、远程管理还开着：后台进程留着（不卸 LaunchAgent、不停）" '[ $rc -eq 0 ] && [ -f "$LAF" ] && kill -0 "$la_pid" && lal | jok "[[p[\"launch\"], p[\"manage\"]] for p in d[\"peers\"] if p[\"id\"] == \"$WPID\"] == [[False, True]] and has(d[\"launcher\"], {\"running\": True, \"templates\": 2, \"peers\": 0})"'
out=$(run cca remote allow phone view 2>&1); rc=$?
ok "改成只让看：远程管理也跟着关掉；一台要等的都没有了：LaunchAgent 卸掉、后台进程停了" '[ $rc -eq 0 ] && lal | jok "[p[\"manage\"] for p in d[\"peers\"] if p[\"id\"] == \"$WPID\"] == [False]" && [ ! -e "$LAF" ] && ! kill -0 "$la_pid" 2>/dev/null'
run cca remote allow phone control >/dev/null 2>&1
out=$(runev CCA_GRANT="remote_manage:$WPID" cca remote allow "$WPID" manage on 2>&1); rc=$?
la_up; la_rc=$?; la_pid=$(cat "$LAP" 2>/dev/null)
ok "只开远程管理（没有远程启动）：也装上 LaunchAgent、起来后台进程" '[ $rc -eq 0 ] && [ -f "$LAF" ] && [ $la_rc -eq 0 ] && [ -n "$la_pid" ] && lal | jok "d[\"launcher\"][\"peers\"] == 0 and d[\"launcher\"][\"running\"] is True"'
out=$(run cca remote allow phone manage off 2>&1 </dev/null); rc=$?
ok "关掉远程管理不用同意；一台要等的都没有了：卸掉、停了" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「phone」不能再在手机上管理这台机器了" && [ ! -e "$LAF" ] && ! kill -0 "$la_pid" 2>/dev/null'
out=$(runev CCA_GRANT="remote_launch:$WPID" cca remote allow "$WPID" launch on 2>&1); rc=$?
la_up; la_rc=$?; la_pid=$(cat "$LAP" 2>/dev/null)
ok "再打开远程启动（下面接着测取消配对）" '[ $rc -eq 0 ] && [ -f "$LAF" ] && [ $la_rc -eq 0 ] && [ -n "$la_pid" ]'
out=$(runev cca remote unpair "${wj%% *}" 2>&1); rc=$?
ok "取消和手机的配对：服务器上那个访客跟着删掉（它一个配对都不剩了）；它是唯一能远程启动的手机：LaunchAgent 跟着卸掉、后台进程停了" '[ $rc -eq 0 ] && [ ! -e "$T/keychain/cca-remote-${wj%% *}" ] && "$TESTBIN" check -f "j=$GLD/remote.json" "j.get(\"guests\") == {}" && [ ! -e "$LAF" ] && ! kill -0 "$la_pid" 2>/dev/null && [ "$(lal | "$TESTBIN" val -f d=- "d[\"launcher\"][\"running\"]")" = False ]'
out=$(run cca remote template rm "修 bug" 2>&1); rc=$?
out2=$(runev cca remote template rm nosuch 2>&1); rc2=$?
ok "cca remote template rm：按名字或编号删；没有这个模板时说怎么看有哪些" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已删掉模板「修 bug」" && [ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "没有叫「nosuch」的模板" && [ "$(run cca remote template list 2>/dev/null | cut -c1-8)" = "$LT2" ]'
out=$(runev cca remote unpair "${dj%% *}" 2>&1); rc=$?
ok "界面 App 取消配对（按配对的编号）：result 事件 remote_updated，钥匙串里的密钥删掉" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"remote_updated\" and \"已经取消和「dan-air」的配对\" in e[\"message\"]" && [ ! -e "$T/keychain/cca-remote-${dj%% *}" ]'
out=$(sess '{"remote.code":[{"v":"0000-0000-0000-0000"}]}' -- cca remote join 2>&1); rc=$?; cp "$T/ev.jsonl" "$T/guifx3/prompts_remote_join.jsonl"
ok "界面 App 里输入配对码：一个输入框；配对码不对是 fail 事件，说原因" '[ $rc -ne 0 ] && [ "$(asks)" = "remote.code" ] && evq "e[\"ev\"] == \"fail\" and \"没有这个配对码\" in e[\"message\"]"'
rm -f "$H/.cca/remote/peers.json" "$H/.cca/remote"/status.*; rmdir "$H/.cca/remote" 2>/dev/null   # status.*：给手机放账号的状态的那一轮留下的
tm_spec revoke "$GLROOT" "$GLPORT" "$DANS" >/dev/null   # 管理员把 dan-air 移出阁楼组
run cca cost sync --now --json >/dev/null 2>&1 </dev/null; out=$(gj state)
ok "管理员把 dan-air 移出了阁楼组：服务器删掉它传的；同步以后 alice 只剩这台设备（0.026 美元），设备菜单里也没有它" 'printf "%s" "$out" | jok "(lambda a: [(x[\"name\"], x[\"revoked\"]) for x in a[\"devices\"]] == [(\"$ME\", False)] and a[\"summary\"][\"days_usd\"] == 0.026)(acct(0, \"alice@example.com\")[\"cost\"]) and [x[\"name\"] for x in d[\"cost_total\"][\"devices\"]] == [\"$ME\"]" && ! grep -q "dan-air" "$GLD/cost-slots.json"'
# Team 的服务器按设备限流（每秒 0.5 个、最多攒 30 个）：上面配对的那些把这台 Mac 的配额用得差不多了，后面还要经它退出：
# 先重启它（状态文件留着），配额从头算
gl_down; gl_upr
if command -v swiftc >/dev/null 2>&1 && [ -f "$D/../macos/test.sh" ]; then
	ok "App 的契约测试：Swift 模型解码真实的 cca devices --json、同步来的 API key、remote list --json、配对的提问（macos/test.sh）" 'bash "$D/../macos/test.sh" "$T/guifx3" > "$T/contract3.log" 2>&1'
fi
# 退出阁楼组（11b3d 从不在任何 Team 里开始）：服务器上移除这台设备，这台设备上它的配置、同步状态都删掉；alice 是这台 Mac 本来就有的账号，留着
cp -p "$H/.cca/teams/$GLTID/id_ed25519" "$T/gl-me"; cp -p "$H/.cca/teams/$GLTID/id_ed25519.pub" "$T/gl-me.pub"   # 退出以后拿它问服务器还认不认
out=$(run CCA_TTY="$(ans y)" cca team leave 阁楼组 2>&1); rc=$?
ok "cca team leave（成员）：先问（说服务器上移除这台设备、这台设备上它的配置都删掉），退出后服务器不再认这台设备；alice（这台 Mac 本来就有的）留在账号表里（3.9.6 起退出以后接着问它删除还是保留：答案读到头是以后再说，不改）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "127.0.0.1:${GLPORT} 上的服务器移除这台设备，这台设备上「阁楼组」的配置都删掉" && printf "%s" "$out" | grep -q "已退出「阁楼组」" && printf "%s" "$out" | grep -qF "Claude 账号 alice@example.com（之前由「阁楼组」分配）" && printf "%s" "$out" | grep -qF "这个账号要删除还是保留？" && [ ! -e "$H/.cca/teams/$GLTID" ] && tblok "t[\"alice@example.com\"] == \"US-B\"" && [ "$(tm_spec get x "$T/gl-me" "$GLPORT" 2>/dev/null | cut -d" " -f1,2)" = "403 unknown_device" ]'
gl_down
cp -p "$T/pres.config.json" "$H/.cca/config.json"; cp -p "$T/pres.accounts.json" "$H/.cca/accounts.json"
cp -p "$T/pres.aj.json" "$AJ"; rm -rf "$PRD" "$T/keychain/cca-ref-$AAID"

fi
if sect 11b3d after 11b1 with swift; then
# 11b3d. Team（docs/dev/team.md）：cca team 的命令行一层（事情在辅助程序里：tests/team.rs 细测）。服务器是真的（辅助程序的 team-server --mode team）。
# 先是这台 Mac 当管理员（成员由照 server/README.md 独立实现的那一头 tm_spec 扮演），再是它当成员（管理员由它扮演）
cp "$H/.cca/accounts.json" "$T/tm-accounts.bak"; cp "$H/.cca/config.json" "$T/tm-config.bak"   # 加入 Team 以后账号表照它的配置改：这一节结束时还原
out=$(run cca team 2>&1); rc=$?
TMLS=$(run cca team ls --json | "$TESTBIN" val -f d=- 'd["teams"]')
ok "cca team：还不在任何 Team 里时说怎么加入、怎么建" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "还不在任何 Team 里" && printf "%s" "$out" | grep -q "cca team join" && [ "$TMLS" = "[]" ]'
out=$(run cca team nope 2>&1); rc=$?
ok "cca team：不认得的子命令说用法" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "cca team invite Team"'
# --- 这台 Mac 当管理员
out=$(run cca team new 书房组 --device 书房的Mac 2>&1 </dev/null); rc=$?   # stdin 不是终端：不问放进哪些账号
TMID=$(ls "$H/.cca/teams" | grep -E '^[0-9a-f]{32}$'); TMROOT=$(cut -d' ' -f1,2 "$H/.cca/teams/$TMID/root_ed25519.pub")
tmacc() { "$TESTBIN" val -f "j=$H/.cca/teams/$1/admin.json" 'json.dumps(j["config"]["accounts"], sort_keys=True)' 2>/dev/null; }   # 这个 Team 的配置里的账号
ok "cca team new：建好了，说下一步（服务器用这把根公钥运行、再 attach），提醒根密钥只在这台设备上；目录和密钥只给自己读；没有终端时不问、一个账号都不放（说怎么放）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "建好了「书房组」（${TMID:0:8}）：这台设备是它的管理员$" && printf "%s" "$out" | grep -q "往里放账号：cca team map ${TMID:0:8} 工具 邮箱 节点" && [ "$(tmacc "$TMID")" = "{}" ] && printf "%s" "$out" | grep -qF -- "--mode team --team-root '"'"'$TMROOT'"'"'" && printf "%s" "$out" | grep -q "cca team attach ${TMID:0:8}" && printf "%s" "$out" | grep -q "备份不带它" && [ "$(stat -f %Lp "$H/.cca/teams/$TMID")" = 700 ] && [ "$(stat -f %Lp "$H/.cca/teams/$TMID/root_ed25519")" = 600 ] && [ "$(stat -f %Lp "$H/.cca/teams/$TMID/admin.json")" = 600 ]'
out=$(run cca team 2>&1)
ok "cca team：列出来，还没接上服务器" 'printf "%s" "$out" | grep -qx "书房组（${TMID:0:8}）  你创建的" && printf "%s" "$out" | grep -qx "  还没接上服务器"'
out=$(run CCA_TTY="$(ans y)" cca remote pair 2>&1); rc=$?
ok "cca remote pair：唯一的 Team 还没接上服务器：先说清楚（照辅助程序说的原因），不问同意、不显示配对码" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "「书房组」还没有接上同步服务器" && ! printf "%s" "$out" | grep -q "显示配对码吗\|配对码："'
out=$(runev cca team invite 书房组 dan-air 2>&1); rc=$?
ok "还没接上服务器：发不了邀请（fail 事件 team_not_attached）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_not_attached\""'
TMA="$T/team-a"; tm_cert "$TMA"; tm_srv "$TMA" "$TMROOT"; TMAPID=$TMPID; TMAPORT=$(cat "$TMA/port"); TMAPIN=$(tm_pin "$TMA")
out=$(runev cca team attach 书房组 "https://127.0.0.1:$TMAPORT" "sha256//$(printf 'A%.0s' $(seq 1 43))=" 2>&1); rc=$?
ok "cca team attach：证书的指纹对不上：不接（fail 事件 team_pin）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_pin\""'
out=$(run cca team attach "${TMID:0:8}" "https://127.0.0.1:$TMAPORT" "$TMAPIN" 2>&1); rc=$?
ok "cca team attach：接上了，这台设备登记上去、取到了自己的配置" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "接上了 127.0.0.1:${TMAPORT}：这台设备叫 书房的Mac，现在有 1 台设备；1 台设备的配置发布了新的一版" && [ -s "$H/.cca/teams/$TMID/doc.json" ] && run cca team 2>&1 | grep -q "已同步，这台设备能用 0 个账号"'
out=$(run cca team grant 书房组 书房的Mac none 2>&1); rc=$?
ok "cca team grant：管理员自己这台不要 Team 的账号（下面加进 Team 的账号不进这台 Mac 的账号表）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "改好了：现在给这台设备的是0 个账号"'
printf '%s' '{"version": 1, "claude": {"alice@example.com": "US-A"}}' > "$T/tm-policy.json"
out=$(runev cca team import 书房组 "$T/tm-policy.json" 2>&1); rc=$?
ok "cca team import Team 文件：以前维护者的映射文件不是导出的 Team 配置：不导（fail 事件 team_file，说清楚），Team 的配置不动" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_file\"" && printf "%s" "$out" | grep -q "不是 cca team export 导出的 Team 配置" && [ "$(tmacc "$TMID")" = "{}" ]'
# Team 的节点用 JP-A、JP-B：这台 Mac 自己的节点（路由器上的 US-A…US-D）的名字 cca team node add 会避开（起成 US-A-2 这样）
out=$(run cca team node 书房组 add 'socks5://192.0.2.10:1080#JP-A' 2>&1); rc=$?; out2=$(run cca team node 书房组 add 'socks5://192.0.2.10:1081#JP-B' 2>&1); rc2=$?
out3=$(run cca team map 书房组 claude alice@example.com JP-A 2>&1); rc3=$?
run cca team map 书房组 claude bob@example.com JP-B >/dev/null 2>&1 && run cca team map 书房组 codex carol@example.com JP-A >/dev/null 2>&1; rc4=$?
TMACC0='{"claude": {"alice@example.com": "JP-A", "bob@example.com": "JP-B"}, "codex": {"carol@example.com": "JP-A"}}'
ok "cca team node add、cca team map：管理员加两个节点、三个账号（还没有设备要这些账号：各台设备的配置不变），这台 Mac 的账号表不动" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && [ $rc3 -eq 0 ] && [ $rc4 -eq 0 ] && printf "%s" "$out2" | grep -q "加上了节点「JP-B」；各台设备的配置没有变" && printf "%s" "$out3" | grep -q "改好了；各台设备的配置没有变" && [ "$(tmacc "$TMID")" = "$TMACC0" ] && [ "$(shasum < "$H/.cca/accounts.json")" = "$(shasum < "$T/tm-accounts.bak")" ]'
# cca team export / import / edit：整份导出 Team 的配置（有节点的密钥：600）、照改过的文件换掉（先说会改什么、内核校验新的节点定义、
# 问过同意、发布）。测完换回导出的那一份（下面的用例照原来的配置：别名「书房组-N」的号、节点）
tmst() {   # 这几项现在是什么：alice 走的节点、bob 走的节点、Codex 的 carol 的别名、别名锁定着没有
	"$TESTBIN" val -f "j=$H/.cca/teams/$TMID/admin.json" '" ".join([j["config"]["accounts"]["claude"].get("alice@example.com", "-"), j["config"]["accounts"]["claude"].get("bob@example.com", "-"), j["config"]["tool_aliases"].get("codex", {}).get("carol@example.com", "-"), str(j["config"].get("alias_lock", False))])' 2>/dev/null
}
tmal() { "$TESTBIN" val -f "j=$H/.cca/teams/$TMID/admin.json" 'json.dumps(j["config"]["tool_aliases"], sort_keys=True)' 2>/dev/null; }   # 各工具的别名
TMST0=$(tmst); TMAL0=$(tmal)
out=$(runev cca team export 书房组 "$T/tm-conf.json" 2>&1); rc=$?
ok "cca team export：导出了（3 个账号、2 个节点），文件只给自己读写，提醒里面有节点的密钥、说怎么导入回去（结果事件 team_exported）；各工具都列出来，照位置编的别名（Claude 的第 2 个 bob 是「书房组-2」）不写" '[ "$TMST0" = "JP-A JP-B 书房组-1 False" ] && [ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "导出了「书房组」的配置（3 个账号、2 个节点）：$T/tm-conf.json" && printf "%s" "$out" | grep -q "文件里有节点的密钥" && printf "%s" "$out" | grep -q "cca team import ${TMID:0:8} 文件" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_exported\"" && [ "$(stat -f %Lp "$T/tm-conf.json")" = 600 ] && jok "d[\"kind\"] == \"cca-team-config\" and d[\"version\"] == 1 and list(d[\"accounts\"]) == [\"claude\", \"codex\", \"agy\"] and d[\"accounts\"][\"claude\"][\"bob@example.com\"] == {\"node\": \"JP-B\"} and d[\"accounts\"][\"codex\"][\"carol@example.com\"] == {\"node\": \"JP-A\"} and d[\"accounts\"][\"agy\"] == {} and d[\"alias_lock\"] is False and d[\"install_node\"] == \"\" and [p[\"name\"] for p in d[\"nodes\"][\"proxies\"]] == [\"JP-A\", \"JP-B\"]" < "$T/tm-conf.json"'
out=$(runev cca team export 书房组 "$T/tm-conf.json" 2>&1); rc=$?; out2=$(run cca team export 书房组 "$T/tm-conf.json" --force 2>&1); rc2=$?
ok "cca team export：文件已经有了不覆盖（fail 事件 team_file），--force 覆盖" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_file\"" && printf "%s" "$out" | grep -q "已经有了：换一个文件名，或者加 --force 覆盖它" && [ $rc2 -eq 0 ]'
out=$(runev cca team import 书房组 "$T/tm-conf.json" 2>&1); rc=$?
ok "cca team import：和现在的配置一样：不问、不换（结果事件 team_imported）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「书房组」的配置和这份一样，没有要改的" && ! evq "e[\"ev\"] == \"consent\"" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_imported\""'
# 改过的一份：alice 换到 JP-B、Codex 的 carol 改名「小李」、锁定别名
sed -e '/"alice@example.com"/,/}/ s/"JP-A"/"JP-B"/' -e '/"carol@example.com"/,/}/ s/"node": "JP-A"/"node": "JP-A", "alias": "小李"/' -e 's/"alias_lock": false/"alias_lock": true/' "$T/tm-conf.json" > "$T/tm-conf-b.json"
TMSHA=$(shasum -a 256 < "$T/tm-conf-b.json" | cut -c1-16)
out=$(runev CCA_GRANT="team_config:$TMID" cca team import 书房组 "$T/tm-conf-b.json" 2>&1); rc=$?; st=$(tmst)
ok "cca team import（App 里：没有终端）：consent 事件（team_config，范围是 Team 的编号和这份文件的摘要：只同意了这个 Team 的不算；默认同意；说明里一项一句），没同意之前不换" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_config\" and e[\"scope\"] == \"$TMID:$TMSHA\" and e[\"grant\"] == \"team_config:$TMID:$TMSHA\" and e[\"default\"] == \"yes\" and e[\"question\"] == \"照这份换掉「书房组」的配置吗？\" and e[\"detail\"] == \"换节点：Claude alice@example.com：JP-A → JP-B。改别名：ChatGPT carol@example.com：书房组-1 → 小李。锁定别名（各台设备上照 Team 给的别名用，自己改不了）。\"" && [ "$st" = "$TMST0" ]'
cp "$T/tm-conf-b.json" "$T/tm-conf-b2.json"; printf ' ' >> "$T/tm-conf-b2.json"
out=$(runev CCA_GRANT="team_config:$TMID:$TMSHA" cca team import 书房组 "$T/tm-conf-b2.json" 2>&1); rc=$?; st=$(tmst)
ok "同意以后文件又改过（摘要对不上）：不换，照新的内容再发一次 consent 事件" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_config\" and e[\"scope\"] != \"$TMID:$TMSHA\"" && [ "$st" = "$TMST0" ]'
out=$(runev CCA_GRANT="team_config:$TMID:$TMSHA" cca team import 书房组 "$T/tm-conf-b.json" 2>&1); rc=$?; st=$(tmst)
ok "带着同意（CCA_GRANT）再运行：换好了、发布（结果事件 team_imported），admin.json 照文件改了" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "换好了「书房组」的配置；" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_imported\"" && [ "$st" = "JP-B JP-B 小李 True" ]'
printf '%s' '{"kind": "cca-team-config", "version": 1, "accounts": {"claude": {"alice@example.com": "JP-B"}}, "nodes": null}' > "$T/tm-conf-rm.json"
out=$(run CCA_TTY="$(ans "")" cca team import 书房组 "$T/tm-conf-rm.json" 2>&1); rc=$?; st=$(tmst)
ok "cca team import（终端里）：先列出会改什么；要去掉账号的默认答「不」：直接回车是不换" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "照这份换掉「书房组」的配置会：" && printf "%s" "$out" | grep -qF "去掉 2 个账号：Claude bob@example.com、ChatGPT carol@example.com（各台设备上移出账号列表，登录信息保留）" && printf "%s" "$out" | grep -q "节点的定义：去掉 JP-A、JP-B" && printf "%s" "$out" | grep -q "已取消" && [ "$st" = "JP-B JP-B 小李 True" ]'
sed 's/1081/1089/' "$T/tm-conf.json" > "$T/tm-conf-c.json"; echo 1089 > "$T/core/reject_text"
out=$(runev cca team import 书房组 "$T/tm-conf-c.json" 2>&1); rc=$?; st=$(tmst)
rm -f "$T/core/reject_text"
ok "cca team import：改了的节点定义内核认不出：不问、不换（fail 事件 team_file）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_file\"" && printf "%s" "$out" | grep -q "这份配置里有内核认不出的节点" && ! evq "e[\"ev\"] == \"consent\"" && [ "$st" = "JP-B JP-B 小李 True" ]'
out=$(run CCA_TTY="$(ans y)" cca team import 书房组 "$T/tm-conf.json" 2>&1); rc=$?; st=$(tmst); al=$(tmal)
ok "cca team import（终端里答 y）：换回导出的那一份（账号、别名、锁定都回到原来的）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "换节点：Claude alice@example.com：JP-B → JP-A" && printf "%s" "$out" | grep -qF "改别名：ChatGPT carol@example.com：小李 → 书房组-1" && printf "%s" "$out" | grep -q "解开别名" && [ "$(tmacc "$TMID")" = "$TMACC0" ] && [ "$st" = "$TMST0" ] && [ "$al" = "$TMAL0" ]'
# cca team edit：假的编辑器，第一次写坏（说哪里不对、问要不要重新编辑），第二次换成改过的那一份
printf '#!/bin/bash\nn=$(cat %q 2>/dev/null || echo 0); n=$((n + 1)); echo "$n" > %q\n[ "$n" = 1 ] && { echo "{" > "$1"; exit 0; }\ncp %q "$1"\n' "$T/tm-ed.n" "$T/tm-ed.n" "$T/tm-conf-b.json" > "$T/tm-editor"; chmod 755 "$T/tm-editor"; rm -f "$T/tm-ed.n"
out=$(run CCA_TTY="$(ans y y)" EDITOR="$T/tm-editor" cca team edit 书房组 2>&1); rc=$?; st=$(tmst)
ok "cca team edit：编辑器里改坏了说哪里不对、重新编辑，改好以后列出会改什么、问过再换；改的那一份（在 Team 的目录里）用完删掉" '[ $rc -eq 0 ] && [ "$(cat "$T/tm-ed.n")" = 2 ] && printf "%s" "$out" | grep -q "不是合法的 JSON" && printf "%s" "$out" | grep -qF "换节点：Claude alice@example.com：JP-A → JP-B" && printf "%s" "$out" | grep -q "换好了「书房组」的配置" && [ "$st" = "JP-B JP-B 小李 True" ] && [ ! -e "$H/.cca/teams/$TMID/edit.json" ]'
out=$(run CCA_TTY="$(ans)" EDITOR=true cca team edit 书房组 2>&1); rc=$?; st=$(tmst)
ok "cca team edit：没改就退出：说没有改动，不换、删掉那一份" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "没有改动" && [ ! -e "$H/.cca/teams/$TMID/edit.json" ] && [ "$st" = "JP-B JP-B 小李 True" ]'
out=$(sess '{}' -- cca team edit 书房组 2>&1); rc=$?
ok "cca team edit（App 的提问会话里）：要在终端里改（terminal 事件 team_edit）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"terminal\" and e[\"code\"] == \"team_edit\" and e[\"argv\"] == [\"team\", \"edit\", \"书房组\"]"'
run CCA_TTY="$(ans y)" cca team import 书房组 "$T/tm-conf.json" >/dev/null 2>&1; st=$(tmst); al=$(tmal)
ok "换回导出的那一份" '[ "$(tmacc "$TMID")" = "$TMACC0" ] && [ "$st" = "$TMST0" ] && [ "$al" = "$TMAL0" ]'
rm -f "$T/tm-conf-b.json" "$T/tm-conf-b2.json" "$T/tm-conf-c.json" "$T/tm-conf-rm.json" "$T/tm-editor" "$T/tm-ed.n"
out=$(run CLAUDECODE=1 cca team invite 书房组 dan-air 2>&1); rc=$?
ok "cca team invite：在 Claude Code 的会话里不给邀请链接（会进对话记录）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "在 Claude Code 里不显示邀请链接" && ! printf "%s" "$out" | grep -q "cca-team1\."'
: > "$T/curl.argv"; : > "$T/env.log"
TMLINK=$(run cca team invite 书房组 dan-air --accounts claude:alice@example.com 2>"$T/tm-invite.err"); rc=$?
TMK=$("$TESTBIN" spec invite-decode "$TMLINK" k 2>/dev/null)
ok "cca team invite：邀请链接打到 stdout（只这一行），说明在 stderr；那串随机数不在子进程的命令行（curl、env）里，也不落在这台 Mac 和服务器上" '[ $rc -eq 0 ] && [ "$(printf "%s\n" "$TMLINK" | wc -l | tr -d " ")" = 1 ] && [ "${TMLINK#cca-team1.}" != "$TMLINK" ] && grep -q "只显示这一次" "$T/tm-invite.err" && ! grep -q "cca-team1" "$T/tm-invite.err" && [ -n "$TMK" ] && ! grep -qF "$TMK" "$T/curl.argv" "$T/env.log" && ! grep -rqF "$TMK" "$H/.cca/teams" "$TMA/state.json"'
ssh-keygen -q -t ed25519 -N '' -C dan -f "$T/tm-dan" </dev/null >/dev/null 2>&1
out=$(tm_spec join "$TMLINK" "$T/tm-dan" "$TMAPORT" 2>&1)
ok "照文档独立实现的那一头拿这个邀请加入、验过根密钥的签名、解开：只有给它的账号和这个账号要的节点" '[ "$out" = "{\"accounts\": {\"claude\": {\"alice@example.com\": \"JP-A\"}}, \"nodes\": [\"JP-A\"], \"seq\": 1}" ]'
out=$(run cca team devices 书房组 2>&1); rc=$?
ok "cca team devices：和服务器对一遍，两台都加入了（不说第几版）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -Eq "书房的Mac（.*）：joined，建 Team 的设备，0 个账号，配置(是最新的|发布了)$" && printf "%s" "$out" | grep -Eq "dan-air（.*）：joined，1 个账号，配置(是最新的|发布了)$" && ! printf "%s" "$out" | grep -q "第 [0-9]* 版" && run cca team devices 书房组 --json | jok "d[\"kind\"] == \"team_devices\" and [x[\"state\"] for x in d[\"devices\"]] == [\"joined\", \"joined\"]"'
out=$(run cca team grant 书房组 dan-air +claude:bob@example.com 2>&1); rc=$?
ok "cca team grant：多给一个账号，发布；那一头同步到新的一版" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "改好了：现在给这台设备的是2 个账号" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  2" ]'
out=$(run cca team map 书房组 claude alice@example.com JP-B 2>&1); rc=$?
ok "cca team map：改一个账号走的节点，有这个账号的那台的配置发布新的一版" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "改好了；1 台设备的配置发布了新的一版"'
out=$(run cca team publish 书房组 2>&1); rc=$?
ok "cca team publish：没变的不重新发布" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "各台设备的配置没有变"'
out=$(run cca team alias 书房组 claude:bob@example.com 小王 2>&1); rc=$?
ok "cca team alias：改一个账号在 Team 里的别名（原来是加进来时编的 书房组-2），有这个账号的那台的配置发布新的一版、那一头取到了" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "改好了：claude:bob@example.com 在这个 Team 里叫「小王」（原来是「书房组-2」）；1 台设备的配置发布了新的一版" && printf "%s" "$out" | grep -q "自己改过名字的不动" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  4" ]'
out=$(runev cca team alias 书房组 alice@example.com 小王 2>&1); rc=$?
ok "cca team alias：这个 Team 里别的账号已经叫这个：不改（fail 事件 team_alias）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_alias\"" && printf "%s" "$out" | grep -q "bob@example.com 已经叫「小王」"'
out=$(run cca team name 书房组 书房 2>&1); rc=$?
ok "cca team name：改 Team 的名字，各台设备的配置（管理员自己这台的也算：配置里有名字）发布新的一版、那一头取到了；cca team ls 里是新名字；默认编的别名跟着换成新名字的（说一声）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "改好了：「书房组」现在叫「书房」；2 台设备的配置发布了新的一版" && printf "%s" "$out" | grep -q "默认编的别名也跟着换成新名字的" && [ "$(tmst | cut -d" " -f3)" = 书房-1 ] && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  5" ] && run cca team ls --json | jok "\"书房\" in [t[\"name\"] for t in d[\"teams\"]] and \"书房组\" not in [t[\"name\"] for t in d[\"teams\"]]"'
out=$(runev cca team name 书房 "" 2>&1); rc=$?
ok "cca team name：名字是空的不行（fail 事件 team_name）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_name\""'
out=$(run cca team name 书房 书房组 2>&1); rc=$?
ok "cca team name：改回来（默认编的别名也换回来）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "改好了：「书房」现在叫「书房组」" && [ "$(tmst | cut -d" " -f3)" = 书房组-1 ] && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  6" ]'
out=$(run cca team alias 书房组 --lock 2>&1); rc=$?
ok "cca team alias --lock：锁定账号的别名，发布（那一头同步到新的一版）；cca team devices 说锁定着，--json 的 alias_lock 是 true" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已锁定「书房组」里账号的别名；2 台设备的配置发布了新的一版" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  7" ] && run cca team devices 书房组 2>&1 | grep -q "账号的别名锁定着" && run cca team devices 书房组 --json | jok "d[\"alias_lock\"] is True"'
out=$(run cca team alias 书房组 --unlock 2>&1); rc=$?
ok "cca team alias --unlock：解开（再发布一次）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已解开「书房组」里账号的别名" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  8" ] && ! run cca team devices 书房组 2>&1 | grep -q "锁定着" && run cca team devices 书房组 --json | jok "d[\"alias_lock\"] is False"'
# cca team node：这个 Team 的节点定义（列出来不带密钥）、加（粘贴链接，本机内核校验）、复制、实测出口（临时内核，不碰内置代理）、去掉；
# 没人用的节点不改各台设备的配置（那一头的序号不动）
out=$(run cca team node 书房组 2>&1); rc=$?
ok "cca team node：列出这个 Team 的节点（类型、服务器、端口、谁在用）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "JP-A（socks5 192.0.2.10:1080）  ——  codex:carol@example.com 在用" && printf "%s" "$out" | grep -qF "JP-B（socks5 192.0.2.10:1081）  ——  claude:alice@example.com、claude:bob@example.com 在用"'
out=$(run cca team node 书房组 add 'socks5://u:s3cret-pw@192.0.2.20:1090#HK-A' 2>&1); rc=$?
ok "cca team node add：粘贴链接加一个节点（本机内核校验过）；还没有账号走它，各台设备的配置不变；列出来不带密码" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "加上了节点「HK-A」；各台设备的配置没有变" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  8" ] && ! run cca team node 书房组 ls --json | grep -q s3cret-pw && run cca team node 书房组 ls --json | jok "[n[\"name\"] for n in d[\"nodes\"]] == [\"JP-A\", \"JP-B\", \"HK-A\"] and d[\"nodes\"][2][\"accounts\"] == []"'
out=$(run cca team node 书房组 copy HK-A HK-B --port 1091 2>&1); rc=$?
ok "cca team node copy：照一个节点复制（换名字、端口，别的照抄、不出这台设备）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "照「HK-A」复制了节点「HK-B」，端口换成 1091；各台设备的配置没有变" && run cca team node 书房组 ls --json | jok "[(n[\"name\"], n[\"server\"], n[\"port\"]) for n in d[\"nodes\"][2:]] == [(\"HK-A\", \"192.0.2.20\", 1090), (\"HK-B\", \"192.0.2.20\", 1091)]"'
out=$(runev cca team node 书房组 rm JP-B 2>&1); rc=$?
ok "cca team node rm：还有账号走它的不去掉（fail 事件 team_node_used，说是谁在用）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_node_used\"" && printf "%s" "$out" | grep -q "claude:alice@example.com"'
mkdir -p "$T/ntmp" "$T/trace/HK-B"; printf 'fl=1\nip=203.0.113.101\nloc=US\ncolo=SJC\n' > "$T/trace/HK-B/claude.ai"; : > "$T/curl.log"
out=$(run TMPDIR="$T/ntmp" cca team node 书房组 test HK-A HK-B 2>&1); rc=$?
ok "cca team node test：起一个临时内核（每个节点一个本机端口），经它们测 claude.ai 和服务器自己的出口；HK-B 在 claude.ai 那边和 HK-A 是同一个 IP：退出码 3、说出来；测完内核停了、临时目录删了" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "HK-A：claude.ai 看到 203.0.113.101（US）；服务器自己的出口 198.51.100.250（US）" && printf "%s" "$out" | grep -q "claude.ai 看到的出口 203.0.113.101 和 HK-A 一样" && grep -q "CURL via test:HK-B https://www.cloudflare.com/cdn-cgi/trace" "$T/curl.log" && [ ! -f "$T/core_test/up" ] && [ -z "$(ls -A "$T/ntmp")" ]'
rm -rf "$T/trace"; mkdir -p "$T/trace_down"; touch "$T/trace_down/HK-B"; : > "$T/nc.log"
out=$(run TMPDIR="$T/ntmp" cca team node 书房组 test HK-A HK-B 2>&1); rc=$?
ok "HK-B 不通、直连它的服务器端口也连不上：退出码 1，说服务器上还没开这个入站" '[ $rc -eq 1 ] && printf "%s" "$out" | grep -q "HK-B：不通：直连它的服务器端口也连不上" && printf "%s" "$out" | grep -q "有节点不通" && grep -q "^NC .*192.0.2.20 1091$" "$T/nc.log"'
echo "192.0.2.20 1091" > "$T/tcp_open"
out=$(run TMPDIR="$T/ntmp" cca team node 书房组 test HK-B --json 2>/dev/null); rc=$?
ok "cca team node test --json：端口连得上、经它出不去；全都不通是 2" '[ $rc -eq 2 ] && printf "%s" "$out" | jok "d[\"kind\"] == \"team_node_test\" and d[\"hosts\"] == [\"claude.ai\", \"www.cloudflare.com\"] and [(n[\"name\"], n[\"state\"], n[\"tcp\"]) for n in d[\"nodes\"]] == [(\"HK-B\", \"down\", \"open\")]"'
rm -rf "$T/trace_down" "$T/tcp_open" "$T/ntmp"
out=$(run cca team node 书房组 rm HK-B 2>&1); rc=$?; out2=$(run cca team node 书房组 rm HK-A 2>&1); rc2=$?
ok "cca team node rm：没人用的节点去掉了，各台设备的配置不变" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && printf "%s" "$out" | grep -q "去掉了节点「HK-B」；各台设备的配置没有变" && run cca team node 书房组 ls --json | jok "[n[\"name\"] for n in d[\"nodes\"]] == [\"JP-A\", \"JP-B\"]" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  8" ]'
# cca team node install：各台设备经内置代理安装客户端用的节点（配置的 install_node）。只能是这个 Team 的节点；每台的配置都带着它（连同它的
# 定义），所以指定、不再指定都给每台发布新的一版
out=$(runev cca team node 书房组 install NOPE 2>&1); rc=$?
ok "cca team node install：这个 Team 里没有的节点不行（fail 事件 team_no_node），各台设备的配置不变" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_no_node\"" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  8" ]'
out=$(run cca team node 书房组 install JP-A 2>&1); rc=$?
TMDOC='{"install_node": "JP-A", "nodes": ["JP-A", "JP-B"], "seq": 9}'
ok "cca team node install：指定安装客户端用的节点，每台设备的配置发布新的一版（那一头验签、解开：带着它和它的定义）；列出来说它是安装用的" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "改好了：各台设备经内置代理安装客户端用「JP-A」；2 台设备的配置发布了新的一版" && [ "$(tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "$TMDOC" ] && run cca team node 书房组 2>&1 | grep -qF "JP-A（socks5 192.0.2.10:1080，各台设备经内置代理安装客户端用它）"'
out=$(run cca team node 书房组 install - 2>&1); rc=$?
TMDOC='{"install_node": "", "nodes": ["JP-B"], "seq": 10}'
ok "cca team node install -：不再指定（说原来是哪个），再发布一版：那一头的配置不再带它" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "不再指定安装客户端用的节点（原来是「JP-A」）；2 台设备的配置发布了新的一版" && [ "$(tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "$TMDOC" ] && run cca team node 书房组 ls --json | jok "d[\"install_node\"] == \"\""'
# cca team forwarder：Team 给的账号在各台设备上信任哪些转发中转（不安全；没写是一个都不信任）。比现在宽了先问同意（team_forwarders，范围是
# Team 的编号和新名单的摘要：排好序、一行一个域名的 SHA-256 的前 16 位；默认「不」），存进配置、给拿到 Claude 账号的设备发布新的一版；窄了、去掉不用问。
# 规整、不收的写法、设备上照它在 tests/team.rs 的 mail_forwarders 细测
out=$(run cca team forwarder 书房组 2>&1); rc=$?
ok "cca team forwarder Team：没设时说不信任转发中转" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「书房组」给的账号不信任转发中转（只认直签的登录邮件）" && run cca team devices 书房组 --json | jok "d[\"mail_forwarders\"] == []"'
out=$(runev cca team forwarder 书房组 gmail.com 2>&1); rc=$?
ok "cca team forwarder：公共邮箱的域名不行（fail 事件 team_domain），不问同意" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_domain\"" && printf "%s" "$out" | grep -q "「gmail.com」是公共邮箱的域名" && ! evq "e[\"ev\"] == \"consent\""'
TMFS=$(printf 'relay.example.com' | shasum -a 256 | cut -c1-16)
out=$(runev cca team forwarder 书房组 relay.example.com 2>&1); rc=$?
ok "cca team forwarder（App 里：没有终端）：名单比现在宽：consent 事件（team_forwarders，范围是 Team 的编号和新名单的摘要，默认不同意，说明里说各台设备上关不掉），没同意之前不改" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_forwarders\" and e[\"scope\"] == \"$TMID:$TMFS\" and e[\"default\"] == \"no\" and e[\"question\"] == \"确定让「书房组」给的账号信任转发中转 relay.example.com？（不安全，见说明）\" and \"各台设备上关不掉\" in e[\"detail\"]" && run cca team devices 书房组 --json | jok "d[\"mail_forwarders\"] == []"'
out=$(runev CCA_GRANT="team_forwarders:$TMID:$TMFS" cca team forwarder 书房组 Relay.Example.com 2>&1); rc=$?
ok "带着同意再运行（大写的照小写认）：存上了，给有 Claude 账号的 dan-air 发布新的一版（建 Team 的这台不要账号：配置不变）；cca team forwarder 说现在的，team devices --json 的 mail_forwarders 是它" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「书房组」给的账号现在信任转发中转 relay.example.com（不安全）；1 台设备的配置发布了新的一版" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  11" ] && run cca team forwarder 书房组 2>&1 | grep -q "「书房组」给的账号信任的转发中转：relay.example.com（不安全）" && run cca team devices 书房组 --json | jok "d[\"mail_forwarders\"] == [\"relay.example.com\"]"'
out=$(runev cca team forwarder 书房组 relay.example.com 2>&1); rc=$?
ok "cca team forwarder：和现在一样：不问、不改" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "本来就是这样，没有要改的" && ! evq "e[\"ev\"] == \"consent\"" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  11" ]'
# 导出的文件里带着它；导入一份更宽的：先问换配置（team_config，说明里有这一项），同意了再另外问这一项（team_forwarders，同样的范围）
run cca team export 书房组 "$T/tm-fwd.json" >/dev/null 2>&1; fwx=$(jok 'd["mail_forwarders"] == ["relay.example.com"]' < "$T/tm-fwd.json" && echo 1)
"$TESTBIN" edit "c=$T/tm-fwd.json" 'c["mail_forwarders"] = ["b.example.net", "relay.example.com"]'
TMFSHA=$(shasum -a 256 < "$T/tm-fwd.json" | cut -c1-16); TMFS2=$(printf 'b.example.net\nrelay.example.com' | shasum -a 256 | cut -c1-16)
out=$(runev cca team import 书房组 "$T/tm-fwd.json" 2>&1); rc=$?
ok "cca team export 带着 mail_forwarders；import 一份更宽的：先问换配置（consent 事件 team_config，说明里说转发中转怎么变），不换" '[ "$fwx" = 1 ] && [ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_config\" and e[\"scope\"] == \"$TMID:$TMFSHA\" and \"Team 给的账号信任的转发中转：relay.example.com（不安全） → b.example.net、relay.example.com（不安全）\" in e[\"detail\"]" && ! evq "e.get(\"item\") == \"team_forwarders\""'
out=$(runev CCA_GRANT="team_config:$TMID:$TMFSHA" cca team import 书房组 "$T/tm-fwd.json" 2>&1); rc=$?
ok "同意了换配置：还要另外同意更宽的转发中转（consent 事件 team_forwarders，范围是新名单的摘要），不换" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_forwarders\" and e[\"scope\"] == \"$TMID:$TMFS2\"" && run cca team devices 书房组 --json | jok "d[\"mail_forwarders\"] == [\"relay.example.com\"]"'
out=$(runev CCA_GRANT="team_config:$TMID:$TMFSHA,team_forwarders:$TMID:$TMFS2" cca team import 书房组 "$T/tm-fwd.json" 2>&1); rc=$?
ok "两样都同意了：换好了（结果事件 team_imported）、发布" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_imported\"" && run cca team devices 书房组 --json | jok "d[\"mail_forwarders\"] == [\"b.example.net\", \"relay.example.com\"]" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  12" ]'
out=$(runev cca team forwarder 书房组 off 2>&1); rc=$?
ok "cca team forwarder Team off：去掉不用问同意，发布；配置里没有这一项了" '[ $rc -eq 0 ] && ! evq "e[\"ev\"] == \"consent\"" && printf "%s" "$out" | grep -q "「书房组」给的账号不再信任转发中转（只认直签的登录邮件）；1 台设备的配置发布了新的一版" && run cca team devices 书房组 --json | jok "d[\"mail_forwarders\"] == []" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  13" ]'
# 单独给一个账号的（cca team forwarder Team 账号 域名…，3.8.0 起：配置的 account_forwarders）：账号写邮箱（带 @ 的那一个）；同意的范围是改完以后整份的
# 摘要（给每个账号的一行一个域名，再接「邮箱 域名」一行一个）；只发给拿到这个账号的设备。细测在 tests/team.rs 的 account_forwarders
TMFS3=$(printf 'alice@example.com c.example.org' | shasum -a 256 | cut -c1-16)
out=$(runev cca team forwarder 书房组 Alice@Example.com c.example.org 2>&1); rc=$?
ok "cca team forwarder Team 账号 域名（App 里）：单独给这个账号的比现在宽：consent 事件（范围是改完以后整份的摘要，问的是这个账号），没同意之前不改" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_forwarders\" and e[\"scope\"] == \"$TMID:$TMFS3\" and e[\"question\"] == \"确定让「书房组」给的账号 alice@example.com 信任转发中转 c.example.org？（不安全，见说明）\"" && run cca team devices 书房组 --json | jok "d[\"account_forwarders\"] == {}"'
out=$(runev CCA_GRANT="team_forwarders:$TMID:$TMFS3" cca team forwarder 书房组 alice@example.com c.example.org 2>&1); rc=$?
ok "带着同意：存上了、发布给拿到 alice 的 dan-air；cca team forwarder 列出单独给它的，team devices --json 的 account_forwarders 是它" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「书房组」给的账号 alice@example.com 现在单独信任转发中转 c.example.org（不安全）；1 台设备的配置发布了新的一版" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  14" ] && run cca team forwarder 书房组 2>&1 | grep -q "alice@example.com 单独信任：c.example.org（不安全）" && run cca team forwarder 书房组 alice@example.com 2>&1 | grep -q "「书房组」给的账号 alice@example.com 单独信任的转发中转：c.example.org（不安全）" && run cca team devices 书房组 --json | jok "d[\"account_forwarders\"] == {\"alice@example.com\": [\"c.example.org\"]}"'
out=$(runev cca team forwarder 书房组 nobody@example.com c.example.org 2>&1); rc=$?
ok "cca team forwarder：Team 里没有的 Claude 账号不行（fail 事件 team_no_account），不问同意" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_no_account\"" && ! evq "e[\"ev\"] == \"consent\""'
out=$(runev cca team forwarder 书房组 alice@example.com off 2>&1); rc=$?
ok "cca team forwarder Team 账号 off：去掉单独给它的不用问同意，发布" '[ $rc -eq 0 ] && ! evq "e[\"ev\"] == \"consent\"" && printf "%s" "$out" | grep -q "「书房组」给的账号 alice@example.com 不再单独信任转发中转；1 台设备的配置发布了新的一版" && run cca team devices 书房组 --json | jok "d[\"account_forwarders\"] == {}" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT")" = "200  15" ]'
# cca team mail（3.8.0 起：配置的 account_gmail）：Team 给的账号在各台设备上用哪个 Gmail 收登录邮件（连同它的应用专用密码，只发给拿到这个账号的
# 设备）。存之前经这台设备连 Gmail 的方式登录一次核对：假 Gmail 同 3b3（cca-test mail serve，经它的假代理；系统代理由假 scutil 给）；密码经 stdin 交给
# 辅助程序。导出、导入、去掉账号、设备上照它的细测在 tests/team.rs 的 account_gmail
TMB="$T/tm-mailbox"
"$TESTBIN" mail serve "$TMB" >/dev/null 2>&1 & TMBP=$!
for i in $(seq 1 100); do [ -f "$TMB/ports.json" ] && break; sleep 0.1; done
printf '{"user":"team-inbox@example.com","password":"teamteamteamteam"}' > "$TMB/ctl.json"
printf '<dictionary> {\n  SOCKSEnable : 1\n  SOCKSPort : %s\n  SOCKSProxy : 127.0.0.1\n}\n' "$("$TESTBIN" val -f "j=$TMB/ports.json" 'j["proxy"]')" > "$T/scutil.txt"
TMENV=(CCA_MAIL_CAFILE="$TMB/pki/ca.pem")
out=$(run cca team mail 书房组 2>&1); rc=$?
ok "cca team mail Team：没设时说各台设备照它们自己配的；team devices --json 的 account_gmail 是空的" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「书房组」没给哪个账号设收登录邮件的 Gmail" && run cca team devices 书房组 --json | jok "d[\"account_gmail\"] == {}"'
out=$(run "${TMENV[@]}" CCA_TTY="$(ans team-inbox@example.com wrongwrongwrongw 'team team team team')" cca team mail 书房组 Alice@Example.com 2>&1); rc=$?
ok "cca team mail Team 账号（终端里）：问 Gmail 地址和应用专用密码，Gmail 不认的重问密码；核对过才存、发布给拿到 alice 的 dan-air（那一头验签、解开：带着地址和密码）；名单里只有地址；密码不进命令行、环境变量，假 Gmail 的日志里也没有" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "Gmail 不认这个密码" && printf "%s" "$out" | grep -q "「书房组」给的账号 alice@example.com 现在用 team-inbox@example.com 收登录邮件；1 台设备的配置发布了新的一版" && tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | jok "d[\"gmail\"] == {\"alice@example.com\": [\"team-inbox@example.com\", \"teamteamteamteam\"]}" && run cca team devices 书房组 --json | jok "d[\"account_gmail\"] == {\"alice@example.com\": \"team-inbox@example.com\"}" && ! grep -qs teamteamteamteam "$T/env.log" && grep -q "LOGIN team-inbox@example.com" "$TMB/imap.log" && ! grep -q teamteam "$TMB/imap.log"'
out=$(run cca team mail 书房组 2>&1)
out2=$(runev cca team mail 书房组 alice@example.com off 2>&1); rc2=$?
ok "cca team mail Team：列出设了的；off（App 里直接跑）：不再给、发布（结果事件 team_mail），那一头的配置里没有了" 'printf "%s" "$out" | grep -q "alice@example.com → team-inbox@example.com" && [ $rc2 -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_mail\"" && printf "%s" "$out2" | grep -q "「书房组」不再给 alice@example.com 设收登录邮件的 Gmail（原来是 team-inbox@example.com）；1 台设备的配置发布了新的一版" && run cca team devices 书房组 --json | jok "d[\"account_gmail\"] == {}" && tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | jok "\"gmail\" not in d"'
out=$(sess '{"team.mail":[{"addr":"team-inbox@example.com","pw":"wrongwrongwrongw"},{"addr":"Team-Inbox@Example.com","pw":"teamteamteamteam"}]}' -- env "${TMENV[@]}" cca team mail 书房组 alice@example.com 2>&1); rc=$?
ok "cca team mail Team 账号（App 里：提问会话 team.mail，地址和应用专用密码一页）：Gmail 不认的带着原因重问（地址带回去）；存上、发布（结果事件 team_mail）；事件里没有密码" '[ $rc -eq 0 ] && [ "$(asks)" = "team.mail team.mail" ] && evq "e.get(\"q\") == \"team.mail\" and e.get(\"seq\") == 2 and e[\"fields\"][1][\"error\"] and e[\"fields\"][0][\"value\"] == \"team-inbox@example.com\" and e[\"fields\"][1][\"kind\"] == \"secret\"" && [ "$(lastres)" = team_mail ] && ! grep -q -e teamteam -e wrongwrong "$T/ev.jsonl" && run cca team devices 书房组 --json | jok "d[\"account_gmail\"] == {\"alice@example.com\": \"team-inbox@example.com\"}"'
out=$(runev cca team mail 书房组 nobody@example.com 2>&1); rc=$?
ok "cca team mail：Team 里没有的 Claude 账号不行（fail 事件 team_no_account）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_no_account\""'
# 默认的那个（4.1.17 起）：没单独设的账号都用它，发布时替它们填进 account_gmail（设备那头不用认得）。alice 现在单独设的就是它，bob 另设一个；谁跟着默认的、
# 导出导入的细测在 tests/team.rs 的 default_gmail、team-config 的单元测试
runev cca team mail 书房组 bob@example.com --default >/dev/null 2>&1; rc=$?; evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_mail_default\"" || rc=0
printf '{"user":"bob-inbox@example.com","password":"bobsbobsbobsbobs"}' > "$TMB/ctl.json"; run "${TMENV[@]}" CCA_TTY="$(ans bobsbobsbobsbobs)" cca team mail 书房组 bob@example.com bob-inbox@example.com >/dev/null 2>&1
printf '{"user":"team-inbox@example.com","password":"teamteamteamteam"}' > "$TMB/ctl.json"
out=$(run "${TMENV[@]}" CCA_TTY="$(ans team-inbox@example.com teamteamteamteam)" cca team mail 书房组 --default 2>&1); rc2=$?
mkdir -p "$T/guifx4"; run cca team devices 书房组 --json > "$T/guifx4/team_devices_gmail.json" 2>/dev/null; gj state > "$T/guifx4/state_team_gmail.json"   # 有默认的、也有单独设的真实输出：后面 App 的契约测试解码它
ok "cca team mail Team --default（终端里）：给没单独设的账号定一个收登录邮件的 Gmail，先说清楚共用它的后果；存上，说几个账号用它、谁照单独设的（alice 单独设的就是它，跟着它：dan-air 的配置没有变，alice 照它、bob 照自己的）；还没有默认的时，让账号改用默认的不行（fail 事件 team_mail_default）" '[ $rc -ne 0 ] && [ $rc2 -eq 0 ] && printf "%s" "$out" | grep -q "这些账号共用这一个 Gmail：只拿到其中一个账号的设备也读得到别的账号的登录邮件" && printf "%s" "$out" | grep -q "「书房组」默认用 team-inbox@example.com 收登录邮件：没单独设的 2 个账号都用它；各台设备的配置没有变" && printf "%s" "$out" | grep -q "^  bob@example.com：照单独设的 bob-inbox@example.com（改用默认的：cca team mail 书房组 bob@example.com --default）$" && tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | jok "d[\"gmail\"] == {\"alice@example.com\": [\"team-inbox@example.com\", \"teamteamteamteam\"], \"bob@example.com\": [\"bob-inbox@example.com\", \"bobsbobsbobsbobs\"]}" && jok "d[\"default_gmail\"] == {\"user\": \"team-inbox@example.com\", \"off\": []} and d[\"account_gmail\"] == {\"bob@example.com\": \"bob-inbox@example.com\"}" < "$T/guifx4/team_devices_gmail.json"'
out=$(runev cca team mail 书房组 bob@example.com off 2>&1); rc=$?; ls_m=$(run cca team mail 书房组 2>&1)
out2=$(runev cca team mail 书房组 bob@example.com --default 2>&1); rc2=$?
ok "有默认的时一个账号 off：默认的也不给它，cca team mail 列出来；--default：改用默认的那个（结果事件 team_mail），发布" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「书房组」不再给 bob@example.com 设收登录邮件的 Gmail（原来是 bob-inbox@example.com；默认的也不给它）；1 台设备的配置发布了新的一版" && printf "%s" "$ls_m" | grep -q "^  默认 → team-inbox@example.com（没单独设的 2 个账号都用它）$" && printf "%s" "$ls_m" | grep -q "^  bob@example.com → 不用（各台设备上照自己配的）$" && [ $rc2 -eq 0 ] && [ "$(lastres)" = team_mail ] && printf "%s" "$out2" | grep -q "「书房组」给的账号 bob@example.com 改用默认的 team-inbox@example.com 收登录邮件（原来不用）；1 台设备的配置发布了新的一版" && tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | jok "d[\"gmail\"][\"bob@example.com\"] == [\"team-inbox@example.com\", \"teamteamteamteam\"]"'
out=$(sess '{"team.mail":[{"addr":"team-inbox@example.com","pw":"wrongwrongwrongw"},{"addr":"Team-Inbox@Example.com","pw":"teamteamteamteam"}]}' -- env "${TMENV[@]}" cca team mail 书房组 --default 2>&1); rc=$?; qs=$(asks)
evq "e.get(\"q\") == \"team.mail\" and e[\"fields\"][0][\"value\"] == \"team-inbox@example.com\" and \"只拿到其中一个账号的设备也读得到别的账号的登录邮件\" in e[\"message\"]" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_mail\" and \"没单独设的 3 个账号都用它\" in e[\"message\"]" || rc=1
out2=$(runev cca team mail 书房组 --default off 2>&1); rc2=$?
ok "cca team mail Team --default（App 里）：和给一个账号设的同一页 team.mail，写明共用的后果；--default off：不再有默认的，说几个账号用着它，那一头的配置里没有了" '[ $rc -eq 0 ] && [ "$qs" = "team.mail team.mail" ] && [ $rc2 -eq 0 ] && [ "$(lastres)" = team_mail ] && printf "%s" "$out2" | grep -q "「书房组」不再有默认的收登录邮件的 Gmail（原来是 team-inbox@example.com，3 个账号用着它）；1 台设备的配置发布了新的一版" && run cca team devices 书房组 --json | jok "d[\"default_gmail\"] == {\"user\": None, \"off\": []} and d[\"account_gmail\"] == {}" && tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | jok "\"gmail\" not in d"'
kill "$TMBP" 2>/dev/null; wait "$TMBP" 2>/dev/null; TMBP=""; rm -f "$T/scutil.txt"
rm -f "$T/tm-fwd.json"
# cca team password（3.8.9 起：配置的 login_passwords）：Team 给的 ChatGPT、Antigravity 账号的登录密码（按工具记），只发给拿到这个账号的设备；密码经 stdin
# 交给辅助程序，不登录核对。设备上登录时自动填的那一半在 10f（Codex）、10f2（agy）；同一个邮箱两种账号、导出导入、去掉账号的细测在 tests/team.rs 的
# login_passwords。这里先把 carol 的 ChatGPT 账号也给 dan-air（测完收回）
out=$(run cca team password 书房组 2>&1); rc=$?
ok "cca team password Team：没设时说各台设备登录时自己输；team devices --json 的 login_passwords 列着 codex、agy（都是空的）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「书房组」没给哪个账号设登录密码（各台设备上登录时自己输）" && run cca team devices 书房组 --json | jok "d[\"login_passwords\"] == {\"codex\": [], \"agy\": []}"'
run cca team grant 书房组 dan-air +codex:carol@example.com >/dev/null 2>&1
out=$(run CCA_TTY="$(ans 'Mismatch pw 1' 'Mismatch pw 2' 'OpenAI pw 9' 'OpenAI pw 9')" cca team password 书房组 Carol@Example.com 2>&1); rc=$?
ok "cca team password Team 账号（终端里）：问两遍密码（不一样的重问）；存上、发布给拿到 carol 的 dan-air（那一头验签、解开：带着它的密码）；名单里只有邮箱；密码不进命令行、环境变量，也不说出来" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "两次输入的不一样" && printf "%s" "$out" | grep -q "「书房组」给的 ChatGPT 账号 carol@example.com 设好了登录密码；1 台设备的配置发布了新的一版" && tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | jok "d[\"login_passwords\"] == {\"codex\": {\"carol@example.com\": \"OpenAI pw 9\"}}" && run cca team devices 书房组 --json | jok "d[\"login_passwords\"] == {\"codex\": [\"carol@example.com\"], \"agy\": []}" && ! printf "%s" "$out" | grep -q "pw 9" && ! grep -qs "pw 9" "$T/env.log" "$T/curl.argv"'
out=$(sess '{"team.password":[{"pw":"App pw A","pw2":"App pw B"},{"pw":"App pw C","pw2":"App pw C"}]}' -- cca team password 书房组 codex:carol@example.com 2>&1); rc=$?
mkdir -p "$T/guifx4"; run cca team devices 书房组 --json > "$T/guifx4/team_devices_password.json" 2>/dev/null   # 设着登录密码的真实输出：后面 App 的契约测试解码它
ok "cca team password Team 账号（App 里：提问会话 team.password，一页两个 secret）：两遍不一样带着原因重问；存上、发布（结果事件 team_password）；事件里没有密码" '[ $rc -eq 0 ] && [ "$(asks)" = "team.password team.password" ] && evq "e.get(\"q\") == \"team.password\" and e.get(\"seq\") == 2 and e[\"fields\"][1][\"error\"] == \"两次输入的不一样\" and e[\"fields\"][0][\"kind\"] == \"secret\" and e[\"fields\"][1][\"kind\"] == \"secret\"" && [ "$(lastres)" = team_password ] && ! grep -q "App pw" "$T/ev.jsonl" && tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | jok "d[\"login_passwords\"] == {\"codex\": {\"carol@example.com\": \"App pw C\"}}"'
out=$(runev cca team password 书房组 alice@example.com 2>&1); rc=$?
ok "cca team password：Claude 账号不行（fail 事件 team_unsupported：登录不用密码）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_unsupported\"" && printf "%s" "$out" | grep -q "登录密码只给 ChatGPT、Gemini 账号设"'
out=$(runev cca team password 书房组 nobody@example.com 2>&1); rc=$?
ok "cca team password：Team 里没有的账号不行（fail 事件 team_no_account）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_no_account\""'
out=$(run cca team password 书房组 2>&1)
out2=$(runev cca team password 书房组 codex:carol@example.com off 2>&1); rc2=$?
ok "cca team password Team：列出设了的（不显示密码）；off（App 里直接跑）：不再给、发布（结果事件 team_password），那一头的配置里没有了" 'printf "%s" "$out" | grep -q "ChatGPT carol@example.com" && ! printf "%s" "$out" | grep -q "App pw" && [ $rc2 -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_password\"" && printf "%s" "$out2" | grep -q "「书房组」不再给 ChatGPT 账号 carol@example.com 设登录密码；1 台设备的配置发布了新的一版" && run cca team devices 书房组 --json | jok "d[\"login_passwords\"] == {\"codex\": [], \"agy\": []}" && tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | jok "\"login_passwords\" not in d"'
# cca team ios（4.1.11 起：配置的 ios_login）：Team 给的账号在哪台 iPhone（Swipt 里的设备名）上登录、怎么连那些 iPhone（4.1.13 起和 cca ios setup 的几项一样），跟着
# 配置发给拿到账号的设备（carol 的 ChatGPT 账号还给着 dan-air）。设备上照它登录的那一半在 10f2.ios 的 6)；几种账号共用、导出导入、去掉账号的细测在 tests/team.rs 的
# phones、phone_settings
out=$(run cca team ios 书房组 2>&1); rc=$?
ok "cca team ios Team：没指定时说各台设备照自己配的；team devices --json 的 ios_login 是空的" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「书房组」没给哪个账号指定登录用的 iPhone" && run cca team devices 书房组 --json | jok "has(d[\"ios_login\"], {\"devices\": {}, \"ssh\": None, \"config_home\": None, \"resolver\": None, \"auto\": True})"'
out=$(run cca team ios 书房组 carol@example.com iPhone-SE3-1 2>&1); rc=$?
ok "cca team ios Team 账号 设备名：存上、发布给拿到 carol 的 dan-air（那一头验签、解开：带着设备名）；提醒还没说这些 iPhone 接在哪台 Mac 上" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「书房组」给的账号 carol@example.com 现在在 iPhone-SE3-1 上登录；1 台设备的配置发布了新的一版" && printf "%s" "$out" | grep -q "还没说这些 iPhone 接在哪台 Mac 上" && tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | jok "d[\"ios_login\"] == {\"devices\": {\"carol@example.com\": \"iPhone-SE3-1\"}}"'
out=$(sess '{"team.ios_host":[{"ssh":"http://192.0.2.22"},{"ssh":"ops@192.0.2.22","config_home":"~/.config/swipt/cli/*"}]}' -- cca team ios 书房组 --host 2>&1); rc=$?; ph_asks=$(asks); ph_res=$(lastres)
evq "e.get(\"q\") == \"team.ios_host\" and e.get(\"seq\") == 2 and e[\"fields\"][0][\"error\"] and e[\"fields\"][0][\"value\"] == \"http://192.0.2.22\""; ph_ev=$?
out2=$(sess '{"team.ios_device":[{"device":"http://token-x@192.0.2.22:62078"},{"device":" SE3-2 "}]}' -- cca team ios 书房组 codex:Carol@Example.com 2>&1); rc2=$?
ok "App 里（提问会话 team.ios_host、team.ios_device）：样子不对的带着原因重问（地址带回去，带令牌的网址不收）；预填现在的；存上、发布（结果事件 team_ios）" '[ "$rc$rc2" = 00 ] && [ "$ph_asks" = "team.ios_host team.ios_host" ] && [ $ph_ev -eq 0 ] && [ "$ph_res" = team_ios ] && [ "$(asks)" = "team.ios_device team.ios_device" ] && evq "e.get(\"q\") == \"team.ios_device\" and e.get(\"seq\") == 1 and e[\"fields\"][0][\"value\"] == \"iPhone-SE3-1\"" && evq "e.get(\"seq\") == 2 and e[\"fields\"][0][\"error\"]" && [ "$(lastres)" = team_ios ] && tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | jok "d[\"ios_login\"] == {\"devices\": {\"carol@example.com\": \"SE3-2\"}, \"ssh\": \"ops@192.0.2.22\", \"config_home\": \"~/.config/swipt/cli/*\"}"'
mkdir -p "$T/guifx4"; run cca team devices 书房组 --json > "$T/guifx4/team_devices_ios.json" 2>/dev/null   # 指定着手机的真实输出：后面 App 的契约测试解码它
rc=""; for a in "nobody@example.com SE3-1" "carol@example.com --ssh ops@192.0.2.22" "--ssh ops@192.0.2.22:0"; do runev cca team ios 书房组 $a >/dev/null 2>&1; rc=$rc$?; done   # 不加引号：按空格分成几个参数
evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_ios_host\""; rc=$rc$?
runev cca team ios 书房组 carol@example.com "http://token-x@192.0.2.22:62078" >/dev/null 2>&1; rc=$rc$?
evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_ios_device\""; rc=$rc$?
ok "cca team ios：没有的账号、两样一起写的、不像 SSH 地址的、带令牌的设备名都不存（fail 事件 team_ios_host、team_ios_device），现在的不变" '[ "$rc" = 111010 ] && run cca team devices 书房组 --json | jok "has(d[\"ios_login\"], {\"devices\": {\"carol@example.com\": \"SE3-2\"}, \"ssh\": \"ops@192.0.2.22\", \"config_home\": \"~/.config/swipt/cli/*\", \"resolver\": None})"'
out=$(run cca team ios 书房组 2>&1)
out2=$(runev cca team ios 书房组 carol@example.com off 2>&1); rc2=$?; ph_res=$(lastres)
run cca team ios 书房组 --ssh "" --swipt-config "" >/dev/null 2>&1
ok "cca team ios Team：列出指定了的、怎么连；off（App 里直接跑）：不再指定、发布，那一头的配置里没有了" 'printf "%s" "$out" | grep -q "carol@example.com（ChatGPT）→ SE3-2" && printf "%s" "$out" | grep -qF "怎么连这些 iPhone：ops@192.0.2.22（Swipt 配置目录 ~/.config/swipt/cli/*）" && [ $rc2 -eq 0 ] && [ "$ph_res" = team_ios ] && printf "%s" "$out2" | grep -q "「书房组」不再给 carol@example.com 指定登录用的 iPhone（原来是 SE3-2）；1 台设备的配置发布了新的一版" && run cca team devices 书房组 --json | jok "has(d[\"ios_login\"], {\"devices\": {}, \"ssh\": None, \"config_home\": None, \"resolver\": None, \"auto\": True})" && tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | jok "\"ios_login\" not in d"'
# 4.1.13 起：整份设置放进 Team——照这台机器上配的（--from-here）、一页问完（--host，现在的值在里面）、写参数只改写了的。4.1.19 起放进去的是 SSH 私钥的
# 内容，连同那台 Mac 的主机密钥（这台机器的 known_hosts 里记着的）：换上一把新的先问同意（拿到账号的设备都能用它登录那台 Mac）
ph_kh="$H/.ssh/known_hosts"; mkdir -p "$H/.ssh"; [ ! -f "$ph_kh" ] || cp "$ph_kh" "$T/ph-known.bak"
for a in "$H/.ssh/phones" "$H/.ssh/phones2" "$T/ph-mac"; do ssh-keygen -q -t ed25519 -N '' -C phones -f "$a" </dev/null >/dev/null 2>&1; done
ph_fp() { ssh-keygen -l -f "$1" | cut -d' ' -f2; }
ph_fp1=$(ph_fp "$H/.ssh/phones"); ph_fp2=$(ph_fp "$H/.ssh/phones2"); ph_macfp=$(ph_fp "$T/ph-mac.pub"); ph_mac=$(cut -d' ' -f1,2 "$T/ph-mac.pub")
printf '192.0.2.22 %s\n' "$ph_mac" >> "$ph_kh"
ph_doc() { tm_spec doc "$TMLINK" "$T/tm-dan" "$TMAPORT" | "$TESTBIN" check -f d=- -t "k=$1" -s "m=$ph_mac" -- "d[\"ios_login\"] == $2"; }   # ph_doc 私钥文件 '条件'：发给 dan-air 的那一份（k 是私钥的内容，m 是那台 Mac 的主机密钥）
ph_secret() { sed -n 5p "$1"; }   # 私钥中间的一行：哪里都不该有它
cp "$H/.cca/config.json" "$T/ph-config.bak"; run cca ios forget >/dev/null 2>&1
runev cca team ios 书房组 --from-here >/dev/null 2>&1; rc=$?; evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_ios_host\""; rc=$rc$?
run cca ios setup --ssh ops@192.0.2.22 --ssh-key "$H/.ssh/phones" --swipt-config '~/.config/swipt/cli/*' --resolver "$H/bin/find phone" --hub-port 9000 --auto off >/dev/null 2>&1
out=$(runev cca team ios 书房组 --from-here 2>&1); ph_rc=$?; ph_ask=$(evn consent)
ph_grant=$("$TESTBIN" val -s "a1=$T/ev.jsonl" 'next(e["grant"] for e in map(json.loads, open(a1)) if e.get("ev") == "consent")' 2>/dev/null)
ok "cca team ios Team --from-here（App 里）：带着 SSH 私钥的先发同意事件（team_ios_key，范围是 Team 的编号和私钥的指纹，默认不同意，说清楚能登录哪台 Mac、收不回来），什么都不存" '[ $ph_rc -ne 0 ] && [ "$ph_ask" = 1 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_ios_key\" and e[\"scope\"].endswith(\":$ph_fp1\") and e[\"default\"] == \"no\" and \"ops@192.0.2.22\" in e[\"detail\"] and \"收不回来\" in e[\"detail\"]" && run cca team devices 书房组 --json | jok "has(d[\"ios_login\"], {\"ssh\": None, \"key_fingerprint\": None})"'
out=$(runev CCA_GRANT="$ph_grant" cca team ios 书房组 --from-here 2>&1); rc=$rc$?; ph_res=$(lastres)
mv "$T/ph-config.bak" "$H/.cca/config.json"
ok "cca team ios Team --from-here：把这台机器上 cca ios setup 的整份放进 Team（主目录下的路径写成 ~/…，SSH 私钥是内容，连同那台 Mac 的主机密钥），发布给拿到账号的设备；说清楚设备解析程序每台设备要同意过才运行。这台机器上没配过的说一声，不改" '[ "$rc" = 100 ] && [ "$ph_res" = team_ios ] && printf "%s" "$out" | grep -qF "「书房组」怎么连登录用的 iPhone：ops@192.0.2.22（Swipt 配置目录 ~/.config/swipt/cli/*、SSH 私钥 ${ph_fp1}、主机密钥 ${ph_macfp}、设备解析程序 ~/bin/find phone、Device Hub 端口 9000）；没写 --ios 时不走手机" && printf "%s" "$out" | grep -q "每台设备上同意过才用（cca ios import" && ph_doc "$H/.ssh/phones" "{\"ssh\": \"ops@192.0.2.22\", \"private_key\": k, \"known_hosts\": m, \"config_home\": \"~/.config/swipt/cli/*\", \"resolver\": \"~/bin/find phone\", \"hub_port\": 9000, \"auto\": False}"'
out2=$(run cca team ios 书房组 2>&1); out3=$(runev cca team revoke 书房组 dan-air 2>&1)
rm -f "$T/ph-export.json"; out4=$(run cca team export 书房组 "$T/ph-export.json" 2>&1); rc=$?
ok "带着 SSH 私钥的 Team：列出来说它跟着配置发；移除设备时说它也拿到了这把、怎么收回；导出的文件里有它（version 9，只给自己读写）、提醒像密码一样保管。私钥不在说的话、事件、命令行里" '[ $rc -eq 0 ] && printf "%s" "$out2" | grep -q "SSH 私钥在配置里，跟着发给各台设备" && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_revoke\" and \"ops@192.0.2.22 的 SSH 私钥它也拿到了\" in e[\"detail\"]" && printf "%s" "$out4" | grep -q "连登录用的 iPhone 用的 SSH 私钥：只给自己读写" && [ "$(stat -f %Lp "$T/ph-export.json")" = 600 ] && "$TESTBIN" check -f "d=$T/ph-export.json" -t "k=$H/.ssh/phones" -s "m=$ph_mac" -- "(d[\"version\"], d[\"ios_login\"][\"ssh_key\"], d[\"ios_login\"][\"known_hosts\"]) == (9, k, m)" && ! printf "%s" "$out$out2$out3$out4" | grep -qF "$(ph_secret "$H/.ssh/phones")" && ! grep -qsF "$(ph_secret "$H/.ssh/phones")" "$T/ev.jsonl" "$T/env.log" "$T/curl.argv"'
ph_want='{"ssh": "ops@192.0.2.22", "private_key": k, "known_hosts": m, "config_home": "~/.config/swipt/cli/*", "resolver": "~/bin/other", "hub_port": 9000, "auto": False}'
out=$(run CCA_TTY="$(ans '' '' '' '~/bin/other' '' '')" cca team ios 书房组 --host 2>&1); rc=$?
ph_doc "$H/.ssh/phones" "$ph_want"; rc=$rc$?
out2=$(run CCA_TTY="$(ans '' '~/.ssh/phones2' '' '' '' '' '')" cca team ios 书房组 --host 2>&1); rc2=$?
out3=$(run CCA_TTY="$(ans y)" cca team ios 书房组 --ssh-key '~/.ssh/phones2' 2>&1); rc2=$rc2$?
ok "cca team ios Team --host（终端里）：提示着现在的值（SSH 私钥是指纹），直接回车不改；换一把私钥的先说清楚再问，直接回车是不换；答 y 换上" '[ "$rc" = 00 ] && printf "%s" "$out" | grep -qF "现在是 ~/bin/find phone，直接回车不改" && printf "%s" "$out" | grep -qF "现在是 ${ph_fp1}，直接回车不改" && ! printf "%s" "$out" | grep -q "放进「书房组」的配置" && [ "$rc2" = 10 ] && printf "%s" "$out2" | grep -qF "把这把 SSH 私钥放进「书房组」的配置、发给各台设备吗" && printf "%s" "$out2" | grep -qF "（指纹 ${ph_fp2}）" && printf "%s" "$out2" | grep -q "已取消" && printf "%s" "$out3" | grep -qF "SSH 私钥 ${ph_fp2}、主机密钥 $ph_macfp" && ph_doc "$H/.ssh/phones2" "$ph_want"'
out=$(sess '{"team.ios_host":[{"ssh_key":"~/.ssh/phones"}],"consent.team_ios_key":[{"v":"y"}]}' --keep -- cca team ios 书房组 --host 2>&1); rc=$?; ph_asks=$(asks)
ph_doc "$H/.ssh/phones" "$ph_want"; rc=$rc$?
out2=$(sess '{"team.ios_host":[{"ssh_key":"~/.ssh/nope","resolver":"/bin/sh"},{"ssh_key":"","resolver":"","hub_port":""}]}' --keep -- cca team ios 书房组 --host 2>&1); rc2=$?
run cca team ios 书房组 --auto on >/dev/null 2>&1; rc2=$rc2$?
ok "cca team ios Team --host（App 里）：预填现在的（SSH 私钥是指纹），写了另一把的接着问同意；清空是去掉（不问），这台机器上没有的私钥、拿 shell 当设备解析程序的不收；--auto on 只改这一项" '[ "$rc$rc2" = 0000 ] && [ "$ph_asks" = "team.ios_host consent.team_ios_key" ] && [ "$(asks)" = "team.ios_host team.ios_host" ] && evq "e.get(\"seq\") == 1 and [f[\"value\"] for f in e[\"fields\"]] == [\"ops@192.0.2.22\", \"$ph_fp1\", \"~/.config/swipt/cli/*\", \"~/bin/other\", \"9000\", \"\"]" && evq "e.get(\"seq\") == 2 and \"没有 SSH 私钥 ~/.ssh/nope\" in e[\"fields\"][1][\"error\"] and \"shell\" in e[\"fields\"][3][\"error\"]" && ph_doc /dev/null "{\"ssh\": \"ops@192.0.2.22\", \"known_hosts\": m, \"config_home\": \"~/.config/swipt/cli/*\"}"'
rm -f "$ph_kh" "$H"/.ssh/phones* "$T"/ph-mac* "$T/ph-export.json"; [ ! -f "$T/ph-known.bak" ] || mv "$T/ph-known.bak" "$ph_kh"
run cca team ios 书房组 --ssh "" --swipt-config "" >/dev/null 2>&1
run cca team grant 书房组 dan-air -codex:carol@example.com >/dev/null 2>&1
# cca team admin（3.6.15 起）：建 Team 的设备给一台加入了的设备管理员身份、收回；先问同意（范围是设备编号）
out=$(runev cca team admin 书房组 add dan-air 2>&1); rc=$?
TMADEV=$("$TESTBIN" val -s "a1=$T/ev.jsonl" 'next(e["scope"] for e in map(json.loads, open(a1)) if e.get("ev") == "consent")' 2>/dev/null)
ok "cca team admin add：App 里先发同意事件（team_admin_add，范围是设备编号，说它拿到全部设置、收不回来），不授予" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_admin_add\" and \"收不回来\" in e[\"detail\"]" && [ ${#TMADEV} -eq 16 ] && run cca team devices 书房组 --json | jok "[x[\"role\"] for x in d[\"devices\"]] == [\"owner\", \"member\"]"'
out=$(runev CCA_GRANT="team_admin_add:$TMADEV" cca team admin 书房组 add dan-air 2>&1); rc=$?
out2=$(run cca team admin 书房组 2>&1); rc2=$?
ok "同意以后授予了（result 的 team_admin_added）：cca team admin 列出它，cca team devices 的 role 是 admin" '[ $rc -eq 0 ] && [ "$(lastres)" = team_admin_added ] && [ $rc2 -eq 0 ] && printf "%s" "$out2" | grep -q "dan-air（.*）：管理员" && printf "%s" "$out2" | grep -q "建 Team 的设备" && run cca team devices 书房组 --json | jok "[x[\"role\"] for x in d[\"devices\"]] == [\"owner\", \"admin\"]" && run cca team devices 书房组 2>&1 | grep -q "dan-air（.*）：joined，管理员，"'
out=$(runev cca team admin 书房组 add dan-air 2>&1); rc=$?
ok "已经是管理员的再授予：fail 事件 team_already，不问同意" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_already\"" && ! evq "e[\"ev\"] == \"consent\""'
out=$(runev CCA_GRANT="team_revoke:$TMADEV" cca team revoke 书房组 dan-air 2>&1); rc=$?
ok "管理员的设备不能直接移除（fail 事件 team_admin_dev）：先收回" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_admin_dev\"" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT" | cut -d" " -f1)" = 200 ]'
out=$(runev cca team admin 书房组 remove dan-air 2>&1); rc=$?
ok "cca team admin remove：先发同意事件（team_admin_remove），不收回" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_admin_remove\" and e[\"scope\"] == \"$TMADEV\"" && run cca team devices 书房组 --json | jok "d[\"devices\"][1][\"role\"] == \"admin\""'
out=$(runev CCA_GRANT="team_admin_remove:$TMADEV" cca team admin 书房组 remove dan-air 2>&1); rc=$?
ok "同意以后收回了（result 的 team_admin_removed）：role 回到 member" '[ $rc -eq 0 ] && [ "$(lastres)" = team_admin_removed ] && run cca team devices 书房组 --json | jok "[x[\"role\"] for x in d[\"devices\"]] == [\"owner\", \"member\"]"'
out=$(runev cca team revoke 书房组 dan-air 2>&1); rc=$?
TMDEV=$("$TESTBIN" val -s "a1=$T/ev.jsonl" 'next(e["scope"] for e in map(json.loads, open(a1)) if e.get("ev") == "consent")' 2>/dev/null)
ok "cca team revoke：App 里先发同意事件（team_revoke，范围是设备编号，说节点凭证收不回来），不移除" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_revoke\" and \"收不回来\" in e[\"detail\"]" && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT" | cut -d" " -f1)" = 200 ]'
out=$(runev CCA_GRANT="team_revoke:$TMDEV" cca team revoke 书房组 dan-air 2>&1); rc=$?
out2=$(run cca team devices 书房组 2>&1); rc2=$?
ok "同意以后移除了（result 的 team_revoked）：服务器不认它了，cca team devices 不再列它" '[ $rc -eq 0 ] && [ "$(lastres)" = team_revoked ] && [ "$(tm_spec get "$TMLINK" "$T/tm-dan" "$TMAPORT" | cut -d" " -f1,2)" = "403 unknown_device" ] && [ $rc2 -eq 0 ] && printf "%s" "$out2" | grep -q "书房的Mac（" && ! printf "%s" "$out2" | grep -q "dan-air"'
out=$(runev cca team leave 书房组 2>&1); rc=$?
ok "cca team leave（管理员）：先发同意事件（team_delete，范围是 Team 的编号，说根密钥就没了；没记下部署到哪：照部署的默认猜 root@服务器的地址，说不对怎么写清楚），什么都不动" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_delete\" and e[\"scope\"] == \"$TMID\" and \"根密钥\" in e[\"detail\"] and \"经 SSH 登录 root@127.0.0.1（端口 22）\" in e[\"detail\"] and \"照部署的默认猜的\" in e[\"detail\"] and \"cca team leave ${TMID:0:8} 用户@服务器\" in e[\"detail\"]" && [ -f "$H/.cca/teams/$TMID/root_ed25519" ]'
out=$(run CCA_TTY="$(ans n)" cca team leave 2>&1); rc=$?
ok "终端里问（默认否）：答不就不退" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "已取消" && [ -f "$H/.cca/teams/$TMID/root_ed25519" ]'
# --- 这台 Mac 当成员：另一个 Team，管理员是独立实现的那一头
ssh-keygen -q -t ed25519 -N '' -C root -f "$T/tm-root" </dev/null >/dev/null 2>&1
TMB="$T/team-b"; tm_cert "$TMB"; tm_srv "$TMB" "$(cut -d' ' -f1,2 "$T/tm-root.pub")"; TMBPID=$TMPID; TMBPORT=$(cat "$TMB/port"); TMBPIN=$(tm_pin "$TMB")
TMS=$(printf '7e%.0s' $(seq 1 16))
tm_alice() { "$TESTBIN" val -f "t=$H/.cca/accounts.json" 'next(v for k, v in t.items() if k == "alice@example.com" or k.endswith("(alice@example.com)"))'; }   # alice 现在走的节点
TMWAS=$(tm_alice); TMNODE=$("$TESTBIN" val -f "j=$H/.cca/config.json" -s "a2=$TMWAS" 'next(n for n in j["nodes"] if n != a2)')   # 可选节点里另一个
TMBLINK=$(tm_spec admin "$T/tm-root" "$TMBPORT" "https://127.0.0.1:$TMBPORT" "$TMBPIN" "$TMS" 1 客厅组 "$TMNODE" 2>&1)
out=$(runev CCA_TTY="$(ans "${TMBLINK%???}")" cca team join 2>&1); rc=$?
ok "cca team join：链接少了一截（校验对不上）：fail 事件 team_link，不联网" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_link\"" && [ "$(ls "$H/.cca/teams" | grep -cE "^[0-9a-f]{32}$")" = 1 ]'
: > "$T/curl.argv"; : > "$T/env.log"
out=$(runev CCA_TTY="$(ans "$TMBLINK")" cca team join --name 书房的Mac 2>&1); rc=$?
TMJOIN=$out
TMBID=$(ls "$H/.cca/teams" | grep -E '^[0-9a-f]{32}$' | grep -v "$TMID")
ok "cca team join：问邀请链接（输入不显示），加入了、取到了配置（result 的 team_joined）；邀请不在输出里，也不在子进程的命令行里" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已加入「客厅组」（127.0.0.1:${TMBPORT}）：这台设备叫 书房的Mac，现在有 1 台设备" && printf "%s" "$out" | grep -q "管理员给了这台设备 1 个账号" && [ "$(lastres)" = team_joined ] && ! printf "%s" "$out" | grep -qF "$TMS" && ! grep -qF "$TMS" "$T/curl.argv" "$T/env.log" && [ "$(stat -f %Lp "$H/.cca/teams/$TMBID/secret")" = 600 ]'
out=$(run cca team 2>&1)
ok "加入以后账号表照 Team 的配置改：alice 的节点由它定（说一声）" '[ "$(tm_alice)" = "$TMNODE" ] && [ "$TMNODE" != "$TMWAS" ] && printf "%s" "$TMJOIN" | grep -q "的出口按「客厅组」的配置固定为 ${TMNODE}（账号表里写的是 ${TMWAS}，已改回）"'
out=$(run cca team 2>&1)
ok "cca team：两个 Team，照加入的先后" 'printf "%s" "$out" | head -1 | grep -q "^书房组（${TMID:0:8}）  你创建的$" && printf "%s" "$out" | grep -A1 "^客厅组（${TMBID:0:8}）  你是成员$" | grep -qx "  配置已同步，这台设备能用 1 个账号 · 127.0.0.1:${TMBPORT}"'
out=$(runev cca team node 客厅组 2>&1); rc=$?
ok "cca team node：这台设备不是这个 Team 的管理员（fail 事件 team_not_admin）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_not_admin\""'
# App 的契约测试要的真实输出（这一节最后交给 macos/test.sh 解码）：hello、带着 Team 的 state、team ls、管理员的 team devices
mkdir -p "$T/guifx4"; gj hello > "$T/guifx4/hello.json"; run cca team ls --json > "$T/guifx4/team_list.json" 2>/dev/null
run cca team devices 书房组 --json > "$T/guifx4/team_devices.json" 2>/dev/null
out=$(gj state); printf '%s' "$out" > "$T/guifx4/state_team.json"
ok "_gui hello 说有 Team（team 是 1）；_gui state 的 config.teams 是这台设备在的两个 Team（照加入的先后：书房组是管理员，客厅组是成员、配置同步着）；team devices --json 带着 Team 的名字和配置里的账号" 'jok "d[\"team\"] == 1" < "$T/guifx4/hello.json" && printf "%s" "$out" | jok "[(t[\"id\"], t[\"name\"], t[\"role\"], t[\"state\"]) for t in d[\"config\"][\"teams\"]] == [(\"$TMID\", \"书房组\", \"admin\", \"ok\"), (\"$TMBID\", \"客厅组\", \"member\", \"ok\")]" && jok "d[\"kind\"] == \"team_devices\" and d[\"team\"] == \"$TMID\" and d[\"name\"] == \"书房组\" and \"alice@example.com\" in d[\"accounts\"][\"claude\"] and isinstance(d[\"nodes\"], list) and any(x[\"me\"] for x in d[\"devices\"])" < "$T/guifx4/team_devices.json"'
ok "_gui state：alice 是「客厅组」给的（账号的 team 是它的编号），经它的同步服务器同步（hub 是 team）；config.hubs 里有它（kind 是 team，带编号和名字）；别的账号没有 team" 'printf "%s" "$out" | jok "(lambda a: a[\"hub\"] == \"team\" and a[\"team\"] == \"$TMBID\")(next(a for a in d[\"tools\"][0][\"accounts\"] if a[\"email\"] == \"alice@example.com\")) and (\"$TMBID\", \"客厅组\") in [(h.get(\"team\"), h.get(\"team_name\")) for h in d[\"config\"][\"hubs\"] if h[\"kind\"] == \"team\"] and all(\"team\" not in a for t in d[\"tools\"] for a in t[\"accounts\"] if a[\"email\"] != \"alice@example.com\")"'
# 配置向导（10h 那几条都不在 Team 里）：已经在 Team 里的不问第 1 步。没配路由器、已有账号时只问网络出口（只有这一步：标题不写第几步）
cp "$H/.cca/config.json" "$T/cfg.onbt.bak"; cp "$H/.cca/accounts.json" "$T/tbl.onbt.bak"
"$TESTBIN" edit "c=$H/.cca/config.json" 'c["router"]={}; c.pop("onboarded", None)'
out=$(sess '{"onboard.net":[{"v":"skip"}]}' -- cca _onboard 2>&1); rc=$?
cp "$T/cfg.onbt.bak" "$H/.cca/config.json"; cp "$T/tbl.onbt.bak" "$H/.cca/accounts.json"
ok "配置向导：已经在 Team 里 → 不问加入 Team；没配路由器时只问网络出口（标题不写第几步，页说明说 Team 给的账号配好出口后自动加进来）" '[ $rc -eq 0 ] && [ "$(asks)" = onboard.net ] && evq "e.get(\"q\") == \"onboard.net\" and e[\"title\"] == \"网络出口\" and e[\"message\"].startswith(\"加入了 Team\")" && [ "$(lastres)" = onboarded ]'
out=$(runev cca team devices 客厅组 --json 2>/dev/null); rc=$?
ok "cca team devices --json：这台设备不是管理员：fail 事件 team_not_admin，stdout 没有东西（不是半截 JSON）" '[ $rc -ne 0 ] && [ -z "$out" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_not_admin\""'
out=$(runev CCA_TTY="$(ans "$TMBLINK")" cca team join 2>&1); rc=$?
ok "再拿同一个邀请加入：已经在这个 Team 里了（fail 事件 team_joined）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_joined\""'
tm_spec admin "$T/tm-root" "$TMBPORT" "https://127.0.0.1:$TMBPORT" "$TMBPIN" "$TMS" 2 改过名的组 "$TMNODE" >/dev/null 2>&1
out=$(run cca team sync 客厅组 2>&1); rc=$?
ok "cca team sync：同步到新的一版，名字照配置里的改" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "改过名的组：配置已同步" && run cca team 2>&1 | grep -q "改过名的组（${TMBID:0:8}）"'
tm_akey() { "$TESTBIN" val -f "j=$H/.cca/accounts.json" 'next(k for k in j if k == "alice@example.com" or k.endswith("(alice@example.com)"))'; }   # alice 现在的键
tm_spec admin "$T/tm-root" "$TMBPORT" "https://127.0.0.1:$TMBPORT" "$TMBPIN" "$TMS" 3 改过名的组 "$TMNODE" lock >/dev/null 2>&1
out=$(run cca team sync "${TMBID:0:8}" 2>&1); rc=$?
ok "管理员锁定了别名：同步到配置以后 alice 的别名换成 Team 给的（说一声）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "改过名的组.*team-1" && [ "$(tm_akey)" = "team-1(alice@example.com)" ]'
out=$(runev cca rename "team-1(alice@example.com)" 主号 2>&1); rc=$?
ok "cca rename：别名被 Team 锁定了的改不了（fail 事件 alias_locked，说是哪个 Team），账号表不动" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"alias_locked\" and \"改过名的组\" in e[\"message\"]" && [ "$(tm_akey)" = "team-1(alice@example.com)" ]'
out=$(gj state)
ok "_gui state：alice 的 alias_locked 是 true，别的账号是 false" 'printf "%s" "$out" | jok "[a[\"alias_locked\"] for a in d[\"tools\"][0][\"accounts\"] if a[\"email\"] == \"alice@example.com\"] == [True] and not any(a[\"alias_locked\"] for t in d[\"tools\"] for a in t[\"accounts\"] if a[\"email\"] != \"alice@example.com\")"'
out=$(run cca team leave 2>&1); rc=$?
ok "cca team leave：不止一个 Team 时要写是哪一个" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "要写是哪一个"'
out=$(tm_spec revoke "$T/tm-root" "$TMBPORT" "$TMS" 2>&1)
ok "（管理员那一头移除这台 Mac）" '[ "$out" = 200 ]'
out=$(run cca team sync 2>&1); rc=$?
ok "被管理员移除了：cca team sync 说出来（别的 Team 照常），退出码不是 0" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "改过名的组：这台设备被「改过名的组」的管理员移除了" && printf "%s" "$out" | grep -q "书房组：配置已同步" && run cca team 2>&1 | grep -q "被管理员移除了"'
out=$(runev cca team leave "${TMBID:0:8}" 2>&1); rc=$?
ok "cca team leave（成员）：App 里先发同意事件（team_leave，范围是 Team 的编号）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"team_leave\" and e[\"scope\"] == \"$TMBID\"" && [ -d "$H/.cca/teams/$TMBID" ]'
out=$(runev CCA_GRANT="team_leave:$TMBID" cca team leave "${TMBID:0:8}" 2>&1); rc=$?
ok "同意以后退出了（result 的 team_left）：本机记着的删掉，另一个 Team 还在" '[ $rc -eq 0 ] && [ "$(lastres)" = team_left ] && [ ! -e "$H/.cca/teams/$TMBID" ] && [ -d "$H/.cca/teams/$TMID" ]'
# --- 一键部署（docs/dev/team.md「部署」）：新建一个 Team，经假 ssh 装到 hubbox（cca-test hub-box 建的假服务器，tests/kit/hubbox.rs：目录当根，假 systemctl 起
#     安装脚本放上去的那一份服务端程序 app/cca-core；一台服务器上每个 Team 一个服务），装好了自动接上。Docker、容器用的空镜像、从以前 Python 的
#     那一版更新上来、网页端和证书助手、连不上、几个 Team 这些
#     细的在 tests/hub_deploy.rs。App 里新建问名字（team.new），部署问服务器（hub.deploy）、密码（hub.password）、怎么加公钥（hub.pubkey）
# 装着的这一份 cca 换成还接着 Linux 那两份辅助程序的（要传到服务器上的服务端程序就是它们）；这一节最后一次部署以后换回去
MKVER_LINUX=1 mkver "$(ver)" "$H/.cca/bin/cca"
"$TESTBIN" hub-box "$T/hubbox"
run cca team deploy --script > "$T/tmd-install.sh" 2>/dev/null; rc=$?; out=$(head -n 3 "$T/tmd-install.sh")
HBV=$(sed -n "s/^CCA_HUB_VERSION='\(.*\)'\$/\1/p" "$T/tmd-install.sh"); HB1=$(head -n 1 "$T/tmd-install.sh"); HBSUM=$(shasum -a 256 < "$HELPER_BIN" | cut -d' ' -f1)
hbcore() { sed -n "/^	cat <<'CCA_HUB_CORE_$1_EOF'\$/,/^CCA_HUB_CORE_$1_EOF\$/p" "$T/tmd-install.sh" | sed '1d;$d' | openssl base64 -d | gzip -dc | shasum -a 256 | cut -d' ' -f1; }   # hbcore 机器名：安装脚本里这种机器的服务端程序解出来的 SHA-256
ok "cca team deploy --script：打出安装脚本（带着这一版的版本号，两种机器的服务端程序解出来就是这份 cca 接着的那两份、校验值写在脚本里，sh -n 过得去；不带以前 Python 的服务端程序和网页端的文件，不带 team-deploy 给的那几项）" '[ $rc -eq 0 ] && [ "$HB1" = "#!/bin/sh" ] && [ "$HBV" = "$(ver)" ] && /bin/dash -n "$T/tmd-install.sh" && grep -qx "CCA_HUB_CORES=.X86_64 AARCH64." "$T/tmd-install.sh" && [ "$(hbcore X86_64)" = "$HBSUM" ] && [ "$(hbcore AARCH64)" = "$HBSUM" ] && grep -qx "CCA_HUB_CORE_SHA256_X86_64=.$HBSUM." "$T/tmd-install.sh" && grep -qx "CCA_HUB_CORE_SHA256_AARCH64=.$HBSUM." "$T/tmd-install.sh" && ! grep -q "^CCA_HUB_MANAGED=\|_PY_EOF\|CCA_HUB_WEB_EOF\|python3" "$T/tmd-install.sh"'
# 新建时问这台设备上哪些账号放进去（team-candidates 列出的：自己加的官方账号，和这台设备当管理员的 Team 给的；第三方 API 账号、只是成员的 Team 给的不列）
TMCAND=$(run "$HELPER_BIN" team-candidates); TMCN=$(printf '%s\n' "$TMCAND" | grep -c .)
TMCOWN=$(printf '%s\n' "$TMCAND" | awk -F '\t' '$5 == "-" { printf "%s%d", (n++ ? " " : ""), NR }')   # 自己加的是第几个：预先勾上
out=$(sess '{"team.new":[{"name":"机房组"}],"team.accounts":[{"v":""}]}' -- cca team new 2>&1); rc=$?
TMDID=$(ls "$H/.cca/teams" | grep -E '^[0-9a-f]{32}$' | grep -v "$TMID")
ok "提问会话：cca team new 不写名字：问 Team 的名字，建好了（result 的 team_created），还没接上服务器" '[ $rc -eq 0 ] && [ "$(asks)" = "team.new team.accounts" ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_created\"" && [ ${#TMDID} -eq 32 ] && run cca team 2>&1 | grep -A1 "^机房组（${TMDID:0:8}）  你创建的$" | grep -qx "  还没接上服务器"'
tmask() { "$TESTBIN" run 'ev, n, own = argv[0], int(argv[1]), argv[2]
e = next(e for e in map(json.loads, open(ev)) if e.get("q") == "team.accounts")
f = e["fields"][0]
ok = (f["kind"], f["optional"], f["min"], f["default"], f["value"], e["submit"]) == ("multi", True, 0, "", own, "新建") and len(f["options"]) == n
ok = ok and [o["value"] for o in f["options"]] == [str(i) for i in range(1, n + 1)] and all(o["note"].startswith("走 ") for o in f["options"])
ok = ok and "「机房组」" in e["message"]
sys.exit(0 if ok else 1)' "$T/ev.jsonl" "$TMCN" "$TMCOWN"
}
ok "提问会话：名字之后一页多选（team.accounts，可以都不勾）：列出这台设备上能放的账号（工具、别名、邮箱，注着走哪个节点），自己加的预先勾上（写在 value 里）；都不勾就是一个都不放" '[ "$TMCN" -gt 0 ] && [ -n "$TMCOWN" ] && tmask && [ "$(tmacc "$TMDID")" = "{}" ] && ! printf "%s" "$out" | grep -q "放进了"'
tmexp() { printf '%s\n' "$TMCAND" | "$TESTBIN" run -s "a1=$1" 'want, d = set(map(int, a1.split())), {}; [d.setdefault(c[0], {}).update({c[2]: c[5]}) for i, c in ((i, l.rstrip("\n").split("\t")) for i, l in enumerate(open("/dev/stdin"), 1)) if i in want]; print(json.dumps(d, sort_keys=True))'; }   # 这几个候选（编号）放进去以后，Team 的配置里的账号
TMC1=$(tmexp 1); TMCO=$(tmexp "$TMCOWN"); TMCON=$(printf '%s\n' $TMCOWN | grep -c .)
out=$(sess '{"team.new":[{"name":"选账号组"}],"team.accounts":[{"v":"1"}]}' -- cca team new 2>&1); rc=$?
TMXID=$(ls "$H/.cca/teams" | grep -E '^[0-9a-f]{32}$' | grep -v "$TMID" | grep -v "$TMDID")
ok "提问会话：勾了的账号连同这台设备上的节点放进去（result 说放进了几个）" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_created\" and \"放进了 1 个账号\" in e[\"message\"]" && [ ${#TMXID} -eq 32 ] && [ "$(tmacc "$TMXID")" = "$TMC1" ]'
runev CCA_GRANT="team_delete:$TMXID" cca team leave "${TMXID:0:8}" >/dev/null 2>&1
out=$(run CCA_TTY="$(ans 9 x 0)" cca team new 终端组 --device 书房的Mac 2>&1); rc=$?
TMXID=$(ls "$H/.cca/teams" | grep -E '^[0-9a-f]{32}$' | grep -v "$TMID" | grep -v "$TMDID")
ok "终端里：列出能放的账号（编号，注着走哪个节点）；没有这个编号、不是编号的重问；0 是一个都不放" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "能放进「终端组」" && printf "%s" "$out" | grep -q "^    1\. .*走 " && printf "%s" "$out" | grep -q "没有编号 9" && printf "%s" "$out" | grep -q "「x」不是编号" && ! printf "%s" "$out" | grep -q "放进了" && [ "$(tmacc "$TMXID")" = "{}" ]'
out=$(run cca team import 终端组 --mine 2>&1); rc=$?
ok "cca team import Team --mine：把这台设备上自己加的官方账号（连同现在的节点）放进去，和新建时预先勾上的那几个一样；还没接上服务器：各台设备的配置不变" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "导入了 ${TMCON} 个账号、0 个节点；各台设备的配置没有变" && [ "$(tmacc "$TMXID")" = "$TMCO" ]'
runev CCA_GRANT="team_delete:$TMXID" cca team leave "${TMXID:0:8}" >/dev/null 2>&1
out=$(run CCA_TTY="$(ans '')" cca team new 终端组 --device 书房的Mac 2>&1); rc=$?
TMXID=$(ls "$H/.cca/teams" | grep -E '^[0-9a-f]{32}$' | grep -v "$TMID" | grep -v "$TMDID")
ok "终端里直接回车：放进自己加的那几个（预先选好的）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "放进了 ${TMCON} 个账号" && [ "$(tmacc "$TMXID")" = "$TMCO" ]'
# 删除时卸不掉服务器（记下的部署是 root@127.0.0.1：假 ssh 一律连不上），App 里答「仍然删掉」：照样删，result 说哪台上的没卸掉、怎么自己卸载
"$TESTBIN" edit "a=$H/.cca/teams/$TMXID/admin.json" 'a["deploy"] = {"target": "root@127.0.0.1", "ssh_port": "", "dir": "/opt/tm-left"}'
: > "$T/ssh.log"
out=$(sess '{"consent.team_delete":[{"v":"y"}],"team.keep_server":[{"v":"y"}]}' -- cca team leave "${TMXID:0:8}" 2>&1); rc=$?
ok "App 里删除、服务器连不上（照 cca team deploy 记下的那台）：问要不要仍然删掉，答是就删（result 事件 team_left 说哪台上的没卸掉、在服务器上怎么自己卸载）" '[ $rc -eq 0 ] && [ "$(asks)" = "consent.team_delete team.keep_server" ] && grep -q "^SSH root@127.0.0.1 " "$T/ssh.log" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_left\" and \"root@127.0.0.1 上的同步服务器没卸掉\" in e[\"message\"] and \"--uninstall --dir /opt/tm-left\" in e[\"message\"]" && [ ! -e "$H/.cca/teams/$TMXID" ]'
TMN=$(ls "$H/.cca/teams" | grep -cE '^[0-9a-f]{32}$')
out=$(runev cca team new 坏组 --accounts claude:nobody@example.com 2>&1); rc=$?
ok "cca team new --accounts：写的账号这台设备上没有（不能放的也一样）：什么都不建（fail 事件 team_accounts）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_accounts\"" && printf "%s" "$out" | grep -q "这台设备上没有 claude:nobody@example.com" && [ "$(ls "$H/.cca/teams" | grep -cE "^[0-9a-f]{32}$")" = "$TMN" ]'
TMDPORT=$("$TESTBIN" port); TMDSVC="cca-team-${TMDID:0:8}"; TMDD="$T/hubbox/root/opt/$TMDSVC"
tmdpin() { "$TESTBIN" val -f "j=$H/.cca/teams/$TMDID/team.json" 'j["pins"]' 2>/dev/null; }   # 这台设备给这个 Team 的服务器钉着的指纹
: > "$T/ssh.log"
out=$(runev cca team deploy 机房组 2>&1); rc=$?
out2=$(runev cca team deploy 机房组 root@hubbox --reset 2>&1); rc2=$?
ok "cca team deploy：不在终端里、不在 App 里又没写服务器：说用法；Team 的部署没有 --reset（fail 事件 team_usage），不连服务器" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "用法: cca team deploy Team \[用户@\]主机" && [ $rc2 -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_usage\"" && [ ! -e "$TMDD" ] && ! grep -q hubbox "$T/ssh.log"'
out=$(runev cca team deploy 机房组 root@hubbox --port abc 2>&1); rc=$?
ok "参数不对（端口写错了）：辅助程序先查，不连服务器，fail 事件 team_usage" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_usage\"" && printf "%s" "$out" | grep -q -- "--port 要是 1024～65535" && ! grep -q hubbox "$T/ssh.log"'
touch "$T/hubbox/ssh_denied"; out=$(runev cca team deploy 机房组 root@hubbox 2>&1); rc=$?; rm -f "$T/hubbox/ssh_denied"
ok "SSH 登录不了：fail 事件 team_ssh（说在终端里运行），服务器上什么都没装" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_ssh\" and \"SSH 连不上 root@hubbox\" in e[\"message\"]" && [ ! -e "$TMDD" ]'
: > "$T/curl.argv"; : > "$T/env.log"
out=$(runev cca team deploy "${TMDID:0:8}" root@hubbox --port "$TMDPORT" 2>&1); rc=$?
ok "cca team deploy：经 SSH 装好（systemd；服务名、目录是这个 Team 的）、自动接上（result 事件 team_deployed）；服务器上只有公开的根公钥；地址是内网的：说一声（team_lan），手机的网页端不开；没接推送网关也说 Android 上的 cca App 由这台服务器直接推" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已部署「机房组」的同步服务器到 root@hubbox（/opt/${TMDSVC}，systemd，端口 ${TMDPORT}，服务名 ${TMDSVC}），接上了" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_deployed\"" && evbefore fail:team_lan result:team_deployed && printf "%s" "$out" | grep -q "手机的网页端没开：127.0.0.1 是内网地址" && printf "%s" "$out" | grep -q "推送：Android 上的 cca App 登记了的，会话里的通知由这台服务器直接推到手机上" && grep -q "^CCA_TEAM_ROOT=AAAA" "$TMDD/.env" && ! grep -q ADMIT "$TMDD/.env" && ! grep -rq --exclude=cca-core "PRIVATE KEY" "$TMDD/.env" "$TMDD/app" && [ "$(shasum -a 256 < "$TMDD/app/cca-core" | cut -d" " -f1)" = "$HBSUM" ] && [ ! -s "$T/hubbox/python3.log" ] && run cca team 2>&1 | grep -A1 "^机房组（${TMDID:0:8}）  你创建的$" | grep -q "^  配置已同步.* · 127.0.0.1:${TMDPORT}$"'
TMDPIN=$(tmdpin); rm -f "$TMDD/certs/cert.pem" "$TMDD/certs/key.pem"; : > "$T/ssh.log"   # 服务器上的证书没了：更新时重新生成，这台设备照新的指纹重新接上
out=$(sess '{"hub.deploy":[{"host":"hubbox","user":"root","port":"22"}]}' -- cca team deploy 机房组 2>&1); rc=$?
ok "App 里再部署（不写服务器）：一页填地址、SSH 用户、端口（标题说的是这个 Team，预填部署时记下的那台，说数据不变）；先查登录得上不，再部署：只更新（result 事件 team_deployed）；证书是新生成的：照新的指纹重新接上" '[ $rc -eq 0 ] && [ "$(asks)" = hub.deploy ] && evq "e.get(\"q\") == \"hub.deploy\" and \"机房组\" in e[\"title\"] and [f[\"id\"] for f in e[\"fields\"]] == [\"host\", \"user\", \"port\"] and [f[\"value\"] for f in e[\"fields\"]] == [\"hubbox\", \"root\", \"22\"] and \"数据不变\" in e[\"message\"]" && printf "%s" "$out" | grep -q "已更新 root@hubbox 上「机房组」的同步服务器" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_deployed\"" && grep -q "^SSH root@hubbox :: true$" "$T/ssh.log" && [ -n "$TMDPIN" ] && [ "$(tmdpin)" != "$TMDPIN" ] && run cca team 2>&1 | grep -A1 "^机房组（${TMDID:0:8}）  你创建的$" | grep -q "^  配置已同步.* · 127.0.0.1:${TMDPORT}$"'
HBPW="pw-$RANDOM$RANDOM$RANDOM"; printf '%s' "$HBPW" > "$T/hubbox/password"; : > "$T/ssh.log"; : > "$T/env.log"; : > "$T/ssh.env"; mkdir -p "$T/askpass.tmp" "$T/guifx4"
hbans='{"hub.deploy":[{"host":"nohub","user":"root","port":"22"},{"host":"hubbox","user":"root","port":"22"}],"hub.password":[{"v":"wrong-pw"},{"v":"'$HBPW'"}]}'
out=$(sess "$hbans" -- env TMPDIR="$T/askpass.tmp" cca team deploy 机房组 2>&1); rc=$?; cp "$T/ev.jsonl" "$T/guifx4/prompts_hub_deploy.jsonl"
ok "App 里部署：连不上（主机名解析不了）带着 ssh 说的原因重问；这台 Mac 的密钥登录不了时问密码（hub.password），错了重问；对了经 SSH_ASKPASS 给 ssh 部署（每次连接取一次）；密码不在事件、输出、ssh 和子进程的命令行里，临时文件都删了" '[ $rc -eq 0 ] && [ "$(asks)" = "hub.deploy hub.deploy hub.password hub.password" ] && evq "e.get(\"seq\") == 2 and \"Could not resolve hostname nohub\" in e[\"fields\"][0][\"error\"] and e[\"fields\"][0][\"value\"] == \"nohub\"" && evq "e.get(\"q\") == \"hub.password\" and [f[\"kind\"] for f in e[\"fields\"]] == [\"secret\"] and e[\"fields\"][0][\"error\"].startswith(\"密码不对，再试一次（密码没错也这样的话：服务器多半不让 root 用密码登录\")" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_deployed\"" && [ "$(grep -c "^ASKPASS rc=0 dir=$T/askpass.tmp/cca-askpass\." "$T/ssh.log")" = 3 ] && grep -q "^SSH_ASKPASS=$T/askpass.tmp/cca-askpass\." "$T/ssh.env" && ! grep -qF "$HBPW" "$T/ev.jsonl" "$T/ssh.log" "$T/env.log" "$T/ssh.env" && ! printf "%s" "$out" | grep -qF "$HBPW" && ! ls "$T/askpass.tmp" | grep -q "^cca-askpass"'
TMDENV=$(shasum < "$TMDD/.env")
out=$(sess '{"hub.deploy":[{"host":"hubbox","user":"root","port":"22"}],"hub.password":[{"v":"x1"},{"v":"x2"},{"v":"x3"}]}' -- cca team deploy 机房组 2>&1); rc=$?
rm -f "$T/hubbox/password"
ok "密码错了三次：不再问（错得太多服务器会封这个地址），fail 事件 hub_ssh，说可能是不让 root 用密码登录；服务器上什么都没动" '[ $rc -ne 0 ] && [ "$(asks)" = "hub.deploy hub.password hub.password hub.password" ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"hub_ssh\" and \"试了 3 次\" in e[\"message\"] and \"不让 root 用密码登录\" in e[\"message\"]" && ! evq "e[\"ev\"] == \"result\"" && [ "$(shasum < "$TMDD/.env")" = "$TMDENV" ]'
# 服务器只认密钥、不认这台 Mac 的（ssh_keyonly）：一页（hub.pubkey）给出在服务器上运行的那一行，加好了再查；没有密钥的先生成一把；
# 私钥有密码的选在终端里部署（terminal 事件带上服务器）
[ ! -e "$H/.ssh" ] || mv "$H/.ssh" "$T/home.ssh"
echo always > "$T/hubbox/ssh_denied"
out=$(sess '{"hub.deploy":[{"host":"hubbox","user":"root","port":"22"}],"hub.pubkey":[{"next":"keygen"},{"next":"retry"},{"next":"terminal"}]}' -- cca team deploy 机房组 2>&1); rc=$?
HKP=$(cat "$H/.ssh/id_ed25519.pub" 2>/dev/null)
ok "App 里部署、服务器只认密钥、这台 Mac 还没有密钥：先问要不要生成一把（默认生成），生成了 ~/.ssh/id_ed25519（600）；下一页给出把公钥加进 authorized_keys 的那一行；加好了再试还不认：带着原因重问；选在终端里部署：terminal 事件带上 Team、服务器和端口，退出码非 0；服务器上什么都没动" '[ $rc -ne 0 ] && [ "$(asks)" = "hub.deploy hub.pubkey hub.pubkey hub.pubkey" ] && evq "e.get(\"seq\") == 2 and [f[\"id\"] for f in e[\"fields\"]] == [\"next\"] and e[\"fields\"][0][\"default\"] == \"keygen\"" && [ -n "$HKP" ] && [ "$(stat -f %Lp "$H/.ssh/id_ed25519")" = 600 ] && evq "e.get(\"seq\") == 3 and [f[\"id\"] for f in e[\"fields\"]] == [\"cmd\", \"next\"] and e[\"fields\"][0][\"value\"] == \"mkdir -p ~/.ssh && chmod 700 ~/.ssh && echo \x27$HKP\x27 >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys\" and e[\"fields\"][0][\"error\"] == \"\"" && evq "e.get(\"seq\") == 4 and e[\"fields\"][0][\"error\"].startswith(\"还是登录不了\")" && evq "e[\"ev\"] == \"terminal\" and e[\"code\"] == \"hub_deploy\" and e[\"argv\"] == [\"team\", \"deploy\", \"${TMDID:0:8}\", \"root@hubbox\", \"-p\", \"22\"] and e[\"display\"] == \"cca team deploy ${TMDID:0:8} root@hubbox -p 22\"" && ! evq "e[\"ev\"] == \"result\"" && [ "$(shasum < "$TMDD/.env")" = "$TMDENV" ]'
echo once > "$T/hubbox/ssh_denied"
out=$(sess '{"hub.deploy":[{"host":"hubbox","user":"root","port":"22"}],"hub.pubkey":[{"next":"retry"}]}' -- cca team deploy 机房组 2>&1); rc=$?
ok "加好了公钥再试：登录上了，接着部署（只更新，result 事件 team_deployed）；已经有密钥的不再问要不要生成" '[ $rc -eq 0 ] && [ "$(asks)" = "hub.deploy hub.pubkey" ] && evq "e.get(\"q\") == \"hub.pubkey\" and [f[\"id\"] for f in e[\"fields\"]] == [\"cmd\", \"next\"]" && [ "$(lastres)" = team_deployed ] && [ ! -e "$T/hubbox/ssh_denied" ]'
rm -rf "$H/.ssh"; [ ! -e "$T/home.ssh" ] || mv "$T/home.ssh" "$H/.ssh"
out=$(run CCA_TTY="$(ans '' '' '')" cca team deploy 机房组 2>&1); rc=$?
ok "终端里不写服务器（App 里「改在终端里完成」）：问地址、SSH 用户、端口（都预填部署时记下的：hubbox、root、22），再部署（只更新）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已更新 root@hubbox 上「机房组」的同步服务器"'
# 托管平台只有 Railway：不写平台就是它（以前问选哪个）；写 sealos 交给辅助程序，说不再支持、换什么，什么都不生成
out=$(run cca team hosted 机房组 --dir "$T/tm-hosted" 2>&1); rc=$?
ok "cca team hosted：生成部署到托管平台的文件、打出步骤（环境变量里是公开的根公钥），说接上的那一行" '[ $rc -eq 0 ] && [ -x "$T/tm-hosted/cca-core" ] && [ "$(shasum -a 256 < "$T/tm-hosted/cca-core" | cut -d" " -f1)" = "$HBSUM" ] && [ "$(ls "$T/tm-hosted" | LC_ALL=C sort | tr "\n" " ")" = "Dockerfile README.md cca-core " ] && grep -qx "FROM scratch" "$T/tm-hosted/Dockerfile" && grep -qx "CMD \[\"/cca-core\", \"team-server\"\]" "$T/tm-hosted/Dockerfile" && grep -q "^ENV CCA_HUB_HOSTED=1 CCA_TEAM_ROOT=AAAA" "$T/tm-hosted/Dockerfile" && printf "%s" "$out" | grep -q "railway up --detach" && printf "%s" "$out" | grep -q "cca team attach ${TMDID:0:8} https://"'
out=$(runev cca team hosted 机房组 sealos --dir "$T/tm-sealos" 2>&1); rc=$?
ok "cca team hosted 机房组 sealos：不再支持 Sealos（fail 事件 team_usage，说换 Railway 或者自己的服务器），什么都不生成" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "不再支持 Sealos：部署到 Railway，或者自己的服务器（cca team deploy）" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_usage\"" && [ ! -e "$T/tm-sealos" ]'
# 删除 Team（管理员的 cca team leave）：先经 SSH 卸掉它的同步服务器（cca team deploy 记下了装到哪：root@hubbox、端口 22、/opt/<服务名>），
# 卸好了才删这台设备上的。卸不成：命令行里不删，说加 --keep-server；App 里问要不要照样删（team.keep_server）。安装脚本的 --uninstall 细的在
# tests/hub_deploy.rs
out=$(runev CCA_GRANT="team_delete:$TMDID" cca team leave "${TMDID:0:8}" root@nohub 2>&1); rc=$?
ok "cca team leave（管理员，写了服务器）：SSH 连不上就不删（fail 事件 team_ssh，说确定只删这台设备上的要加 --keep-server）；服务器上、这台设备上都没动" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"team_ssh\" and \"root@nohub\" in e[\"message\"] and \"cca team leave ${TMDID:0:8} --keep-server\" in e[\"message\"]" && [ -d "$H/.cca/teams/$TMDID" ] && [ -e "$TMDD/.env" ]'
out=$(run cca team leave "${TMDID:0:8}" root@hubbox --keep-server 2>&1); rc=$?
ok "--keep-server 是不卸载：不能再写服务器" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "不用再写服务器" && [ -d "$H/.cca/teams/$TMDID" ]'
out=$(sess '{"consent.team_delete":[{"v":"y"}],"team.keep_server":[{"v":"n"}]}' -- cca team leave "${TMDID:0:8}" root@hubbox --dir /opt/cca-team-elsewhere 2>&1); rc=$?
ok "App 里删除：先问同意（consent.team_delete：说经 SSH 登录哪台、删掉哪个目录、根密钥）；那个目录里没装（卸不成）：问要不要仍然删掉（team.keep_server，默认否，说服务器上怎么自己卸载），答否就不删" '[ $rc -ne 0 ] && [ "$(asks)" = "consent.team_delete team.keep_server" ] && evq "e.get(\"q\") == \"consent.team_delete\" and e[\"title\"] == \"删除 Team\" and \"root@hubbox\" in e[\"fields\"][0][\"detail\"] and \"/opt/cca-team-elsewhere\" in e[\"fields\"][0][\"detail\"] and \"根密钥\" in e[\"fields\"][0][\"detail\"]" && evq "e.get(\"q\") == \"team.keep_server\" and e[\"fields\"][0][\"default\"] == \"n\" and \"--uninstall --dir /opt/cca-team-elsewhere\" in e[\"fields\"][0][\"detail\"]" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"cancelled\"" && [ -d "$H/.cca/teams/$TMDID" ] && [ -e "$TMDD/.env" ]'
# 部署时写了私钥（-i：记下的是绝对路径，tests/hub_deploy.rs 测记下来）：App 里删除照它登录（App 里没法写 -i）。它登录不了、服务器只认密钥：
# 不问加公钥那一页（ssh 只试写的那把，这台 Mac 默认的那把加上去也没用），算没卸成，问要不要照样删（原因里说是哪把私钥）
: > "$T/hub_id"
"$TESTBIN" edit -s "a2=$T/hub_id" "a=$H/.cca/teams/$TMDID/admin.json" 'a["deploy"]["identity"] = a2'
# 再部署（更新）也照部署时记下的：App 里那一页预填它、说照哪把私钥登录，填的就是它时查登录、部署的 ssh 都带着那把私钥（App 里没法写
# -i）；终端里写的就是它、没写 -p、-i 时照记下的端口、私钥。部署记录里接着记着它
tmdident() { "$TESTBIN" val -f "j=$H/.cca/teams/$TMDID/admin.json" 'j["deploy"].get("identity", "")' 2>/dev/null; }
tmdtarget() { "$TESTBIN" edit -s "a2=$1" "a=$H/.cca/teams/$TMDID/admin.json" 'a["deploy"]["target"] = a2'; }
# 记下的目标没写用户（cca team deploy 机房组 hubbox：照 ssh 的配置）：SSH 用户那一栏可以空着，空着交上来的就是记下的那台
tmdtarget hubbox; : > "$T/ssh.env"
out=$(sess '{"hub.deploy":[{"host":"hubbox","user":"","port":"22"}]}' -- cca team deploy 机房组 2>&1); rc=$?
ok "记下的目标没写用户：App 里那一页的 SSH 用户预填空的（这一栏可以空着），空着交上来就是记下的那台：照记下的私钥登录，ssh 的目标不带用户；部署记录照旧" '[ $rc -eq 0 ] && [ "$(asks)" = hub.deploy ] && evq "e.get(\"q\") == \"hub.deploy\" and [f[\"value\"] for f in e[\"fields\"]] == [\"hubbox\", \"\", \"22\"] and [bool(f.get(\"optional\")) for f in e[\"fields\"]] == [False, True, False]" && [ "$(lastres)" = team_deployed ] && grep "^ARGV" "$T/ssh.env" | grep -v " -G " | grep -q " hubbox " && ! grep "^ARGV" "$T/ssh.env" | grep -q "@hubbox" && ! grep "^ARGV" "$T/ssh.env" | grep -v " -G " | grep -qvF -- "-i $T/hub_id -o IdentitiesOnly=yes" && [ "$(tmdident)" = "$T/hub_id" ] && "$TESTBIN" run -f "j=$H/.cca/teams/$TMDID/admin.json" "sys.exit(j[\"deploy\"][\"target\"] != \"hubbox\")"'
tmdtarget root@hubbox; : > "$T/ssh.env"
out=$(sess '{"hub.deploy":[{"host":"hubbox","user":"root","port":"22"}]}' -- cca team deploy 机房组 2>&1); rc=$?
ok "App 里再部署、部署时写了私钥：那一页预填记下的那台、说照哪把私钥登录；查登录、部署的 ssh 都带着它，部署记录里接着记着" '[ $rc -eq 0 ] && [ "$(asks)" = hub.deploy ] && evq "e.get(\"q\") == \"hub.deploy\" and [f[\"value\"] for f in e[\"fields\"]] == [\"hubbox\", \"root\", \"22\"] and \"照部署时写的私钥（$T/hub_id）\" in e[\"message\"]" && [ "$(lastres)" = team_deployed ] && [ "$(grep "^ARGV" "$T/ssh.env" | grep -vc " -G ")" -ge 2 ] && ! grep "^ARGV" "$T/ssh.env" | grep -v " -G " | grep -qvF -- "-i $T/hub_id -o IdentitiesOnly=yes" && [ "$(tmdident)" = "$T/hub_id" ]'
: > "$T/ssh.env"
out=$(runev cca team deploy 机房组 root@hubbox 2>&1); rc=$?
ok "终端里再部署、写的就是记下的那台、没写 -p、-i：照记下的端口、私钥登录（说用的是哪把），部署记录里接着记着" '[ $rc -eq 0 ] && [ "$(lastres)" = team_deployed ] && grep "^ARGV" "$T/ssh.env" | grep -v " -G " | grep -F -- " -p 22 " | grep -qF -- "-i $T/hub_id -o IdentitiesOnly=yes" && printf "%s" "$out" | grep -qF "用私钥 $T/hub_id 登录" && [ "$(tmdident)" = "$T/hub_id" ]'
mkver "$(ver)" "$H/.cca/bin/cca"   # 换回只接着这台机器的辅助程序的那一份：后面的用例照旧
echo always > "$T/hubbox/ssh_denied"
out=$(sess '{"consent.team_delete":[{"v":"y"}],"team.keep_server":[{"v":"n"}]}' -- cca team leave 机房组 2>&1); rc=$?
rm -f "$T/hubbox/ssh_denied"
ok "App 里删除，部署时写了私钥：同意的说明里说用哪把登录；它登录不了、服务器只认密钥：不问加公钥那一页，问要不要仍然删掉（原因里说不认哪把私钥），答否就不删" '[ $rc -ne 0 ] && [ "$(asks)" = "consent.team_delete team.keep_server" ] && evq "e.get(\"q\") == \"consent.team_delete\" and \"私钥 $T/hub_id\" in e[\"fields\"][0][\"detail\"]" && evq "e.get(\"q\") == \"team.keep_server\" and \"不认私钥 $T/hub_id\" in e[\"fields\"][0][\"detail\"]" && [ -d "$H/.cca/teams/$TMDID" ] && [ -e "$TMDD/.env" ]'
printf '%s' "$HBPW" > "$T/hubbox/password"; : > "$T/ssh.log"; : > "$T/ssh.env"
out=$(sess '{"consent.team_delete":[{"v":"y"}],"hub.password":[{"v":"'$HBPW'"}]}' -- env TMPDIR="$T/askpass.tmp" cca team leave 机房组 2>&1); rc=$?; cp "$T/ev.jsonl" "$T/guifx4/prompts_team_delete.jsonl"
rm -f "$T/hubbox/password"
ok "App 里删除，照部署时记下的卸载（先照记下的私钥查登录）：它登录不了、服务器认密码时问密码（hub.password，说只用在这一次卸载），经 SSH_ASKPASS 给 ssh；停掉这个 Team 的服务、删掉程序和数据，再删掉这台设备上的（result 事件 team_left 说卸掉了哪台上的哪个目录）；密码不在事件、输出里" '[ $rc -eq 0 ] && [ "$(asks)" = "consent.team_delete hub.password" ] && evq "e.get(\"q\") == \"hub.password\" and \"这一次卸载\" in e[\"message\"] and \"私钥 $T/hub_id 登录不了 hubbox\" in e[\"message\"]" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"team_left\" and \"卸掉了 root@hubbox 上的同步服务器（/opt/${TMDSVC}）\" in e[\"message\"]" && grep -q "^ASKPASS rc=0 dir=$T/askpass.tmp/cca-askpass\." "$T/ssh.log" && grep "^ARGV" "$T/ssh.env" | grep -F -- "BatchMode=yes" | grep -qF -- "-i $T/hub_id -o IdentitiesOnly=yes" && [ ! -e "$TMDD" ] && [ ! -e "$T/hubbox/server.$TMDSVC.pid" ] && [ ! -e "$H/.cca/teams/$TMDID" ] && [ -d "$H/.cca/teams/$TMID" ] && ! grep -qF "$HBPW" "$T/ev.jsonl" "$T/ssh.log" && ! printf "%s" "$out" | grep -qF "$HBPW"'
: > "$T/ssh.log"
out=$(runev CCA_GRANT="team_delete:$TMID" cca team leave --keep-server 2>&1); rc=$?
ok "管理员 --keep-server：不碰服务器（说它留着、怎么自己卸载），这台设备上不再有这个 Team" '[ $rc -eq 0 ] && [ "$(lastres)" = team_left ] && printf "%s" "$out" | grep -q "留着不卸，要自己卸载（在服务器上运行 sudo sh cca-hub-install.sh --uninstall --dir /opt/cca-team-${TMID:0:8}）" && ! grep -qE "^SSH ([^ ]*@)?(127\.0\.0\.1|hubbox) " "$T/ssh.log" && [ ! -e "$H/.cca/teams/$TMID" ] && run cca team 2>&1 | grep -q "还不在任何 Team 里"'
# --- 换了版本以后的第一条命令（update_after）：各个 Team 同步配置这次不等间隔（在后台）。照 update/ran（上一次运行的版本）认；以前的
#     版本不记 ran：没有 ran、有更新留下的上一个版本（update/cca.prev.version）也算换了版本，全新安装的两样都没有，不算。这台 Mac
#     先拿一个新的邀请重新加入客厅组（照文档独立实现的那一头 tm_spec 扮演管理员）
TMUP="$H/.cca/update"; TMS3=$(printf '3a%.0s' $(seq 1 16))
tmu_mt() { stat -f %m "$H/.cca/teams/checked" 2>/dev/null; }   # 上一次同步配置的时候（钩子做了就会变）
tmu_back() { touch -t "$(date -v-30M +%Y%m%d%H%M.%S)" "$H/.cca/teams/checked"; }   # 半个小时前刚做过：平时这时不再做
tmu_seq() { "$TESTBIN" val -f "j=$H/.cca/teams/$TMBID/doc.json" 'j["seq"]' 2>/dev/null; }   # 这台设备手里客厅组的配置是第几版
tmu_seq_is() { local i; for i in $(seq 1 300); do [ "$(tmu_seq)" = "$1" ] && return 0; sleep 0.1; done; return 1; }   # 等后台同步到这一版（名字先写进 team.json、再写 doc.json）
mv "$TMUP/cca.prev.version" "$T/tmu.prev" 2>/dev/null   # 更新留下的上一个版本下面自己摆（前面退回过的话本来就没有），最后放回原样
TMB3LINK=$(tm_spec admin "$T/tm-root" "$TMBPORT" "https://127.0.0.1:$TMBPORT" "$TMBPIN" "$TMS3" 1 客厅组 "$TMNODE" 2>&1)
out=$(run CCA_TTY="$(ans "$TMB3LINK")" cca team join --name 书房的Mac 2>&1); rc=$?
# 4.0.23 留下的「Gemini 别名」（Gemini 的 App 窗口，4.0.24 去掉了）和一个没有 cca 标记的：换了版本以后的第一条命令照标记删（Gemini 账号的启动器同步一次）
GWA="$H/Applications/Gemini alice.app"; GWN="$H/Applications/Gemini 笔记.app"
mkdir -p "$GWA/Contents/Resources" "$GWN/Contents/Resources"; printf '{"id": "alice", "key": "alice(alice@example.com)", "tool": "agy-gemini"}\n' > "$GWA/Contents/Resources/cca-launcher.json"
tmu_back; mt0=$(tmu_mt); run cca ls >/dev/null 2>&1
ok "版本没换（update/ran 就是现在的版本）：同步配置照常按间隔，不提前" '[ $rc -eq 0 ] && [ "$(tmu_seq)" = 1 ] && [ "$(cat "$TMUP/ran")" = "$(ver)" ] && [ "$(tmu_mt)" = "$mt0" ]'
rm -f "$TMUP/ran"; run cca ls >/dev/null 2>&1
ok "全新安装（没有 update/ran，也没有更新留下的上一个版本）：不算换了版本，只记下现在的版本" '[ "$(cat "$TMUP/ran")" = "$(ver)" ] && [ "$(tmu_mt)" = "$mt0" ]'
GWKEPT=no; [ -d "$GWA" ] && GWKEPT=yes   # 版本没换、全新安装：都不清
tm_spec admin "$T/tm-root" "$TMBPORT" "https://127.0.0.1:$TMBPORT" "$TMBPIN" "$TMS3" 2 换了版本的组 "$TMNODE" >/dev/null 2>&1   # 管理员发布了新的一版（改了名字）
rm -f "$TMUP/ran"; echo 0.0.1 > "$TMUP/cca.prev.version"
run cca ls >/dev/null 2>&1; tmu_seq_is 2
ok "从不记 update/ran 的旧版本更新上来（有更新留下的上一个版本）的第一条命令：不等一个小时，在后台马上同步一次配置（拿到管理员刚发布的那一版，名字跟着改）；记下现在的版本" '[ "$(tmu_seq)" = 2 ] && [ "$(tmu_mt)" != "$mt0" ] && run cca team 2>&1 | grep -q "换了版本的组（${TMBID:0:8}）" && [ "$(cat "$TMUP/ran")" = "$(ver)" ]'
ok "换了版本以后的第一条命令也清掉 4.0.23 留下的「Gemini 别名」启动器（标记 agy-gemini）；没有 cca 标记的不动；版本没换、全新安装时不清" '[ "$GWKEPT" = yes ] && [ ! -e "$GWA" ] && [ -d "$GWN" ]'
rm -rf "$GWN"
tm_spec admin "$T/tm-root" "$TMBPORT" "https://127.0.0.1:$TMBPORT" "$TMBPIN" "$TMS3" 3 客厅组 "$TMNODE" >/dev/null 2>&1   # 又发布了一版（名字改回来）
rm -f "$TMUP/cca.prev.version"; tmu_back; echo 0.0.1 > "$TMUP/ran"
run cca ls >/dev/null 2>&1; tmu_seq_is 3
ok "update/ran 记着的是别的版本（换了版本）：第一条命令同样在后台马上同步一次配置；记下现在的版本" '[ "$(tmu_seq)" = 3 ] && run cca team 2>&1 | grep -q "客厅组（${TMBID:0:8}）" && [ "$(cat "$TMUP/ran")" = "$(ver)" ]'
runev CCA_GRANT="team_leave:$TMBID" cca team leave "${TMBID:0:8}" >/dev/null 2>&1
mv "$T/tmu.prev" "$TMUP/cca.prev.version" 2>/dev/null
if command -v swiftc >/dev/null 2>&1 && [ -f "$D/../macos/test.sh" ]; then
	ok "App 的契约测试：Swift 模型解码真实的带着 Team 的 _gui state、cca team ls --json、cca team devices --json、部署时的提问（macos/test.sh）" 'bash "$D/../macos/test.sh" "$T/guifx4" > "$T/contract4.log" 2>&1'
fi
tm_stop "$TMAPID" "$TMBPID"
rm -rf "$H/.cca/teams" "$TMA" "$TMB"
cp "$T/tm-accounts.bak" "$H/.cca/accounts.json"; cp "$T/tm-config.bak" "$H/.cca/config.json"   # 账号表、配置照这一节开头的还原，路由器跟着同步回去
run cca router sync >/dev/null 2>&1
ok "这一节结束：账号表照开头的还原了" '[ "$(tm_alice)" = "$TMWAS" ]'
fi
if sect 11b4 after 11b1; then
# 11b4. 内置代理：在外面、这台 Mac 上又没有 Clash 客户端时，用界面 App 托管的 mihomo 内核（假的：状态在 $T/core；假 open 打开
#       界面 App 时像 App 那样在后台运行 cca _core run）。内核文件按写死的 SHA256 校验（mkver 换成了假内核的），节点定义在家时
#       从路由器拷（core/nodes.json），再补 Team 的配置带的节点。这台 Mac 不在任何 Team 里，
#       结束时都还原。路由器上的节点是 US-A～D 和 HK-A2，可选节点也是这几个
node_rn HK-A 192.0.2.5 HK-A2 192.0.2.5; oc_restart; run CCA_TTY="$(ans '' '' '' y '1 2 3 4 5' y)" cca router setup >/dev/null 2>&1   # 可选节点带上 HK-A2
creloads() { grep -c '^RELOAD$' "$CD/core.log" 2>/dev/null || echo 0; }
cnames() { "$TESTBIN" val -f "j=$1" '",".join(p["name"] for p in j["proxies"])'; }
ccfg() { "$TESTBIN" check -f "c=$CN/config.yaml" -- "$1"; }   # 内置代理的配置（c）满足条件
nodes_wait() { local i; for i in $(seq 1 80); do [ -f "$CN/nodes.json" ] && [ ! -d "$H/.cca/core-nodes.lock" ] && return 0; sleep 0.1; done; return 1; }
cp "$H/.cca/config.json" "$T/config.core"; cp "$H/.cca/accounts.json" "$T/accounts.core"
run cca local off >/dev/null 2>&1
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c.pop('local', None)"   # 连 local 一起清掉（上一句 cca local off 记的 core_off）：模拟全新机器，在家照样拷节点
rm -f "$CN"/mihomo-v*   # 11b3d 实测 Team 的节点时已经下过内核：这一节从没下过内核的机器开始（同意之后第一次下载、校验）
edit_table 'j["alice@example.com"] = "US-A"'
mkdir -p "$GA/Contents/MacOS"
printf '<plist><dict><key>CFBundleIdentifier</key><string>local.cca.app</string><key>CFBundleShortVersionString</key><string>%s</string></dict></plist>' "$(ver)" > "$GA/Contents/Info.plist"
: > ssh.log; : > open.log
run cca @alice --version >/dev/null 2>&1; nodes_wait
ok "在家启动账号：没有 Clash 客户端的机器在后台从路由器拷一份节点定义（只留可选节点；600，目录 700，临时文件不留）" '[ "$(cnames "$CN/nodes.json")" = US-A,US-B,US-C,US-D,HK-A2 ] && [ "$(stat -f %Lp "$CN/nodes.json")" = 600 ] && [ "$(stat -f %Lp "$CN")" = 700 ] && grep -q "sh -s defs" ssh.log && grep -q "\"password\"" "$CN/nodes.json" && [ -z "$(ls "$H/.cca" | grep "^defs\.")" ]'
: > ssh.log; run cca @alice --version >/dev/null 2>&1; sleep 1
ok "节点定义还新（12 小时内、可选节点没变）：不再拷" '! grep -q "sh -s defs" ssh.log'
out=$(run cca local off 2>&1)
ok "还没配置本机客户端时 cca local off：关掉内置代理的准备（记下 core_off），拷来的节点删掉" 'printf "%s" "$out" | grep -q "已关掉内置代理的准备" && cfgok "c[\"local\"] == {\"core_off\": \"1\"}" && [ ! -e "$CN/nodes.json" ]'
: > ssh.log; run cca @alice --version >/dev/null 2>&1; sleep 1
ok "关掉了：在家不再拷节点定义" '! grep -q "sh -s defs" ssh.log && [ ! -e "$CN/nodes.json" ]'
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['local'] = {}"; run cca _core-nodes >/dev/null 2>&1
# 经 dialer-proxy 连的节点：它用到的节点（不是可选节点的 HOP-A）也拷；指向策略组的不要（内置代理里没有那个组，带上它整份配置都加载不了）
cp "$RC" "$T/rc.core"; cp "$H/.cca/config.json" "$T/config.core2"
ruby -e 'f = ARGV[0]; s = File.read(f); s.sub!(/^proxies:\n( *)- /) { i = $1; "proxies:\n" + ["{name: US-E, type: ss, server: 192.0.2.6, port: 8388, cipher: aes-128-gcm, password: x, dialer-proxy: HOP-A}", "{name: US-F, type: ss, server: 192.0.2.7, port: 8388, cipher: aes-128-gcm, password: x, dialer-proxy: \"🚀 节点选择\"}", "{name: HOP-A, type: ss, server: 192.0.2.8, port: 8388, cipher: aes-128-gcm, password: x}"].map { |x| "#{i}- #{x}\n" }.join + "#{i}- " } or abort; File.write(f, s)' "$RC"   # 照它第一项的缩进插在最前面
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['nodes'] += ['US-E', 'US-F']"
run cca _core-nodes >/dev/null 2>&1
ok "拷节点定义：可选节点经 dialer-proxy 用到的 HOP-A 也拷；dialer-proxy 指向策略组的 US-F 不要" '[ "$(cnames "$CN/nodes.json")" = US-E,HOP-A,US-A,US-B,US-C,US-D,HK-A2 ]'
cp "$T/rc.core" "$RC"; cp "$T/config.core2" "$H/.cca/config.json"; run cca _core-nodes >/dev/null 2>&1
# 路由器端 defs 自己写 JSON（拷的那台机器上不用 ruby）：和 ruby 把配置读出来再 JSON.generate 的逐项一样（引号、反斜杠、控制字符、
# emoji、整数和大整数、小数、true/false/null、空的 {} []、不是字符串的键、锚点和合并）
ruby -e 'f = ARGV[0]; s = File.read(f); s.sub!(/^proxies:\n( *)- /) { i = $1; "proxies:\n" + ["{name: \"🇺🇸 美国 \\\"A\\\" \\\\ 反斜杠\", type: ss, server: 192.0.2.31, port: 8388, cipher: aes-128-gcm, password: \"p\\\"a\\\\ss\\tx\\u0001y\\nz\", udp: true, tfo: false, plugin: ~, ratio: 1.5, big: 12345678901234567890, alpn: [h2, \"http/1.1\"], ws-opts: {path: /ws, headers: {Host: example.com}}, e1: {}, e2: [], 1: one}", "&A1 {name: N-A1, type: ss, server: 192.0.2.32, port: 8388, cipher: aes-128-gcm, password: x, smux: {enabled: true, protocol: h2mux}}", "{<<: *A1, name: N-A2, server: 192.0.2.33}"].map { |x| "#{i}- #{x}\n" }.join + "#{i}- " } or abort; File.write(f, s)' "$RC"
rr defs > "$T/defs.out" 2>&1
ruby -E UTF-8 -ryaml -rjson -e 'c = begin YAML.load(File.read(ARGV[0]), aliases: true) rescue ArgumentError; YAML.load_file(ARGV[0]) end; print JSON.generate({"proxies" => c["proxies"].select { |p| p.is_a?(Hash) }})' "$RC" > "$T/defs.want"
ok "路由器端 defs 自己写 JSON（最后一行是结束标记）：和 ruby 读出来再 JSON.generate 的一样（引号、反斜杠、控制字符、emoji、大整数、小数、null、空的 {} []、不是字符串的键、锚点和合并）" '"$TESTBIN" check -t "g=$T/defs.out" -f "w=$T/defs.want" "e=\"\n# cca-defs-end\n\"; p=json.loads(g[:-len(e)])[\"proxies\"] if g.endswith(e) else None; p == w[\"proxies\"] and p[0][\"password\"] == \"p\\\"a\\\\ss\\tx\\x01y\\nz\" and p[0][\"big\"] == 12345678901234567890 and p[2][\"smux\"] == {\"enabled\": True, \"protocol\": \"h2mux\"} and p[2][\"server\"] == \"192.0.2.33\""'
cp "$T/rc.core" "$RC"
# 这台机器上没有 ruby（Linux 服务器默认没装）：照样拷（本机的 ruby 换成一调用就记一笔、失败的假的；路由器那边照常用真的）
mkdir -p "$T/noruby"; printf '#!/bin/sh\necho "LOCAL RUBY $*" >> "$CCA_T/noruby.log"\nexit 127\n' > "$T/noruby/ruby"; chmod +x "$T/noruby/ruby"
printf '#!/bin/sh\nexec %s "$@"\n' "$(PATH=/opt/homebrew/bin:/usr/bin:/bin command -v ruby)" > "$T/rbin/ruby"; chmod +x "$T/rbin/ruby"
NORUBY="$T/noruby:$T/bin:$H/.local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
rm -f "$CN/nodes.json"; : > "$T/noruby.log"; : > ssh.log
run PATH="$NORUBY" cca _core-nodes >/dev/null 2>&1
ok "拷节点定义：这台机器上不用 ruby（JSON 由路由器端写好，这边由辅助程序读）" '[ ! -s "$T/noruby.log" ] && grep -q "sh -s defs" ssh.log && [ "$(cnames "$CN/nodes.json")" = US-A,US-B,US-C,US-D,HK-A2 ] && [ "$(stat -f %Lp "$CN/nodes.json")" = 600 ]'
printf '#!/bin/sh\n%s "$@" | head -c 300\n' "$(PATH=/opt/homebrew/bin:/usr/bin:/bin command -v ruby)" > "$T/rbin/ruby"   # 路由器那边只输出了前 300 个字节（连接断了）
rm -f "$CN/nodes.json"
run PATH="$NORUBY" cca _core-nodes >/dev/null 2>&1
ok "拷节点定义：没读到结束标记（没拷完整）就不写" '[ ! -e "$CN/nodes.json" ] && [ -z "$(ls "$CN" | grep "^nodes\.json\.")" ]'
rm -f "$T/rbin/ruby"; run cca _core-nodes >/dev/null 2>&1
touch "$T/away"; : > ssh.log; : > open.log; : > gh.log; : > curl.log
out=$(runev cca @alice --version 2>&1); rc=$?
ok "在外面、没有 Clash 客户端、非交互（界面 App）：记一条 consent（builtin_core），不下载、不启动" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"builtin_core\" and e[\"grant\"] == \"builtin_core\"" && ! grep -q "GH mihomo" gh.log && ! cfgok "c[\"local\"].get(\"client\")"'
out=$(run cca @alice --version 2>&1); rc=$?
ok "在外面、还没配置内置代理、非交互（Dock 上的启动器、脚本）：说明可以用内置代理，交给终端（cca local setup），不启动" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "在终端里运行 cca local setup 配置一次" && ! cfgok "c[\"local\"].get(\"client\")" && ! grep -q "GH mihomo" gh.log'
out=$(runev CCA_GRANT=builtin_core cca @alice --version 2>&1); rc=$?
ok "界面 App 里同意之后（带着授权重跑）：改用内置代理：下载内核（按 SHA256 校验），在后台打开界面 App（--core），App 起内核，账号照常启动" '[ $rc -eq 3 ] && cfgok "c[\"local\"][\"client\"] == \"builtin\"" && [ -x "$CN/mihomo-v1.19.33" ] && grep -q "^GH mihomo mihomo-darwin-.*-v1.19.33.gz$" gh.log && grep -qF "OPEN [-g] [$GA] [--args] [--core]" open.log && grep -qx START "$CD/core.log" && [ "$(cat "$CD/home")" = "$CN" ] && [ "$(cat "$CN/mihomo.pid")" = "$(cat "$CD/pid")" ] && [ -z "$(ls "$CN" | grep "^dl\.")" ]'
ok "在外面：经内置代理的 7901 出去（CCA-1 选中 US-A），Claude Code 拿到的代理也是它；不连路由器" '[ "$(csel CCA-1)" = US-A ] && grep -q "CURL via local:7901 https://claude.ai/cdn-cgi/trace" curl.log && lastenv | grep -q "https_proxy=http://127.0.0.1:7901" && [ ! -s ssh.log ]'
run cca usage alice >/dev/null 2>&1
ok "在外面 cca usage：经内置代理的端口查" 'grep "^USAGE: " claude.log | tail -n 1 | grep -q "email=alice@example.com https_proxy=http://127.0.0.1:7901"'
ok "内置代理的配置（600）：只有 127.0.0.1 上的入站（各自直通 CCA-n）、可选节点、一条 MATCH,REJECT；不开通用的代理端口、TUN、DNS；控制接口只开 Unix socket，不记选中的节点" '[ "$(stat -f %Lp "$CN/config.yaml")" = 600 ] && ccfg "all(l[\"listen\"] == \"127.0.0.1\" and l[\"proxy\"] == \"CCA-%d\" % (l[\"port\"] - 7900) for l in c[\"listeners\"]) and c[\"rules\"] == [\"MATCH,REJECT\"] and not any(k in c for k in (\"port\", \"mixed-port\", \"socks-port\", \"tun\", \"dns\", \"external-controller\")) and c[\"external-controller-unix\"].endswith(\".sock\") and c[\"profile\"][\"store-selected\"] is False and [p[\"name\"] for p in c[\"proxies\"]] == [\"US-A\", \"US-B\", \"US-C\", \"US-D\", \"HK-A2\"] and c[\"proxy-groups\"][0][\"proxies\"][0] == \"US-A\""'
# 别的程序开着 TUN（Clash 客户端的虚拟网卡模式、VPN）：去节点的流量走虚拟网卡时，内核的出站绑定到物理网卡（macOS 的 interface-name）
cp "$CN/config.yaml" "$T/core.notun"; n0=$(creloads); touch "$T/tun"
out=$(run cca @alice --version 2>&1); rc=$?
ok "开着 TUN（去公网的路由走 utun9）：内置代理的出站绑定物理网卡 en0、重新加载一次，照常启动；系统的 DNS 经物理网卡到得了就不另配 DNS" '[ $rc -eq 3 ] && [ "$(creloads)" = $((n0 + 1)) ] && ccfg "c[\"interface-name\"] == \"en0\" and \"dns\" not in c" && printf "%s" "$out" | grep -q "别的程序开着虚拟网卡 utun9（Clash 客户端的 TUN、VPN 这类）：内置代理连节点时绑定物理网卡 en0" && grep -q "CURL via local:7901 https://claude.ai/cdn-cgi/trace" curl.log'
run cca @alice --version >/dev/null 2>&1
out=$(run cca local 2>&1)
ok "开着 TUN 再启动：不再重新加载；cca local 说出站绑定了哪块网卡" '[ "$(creloads)" = $((n0 + 1)) ] && printf "%s" "$out" | grep -q "绑定物理网卡 en0，绕开它"'
out=$(gj state)
ok "开着 TUN：_gui state 的本机端口池是同步好的（摘要里带着绑定的网卡）" 'printf "%s" "$out" | jok "d[\"routing\"][\"local_sync\"] == \"ok\""'
printf 'nameserver 198.18.0.2\nnameserver 127.0.0.1\n' > "$T/resolv.conf"
out=$(run cca @alice --version 2>&1); rc=$?
ok "系统的 DNS 是 TUN 自己的地址（走虚拟网卡）、本机的：改用物理网卡从 DHCP 拿到的 DNS 解析节点的域名，重新加载一次" '[ $rc -eq 3 ] && [ "$(creloads)" = $((n0 + 2)) ] && ccfg "c[\"interface-name\"] == \"en0\" and c[\"dns\"][\"nameserver\"] == [\"192.0.2.53\"] and c[\"dns\"][\"default-nameserver\"] == [\"192.0.2.53\"]" && printf "%s" "$out" | grep -q "节点的域名经 192.0.2.53 解析"'
printf 'nameserver 192.0.2.53\n' > "$T/resolv.conf"
cfgset() { "$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "$1"; }
cfgset 'c["core_bind"] = False'
run cca @alice --version >/dev/null 2>&1
ok "config.json 的 core_bind: false：开着 TUN 也不绑定" 'ccfg "\"interface-name\" not in c and \"dns\" not in c"'
cfgset 'c.pop("core_bind")'; rm -f "$T/tun"
run cca @alice --version >/dev/null 2>&1
ok "关掉 TUN：配置和开 TUN 以前逐字节一样（不绑定、不配 DNS）" 'cmp -s "$T/core.notun" "$CN/config.yaml"'
# 在外面经 ZeroTier、VPN 也连得到家里的路由器（去路由器的路由走虚拟网卡）：不算在家，照样走内置代理；绑定物理网卡探路由器
mkdir -p "$T/route_if"; echo feth9 > "$T/route_if/192.0.2.10"; touch "$T/vpn"; : > ssh.log; : > curl.log; : > nc.log
out=$(run cca @alice --version 2>&1); rc=$?
ok "在外面经 ZeroTier 连得到路由器（路由走 feth9）：绑定物理网卡探不通，不算在家，经内置代理出去，不连路由器" '[ $rc -eq 3 ] && grep -q "CURL via local:7901 https://claude.ai/cdn-cgi/trace" curl.log && ! grep -q "CURL via :" curl.log && [ ! -s ssh.log ] && grep -q "^NC -z -G 1 -b en0 192.0.2.10 " nc.log'
out=$(run cca local 2>&1)
ok "cca local：说路由器只经虚拟网卡连得到、不算在家" 'printf "%s" "$out" | grep -q "路由器 192.0.2.10 只经虚拟网卡 feth9（VPN、ZeroTier 这类）连得到，不算在家：账号走内置代理的端口"'
out=$(gj live)
ok "_gui live：经 ZeroTier 连得到路由器时看内置代理（不算在家），路由器算连得上" 'printf "%s" "$out" | jok "d[\"route\"] == \"local\" and d[\"at_home\"] is False and d[\"router\"][\"reachable\"] is True and d[\"router\"][\"error\"] is None"'
: > curl.log
out=$(run CCA_ROUTE=router cca @alice --version 2>&1); rc=$?
ok "设成只走路由器（route: router）：经 ZeroTier 照样走路由器的端口" '[ $rc -eq 3 ] && grep -q "CURL via :7901 https://claude.ai/cdn-cgi/trace" curl.log && ! grep -q "CURL via local:" curl.log'
rm -f "$T/vpn"; : > curl.log
out=$(run cca local 2>&1)
ok "ZeroTier 也连不上了：照旧说连不上路由器" 'printf "%s" "$out" | grep -q "现在连不上路由器 192.0.2.10：账号走内置代理的端口"'
rm -rf "$T/route_if"
n0=$(creloads); : > open.log; : > gh.log
run cca @alice --version >/dev/null 2>&1
ok "再启动：内核在跑，不再下载、不打开界面 App、不重新加载" '[ "$(creloads)" = "$n0" ] && [ ! -s open.log ] && ! grep -q "GH mihomo" gh.log'
printf US-B > "$CD/sel/CCA-1"
run cca @alice --version >/dev/null 2>&1
ok "选中被改：启动前经控制接口纠正回 US-A，不重新加载" '[ "$(csel CCA-1)" = US-A ] && [ "$(creloads)" = "$n0" ]'
# 经内置代理的出口检测没成：第二次的同时收着内核的日志（控制接口的 /logs），照它连节点时最后报的错说原因；报错的原话（带着节点的地址）不说，只说日志在哪
klog() { printf '{"type":"warning","payload":"[TCP] dial %s 127.0.0.1:50000 --\\u003e claude.ai:443 error: %s"}\n' "$1" "$2"; }
{ klog CCA-1 "192.0.2.1:8388 connect error: dial tcp 192.0.2.1:8388: i/o timeout"; klog CCA-1 "192.0.2.1:8388 connect error: context deadline exceeded"; klog CCA-2 EOF; } > "$CD/logs"
mkdir -p "$T/trace_fail" "$T/exittmp"; echo 1 > "$T/trace_fail/7901"; : > curl.log
out=$(run TMPDIR="$T/exittmp" cca @alice --version 2>&1); rc=$?
ok "经内置代理的出口检测头一次没成、第二次成了：照常启动，不说原因，收日志的文件删掉" '[ $rc -eq 3 ] && [ "$(grep -c "CURL via local:7901 https://claude.ai/cdn-cgi/trace" curl.log)" = 2 ] && ! printf "%s" "$out" | grep -q "拿不到" && [ -z "$(ls "$T/exittmp" | grep "^cca-exit")" ]'
echo 9 > "$T/trace_fail/7901"
out=$(runev TMPDIR="$T/exittmp" cca @alice --version 2>&1); rc=$?
ok "两次都没成：不启动，原因照内核给这个账号最后报的那个错说，多说一句可能是什么造成的，日志在哪；不说节点的地址，收日志的文件和 curl 都不留" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "拿不到 claude.ai 看到的出口 IP：节点的服务器没有回应" && printf "%s" "$out" | grep -qF "也可能是它截住了连接" && printf "%s" "$out" | grep -qF "内置代理的日志：~/Library/Caches/local.cca.app/core.log" && ! printf "%s" "$out" | grep -qF "192.0.2.1" && [ -z "$(ls "$T/exittmp" | grep "^cca-exit")" ] && ! pgrep -f "$T/fake_logs" >/dev/null'
ok "给界面 App 的失败原因（no_exit_ip）、health.json 的 why 和 note 也是这几句" 'evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"no_exit_ip\" and e[\"message\"] == \"拿不到 claude.ai 看到的出口 IP：节点的服务器没有回应\"" && gj state | jok "has(acct(0, \"alice@example.com\")[\"health\"], {\"result\": \"no_exit\", \"route\": \"local\", \"why\": \"节点的服务器没有回应\"}) and \"OpenClash\" in acct(0, \"alice@example.com\")[\"health\"][\"note\"]"'
rm -rf "$T/trace_fail" "$T/exittmp" "$CD/logs"; run cca @alice --version >/dev/null 2>&1
edit_table 'j["alice@example.com"] = "US-C"'
run cca @alice --version >/dev/null 2>&1
ok "换节点：经控制接口切到 US-C，不重新加载；配置里 CCA-1 的第一个成员也换成 US-C（内核重启后照样选它）" '[ "$(csel CCA-1)" = US-C ] && [ "$(creloads)" = "$n0" ] && ccfg "c[\"proxy-groups\"][0][\"proxies\"][0] == \"US-C\""'
cp "$CN/nodes.json" "$T/nodes.core.complete"
"$TESTBIN" edit "j=$CN/nodes.json" "j['proxies']=[x for x in j['proxies'] if x['name']!='US-D']"
edit_table 'j["alice@example.com"] = "US-D"'
out=$(run cca @alice --version 2>&1); rc=$?
ok "账号的节点内置代理里没有定义：重新加载（组里 REJECT 排第一），不启动，说明怎么补" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "内置代理里没有节点「US-D」的定义" && [ "$(csel CCA-1)" = REJECT ] && [ "$(creloads)" = $((n0 + 1)) ]'
out=$(run cca local 2>&1)
ok "cca local：内置代理的端口和选中的节点；节点定义从哪来、缺哪个" 'printf "%s" "$out" | grep -q "内置代理（控制接口 unix:" && printf "%s" "$out" | grep -q "CCA-1  127.0.0.1:7901  监听中  → REJECT" && printf "%s" "$out" | grep -q "节点定义：从路由器拷的 4 个" && printf "%s" "$out" | grep -q "没有定义的节点：US-D"'
# 别的账号的节点内置代理里没有定义（Team 不再给它、也就不再带它的节点，账号还留在这台设备上）：那个组里本来就是 REJECT 排第一，
# 核对时照它，不当成切换失败（以前要它切到 US-D：控制接口回 400，整个端口池停下，alice 也启动不了）。用 Codex 的 dave：端口池不变大
dkey=$("$TESTBIN" val -f "t=$H/.cca/codex.json" 'next(k for k in t if "dave@example.com" in k)')
dnode0=$("$TESTBIN" val -f "t=$H/.cca/codex.json" 'next(v for k, v in t.items() if "dave@example.com" in k)')
edit_table 'j["alice@example.com"] = "US-A"'; edit_table "j['$dkey'] = 'US-D'" "$H/.cca/codex.json"
out=$(run cca @alice --version 2>&1); rc=$?
dslot=$(( $(cfgv 'next(p for k, p in c["codex"]["ports"].items() if "dave@example.com" in k)') - 7900 ))
ok "别的账号（Codex 的 dave）的节点内置代理里没有定义：它的槽位留在 REJECT、不当成切换失败，alice 照常启动，不重新加载" '[ $rc -eq 3 ] && [ "$dslot" -gt 1 ] && [ "$(csel CCA-1)" = US-A ] && [ "$(csel "CCA-$dslot")" = REJECT ] && [ "$(creloads)" = $((n0 + 1)) ] && ! printf "%s" "$out" | grep -q "未能核实\|没有就绪"'
edit_table "j['$dkey'] = '$dnode0'" "$H/.cca/codex.json"; edit_table 'j["alice@example.com"] = "US-D"'
# Team 的配置带的节点补上路由器那份里没有的（和往路由器里补的同一套规则：同名的以路由器的为准）；在 Team 里才有（tm_fake 写一个
# 加入了的 Team，它只带节点、不给账号）
tm_fake 客厅组 '{"nodes": {"group": "OpenAi", "proxies": [{"name": "US-D", "type": "ss", "server": "192.0.2.4", "port": 8388, "cipher": "aes-128-gcm", "password": "x"}, {"name": "US-A", "type": "ss", "server": "192.0.2.99", "port": 8388, "cipher": "aes-128-gcm", "password": "y"}, {"name": "AI-Z", "type": "ss", "server": "192.0.2.29", "port": 8388, "cipher": "aes-128-gcm", "password": "x"}]}}' >/dev/null
out=$(run cca @alice --version 2>&1); rc=$?
ok "Team 的配置带的节点补上缺的 US-D：重新加载一次，照常启动；同名的 US-A 以路由器的为准，不是可选节点的 AI-Z 不放" '[ $rc -eq 3 ] && [ "$(csel CCA-1)" = US-D ] && [ "$(creloads)" = $((n0 + 2)) ] && ccfg "[p[\"name\"] for p in c[\"proxies\"]] == [\"US-A\", \"US-B\", \"US-C\", \"HK-A2\", \"US-D\"] and c[\"proxies\"][0][\"server\"] == \"192.0.2.1\""'
rm -rf "$H/.cca/teams"; edit_table 'j["alice@example.com"] = "US-A"'   # 不在 Team 里了
cp "$T/nodes.core.complete" "$CN/nodes.json"   # 缺节点负例结束：恢复 dave 所需的 US-D，后续功能测试仍要求全池核验通过
run cca @alice --version >/dev/null 2>&1
edit_table 'j.update({"u%d@example.com" % i: "US-B" for i in range(3, 11)})'
n0=$(creloads)
run cca @alice --version >/dev/null 2>&1
ok "端口池要扩容（第 9 个账号起）：内置代理重新加载一次配置，变成 16 个端口" '[ "$(creloads)" = $((n0 + 1)) ] && grep -qx 7916 "$CD/listening" && [ "$(csel CCA-1)" = US-A ]'
edit_table '[j.pop("u%d@example.com" % i) for i in range(3, 11)]'
echo 192.0.2.2 > "$CD/reject_text"
out=$(run cca @alice --version 2>&1); rc=$?
ok "内置代理的内核不收新配置：说明原因，不启动" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "内置代理的内核没接受新配置（HTTP 400）"'
rm -f "$CD/reject_text"
run cca @alice --version >/dev/null 2>&1
ok "内核收下了：端口池缩回 8 个" '! grep -qx 7909 "$CD/listening" && grep -qx 7908 "$CD/listening"'
out=$(gj state)
ok "_gui state：本机客户端是内置代理（名字由 cca 给），已经同步" 'printf "%s" "$out" | jok "has(d[\"config\"][\"local\"], {\"configured\": True, \"client\": \"builtin\", \"name\": \"内置代理\"}) and has(d[\"config\"][\"local\"][\"udp\"], {\"node\": None, \"state\": \"off\", \"installed\": False, \"running\": False, \"other_vpn\": None, \"paused\": False}) and d[\"routing\"][\"local_sync\"] == \"ok\""'
out=$(gj live)
ok "_gui live：在外面看内置代理：在运行，alice 的槽位正常" 'printf "%s" "$out" | jok "d[\"route\"] == \"local\" and d[\"local\"][\"name\"] == \"内置代理\" and d[\"local\"][\"running\"] is True and d[\"slots\"][0][\"state\"] == \"ok\""'
# 内核文件校验不对、界面 App 没装
core_stop; rm -f "$CN"/mihomo-v*
for f in "$T"/mihomo/*.gz; do cp "$f" "$f.orig"; printf x >> "$f"; done
out=$(run cca @alice --version 2>&1); rc=$?
ok "下载的内核校验不对：不用它（临时文件删掉），不启动，说明原因" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "下载的文件校验不对" && [ ! -e "$CN/mihomo-v1.19.33" ] && [ -z "$(ls "$CN" | grep "^dl\.")" ] && [ ! -f "$CD/up" ]'
for f in "$T"/mihomo/*.gz; do mv "$f.orig" "$f"; done
mv "$GA" "$GA.off"
out=$(runev cca @alice --version 2>&1); rc=$?
ok "没装界面 App、非交互（启动器、脚本）：说明，交给终端（cca local setup）" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"terminal\" and e[\"code\"] == \"local_setup\"" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"local_unavailable\"" && [ ! -f "$CD/up" ]'
mv "$GA.off" "$GA"
run cca @alice --version >/dev/null 2>&1
ok "装回界面 App：再下载内核、起内核，照常启动" '[ -x "$CN/mihomo-v1.19.33" ] && [ -f "$CD/up" ] && [ "$(csel CCA-1)" = US-A ]'
# 终端里（交互）在外面、还没配置本机客户端：照 cca local setup 的流程问（用内置代理吗）
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['local'] = {}"
out=$(run CCA_TTY="$(ans y)" cca @alice --version 2>&1); rc=$?
ok "终端里在外面、还没配置本机客户端：照 cca local setup 问（用内置代理吗），答 y 照常启动" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "用内置代理吗" && cfgok "c[\"local\"][\"client\"] == \"builtin\"" && [ "$(csel CCA-1)" = US-A ]'
# 关掉、在家重新配置
run cca local off >/dev/null 2>&1
ok "cca local off：关掉内置代理（记下关掉过），节点定义和配置删掉，停掉内核（界面 App 没开着时）；内核文件留着" 'cfgok "c[\"local\"] == {\"core_off\": \"1\"}" && [ ! -e "$CN/nodes.json" ] && [ ! -e "$CN/config.yaml" ] && [ ! -f "$CD/up" ] && [ -x "$CN/mihomo-v1.19.33" ]'
out=$(run CCA_GUI_OS=15 cca @alice --version 2>&1); rc=$?
ok "macOS 26 以下也能用内置代理（内核由 cca 在后台无头运行，不要界面 App）：还没配置时交给 cca local setup，不再说要 macOS 26" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "cca local setup" && ! printf "%s" "$out" | grep -q "要 macOS 26"'
rm -f "$T/away"; : > ssh.log
run cca @alice --version >/dev/null 2>&1; sleep 1
ok "关掉过内置代理：在家不再拷节点定义" '! grep -q "sh -s defs" ssh.log && [ ! -e "$CN/nodes.json" ]'
mkdir -p "$T/route_if"; echo utun9 > "$T/route_if/192.0.2.10"; : > curl.log; : > nc.log
out=$(run cca @alice --version 2>&1); rc=$?
ok "在家开着 TUN、去路由器的路由走 utun9：绑定物理网卡探得通，照样算在家、走路由器的端口" '[ $rc -eq 3 ] && grep -q "CURL via :7901 https://claude.ai/cdn-cgi/trace" curl.log && grep -q "^NC -z -G 1 -b en0 192.0.2.10 " nc.log'
rm -rf "$T/route_if"
out=$(run CCA_TTY="$(ans y)" cca local setup 2>&1)
ok "cca local setup：用内置代理（问一句），在家先从路由器拷节点定义，然后让内核就绪" 'printf "%s" "$out" | grep -q "用内置代理吗" && printf "%s" "$out" | grep -q "本机端口池已就绪：内置代理 127.0.0.1:7901" && cfgok "c[\"local\"][\"client\"] == \"builtin\"" && [ "$(cnames "$CN/nodes.json")" = US-A,US-B,US-C,US-D,HK-A2 ] && [ -f "$CD/up" ]'
# 自定义节点：分享链接 / Clash 节点块 → 内核 -t 校验 → 存进 core/custom-nodes.json（600），名字加进可选节点（配置了路由器的同步时也写进路由器，见 11b2c）
cp "$H/.cca/config.json" "$T/cfg.cn.bak"
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c.pop('router',None)"
out=$(sess '{"add.basic":[{"email":"cn@example.com","alias":""}]}' --eof-at add.node -- cca add 2>&1); rc=$?
ok "加账号选节点：没有路由器、能用内置代理时，末尾多一项「自定义代理…」（选它可粘贴分享链接 / Clash 节点）" '[ "$(asks)" = "add.basic add.node" ] && evq "e.get(\"q\") == \"add.node\" and any(\"自定义代理\" in o[\"label\"] for o in e[\"fields\"][0][\"options\"])"'
VMLINK=vmess://$("$TESTBIN" run "print(json.dumps({'ps':'My Node','add':'198.51.100.9','port':'443','id':'uu','aid':'0','net':'ws','host':'h.example.com','path':'/p','tls':'tls','scy':'auto'}), end='')" | "$TESTBIN" b64)
n0=$(creloads)
out=$(run cca node add "$VMLINK" 2>&1); rc=$?
ok "cca node add 分享链接：解析 vmess、内核 -t 校验、存进 custom-nodes.json（600），名字加进可选节点" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "加好了自定义节点「My Node」" && [ "$(stat -f %Lp "$CN/custom-nodes.json")" = 600 ] && "$TESTBIN" check -f "j=$CN/custom-nodes.json" "p=j[\"proxies\"][0]; p[\"name\"]==\"My Node\" and p[\"server\"]==\"198.51.100.9\" and p[\"type\"]==\"vmess\" and p[\"network\"]==\"ws\"" && cfgok "\"My Node\" in c[\"nodes\"]"'
ok "cca node add 时内置代理在跑：端口池马上跟上（重新加载一次，不等在外面启动账号），_gui state 的本机端口池是同步好的" '[ "$(creloads)" = $((n0 + 1)) ] && ccfg "any(p[\"name\"] == \"My Node\" for p in c[\"proxies\"])" && gj state | jok "d[\"routing\"][\"local_sync\"] == \"ok\""'
ok "cca node ls：列出自定义节点（名字、类型、服务器:端口）" 'run cca node ls 2>&1 | grep -q "My Node（vmess 198.51.100.9:443）"'
out=$(run cca node add "这不是节点配置" 2>&1); rc=$?
ok "cca node add 认不出的内容：报错、不存（custom-nodes.json 还是只有一个）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "认不出" && "$TESTBIN" check -f "j=$CN/custom-nodes.json" "len(j[\"proxies\"])==1"'
echo "203.0.113.77" > "$T/core/reject_text"
out=$(run cca node add "vless://u@203.0.113.77:443?security=tls#Bad" 2>&1); rc=$?
rm -f "$T/core/reject_text"
ok "cca node add 内核 -t 校验没过：报错、不存" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "校验没通过" && "$TESTBIN" check -f "j=$CN/custom-nodes.json" "len(j[\"proxies\"])==1"'
"$TESTBIN" edit --unicode "t=$H/.cca/accounts.json" "t[\"甲(z@example.com)\"]=\"My Node\""
out=$(run cca node rm "My Node" 2>&1); rc=$?
ok "cca node rm：还有账号在用时不删（说哪个账号在用）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "还有账号在用" && cfgok "\"My Node\" in c[\"nodes\"]"'
"$TESTBIN" edit --unicode "t=$H/.cca/accounts.json" "t.pop(\"甲(z@example.com)\",None)"
n0=$(creloads); out=$(run cca node rm "My Node" 2>&1); rc=$?
ok "cca node rm：从 custom-nodes.json 和可选节点里去掉" '[ $rc -eq 0 ] && ! cfgok "\"My Node\" in c[\"nodes\"]" && "$TESTBIN" check -f "j=$CN/custom-nodes.json" "not j[\"proxies\"]"'
ok "cca node rm 时内置代理在跑：端口池马上跟上（重新加载一次），_gui state 的本机端口池还是同步好的" '[ "$(creloads)" = $((n0 + 1)) ] && ccfg "not any(p[\"name\"] == \"My Node\" for p in c[\"proxies\"])" && gj state | jok "d[\"routing\"][\"local_sync\"] == \"ok\""'
cp "$T/cfg.cn.bak" "$H/.cca/config.json"; touch "$T/away"; : > ssh.log
out=$(run cca node add "$VMLINK" 2>&1); rc=$?
ok "配置了路由器的机器也能加自定义节点（同步时写进路由器的配置文件，见 11b2c）；在外面时不碰路由器，说回家后下次启动时同步" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "加好了自定义节点「My Node」" && printf "%s" "$out" | grep -q "回到家里的网络后，下次启动 cca 时会自动同步" && ! grep -q "^SSH " ssh.log'
cp "$T/cfg.cn.bak" "$H/.cca/config.json"; rm -f "$CN/custom-nodes.json" "$T/away"
rm -f "$CN"/mihomo-v*; : > gh.log
run cca @alice --version >/dev/null 2>&1
for i in $(seq 1 50); do [ -x "$CN/mihomo-v1.19.33" ] && [ ! -d "$H/.cca/core-nodes.lock" ] && break; sleep 0.1; done
ok "已经用内置代理、内核文件不在（比如 cca 升级换了内核版本）：在家启动后在后台先下好（在外面直连 GitHub 可能很慢）" '[ -x "$CN/mihomo-v1.19.33" ] && grep -q "^GH mihomo" gh.log'
# 端口池跟上（core_follow）：在家启动账号时内置代理在跑、端口池旧了（这里直接把记下的摘要改旧：拷来的节点定义、账号表、别的程序的 TUN
# 变了都是这样）：账号照常走路由器，在后台让内置代理重新加载一次。以前只在外面启动账号时才更新，在家时「节点分流」页一直说本机的端口还没更新
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['local']['applied'] = 'stale'"
out=$(gj state)
ok "端口池旧了：_gui state 的本机端口池是 pending" 'printf "%s" "$out" | jok "d[\"routing\"][\"local_sync\"] == \"pending\""'
n0=$(creloads); : > curl.log
run cca @alice --version >/dev/null 2>&1; rc=$?
for i in $(seq 1 50); do [ "$(creloads)" != "$n0" ] && [ ! -d "$H/.cca/core-nodes.lock" ] && break; sleep 0.1; done
out=$(gj state)
ok "在家启动账号、内置代理在跑、端口池旧了：照常走路由器的端口，在后台让内置代理重新加载一次，之后 _gui state 的本机端口池是同步好的" '[ $rc -eq 3 ] && grep -q "CURL via :7901 https://claude.ai/cdn-cgi/trace" curl.log && [ "$(creloads)" = $((n0 + 1)) ] && printf "%s" "$out" | jok "d[\"routing\"][\"local_sync\"] == \"ok\""'
n0=$(creloads)
run cca @alice --version >/dev/null 2>&1; sleep 0.5
ok "端口池已经是最新的：在家启动账号不再重新加载" '[ "$(creloads)" = "$n0" ] && [ ! -d "$H/.cca/core-nodes.lock" ]'
# 只是账号换了节点（Team 的配置改了、直接改了账号表）：端口池的结构没变，不重新加载，在家时也马上经控制接口切过去（以前等到在外面启动账号才切）
cf0=$(csel CCA-1); [ "$cf0" = US-B ] && cf1=US-C || cf1=US-B
edit_table 'j["alice@example.com"] = "'"$cf1"'"'
n0=$(creloads); run cca @alice --version >/dev/null 2>&1; rc=$?
ok "在家、内置代理在跑，账号换了节点：同步路由器时内置代理的槽位也经控制接口切过去，不重新加载" '[ $rc -eq 3 ] && [ "$(csel CCA-1)" = "$cf1" ] && [ "$(creloads)" = "$n0" ] && [ "$(sel CCA-1)" = "$cf1" ]'
edit_table 'j["alice@example.com"] = "'"$cf0"'"'; run cca @alice --version >/dev/null 2>&1
# 同步路由器时从可选节点里去掉了路由器上没有的（nodes_gone）：端口池的结构变了，在跑的内核这时就跟上。US-Z 先让端口池带上（cca local setup
# 照现在的可选节点重新加载一次），路由器上没有它
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['nodes'].append('US-Z')"; run CCA_TTY="$(ans)" cca local setup >/dev/null 2>&1
ok "（前提）可选节点里有路由器上没有的 US-Z，内置代理的端口池带着它、是同步好的" 'gj state | jok "d[\"routing\"][\"local_sync\"] == \"ok\" and \"US-Z\" in d[\"config\"][\"nodes\"]"'
n0=$(creloads); out=$(run cca router sync 2>&1 </dev/null); rc=$?
ok "在家、内置代理在跑，同步路由器时去掉了路由器上没有的可选节点：内置代理跟着重新加载一次，_gui state 的本机端口池还是同步好的（不说本机的端口还没更新）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "• 路由器上已经没有节点 US-Z，也没有账号在用" && [ "$(creloads)" = $((n0 + 1)) ] && gj state | jok "d[\"routing\"][\"local_sync\"] == \"ok\" and \"US-Z\" not in d[\"config\"][\"nodes\"]"'
# 「配置路由器…」（cca router setup）里重新选了可选节点：在跑的内核也马上跟上，新选上的节点从路由器拷来定义。App 里先去掉没有账号在用的
# HK-A2，再在终端里选回来
rnames=$(run cca router nodes 2>/dev/null </dev/null); rpick() { printf '%s\n' "$rnames" | grep -nxE "$1" | cut -d: -f1 | tr '\n' ' '; }   # 路由器上的节点在列表里的编号
n0=$(creloads)
out=$(sess '{"router.basic":[{"host":"192.0.2.10","user":"root","port":"22"}],"router.nodes":[{"v":"'"$(rpick 'US-[A-D]')"'"}],"consent.router_reload":[{"v":"y"}]}' -- cca router setup 2>&1); rc=$?
ok "在家、内置代理在跑，App 的「配置路由器…」里去掉一个可选节点：内置代理跟着重新加载一次，_gui state 的本机端口池还是同步好的" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"router_ready\"" && cfgok "c[\"nodes\"] == [\"US-A\", \"US-B\", \"US-C\", \"US-D\"]" && [ "$(creloads)" = $((n0 + 1)) ] && ccfg "[p[\"name\"] for p in c[\"proxies\"]] == [\"US-A\", \"US-B\", \"US-C\", \"US-D\"]" && gj state | jok "d[\"routing\"][\"local_sync\"] == \"ok\""'
"$TESTBIN" edit "j=$CN/nodes.json" "j['proxies']=[x for x in j['proxies'] if x['name']!='HK-A2']"; n0=$(creloads)
out=$(run CCA_TTY="$(ans '' '' '' y "$(rpick 'US-[A-D]|HK-A2')" y)" cca router setup 2>&1); rc=$?
ok "终端里 cca router setup 选回来：内置代理也马上跟上，新选上的 HK-A2 从路由器拷来了定义（在外面就用得了，不等下次在家启动账号）" '[ $rc -eq 0 ] && cfgok "c[\"nodes\"] == [\"US-A\", \"US-B\", \"US-C\", \"US-D\", \"HK-A2\"]" && [ "$(creloads)" = $((n0 + 1)) ] && ccfg "any(p[\"name\"] == \"HK-A2\" for p in c[\"proxies\"])" && gj state | jok "d[\"routing\"][\"local_sync\"] == \"ok\""'
# 内核由界面 App 起（cca _core run）：照刚写好的配置起，记下端口池已同步（不然 App 刚起好内核时分流页也说本机的端口还没更新）
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['local']['applied'] = 'stale'"
core_stop; n0=$(creloads)
( run cca _core run >> "$CD/app.log" 2>&1 < /dev/null & )
for i in $(seq 1 50); do [ -f "$CD/up" ] && break; sleep 0.1; done
out=$(gj state)
ok "界面 App 起内核（cca _core run）：照最新的配置起，记下端口池已同步，不用再重新加载" '[ -f "$CD/up" ] && [ "$(creloads)" = "$n0" ] && printf "%s" "$out" | jok "d[\"routing\"][\"local_sync\"] == \"ok\""'
# 内核只由一个程序托管：另一份界面 App（自己放进 /Applications 的那种）再运行 cca _core run 时，在跑的内核不动，第二个退出（退出码 75）；以前
# 两份 App 一起开着就一直互相停对方的内核。假的 App 像 CoreHost 那样运行 cca _core run：结果记在 core/名字.rc、.log，自己的进程号在 .pid；
# 参数 again：有了 core/again 以后再起一次（App 重启自己的内核）；参数 touched：等 cca 碰过 core/config.yaml 才起（App 盯着它）
mkdir -p "$T/other/cca.app/Contents/MacOS"; cp "$GA/Contents/Info.plist" "$T/other/cca.app/Contents/Info.plist"
cat > "$T/other/cca.app/Contents/MacOS/cca" <<'S'
#!/bin/bash
f="$CCA_T/core/$1"; echo $$ > "$f.pid"; rm -f "$f.rc"
[ "${2:-}" != touched ] || while [ "$(stat -f %m "$CCA_T/home/.cca/core/config.yaml")" -lt 1600000000 ]; do sleep 0.1; done
cca _core run > "$f.log" 2>&1 < /dev/null & k=$!
[ "${2:-}" != again ] || { while [ ! -f "$CCA_T/core/again" ]; do sleep 0.1; done; cca _core run > "$f.log" 2>&1 < /dev/null & k=$!; }
wait $k; echo $? > "$f.rc"
S
chmod 755 "$T/other/cca.app/Contents/MacOS/cca"
other() { run "$T/other/cca.app/Contents/MacOS/cca" "$@" > /dev/null 2>&1; }
other_done() {   # other_done 名字 后台的进程号：等那份假 App 运行完（最多 10 秒）。保护坏了的话 _core run 起了自己的内核、不退出：停掉它和它起的，用例判失败而不是一直等
	local i
	for i in $(seq 1 100); do [ -f "$CD/$1.rc" ] && break; sleep 0.1; done
	[ -f "$CD/$1.rc" ] || { pkill -P "$(cat "$CD/$1.pid")" 2>/dev/null; kill "$(cat "$CD/$1.pid")" 2>/dev/null; }
	wait "$2" 2>/dev/null
	[ -f "$CD/$1.rc" ]
}
newpid() { local i; for i in $(seq 1 80); do [ -f "$CD/up" ] && [ "$(cat "$CD/pid")" != "$1" ] && return 0; sleep 0.1; done; return 1; }   # newpid 进程号：等内核换成别的进程、起来
p0=$(cat "$CD/pid"); rm -f "$CD/again"; other h1 again & hpid=$!
newpid "$p0"; rc=$?; p1=$(cat "$CD/pid")
ok "在跑的内核没有程序托管着（上面起的，起它的已经退出了）：另一份界面 App 起内核时停掉它，换成自己的" '[ $rc -eq 0 ] && ! kill -0 "$p0" 2>/dev/null && kill -0 "$p1"'
other h2 & h2p=$!; other_done h2 "$h2p"
ok "别的界面 App 正托管着内核时 cca _core run：不动它、也不再起一个，退出码 75，说是谁在运行着" '[ "$(cat "$CD/h2.rc" 2>/dev/null)" = 75 ] && [ "$(cat "$CD/pid")" = "$p1" ] && kill -0 "$p1" && [ -f "$CD/up" ] && grep -qE "内置代理的内核已经由 .*/other/cca.app（进程 $(cat "$CD/h1.pid")）运行着" "$CD/h2.log"'
touch "$CD/again"; newpid "$p1"; rc=$?; p2=$(cat "$CD/pid")
ok "托管着它的那个程序自己再起一次（重启内核）：照常换掉" '[ $rc -eq 0 ] && ! kill -0 "$p1" 2>/dev/null && kill -0 "$p2"'
kill -9 "$(cat "$CD/h1.pid")"; wait $hpid 2>/dev/null; other h3 & hpid=$!
newpid "$p2"; rc=$?
ok "托管它的程序崩溃了、内核还留着：下一个起内核的停掉它，换成自己的" '[ $rc -eq 0 ] && ! kill -0 "$p2" 2>/dev/null && [ "$(ps -p "$(cat "$CD/pid")" -o ppid= | tr -d " ")" = "$(cat "$CD/h3.pid")" ]'
core_stop; other_done h3 "$hpid"
# 开着的是放在别处的另一份：内核由它起，不再打开 ~/Applications 里的那一份；打开界面 App 时说还开着另一份
printf '%s\n' "/usr/bin/other --x" "$T/other/cca.app/Contents/MacOS/cca --core" "$T/repo/macos/build/cca.app/Contents/MacOS/cca" > "$T/gui_copies"
touch "$T/away"; : > open.log; touch -t 202001010000 "$CN/config.yaml"; other h4 touched & hpid=$!
out=$(run cca @alice --version 2>&1); rc=$?
ok "在外面启动账号、开着的是放在别处的另一份界面 App：碰一下配置提醒它起内核，不再打开一份" '[ $rc -eq 3 ] && ! grep -q -- "--core" open.log && [ "$(ps -p "$(cat "$CD/pid")" -o ppid= | tr -d " ")" = "$(cat "$CD/h4.pid")" ]'
rm -f "$T/away"; : > open.log
out=$(run cca gui 2>&1); rc=$?
ok "cca gui：说还开着另一份、cca 装的和更新的是哪一份，照常打开（开发时编出来的那一份不算）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "另外还开着一份界面 App：$T/other/cca.app。只用一份就行，cca 安装、更新的是 ~/Applications/cca.app" && grep -qF "$GA" open.log'
rm -f "$T/gui_copies" "$CD/again"; core_stop; other_done h4 "$hpid"; run cca @alice --version >/dev/null 2>&1
# 配置本机出口的表单（local.builtin）：GUI 里问一句用不用内置代理
"$TESTBIN" edit --unicode "c=$H/.cca/config.json" "(c.get('local') or {}).pop('client', None)"   # 前面已把 local.client 设成 builtin；清掉它，cmd_local_setup 才会问 local.builtin
: > env.log
out=$(sess '{"local.builtin":[{"v":"y"}]}' -- cca local setup 2>&1); rc=$?
ok "提问会话：配置本机出口：GUI 问用不用内置代理，答是就配好（有结果事件）" '[ $rc -eq 0 ] && [ "$(asks)" = local.builtin ] && evq "e.get(\"q\") == \"local.builtin\" and e[\"fields\"][0][\"kind\"] == \"confirm\"" && cfgok "c[\"local\"][\"client\"] == \"builtin\"" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"local_ready\"" && [ -f "$CD/up" ]'
# 还原：配置、账号表还原
core_stop; rm -rf "$GA" "$CN"
cp "$T/config.core" "$H/.cca/config.json"; cp "$T/accounts.core" "$H/.cca/accounts.json"

fi
if sect 11b4r after 11b1 with swift; then
# 11b4r. 代理中转（cca relay，docs/dev/relay.md）：一个只写进来的 Team（tm_fake，不联网）带着两个中转（HK-B 普通节点、SG-CF 走 Cloudflare）
#        和要经中转连的节点 US-A。路由器上：同步时写进运行配置（中转的策略组、US-A 的 dialer-proxy），换中转只切策略组、不重载，测延迟问
#        控制接口（假的：router/delay 里写着几毫秒），测速在路由器上跑（假 curl：cfcurl，cf.log），优选 IP 变了要重载（先问）；内置代理
#        （假内核：core/delay）各选各的，优选 IP 变了直接重新加载。再加入一个 Team（备用组），它也要 US-A 经自己的中转连：先问优先用谁的。
#        结束时退出这两个 Team，配置、账号表、路由器、内核目录都还原
creloads() { grep -c '^RELOAD$' "$CD/core.log" 2>/dev/null || echo 0; }
ccfg() { "$TESTBIN" check -f "c=$CN/config.yaml" -- "$1"; }   # 内置代理的配置（c）满足条件
rgrp() { ruby -ryaml -e 'c = YAML.load_file(ARGV[0]); g = (c["proxy-groups"] || []).find { |x| x["name"] == ARGV[1] }; print(g ? "#{g["type"]} #{g["proxies"].join(",")}" : "-")' "${2:-$RC}" "$1"; }   # 运行配置里这个策略组：类型 成员,…
rdial() { ruby -ryaml -e 'c = YAML.load_file(ARGV[0]); p = (c["proxies"] || []).find { |x| x["name"] == ARGV[1] }; print(p ? p["dialer-proxy"].to_s : "-")' "${2:-$RC}" "$1"; }   # 这个节点经哪个组连（没有是空的，没有这个节点是 -）
rcopy() { ruby -ryaml -e 'c = YAML.load_file(ARGV[0]); p = (c["proxies"] || []).find { |x| x["name"] == ARGV[1] }; print(p ? [p["server"], p["servername"], (p["ws-opts"] || {}).dig("headers", "Host"), p["uuid"]].join(" ") : "-")' "${2:-$RC}" "$1"; }   # 连优选 IP 的副本：地址 SNI ws 的 Host uuid
ruse() { cfgv "c[\"relay\"][\"$RTM\"][\"$1\"][\"use\"]"; }   # 这台设备记着的路由器 / 内置代理那一份用哪个
rips() { cfgv "\" \".join(c[\"relay\"][\"$RTM\"][\"$1\"].get(\"ips\", {}).get(\"SG-CF\", {}).get(\"list\", []))"; }   # 那一份里 SG-CF 的优选 IP
rby() { cfgv "c[\"relay\"][\"$RTM\"][\"$1\"].get(\"ips\", {}).get(\"SG-CF\", {}).get(\"by\", \"\")"; }
GF5="$T/guifx5"; rm -rf "$GF5"; mkdir -p "$GF5"   # App 的契约测试要的真实输出（这一节最后交给 macos/test.sh 解码）
cp "$H/.cca/config.json" "$T/config.relay"; cp "$H/.cca/accounts.json" "$T/accounts.relay"
rm -rf "$T/router.relay" "$T/teams.relay"; cp -Rp "$R" "$T/router.relay"; [ ! -d "$H/.cca/teams" ] || cp -Rp "$H/.cca/teams" "$T/teams.relay"
edit_table 'j["alice@example.com"] = "US-A"'
RTM=$(tm_fake 中转组 '{"nodes": {"group": "OpenAi", "proxies": [{"name": "HK-B", "type": "ss", "server": "192.0.2.55", "port": 8388, "cipher": "aes-128-gcm", "password": "x"}, {"name": "SG-CF", "type": "vless", "server": "relay.example.com", "port": 443, "uuid": "00000000-0000-4000-8000-000000000000", "tls": true, "servername": "relay.example.com", "network": "ws", "ws-opts": {"path": "/ws", "headers": {"Host": "relay.example.com"}}}]}, "relay": {"nodes": [{"name": "HK-B", "kind": "proxy"}, {"name": "SG-CF", "kind": "cf"}], "via": ["US-A"]}}')
RG="CCA-RELAY-$(printf '%s' "$RTM" | shasum -a 256 | cut -c1-6)"   # 组名、中转的代号照 core/relay.rs 的 group_of、id_of 算
rhk="$RG-$(printf '%s\nHK-B' "$RTM" | shasum -a 256 | cut -c1-6)"; rsg="$RG-$(printf '%s\nSG-CF' "$RTM" | shasum -a 256 | cut -c1-6)"
out=$(run cca relay 2>&1); rc=$?
ok "cca relay（在家：说路由器那一份）：列出 Team 定的中转（没选过用第一个）、网络直连、要经中转连的节点" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "代理中转（路由器" && printf "%s" "$out" | grep -q "「中转组」的中转：" && printf "%s" "$out" | grep -q "→ HK-B（普通节点）" && printf "%s" "$out" | grep -q "  SG-CF（走 Cloudflare）" && printf "%s" "$out" | grep -q "网络直连（不经中转）" && printf "%s" "$out" | grep -q "经它连的节点：US-A"'
out=$(run cca relay --json 2>/dev/null </dev/null); rc=$?; printf '%s' "$out" > "$GF5/relay_router.json"
ok "cca relay --json：kind relay、哪一边、Team 的编号和名字、选的、中转的种类" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "has(d, {\"kind\": \"relay\", \"place\": \"router\"}) and has(d[\"teams\"][0], {\"team\": \"'"$RTM"'\", \"name\": \"中转组\", \"use\": \"HK-B\"}) and [r[\"kind\"] for r in d[\"teams\"][0][\"relays\"]] == [\"proxy\", \"cf\"]"'
: > router.log
out=$(run CCA_TTY="$(ans y y)" cca router sync 2>&1); rc=$?
ok "同步路由器（同意重启）：运行配置里有这个 Team 的中转组（选的在前，最后是 DIRECT）、每个中转一个组，US-A 经中转连；中转自己、别的节点不加 dialer-proxy；选上 HK-B" '[ $rc -eq 0 ] && [ "$(rgrp "$RG")" = "select $rhk,$rsg,DIRECT" ] && [ "$(rgrp "$rhk")" = "select HK-B" ] && [ "$(rgrp "$rsg")" = "select SG-CF" ] && [ "$(rdial US-A)" = "$RG" ] && [ -z "$(rdial HK-B)" ] && [ -z "$(rdial SG-CF)" ] && [ -z "$(rdial US-B)" ] && [ "$(sel "$RG")" = "$rhk" ]'
ok "只写进运行配置：OpenClash 的配置文件里没有中转的组和 dialer-proxy；路由器上的账号表带着 relay" '! grep -q "CCA-RELAY\|dialer-proxy: CCA" "$R/etc/openclash/config/custom.yaml" && grep -q "$RG" "$R/etc/cca/accounts.yaml"'
n0=$(reloads); r0=$(restarts)
out=$(run cca relay use SG-CF 2>&1); rc=$?
ok "cca relay use SG-CF：只切路由器上的中转组（回读核实），不重载；记下路由器那一份选的" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「中转组」的账号经 SG-CF 连（路由器）" && [ "$(sel "$RG")" = "$rsg" ] && [ "$(reloads)" = "$n0" ] && [ "$(restarts)" = "$r0" ] && [ "$(ruse router)" = SG-CF ]'
out=$(run cca relay use direct 2>&1); rc=$?
ok "cca relay use direct：网络直连（DIRECT），也不重载" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「中转组」的账号不经中转，直接连（路由器）" && [ "$(sel "$RG")" = DIRECT ] && [ "$(reloads)" = "$n0" ] && [ "$(ruse router)" = DIRECT ]'
out=$(run cca relay use NOPE 2>&1); rc=$?
ok "cca relay use 不是中转的节点：说有哪几个，不改" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "HK-B" && printf "%s" "$out" | grep -q "SG-CF" && [ "$(ruse router)" = DIRECT ] && [ "$(sel "$RG")" = DIRECT ]'
mkdir -p "$R/delay"; echo 180 > "$R/delay/$rhk"; echo - > "$R/delay/$rsg"
out=$(run cca relay test 2>&1); rc=$?
ok "cca relay test：经路由器的控制接口测每个中转（不通的说不通）和经中转连的节点，不改选的" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "HK-B（普通节点）  180 毫秒" && printf "%s" "$out" | grep -q "SG-CF（走 Cloudflare）  不通" && grep -q "^DELAY $rhk$" router.log && [ "$(sel "$RG")" = DIRECT ]'
out=$(run cca relay test --json 2>/dev/null </dev/null); rc=$?; printf '%s' "$out" > "$GF5/relay_test_router.json"
ok "cca relay test --json：测过的有 ms（不通是 null），now 是路由器上现在用的" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "has(d, {\"place\": \"router\", \"running\": True}) and has(d[\"teams\"][0], {\"use\": \"direct\", \"now\": \"direct\"}) and [r.get(\"ms\", 0) for r in d[\"teams\"][0][\"relays\"]] == [180, None] and d[\"teams\"][0][\"nodes\"][0][\"name\"] == \"US-A\""'
rm -f "$T/cf.log"; mkdir -p "$T/cf"; n0=$(reloads); r0=$(restarts)
out=$(run CCA_TTY="$(ans n n)" cca relay speedtest 2>&1); rc=$?
ok "cca relay speedtest（路由器）：在路由器上测（200 个地址、最近的 20 个连它的域名、前 6 个测下载），存下最快的 5 个；不同意重载：只记下，不重载" '[ "$(grep -c "^CF router tcp 200$" "$T/cf.log")" = 1 ] && grep -q "^CF router tls 20 https://relay.example.com:443$" "$T/cf.log" && [ "$(grep -c "^CF router down " "$T/cf.log")" = 6 ] && ! grep -q "^CF local" "$T/cf.log" && printf "%s" "$out" | grep -q "NRT" && [ "$(rips router | wc -w | tr -d " ")" = 5 ] && [ "$(rby router)" = test ] && [ "$(reloads)" = "$n0" ] && [ "$(restarts)" = "$r0" ]'
out=$(gj state); printf '%s' "$out" > "$GF5/state_relay_pending.json"
ok "_gui state：路由器那一份有修改还没写到路由器上（pending）" 'printf "%s" "$out" | jok "has(d[\"config\"][\"relay\"][\"router\"][0], {\"team\": \"'"$RTM"'\", \"use\": \"direct\", \"pending\": True}) and len(d[\"config\"][\"relay\"][\"router\"][0][\"relays\"][1][\"ips\"]) == 5"'
ips=$(rips router); ip1=${ips%% *}; fb=""; for i in $ips; do fb="$fb$rsg-$i,"; done   # 期望的成员：优选 IP 的副本（照存的先后），最后是它自己
out=$(run CCA_TTY="$(ans y y)" cca router sync 2>&1); rc=$?
ok "同意以后同步路由器：SG-CF 的组换成 fallback（先连这几个优选 IP 的副本，最后是它自己）；副本的地址是 IP，SNI、ws 的 Host 写明中转的域名；pending 没了" '[ $rc -eq 0 ] && [ "$(rgrp "$rsg")" = "fallback ${fb}SG-CF" ] && [ "$(rcopy "$rsg-$ip1")" = "$ip1 relay.example.com relay.example.com 00000000-0000-4000-8000-000000000000" ] && [ -z "$(rdial "$rsg-$ip1")" ] && gj state | jok "d[\"config\"][\"relay\"][\"router\"][0][\"pending\"] == False"'
touch "$T/cf/rewritten"; : > "$T/cf.log"
out=$(run cca relay speedtest SG-CF 2>&1); rc=$?
ok "测速时路由器自己的连接也被透明代理接管（写文档用的地址也连得上）：测出来的不算，优选 IP 不变" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "透明代理接管了" && [ "$(rips router)" = "$ips" ] && [ "$(grep -c "^CF router" "$T/cf.log")" = 1 ]'
rm -f "$T/cf/rewritten"
for f in none noca notcf; do   # 测速做不下去的另外几种（假 curl 的开关）：说为什么，优选 IP 不变
	case $f in none) why="Cloudflare 的地址一个都连不上" ;; noca) why="没有根证书，核实不了 Cloudflare 的证书" ;; notcf) why="它不认「SG-CF」的域名" ;; esac
	touch "$T/cf/$f"; out=$(run cca relay speedtest SG-CF 2>&1); rc=$?; rm -f "$T/cf/$f"
	ok "测速做不下去（${f}）：说为什么，优选 IP 不变" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "$why" && [ "$(rips router)" = "$ips" ]'
done
touch "$T/cf/old"; : > "$T/cf.log"
out=$(run CCA_TTY="$(ans y y)" cca relay speedtest SG-CF 2>&1); rc=$?; rm -f "$T/cf/old"
ok "路由器上的 curl 太旧（不能一起连）：一个一个连，只试 30 个地址，照样挑出来、存下" '[ $rc -eq 0 ] && [ "$(grep -c "^CF router tcp 30$" "$T/cf.log")" = 1 ] && [ "$(rips router | wc -w | tr -d " ")" -ge 1 ] && [ "$(rby router)" = test ]'
ips=$(rips router)
out=$(run cca relay ip SG-CF 192.0.2.7 999.1.1.1 2>&1); rc=$?
ok "cca relay ip 填了不像 IP 的：不改" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "999.1.1.1" && [ "$(rips router)" = "$ips" ]'
out=$(run CCA_TTY="$(ans y y)" cca relay ip SG-CF 192.0.2.7 192.0.2.8 2>&1); rc=$?
ok "cca relay ip SG-CF 两个 IP（同意重载）：换成填的（先用前面的），路由器上的副本照它" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「SG-CF」换成了填的 2 个优选 IP（路由器）" && [ "$(rips router)" = "192.0.2.7 192.0.2.8" ] && [ "$(rby router)" = hand ] && [ "$(rgrp "$rsg")" = "fallback $rsg-192.0.2.7,$rsg-192.0.2.8,SG-CF" ] && [ "$(rcopy "$rsg-192.0.2.8")" = "192.0.2.8 relay.example.com relay.example.com 00000000-0000-4000-8000-000000000000" ]'
out=$(run CCA_TTY="$(ans y y)" cca relay ip SG-CF off 2>&1); rc=$?
ok "cca relay ip SG-CF off：不用优选 IP，组变回只有它自己，副本没了" '[ $rc -eq 0 ] && [ -z "$(rips router)" ] && [ "$(rgrp "$rsg")" = "select SG-CF" ] && [ "$(rcopy "$rsg-192.0.2.7")" = - ]'
# 内置代理：照 11b4 的办法起假内核（cca local setup：在家先从路由器拷节点定义，再补 Team 的配置带的节点）
mkdir -p "$GA/Contents/MacOS"
printf '<plist><dict><key>CFBundleIdentifier</key><string>local.cca.app</string><key>CFBundleShortVersionString</key><string>%s</string></dict></plist>' "$(ver)" > "$GA/Contents/Info.plist"
out=$(run CCA_TTY="$(ans y)" cca local setup 2>&1); rc=$?
for i in $(seq 1 50); do [ -f "$CD/up" ] && break; sleep 0.1; done
ok "内置代理起来了：配置里也有中转组（成员的最后是网络直连 CCA-DIRECT）、US-A 经中转连；没选过用第一个（和路由器那一份各记各的）" '[ -f "$CD/up" ] && [ "$(rgrp "$RG" "$CN/config.yaml")" = "select $rhk,$rsg,CCA-DIRECT" ] && [ "$(rdial US-A "$CN/config.yaml")" = "$RG" ] && ccfg "any(p[\"name\"] == \"CCA-DIRECT\" and p[\"type\"] == \"direct\" for p in c[\"proxies\"])" && [ "$(csel "$RG")" = "$rhk" ] && [ "$(ruse router)" = DIRECT ]'
n0=$(creloads)
out=$(run cca relay use SG-CF --local 2>&1); rc=$?
ok "cca relay use SG-CF --local：只切内核里的中转组，不重新加载；路由器那一份不动" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「中转组」的账号经 SG-CF 连（内置代理）" && [ "$(csel "$RG")" = "$rsg" ] && [ "$(creloads)" = "$n0" ] && [ "$(ruse local)" = SG-CF ] && [ "$(sel "$RG")" = DIRECT ]'
: > "$T/cf.log"
out=$(run cca relay speedtest --local 2>&1); rc=$?
lips=$(rips local); lip1=${lips%% *}; lfb=""; lnum=0; for i in $lips; do lfb="$lfb$rsg-$i,"; lnum=$((lnum + 1)); done
ok "cca relay speedtest --local：在这台机器上测（HKG），存下 5 个，内核直接重新加载（不用问），SG-CF 的组换成 fallback；路由器那一份不变" '[ $rc -eq 0 ] && grep -q "^CF local tcp 200$" "$T/cf.log" && ! grep -q "^CF router" "$T/cf.log" && printf "%s" "$out" | grep -q "HKG" && [ "$lnum" = 5 ] && [ "$(creloads)" = $((n0 + 1)) ] && [ "$(rgrp "$rsg" "$CN/config.yaml")" = "fallback ${lfb}SG-CF" ] && [ -z "$(rips router)" ]'
touch "$T/cf/rewritten"
out=$(run cca relay speedtest --local 2>&1); rc=$?; rm -f "$T/cf/rewritten"
ok "这台机器的连接被转到别处（透明代理、TUN）：在这里测的不算，说换个网络或者自己填，优选 IP 不变" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "这个网络会把连接转到别处" && [ "$(rips local)" = "$lips" ]'
mkdir -p "$CD/delay"; echo 90 > "$CD/delay/$rhk"
out=$(run cca relay test --local 2>&1); rc=$?
ok "cca relay test --local：经内核的控制接口测（每个优选 IP 的副本也测）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "HK-B（普通节点）  90 毫秒" && printf "%s" "$out" | grep -q "^ *$lip1  120 毫秒" && grep -q "^DELAY $rhk$" "$CD/core.log"'
out=$(run cca relay test --json --local 2>/dev/null </dev/null); rc=$?; printf '%s' "$out" > "$GF5/relay_test_local.json"
ok "cca relay test --json --local：每个优选 IP 的副本也有 ms（ips_ms）" '[ $rc -eq 0 ] && printf "%s" "$out" | jok "has(d, {\"place\": \"local\", \"running\": True}) and has(d[\"teams\"][0], {\"use\": \"SG-CF\", \"now\": \"SG-CF\"}) and d[\"teams\"][0][\"relays\"][0][\"ms\"] == 90 and len(d[\"teams\"][0][\"relays\"][1][\"ips_ms\"]) == 5 and all(v == 120 for v in d[\"teams\"][0][\"relays\"][1][\"ips_ms\"].values())"'
run cca relay --json --local > "$GF5/relay_local.json" 2>/dev/null </dev/null
out=$(gj state); printf '%s' "$out" > "$GF5/state_relay.json"
ok "_gui state：两边各一份（选的、优选 IP 几个；内置代理那一份没有 pending）" 'printf "%s" "$out" | jok "has(d[\"config\"][\"relay\"][\"router\"][0], {\"use\": \"direct\", \"pending\": False}) and has(d[\"config\"][\"relay\"][\"local\"][0], {\"team\": \"'"$RTM"'\", \"use\": \"SG-CF\"}) and \"pending\" not in d[\"config\"][\"relay\"][\"local\"][0] and len(d[\"config\"][\"relay\"][\"local\"][0][\"relays\"][1][\"ips\"]) == 5"'
# 两个 Team：后加入的备用组也要 US-A 经自己的中转连（US-B 只在它里面），一个节点只能经一个 Team 的。没选过时照组名排（几台设备共用路由器时
# 各台算出来的一样）：备用组的编号挑得让它排在前面，看得出不是照加入的先后
rpref() { cfgv "c[\"relay\"].get(\"$1\", {}).get(\"$2\", {}).get(\"prefer\", 0) > 0"; }   # 选过优先用这个 Team 的吗：Team 的编号 哪一份
rvia() { "$TESTBIN" val -f "a=$R/etc/cca/accounts.yaml" -- "([','.join(r['via']) for r in a['relay'] if r['group'] == '$1'] + ['-'])[0]"; }   # 路由器的账号表里这个组有哪些节点（没有这个组是 -）
edit_table 'j["bea@example.com"] = "US-B"'; run CCA_TTY="$(ans y y)" cca router sync >/dev/null 2>&1
out=$(run CCA_TTY="$(ans)" cca relay prefer 2>&1); rc=$?
ok "只有一个 Team 时 cca relay prefer：没有共用的节点，不用选" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "没有和别的 Team 共用、都要经中转连的" && ! printf "%s" "$out" | grep -q "优先用哪个 Team"'
RTM2=$(tm_fake 备用组 '{"nodes": {"group": "OpenAi", "proxies": [{"name": "HK-B", "type": "ss", "server": "192.0.2.55", "port": 8388, "cipher": "aes-128-gcm", "password": "x"}]}, "relay": {"nodes": [{"name": "HK-B", "kind": "proxy"}], "via": ["US-A", "US-B"]}}' "$(printf '0a%.0s' $(seq 1 16))")
RG2="CCA-RELAY-$(printf '%s' "$RTM2" | shasum -a 256 | cut -c1-6)"; rhk2="$RG2-$(printf '%s\nHK-B' "$RTM2" | shasum -a 256 | cut -c1-6)"
out=$(run cca relay 2>&1 </dev/null); rc=$?
ok "两个 Team 都要 US-A 经中转连、还没选过：说哪个节点、现在用谁的、怎么选" '[ $rc -eq 0 ] && [[ "$RG2" < "$RG" ]] && printf "%s" "$out" | grep -q "    经「备用组」的中转连的节点：US-A" && printf "%s" "$out" | grep -q "经它连的节点：US-A、US-B" && printf "%s" "$out" | grep -q "US-A 在几个 Team 里都要经中转连，还没选优先用谁的（现在用「备用组」的）：cca relay prefer"'
out=$(gj state); printf '%s' "$out" > "$GF5/state_relay_open.json"
want='[[False, True, [{"name": "US-A", "team": "'"$RTM2"'"}], []], [True, True, None, ["US-A", "US-B"]]]'
ok "_gui state：两个 Team 各自的 prefer（现在用的是不是它的）、prefer_open（还没选过），经别的 Team 的中转连的节点在 shared 里，nodes 只有经它连的" 'printf "%s" "$out" | jok "[[t.get(\"prefer\"), t.get(\"prefer_open\"), t.get(\"shared\"), [n[\"name\"] for n in t[\"nodes\"]]] for t in d[\"config\"][\"relay\"][\"router\"]] == $want"'
out=$(runev cca router sync 2>&1); rc=$?
ok "不能交互的（App、后台）不问：照现在的先后，不当成选过" '! printf "%s" "$out" | grep -q "优先用哪个 Team" && [ "$(rpref "$RTM" router)" = False ] && [ "$(rpref "$RTM2" router)" = False ]'
mkdir -p "$T/relayw"
out=$(cd "$T/relayw" && run CCA_SWARM_WORKER=0123456789abcdef:w1 CCA_TTY="$(ans 1 y y)" cca @alice --version 2>&1); rc=$?
ok "多账号协作的队员（没人看着它的终端）也不问：照现在的先后启动" '[ $rc -eq 3 ] && ! printf "%s" "$out" | grep -q "优先用哪个 Team" && [ "$(rpref "$RTM" router)" = False ] && [ "$(rpref "$RTM2" router)" = False ]'
out=$(run CCA_TTY="$(ans 1 y y)" cca @alice --version 2>&1); rc=$?
ok "启动账号：先问优先用哪个 Team 的中转（说有几个节点、各有哪些中转，默认是现在用的），选了中转组再同步：US-A 经它的，US-B 还经备用组的；内置代理那一份也照它，不问第二遍" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "有 1 个节点（US-A）在几个 Team 里都要经中转连" && printf "%s" "$out" | grep -q "1. 中转组：中转：HK-B、SG-CF" && printf "%s" "$out" | grep -qF "选择编号 [2]" && [ "$(printf "%s" "$out" | grep -c "优先用哪个 Team 的中转？")" = 1 ] && printf "%s" "$out" | grep -q "优先用「中转组」的中转" && [ "$(rdial US-A)" = "$RG" ] && [ "$(rdial US-B)" = "$RG2" ] && [ "$(sel "$RG2")" = "$rhk2" ] && [ "$(rpref "$RTM" router)" = True ] && [ "$(rpref "$RTM" local)" = True ]'
ok "内置代理的内核在跑：也跟着换了" '[ "$(rdial US-A "$CN/config.yaml")" = "$RG" ] && [ "$(rdial US-B "$CN/config.yaml")" = "$RG2" ]'
n0=$(reloads); r0=$(restarts)
out=$(run CCA_TTY="$(ans)" cca @alice --version 2>&1); rc=$?
ok "选过了：再启动不问，也不再同步" '[ $rc -eq 3 ] && ! printf "%s" "$out" | grep -q "优先用\|正在同步账号到路由器"'
out=$(run CCA_TTY="$(ans)" cca relay use HK-B 2>&1); rc=$?
ok "cca relay use 两个 Team 都有的中转（没写 --team）：两个都换，不重载" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「中转组」「备用组」的账号经 HK-B 连（路由器）" && [ "$(sel "$RG")" = "$rhk" ] && [ "$(sel "$RG2")" = "$rhk2" ] && [ "$(reloads)" = "$n0" ] && [ "$(restarts)" = "$r0" ]'
run cca relay --json > "$GF5/relay_router_two.json" 2>/dev/null </dev/null
gj state > "$GF5/state_relay_two.json"
out=$(run CCA_TTY="$(ans n n)" cca relay prefer 备用组 2>&1); rc=$?
ok "cca relay prefer 备用组，不同意重载：记下了，路由器上还是中转组的（pending）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "没有重" && [ "$(rdial US-A)" = "$RG" ] && [ "$(reloads)" = "$n0" ] && [ "$(restarts)" = "$r0" ] && gj state | jok "[t[\"pending\"] for t in d[\"config\"][\"relay\"][\"router\"]] == [True, True] and [t[\"prefer\"] for t in d[\"config\"][\"relay\"][\"router\"]] == [False, True]"'
out=$(run CCA_TTY="$(ans y y)" cca relay prefer 备用组 2>&1); rc=$?
ok "同意以后：US-A 换成经备用组的中转连；中转组的节点都经别的 Team 的了，路由器上没有它的策略组，也不说没配进去" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "几个 Team 都有的节点优先用「备用组」的中转（路由器）" && [ "$(rdial US-A)" = "$RG2" ] && [ "$(rdial US-B)" = "$RG2" ] && [ "$(rgrp "$RG")" = - ] && [ -z "$(rvia "$RG")" ] && ! printf "%s" "$out" | grep -q "没有配进\|没跟上" && [ "$(rdial US-A "$CN/config.yaml")" = "$RG" ]'
out=$(run CCA_TTY="$(ans)" cca relay use direct --team 中转组 2>&1); rc=$?
ok "换中转组的中转（它的节点现在都经备用组的）：记下，照实说不起作用、怎么改用它的；不重载" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "「中转组」记下了网络直连，但它的节点现在都经「备用组」的中转连（路由器）" && printf "%s" "$out" | grep -q "cca relay prefer Team" && [ "$(ruse router)" = DIRECT ] && [ "$(sel "$RG2")" = "$rhk2" ]'
# 另一台设备也用这个路由器，账号和这台全都一样（没有自己的槽位），它的 Team 这台不在里面：也要 US-B 经它的中转连，而且后选的优先
far=CCA-RELAY-000000
"$TESTBIN" edit -s "a2=$far" -s "a3=$(($(date +%s) + 1000))" "a=$R/etc/cca/accounts.yaml" 'a["relay"].append({"group": a2, "use": "aaaaaa", "at": 1, "nodes": [{"name": "HK-B", "id": "aaaaaa"}], "via": ["US-B"], "prefer": int(a3), "for": {"bbbb1111bbbb1111": ["US-B"]}})'
out=$(run CCA_TTY="$(ans y y)" cca router sync 2>&1); rc=$?
ok "同步路由器时留着别的设备的 Team 要的中转：US-B 照后选的经它的中转连，别的照旧" '[ $rc -eq 0 ] && [ "$(rdial US-B)" = "$far" ] && [ "$(sel "$far")" = "$far-aaaaaa" ] && [ "$(rdial US-A)" = "$RG2" ] && [ "$(rvia "$RG2")" = US-A ]'
out=$(run cca relay 2>&1 </dev/null); rc=$?; gj state > "$GF5/state_relay_far.json"
ok "cca relay、_gui state：US-B 经的是别的设备的 Team 的（team 是 null，哪个 Team 的 prefer 都不是 true）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "    经别的设备的 Team 的中转连的节点：US-B" && jok "[[t[\"prefer\"], t.get(\"shared\")] for t in d[\"config\"][\"relay\"][\"router\"]] == [[False, [{\"name\": \"US-A\", \"team\": \"$RTM2\"}]], [False, [{\"name\": \"US-B\", \"team\": None}]]]" < "$GF5/state_relay_far.json"'
out=$(run CCA_TTY="$(ans y y)" cca relay prefer 备用组 2>&1); rc=$?
ok "再选一次备用组：US-B 换回来经它的；别的设备要的还留在账号表里（它的 Team 没有策略组了），再同步一次不重载" '[ $rc -eq 0 ] && [ "$(rdial US-B)" = "$RG2" ] && [ "$(rgrp "$far")" = - ] && [ -z "$(rvia "$far")" ] && n0=$(reloads) && r0=$(restarts) && run CCA_TTY="$(ans)" cca router sync >/dev/null 2>&1 && [ "$(reloads)" = "$n0" ] && [ "$(restarts)" = "$r0" ] && [ "$(rdial US-B)" = "$RG2" ]'
n0=$(creloads)
out=$(sess '{"relay.prefer":[{"v":"'"$RTM2"'"}]}' -- cca relay prefer --local 2>&1); rc=$?
ok "提问会话：cca relay prefer 不写 Team 就问（relay.prefer，选项是两个 Team，默认是现在用的）；内置代理的不用同意，直接重新加载" '[ $rc -eq 0 ] && [ "$(asks)" = relay.prefer ] && evq "e.get(\"q\") == \"relay.prefer\" and e[\"fields\"][0][\"kind\"] == \"choice\" and e[\"fields\"][0][\"default\"] == \"$RTM\" and len(e[\"fields\"][0][\"options\"]) == 2" && [ "$(lastres)" = relay ] && [ "$(creloads)" = $((n0 + 1)) ] && [ "$(rdial US-A "$CN/config.yaml")" = "$RG2" ] && [ "$(rgrp "$RG" "$CN/config.yaml")" = - ]'
out=$(runev cca relay prefer "$RTM" --local 2>&1); rc=$?
ok "App 里（没有终端）写了 Team 就照它：结果事件 relay，说的是哪个 Team" '[ $rc -eq 0 ] && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"relay\" and \"优先用「中转组」的中转\" in e[\"message\"]" && [ "$(rdial US-A "$CN/config.yaml")" = "$RG" ]'
if command -v swiftc >/dev/null 2>&1 && [ -f "$D/../macos/test.sh" ]; then
	ok "App 的契约测试：Swift 模型解码真实的 cca relay --json、cca relay test --json（路由器、内置代理两边，两个 Team 共用节点的）和带着 config.relay 的 _gui state（macos/test.sh）" 'bash "$D/../macos/test.sh" "$GF5" > "$T/contract5.log" 2>&1'
fi
# 还原：内核停掉、退出这个 Team，配置、账号表、路由器还原
core_stop; rm -rf "$GA" "$CN" "$T/cf" "$CD/delay" "$H/.cca/teams"
[ ! -d "$T/teams.relay" ] || mv "$T/teams.relay" "$H/.cca/teams"
rm -rf "$R"; mv "$T/router.relay" "$R"
cp "$T/config.relay" "$H/.cca/config.json"; cp "$T/accounts.relay" "$H/.cca/accounts.json"

fi
if sect 11b4u after 11b1; then
# 11b4u. 本机 UDP 走节点（cca local udp，只在 macOS 上、只给内置代理）：root 那边换进沙箱（HOME 换过时 udp_paths 在 $H/udp-root），假的
#        osascript 用当前用户跑管理员脚本（$T/osa_cancel：在授权框里点了取消），假的 launchctl 照 PathState 起停 cca-udp（$T/launchd），
#        假内核看到 TUN 的配置时状态放在 $T/core_udp（$T/core_udp/reject_text 里的文字出现在配置里就校验不过）。节点定义直接写
#        core/nodes.json，STUN 用假的服务器。这一节结束时卸掉系统服务，配置、账号表、内核目录都还原
CU="$T/core_udp"; UR="$H/udp-root"; UF="$H/.cca/udp/on"
ru() { run CCA_UDP_SETTLE=0 "$@"; }
uup() { local i; for i in $(seq 1 60); do [ -f "$CU/up" ] && return 0; sleep 0.1; done; return 1; }
udown() { local i; for i in $(seq 1 60); do [ -f "$CU/up" ] || return 0; sleep 0.1; done; return 1; }
ucfg() { "$TESTBIN" check -f "c=$UR/cca-udp/config.yaml" -- "$1"; }   # 装着的 TUN 配置（c）满足条件
admins() { local n; n=$(grep -c '^OSA-ADMIN' "$T/osascript.log" 2>/dev/null); echo "${n:-0}"; }   # 弹过几次授权框
utmp() { sed -n 's/^S=//p' "$T/osascript.log" | tail -n 1 | tr -d "'"; }   # 最近一次管理员脚本拷文件的临时目录
ustate() { gj state | jok "has(d[\"config\"][\"local\"][\"udp\"], $1)"; }   # config.local.udp 里这几项是这样（别的键不管）
cp "$H/.cca/config.json" "$T/config.udp"; cp "$H/.cca/accounts.json" "$T/accounts.udp"
edit_table 'j["alice@example.com"] = "US-A"'
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['local'] = {}"
mkdir -p "$CN"; chmod 700 "$CN"
"$TESTBIN" edit -f c="$H/.cca/config.json" --or-empty j="$CN/nodes.json" 'nodes = c["nodes"]
px = {"US-A": {"type": "vless", "server": "192.0.2.21", "port": 443, "uuid": "udp-secret-a", "udp": True, "tls": True},
      "US-B": {"type": "trojan", "server": "192.0.2.22", "port": 443, "password": "udp-secret-b"},
      "US-C": {"type": "ss", "server": "192.0.2.23", "port": 8388, "cipher": "aes-128-gcm", "password": "udp-secret-c", "udp": True}}
out = [dict(px.get(n) or {"type": "ss", "server": "192.0.2.29", "port": 8388, "cipher": "aes-128-gcm", "password": "x", "udp": True}, name=n) for n in nodes]
j = {"version": 1, "saved_at": time.time(), "nodes": nodes, "proxies": out}'
chmod 600 "$CN/nodes.json"
: > "$T/osascript.log"; : > "$T/launchctl.log"; : > env.log
out=$(ru cca local udp on US-A 2>&1 </dev/null); rc=$?
ok "cca local udp on：还没用内置代理时不装（只给内置代理用），不弹授权框" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "只给内置代理用" && [ "$(admins)" = 0 ] && [ ! -e "$UR" ]'
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['local'] = {'client': 'builtin'}"
out=$(ru cca local udp 2>&1 </dev/null)
ok "cca local udp：没开时说这台 Mac 的 UDP 直连、怎么打开；STUN 没测到也照实说" 'printf "%s" "$out" | grep -q "没开：这台 Mac 的 UDP" && printf "%s" "$out" | grep -q "cca local udp on \[节点\]" && printf "%s" "$out" | grep -q "STUN 没测到"'
out=$(ru cca local udp on US-B 2>&1 </dev/null); rc=$?
ok "cca local udp on 不转发 UDP 的节点：说清楚；非交互时不现选、不装" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "节点「US-B」不转发 UDP" && printf "%s" "$out" | grep -q "运行 cca local udp on 节点" && [ "$(admins)" = 0 ] && cfgok "not c[\"local\"].get(\"udp\")"'
out=$(ru cca local udp on NOPE 2>&1 </dev/null); rc=$?
ok "cca local udp on 认不出的节点：说内置代理里没有它的定义；非交互时不现选、不装" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "内置代理里没有节点「NOPE」的定义" && [ "$(admins)" = 0 ] && [ ! -e "$UR" ]'
rm -f "$T/stun.port"; "$TESTBIN" stun "$T" & STUN_PID=$!
for i in $(seq 1 50); do [ -s "$T/stun.port" ] && break; sleep 0.1; done; STUN="127.0.0.1:$(cat "$T/stun.port")"
echo 198.51.100.21 > "$T/stun_ip"
: > gh.log
out=$(ru CCA_TTY="$(ans 1)" cca local udp on 2>&1); rc=$?
ok "cca local udp on（终端里现选，只列转发 UDP 的节点）：弹一次授权框装上系统服务，打开开关，root 的内核起来，说 STUN 看到的出口" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "1. US-A" && ! printf "%s" "$out" | grep -q "US-B" && printf "%s" "$out" | grep -q "现在经节点 US-A 出去" && printf "%s" "$out" | grep -q "从 198.51.100.21" && [ "$(admins)" = 1 ] && uup && cfgok "c[\"local\"][\"udp\"] == \"US-A\"" && [ -f "$UF" ] && [ "$(stat -f %Lp "$H/.cca/udp")" = 700 ] && grep -q "^GH mihomo" gh.log'
ok "装到 root 那边的：内核（和内置代理的同一份）、配置（600，只有这个节点，只把 UDP 交给它）、启动脚本（755）、info.json（644，没有密钥）、日志；launchd 配置照开关文件起停" '[ -x "$UR/cca-udp/mihomo" ] && cmp -s "$UR/cca-udp/mihomo" "$CN/mihomo-v1.19.33" && [ "$(stat -f %Lp "$UR/cca-udp")" = 755 ] && [ "$(stat -f %Lp "$UR/cca-udp/config.yaml")" = 600 ] && [ "$(stat -f %Lp "$UR/cca-udp/cca-udp")" = 755 ] && [ "$(stat -f %Lp "$UR/cca-udp/info.json")" = 644 ] && [ -f "$UR/cca-udp.log" ] && ucfg "[p[\"name\"] for p in c[\"proxies\"]] == [\"US-A\"] and c[\"rules\"][0] == \"NETWORK,TCP,DIRECT\" and c[\"rules\"][-2:] == [\"NETWORK,UDP,US-A\", \"MATCH,DIRECT\"] and c[\"tun\"][\"enable\"] and \"external-controller\" not in c" && ! grep -q udp-secret "$UR/cca-udp/info.json" "$UR/local.cca.udp.plist" && "$TESTBIN" plist-json "$UR/local.cca.udp.plist" | "$TESTBIN" check -f p=- -s "a2=$UF" -s "a3=$UR/cca-udp" "p[\"KeepAlive\"] == {\"PathState\": {a2: True}} and p[\"ProgramArguments\"] == [a3 + \"/cca-udp\"]"'
ok "节点密钥不进命令行和日志（管理员脚本是 osascript 的参数，launchctl、env 的命令行）；临时目录用完删掉" '! grep -q udp-secret "$T/osascript.log" "$T/launchctl.log" env.log && tmpd=$(utmp) && [ -n "$tmpd" ] && [ ! -e "$tmpd" ] && grep -q "^SUMS=.*mihomo:[0-9a-f]\{64\} config.yaml:[0-9a-f]\{64\}" "$T/osascript.log"'
ok "launchd：bootstrap 装上，开关文件在就起 cca-udp" 'grep -q "^LAUNCHCTL bootstrap system $UR/local.cca.udp.plist$" "$T/launchctl.log" && grep -q "^START local.cca.udp$" "$T/launchctl.log"'
ok "_gui state：config.local.udp 是开着、装好了、在运行" 'ustate "{\"node\": \"US-A\", \"state\": \"ok\", \"installed\": True, \"running\": True, \"other_vpn\": None, \"paused\": False}"'
out=$(ru cca local udp 2>&1 </dev/null)
ok "cca local udp：说经哪个节点出去、系统服务在运行，和 STUN 看到的出口" 'printf "%s" "$out" | grep -q "经节点 US-A 出去（系统服务 local.cca.udp 在运行" && printf "%s" "$out" | grep -q "从 198.51.100.21"'
# 别的 VPN 的 TUN 接管了流量（像 Shadowrocket：经 utun5 的默认路由、几大段、198.18/15）：root 那边的启动脚本停下内核让开，网卡名写进
# other-vpn，它的路由没了再起。排在前面的几行不算：经自己的 TUN（utun233，劈细的段）的、限定网卡的（I）、ZeroTier 的虚拟网卡（feth）
printf '%s\n' 'Routing tables' '' 'Internet:' 'Destination        Gateway            Flags               Netif Expire' \
	'1.0/9              198.19.233.233     UGSc              utun233       ' \
	'default            link#31            UCSIg               utun7       ' \
	'0/1                192.0.2.40         UGSc                feth3       ' \
	'default            192.0.2.1          UGScg                 en0       ' \
	'default            link#27            UCSg                utun5       ' \
	'1                  link#27            UCS                 utun5       ' \
	'128.0/1            link#27            UCS                 utun5       ' \
	'198.18/15          link#27            UCS                 utun5       ' > "$T/netstat.txt"
uaway() { local i; for i in $(seq 1 60); do [ -s "$UR/cca-udp/other-vpn" ] && return 0; sleep 0.1; done; return 1; }
ok "别的 VPN 接管了流量（经 utun5 的默认路由）：root 那边停下内核让开、记下网卡（自己的 TUN、限定网卡的、ZeroTier 的路由不算），日志里说了" 'uaway && udown && [ "$(cat "$UR/cca-udp/other-vpn")" = utun5 ] && grep -q "另一个 VPN（utun5）接管了这台 Mac 的流量" "$UR/cca-udp.log"'
ok "_gui state：让开时 running 是 false、other_vpn 是那块网卡" 'ustate "{\"node\": \"US-A\", \"state\": \"ok\", \"installed\": True, \"running\": False, \"other_vpn\": \"utun5\", \"paused\": False}"'
out=$(ru cca local udp 2>&1 </dev/null)
ok "cca local udp：说让给了另一个 VPN、它关掉后自动接回（不说系统服务没在运行）" 'printf "%s" "$out" | grep -q "虚拟网卡（utun5；" && printf "%s" "$out" | grep -q "它关掉后自动接回节点 US-A" && ! printf "%s" "$out" | grep -q "却没在运行"'
out=$(ru cca local udp on US-A 2>&1 </dev/null); rc=$?
ok "让开时再 cca local udp on：不弹授权框、不算失败，说先让给了另一个 VPN" '[ $rc -eq 0 ] && [ "$(admins)" = 1 ] && printf "%s" "$out" | grep -q "先让给它" && ! printf "%s" "$out" | grep -q "却没起来"'
rm -f "$T/netstat.txt"
ok "别的 VPN 关掉了（路由没了）：root 那边接着起内核、删掉 other-vpn，_gui state 回到在运行" 'uup && [ ! -e "$UR/cca-udp/other-vpn" ] && grep -q "另一个 VPN 关掉了" "$UR/cca-udp.log" && ustate "{\"node\": \"US-A\", \"state\": \"ok\", \"installed\": True, \"running\": True, \"other_vpn\": None, \"paused\": False}"'
out=$(ru cca local udp on US-A 2>&1 </dev/null); rc=$?
ok "再开同一个节点（装着的就是这一份）：不再弹授权框" '[ $rc -eq 0 ] && [ "$(admins)" = 1 ] && [ -f "$CU/up" ]'
out=$(ru cca local udp off 2>&1 </dev/null); rc=$?
ok "cca local udp off：删掉开关文件，root 的内核自己停下（等到它停下，不白等、不说没停下）；系统服务留着（不用密码）" '[ $rc -eq 0 ] && udown && [ ! -e "$UF" ] && cfgok "\"udp\" not in c[\"local\"]" && [ "$(admins)" = 1 ] && [ -f "$UR/local.cca.udp.plist" ] && printf "%s" "$out" | grep -q "系统服务还装着" && ! printf "%s" "$out" | grep -q "还没停下"'
ok "_gui state：关掉以后是 off（装着、没在运行）" 'ustate "{\"node\": None, \"state\": \"off\", \"installed\": True, \"running\": False, \"other_vpn\": None, \"paused\": False}"'
out=$(ru cca local udp on 2>&1 </dev/null); rc=$?
ok "cca local udp on 不写节点：用装着的那个（不弹授权框），又起来了" '[ $rc -eq 0 ] && uup && cfgok "c[\"local\"][\"udp\"] == \"US-A\"" && [ "$(admins)" = 1 ]'
"$TESTBIN" edit "j=$CN/nodes.json" "[x.update(server='192.0.2.31') for x in j['proxies'] if x['name'] == 'US-A']"
ok "节点定义变了：_gui state 说装着的配置旧了（还在运行）" 'ustate "{\"node\": \"US-A\", \"state\": \"stale\", \"installed\": True, \"running\": True, \"other_vpn\": None, \"paused\": False}"'
mkdir -p "$GA/Contents/MacOS"
printf '<plist><dict><key>CFBundleIdentifier</key><string>local.cca.app</string><key>CFBundleShortVersionString</key><string>%s</string></dict></plist>' "$(ver)" > "$GA/Contents/Info.plist"
touch "$T/away"
out=$(run cca @alice --version 2>&1); rc=$?
ok "在外面启动账号：装着的旧了只提醒（启动时不弹授权框），照常经内置代理启动" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "本机 UDP 走节点（US-A）要重新装一次" && [ "$(admins)" = 1 ] && [ "$(cat "$CD/sel/CCA-1" 2>/dev/null)" = US-A ]'
out=$(ru cca local udp on 2>&1 </dev/null); rc=$?
ok "cca local udp on：照新的节点定义重新装（再弹一次授权框），root 的内核换上新的配置" '[ $rc -eq 0 ] && [ "$(admins)" = 2 ] && ucfg "c[\"proxies\"][0][\"server\"] == \"192.0.2.31\"" && uup && ustate "{\"node\": \"US-A\", \"state\": \"ok\", \"installed\": True, \"running\": True, \"other_vpn\": None, \"paused\": False}"'
touch "$T/osa_cancel"
out=$(ru cca local udp on US-C 2>&1 </dev/null); rc=$?
rm -f "$T/osa_cancel"
ok "授权框里点了取消：什么都不改（还是经 US-A，装着的也还是它，照跑）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "已取消" && cfgok "c[\"local\"][\"udp\"] == \"US-A\"" && ucfg "c[\"rules\"][-2] == \"NETWORK,UDP,US-A\"" && [ -f "$CU/up" ]'
echo 192.0.2.23 > "$CU/reject_text"
out=$(ru cca local udp on US-C 2>&1 </dev/null); rc=$?
rm -f "$CU/reject_text"
ok "内核校验 root 那边的新配置没通过：不换上，原来的照跑，说原因" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "内核校验配置没通过" && cfgok "c[\"local\"][\"udp\"] == \"US-A\"" && ucfg "c[\"rules\"][-2] == \"NETWORK,UDP,US-A\"" && [ ! -e "$UR/cca-udp.new" ] && [ -f "$CU/up" ] && run launchctl print system/local.cca.udp >/dev/null 2>&1'
out=$(ru cca local udp on US-C 2>&1 </dev/null); rc=$?
ok "换成 US-C：重新装，root 的内核换上只有 US-C 的配置" '[ $rc -eq 0 ] && cfgok "c[\"local\"][\"udp\"] == \"US-C\"" && ucfg "[p[\"name\"] for p in c[\"proxies\"]] == [\"US-C\"]" && uup'
rm -f "$UF"; udown
out=$(run cca @alice --version 2>&1); rc=$?
ok "在外面启动账号：设了本机 UDP 走节点、开关文件却不在：补上，root 的内核又起来" '[ $rc -eq 3 ] && [ -f "$UF" ] && uup'
out=$(sess '{"local.udp":[{"v":"1"}]}' -- cca local udp pick 2>&1); rc=$?
ok "提问会话：换节点（cca local udp pick 总是问；App 里现选，不列不转发 UDP 的），选好照常装上、打开，有结果事件" '[ $rc -eq 0 ] && [ "$(asks)" = local.udp ] && evq "e.get(\"q\") == \"local.udp\" and e[\"fields\"][0][\"options\"][0][\"label\"] == \"US-A\" and not any(o[\"label\"] == \"US-B\" for o in e[\"fields\"][0][\"options\"])" && evq "e[\"ev\"] == \"result\" and e[\"code\"] == \"local_udp\"" && cfgok "c[\"local\"][\"udp\"] == \"US-A\"" && uup'
# 在家自动暂停：假 netstat 说物理网卡是 lo0（绑定它也问得到本机回环上的假 STUN），STUN 看到的地址归属地默认是美国
printf 'Routing tables\n\nInternet:\nDestination        Gateway            Flags               Netif Expire\ndefault            127.0.0.1          UGScg                 lo0       \n' > "$T/netstat.txt"
rm -f "$T/away"
out=$(run cca @alice --version 2>&1); rc=$?
ok "在家（经路由器）启动账号：开着本机 UDP 走节点时绕开它的 TUN、绑定物理网卡问 STUN，路由器已经让 UDP 出了大陆：删掉开关文件（root 的内核停下），设的节点留着，说一声" '[ $rc -eq 3 ] && udown && [ ! -e "$UF" ] && [ -e "$H/.cca/udp/home" ] && cfgok "c[\"local\"][\"udp\"] == \"US-A\"" && printf "%s" "$out" | grep -q "在家：路由器已经让这台 Mac 的 UDP 从 198.51.100.21（United States" && printf "%s" "$out" | grep -q "本机 UDP 走节点先停着（出门在外时自动再打开）"'
ok "_gui state：在家暂停着（ok、没在运行、paused）" 'ustate "{\"node\": \"US-A\", \"state\": \"ok\", \"installed\": True, \"running\": False, \"other_vpn\": None, \"paused\": True}"'
out=$(ru cca local udp 2>&1 </dev/null)
ok "cca local udp：在家暂停着照实说（出门在外自动再打开），不说系统服务没在运行" 'printf "%s" "$out" | grep -q "在家暂停着：路由器已经让这台 Mac 的 UDP 经节点出去，本机 UDP 走节点（US-A）先停着" && ! printf "%s" "$out" | grep -q "却没在运行"'
out=$(run cca @alice --version 2>&1); rc=$?
ok "在家暂停着再启动（WebRTC 正常）：不打开、不再说" '[ $rc -eq 3 ] && [ ! -e "$UF" ] && [ -e "$H/.cca/udp/home" ] && ! printf "%s" "$out" | grep -q "本机 UDP"'
mkdir -p "$T/geo"
printf '{"country": "China", "region": "", "city": "", "isp": "Example CN", "country_code": "cn"}' > "$T/geo/198.51.100.21.json"
rm -f "$H/.cca/leak.json"   # 归属地按网段缓存 7 天（leak.json）：换了假的归属地要清掉，不然还是上次查到的美国
out=$(run cca @alice --version 2>&1); rc=$?
ok "在家暂停着、WebRTC 检测却看到中国大陆的地址（路由器不再让 UDP 出大陆）：本机 UDP 走节点重新打开" '[ $rc -eq 3 ] && [ -f "$UF" ] && [ ! -e "$H/.cca/udp/home" ] && uup && printf "%s" "$out" | grep -q "本机 UDP 走节点（US-A）重新打开"'
out=$(run cca @alice --version 2>&1); rc=$?
ok "在家、绑定物理网卡看到的是中国大陆的地址（路由器不管 UDP）：开着的不关" '[ $rc -eq 3 ] && [ -f "$UF" ] && [ ! -e "$H/.cca/udp/home" ] && ! printf "%s" "$out" | grep -q "先停着"'
rm -f "$T/geo/198.51.100.21.json" "$H/.cca/leak.json"
out=$(run cca check alice 2>&1)
ok "在家 cca check（App 定时检测出口）同样暂停" '[ ! -e "$UF" ] && [ -e "$H/.cca/udp/home" ] && udown && printf "%s" "$out" | grep -q "本机 UDP 走节点先停着"'
touch "$T/away"
out=$(run cca check alice 2>&1)
ok "出门在外检测出口（cca check）：在家暂停过的自动再打开，说一声" '[ -f "$UF" ] && [ ! -e "$H/.cca/udp/home" ] && uup && printf "%s" "$out" | grep -q "出门在外：本机 UDP 重新经节点 US-A 出去"'
ok "_gui state：又开着、在运行（paused 是 false）" 'ustate "{\"node\": \"US-A\", \"state\": \"ok\", \"installed\": True, \"running\": True, \"other_vpn\": None, \"paused\": False}"'
rm -f "$T/netstat.txt"; rmdir "$T/geo" 2>/dev/null
out=$(ru cca local off 2>&1 </dev/null); rc=$?
ok "cca local off（不再用内置代理）：本机 UDP 走节点一起关掉（开关文件删掉，root 的内核停下），系统服务留着" '[ $rc -eq 0 ] && udown && [ ! -e "$UF" ] && printf "%s" "$out" | grep -q "本机 UDP 走节点也关掉了" && cfgok "\"udp\" not in c.get(\"local\", {})" && [ -f "$UR/local.cca.udp.plist" ]'
n=$(admins)
out=$(ru cca local udp uninstall 2>&1 </dev/null); rc=$?
ok "cca local udp uninstall：弹一次授权框，bootout、删掉 root 那边的文件、launchd 配置和日志" '[ $rc -eq 0 ] && [ "$(admins)" = $((n + 1)) ] && [ ! -e "$UR/cca-udp" ] && [ ! -e "$UR/local.cca.udp.plist" ] && [ ! -e "$UR/cca-udp.log" ] && grep -q "^LAUNCHCTL bootout system/local.cca.udp$" "$T/launchctl.log" && [ ! -e "$T/launchd/local.cca.udp.plist" ]'
out=$(ru cca local udp uninstall 2>&1 </dev/null); rc=$?
ok "没装时 uninstall：说没装，不弹授权框" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "系统服务没装" && [ "$(admins)" = $((n + 1)) ]'
kill "$STUN_PID" 2>/dev/null; wait "$STUN_PID" 2>/dev/null; STUN="" STUN_PID=""
core_stop; rm -f "$T/away" "$T/stun_ip"; rm -rf "$GA" "$CN" "$UR" "$H/.cca/udp" "$T/launchd" "$CU"
cp "$T/config.udp" "$H/.cca/config.json"; cp "$T/accounts.udp" "$H/.cca/accounts.json"

fi
if sect 11b5 after 11b1; then
# 11b5. 辅助安装（cca [codex|agy] install-cli；终端里用到没装的命令时先问）：官方安装脚本（假 curl 给 $T/fake_installer.sh）先直连，
#       不行时问过再经内置代理的一个节点装：另起的临时内核（假 mihomo，状态在 $T/core_install），节点由 Team 的配置的 install_node
#       指定（tm_fake 写一个加入了的 Team），没指定时现选。节点定义是内置代理的那些（这里直接写 core/nodes.json）。这一节结束时
#       Team、配置、命令都还原
IL="$T/install.log"; ID="$T/core_install"; TI="$T/tmpi"; mkdir -p "$TI"; : > "$IL"
NP="$T/bin:$H/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin"   # 不带 /opt/homebrew/bin（那里可能装着真的 codex）
ri() { run PATH="$NP" TMPDIR="$TI" "$@"; }
toff() { mv "$T/bin/$1" "$T/$1.off"; }   # 模拟没装这个命令（假的安装脚本装上时链接到 $T/<命令>.off）
tback() { rm -f "$H/.local/bin/$1"; mv "$T/$1.off" "$T/bin/$1"; }
ileft() { ls "$TI" | grep -c '^cca-cli\.'; }   # 留下的临时目录（应该都删了）
icfg() { "$TESTBIN" check -f "c=$ID/last_config.json" -- "$1"; }   # 临时内核收到的配置（c）
istopped() { [ ! -f "$ID/up" ] && ! kill -0 "$(cat "$ID/pid")" 2>/dev/null && [ ! -e "$(cat "$ID/home")" ]; }   # 临时内核停了，它的目录（有节点密钥）删了
ipol() {   # ipol 节点：这台设备在一个 Team 里，它的配置写着 install_node（不写节点：不在任何 Team 里）
	rm -rf "$H/.cca/teams"; [ -z "${1:-}" ] || tm_fake 书房组 "{\"install_node\": \"$1\"}" >/dev/null
}
cp "$H/.cca/config.json" "$T/config.inst"; cp "$H/.cca/accounts.json" "$T/accounts.inst"
ok "_gui hello：说明有辅助安装（App 据此在“没装 X 命令”的地方给「安装」，交给终端运行 cca install-cli）" 'gj hello | jok "d[\"install_cli\"] == 1"'
out=$(run cca help 2>&1)
ok "cca help 里有 cca install-cli" 'printf "%s" "$out" | grep -q "cca install-cli  *用官方安装脚本装 Claude Code"'
out=$(ri cca install-cli 2>&1); rc=$?
ok "cca install-cli：已经装了就只说一声，不下载安装脚本" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -qF "已经装了 claude：$T/bin/claude" && [ ! -s "$IL" ]'
# 直连：在空环境里运行（不带账号、代理设置和 API key；claude 用一次性的配置目录），PATH 里有 ~/.local/bin（安装脚本不去改 shell 的配置文件）
toff claude
out=$(ri ANTHROPIC_API_KEY=sk-INSTALL-LEAK-1 CLAUDE_CODE_USE_BEDROCK=1 HTTPS_PROXY=http://127.0.0.1:9 cca install-cli 2>&1); rc=$?
ok "cca install-cli（没装 claude）：直连下载官方安装脚本、运行，装进 ~/.local/bin 后说一声" '[ $rc -eq 0 ] && grep -qx "INSTALL-GET claude direct" "$IL" && grep -qx "INSTALL-DONE claude via=direct" "$IL" && printf "%s" "$out" | grep -qF "装好了 claude：$H/.local/bin/claude" && [ "$(readlink "$H/.local/bin/claude")" = "$T/claude.off" ]'
ok "安装脚本在空环境里运行：bash，不带代理设置、API key 和 cca 自己的变量；临时目录在 TMPDIR 里，claude 用里面一次性的配置目录；用完删掉，不起临时内核" 'grep -q "^INSTALL-RUN claude shell=/bin/bash proxy= tmp=$TI/cca-cli\.[^ /]* cfg=$TI/cca-cli\.[^ /]*/claude nonint= path0=$H/.local/bin leak=\[\]$" "$IL" && [ "$(ileft)" = 0 ] && [ ! -e "$ID/pid" ] && ! grep -q sk-INSTALL-LEAK "$IL" env.log'
tback claude
toff codex; : > "$IL"
if [ -x /opt/homebrew/bin/codex ] || [ -x /usr/local/bin/codex ]; then echo "SKIP  cca codex install-cli（这台机器的 /opt/homebrew/bin、/usr/local/bin 里装着 codex）"
else
	out=$(ri cca codex install-cli 2>&1); rc=$?
	ok "cca codex install-cli：codex 的安装脚本用 sh 运行、不问问题（CODEX_NON_INTERACTIVE）；只装命令不建 Codex 的账号表" '[ $rc -eq 0 ] && grep -q "^INSTALL-RUN codex shell=/bin/sh proxy= tmp=$TI/cca-cli\.[^ /]* cfg= nonint=1 path0=$H/.local/bin leak=\[\]$" "$IL" && printf "%s" "$out" | grep -qF "装好了 codex：$H/.local/bin/codex"'
fi
tback codex
# 直连拿不到安装脚本：经内置代理的节点（节点定义：路由器上拷来的 US-A～D、HK-A2）
mkdir -p "$CN"; chmod 700 "$CN"
"$TESTBIN" run 'print(json.dumps({"version": 1, "saved_at": time.time(), "nodes": [], "proxies": [{"name": n, "type": "ss", "server": "192.0.2.%d" % (51 + i), "port": 8388, "cipher": "aes-128-gcm", "password": "x"} for i, n in enumerate(["US-A", "US-B", "US-C", "US-D", "HK-A2"])]}), end="")' > "$CN/nodes.json"
chmod 600 "$CN/nodes.json"
toff agy; touch "$T/install_direct_down"; : > "$IL"; : > gh.log
out=$(ri cca agy install-cli 2>&1); rc=$?
ok "直连拿不到安装脚本、没有 Team 的配置指定安装节点、非交互：说明要在终端里选一个，不起临时内核、不装；不建 agy 的账号表" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "直连拿不到安装脚本" && printf "%s" "$out" | grep -q "没有指定安装用的节点（Team 的配置里的 install_node），要在终端里选一个：运行 cca agy install-cli" && [ ! -e "$ID/pid" ] && [ ! -e "$H/.local/bin/agy" ] && [ ! -e "$H/.cca/agy.json" ]'
out=$(ri CCA_TTY="$(ans 2)" cca agy install-cli 2>&1); rc=$?
ok "终端里现选一个节点（选了就是同意，不记下）：经它的临时代理拿到安装脚本、运行（安装脚本自己下载也经它）；内核文件第一次用时下载" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "经内置代理的哪个节点安装 agy？" && grep -qx "INSTALL-GET agy via US-B" "$IL" && grep -qx "INSTALL-DONE agy via=US-B" "$IL" && grep -q "^INSTALL-RUN agy shell=/bin/bash proxy=http://127.0.0.1:[0-9]* .* leak=\[\]$" "$IL" && printf "%s" "$out" | grep -qF "装好了 agy：$H/.local/bin/agy" && grep -q "^GH mihomo" gh.log && [ ! -e "$H/.cca/agy.json" ]'
ok "临时内核：只在 127.0.0.1 上开一个入站（直通只有这个节点的组），规则只有 MATCH,REJECT，不开控制接口、通用的代理端口、TUN、DNS；装完就停，它的目录（有节点密钥）和临时目录都删掉" 'icfg "[l[\"listen\"] for l in c[\"listeners\"]] == [\"127.0.0.1\"] and c[\"listeners\"][0][\"proxy\"] == \"CCA-INSTALL\" and c[\"proxy-groups\"] == [{\"name\": \"CCA-INSTALL\", \"type\": \"select\", \"proxies\": [\"US-B\"]}] and [p[\"name\"] for p in c[\"proxies\"]] == [\"US-B\"] and c[\"rules\"] == [\"MATCH,REJECT\"] and not any(k in c for k in (\"port\", \"mixed-port\", \"socks-port\", \"tun\", \"dns\", \"external-controller\", \"external-controller-unix\"))" && istopped && [ "$(ileft)" = 0 ]'
rm -f "$H/.local/bin/agy"; touch "$T/tun"; : > "$IL"
out=$(ri CCA_TTY="$(ans 2)" cca agy install-cli 2>&1); rc=$?
ok "开着 TUN（去公网的路由走 utun9）：临时内核和内置代理一样把出站绑定到物理网卡 en0，照常装好" '[ $rc -eq 0 ] && grep -qx "INSTALL-DONE agy via=US-B" "$IL" && icfg "c[\"interface-name\"] == \"en0\" and \"dns\" not in c" && istopped'
rm -f "$T/tun" "$H/.local/bin/agy"
# Team 的配置指定安装用的节点（install_node）：路由器上改过名的（cca 记下的 node_renames）按现在的名字
ipol US-OLD
"$TESTBIN" edit --indent 2 --unicode "c=$H/.cca/config.json" "c['node_renames'] = {'US-OLD': 'US-B'}"
: > "$IL"
out=$(ri CCA_TTY="$(ans y)" cca agy install-cli 2>&1); rc=$?
ok "Team 的配置指定了安装节点（写的是 US-OLD：路由器上改了名，按现在的名字 US-B）：直连拿不到时问过（默认是）再经它的临时代理装上" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "直连拿不到安装脚本。经内置代理的节点 US-B 安装 agy 吗？" && grep -qx "INSTALL-GET agy via US-B" "$IL" && grep -qx "INSTALL-DONE agy via=US-B" "$IL" && istopped && [ "$(ileft)" = 0 ]'
rm -f "$H/.local/bin/agy" "$ID/pid"; : > "$IL"
out=$(ri CCA_TTY="$(ans n)" cca agy install-cli 2>&1); rc=$?
ok "不同意：不起临时内核，什么都不装" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "没有安装 agy（以后可以运行 cca agy install-cli）" && [ ! -e "$ID/pid" ] && ! grep -q " via" "$IL" && [ ! -e "$H/.local/bin/agy" ]'
out=$(runev PATH="$NP" TMPDIR="$TI" cca agy install-cli 2>&1); rc=$?
ok "非交互（界面 App）：记一条 consent（install_proxy，范围是节点），不装" '[ $rc -ne 0 ] && evq "e[\"ev\"] == \"consent\" and e[\"item\"] == \"install_proxy\" and e[\"grant\"] == \"install_proxy:US-B\" and e[\"default\"] == \"yes\"" && [ ! -e "$ID/pid" ] && [ ! -e "$H/.local/bin/agy" ]'
out=$(runev PATH="$NP" TMPDIR="$TI" CCA_GRANT=install_proxy:US-B cca agy install-cli 2>&1); rc=$?
ok "同意之后带着授权重跑：经 US-B 装上" '[ $rc -eq 0 ] && [ -L "$H/.local/bin/agy" ] && istopped'
rm -f "$H/.local/bin/agy"
ipol US-Z; : > "$IL"
out=$(ri CCA_TTY="$(ans 3)" cca agy install-cli 2>&1); rc=$?
ok "Team 的配置指定的安装节点这台机器上没有定义：说一声，在终端里现选一个" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "Team 的配置指定的安装节点 US-Z 在这台机器上没有定义" && grep -qx "INSTALL-GET agy via US-C" "$IL"'
rm -f "$H/.local/bin/agy"; ipol US-B
# 拿得到安装脚本、它自己直连下载不了（实际最常见）：直连没装成，问过经 US-B 再装一次
rm -f "$T/install_direct_down"; touch "$T/install_dl_down"; : > "$IL"
out=$(ri CCA_TTY="$(ans y)" cca agy install-cli 2>&1); rc=$?
rm -f "$T/install_dl_down"
ok "直连拿到了安装脚本、它自己下载不了：直连没装成，问过经 US-B 再装一次，装上" '[ $rc -eq 0 ] && grep -qx "INSTALL-GET agy direct" "$IL" && printf "%s" "$out" | grep -q "直连没装成。经内置代理的节点 US-B 安装 agy 吗？" && grep -qx "INSTALL-DONE agy via=US-B" "$IL" && [ -L "$H/.local/bin/agy" ] && istopped && [ "$(ileft)" = 0 ]'
rm -f "$H/.local/bin/agy"; touch "$T/install_fail"; : > "$IL"
out=$(ri CCA_TTY="$(ans y)" cca agy install-cli 2>&1); rc=$?
rm -f "$T/install_fail"
ok "安装脚本失败：经 US-B 再试也失败就照实说（安装脚本的输出照样给用户看）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "经 US-B 也没装成" && printf "%s" "$out" | grep -q "Installation failed (fake)" && [ "$(grep -c "^INSTALL-RUN agy" "$IL")" = 2 ] && istopped && [ "$(ileft)" = 0 ] && [ ! -e "$H/.local/bin/agy" ]'
touch "$T/install_html"; : > "$IL"
out=$(ri CCA_TTY="$(ans n)" cca agy install-cli 2>&1); rc=$?
rm -f "$T/install_html"
ok "拿到的不是脚本（比如出错的网页）：算没拿到，不运行" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "直连拿不到安装脚本" && ! grep -q "^INSTALL-RUN" "$IL"'
touch "$T/install_noop"; : > "$IL"
out=$(ri CCA_TTY="$(ans y)" cca agy install-cli 2>&1); rc=$?
rm -f "$T/install_noop"
ok "安装脚本跑完了（退出码 0）却没找到命令：照实说，不再经内置代理试" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "安装脚本跑完了，却没找到 agy 命令" && [ "$(grep -c "^INSTALL-RUN agy" "$IL")" = 1 ] && ! printf "%s" "$out" | grep -q "经内置代理的节点"'
touch "$T/install_direct_down" "$ID/start_fail"; : > "$IL"
out=$(ri CCA_TTY="$(ans y)" cca agy install-cli 2>&1); rc=$?
rm -f "$ID/start_fail"
ok "临时内核起不来：照实说（带内核最后一行输出），不装，临时目录删掉" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "经 US-B 的临时代理没起来：.*Parse config error: fake" && ! grep -q " via" "$IL" && [ "$(ileft)" = 0 ] && [ ! -e "$H/.local/bin/agy" ]'
tback agy; rm -f "$T/install_direct_down"
# 用到没装的命令：终端里先问要不要装，装上后接着做；非交互时说明怎么装
toff claude; : > "$IL"; : > claude.log
out=$(ri CCA_TTY="$(ans y)" cca @alice --version 2>&1); rc=$?
ok "终端里启动账号、没装 claude：先问要不要装，装上后照常启动（用的是刚装上的）" '[ $rc -eq 3 ] && printf "%s" "$out" | grep -q "没找到 claude 命令。现在用官方安装脚本装上吗？" && grep -qx "INSTALL-DONE claude via=direct" "$IL" && [ -s claude.log ]'
rm -f "$H/.local/bin/claude"; : > "$IL"
out=$(runev PATH="$NP" cca @alice --version 2>&1); rc=$?
ok "非交互（启动器、界面 App）没装 claude：不问不装，说明用 cca install-cli 装（原因码 tool_missing）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "找不到 claude 命令：运行 cca install-cli 用官方安装脚本装上" && evq "e[\"ev\"] == \"fail\" and e[\"code\"] == \"tool_missing\"" && [ ! -s "$IL" ]'
tback claude
# 还原：Team（这一节开始时不在任何 Team 里）、配置、账号表，内置代理的目录（11b4 结束时就删了）
rm -rf "$H/.cca/teams" "$CN" "$ID"
cp "$T/config.inst" "$H/.cca/config.json"; cp "$T/accounts.inst" "$H/.cca/accounts.json"
ok "辅助安装用完不留东西：没建 agy 的账号表，~/.local/bin 里只剩原来的" '[ ! -e "$H/.cca/agy.json" ] && [ ! -e "$H/.local/bin/agy" ] && [ ! -e "$H/.local/bin/claude" ] && [ ! -e "$H/.local/bin/codex" ]'

fi
if sect 11b6 after 11b5; then
# 11b6. 服务器上安装（CCA_REMOTE_LOGIN=1：Mac 上走服务器的流程）：从没配置过路由器、直连不通（假 curl：direct_down 连不上，direct_loc 是
#       直连的出口地区）时，cca install、cca add 不问路由器，先问有没有 Team 的邀请链接（默认没有）。有就加入（Team 的服务器是真的
#       辅助程序的 team-server --mode team，管理员由照文档独立实现的那一头 tm_spec 扮演），导入 Team 的配置指定的安装节点和给这台设备的账号的节点，配置内置代理
#       （假内核、假的界面 App），经安装节点装 Claude Code（不再先直连、不另外问），Team 给的账号自动加进来。没有、到了那一步留空：粘贴
#       一条自己的代理当可选节点，配置内置代理。直连通的照旧问路由器。一键安装时带着 CCA_POLICY_REPO（3.6.0 以前打开维护者的共享）：
#       只说一声去掉了。这一节结束时停掉 Team 的服务器，假命令还原
SH="$T/homes"; mkdir -p "$SH/Applications/cca.app/Contents/MacOS"
printf '<plist><dict><key>CFBundleIdentifier</key><string>local.cca.app</string><key>CFBundleShortVersionString</key><string>%s</string></dict></plist>' "$(ver)" > "$SH/Applications/cca.app/Contents/Info.plist"
rs() { env -i LANG=en_US.UTF-8 HOME="$SH" CCA_T="$T" CCA_LOCALTIME="$T/localtime" CCA_COST=off CCA_FP_AUTO=off CCA_SESSION_LIMIT=off CCA_RISK=off CCA_COST_LINE=off CCA_GATEWAY= CCA_HELPER="$HELPERWRAP" CCA_REMOTE_LOGIN=1 CCA_RETRY_WAIT=0 CCA_STUN=127.0.0.1:9 CCA_DOCK_PREFS="$T/dock/dock.plist" CCA_DOCK_SETTLE=0 TMPDIR="$TI" PATH="$T/bin:$SH/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin" TERM=dumb "$@"; }
scfg() { "$TESTBIN" check -f "c=$SH/.cca/config.json" -- "$1"; }   # 服务器那边的 config.json（c）
# Team「云上组」：配置给 sam（走 US-S），指定安装节点 US-I，带着三个节点（US-X 没人用）
SVT="$T/srv6"; tm_cert "$SVT"; ssh-keygen -q -t ed25519 -N '' -C root -f "$SVT/root" </dev/null >/dev/null 2>&1
tm_srv "$SVT" "$(cut -d' ' -f1,2 "$SVT/root.pub")"; SVTPID=$TMPID; SVTPORT=$(cat "$SVT/port"); SVTPIN=$(tm_pin "$SVT")
SVTDOC=$("$TESTBIN" val 'json.dumps({"accounts": {"claude": {"sam@example.com": "US-S"}}, "aliases": {"sam@example.com": "sam"}, "install_node": "US-I", "nodes": {"group": "OpenAi", "proxies": [{"name": n, "type": "ss", "server": "192.0.2.%d" % (81 + i), "port": 8388, "cipher": "aes-128-gcm", "password": "x"} for i, n in enumerate(["US-I", "US-S", "US-X"])]}})')
toff claude; echo HK > "$T/direct_loc"; : > "$IL"; : > curl.log
out=$(rs CCA_TTY="$(ans n)" CCA_POLICY_REPO=example/cca-policy "$H/.cca/bin/cca" install 2>&1); rc=$?
ok "服务器上直连的出口在受限地区：不问路由器，先问有没有 Team 的邀请链接；带着 CCA_POLICY_REPO（3.6.0 以前打开维护者的共享）：只说一声去掉了、改用 Team，不生成 deploy key；没有邀请链接、也没粘贴自己的代理：不装 Claude Code、不加账号，说明之后再运行 cca install" '[ $rc -eq 0 ] && grep -q "^CURL direct https://claude.ai/cdn-cgi/trace" curl.log && printf "%s" "$out" | grep -q "正在检测这台机器能不能直连 claude.ai" && printf "%s" "$out" | grep -q "直连 claude.ai 的出口在香港，不能用：这台机器不用配置路由器，改用 cca 内置的代理" && printf "%s" "$out" | grep -q "维护者的映射 3.6.0 起去掉了（CCA_POLICY_REPO 不再起作用）：向 Team 的管理员要一个邀请链接，装好后运行 cca team join 加入" && printf "%s" "$out" | grep -q "有没有 Team 的邀请链接？ \[y/N\]" && printf "%s" "$out" | grep -q "再运行 cca install 接着配置" && ! printf "%s" "$out" | grep -qE "现在配置路由器|没找到 Claude Code|新增第一个账号|policy\.sh" && scfg "not c.get(\"policy\") and not c.get(\"nodes\") and not c.get(\"router\")" && [ ! -e "$SH/.cca/policy" ]'
rm -f "$T/direct_loc"; touch "$T/direct_down"
out=$(rs CCA_TTY="$(ans n)" cca add 2>&1); rc=$?
ok "cca add（还没有可选节点）：直连不通时同样不先要求配置路由器，先问有没有 Team 的邀请链接；都没有时说明再运行 cca add" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "直连 claude.ai 不通：这台机器不用配置路由器" && printf "%s" "$out" | grep -q "有没有 Team 的邀请链接" && printf "%s" "$out" | grep -q "再运行 cca add 接着配置" && ! printf "%s" "$out" | grep -q "先配置路由器"'
SLINK=$(tm_spec put "$SVT/root" "$SVTPORT" "https://127.0.0.1:$SVTPORT" "$SVTPIN" "$(printf '5d%.0s' $(seq 1 16))" 1 云上组 "$SVTDOC")
: > "$IL"
out=$(rs CCA_TTY="$(ans y "$SLINK")" cca install 2>&1); rc=$?
ok "有 Team 的邀请链接：加入，导入 Team 的配置指定的安装节点和给这台设备的账号的节点（配置带的别的节点不导入），Team 给的账号自动加进来；邀请链接不在输出里" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已加入「云上组」（127.0.0.1:${SVTPORT}）" && printf "%s" "$out" | grep -q "已导入 Team 的配置带的节点：US-I、US-S（这台机器的可选节点）" && scfg "c[\"nodes\"] == [\"US-I\", \"US-S\"] and sorted(c[\"node_ids\"]) == [\"US-I\", \"US-S\"]" && grep -q "\"sam(sam@example.com)\": \"US-S\"" "$SH/.cca/accounts.json" && printf "%s" "$out" | grep -q "按「云上组」的配置添加了 Claude 账号 sam" && ! printf "%s" "$out" | grep -qF "$SLINK"'
ok "接着配置好内置代理（假的界面 App 托管内核），sam 的端口切到 US-S" 'scfg "c[\"local\"][\"client\"] == \"builtin\"" && printf "%s" "$out" | grep -q "本机端口池已就绪：内置代理 127.0.0.1:7901" && [ -f "$CD/up" ] && [ "$(csel CCA-1)" = US-S ]'
ok "经内置代理的安装节点（Team 的配置指定的 US-I）装 Claude Code：问一句（默认是），不再先直连、不另外征求同意；装完临时内核停掉、临时目录删掉；有账号了不再问新增账号" 'printf "%s" "$out" | grep -q "没找到 Claude Code（claude 命令）。现在经内置代理用官方安装脚本装上吗？" && grep -qx "INSTALL-GET claude via US-I" "$IL" && grep -qx "INSTALL-DONE claude via=US-I" "$IL" && ! grep -q "INSTALL-GET claude direct" "$IL" && ! printf "%s" "$out" | grep -q "安装 claude 吗" && printf "%s" "$out" | grep -qF "装好了 claude：$SH/.local/bin/claude" && istopped && [ "$(ileft)" = 0 ] && ! printf "%s" "$out" | grep -qE "新增第一个账号|现在配置路由器"'
core_stop; rm -f "$SH/.local/bin/claude"; tback claude
SH="$T/homes3"; rm -f "$T/direct_down"; : > curl.log
out=$(rs CCA_TTY="$(ans n n)" "$H/.cca/bin/cca" install 2>&1); rc=$?
ok "服务器上能直连：照旧问要不要配置路由器，不问 Team 的邀请链接、不导入节点" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "这台机器能直连 claude.ai" && printf "%s" "$out" | grep -q "现在配置路由器" && ! printf "%s" "$out" | grep -q "有没有 Team 的邀请链接" && scfg "not c.get(\"nodes\")"'
# 没有 Team 的邀请链接（默认）：粘贴一条自己的代理当可选节点，配置好内置代理
SH="$T/homes4"; mkdir -p "$SH/Applications"; cp -R "$T/homes/Applications/cca.app" "$SH/Applications/"
touch "$T/direct_down"
out=$(rs CCA_TTY="$(ans n 'socks5://u:p@198.51.100.7:1080' . n n)" "$H/.cca/bin/cca" install 2>&1); rc=$?
ok "服务器上直连不通、没有 Team 的邀请链接：粘贴一条自己的代理当可选节点（内核校验过），配置好内置代理；没加入 Team" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "有没有 Team 的邀请链接？ \[y/N\]" && printf "%s" "$out" | grep -q "节点用你自己的代理" && printf "%s" "$out" | grep -q "已加上你的代理：" && scfg "len(c[\"nodes\"]) == 1 and c[\"local\"][\"client\"] == \"builtin\"" && [ -z "$(ls "$SH/.cca/teams" 2>/dev/null)" ] && [ ! -e "$SH/.cca/policy" ]'
out=$(rs CCA_TTY="$(ans n n)" "$H/.cca/bin/cca" install 2>&1); rc=$?
ok "再运行 cca install：已经有可选节点了，不再问有没有 Team 的邀请链接、不再要代理" '[ $rc -eq 0 ] && ! printf "%s" "$out" | grep -qE "有没有 Team 的邀请链接|节点用你自己的代理"'
core_stop
# 答了有邀请链接、到了那一步又留空（先不加入）：接着粘贴一条自己的代理
SH="$T/homes5"; mkdir -p "$SH/Applications"; cp -R "$T/homes/Applications/cca.app" "$SH/Applications/"
out=$(rs CCA_TTY="$(ans y '' 'socks5://u:p@198.51.100.8:1080' . n n)" "$H/.cca/bin/cca" install 2>&1); rc=$?
ok "服务器上直连不通、答了有 Team 的邀请链接、到了那一步留空：先不加入（说之后运行 cca team join），接着粘贴一条自己的代理当可选节点，配置好内置代理；没加入 Team" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "邀请链接（cca-team1. 开头，输入不显示；留空是先不加入）" && printf "%s" "$out" | grep -q "先不加入 Team：以后运行 cca team join 加入" && ! printf "%s" "$out" | grep -q "App 的「共享与同步」" && printf "%s" "$out" | grep -q "已加上你的代理：" && scfg "len(c[\"nodes\"]) == 1 and c[\"local\"][\"client\"] == \"builtin\"" && [ -z "$(ls "$SH/.cca/teams" 2>/dev/null)" ]'
core_stop; rm -f "$T/direct_down"
tm_stop "$SVTPID"   # 还原：停掉云上组的服务器

fi
if sect 11c after 11b1; then
# 11c. 一键安装（install.sh）：全新的 HOME，下载最新版、验签、安装
H3="$T/home3"; mkdir -p "$H3" "$T/tmp3"
sed "s|^RELEASE_KEY=\".*\"$|RELEASE_KEY=\"$TESTPUB test-release\"|" "$D/../install.sh" > "$T/install.sh"
r3() { env -i LANG=en_US.UTF-8 HOME="$H3" TMPDIR="$T/tmp3" CCA_T="$T" CCA_LOCALTIME="$T/localtime" CCA_COST=off CCA_FP_AUTO=off CCA_SESSION_LIMIT=off CCA_RISK=off CCA_COST_LINE=off CCA_GATEWAY= CCA_HELPER="$HELPERWRAP" SHELL=/bin/zsh PATH="$T/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" TERM=dumb "$@"; }
publish 9.9.20
out=$(r3 CCA_TTY="$(ans y n n)" CCA_POLICY_REPO=example/cca-policy bash "$T/install.sh" 2>&1); rc=$?
ok "一键安装时带着 CCA_POLICY_REPO（3.6.0 以前打开维护者的共享）：只说一声去掉了、向 Team 的管理员要邀请链接，不生成 deploy key、不拉映射、不写进配置" 'printf "%s" "$out" | grep -q "维护者的映射 3.6.0 起去掉了（CCA_POLICY_REPO 不再起作用）：向 Team 的管理员要一个邀请链接，装好后运行 cca team join 加入" && [ ! -e "$H3/.cca/policy" ] && ! grep -q "\"policy\"" "$H3/.cca/config.json" && ! printf "%s" "$out" | grep -q "policy\.sh"'
ok "一键安装：下载最新版、验签、装到 ~/.cca/bin 并链接" '[ $rc -eq 0 ] && [ "$("$H3/.cca/bin/cca" version)" = 9.9.20 ] && [ "$(readlink "$H3/.local/bin/cca")" = "$H3/.cca/bin/cca" ] && [ "$(readlink "$H3/.local/bin/cxa")" = cca ] && [ "$(readlink "$H3/.local/bin/aga")" = cca ] && printf "%s" "$out" | grep -q "已下载 cca 9.9.20，签名校验通过"'
ok "一键安装：~/.local/bin 不在 PATH 里时，问过之后写进 ~/.zshrc" 'grep -qF "export PATH=\"\$HOME/.local/bin:\$PATH\"" "$H3/.zshrc" && printf "%s" "$out" | grep -q "打开一个新的终端标签，输入 cca 就能用"'
out=$(r3 CCA_TTY="$(ans n n)" bash "$T/install.sh" 2>&1); rc=$?
ok "再运行一次：修复/重装，不重复写 PATH" '[ $rc -eq 0 ] && [ "$(grep -c "\.local/bin" "$H3/.zshrc")" = 1 ] && printf "%s" "$out" | grep -q "已经写在"'
# cca install 里的账号三种工具一样问（3.7.12 及以前只加 Claude Code 的、只问 Claude Code 装不装）：一个账号都没有时问新增、加哪种，选的那种
# 没装先问要不要装；已经有账号的，有账号的工具里没装的才问。一个可选节点（US-A，定义是拷来的：没有路由器的机器上，没有定义、也没有账号用的
# 可选节点对账时会去掉）：加账号那步只用选它。新机器上还没装 Codex、Claude Code（一键安装不再要求先装好它们）
"$TESTBIN" edit --indent 2 --unicode "c=$H3/.cca/config.json" 'c["nodes"] = ["US-A"]'
mkdir -p "$H3/.cca/core"; (umask 077; printf '%s' '{"proxies": [{"name": "US-A", "type": "socks5", "server": "192.0.2.10", "port": 1081}], "saved_at": 1, "nodes": ["US-A"]}' > "$H3/.cca/core/nodes.json")
mv "$T/bin/codex" "$T/codex.off"; : > "$T/install.log"
out=$(r3 CCA_TTY="$(ans n y 2 n cx3@example.com '' 1)" "$H3/.cca/bin/cca" install 2>&1); rc=$?
ok "cca install：一个账号都没有时问新增第一个、加哪种（三种都列、默认 Claude Code；没装的说选了以后问要不要装上）；选 Codex、没装 codex：问要不要装（不装说以后怎么装），再添加 Codex 的账号（建出 codex.json，Claude 的账号表不动）" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "现在新增第一个账号？" && printf "%s" "$out" | grep -q "添加哪种账号？" && printf "%s" "$out" | grep -q "1\. Claude：Anthropic 的账号" && printf "%s" "$out" | grep -q "2\. ChatGPT：OpenAI 的账号（ChatGPT Plus、Pro 这些套餐）；还没装 codex 命令：选了以后问要不要装上" && printf "%s" "$out" | grep -q "3\. Gemini：" && printf "%s" "$out" | grep -q "没找到 Codex（codex 命令）。现在用官方安装脚本装上吗？" && printf "%s" "$out" | grep -q "以后用 cca codex install-cli 装 Codex" && ! grep -q "INSTALL-" "$T/install.log" && tblok "t == {\"cx3@example.com\": \"US-A\"}" "$H3/.cca/codex.json" && tblok "t == {}" "$H3/.cca/accounts.json"'
mv "$T/bin/claude" "$T/claude.off"; : > "$T/install.log"
out=$(r3 CCA_TTY="$(ans n y)" "$H3/.cca/bin/cca" install 2>&1); rc=$?
rm -f "$H3/.local/bin/codex"; mv "$T/codex.off" "$T/bin/codex"
ok "再运行 cca install（已经有 Codex 的账号）：不问新增，有账号的工具里没装的（codex）问要不要装、装上；没有账号的 Claude Code 不问" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "没找到 Codex（codex 命令）。现在用官方安装脚本装上吗？" && grep -qx "INSTALL-DONE codex via=direct" "$T/install.log" && ! printf "%s" "$out" | grep -qE "新增第一个账号|没找到 Claude Code"'
rm -f "$H3/.cca/codex.json"; : > "$T/install.log"   # 又一个账号都没有了；Claude Code 还没装
out=$(r3 CCA_TTY="$(ans n y 1 y ann@example.com '' 1)" "$H3/.cca/bin/cca" install 2>&1); rc=$?
rm -f "$H3/.local/bin/claude"; mv "$T/claude.off" "$T/bin/claude"
ok "cca install：选 Claude Code、没装时问过之后用官方安装脚本装上（~/.local/bin 不在 PATH 里也找得到），再添加它的账号" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "1\. Claude：Anthropic 的账号（Claude Pro、Max 这些套餐）；还没装 claude 命令：选了以后问要不要装上" && printf "%s" "$out" | grep -q "没找到 Claude Code（claude 命令）。现在用官方安装脚本装上吗？" && grep -qx "INSTALL-DONE claude via=direct" "$T/install.log" && printf "%s" "$out" | grep -qF "装好了 claude：$H3/.local/bin/claude" && printf "%s" "$out" | grep -q "~/.local/bin 不在 PATH 里" && tblok "t == {\"ann@example.com\": \"US-A\"}" "$H3/.cca/accounts.json"'
publish 9.9.21; echo "# 篡改" >> "$G/v9.9.21/cca"; rm -rf "$H3"; mkdir -p "$H3"
out=$(r3 CCA_TTY="$(ans y n n)" bash "$T/install.sh" 2>&1); rc=$?
ok "一键安装：签名不对就不装" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "签名校验没通过" && [ ! -e "$H3/.cca" ]'
n_gh=$(grep -c "GH latest-get" gh.log)
r3 bash -c "head -c 1500 '$T/install.sh' | bash" >/dev/null 2>&1
ok "install.sh 只下载了一半：什么都不执行" '[ "$(grep -c "GH latest-get" gh.log)" = "$n_gh" ] && [ ! -e "$H3/.cca" ]'
publish 9.9.22; publish 9.9.23-beta.1
r3 CCA_TTY="$(ans y n n)" bash "$T/install.sh" >/dev/null 2>&1
out=$(r3 CCA_TTY="$(ans n n)" bash "$T/install.sh" v9.9.23-beta.1 2>&1); rc=$?
ok "一键安装默认装最新的正式版；指定版本号时（写成 tag 的样子 v9.9.23-beta.1 也认）装那个测试版，换下来的正式版留着" '[ $rc -eq 0 ] && [ "$("$H3/.cca/bin/cca" version)" = 9.9.23-beta.1 ] && printf "%s" "$out" | grep -q "正在下载 cca 9.9.23-beta.1" && [ "$(cat "$H3/.cca/update/cca.prev.version")" = 9.9.22 ]'
out=$(r3 "$H3/.cca/bin/cca" update --rollback 2>&1)
ok "一键安装装上的测试版也能退回" '[ "$("$H3/.cca/bin/cca" version)" = 9.9.22 ] && printf "%s" "$out" | grep -q "已退回 9.9.22"'
# 下载用的临时目录在 TMPDIR 里：装好了、签名不对没装都要删掉（以前 tmp 是 main 的 local，装完 main 返回以后 EXIT trap 才跑，看不到它，每装一次留下一份）
ok "一键安装用完删掉下载用的临时目录（装好了、签名不对没装都删）" '! ls -d "$T/tmp3"/cca-install.* >/dev/null 2>&1'
# 依赖太旧（RHEL / Rocky 8 的 OpenSSH 8.0 这类）：下载之前就说清楚；cca install 自己也查（手动下载的）
mkdir -p "$T/oldssh"
printf '#!/bin/sh\n[ "$1" = -V ] || exit 1\necho "OpenSSH_8.0p1, OpenSSL 1.1.1k  FIPS 25 Mar 2021" >&2\n' > "$T/oldssh/ssh"
chmod +x "$T/oldssh/ssh"
n_gh=$(grep -c "GH latest-get" gh.log)
out=$(r3 PATH="$T/oldssh:$T/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" CCA_TTY="$(ans y n n)" bash "$T/install.sh" 2>&1); rc=$?
ok "一键安装：OpenSSH 太旧（8.0；校验发布签名的 ssh-keygen -Y 要 8.1）时说清楚，不下载" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "OpenSSH 太旧（8.0）" && [ "$(grep -c "GH latest-get" gh.log)" = "$n_gh" ]'
# 辅助程序只有四种机器的（Intel / Apple 芯片的 Mac，x86_64 / arm64 的 Linux）：别的机器下载之前就说清楚（假的 uname 说自己是 riscv64）
mkdir -p "$T/oddcpu"; printf '#!/bin/sh\n[ "$1" = -m ] && { echo riscv64; exit 0; }\nexec /usr/bin/uname "$@"\n' > "$T/oddcpu/uname"; chmod +x "$T/oddcpu/uname"
out=$(r3 PATH="$T/oddcpu:$T/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" CCA_TTY="$(ans y n n)" bash "$T/install.sh" 2>&1); rc=$?
ok "一键安装：这种机器（riscv64）用不了时说清楚，不下载" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "cca 只支持 Intel / Apple 芯片的 Mac，x86_64 / arm64 的 Linux（这台是 riscv64）" && [ "$(grep -c "GH latest-get" gh.log)" = "$n_gh" ]'
out2=$(r3 PATH="$T/oldssh:$T/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin" "$H3/.cca/bin/cca" install 2>&1); rc2=$?
ok "cca install 也查 OpenSSH 的版本（手动下载的）" '[ $rc2 -ne 0 ] && printf "%s" "$out2" | grep -q "OpenSSH 太旧（8.0）"'

fi
if sect 11d after 1; then
# 11d. 程序坞：cca 打开的 App 实例（账号的 Chrome、桌面 App）、终端交接用完退出的系统终端，退出以后去掉程序坞「最近使用的 App」里
# 留下的图标（cca _dock-tidy）。测试里程序坞的设置是 $T/dock/dock.plist（run 带着 CCA_DOCK_PREFS；CCA_DOCK_SETTLE=0：不等），
# 假 killall 只记一笔，假 lsappinfo 回 $T/lsappinfo.txt，假 open 像 LaunchServices 那样在后台跑小 App（跑完在 open.log 记 DOCK-APP-DONE）
DK="$T/dock"
dkapp() {   # dkapp 名字 bundle-id [真程序]：沙箱里的假 App
	mkdir -p "$DK/$1.app/Contents/MacOS"
	printf '<?xml version="1.0" encoding="UTF-8"?>\n<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>%s</string><key>CFBundleExecutable</key><string>%s</string></dict></plist>\n' "$2" "$1" > "$DK/$1.app/Contents/Info.plist"
	[ -z "${3:-}" ] || { cp "$3" "$DK/$1.app/Contents/MacOS/$1"; codesign -s - -f "$DK/$1.app" >/dev/null 2>&1; }
}
dk() { "$TESTBIN" dockpl "$DK/dock.plist" "$@"; }   # set 最近使用的 [固定的] [show-recents] | get | add App
kills() { local n; n=$(grep -c '^KILLALL Dock$' "$T/killall.log" 2>/dev/null); echo "${n:-0}"; }   # 重启了几次程序坞
dkwait() { local i; for i in $(seq 1 100); do [ "$(grep -cxF -- "$3" "$1" 2>/dev/null)" -ge "$2" ] 2>/dev/null && return 0; sleep 0.1; done; return 1; }   # dkwait 文件 行数 那一行：等到有这么多行是这样的（最多 10 秒）
hires() { perl -MTime::HiRes=time -e 'printf "%.3f", time'; }
mkdir -p "$DK"; dkapp A local.cca.test.a; dkapp B local.cca.test.b; dkapp S local.cca.test.s /bin/sleep
ok "_gui hello：说明能整理程序坞（App 据此让终端交接的脚本退出系统终端以后调 cca _dock-tidy）" 'gj hello | jok "d[\"dock\"] == 1"'
: > "$T/killall.log"; dk set '["A","Preview:nobid","A:nobid"]'
out=$(run cca _dock-tidy "$DK/A.app" 2>&1); rc=$?
ok "程序坞：App 退出后它留在「最近使用的 App」里的图标都去掉（按 bundle id 认，图标里没有 bundle id 的按位置认），别的不动；改完重启程序坞一次，什么都不说" '[ $rc -eq 0 ] && [ -z "$out" ] && [ "$(dk get)" = "Preview:nobid" ] && [ "$(kills)" = 1 ]'
: > "$T/killall.log"; dk set '["B","Preview:nobid"]'
run cca _dock-tidy "$DK/A.app" >/dev/null 2>&1
ok "程序坞：没有它留下的图标时不改设置、不重启程序坞" '[ "$(dk get)" = "B Preview:nobid" ] && [ "$(kills)" = 0 ]'
: > "$T/killall.log"; dk set '["A","B","Preview:nobid"]'
run CCA_DOCK_SETTLE=2 cca _dock-tidy "$DK/A.app" >/dev/null 2>&1 & TA=$!
sleep 0.5; run CCA_DOCK_SETTLE=2 cca _dock-tidy "$DK/B.app" >/dev/null 2>&1 & TB=$!
wait $TA $TB
ok "程序坞：几个先后退出的（最近一次退出以后等一会儿）一起整理，只重启一次；排队的记录不留" '[ "$(dk get)" = "Preview:nobid" ] && [ "$(kills)" = 1 ] && [ -z "$(ls "$DK/cca-dock" | grep exited)" ]'
: > "$T/killall.log"; dk set '["A","Preview:nobid"]'; echo A > "$T/dock_readd"
run cca _dock-tidy "$DK/A.app" >/dev/null 2>&1
ok "程序坞：重启以后又被加回来了（LaunchServices 还留着记录时会这样）：再等一轮、再重启一次" '[ "$(dk get)" = "Preview:nobid" ] && [ "$(kills)" = 2 ] && [ ! -e "$T/dock_readd" ]'
: > "$T/killall.log"; dk set '["A","Preview:nobid"]'; printf 'A\nkeep\n' > "$T/dock_readd"
run cca _dock-tidy "$DK/A.app" >/dev/null 2>&1; rm -f "$T/dock_readd"
ok "程序坞：每次都被加回来：最多重启两次就算了" '[ "$(kills)" = 2 ] && [ "$(dk get)" = "Preview:nobid A-back" ]'
"$DK/S.app/Contents/MacOS/S" 30 & SP=$!
: > "$T/killall.log"; dk set '["S","S","Preview:nobid"]'; run cca _dock-tidy "$DK/S.app" >/dev/null 2>&1; n1=$(kills); r1=$(dk get)
: > "$T/killall.log"; dk set '["S","Preview:nobid"]'; run cca _dock-tidy "$DK/S.app" >/dev/null 2>&1; n2=$(kills); r2=$(dk get)
: > "$T/killall.log"; dk set '["S"]' '["S"]'; run cca _dock-tidy "$DK/S.app" >/dev/null 2>&1; n3=$(kills)
: > "$T/killall.log"; dk set '["A","S","Preview:nobid","B"]'; run cca _dock-tidy "$DK/A.app" >/dev/null 2>&1; n4=$(kills); r4=$(dk get)
kill $SP 2>/dev/null; wait $SP 2>/dev/null
ok "程序坞：同一个 App 还开着一个实例：两个图标里多出一个，要整理；只有它自己的那一个时不动" '[ "$n1" = 1 ] && [ "$r1" = "Preview:nobid" ] && [ "$n2" = 0 ] && [ "$r2" = "S Preview:nobid" ]'
ok "程序坞：固定在程序坞上的 App 开着时用固定的那个图标，「最近使用的 App」里它的图标就是多出来的" '[ "$n3" = 1 ]'
ok "程序坞：要重启时开着的 App 的图标也先拿掉（新的程序坞给在跑的实例重新加一个，不认原来的，不拿掉会多出一个），没开着的照留" '[ "$n4" = 1 ] && [ "$r4" = "Preview:nobid B" ]'
: > "$T/killall.log"; dk set '["A"]' '[]' false; run cca _dock-tidy "$DK/A.app" >/dev/null 2>&1; n1=$(kills)
dk set '["A"]' '[]' true; cp "$H/.cca/config.json" "$T/config.dock"; edit_table 'j["dock_tidy"] = False' "$H/.cca/config.json"
run cca _dock-tidy "$DK/A.app" >/dev/null 2>&1; n2=$(kills)
sleep 30 & P=$!; n_open=$(grep -c 'cca-dock.app' open.log)
run cca _dock-tidy "$DK/A.app" $P >/dev/null 2>&1; n_open2=$(grep -c 'cca-dock.app' open.log)
kill $P; wait $P 2>/dev/null; cp "$T/config.dock" "$H/.cca/config.json"
ok "程序坞：没开「显示最近使用的 App」、config.json 的 dock_tidy 设成 false 时都不整理；关掉了连等待的小 App 都不起" '[ "$n1" = 0 ] && [ "$n2" = 0 ] && [ "$(dk get)" = A ] && [ "$n_open2" = "$n_open" ]'
dkapp G "local.cca.test.guard.$$"; : > "$T/killall.log"; : > "$T/lsappinfo.log"
t0=$(hires); out=$(run CCA_DOCK_PREFS= cca _dock-tidy "$DK/G.app" 2>&1); rc=$?; t1=$(hires)
ok "程序坞：HOME 换过（像这个测试的沙箱）又没指定设置文件时，这个用户真正的程序坞碰都不碰（不查、不改、不重启）" '[ $rc -eq 0 ] && [ -z "$out" ] && [ "$(kills)" = 0 ] && [ ! -s "$T/lsappinfo.log" ] && perl -e "exit($t1 - $t0 < 2 ? 0 : 1)"'
: > "$T/killall.log"; dk set '["A","Preview:nobid"]'
sleep 30 & P=$!; n_open=$(grep -c 'cca-dock.app\] \[--args\]' open.log)
t0=$(hires); out=$(run cca _dock-tidy "$DK/A.app" $P 2>&1); rc=$?; out2=$(run cca _dock-tidy "$DK/A.app" $P 2>&1); rc2=$?; t1=$(hires)
dkwait open.log 1 "DOCK-APP-DONE $P"   # 第二个小 App：已经有一个在等这个进程号，马上退出
waiters=$(ps -axww -o args= | grep -c "[ ]$P $DK/cca-dock ")
ok "程序坞：cca _dock-tidy App 进程号：交给后台小 App（open -g -j -n，LSBackgroundOnly）等它退出，马上返回；同一个进程号只留一个在等" '[ $rc -eq 0 ] && [ $rc2 -eq 0 ] && [ -z "$out$out2" ] && perl -e "exit($t1 - $t0 < 3 ? 0 : 1)" && [ "$(grep -c "cca-dock.app\] \[--args\]" open.log)" = $((n_open + 2)) ] && grep -qF "[-g] [-j] [-n] [-a] [$H/.cca/dock/cca-dock.app] [--args]" open.log && [ "$(plutil -extract LSBackgroundOnly raw "$H/.cca/dock/cca-dock.app/Contents/Info.plist")" = true ] && [ -x "$H/.cca/dock/cca-dock.app/Contents/MacOS/cca-dock" ] && [ "$waiters" = 1 ] && [ -f "$DK/cca-dock/$P.wait" ] && [ "$(kills)" = 0 ]'
kill $P; wait $P 2>/dev/null; dkwait open.log 2 "DOCK-APP-DONE $P"
ok "程序坞：等的那个实例退出了才整理，等待的锁文件删掉" '[ "$(kills)" = 1 ] && [ "$(dk get)" = "Preview:nobid" ] && [ ! -e "$DK/cca-dock/$P.wait" ]'
: > "$T/killall.log"; dk set '["A"]'; sleep 0 & P=$!; wait $P
run cca _dock-tidy "$DK/A.app" $P >/dev/null 2>&1; dkwait open.log 1 "DOCK-APP-DONE $P"
out=$(run cca _dock-tidy "$DK/A.app" 12x 2>&1); rc=$?
ok "程序坞：交过去时那个实例已经退出了：马上整理；进程号不是数字的不收" '[ "$(kills)" = 1 ] && [ -z "$(dk get)" ] && [ $rc -ne 0 ] && printf "%s" "$out" | grep -q "用法: cca _dock-tidy"'
: > "$T/killall.log"; : > "$T/lsappinfo.log"; dk set '["A","Preview:nobid"]'
printf '%s\n' '12) "A" ASN:0x0-0x1234:' '    bundleID="local.cca.test.a"' "    bundle path=\"$DK/A.app\"" '    pid = 123 type="Foreground" flavor=3 (exited-with-subordinates) ' > "$T/lsappinfo.txt"
run cca _dock-tidy "$DK/A.app" >/dev/null 2>&1 & TP=$!
dkwait "$T/lsappinfo.log" 2 "LSAPPINFO list"; held=$(kills)
rm -f "$T/lsappinfo.txt"; wait $TP
ok "程序坞：App 退出了、LaunchServices 还留着它的记录（exited-with-subordinates：它起的进程还在）时先不重启（重启的程序坞会照着记录把它加回去），记录没了再整理" '[ "$held" = 0 ] && [ "$(kills)" = 1 ] && [ "$(dk get)" = "Preview:nobid" ]'
printf '%s\n' '12) "B" ASN:0x0-0x1235:' '    bundleID="local.cca.test.b"' '    pid = 124 type="Foreground" (exited-with-subordinates)' '13) "A" ASN:0x0-0x1236:' '    bundleID="local.cca.test.a"' "    bundle path=\"$DK/A.app\"" '    pid = 125 type="Foreground"' > "$T/lsappinfo.txt"
: > "$T/killall.log"; dk set '["A"]'; run cca _dock-tidy "$DK/A.app" >/dev/null 2>&1; rm -f "$T/lsappinfo.txt"
ok "程序坞：别的 App 留着的记录、这个 App 正常开着的实例的记录不算" '[ "$(kills)" = 1 ]'
: > "$T/killall.log"; : > "$T/lsappinfo.log"; dk set '["A","B","Preview:nobid"]'; echo A > "$T/dock_readd"
printf '%s\n' '12) "A" ASN:0x0-0x1234:' '    bundleID="local.cca.test.a"' '    pid = 123 type="Foreground" (exited-with-subordinates)' > "$T/lsappinfo.txt"
run cca _dock-tidy "$DK/A.app" >/dev/null 2>&1 & TH=$!
dkwait "$T/lsappinfo.log" 1 "LSAPPINFO list"   # 拿着锁，在等 A 的记录
t0=$(hires); run cca _dock-tidy "$DK/B.app" >/dev/null 2>&1; t1=$(hires)
dkwait "$T/killall.log" 1 "KILLALL Dock"; n1=$(kills); r1=$(dk get)
rm -f "$T/lsappinfo.txt"; wait $TH
ok "程序坞：已经有一个在整理（拿着锁）时，新来的记一笔就走，由那一个一起整理" 'perl -e "exit($t1 - $t0 < 2 ? 0 : 1)" && [ "$n1" = 1 ]'
ok "程序坞：有的 App 的记录一直不清（它起的进程还在）时不拖累别的：别的先整理（重启前它的图标也拿掉，新的程序坞照着记录加回一个，不会多），记录没了再整理它" '[ "$r1" = "Preview:nobid A-back" ] && [ "$(kills)" = 2 ] && [ "$(dk get)" = "Preview:nobid" ] && [ -z "$(ls "$DK/cca-dock" | grep exited)" ]'

fi
if sect 12 after 11b1; then
# 12. 一键还原：移除端口池需要重载（restore 已确认）
# 这一节接着 11b1，别的几节里留下的在这里摆上：远程启动的模板，折合金额的缓存、统计好的、别的设备同步来的，~/.gemini 原来的登录和各账号共享的会话
mkdir -p "$H/.cca/remote" "$H/.cca/cost" "$H/.gemini/antigravity-cli/conversations"; chmod 700 "$H/.cca/remote"
printf '{"v": 1, "templates": []}\n' > "$H/.cca/remote/templates.json"
for f in scan session-usage remote worker local; do echo '{}' > "$H/.cca/cost/$f.json"; done; : > "$H/.cca/cost/last"; : > "$H/.cca/cost/scanned"
echo '{"id_token_email": "master@example.com"}' > "$H/.gemini/antigravity-cli/antigravity-oauth-token"; : > "$H/.gemini/antigravity-cli/conversations/from-alice.pb"
cp -R "$T/appsrc/9.9.16/cca.app" "$GA"; "$GA/Contents/MacOS/cca" & GUIPID=$!; sleep 0.3
out=$(run CCA_TTY="$(ans restore)" cca restore 2>&1); rc=$?
kill $GUIPID 2>/dev/null; wait $GUIPID 2>/dev/null
ok "restore：图形界面 App 开着时不还原（先退出它）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "cca 的界面 App" && [ -d "$GA" ] && [ -d "$H/.cca" ]'
mkdir -p "$T/other"; rm -rf "$T/other/cca.app"; cp -R "$T/appsrc/9.9.16/cca.app" "$T/other/cca.app"; echo "$T/other/cca.app/Contents/MacOS/cca" > "$T/gui_copies"
out=$(run CCA_TTY="$(ans restore)" cca restore 2>&1); rc=$?; rm -f "$T/gui_copies"
ok "restore：放在别处的另一份界面 App 开着时也不还原，说是哪一份" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -qF "cca 的另一份界面 App（$T/other/cca.app）" && [ -d "$H/.cca" ]'
# 会话宿主里还开着一个会话（直接起辅助程序的 remote-host，客户端是 sleep）：删掉 ~/.cca 以后它就再也接不上了，先不还原
run script -q /dev/null "$HELPER_BIN" remote-host claude k "测试$$" -- /bin/sleep 60 </dev/null >/dev/null 2>&1 &
rs_host=$!
rs_sess() { ls "$H/.cca/remote" 2>/dev/null | grep -E '^[0-9a-f]{12}\.(sock|json)$'; }   # 会话的 socket 和说明（同一个目录里还有远程启动的模板、启动器的状态）
for rs_i in $(seq 1 100); do [ -n "$(rs_sess)" ] && break; sleep 0.1; done
out=$(run CCA_TTY="$(ans no)" cca restore 2>&1); rc=$?
ok "restore：还有开着的远程会话时不还原（先结束它们）" '[ $rc -ne 0 ] && printf "%s" "$out" | grep -q "还有开着的远程会话，先把它们结束再还原" && [ -d "$H/.cca" ] && [ "$(rs_sess | wc -l | tr -d " ")" = 2 ]'
pkill -f "remote-host claude k 测试$$ -- /bin/sleep 60" 2>/dev/null; kill "$rs_host" 2>/dev/null; wait "$rs_host" 2>/dev/null
for rs_i in $(seq 1 50); do pgrep -f "remote-host claude k 测试$$" >/dev/null 2>&1 || break; sleep 0.1; done
ok "（前提）会话结束了：会话的 socket 和说明都删掉了（远程启动的模板、启动器的状态留着）" '[ -z "$(rs_sess)" ] && [ -f "$H/.cca/remote/templates.json" ]'
# cca uninstall 和 cca restore 是同一条命令的两个名字：确认时输入的是用的那个名字
out=$(run CCA_TTY="$(ans restore)" cca uninstall 2>&1); rc=$?
ok "uninstall：确认时要输入 uninstall（输入 restore 是取消）；清单里说了放在别处的也清掉" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "已取消" && printf "%s" "$out" | grep -q "卸载 cca" && printf "%s" "$out" | grep -q "cca 放在别处的也清掉：解出来的辅助程序和缓存、界面 App 的缓存和设置、shell 启动文件里 cca 加的那两行" && printf "%s" "$out" | grep -q "先打包备份配置" && [ -d "$H/.cca" ]'
out=$(run CCA_TTY="$(ans no)" cca uninstall --no-backup 2>&1); rc=$?
ok "uninstall --no-backup：清单里说不留备份；不认识的参数说用法，什么都不动" '[ $rc -eq 0 ] && printf "%s" "$out" | grep -q "不留备份（--no-backup" && ! printf "%s" "$out" | grep -q "先打包备份配置" && ! printf "%s" "$out" | grep -q "安装前的备份在打包里" && ! run CCA_TTY="$(ans uninstall)" cca uninstall --purge >/dev/null 2>&1 && [ -d "$H/.cca" ]'
# 账号专属的 Chrome 还开着（假的 pgrep 认 $T/app-open 里的记录）：它的资料目录在 ~/.cca 里，删了它还接着往里写
un_ad=$(ls -d "$H"/.cca/accounts/alice-example-com-* 2>/dev/null | head -n 1)
mkdir -p "$T/app-open"; printf '%s\n' "$$" "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome --user-data-dir=$un_ad/chrome --no-first-run" "$un_ad/chrome" 0 > "$T/app-open/900000777"
out=$(run CCA_TTY="$(ans uninstall)" cca uninstall 2>&1); rc=$?
rm -f "$T/app-open/900000777"
ok "uninstall：账号专属的浏览器窗口还开着时不卸载（先关掉）" '[ -n "$un_ad" ] && [ $rc -ne 0 ] && printf "%s" "$out" | grep -q "（浏览器窗口）。先退出它们再还原" && [ -d "$H/.cca" ]'
run CCA_TTY="$(ans "$R1")" cca key alice >/dev/null 2>&1; run CCA_TTY="$(ans "$R2")" cca codex key dave >/dev/null 2>&1
refs=$(ls "$T/keychain" | grep -cE "^cca-(codex-)?ref-")
K=$(cat "$H/.cca/router_ed25519.pub"); echo "$K" >> "$R/root/.ssh/authorized_keys"
# Linux 上的登录凭证和密钥文件：账号表里没有的账号目录（没退出登录）、没记上账的密钥文件，也不能进备份
mkdir -p "$H/.cca/secrets" "$H/.cca/accounts/orphan-example-com/claude"
echo '{"v": 1, "host": "api.example.com", "key": "sk-LEFTOVER-SECRET"}' > "$H/.cca/secrets/cca-api-orphan"
echo '{"claudeAiOauth": {"accessToken": "cred-LEFTOVER-SECRET"}}' > "$H/.cca/accounts/orphan-example-com/claude/.credentials.json"
# Antigravity 账号：表里登录着的 gina 也退出登录；账号表里没有的账号目录（没退出登录）里的 token 同样不进备份
echo '{"gina@example.com": "US-A"}' > "$H/.cca/agy.json"
for a in "gina-example-com-$(printf %s gina@example.com | shasum | cut -c1-6)" orphan-example-com; do
	mkdir -p "$H/.cca/agy/accounts/$a/gemini/antigravity-cli"
	echo '{"access_token": "ya29.agy-LEFTOVER-SECRET", "id_token_email": "gina@example.com"}' > "$H/.cca/agy/accounts/$a/gemini/antigravity-cli/antigravity-oauth-token"
	cp "$H/.cca/agy/accounts/$a/gemini/antigravity-cli/antigravity-oauth-token" "$H/.cca/agy/accounts/$a/gemini/jetski-standalone-oauth-token"   # 拷给 Antigravity App 的那一份
	for x in antigravity-cli/antigravity-oauth-token jetski-standalone-oauth-token; do   # 各自 unified 的那一份、记号和没写完的临时文件
		cp "$H/.cca/agy/accounts/$a/gemini/$x" "$H/.cca/agy/accounts/$a/gemini/$x-unified"; : > "$H/.cca/agy/accounts/$a/gemini/$x-unified-session"
		cp "$H/.cca/agy/accounts/$a/gemini/$x" "$H/.cca/agy/accounts/$a/gemini/$x-unified.tmp-123"
	done
done
# gina 也记一把备查的 key（cca-agy-ref-）：还原时和 Claude、Codex 的一起删掉
GAID="gina-example-com-$(printf %s gina@example.com | shasum | cut -c1-6)"
run CCA_TTY="$(ans AIzaSyGINAREFtest0123456789abcdWXYZ)" cca agy key gina >/dev/null 2>&1; refs_agy=$(ls "$T/keychain" | grep -c "^cca-agy-ref-$GAID$")
ag_pre=$(readlink "$H/.local/bin/aga" 2>/dev/null)
# 邮箱助手配置过：应用专用密码在钥匙串里
"$TESTBIN" edit "c=$H/.cca/config.json" 'c["mail"]={"user": "inbox@example.com"}'
mkdir -p "$T/keychain/cca-mail"; printf abcdefghijklmnop > "$T/keychain/cca-mail/inbox@example.com"
# 远程会话配对过一台机器（docs/dev/remote.md）：配对表在 ~/.cca/remote，密钥在钥匙串里。配对记在某个 Team 的服务器上（hub 是它的编号；
# 这台设备已经不在那个 Team 里：只在这台机器上取消，不联网）。RSO 是 3.6.0 以前在维护者的服务器上配的（没有 hub）：不算配对了，密钥也删掉
RSP=$(printf 'ab%.0s' $(seq 1 16)); RSO=$(printf 'ac%.0s' $(seq 1 16)); mkdir -p "$H/.cca/remote" "$T/keychain/cca-remote-$RSP" "$T/keychain/cca-remote-$RSO"; chmod 700 "$H/.cca/remote"
printf '%064d' 7 > "$T/keychain/cca-remote-$RSP/pair"; printf '%064d' 8 > "$T/keychain/cca-remote-$RSO/pair"
printf '{"v":1,"peers":{"%s":{"fp":"SHA256:%s","name":"dan-air","incoming":"control","shown":true,"at":1794000000,"hub":"%s"},"%s":{"fp":"SHA256:%s","name":"old-mini","incoming":"view","shown":false,"at":1793000000}}}\n' "$RSP" "$(printf 'A%.0s' $(seq 1 43))" "$(printf 'cd%.0s' $(seq 1 16))" "$RSO" "$(printf 'B%.0s' $(seq 1 43))" > "$H/.cca/remote/peers.json"
# 远程启动的后台进程装着（docs/dev/launch.md：用户的 LaunchAgent）：还原时卸掉
mkdir -p "$H/Library/LaunchAgents"; printf '<plist/>\n' > "$H/Library/LaunchAgents/local.cca.remote-launcher.plist"; la_n=$(wc -l < "$T/launchctl.log" 2>/dev/null || echo 0)
# 3.5.3 去掉了自己的同步服务器：以前加入过的设备上留下的，升级以后第一条走默认那一支的命令就删掉（hub_leftovers）
mkdir -p "$H/.cca/hub" "$H/.cca/presence" "$H/.cca/cost"; : > "$H/.cca/hub/hub.json"; : > "$H/.cca/hub-hosted.json"
: > "$H/.cca/cost/own.remote.json"; : > "$H/.cca/cost/own.sync.json"; : > "$H/.cca/presence/own.status.json"
run cca ls >/dev/null 2>&1
ok "升级上来、以前加入过自己的同步服务器：第一条命令就删掉它留下的（hub/、托管平台记着的、经它同步来的 own. 开头的）" '[ ! -e "$H/.cca/hub" ] && [ ! -e "$H/.cca/hub-hosted.json" ] && [ -z "$(ls "$H/.cca/cost" "$H/.cca/presence" | grep "^own\.")" ]'
: > "$H/.cca/hub-removed.json"; run cca ls >/dev/null 2>&1
ok "被自己的同步服务器移除过（只剩 hub-removed.json）：也删掉" '[ ! -e "$H/.cca/hub-removed.json" ]'
# 3.5.3 以前加入过自己的同步服务器、升级以后还没运行过别的命令（第一条命令就删掉它们：hub_leftovers）：加入信息（入伙口令、盐）、
# 这台设备在它上面的私钥、经它同步来的折合金额都不进备份
RHA=$(printf 'e7%.0s' $(seq 1 16)); RHS=$(printf '9d%.0s' $(seq 1 16))
mkdir -p "$H/.cca/hub" "$H/.cca/cost"; chmod 700 "$H/.cca/hub"; ssh-keygen -q -t ed25519 -N '' -C hub -f "$H/.cca/hub/id_ed25519"
printf '{"v":1,"url":"https://127.0.0.1:9","pins":["sha256//%s="],"admit":"%s","salt":"%s","name":"studio","joined_at":1794000000}\n' \
	"$(printf 'A%.0s' $(seq 1 43))" "$RHA" "$RHS" > "$H/.cca/hub/hub.json"
printf '{"acc":{"x":"HUB-REMOTE-SECRET"}}\n' > "$H/.cca/cost/own.remote.json"
# 经某个 Team 的服务器同步来的（那个 Team 的目录已经不在了，退出时删不到它：靠备份的排除清单）
printf '{"acc":{"x":"TEAM-REMOTE-SECRET"}}\n' > "$H/.cca/cost/team.$(printf 'ab%.0s' $(seq 1 16)).remote.json"
# 3.6.0 以前拉过维护者的映射、升级以后还没运行过别的命令（第一条走默认那一支的命令就删掉 ~/.cca/policy：policy_leftovers，所以放在
# 上面的 cca ls 之后）：参考节点里有节点密钥（连同拉取映射时留下的临时文件），不进备份；映射本身照样打包
mkdir -p "$H/.cca/policy/tmp.Ab12cd/repo"; echo '{}' > "$H/.cca/policy/policy.json"
NODEJ='{"version": 1, "group": "OpenAi", "proxies": [{"name": "US-Z", "type": "ss", "server": "192.0.2.99", "port": 8388, "cipher": "aes-128-gcm", "password": "node-LEFTOVER-SECRET"}]}'
for f in nodes.json nodes.json.4242 tmp.Ab12cd/repo/nodes.json; do printf '%s\n' "$NODEJ" > "$H/.cca/policy/$f"; done
# macOS 26 以下由 cca 在后台托管内核时，配置内置代理时问过后在用户的 crontab 里加了开机起内核的那一行（假的 crontab：$T/crontab）。
# 这次在 CCA_GUI_OS=15 下还原：要删掉它（以前只在 Linux 上删），别的行留着
printf '%s\n' '0 3 * * * echo user-job' "@reboot '$H/.local/bin/cca' _core-keep >/dev/null 2>&1 # cca-core" > "$T/crontab"
# 装着的是接着辅助程序的那一份（11b 的 mkver）：它解出来的辅助程序在缓存目录的 cca-helper 里，卸载时整个目录删掉（别的版本解出来的
# 也在里面）。run 不带 TMPDIR 时缓存目录是这个用户真的临时目录：这一次换成它下面单独的一个（TMPDIR 在 /var/folders 下时 cca 就用它；
# $T 是 /private/var/… 开头的，不认），不然删的是这台 Mac 上真的 cca、同时在跑的别的回归解出来的那些
hs=$(sed -n 's/^HELPER_SUMS="\([^"]*\)".*$/\1/p' "$H/.cca/bin/cca" 2>/dev/null | tr ' ' '\n' | sed -n "s/^$HOST_TARGET=//p")   # 这台机器的那一份的校验值（接着几种机器的都认）
un_cache="$(getconf DARWIN_USER_TEMP_DIR)cca-regress-cache.$$"
mkdir -p "$un_cache/cca-helper" "$un_cache/cca-py" "$T/dock/cca-dock"; chmod 700 "$un_cache/cca-helper"
: > "$un_cache/cca-helper/0000-another-version"; : > "$un_cache/cca-py/old.pyc"; : > "$T/dock/cca-dock/queued"
# 界面 App 留在 ~/Library 里的（上面 cca gui remove 那一条删过一次，这里再放上）
mkdir -p "$H/Library/Caches/local.cca.app/runs" "$H/Library/Saved Application State/local.cca.app.savedState" "$H/Library/HTTPStorages/local.cca.app" "$H/Library/Preferences"
: > "$H/Library/Caches/local.cca.app/core.log"; : > "$H/Library/Preferences/local.cca.app.plist"; : > "$H/Library/Preferences/com.example.other.plist"; : > "$T/defaults.log"
# shell 启动文件里 cca 加的那两行：~/.local/bin 里还有别的命令（keepme）时留着（去掉的各种情况在 tests/path_unhint.sh）
: > "$H/.local/bin/keepme"; printf 'export FOO=1\n\n# cca（Claude Code 多账号）\nexport PATH="$HOME/.local/bin:$PATH"\n' > "$H/.zshrc"; cp "$H/.zshrc" "$T/zshrc.before"
# Claude App 里的会话记下账号（cca cost hook on）：共享的 ~/.claude/settings.json 里 cca 加的 hook 卸载时去掉（cca 不在了它什么也不做）
run CCA_GRANT=cost_hook cca cost hook on >/dev/null 2>&1; cp "$H/.claude/settings.json" "$T/settings.un.before"
# 收起来的账号（Team 不再给的，登录留着）：它走的节点路由器上删掉以后可选节点里也没有了（nodes_gone），卸载时照样放回账号表、退出登录
un_old="old-example-com-$(printf %s old@example.com | shasum | cut -c1-6)"; mkdir -p "$H/.cca/accounts/$un_old/claude"
un_svc=$(run "$HELPER_BIN" keychain old@example.com); mkdir -p "$T/keychain/$un_svc"; echo cred-old > "$T/keychain/$un_svc/u"
"$TESTBIN" edit "c=$H/.cca/config.json" "c['parked']={'$un_old': {'key': 'old@example.com', 'node': 'US-Z', 'team': 'x'}}"
# 并行评审（docs/dev/review.md）的接收进程被强行结束时留下的：给评审的 agy 的数据目录（每次启动重写的设置，链着账号的登录）不进备份
mkdir -p "$H/.cca/review/0a1b2c3d.agy/antigravity-cli"; echo '{"permissions": {"deny": ["REVIEW-LEFTOVER"]}}' > "$H/.cca/review/0a1b2c3d.agy/antigravity-cli/settings.json"; echo '{}' > "$H/.cca/review/checked.json"
# 并行评审给 Antigravity 的会话放的全局插件（review-open 写的）和 agy 头一次加载它时自己在共享的 config.json 里记下的那一项：卸载时去掉，
# 用户自己的插件、别的设置留着
mkdir -p "$H/.gemini/config/plugins/cca-review" "$H/.gemini/config/plugins/theirs"; echo '{"name": "cca-review"}' > "$H/.gemini/config/plugins/cca-review/plugin.json"
printf '%s\n' '{"plugins": {"cca-review": {"enabled": true}, "theirs": {"enabled": false}}, "keep": 1}' > "$H/.gemini/config/config.json"
out=$(run TMPDIR="$un_cache" CCA_GUI_OS=15 CCA_TTY="$(ans uninstall)" cca uninstall 2>&1); rc=$?
ok "uninstall：确认清单里说了、去掉了并行评审给 Antigravity 放的插件和 agy 在 config.json 里记下的那一项，说了一句；用户自己的插件、别的设置留着" 'printf "%s" "$out" | grep -qF "去掉并行评审给 Antigravity 放的插件 cca-review" && printf "%s" "$out" | grep -qF "已去掉 Antigravity 里 cca 的并行评审插件" && [ ! -e "$H/.gemini/config/plugins/cca-review" ] && [ -d "$H/.gemini/config/plugins/theirs" ] && "$TESTBIN" check -f "d=$H/.gemini/config/config.json" "d == {\"plugins\": {\"theirs\": {\"enabled\": False}}, \"keep\": 1}"'
ok "restore：收起来的账号也退出登录、从钥匙串删掉登录凭证（它走的节点已经不在可选节点里也一样）" '[ -n "$un_svc" ] && [ ! -e "$T/keychain/$un_svc" ] && printf "%s" "$out" | grep -q "已退出账号 old@example.com"'
ok "restore：端口池、钩子、cron、文件、公钥全部清掉，覆写脚本逐字节一致" '[ $rc -eq 0 ] && [ "$(nl_)" = 0 ] && ! ls "$R"/sel/CCA-* >/dev/null 2>&1 && cmp -s pristine_overwrite.sh "$R/etc/openclash/custom/openclash_custom_overwrite.sh" && [ ! -e "$R/etc/cca" ] && ! grep -q cca "$R/etc/crontabs/root" && [ "$(cat "$R/etc/sysupgrade.conf")" = "/root/.ssh/" ] && ! grep -qF "$K" "$R/root/.ssh/authorized_keys"'
ok "restore：启动器和图形界面 App 全部删掉（确认清单里说了会删 App）" '[ -z "$(ls "$H/Applications" 2>/dev/null)" ] && printf "%s" "$out" | grep -q "还有图形界面 $GA"'
ok "restore：确认清单里说了、去掉了 cca cost hook 加在 ~/.claude/settings.json 里的 hook，说了一句" 'grep -qF "_session-start --desktop" "$T/settings.un.before" && ! grep -qF "_session-start --desktop" "$H/.claude/settings.json" && printf "%s" "$out" | grep -qF "去掉 cca cost hook 加的那条 hook" && printf "%s" "$out" | grep -qF "已去掉 ~/.claude/settings.json 里 cca 加的 hook"'
ok "uninstall：缓存目录里解出来的辅助程序（cca-helper 整个目录，别的版本的也在里面）、3.5.0 以前留下的字节码缓存、程序坞整理的排队记录都删掉" '[ -n "$hs" ] && [ ! -e "$un_cache/cca-helper" ] && [ ! -e "$un_cache/cca-py" ] && [ ! -e "$T/dock/cca-dock" ]'
ok "uninstall：界面 App 留在 ~/Library 里的缓存、窗口状态、设置也删掉（设置先 defaults delete），别的 App 的不动" '[ ! -e "$H/Library/Caches/local.cca.app" ] && [ ! -e "$H/Library/Saved Application State/local.cca.app.savedState" ] && [ ! -e "$H/Library/HTTPStorages/local.cca.app" ] && [ ! -e "$H/Library/Preferences/local.cca.app.plist" ] && [ -f "$H/Library/Preferences/com.example.other.plist" ] && grep -qx "delete local.cca.app" "$T/defaults.log"'
ok "uninstall：~/.local/bin 里还有别的命令时，shell 启动文件里 cca 加的那两行留着、说一声" 'cmp -s "$T/zshrc.before" "$H/.zshrc" && [ -f "$H/.local/bin/keepme" ] && printf "%s" "$out" | grep -q "/.zshrc 里把 ~/.local/bin 加进 PATH 的那两行留着"'
ok "restore：本机还原（cca、cxa、aga 都删掉，确认清单里说了），共享主目录内容保留" '[ ! -e "$H/.cca" ] && [ ! -L "$H/.local/bin/cca" ] && [ ! -L "$H/.local/bin/cxa" ] && [ "$ag_pre" = cca ] && [ ! -L "$H/.local/bin/aga" ] && printf "%s" "$out" | grep -q "删除 ~/.local/bin 里的 cca、cxa、aga，" && [ -f "$H/.claude/projects/-p1/memory/alice.md" ]'
ok "restore：第三方 API 账号的 key、官方账号记下备查的 key（Claude、Codex、Antigravity 各一把）都从钥匙串删掉；配置备份只有自己能读（账号表里可能写着 key）" '[ "$refs" = 2 ] && [ "$refs_agy" = 1 ] && [ -z "$(ls "$T/keychain" | grep -E "^cca-(codex-|agy-)?(api|ref)-")" ] && [ "$(stat -f %Lp "$(ls "$H"/cca-backup-*.tar.gz | head -n 1)")" = 600 ]'
ok "restore：macOS 26 以下（内核由 cca 在后台托管）也删掉 crontab 里开机起内核的那一行，别的行留着" '! grep -qF "# cca-core" "$T/crontab" && grep -qx "0 3 \* \* \* echo user-job" "$T/crontab"'
BK=$(ls "$H"/cca-backup-*.tar.gz | head -n 1)
ok "restore：先说明 Codex 账号的 git 工作树会一起删；退出 Codex 账号的登录；备份里没有登录凭证（含 Linux 上的 .credentials.json、密钥文件）和工作树" 'printf "%s" "$out" | grep -qE "git 工作树（worktrees）会一起删掉：(.*、)?dave@example.com" && grep -q "LOGOUT $DD/codex" codex.log && ! tar -tzf "$BK" | grep -qE "auth\.json|/worktrees|/id_ed25519$|\.credentials\.json|secrets" && ! tar -xzOf "$BK" 2>/dev/null | grep -qE "at-SECRET|LEFTOVER-SECRET" && tar -tzf "$BK" | grep -q "orphan-example-com/claude"'
ok "restore：3.6.0 以前留下、还没清掉的维护者参考节点的节点密钥（policy/nodes.json、拉取映射的临时文件）不进备份，映射本身在" '! tar -tzf "$BK" | grep -qE "policy/(nodes\.json|tmp\.)" && tar -tzf "$BK" | grep -q "policy/policy\.json"'
ok "restore：备份里没有折合金额的缓存、别的设备同步来的（cost/scan.json、session-usage.json、remote.json 这些），这台设备统计好的（cost/local.json）在" '! tar -tzf "$BK" | grep -qE "cost/(scan|session-usage|remote|worker)\.json|cost/(last|scanned)$" && tar -tzf "$BK" | grep -q "cost/local\.json"'
ok "restore：备份里没有给并行评审的 Antigravity 用的数据目录（review/<编号>.agy）" '! tar -tzf "$BK" | grep -q "review/0a1b2c3d" && tar -tzf "$BK" | grep -qx "\./review/checked\.json"'
ok "restore：以前的自己的同步服务器留下的加入信息、私钥、经它同步来的折合金额，经 Team 同步来的，都不进备份；清单里不提它" '! printf "%s" "$out" | grep -q "自己的同步服务器" && ! tar -tzf "$BK" | grep -qE "hub/hub\.json|hub/id_ed25519$|cost/own\.|cost/team\." && ! tar -xzOf "$BK" 2>/dev/null | grep -qE "$RHA|$RHS|HUB-REMOTE-SECRET|TEAM-REMOTE-SECRET"'
ok "restore：Codex 账号也一起还原：第三方 API 的 key、ChatGPT 启动器删掉，~/.codex 原来的登录和共享的内容不动" '[ -z "$(ls "$T/keychain" | grep "^cca-codex-api-")" ] && grep -q master "$X/auth.json" && [ -d "$X/skills/from-alice" ] && [ ! -e "$H/Applications/ChatGPT dave.app" ]'
ok "restore：Antigravity 账号也一起还原：退出登录；备份里有 agy.json、没有登录 token（unified 的、没写完的临时文件、拷给 Antigravity App 的也没有；账号表里没有的账号目录里的也不带）；~/.gemini 原来的登录和共享的会话不动" 'printf "%s" "$out" | grep -q "已退出账号 gina@example.com" && tar -tzf "$BK" | grep -qx "\./agy\.json" && tar -tzf "$BK" | grep -q "agy/accounts/orphan-example-com/gemini" && ! tar -tzf "$BK" | grep -q antigravity-oauth-token && ! tar -tzf "$BK" | grep -q jetski-standalone-oauth-token && grep -q master "$H/.gemini/antigravity-cli/antigravity-oauth-token" && [ -f "$H/.gemini/antigravity-cli/conversations/from-alice.pb" ]'
ok "restore：邮箱助手的应用专用密码也从钥匙串删掉（确认清单里说了）" '[ ! -e "$T/keychain/cca-mail" ] && printf "%s" "$out" | grep -q "邮箱助手：删掉钥匙串里 inbox@example.com 的应用专用密码"'
ok "restore：远程会话的配对也取消，配对的密钥从钥匙串删掉（确认清单里说了）；3.6.0 以前在维护者的服务器上配的（配对表里没有 hub）留下的密钥也删掉；远程启动的 LaunchAgent 卸掉（bootout、删掉配置；确认清单里也说了）" '[ ! -e "$T/keychain/cca-remote-$RSP" ] && [ ! -e "$T/keychain/cca-remote-$RSO" ] && printf "%s" "$out" | grep -q "远程会话：取消和别的机器的配对" && printf "%s" "$out" | grep -q "远程启动：停掉等配对的设备来起会话的后台进程，卸掉 LaunchAgent（local.cca.remote-launcher）" && [ ! -e "$H/Library/LaunchAgents/local.cca.remote-launcher.plist" ] && tail -n +$((la_n + 1)) "$T/launchctl.log" | grep -qx "LAUNCHCTL bootout gui/$(id -u)/local.cca.remote-launcher"'
ok "所有重载前都用 OpenClash 的 SAFE_PATHS 做了 -t 校验" 'grep -q "CORE SAFE_PATHS=/usr/share/openclash:/etc/ssl -t" router.log'
# --no-backup：不打包、直接删。上面已经卸载干净了：放一份只有空配置和空账号表的 ~/.cca，用仓库里的 cca 再卸载一次；
# ~/.local/bin 这回是空的（前面各节装进去的假命令、keepme 都拿走），启动文件里那两行跟着去掉
mkdir -p "$H/.cca" "$un_cache"; echo '{}' > "$H/.cca/config.json"; echo '{}' > "$H/.cca/accounts.json"; rm -rf "$H/.local/bin"; mkdir -p "$H/.local/bin"
un_bk0=$(ls "$H"/cca-backup-*.tar.gz 2>/dev/null | wc -l | tr -d ' ')
out=$(run TMPDIR="$un_cache" CCA_TTY="$(ans uninstall)" "$CCA" uninstall --no-backup 2>&1); rc=$?
ok "uninstall --no-backup：不留备份，照样删掉 ~/.cca；~/.local/bin 空了：目录删掉，启动文件里 cca 加的那两行（连同前面的空行）去掉" '[ $rc -eq 0 ] && [ ! -e "$H/.cca" ] && [ "$(ls "$H"/cca-backup-*.tar.gz 2>/dev/null | wc -l | tr -d " ")" = "$un_bk0" ] && printf "%s" "$out" | grep -q "没有留配置备份（--no-backup）" && [ ! -e "$H/.local/bin" ] && [ "$(cat "$H/.zshrc")" = "export FOO=1" ]'
[ -z "$un_cache" ] || rm -rf "$un_cache"
fi
if sect unit after - with suite; then
# 和上面各节互不相干的那些测试：suite 的各个模块、辅助程序和 tests/ 自己的单元测试和它们一起排着跑（cca-test regress），都跑完了才轮到
# 这一节，一样报一行结果；bash 写的那一份（tests/path_unhint.sh）在这里现跑
# 辅助程序内部的检查（从外面运行它查不到的那些：解析、规则、价格表、时段、客户端更新的每一步……）
# 都在 cargo test 里；下面 suite 的各个模块把辅助程序当黑盒跑（kit::harness 的 helper：CCA_HELPER），或者切出 cca 里的 bash 函数来测
if picked cargo; then
ok "辅助程序（cli/）自己的单元测试：cargo test" 'cargo_ok cargo-test'
# 代码照仓库根的 rustfmt.toml 排过（cli/ 和 tests/ 两个包都是；工具链是固定的，排出来哪台机器都一样）：没排过的改动一合进来，以后谁顺手 cargo fmt 就是一大片不相干的改动。
# 生成的数据表标着 #[rustfmt::skip]，不参与
ok "Rust 代码（cli/ 和 tests/）排过版：cargo fmt --all --check（没过就在 cli/ 里运行 cargo fmt --all）" 'cargo_ok cargo-fmt'
# tests/ 那个包自己的检查：支持库 kit 和小工具 cca-test 的单元测试（断言的求值器对着从 CPython 取来的对照数据、属性列表、假命令的角色……），
# 和底座的自测（suite 的 kit_selftest 模块：起进程不漏描述符和环境、伪终端和控制终端、运行器的超时、收尾、漏登记的用例）
ok "测试工具自己的单元测试（tests/ 的支持库 kit 和小工具 cca-test）：cargo test --profile kit -p cca-tests --lib --bins" 'cargo_ok cargo-test-kit'
fi
if picked macos-test; then ok "界面 App 的契约测试（手写的 Fixtures，和各部件的单元测试）：bash macos/test.sh" 'cargo_ok macos-test'; fi
mod kit_selftest "测试的底座自测（kit_selftest）：起的子进程只带写明的环境和文件描述符、新会话和控制终端、伪终端，运行器的时限、收尾、跳过、结果文件"
mod device_identity "设备标识：旧配置迁移、共享链接、客户端重置、改别名和并发初始化"
mod shared_state "共享资料：历史记忆配置跨账号可见，未知状态隔离，配置合并和冲突副本保留"
mod isolation_browser "浏览器隔离：不降级默认浏览器，预检和启动失败传递"
mod browser_data "账号浏览器的资料：本机的备份（不带缓存、不跟着链接走、留最近的 5 份，刚要恢复的那一份不清）、恢复（先自动备份现在的，换回来、标成正常退出）、中途被打断的换回去、Chrome 开着时什么都不做；换一台 Mac 的导出、导入（经假的无界面 Chrome 读写 Cookie：口令加密、文件里没有明文、只带登录状态 书签 Local Storage，另一台用自己的密钥写回去、读回来核对过才换上，编号跟着走），口令、文件、账号、工具不对时停下，_gui state 只读"
mod browser_plans "浏览器服务的档位、安装引导、配置的同步：各档（Free、Pro、Max、Ultra）给多少、终端里和界面里说的是同一档，激活码只给一个 Team 用，续费的天数往后加、升档当场换上、剩的天数留着，退了款的收回去，到期以后启用过的照常打得开，免费版什么都不填、按网络限量，以前的账本接着用，引导照顺序走，给账号定的配置跟着账号发到每台 Mac、已经在用自己那一份的不悄悄换，换名额要么换成要么不动"
mod browser_pay "在线付款（假的 Stripe，照官方文档核对每个请求）：付好了换上、天数和激活码的算在同一本账上，没人等着的后台补上，钱退回去了的收回来，账本没了照 Stripe 的重建；别的 Team 拿着编号认领不了，网络断在半路也只开一页；没有开通时什么都不卖；网关自己的网页不放脚本和 Cookie"
mod browser_account "每个账号的浏览器：免费版没有云端备份、付费的有，到期了的存不上、取得回来；指定机型和系统（只收真的有的组合，管理员改 Team 的、成员只改自己的，管理员这台没开着的当场换上，开着的、别的设备下次打开时换上）；关了自动更新内核的账号停在原来那一版、清理旧版本时给它留着，开着的窗口还用原来那一版"
mod browser_sync "账号浏览器的自动同步（真的授权网关、两台 Mac）：用完就存上去，另一台打开以前换上；两台同时用了的以建 Team 的设备为准，先后用的以后用的为准，没留下的先在本机备份；两台一起存也不丢；退出了登录的不换掉登录着的；开着的也隔一阵存一次；网关、那一份出什么事都不挡着打开；关了的不存也不换；云端单独留的一份只由建 Team 的设备存，别的设备（协管理员也是）只同步"
mod isolation_leaks "泄露检测：失败结果不误报通过，区分宿主探针与浏览器"
mod local_udp "本机 UDP 走节点：TUN 配置只把 UDP 交给节点，状态、选节点、要装到 root 那边的文件和摘要"
mod router_merge "多设备共用路由器：只有这台设备时账号表逐字节不变，合并时保留别的设备的槽位、共用账号不重复、本机端口写回并集槽位"
mod isolation_settings "配置隔离：完整 TOML、项目配置与启动参数检查"
mod isolation_credentials "凭证隔离：固定钥匙串目录，屏蔽继承凭证描述符"
mod isolation_network "网络隔离：节点回读、失败阻断、探针不继承代理覆盖"
mod isolation_runtime "运行记录：进程复用、代理漂移与目录链接检查"
mod isolation_apps "App 隔离：环境清理、启动锁、真实资料目录证据"
mod client_updates "客户端更新（bash 那一半，cmd_clients）：安装要一字不差的令牌、有效的计划和用户的同意；征求同意时说清楚终端工具怎么更新"
! picked cargo || ok "卸载时去掉 shell 启动文件里 cca 加的那两行（bash 的 path_unhint）：逐字节还原、权限不变；~/.local/bin 里还有别的命令、用户改过、文件是链接、写不了时不动" 'bash "$D/path_unhint.sh" "$CCA" > "$T/path-unhint.log" 2>&1'
mod presence "设备统计：服务端验签（和 ssh-keygen 交叉核对）、设备清单、状态，客户端（辅助程序）的上报、闲置判定、共享 API key、折合金额同步，经 curl 钉住证书公钥"
mod team "Team：辅助程序建 Team、接上服务器、邀请、加入、同步配置（验根密钥的签名、解开、序号往回走的不要）、授权、移除、退出，服务器的记录没了登记回去、换服务器；和照文档独立实现的那一份互相解得开、验得过"
mod hub_deploy "Team 的同步服务器的一键部署：安装脚本在假服务器上装好（systemd、Docker compose，拉不到镜像、起不来改用 systemd；一台服务器上几个 Team 各一个服务）、远程会话的中转和手机的网页端（证书助手要来了证书才说好了；80 端口被占、地址是内网的时候不开）、更新、卸载，没装完时 .env 换回原来的，别人的目录不碰，以前的自己的同步服务器只能卸载；cca team deploy 经 SSH 部署、接上、更新，连不上时说要放行的端口"
mod usage_view "cca usage 的表格（一个账号一行、不超过终端的宽度）、周结算提醒（use_first）、API key 的掩码、每周用量（usage_weeks）"
mod cost_view "折合金额：读会话记录（增量、去重、按账号身份认）、按周 / 按天的时段（夏令时、额度窗口）、App 要的视图、密文的格式"
mod mail_view "邮箱助手：对着假 Gmail（真的 TLS）跑 mail-setup / test / open / watch / forget——只读的 IMAP（经 SOCKS5、HTTP 代理）、登录出错、证书总是校验、代理出错再试、没有 All Mail、搜索滞后、断线重连；密码不进命令行"
mod remote_host "远程会话：会话宿主（客户端的环境、参数、退出码原样；启动它的终端没了会话照样运行）、接入端（回放、补上终端的模式、断开时还原、只看）、几个终端共用一个会话时的大小和查询；远程启动起的无头会话（没人接入时等多久、接入以后照常）"
mod remote_relay "远程会话经服务器中转：配对（服务器见不到配对码和密钥）、别的机器上的会话列表、接入（两头之间端到端加密：路上没有明文）、对方只能看 / 不让接入由宿主那头把关、取消配对；和照文档独立实现的另一头互通"
mod remote_launch "远程启动：手机照模板新建会话（经服务器中转到这台机器上的启动器，起在无头的会话宿主里：账号、文件夹、参数、开场白、窗口大小照模板和手机说的，环境只带该带的），启动器拒绝什么（模板改过了、没有这个模板、同一台手机接得太勤、请求缺项、大小和开场白不对、文件夹没了、账号删了、账号走别的服务器、参数后来过不了检查、会话已经太多、参数里已经有一句话还带开场白、只能看的手机、关掉了远程启动的手机、经会话的通道发来的），日志不记开场白，重启后接着用同一个编号，关掉以后启动器自己退出"
mod swarm "多账号协作：领队的 MCP 服务照用户圈定的账号开队员（无头的会话宿主里，各在自己的 worktree、分支里，参数只放行改文件、环境只带该带的）、往队员的会话里再说一句、等它停下（做完了、额度用完、在等确认，三种工具各自的路子）、读回复、看改动、替它提交；拒绝圈定以外的、没登录的、领队自己的、同一个账号第二个、超过上限的，冒充的领队和被改过的记录用不了；领队退出或被杀时队员都结束，worktree 和分支留着，清的时候有没提交的改动不删"
mod review "并行评审：cca reviewer 选由谁评审（说清楚启动时怎么打开、对话发给谁、不认得的不改、账号没了怎么说）；带了 --review 的会话启动前放好 mod、核对 Claude Code 加载得了它（同一版只核对一次，加载不了说一句、什么都不留下）、起接收进程；每轮把新的对话给评审的那个进程看（头一次带上以前的记录，正在看的时候又做完几轮的合在一起），意见交回会话；没成的说为什么、下一轮再试；在项目的副本里干活（每次评审前和项目对齐，动不到项目；Codex 的沙箱核对过限制住了，Antigravity 在空的文件夹里、用自己的一份设置，来问的只许打开几个写文档的网站上的网页）；模型、思考强度、快速模式；/reviewer 窗口里接着问它；谁评过谁的记录；换账号、关掉、/clear、闲着的、被结束的各自怎么办；只认头一个发来的进程，会话结束后一点都不留下"
mod team_relay "每个 Team 的会话走这个 Team 自己的服务器中转：配对记在哪台服务器上、经它只看得到走那台的会话（Team 给的账号走 Team 的服务器，这台设备自己的走加入的第一个 Team 的），数据不经别的服务器；没说在哪台上配对时在加入的第一个 Team 的服务器上配；Team 的服务器没开中转时说清楚"
mod acme "证书助手（给网页端要 Let's Encrypt 的 IP 证书）：对着照规范核对请求的假证书机构——短期证书那一种、nonce 不对自己再发、到时候续上而私钥不换、没成时说清楚不留半截"
# 浏览器里跑的那一份（server/web/core.js）和真的页面要 Node 22 以上、Chrome 才测得了：没有时那几个用例自己跳过（回归不要求装它们），别的照测
mod web_relay "远程会话的网页端（手机在浏览器里接入）：不在设备清单里的访客拿配对码配对、它只能发接入用的请求、WebSocket 进中转、页面的文件和内容安全策略、cca remote pair --web（终端里、App 的提问会话里）；有 Node 和 Chrome 时连同浏览器里跑的那一份、真的页面一起测"
mod push_gateway "推送网关（cca-core team-push）：对着照规范写的假推送服务（HTTP/2、HPACK，照苹果的文档核对每个请求）——ES256 的令牌、请求头、内容（只有密文和解不开时显示的两句）、推送服务回的各种结果怎么交回（410 让 Team 的服务器拿掉登记）、过期的令牌和没处理的流再试一次、一条连接接着用和换新的、流量控制、不收的请求和限流、起不来时说清楚"
mod testflight "TestFlight（cca-core testflight-*）：对着照苹果的 OpenAPI 规范写的假 App Store Connect（核对令牌、参数、请求体）——.env 里 API 密钥的几种写法和写错的、传上去以后等处理完 / 写「测试内容」/ 出口合规照最近答过的构建答（不一样时停下）/ 加进内部测试组、再跑一遍不重复做、处理没成和等不到、只读的 testflight-status、密钥不对和连不上；令牌、私钥不进 curl 的命令行和环境变量"
mod release "release.sh 的最后一段（推送、打 tag、建 Release；在临时的仓库里真的跑 release.sh，gh 和连 GitHub 的 git 是替身）：连不上、做成了却没等到回话、附件传了一半时自己再试，不建第二个 Release，附件齐了才公开；没做完时附件留着，--resume 接着发（目录不对的什么都不动）；main 上有别的提交、tag 被占了、已经公开了的停下；测试版、私有版（本地不留 tag）；从头到尾跑一遍、没发完再从头跑"
mod ios_helper "在 iPhone 上登录、脚本没走完时请 Gemini 接着做：能请谁、用哪个账号的设置；经 cca 另起的 Antigravity 只用得了手机的那几个工具，照看到的屏幕一步一步做完（三种工具的登录），登录网址、密码、信里的数字不给它看；没做成、做不下去、要人来、走太多步、到时间了、它自己退出了、用户按了停止各自怎么收场，都不留下东西"
mod ios_kit "iOS App 的协议核心（ios/CcaRemoteKit，命令行工具的 swiftc 编成 macOS 上的程序；没有 swiftc 时跳过）：和 tests/kit/spec.rs 对着核对配对码、配对、会话的说明、握手、记录、开场白、证书的公钥指纹、二维码的链接、签名；手机那一头（ios/tools/ccaguest）扫 cca remote pair --web 给的链接配对、钉住服务器的证书、列会话、经数据端口接入、敲键、只看、会话结束、取消配对；远程启动（启动器的说明、LAUNCH / LAUNCHED 的格式；照模板起一个会话、马上接进去）"
mod ios_view "在 iPhone 上登录时手机画面的本机网页（ios_viewer.html）：解码器坏了、画布空了（显卡进程重启）、重新连接以后画面自己回得来，浏览器解不了时照实说（网页的脚本在 Node 里对着假的浏览器跑，没有 Node 时跳过）；网页不从别处载入东西"
mod android_kit "Android 版（android/）在这台 Mac 上查得了的那一半：编译环境和依赖的版本钉死、依赖的校验和都在仓库里、没有签名的钥匙和真实的地址、App 的清单（不备份、换机不迁移、不走明文、权限和对外开放的界面照表）、启动器的图标和网页端是同一个字形；编、单元测试、模拟器里截图、和 iPhone 共用的端到端（kit::phone）在测试机上（android/box.sh test、e2e）"
mod risk "账号风控与多账号关联检测：三层风险评分、Noisy-OR 关联边与高危簇、跨工具域隔离与 API 豁免、CCA_RO=1 只读与低中风险静默；默认只查 Claude，ChatGPT、Gemini 打开了才查，启动前默认不查、不问，风险照样评分；30 天脱敏封号墓碑、删死号后烧毁出口硬阻断与一阶污染传染、死号仓库隔离期剥离续接参数；同仓切号冷却与仓库豁免、三工具跨号会话污染自动脱敏续接、结构化封禁识别零误报；Team 双通道端到端加密同步（256B beacon 与 /v1/ledger 轨迹和墓碑槽）及手机远程启动确认与管理；Claude 墓碑：已封号、在用、已移出或删除分三类，命令行、App、手机上的一样"
# suite 里平时跑的模块上面都得有一行：新加了模块（tests/suite.rs）却没在这里加一条的话，它跑了、没过也没人知道
! picked all || ok "suite 的每个模块上面都有一行（tests/suite.rs 里加了模块，这一节也要加一行 mod）" '[ -s "$UNITD/results.tsv" ] && [ "$(cut -f1 "$UNITD/results.tsv" | sort | tr "\n" " ")" = "$(printf "%s\n" $SUITE_SEEN | sort | tr "\n" " ")" ]'

fi
sect_end
