#!/bin/bash
# Android 版在测试机上编、测（docs/dev/android.md「环境」）：这台 Mac 上不装 JDK、Android SDK、Gradle，都在测试机的 Docker 里。
# 测试机经 ssh 连。地址、钥匙不进仓库（仓库是公开的）：放在环境变量里，或者主检出根目录的 .env（只认这两行，不当脚本执行）：
#   CCA_ANDROID_BOX=root@192.0.2.10        连哪台（要能用 docker）
#   CCA_ANDROID_SSH_KEY=~/.ssh/某把钥匙      可以不写：照 ssh 自己的配置
# 测试机上只动这几样：目录 /srv/cca-android，名字以 cca-android 开头的镜像、卷、容器（clean 全删掉）。
#
# 用法：bash android/box.sh 命令
#   test                  整套：build，再 shots
#   build [任务…]          同步源码、编；默认是两边的单元测试、guest、调试版的 APK
#                         （:kit:test :app:testDebugUnitTest :guest:installDist :app:assembleDebug）
#   shots [api37|api26…]   在模拟器里开 App：先让 App 把密钥库自己试一遍（不过就停），再截图（演示的数据，调试版的 TestDriver 摆好
#                         每一页；api37 浅色的每一页、深色的几页、终端（整页、全屏、只看）、系统画的图标，api26 浅色的几页和终端：
#                         这台的系统里没有能用的 WebView，是画不了终端的那一句说明），放进 android/build/shots/；
#                         最后在演示的会话列表里拖几下（排序时拖把手，api37 再试长按一行拖），App 说的先后不对就停
#   e2e                   端到端（tests/android_kit.rs，和 iPhone 共用 kit::phone）：这台 Mac 上照测试机的芯片交叉编好辅助程序、测试程序
#                         （musl），连同源码送过去；那头编 guest、调试版的 APK，开 api37 的模拟器，在和它共用网络的容器里跑 suite 的
#                         android_kit（in_the_emulator 开真的 App）。结果、日志、截图拿回 android/build/e2e/
#   gradle 参数…           同步源码，在容器里跑一次 gradle
#   deps                  重新生成依赖的校验和 gradle/verification-metadata.xml（换了依赖的版本以后），拿回仓库
#   image                 照 docker/Dockerfile 建镜像（名字跟着它的摘要变，有了就不建，以前的删掉）
#   status                测试机上属于这里的东西
#   clean                 删掉测试机上属于这里的所有东西（下次要重新建镜像、下载依赖）
set -euo pipefail

DIR=/srv/cca-android          # 测试机上的目录
EMU=cca-android-emu           # 模拟器的容器
GRADLE_VOL=cca-android-gradle # Gradle 的缓存：下载的依赖、编译的缓存
AVD_VOL=cca-android-avd       # 模拟器的设备（api37、api26）和调试版签名的钥匙（镜像里的 ANDROID_USER_HOME）
PKG=com.cca.remote
TASKS=(:kit:test :app:testDebugUnitTest :guest:installDist :app:assembleDebug) # build 默认编的、deps 照着记校验和的

say() { printf '%s\n' "$*" >&2; }
die() {
	say "box.sh：$*"
	exit 1
}
usage() { awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "${BASH_SOURCE[0]}" >&2; }

# ---- Mac 这一头 ----

conf() { # conf 名字：环境变量里的；没有就是主检出根目录 .env 里的那一行（只取值，不执行）
	local v=${!1:-} env
	if [ -z "$v" ]; then
		env=$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir 2>/dev/null || true)
		env=${env%/.git}/.env
		[ -f "$env" ] || env=$ROOT/.env
		[ ! -f "$env" ] || v=$(sed -n "s/^$1=//p" "$env" | tail -n 1)
	fi
	v=${v#\"}
	printf '%s' "${v%\"}"
}

ssh_setup() {
	local key
	BOX=$(conf CCA_ANDROID_BOX)
	[ -n "$BOX" ] || die "不知道测试机是哪台：设 CCA_ANDROID_BOX=用户@地址，或者写进主检出根目录的 .env（docs/dev/android.md「环境」）"
	SSHO=(-o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=30)
	key=$(conf CCA_ANDROID_SSH_KEY)
	case "$key" in "~/"*) key=$HOME/${key#"~/"} ;; esac
	[ -z "$key" ] || SSHO+=(-i "$key" -o IdentitiesOnly=yes)
}

on_box() { ssh "${SSHO[@]}" "$BOX" "$@"; }

box() { # box 命令 参数…：在测试机上跑这个脚本的那一半（先把这个脚本放上去）；stdin 原样交给那一半
	on_box "mkdir -p $DIR && cat > $DIR/box.sh.new && mv $DIR/box.sh.new $DIR/box.sh" <"${BASH_SOURCE[0]}"
	on_box "bash $DIR/box.sh --on-box $(printf '%q ' "$@")"
}

sources() { # sources [再加的…]：编要用的打成 tar 写到 stdout：android/（编出来的、本机的不要）和 cca（App 的版本号取它的 VERSION），
	# 再加上参数里的（相对仓库根的路径；-C 目录 名字：那个目录下的）
	local mac=()
	[ "$(uname)" != Darwin ] || mac=(--no-mac-metadata --no-xattrs)
	COPYFILE_DISABLE=1 tar -C "$ROOT" ${mac[@]+"${mac[@]}"} -cf - --exclude 'android/build' --exclude 'android/*/build' \
		--exclude 'android/.gradle' --exclude 'android/.kotlin' --exclude 'android/local.properties' --exclude '.DS_Store' android cca "$@"
}

musl() { # musl 目录：照测试机的芯片交叉编辅助程序、测试程序（和 tests/linux.sh 的 helper_build、kit_build 一样的编法），放进这个目录
	local t j ks
	t=$(on_box uname -m)
	case "$t" in
	x86_64 | amd64) t=x86_64-unknown-linux-musl ;;
	aarch64 | arm64) t=aarch64-unknown-linux-musl ;;
	*) die "测试机是 ${t}：辅助程序没有这种机器的" ;;
	esac
	say "编测试机用的辅助程序、测试程序（${t}）"
	(cd "$ROOT/cli" && . ./musl-env.sh && cargo build --release --locked --target "$t") >/dev/null 2>&1 ||
		die "辅助程序编不出来：cd cli && . ./musl-env.sh && cargo build --release --locked --target ${t}"
	# suite 的文件名带一串摘要：照 cargo 的 JSON 消息找编出来的是哪一个（同 tests/linux.sh）
	j=$(cd "$ROOT/cli" && . ./musl-env.sh && cargo build --profile kit -p cca-tests --locked --target "$t" --bins --tests --message-format=json 2>/dev/null) ||
		die "测试用的程序编不出来：cd cli && . ./musl-env.sh && cargo build --profile kit -p cca-tests --locked --target ${t} --bins --tests"
	ks=$(printf '%s\n' "$j" | sed -n 's/.*"kind":\["test"\][^}]*"name":"suite".*"executable":"\([^"]*\)".*/\1/p' | tail -n 1)
	[ -n "$ks" ] && [ -x "$ks" ] || die "找不到编出来的 suite"
	mkdir -p "$1"
	cp "$ROOT/cli/target/$t/release/cca-core" "$ROOT/cli/target/$t/kit/cca-test" "$1/"
	cp "$ks" "$1/suite"
}

pull() { # pull 测试机上 out/ 里的目录 本机的目录：整个拿回来（本机的先清空）
	rm -rf "$2"
	mkdir -p "$2"
	on_box "tar -C $DIR/out/$1 -cf - ." | tar -C "$2" -xf -
}

mac_main() {
	local cmd=${1:-} meta=$ROOT/android/gradle/verification-metadata.xml
	[ $# -eq 0 ] || shift
	case "$cmd" in
	test | build | shots | gradle | deps | image | e2e | status | clean) ;;
	*)
		usage
		exit 2
		;;
	esac
	ssh_setup
	case "$cmd" in
	build | gradle) sources | box "$cmd" "$@" ;;
	image) sources | box image ;;
	deps)
		sources | box deps
		on_box "cat $DIR/src/android/gradle/verification-metadata.xml" >"$meta.new"
		mv "$meta.new" "$meta"
		say "依赖的校验和写进了 android/gradle/verification-metadata.xml：看一眼 git diff，新加的是不是该加的"
		;;
	shots | test)
		[ "$cmd" = shots ] || sources | box build
		box shots "$@" </dev/null
		pull shots "$ROOT/android/build/shots"
		say "截图在 android/build/shots/：$(cd "$ROOT/android/build/shots" && ls | tr '\n' ' ')"
		;;
	e2e)
		# 端到端的测试还要读这几个（tests/android_kit.rs 的 same_logo、same_xterm）；交叉编好的程序放在 e2e-bin/（容器里是 /work/e2e-bin）
		local stage rc=0
		stage=$(mktemp -d "${TMPDIR:-/tmp}/cca-android-e2e.XXXXXX")
		trap "rm -rf '$stage'" EXIT # 函数返回以后 stage 就没了：设的时候展开
		musl "$stage/e2e-bin"
		sources server/web/logo.svg server/web/xterm.js server/web/xterm.css server/web/xterm-LICENSE.txt macos/tools/make-icon/main.swift \
			-C "$stage" e2e-bin | box e2e || rc=$?
		pull e2e "$ROOT/android/build/e2e" || rc=1
		[ "$rc" -eq 0 ] || exit 1
		;;
	status | clean) box "$cmd" </dev/null ;;
	esac
}

# ---- 测试机这一头（box.sh --on-box 命令 …：Mac 那头经 ssh 调） ----

IN=$DIR/in   # 这次送来的源码（每次重新解开）
SRC=$DIR/src # 编的地方：照 in 同步，编出来的（build/、.gradle/、.kotlin/）留着，下次接着用
OUT=$DIR/out # 要拿回 Mac 的
LOGS=$DIR/logs
APK=$SRC/android/app/build/outputs/apk/debug/app-debug.apk

unpack() { # stdin 是 Mac 送来的 tar：解到 in/，再同步到 src/
	rm -rf "$IN"
	mkdir -p "$IN" "$SRC"
	tar -C "$IN" --no-same-owner -xf -
	cat >/dev/null # tar 读到结尾的标记就停：后面补齐的字节也读掉
	rsync -a --delete --exclude=/android/build/ --exclude='/android/*/build/' --exclude=/android/.gradle/ \
		--exclude=/android/.kotlin/ "$IN/" "$SRC/"
}

image() { # 照 src 里的 Dockerfile 定镜像的名字（SHA-256 的前 12 位），没有就建；以前的 cca-android:* 删掉
	local f=$SRC/android/docker/Dockerfile log old
	IMAGE=cca-android:$(sha256sum "$f" | cut -c1-12)
	log=$LOGS/image-${IMAGE#*:}.log
	if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
		say "建镜像 ${IMAGE}（头一次要下载 SDK、模拟器的系统镜像，十分钟上下；日志在测试机的 ${log}）"
		docker build --progress=plain -t "$IMAGE" "${f%/*}" >"$log" 2>&1 </dev/null || {
			tail -n 30 "$log" >&2
			die "镜像没建成"
		}
	fi
	for old in $(docker images --format '{{.Repository}}:{{.Tag}}' --filter 'reference=cca-android:*'); do
		[ "$old" = "$IMAGE" ] || docker rmi "$old" >/dev/null 2>&1 || true
	done
}

volumes() {
	local v
	for v in "$GRADLE_VOL" "$AVD_VOL"; do
		docker volume inspect "$v" >/dev/null 2>&1 || docker volume create "$v" >/dev/null
	done
}

cpus() { # 临时容器最多用几个核
	local n
	n=$(nproc)
	[ "$n" -le 32 ] || n=32
	printf '%s' "$n"
}

run_gradle() { # run_gradle 参数…：在一个临时容器里跑 gradle（工程是 src/android，缓存在卷里）
	docker run --rm --cpus "$(cpus)" --memory 32g -v "$GRADLE_VOL":/cache/gradle -v "$AVD_VOL":/cache/android \
		-v "$SRC":/work -w /work/android "$IMAGE" gradle --no-daemon --console=plain "$@" </dev/null
}

tests_seen() { # 单元测试的结果（一个类一个 XML；:kit 的在 test/，:app 的在 testDebugUnitTest/）加起来
	local f n=0 bad=0 skip=0 t s fl e
	for f in "$SRC"/android/*/build/test-results/*/*.xml; do
		[ -f "$f" ] || continue
		read -r t s fl e <<<"$(sed -n 's/.*<testsuite [^>]*tests="\([0-9]*\)" skipped="\([0-9]*\)" failures="\([0-9]*\)" errors="\([0-9]*\)".*/\1 \2 \3 \4/p' "$f" | head -n 1)"
		n=$((n + ${t:-0}))
		skip=$((skip + ${s:-0}))
		bad=$((bad + ${fl:-0} + ${e:-0}))
	done
	printf '%s 个，没过 %s 个，跳过 %s 个' "$n" "$bad" "$skip"
}

build() { # build [任务…]
	local log=$LOGS/build.log rc=0 t tested=
	[ $# -gt 0 ] || set -- "${TASKS[@]}"
	# 这次跑了单元测试才说几个过了（测试的结果是上一次留下的那些 XML：没跑的话说的是以前的）
	for t in "$@"; do
		case $t in *:test | *UnitTest) tested=1 ;; esac
	done
	run_gradle "$@" >"$log" 2>&1 || rc=$?
	if [ "$rc" -ne 0 ]; then
		grep -E '^e: ' "$log" | head -n 20 >&2 || true
		tail -n 30 "$log" >&2
		die "没编过（整份日志在测试机的 ${log}）"
	fi
	if [ -n "$tested" ]; then
		say "编好了：${*}；单元测试 $(tests_seen)"
	else
		say "编好了：${*}"
	fi
}

deps() { # 重新生成依赖的校验和：删掉旧的，真的编一遍（不用配置缓存、编译缓存：每样都真的解析一遍），记下用到的每个文件
	local log=$LOGS/deps.log meta=$SRC/android/gradle/verification-metadata.xml
	rm -f "$meta"
	run_gradle --write-verification-metadata sha256 --no-configuration-cache --no-build-cache --rerun-tasks \
		"${TASKS[@]}" >"$log" 2>&1 || {
		tail -n 30 "$log" >&2
		die "没生成出来（日志在测试机的 ${log}）"
	}
	say "生成了 gradle/verification-metadata.xml：$(grep -c '<component ' "$meta") 个组件"
}

emu() { timeout 120 docker exec "$EMU" adb "$@" </dev/null; } # emu adb 的参数…：对模拟器
emu_running() { [ "$(docker inspect -f '{{.State.Running}}' "$EMU" 2>/dev/null)" = true ]; }

emu_down() { # 关掉模拟器（adb emu kill 让它好好关：硬删容器会在设备目录里留下锁，下次开不起来），删掉容器
	local i
	if emu_running; then
		timeout 30 docker exec "$EMU" adb emu kill >/dev/null 2>&1 || true
		for ((i = 0; i < 15; i++)); do
			emu_running || break
			sleep 1
		done
	fi
	docker rm -f "$EMU" >/dev/null 2>&1 || true
}

avd() { # avd 名字：卷里没有这台设备就建，清掉上次留下的锁（api37：Android 17、Pixel 7 的屏幕；api26：Android 8.0，最低支持的那一版）
	local img dev
	case "$1" in
	api37) img='system-images;android-37.0;default;x86_64' dev=pixel_7 ;;
	api26) img='system-images;android-26;default;x86_64' dev=pixel ;;
	*) die "不认识的设备 ${1}（api37、api26）" ;;
	esac
	docker run --rm -v "$AVD_VOL":/cache/android "$IMAGE" sh -c \
		"[ -f /cache/android/avd/$1.ini ] || { echo no | avdmanager create avd -n $1 -k '$img' -d $dev >/dev/null; }; rm -f /cache/android/avd/$1.avd/*.lock" </dev/null
}

emu_up() { # emu_up 设备：开模拟器（-read-only：每次都是刚装好的样子），等它开好
	local i b
	emu_down
	avd "$1"
	docker run -d --name "$EMU" --device /dev/kvm --cpus 8 --memory 8g -v "$AVD_VOL":/cache/android -v "$DIR":"$DIR":ro "$IMAGE" \
		emulator -avd "$1" -read-only -no-window -no-audio -no-boot-anim -gpu swiftshader_indirect -no-snapshot \
		-no-metrics -crash-report-mode never -memory 3072 -cores 4 >/dev/null </dev/null
	for ((i = 0; i < 90; i++)); do
		emu_running || {
			docker logs --tail 8 "$EMU" >&2 2>&1 || true
			die "模拟器（${1}）没开起来"
		}
		b=$(timeout 10 docker exec "$EMU" adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r' || true)
		[ "$b" != 1 ] || return 0
		sleep 2
	done
	die "模拟器（${1}）三分钟还没开好"
}

quiet() { # 截图前：关掉动画；状态栏换成演示模式（9:41、信号电量都满、没有通知），每次截的一样
	emu shell 'settings put global window_animation_scale 0; settings put global transition_animation_scale 0; settings put global animator_duration_scale 0; settings put global sysui_demo_allowed 1; for c in "enter" "clock -e hhmm 0941" "battery -e level 100 -e plugged false" "network -e wifi show -e level 4 -e mobile show -e datatype none" "notifications -e visible false"; do am broadcast -a com.android.systemui.demo -e command $c >/dev/null; done' >/dev/null
}

shot() { emu exec-out screencap -p >"$OUT/shots/$1.png"; } # shot 名字：截一张，存成 out/shots/名字.png

RUN=0 # app 每开一次加一：App 先说 run 这个数，said 从那一句往后认（不靠清掉 logcat：logcat -c 时不时清不掉）

app() { # app [am start 的参数…]：从头开 App（先停掉），可以带调试版 TestDriver 认的参数（app/src/debug/kotlin/com/cca/remote/
	# TestDriver.kt：--ez demo true 进演示模式，--es screen 哪一页……；参数里别有空格），等它画好
	RUN=$((RUN + 1))
	emu shell am force-stop "$PKG" >/dev/null
	emu shell am start -W -n "$PKG/.MainActivity" --es run "$RUN" "$@" >/dev/null
	sleep 2
}

again() { # again [am start 的参数…]：不停掉 App 再开一次（singleTask：交给开着的那一个），App 里的状态（演示模式、排过的先后）还在
	RUN=$((RUN + 1))
	emu shell am start -W -n "$PKG/.MainActivity" --es run "$RUN" "$@" >/dev/null
	sleep 1
}

said() { # said 开头 秒：等这一次开的 App 在 logcat 里说以它开头的一句（TestDriver 的标签 cca-test），说了就打出那一句；没等到回 1
	local i line
	for ((i = 0; i < $2 * 2; i++)); do
		line=$(emu logcat -d -v raw -s cca-test:I | tr -d '\r' | awk -v m="run $RUN" '$0 == m { on = 1; next } on' | grep -m 1 "^$1" || true)
		if [ -n "$line" ]; then
			printf '%s\n' "$line"
			return 0
		fi
		sleep 0.5
	done
	return 1
}

store_check() { # store_check 设备：Android 的密钥库、封好的密钥文件在这台上自己试一遍（TestDriver 的 storeTest），没过就停
	local r
	app --es selftest store
	r=$(said 'selftest ' 30) || die "${1}：App 没说密钥库试得怎么样"
	[ "$r" = "selftest store ok" ] || die "${1}：密钥库没试过（${r}）"
	say "${1}：密钥库试过了"
}

rows() { # 会话列表里各行的位置（uiautomator 看到的 testTag session，从上到下），一行一个「左 上 右 下」
	emu shell uiautomator dump /data/local/tmp/ui.xml >/dev/null
	emu shell cat /data/local/tmp/ui.xml | tr -d '\r' | tr '>' '\n' | grep 'resource-id="session"' |
		sed -E 's/.*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\1 \2 \3 \4/'
}

drag_rows() { # drag_rows 设备 dpi 方式 第几行 挪几格：拖演示的第一台电脑的一行，放在相邻那一行的中间
	# 方式 handle：排序时拖右边的把手（一行最右边 44dp 宽、右边留 4dp）；press：不在排序时长按这一行拖（input motionevent 要 Android 11 起）
	local all a b x1 y1 x2 y2 x y yy
	all=$(rows) || die "${1}：uiautomator 里找不到会话那几行"
	a=$(printf '%s\n' "$all" | sed -n "$(($4 + 1))p")
	b=$(printf '%s\n' "$all" | sed -n "$(($4 + $5 + 1))p")
	[ -n "$a" ] && [ -n "$b" ] || die "${1}：会话那几行不够（${all}）"
	read -r x1 y1 x2 y2 <<<"$a"
	y=$(((y1 + y2) / 2))
	read -r _ y1 _ y2 <<<"$b"
	yy=$(((y1 + y2) / 2))
	if [ "$3" = handle ]; then
		x=$((x2 - 26 * $2 / 160))
		emu shell input swipe "$x" "$y" "$x" "$yy" 600
	else
		x=$(((x1 + x2) / 2))
		emu shell input motionevent DOWN "$x" "$y"
		sleep 1
		emu shell input motionevent MOVE "$x" $(((y + yy) / 2))
		emu shell input motionevent MOVE "$x" "$yy"
		emu shell input motionevent UP "$x" "$yy"
	fi
	sleep 1
}

expect_order() { # expect_order 设备 先后：App 说的（第一台电脑的会话现在的先后）不对就停
	local o
	again --ez order true
	o=$(said 'order ' 10) || die "${1}：App 没说会话的先后"
	[ "$o" = "order $2" ] || die "${1}：拖完的先后不对：${o#order }（应该是 ${2}）"
}

drag_check() { # drag_check 设备：演示的会话拖动调整先后，App 说出拖完的先后（TestDriver 的 --ez order true），不对就停
	local d=$1 o dpi s0 s1 s2
	app --ez demo true --es screen sorting --ez order true
	o=$(said 'order ' 20) || die "${d}：App 没说会话的先后"
	o=${o#order }
	IFS=, read -r s0 s1 s2 _ <<<"$o"
	[ -n "$s2" ] && [ "$o" = "$s0,$s1,$s2" ] || die "${d}：演示的第一台电脑应该正好三个会话（${o}）"
	dpi=$(emu shell wm density | tr -d '\r' | awk '{ v = $NF } END { print v }')
	# 排序时拖把手，连着三次（审查时找到过：列表重组以后，手势还读写组里旧的那一份状态）：第一个往下一格，第三个往上一格，再把第三个往上一格
	drag_rows "$d" "$dpi" handle 0 1
	expect_order "$d" "$s1,$s0,$s2"
	drag_rows "$d" "$dpi" handle 2 -1
	expect_order "$d" "$s1,$s2,$s0"
	drag_rows "$d" "$dpi" handle 2 -1
	expect_order "$d" "$s1,$s0,$s2"
	if [ "$d" = api37 ]; then
		# 不点「排序」，长按一行拖（和 iPhone 一样）：第二个拖回最上面
		again --es screen sessions
		drag_rows "$d" "$dpi" press 1 -1
		expect_order "$d" "$s0,$s1,$s2"
	fi
	say "${d}：拖动调整先后试过了"
}

shots_on() { # shots_on 设备：开这台模拟器、装上 APK、试密钥库、截这台要的几张（演示的数据），关掉
	local d=$1
	emu_up "$d"
	emu install -r "$APK" >/dev/null
	# 扫码那一页直接是取景框，不先弹系统问相机权限的那一句
	emu shell pm grant "$PKG" android.permission.CAMERA
	quiet
	store_check "$d"
	app
	shot "$d-welcome"
	app --ez demo true
	shot "$d-sessions"
	app --ez demo true --es screen settings
	shot "$d-settings"
	app --es screen pair-confirm
	shot "$d-pair-confirm"
	# 终端那一页（演示的会话，等演示的输出放完）。api26 是画不了终端的那一句说明：AOSP 的系统镜像带的 WebView（58）没登记成能用的
	# （dumpsys webviewupdate：Current WebView package is null），真的 Android 8 手机经应用商店更新
	app --ez demo true --es screen terminal
	said 'terminal ready' 30 >/dev/null || die "${d}：终端那一页没摆好"
	shot "$d-terminal"
	if [ "$d" = api37 ]; then
		app --ez demo true --es screen terminal-full
		said 'terminal ready' 30 >/dev/null || die "${d}：全屏的终端没摆好"
		shot "$d-terminal-full"
		app --ez demo true --es screen terminal-view
		said 'terminal ready' 30 >/dev/null || die "${d}：只看的终端没摆好"
		shot "$d-terminal-view"
		app --ez demo true --es screen sorting
		shot "$d-sorting"
		app --es screen pair
		shot "$d-pair"
		app --ez demo true --es screen pair-done
		shot "$d-pair-done"
		app --es screen pair-failed
		shot "$d-pair-failed"
		app --es screen licenses
		shot "$d-licenses"
		# 深色（Android 10 起系统才有深色模式）
		emu shell cmd uimode night yes >/dev/null
		app
		shot "$d-dark-welcome"
		app --ez demo true
		shot "$d-dark-sessions"
		app --ez demo true --es screen settings
		shot "$d-dark-settings"
		emu shell cmd uimode night no >/dev/null
		# 系统画的启动器图标（照系统的形状裁过）：设置里这个 App 的「应用信息」页（桌面上滑出全部应用靠手势，截不稳）
		emu shell am start -W -a android.settings.APPLICATION_DETAILS_SETTINGS -d "package:$PKG" >/dev/null
		sleep 2
		shot "$d-icon"
	fi
	drag_check "$d"
	emu_down
}

shots() { # shots [设备…]
	local d
	[ -f "$APK" ] || die "还没编过调试版的 APK：先 bash android/box.sh build"
	[ $# -gt 0 ] || set -- api37 api26
	rm -rf "$OUT/shots"
	mkdir -p "$OUT/shots"
	trap emu_down EXIT
	for d in "$@"; do shots_on "$d"; done
	say "截好了：$(cd "$OUT/shots" && ls | tr '\n' ' ')"
}

e2e() { # 端到端（tests/android_kit.rs）：编 guest、调试版的 APK，开 api37 的模拟器，在临时容器里跑 suite 的 android_kit（真的 cca 用
	# 送来的辅助程序）。容器和模拟器的容器共用网络：adb 连得上模拟器，App 经 adb reverse 连 suite 在 127.0.0.1 上起的服务器。结果放进 out/e2e/
	local log=$OUT/e2e/out.log rc=0
	build :guest:installDist :app:assembleDebug
	trap emu_down EXIT
	emu_up api37
	# 和截图时一样关掉动画、状态栏用演示模式：in_the_emulator 刚开 App 就查到了，不关的话截到的是打开时的过渡（整页发白）
	quiet
	docker run --rm --network container:"$EMU" --cpus "$(cpus)" --memory 16g -v "$SRC":/work -v "$OUT/e2e":/out -w /work \
		-e CCA_HELPER=/work/e2e-bin/cca-core -e CCA_TEST_BIN=/work/e2e-bin/cca-test -e CCA_REPO=/work \
		-e CCA_ANDROID_GUEST=/work/android/guest/build/install/ccaguest/bin/ccaguest \
		-e CCA_ANDROID_APK=/work/android/app/build/outputs/apk/debug/app-debug.apk -e CCA_ANDROID_SHOTS=/out/shots \
		"$IMAGE" /work/e2e-bin/suite --setsid --module android_kit --results /out/results.tsv --logs /out/logs >"$log" 2>&1 </dev/null || rc=$?
	emu_down
	if [ "$rc" -ne 0 ]; then
		tail -n 40 "$log" >&2
		die "端到端没过（结果、日志拿回到 android/build/e2e/）"
	fi
	grep '^模块 ' "$log" >&2 || tail -n 5 "$log" >&2
}

status() {
	local root v
	docker images --format '镜像 {{.Repository}}:{{.Tag}}  {{.Size}}' --filter 'reference=cca-android:*'
	root=$(docker info --format '{{.DockerRootDir}}')
	for v in "$GRADLE_VOL" "$AVD_VOL"; do
		docker volume inspect "$v" >/dev/null 2>&1 || continue
		printf '卷 %s  %s\n' "$v" "$(du -sh "$root/volumes/$v/_data" 2>/dev/null | cut -f1)"
	done
	docker ps -a --format '容器 {{.Names}}  {{.Status}}' --filter 'name=^cca-android'
	[ ! -d "$DIR" ] || printf '目录 %s  %s\n' "$DIR" "$(du -sh "$DIR" | cut -f1)"
}

clean() { # 删掉测试机上属于这里的所有东西
	local x
	for x in $(docker ps -a --format '{{.Names}}' --filter 'name=^cca-android'); do docker rm -f "$x" >/dev/null; done
	for x in $(docker images --format '{{.Repository}}:{{.Tag}}' --filter 'reference=cca-android:*'); do docker rmi "$x" >/dev/null; done
	for x in "$GRADLE_VOL" "$AVD_VOL"; do docker volume rm "$x" >/dev/null 2>&1 || true; done
	rm -rf "$DIR"
	say "测试机上属于这里的都删掉了"
}

box_main() {
	local cmd=$1
	shift
	mkdir -p "$DIR" "$OUT" "$LOGS"
	exec 9>"$DIR/.lock"
	flock -w 900 9 || die "别的 box.sh 一刻钟还没用完测试机（${DIR}/.lock）"
	case "$cmd" in
	build | gradle | deps | image | e2e)
		[ "$cmd" != e2e ] || { rm -rf "$OUT/e2e" && mkdir -p "$OUT/e2e"; } # 后面哪一步没成，拿回去的都是空的，不是上一次的
		unpack
		volumes
		image
		case "$cmd" in
		build) build "$@" ;;
		gradle) run_gradle "$@" ;;
		deps) deps ;;
		image) say "镜像：${IMAGE}" ;;
		e2e) e2e ;;
		esac
		;;
	shots)
		volumes
		image
		shots "$@"
		;;
	status) status ;;
	clean) clean ;;
	*) die "不认识的命令 ${cmd}" ;;
	esac
}

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
if [ "${1:-}" = --on-box ]; then
	shift
	box_main "$@"
else
	mac_main "$@"
fi
