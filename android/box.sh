#!/bin/bash
# Android 版在测试机上编、测（docs/dev/android.md「环境」）：这台 Mac 上不装 JDK、Android SDK、Gradle，都在测试机的 Docker 里。
# 测试机经 ssh 连。地址、钥匙不进仓库（仓库是公开的）：放在环境变量里，或者主检出根目录的 .env（只认这两行，不当脚本执行）：
#   CCA_ANDROID_BOX=root@192.0.2.10        连哪台（要能用 docker）
#   CCA_ANDROID_SSH_KEY=~/.ssh/某把钥匙      可以不写：照 ssh 自己的配置
# 测试机上只动这几样：目录 /srv/cca-android，名字以 cca-android 开头的镜像、卷、容器（clean 全删掉）。
#
# 用法：bash android/box.sh 命令
#   test                  整套：build，再 shots。测试机那头一次做完，锁从头拿到尾：从同步、编到截图、把截图传回来，中间别的检出进不来
#   build [任务…]          同步源码、编；默认是两边的单元测试、guest、调试版的 APK
#                         （:kit:test :app:testDebugUnitTest :guest:installDist :app:assembleDebug）
#   shots [api37|api26|tablet…]
#                         在模拟器里开 App：先让 App 把密钥库自己试一遍（不过就停），再截图（演示的数据，调试版的 TestDriver 摆好
#                         每一页；api37 浅色的每一页、深色的几页、系统字号 2 倍的几张、终端（整页、全屏、只看）、照小组件的尺寸画的小组件、系统画的图标，
#                         api26 浅色的几页（小组件是 Android 12 以前的画法）和终端（整页、全屏：没有挖孔，全屏的两个小按钮在细的那一条里；
#                         这台的系统里没有能用的 WebView，是画不了终端的那一句说明），放进 android/build/shots/；
#                         最后在演示的会话列表里拖几下（排序时拖把手；api37 再拖协作的那一块、试长按一行拖），App 说的先后不对就停；api37 开着动画
#                         进出一次全屏（motion_check：终端只改一次大小）。
#                         tablet（Pixel Tablet 的屏幕、Android 17；先等任务栏换成在 App 里的样子：taskbar_settled）：横着竖着的分栏（会话列表和几格终端、全屏）、总览，再按一遍快捷键
#                         （Ctrl+Alt 加一个键），App 说的不对就停；开着动画进出一次全屏，每一格的终端只改一次大小。
#                         不同步源码、不编：测试机上的调试版 APK 要是照这份检出现在的源码编的（build 编出它时记着），别的检出编过、
#                         这份改了还没编，都停下，说先 build。box.sh 自己不算：只改截图的步骤不用重编
#   e2e                   端到端（tests/android_kit.rs，和 iPhone 共用 kit::phone）：这台 Mac 上照测试机的芯片交叉编好辅助程序、测试程序
#                         （musl），连同源码送过去；那头编 guest、调试版的 APK，开 api37 的模拟器，在和它共用网络的容器里跑 suite 的
#                         android_kit（in_the_emulator 开真的 App）。结果、日志、截图在同一次连接里传回 android/build/e2e/（没过的也传）
#   release [--check]     发布用的安装包（docs/dev/android.md「签名和发布」；release.sh 在后台跑它）：编、单元测试、发布版的 APK，
#                         用这台 Mac 上的签名钥匙签（经 ssh 的 stdin 送进不联网的临时容器的内存盘，不落测试机的盘），再验签名
#                         （v2、v3，证书对着 CERT_SHA256）、对齐、包名、版本号、不是调试版，在刚开的 api37 里装上开一次（欢迎页、
#                         经链接打开的配对那一句，截图）。测试机那头一次做完，锁从头拿到尾：编完到签，中间别的检出进不来；签好的在同一次
#                         连接里传回 android/build/release/cca-android.apk。--check：只查钥匙、测试机连不连得上（release.sh 开头查）
#   gradle 参数…           同步源码，在容器里跑一次 gradle
#   deps                  重新生成依赖的校验和 gradle/verification-metadata.xml（换了依赖的版本以后），在同一次连接里传回仓库
#   image                 照 docker/Dockerfile 建镜像（名字跟着它的摘要变，有了就不建，以前的删掉）
#   status                测试机上属于这里的东西
#   clean                 删掉测试机上属于这里的所有东西（下次要重新建镜像、下载依赖）
set -euo pipefail

DIR=/srv/cca-android          # 测试机上的目录
UP=$DIR/up                    # 里面是 Mac 那头不拿锁就送上来的：各份检出自己的脚本（box-摘要.sh）、release 的源码（src-…）
EMU=cca-android-emu           # 模拟器的容器
GRADLE_VOL=cca-android-gradle # Gradle 的缓存：下载的依赖、编译的缓存
AVD_VOL=cca-android-avd       # 模拟器的设备（api37、api26、tablet）和调试版签名的钥匙（镜像里的 ANDROID_USER_HOME）
PKG=com.cca.remote
# 别的 box.sh 正在用测试机时最多等几秒。要比用得最久的一次长得多：test 从编到截图一直拿着，二十五分钟上下（整套 shots 现在十八分钟上下，
# 截图越加越多），e2e 十一分钟；以前等一刻钟，排在一次 shots 后面的还没等到就停了。一个钟头：排在两个后面也等得到
LOCK_WAIT=3600
EMU_WAIT=120 # 开一次模拟器最多等几秒（平时 api37 二十几秒、api26 十来秒就开好了）
TASKS=(:kit:test :app:testDebugUnitTest :guest:installDist :app:assembleDebug) # build 默认编的、deps 照着记校验和的
# 发布用的签名证书的 SHA-256（DER 的；apksigner verify --print-certs 打的就是它）：这台 Mac 上的钥匙、签好的安装包都对着它查
# （docs/dev/android.md「签名和发布」）。换钥匙的话装过的手机要先卸载才装得上新的：别换
CERT_SHA256=dde4470b93913a3c2c79ddbe949e251d56a44adb0a4c6d1c4d66959f391461d9
# 签好的安装包要的权限（并进依赖的清单以后的：装的时候、系统设置里用户看得到的就是这些），按字节排好、空格隔开：正好是 tests/android_kit.rs 的
# PERMISSIONS 加上 LIBRARY_PERMISSIONS（released 查；表里写着为什么）。依赖换了版本多要了一样，release 就停下
APK_PERMISSIONS="android.permission.ACCESS_LOCAL_NETWORK android.permission.ACCESS_NETWORK_STATE android.permission.CAMERA android.permission.FOREGROUND_SERVICE android.permission.FOREGROUND_SERVICE_REMOTE_MESSAGING android.permission.INTERNET android.permission.POST_NOTIFICATIONS android.permission.RECEIVE_BOOT_COMPLETED android.permission.REQUEST_IGNORE_BATTERY_OPTIMIZATIONS android.permission.WAKE_LOCK com.cca.remote.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION"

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

box() { # box 命令 参数…：在测试机上跑这个脚本的那一半；stdin 原样交给那一半，那一半的 stdout 原样回来。脚本先送上去，名字带着它的摘要：
	# 几份检出各跑各的。共用一个名字的话，这边送上去、还没跑，别的检出送的就把它换了，跑的是它的那一半。送全了（摘要对得上）才换上去
	local sum f
	sum=$(shasum -a 256 <"${BASH_SOURCE[0]}" | cut -c1-64) || sum=
	[ "${#sum}" -eq 64 ] || die "算不出这个脚本的摘要"
	f=$UP/box-${sum:0:16}.sh
	on_box "mkdir -p $UP && t=\$(mktemp $f.XXXXXX) && cat >\$t && [ \"\$(sha256sum <\$t | cut -c1-64)\" = $sum ] && mv \$t $f || { rm -f \$t; exit 1; }" \
		<"${BASH_SOURCE[0]}" || die "脚本没送到测试机上"
	on_box "bash $f --on-box $(printf '%q ' "$@")"
}

upload() { # upload：stdin 存成测试机上 up/ 里一个新的文件，名字（不带目录）写到 stdout。不拿锁：名字每次都是新的，别的检出碰不到它
	on_box "mkdir -p $UP && f=\$(mktemp $UP/src-XXXXXXXXXX) && cat >\$f && echo \${f##*/} || { rm -f \$f; exit 1; }"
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
	# 这一步在这台 Mac 上编：同时几个编译进程问 tests/jobs.sh（macOS 上默认三分之一的核，不把这台 Mac 占满；给了 CARGO_BUILD_JOBS 的照它）
	[ -n "${CARGO_BUILD_JOBS:-}" ] || CARGO_BUILD_JOBS=$(bash "$ROOT/tests/jobs.sh") || die "不知道同时编几样（tests/jobs.sh 没跑成）"
	export CARGO_BUILD_JOBS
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

sign_key() { # 发布用的签名钥匙（conf CCA_ANDROID_SIGN_KEY，默认 ~/.ssh/cca_android_release：.pk8 是私钥、.x509.pem 是证书）：在、是一对、
	# 证书是 CERT_SHA256 那一张才往下走。设 KEY（路径的前半）。私钥只经 openssl 读这一次（只比公钥），不打出来
	local fp
	KEY=$(conf CCA_ANDROID_SIGN_KEY)
	KEY=${KEY:-$HOME/.ssh/cca_android_release}
	case "$KEY" in "~/"*) KEY=$HOME/${KEY#"~/"} ;; esac
	[ -f "$KEY.pk8" ] && [ -f "$KEY.x509.pem" ] ||
		die "没有发布用的签名钥匙 ${KEY}.pk8、${KEY}.x509.pem（docs/dev/android.md「签名和发布」：从离线的备份拷回来，别新生成）"
	fp=$(openssl x509 -in "$KEY.x509.pem" -outform DER 2>/dev/null | shasum -a 256 | cut -c1-64) || true
	[ "$fp" = "$CERT_SHA256" ] || die "${KEY}.x509.pem 不是发布用的那一张证书（SHA-256 是 ${fp}，应该是 ${CERT_SHA256}）"
	[ "$(openssl pkey -inform DER -in "$KEY.pk8" -pubout 2>/dev/null)" = "$(openssl x509 -in "$KEY.x509.pem" -pubkey -noout 2>/dev/null)" ] ||
		die "${KEY}.pk8 和证书不是一对"
}

key_tar() { # 签名钥匙打成 tar 写到 stdout（只经 ssh 的 stdin 送给测试机那头的 release，那头解进内存盘）
	COPYFILE_DISABLE=1 tar -C "$(dirname "$KEY")" --no-mac-metadata --no-xattrs -cf - "$(basename "$KEY").pk8" "$(basename "$KEY").x509.pem"
}

got() { # got 文件：测试机那头在同一次连接里交回来的先存在这里（GOT），退出时删掉（没做成时也删）
	GOT=$1
	mkdir -p "${GOT%/*}"
	trap 'rm -f "$GOT"' EXIT
}

back() { # back 本机的目录：交回来的 tar（GOT）解到这个目录，原来的先清掉。没交回来就停，原来的不动
	[ -s "$GOT" ] || die "测试机没把结果交回来"
	rm -rf "$1"
	mkdir -p "$1"
	tar -C "$1" -xf "$GOT"
}

mac_main() {
	local cmd=${1:-} meta=$ROOT/android/gradle/verification-metadata.xml
	[ $# -eq 0 ] || shift
	case "$cmd" in
	test | build | shots | gradle | deps | image | e2e | release | status | clean) ;;
	*)
		usage
		exit 2
		;;
	esac
	ssh_setup
	case "$cmd" in
	release)
		local apk=$ROOT/android/build/release/cca-android.apk sum src
		sign_key
		if [ "${1:-}" = --check ]; then
			on_box "docker info" >/dev/null 2>&1 </dev/null || die "测试机连不上，或者那头的 docker 用不了"
			say "签名钥匙对，测试机连得上"
			exit 0
		fi
		# 测试机那头一次做完，锁从头拿到尾：编、签、验、装上开一次，签好的在同一次连接里传回来。分几次连的话：编完还没签，别的检出编一次
		# 发布版，签的就是它的；签完还没拿回来，别的检出开始编，拿回来的是空的、或者是它签的。这一次连接的 stdin 是签名钥匙，源码先另外送上去
		got "$ROOT/android/build/release.tar"
		src=$(sources | upload) || die "源码没送到测试机上"
		case "${src#src-}" in "$src" | '' | *[!A-Za-z0-9]*) die "源码没送到测试机上" ;; esac
		key_tar | box release "$src" >"$GOT"
		back "$ROOT/android/build/release"
		sum=$(cat "$apk.sha256" 2>/dev/null) || sum=
		[ -f "$apk" ] && [ "${#sum}" -eq 64 ] && [ "$(shasum -a 256 "$apk" | cut -c1-64)" = "$sum" ] || die "拿回来的安装包和测试机上验过的不一样"
		say "签好了：android/build/release/cca-android.apk（$(($(wc -c <"$apk") / 1024)) KB，SHA-256 ${sum}）；验过的在 android/build/release/verify.txt"
		;;
	build | gradle) sources | box "$cmd" "$@" ;;
	image) sources | box image ;;
	deps)
		# 生成的在同一次连接里传回来（那头的 stdout 就是它）：另连一次去拿的话，别的检出一同步，测试机上的就换成它那一份了
		got "$meta.new"
		sources | box deps >"$GOT"
		[ -s "$GOT" ] || die "测试机没把生成的校验和交回来"
		mv "$GOT" "$meta"
		say "依赖的校验和写进了 android/gradle/verification-metadata.xml：看一眼 git diff，新加的是不是该加的"
		;;
	shots | test)
		# 测试机那头一次做完（box 的那一次连接），锁从头拿到尾：源码送过去（test 照它 build；shots 只拿它对一下那头的 APK 是不是照它编的），
		# 截好的在同一次连接里打成 tar 传回来。分几次连的话：编完还没截，别的检出编一次，截的就是它的 APK；截完还没拿回来，别的检出开始截，
		# 拿回来的是它的半份。没截成时本机上一次的截图不动
		got "$ROOT/android/build/shots.tar"
		sources | box "$cmd" "$@" >"$GOT"
		back "$ROOT/android/build/shots"
		say "截图在 android/build/shots/：$(cd "$ROOT/android/build/shots" && ls | tr '\n' ' ')"
		;;
	e2e)
		# 端到端的测试还要读这几个（tests/android_kit.rs 的 same_logo、same_sounds、same_panel、same_xterm、released）；交叉编好的程序放在 e2e-bin/（容器里是 /work/e2e-bin）
		local stage rc=0
		stage=$(mktemp -d "${TMPDIR:-/tmp}/cca-android-e2e.XXXXXX")
		trap "rm -rf '$stage'" EXIT # 函数返回以后 stage 就没了：设的时候展开
		musl "$stage/e2e-bin"
		sources server/web/logo.svg server/web/xterm.js server/web/xterm.css server/web/xterm-LICENSE.txt macos/tools/make-icon/main.swift \
			ios/Sounds/done.caf ios/Sounds/ask.caf ios/CcaRemoteKit/Sources/CcaRemoteKit/Scroll.swift cli/src/cmd/review/plugin/hooks/register.tsx \
			tests/tool/fake_client.rs docs/dev/android.md README.md README.en.md release.sh -C "$stage" e2e-bin |
			box e2e >"$stage/back.tar" || rc=$?
		# 结果在同一次连接里传回来，没过的也传（日志、截图要看）：另连一次去拿的话，等在后面的别的检出的 e2e 一开始就把它清掉了。
		# 什么都没交回来（没连上、没等到锁）也清掉本机的：留着的不是上一次的
		rm -rf "$ROOT/android/build/e2e"
		mkdir -p "$ROOT/android/build/e2e"
		[ ! -s "$stage/back.tar" ] || tar -C "$ROOT/android/build/e2e" -xf "$stage/back.tar" || rc=1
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
# src/ 和这个 APK 是几份检出共用的，这个文件记着 APK 是照哪一份源码编的（一行：src_sum 算的源码的摘要、APK 的 SHA-256）：build 编出 APK
# 以后记，shots 截图前对。别的检出编过（旧的 box.sh 不记这个，可是 APK 变了）、这份改了还没编，都对不上
APK_FROM=$DIR/apk.from

tidy() { # up/ 里放了一天以上的删掉：送上来以后没用上的（连接断了、Mac 那头停了）、各份检出以前的脚本。正要用的都是刚送的
	[ ! -d "$UP" ] || find "$UP" -type f -mmin +1440 -delete 2>/dev/null || true
}

take() { # stdin 是 Mac 送来的 tar：解到 in/
	rm -rf "$IN"
	mkdir -p "$IN"
	tar -C "$IN" --no-same-owner -xf -
	cat >/dev/null # tar 读到结尾的标记就停：后面补齐的字节也读掉
}

unpack() { # take，再照 in/ 同步 src/（编出来的留着）。比的是内容（--checksum），不是大小和时间：src/ 是几份检出共用的，同一个文件在两份检出里
	# 大小一样、改的时间落在同一秒（一个命令一起检出、一起改的），照大小和时间比就当它没变，编的是上一份检出的那一个，退出码照样是 0。
	# 换了内容的文件时间是同步的这一刻（--no-times），不跟着送来的走：Gradle 记着每个文件的摘要，大小和时间都没变就不重算。
	# 同步完再对一遍：in/ 里的每个文件 src/ 里都是一样的内容，不是就停，不拿别的源码编
	take
	mkdir -p "$SRC"
	rsync -a --no-times --checksum --delete --exclude=/android/build/ --exclude='/android/*/build/' --exclude=/android/.gradle/ \
		--exclude=/android/.kotlin/ "$IN/" "$SRC/"
	(cd "$IN" && find . -type f -print0 | xargs -0 -r sha256sum) | (cd "$SRC" && sha256sum --quiet -c -) >&2 ||
		die "src/ 没同步成送来的这一份（不一样的文件在上面）"
}

src_sum() { # in/ 里编 APK 要读的那些的摘要：android/ 里的每个文件（名字和内容；box.sh 不算：只改截图的步骤不用重编）、cca 的 VERSION
	{
		(cd "$IN" && find android -type f ! -path android/box.sh -print0 | LC_ALL=C sort -z | xargs -0 sha256sum) &&
			sed -n 's/^VERSION="\(.*\)"$/VERSION \1/p' "$IN/cca"
	} | sha256sum | cut -c1-64
}

apk_sum() { sha256sum <"$APK" | cut -c1-64; }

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
	local log=$LOGS/build.log rc=0 t tested= apk= s a
	[ $# -gt 0 ] || set -- "${TASKS[@]}"
	# 这次跑了单元测试才说几个过了（测试的结果是上一次留下的那些 XML：没跑的话说的是以前的）；编了调试版的 APK 才记它是照这份源码编的
	for t in "$@"; do
		case $t in *:test | *UnitTest) tested=1 ;; esac
		case $t in *assembleDebug) apk=1 ;; esac
	done
	run_gradle "$@" >"$log" 2>&1 || rc=$?
	if [ "$rc" -ne 0 ]; then
		grep -E '^e: ' "$log" | head -n 20 >&2 || true
		tail -n 30 "$log" >&2
		die "没编过（整份日志在测试机的 ${log}）"
	fi
	if [ -n "$apk" ]; then
		s=$(src_sum) && a=$(apk_sum) || die "编好了，可是算不出源码、APK 的摘要"
		printf '%s %s\n' "$s" "$a" >"$APK_FROM.new"
		mv "$APK_FROM.new" "$APK_FROM"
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

avd() { # avd 名字：卷里没有这台设备就建，清掉上次留下的锁（api37：Android 17、Pixel 7 的屏幕；api26：Android 8.0，最低支持的那一版；
	# tablet：Android 17、Pixel Tablet 的屏幕，横着 1280×800 dp）
	local img dev
	case "$1" in
	api37) img='system-images;android-37.0;default;x86_64' dev=pixel_7 ;;
	api26) img='system-images;android-26;default;x86_64' dev=pixel ;;
	tablet) img='system-images;android-37.0;default;x86_64' dev=pixel_tablet ;;
	*) die "不认识的设备 ${1}（api37、api26、tablet）" ;;
	esac
	docker run --rm -v "$AVD_VOL":/cache/android "$IMAGE" sh -c \
		"[ -f /cache/android/avd/$1.ini ] || { echo no | avdmanager create avd -n $1 -k '$img' -d $dev >/dev/null; }; rm -f /cache/android/avd/$1.avd/*.lock" </dev/null
}

emu_up() { # emu_up 设备：开模拟器，等它开好。偶尔开到一半就僵住：adb 连得上，问它什么都没有回音，再等也好不了，关掉重开就好（docs/dev/android.md
	# 「坑」）。一次最多等 EMU_WAIT 秒，最多开三次
	local n
	for n in 1 2 3; do
		emu_start "$1"
		if emu_ready; then return 0; fi
		[ "$n" = 3 ] || say "模拟器（${1}）第 ${n} 次没开好，关掉重开"
	done
	die "模拟器（${1}）开了三次都没开好"
}

emu_start() { # emu_start 设备：关掉上一个，开一个新的（-read-only：每次都是刚装好的样子）
	emu_down
	avd "$1"
	docker run -d --name "$EMU" --device /dev/kvm --cpus 8 --memory 8g -v "$AVD_VOL":/cache/android -v "$DIR":"$DIR":ro "$IMAGE" \
		emulator -avd "$1" -read-only -no-window -no-audio -no-boot-anim -gpu swiftshader_indirect -no-snapshot \
		-no-metrics -crash-report-mode never -memory 3072 -cores 4 >/dev/null </dev/null
}

emu_ready() { # 等模拟器开好。没开好（1）：自己退出了（打出它最后说的几行），或者到时间了。问一次最多等 10 秒，所以照钟算，不照问了几次算
	local end=$((SECONDS + EMU_WAIT)) b
	while [ "$SECONDS" -lt "$end" ]; do
		emu_running || {
			docker logs --tail 8 "$EMU" >&2 2>&1 || true
			return 1
		}
		b=$(timeout 10 docker exec "$EMU" adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r' || true)
		[ "$b" != 1 ] || return 0
		sleep 2
	done
	return 1
}

quiet() { # 截图前：关掉动画；状态栏换成演示模式（9:41、信号电量都满、没有通知），每次截的一样；头一次全屏时系统弹的「Viewing full screen」先当已经看过
	emu shell 'settings put secure immersive_mode_confirmations confirmed; settings put global window_animation_scale 0; settings put global transition_animation_scale 0; settings put global animator_duration_scale 0; settings put global sysui_demo_allowed 1; for c in "enter" "clock -e hhmm 0941" "battery -e level 100 -e plugged false" "network -e wifi show -e level 4 -e mobile show -e datatype none" "notifications -e visible false"; do am broadcast -a com.android.systemui.demo -e command $c >/dev/null; done' >/dev/null
}

shot() { emu exec-out screencap -p >"$OUT/shots/$1.png"; } # shot 名字：截一张，存成 out/shots/名字.png

page() { # page 设备 哪一页 [am start 的参数…]：演示模式里开账号的那几页（TestDriver 的 --es screen accounts|account|…），等它摆好
	local d=$1 s=$2
	shift 2
	app --ez demo true --es screen "$s" "$@"
	said 'screen ready' 20 >/dev/null || {
		crashes
		die "${d}：${s} 那一页没摆好"
	}
	# 推进去的那一页滑进来、总览的插画动起来
	sleep 1
}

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

crashes() { # App 没说话时（多半是一开就崩了）：打出 logcat 里崩溃的最后几十行
	emu logcat -d -b crash | tr -d '\r' | tail -n 60 >&2 || true
}

store_check() { # store_check 设备：Android 的密钥库、封好的密钥文件在这台上自己试一遍（TestDriver 的 storeTest），没过就停
	local r
	app --es selftest store
	r=$(said 'selftest ' 30) || {
		crashes
		die "${1}：App 没说密钥库试得怎么样"
	}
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

drag_up() { # drag_up：往上拖 1600 像素，停住一秒再松手（input swipe 松手时手指还在动，列表接着甩一段，停在哪儿每次不一样）。input motionevent 要 Android 11 起
	local y
	emu shell input motionevent DOWN 540 1900
	for y in 1500 1100 700 300; do
		emu shell input motionevent MOVE 540 "$y"
	done
	sleep 1
	emu shell input motionevent UP 540 300
	sleep 1
}

nudge_up() { # nudge_up 像素：把页面往上推这么多（照 drag_up：按住，停住一秒再松手，不甩；按在屏幕中间那一列，排序时那里不是把手）
	local y=1600 to=$((1600 - $1))
	emu shell input motionevent DOWN 540 "$y"
	emu shell input motionevent MOVE 540 $(((y + to) / 2))
	emu shell input motionevent MOVE 540 "$to"
	sleep 1
	emu shell input motionevent UP 540 "$to"
	sleep 1
}

ui_find() { # ui_find 属性 开头：uiautomator 看到的、这个属性（text、content-desc）以它开头的头一个的「左 上 右 下」；还没出来时等一会儿（最多 5 秒），找不到回 1。
	# UI_WINDOWS=1：所有的窗口都看（--windows：不抢焦点的弹窗，像终端的菜单，是另一个窗口，默认只看拿着焦点的那一个）
	local i b
	for i in 1 2 3 4 5 6 7 8 9 10; do
		emu shell uiautomator dump ${UI_WINDOWS:+--windows} /data/local/tmp/ui.xml >/dev/null
		b=$(emu shell cat /data/local/tmp/ui.xml | tr -d '\r' | tr '>' '\n' | grep -F "$1=\"$2" | head -n 1 |
			sed -E 's/.*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\1 \2 \3 \4/')
		if [ -n "$b" ]; then
			echo "$b"
			return 0
		fi
		[ "$i" -eq 10 ] || sleep 0.5
	done
	return 1
}

tap_on() { # tap_on 属性 开头：点 ui_find 找到的那一个的中间；找不到回 1
	local b x1 y1 x2 y2
	b=$(ui_find "$1" "$2") || return 1
	read -r x1 y1 x2 y2 <<<"$b"
	emu shell input tap $(((x1 + x2) / 2)) $(((y1 + y2) / 2))
}

task_swipe() { # task_swipe 设备：定时任务的头一行（「简化新代码」）往左滑，停在露出来的「删除」那里（右边 88dp 宽）
	local b y1 y2
	b=$(ui_find text "简化新代码") || die "${1}：定时任务的列表里找不到「简化新代码」"
	read -r _ y1 _ y2 <<<"$b"
	emu shell input swipe 800 $(((y1 + y2) / 2)) 300 $(((y1 + y2) / 2)) 400
	sleep 1
}

tap_stone() { # tap_stone 设备：Claude 墓碑的夜景上点花得最多的那块碑（用了 25 天的）。夜景读屏时是一整句，照它在卡片里几成的地方点：手机多宽都在碑上
	local b x1 y1 x2 y2
	b=$(ui_find content-desc "2 个在用 · 6 个已封号") || die "${1}：Claude 墓碑上找不到那张夜景"
	read -r x1 y1 x2 y2 <<<"$b"
	emu shell input tap $((x1 + (x2 - x1) * 53 / 100)) $((y1 + (y2 - y1) * 55 / 100))
	sleep 1
}

reorder_drag() { # reorder_drag 设备：调整顺序那一页，按住第一个账号右边的把手往下拖一行（停一下再松手），截一张：第二个到了最上面
	local d=$1 b x1 y1 x2 y2 x y h dpi
	dpi=$(emu shell wm density | tr -d '\r' | awk '{ v = $NF } END { print v }')
	page "$d" reorder
	# 一行读屏时是一整块（说明里有把手的「拖动调整先后」）；把手在最右边：44dp 宽，离右边 4dp
	b=$(ui_find content-desc "拖动调整先后") || die "${d}：调整顺序那一页上找不到账号那几行"
	read -r x1 y1 x2 y2 <<<"$b"
	x=$((x2 - 26 * dpi / 160))
	y=$(((y1 + y2) / 2))
	h=$((y2 - y1))
	emu shell input motionevent DOWN "$x" "$y"
	emu shell input motionevent MOVE "$x" $((y + h * 2 / 5))
	emu shell input motionevent MOVE "$x" $((y + h * 4 / 5))
	emu shell input motionevent MOVE "$x" $((y + h))
	sleep 0.5
	emu shell input motionevent UP "$x" $((y + h))
	sleep 1
	shot "$d-reorder-dragged"
}

drag_by() { # drag_by 像素：从屏幕中间往上拖这么多，停一下再松手（不甩），列表往上挪差不多这么多。input motionevent 要 Android 11 起
	emu shell input motionevent DOWN 540 1500
	emu shell input motionevent MOVE 540 $((1500 - $1 / 2))
	emu shell input motionevent MOVE 540 $((1500 - $1))
	sleep 0.5
	emu shell input motionevent UP 540 $((1500 - $1))
	sleep 0.3
}

row_mid() { # row_mid 第几行：会话列表里这一行（uiautomator 看到的，从 0 数）的「左 右 中间的纵坐标」；列表还没出来时等一会儿（最多 5 秒）
	local i a x1 y1 x2 y2
	for ((i = 0; i < 10; i++)); do
		a=$(rows | sed -n "$(($1 + 1))p")
		if [ -n "$a" ]; then
			read -r x1 y1 x2 y2 <<<"$a"
			printf '%s %s %s\n' "$x1" "$x2" $(((y1 + y2) / 2))
			return 0
		fi
		sleep 0.5
	done
	return 1
}

row_shots() { # row_shots 设备：演示的第一个会话（远程启动的，结束得了）长按不动弹出的菜单、左滑露出的「结束」、点了「结束」问的那一句
	local d=$1 m x1 x2 y dpi
	dpi=$(emu shell wm density | tr -d '\r' | awk '{ v = $NF } END { print v }')
	app --ez demo true --es screen sessions
	m=$(row_mid 0) || die "${d}：uiautomator 里找不到会话那几行"
	read -r x1 x2 y <<<"$m"
	# 长按、不动再松手（input motionevent 要 Android 11 起）
	emu shell input motionevent DOWN $(((x1 + x2) / 2)) "$y"
	sleep 1.2
	emu shell input motionevent UP $(((x1 + x2) / 2)) "$y"
	sleep 1
	shot "$d-session-menu"
	app --ez demo true --es screen sessions
	m=$(row_mid 0) || die "${d}：uiautomator 里找不到会话那几行"
	read -r x1 x2 y <<<"$m"
	emu shell input swipe $((x2 - 40)) "$y" $((x1 + 40)) "$y" 400
	sleep 1
	shot "$d-session-swipe"
	# 露出来的「结束」在这一行最右边，88dp 宽
	emu shell input tap $((x2 - 44 * dpi / 160)) "$y"
	sleep 1
	shot "$d-session-end"
}

menu_check() { # menu_check 设备：终端右上角的菜单（TerminalMenu 只记着在哪一层）：点「⋯」开的是最上面那一层，点「快捷键」换到那一层，返回键先回到
	# 最上面那一层，再按一次关掉、终端那一页还在；截两张。菜单不抢焦点，是另一个窗口：uiautomator 要所有的窗口都看（UI_WINDOWS）。
	# 在收起键盘的那一页试：键盘出来着（接着实体键盘也算，导航栏左边是「▼」）时返回键先收起键盘，到不了菜单
	local d=$1 ui
	app --ez demo true --es screen terminal-keys
	said 'terminal ready' 30 >/dev/null || die "${d}：收起键盘的终端没摆好"
	tap_on content-desc "终端选项" || die "${d}：终端上找不到「⋯」"
	sleep 1
	UI_WINDOWS=1 ui_find text "一直显示按键条" >/dev/null || die "${d}：点「⋯」开的不是终端菜单最上面那一层"
	shot "$d-terminal-menu"
	UI_WINDOWS=1 tap_on text "快捷键" || die "${d}：终端的菜单里找不到「快捷键」"
	sleep 1
	UI_WINDOWS=1 ui_find text "切换模式" >/dev/null || die "${d}：点「快捷键」没换到那一层"
	shot "$d-terminal-menu-keys"
	emu shell input keyevent KEYCODE_BACK
	sleep 1
	UI_WINDOWS=1 ui_find text "一直显示按键条" >/dev/null || die "${d}：返回键没回到终端菜单最上面那一层"
	emu shell input keyevent KEYCODE_BACK
	sleep 1
	# 菜单关掉了没有：所有的窗口看一次就够（ui_find 找不到时要等满 5 秒）
	emu shell uiautomator dump --windows /data/local/tmp/ui.xml >/dev/null
	ui=$(emu shell cat /data/local/tmp/ui.xml)
	[[ $ui != *'text="一直显示按键条'* ]] || die "${d}：再按一次返回键终端的菜单没关掉"
	ui_find content-desc "终端选项" >/dev/null || die "${d}：按返回键关终端的菜单时终端那一页也没了"
	say "${d}：终端的菜单试过了"
}

drag_check() { # drag_check 设备：演示的会话拖动调整先后，App 说出拖完的先后（TestDriver 的 --ez order true），不对就停
	local d=$1 o dpi s0 s1 s2 s3 w0 w1 w2 more sw
	app --ez demo true --es screen sorting --ez order true
	o=$(said 'order ' 20) || die "${d}：App 没说会话的先后"
	o=${o#order }
	# 演示的第一台电脑：四个会话（第三个是评审有意见等着定的 Codex 会话，DemoReview），后面是一次多账号协作的三行（领队、两个队员：是一块，
	# 只拖得动领队那一行，整块跟着挪）
	IFS=, read -r s0 s1 s2 s3 w0 w1 w2 more <<<"$o"
	[ -n "$w2" ] && [ -z "$more" ] || die "${d}：演示的第一台电脑应该是四个会话、后面一次协作的三行（${o}）"
	sw="$w0,$w1,$w2"
	dpi=$(emu shell wm density | tr -d '\r' | awk '{ v = $NF } END { print v }')
	# 列表最上面有「会话」「定时任务」的切换：api26 的屏幕矮，第三行有一半在底下的标签栏下面。先把页面慢慢往上推一点（它没有 input motionevent；推完
	# 各行在哪照 uiautomator 看到的，推得准不准没关系）
	if [ "$d" = api26 ]; then
		emu shell input swipe 540 1500 540 1150 2000
		sleep 1
	fi
	# 排序时拖把手，连着三次（审查时找到过：列表重组以后，手势还读写组里旧的那一份状态）：第一个往下一格，第三个往上一格，再把第三个往上一格
	drag_rows "$d" "$dpi" handle 0 1
	expect_order "$d" "$s1,$s0,$s2,$s3,$sw"
	drag_rows "$d" "$dpi" handle 2 -1
	expect_order "$d" "$s1,$s2,$s0,$s3,$sw"
	drag_rows "$d" "$dpi" handle 2 -1
	expect_order "$d" "$s1,$s0,$s2,$s3,$sw"
	if [ "$d" = api37 ]; then
		# 协作的那一块：拖领队那一行（第五行）的把手往上一格，三行一起挪到第四个会话上面。多了有评审意见的那个会话以后，领队那一行
		# 在底下的标签栏下面，先把页面往上推 500 像素（api26 的屏幕更矮，又没有 input motionevent、推不稳，不拖这一块）
		nudge_up 500
		drag_rows "$d" "$dpi" handle 4 -1
		expect_order "$d" "$s1,$s0,$s2,$sw,$s3"
		# 不点「排序」，长按一行拖（和 iPhone 一样）：第二个拖回最上面
		again --es screen sessions
		drag_rows "$d" "$dpi" press 1 -1
		expect_order "$d" "$s0,$s1,$s2,$sw,$s3"
	fi
	say "${d}：拖动调整先后试过了"
}

shots_on() { # shots_on 设备：开这台模拟器、装上 APK、试密钥库、截这台要的几张（演示的数据），关掉
	local d=$1
	emu_up "$d"
	emu install -r "$APK" >/dev/null
	# 扫码那一页直接是取景框，不先弹系统问相机权限的那一句；Android 13 起通知要问（截通知那一张），先给上
	emu shell pm grant "$PKG" android.permission.CAMERA
	[ "$d" = api26 ] || emu shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS
	quiet
	if [ "$d" = tablet ]; then
		tablet_shots
		emu_down
		return
	fi
	store_check "$d"
	app
	shot "$d-welcome"
	app --ez demo true --es screen sessions
	shot "$d-sessions"
	app --ez demo true --es screen settings
	shot "$d-settings"
	# 账号的几页（演示的数据，照 iPhone 的 ios/test.sh）：总览、总览里第一个账号的那一页、用量统计、折合金额、共享与同步；照小组件的尺寸画的
	# 几个小组件（widget/WidgetGallery：Claude 的小、中、大，ChatGPT 的小）
	for s in accounts account stats cost sharing widgets; do
		page "$d" "$s"
		shot "$d-$s"
	done
	# 新手教程的第一步、更新说明（盖在总览上面；各页顶上的提示卡片在上面那几张里）
	for s in tutorial whatsnew; do
		page "$d" "$s"
		shot "$d-$s"
	done
	app --es screen pair-confirm
	shot "$d-pair-confirm"
	# 终端那一页（演示的会话，等演示的输出放完）。api26 是画不了终端的那一句说明：AOSP 的系统镜像带的 WebView（58）没登记成能用的
	# （dumpsys webviewupdate：Current WebView package is null），真的 Android 8 手机经应用商店更新
	app --ez demo true --es screen terminal
	said 'terminal ready' 30 >/dev/null || die "${d}：终端那一页没摆好"
	shot "$d-terminal"
	if [ "$d" = api26 ]; then
		# 没有挖孔的屏幕：全屏时两个小按钮在终端上面空出来的细的那一条里（api37 的在挖孔旁边空着的那一截里）
		app --ez demo true --es screen terminal-full
		said 'terminal ready' 30 >/dev/null || die "${d}：全屏的终端没摆好"
		shot "$d-terminal-full"
	fi
	if [ "$d" = api37 ]; then
		app --ez demo true --es screen terminal-full
		said 'terminal ready' 30 >/dev/null || die "${d}：全屏的终端没摆好"
		# 单按一下 Shift（不发给会话）：按键条出来。键盘出来着（接着实体键盘，不占地方）时导航栏收不起来，看终端、按键条在它上面
		emu shell input keyevent KEYCODE_SHIFT_LEFT
		sleep 1
		shot "$d-terminal-full"
		app --ez demo true --es screen terminal-view
		said 'terminal ready' 30 >/dev/null || die "${d}：只看的终端没摆好"
		shot "$d-terminal-view"
		# 收起键盘以后按键条留在终端下面，多一个回车（「一直显示按键条」，默认开着）
		app --ez demo true --es screen terminal-keys
		said 'terminal ready' 30 >/dev/null || die "${d}：收起键盘的终端没摆好"
		shot "$d-terminal-keys"
		# 并行评审有意见等着定的那个 Codex 会话（演示的 DemoReview）：终端上面那一排「交给 ChatGPT」「不交」
		app --ez demo true --es screen terminal-review
		said 'terminal ready' 30 >/dev/null || die "${d}：有评审意见的终端没摆好"
		shot "$d-terminal-review"
		motion_check "$d" 1
		menu_check "$d"
		app --ez demo true --es screen sorting
		shot "$d-sorting"
		# 配对的电脑说 App 有新版本（TestDriver 的 --es update）：会话列表上面的提示条；设置滚到底，「关于」里下载的那一行
		app --ez demo true --es screen sessions --es update 3.10.0
		shot "$d-update"
		app --ez demo true --es screen settings --es update 3.10.0
		emu shell input swipe 540 1900 540 300 300
		sleep 1
		shot "$d-update-settings"
		# 设置里「通知」那一节（往下滚一点；演示模式里不可用，真的配对的那一张是 e2e 的 e2e-settings-push）；弹出来的一条通知（演示的
		# 电脑和会话，经和真的一样的那一头：TestDriver 的 --ez sample-note），拉下通知栏截
		app --ez demo true --es screen settings
		emu shell input swipe 540 1500 540 700 300
		sleep 1
		shot "$d-settings-push"
		app --ez demo true --es screen sessions --ez sample-note true
		said 'note shown' 20 >/dev/null || die "${d}：演示的通知没弹出来"
		emu shell cmd statusbar expand-notifications
		sleep 2
		shot "$d-note"
		emu shell cmd statusbar collapse
		app --es screen pair
		shot "$d-pair"
		app --ez demo true --es screen pair-done
		shot "$d-pair-done"
		app --es screen pair-failed
		shot "$d-pair-failed"
		app --es screen licenses
		shot "$d-licenses"
		# 新手教程的最后一步；总览、账号页不带提示卡片（照 iPhone 的 ios/test.sh：下面几张也不带，滚到的地方和以前一样）
		page "$d" tutorial --ei step 4
		shot "$d-tutorial-last"
		page "$d" accounts --es tips off
		shot "$d-accounts-notips"
		page "$d" account --es tips off
		shot "$d-account-notips"
		# 账号页往下滚（每周用量、折合金额、网络出口、会话）；折合金额页往下滚（各个账号、无法识别账号）
		page "$d" account --es tips off
		emu shell input swipe 540 1900 540 300 300
		sleep 1
		shot "$d-account-more"
		for _ in 1 2 3 4; do
			emu shell input swipe 540 1900 540 300 300
			sleep 1
		done
		shot "$d-account-end"
		page "$d" cost --es tips off
		emu shell input swipe 540 1900 540 300 300
		sleep 1
		shot "$d-cost-more"
		for _ in 1 2 3 4 5 6; do
			emu shell input swipe 540 1900 540 300 300
			sleep 1
		done
		shot "$d-cost-end"
		# 从头慢慢往上拖两下（停住再松手，每次停在一样的地方）：Claude 那几个账号的行，「工作」下面是用过它的两台设备
		page "$d" cost --es tips off
		for _ in 1 2; do
			drag_up
		done
		shot "$d-cost-rows"
		# 再往上拖一下：Claude 那一组最后的「不在列表里的账号」（工作室的 Mac mini 放上来的 removed）
		drag_up
		shot "$d-cost-removed"
		# 折合金额页点进去的那一页（滚到「折合金额」）、会话与评审（用量展开一个，评审导图点开一个评审、再往下滚）；按天看、只看一台设备（工作室的 Mac mini：演示数据的编号在
		# DemoAccounts）；总览紧凑的样子、ChatGPT 的、Gemini 的；出口有问题的账号（MacBook Air 上的「副号」）、路由器选错了节点的那一个的那一页
		page "$d" account-cost
		shot "$d-account-cost"
		page "$d" cost-sessions
		shot "$d-cost-sessions"
		page "$d" cost-sessions-usd
		shot "$d-cost-sessions-usd"
		# 续接：点开第一个会话，点「换个账号续接」开菜单，选了一个就请电脑接着它、打开它的终端（演示的一秒左右就起来）
		page "$d" cost-sessions --es tips off
		tap_on content-desc "给订单接口加幂等键" || die "${d}：会话与评审里找不到第一个会话"
		tap_on content-desc "换个账号续接" || die "${d}：展开的会话下面找不到「换个账号续接」"
		sleep 1
		shot "$d-cost-sessions-resume"
		tap_on text "API" || die "${d}：续接的菜单里找不到「API」"
		ui_find content-desc "终端选项" >/dev/null || die "${d}：换个账号续接以后没有打开终端"
		page "$d" review-map
		shot "$d-review-map"
		page "$d" review-map --es tips off
		emu shell input swipe 540 1900 540 300 300
		sleep 1
		shot "$d-review-map-more"
		# 导图顶上的「更换」：和「⋯」里的「并行评审」是同一个菜单
		page "$d" review-map --es tips off
		tap_on content-desc "更换" || die "${d}：评审导图上找不到「更换」"
		sleep 1
		shot "$d-review-map-change"
		# 评审导图顶上的「并行评审怎么用」点开了的样子
		page "$d" review-guide --es tips off
		shot "$d-review-guide"
		page "$d" cost --ez days true
		shot "$d-cost-days"
		page "$d" cost --es scope d:5e1f0a2b3c4d6e7f
		shot "$d-cost-device"
		page "$d" accounts --es layout compact
		shot "$d-accounts-compact"
		page "$d" accounts --es tool codex
		shot "$d-accounts-codex"
		page "$d" accounts --es tool agy --es tips off
		shot "$d-accounts-agy"
		page "$d" account --ei account 5 --es tips off
		shot "$d-account-exit"
		page "$d" account --ei account 6 --es tips off
		shot "$d-account-node"
		# 小组件的第二页：ChatGPT、Antigravity 的，还没配对过时的，最矮的
		page "$d" widgets-more
		shot "$d-widgets-more"
		# 远程启动、远程管理（照 iPhone 的 ios/test.sh；演示里工作室的 Mac mini 让这台手机远程启动、远程管理）：新建会话、选好了项目的、选项目的那一页、账号页上管理的
		# 按钮（第二个账号）、重置额度前电脑上的 cca 问的那几句、一起恢复默认别名先选 Team、选了以后要改的那张单子、调整顺序、给账号的浏览器选机型和系统、所有账号的浏览器、账号风控的三样（风险检测、SafeGuard、Claude 墓碑）、关掉远程会话
		# 以后会话列表里的「打开远程会话」、结束会话没成的那一句；多账号协作的看板（展开另存了全文的那一条）、判别器的偏好表（在改「只读代码」）；
		# 会话共享：给 Team 里的设备（挑了一台；另一台已经共享着）、让它操作前问的那一句、给 Team 外面的人开好的链接；别人共享来的：没配对过电脑只有它的
		# 那一页、点了别人给的链接先问的那一句；会话的长按菜单、左滑露出的「结束」、点了问的那一句
		for s in launch launch-project launch-projects manage-ask alias-teams alias-ask reorder browser-pick browsers risk safeguard cemetery toast \
			swarm-board swarm-route share share-control share-link shared-only shared-ask; do
			page "$d" "$s" --es tips off
			shot "$d-$s"
		done
		# 定时任务（照 iPhone 的 ios/test.sh；演示里工作室的 Mac mini 有）：任务那几行、左滑头一个露出的「删除」、往下一屏的运行和推荐的任务；点开头一个任务
		# 改它、往下一屏的「什么时候」「账号」、点钟点弹出来的表盘（横过来的是输入框）；照头一个推荐的加一个；改动还没定的那一次运行的详情
		page "$d" schedule --es tips off
		shot "$d-schedule"
		drag_up
		shot "$d-schedule-runs"
		page "$d" schedule --es tips off
		task_swipe "$d"
		shot "$d-schedule-swipe"
		page "$d" schedule-task --es tips off
		shot "$d-schedule-task"
		drag_up
		shot "$d-schedule-when"
		tap_on text "03:10" || die "${d}：改定时任务那一页上找不到「几点」"
		sleep 1
		shot "$d-schedule-clock"
		# 手机横过来（App 自己换，框还开着）：放不下表盘，是两个输入框
		emu shell settings put system accelerometer_rotation 0
		emu shell settings put system user_rotation 1
		sleep 2
		shot "$d-schedule-clock-wide"
		emu shell settings put system user_rotation 0
		sleep 2
		for s in schedule-new schedule-run; do
			page "$d" "$s" --es tips off
			shot "$d-$s"
		done
		# 总览上点那台电脑名字下面的「账号风控」：推进去；那一页标题下面点「Claude 墓碑」：切换过去（切换那一排还在原处）
		page "$d" accounts --es tips off
		tap_on text "账号风控" || die "${d}：总览上找不到「账号风控」那一行"
		tap_on text "Claude 墓碑" || die "${d}：总览上点了「账号风控」没有推进那一页，或者那一页上找不到切换到「Claude 墓碑」的那一段"
		ui_find text "存活率按用过的天数估算" >/dev/null || die "${d}：账号风控页点了「Claude 墓碑」没有切换过去"
		shot "$d-risk-switched"
		# 共享与同步那一页点那台电脑下面的「所有账号的浏览器」：推进去（头一屏就看得到那一行）
		page "$d" sharing --es tips off
		tap_on text "所有账号的浏览器" || die "${d}：共享与同步页上找不到「所有账号的浏览器」那一行"
		ui_find text "全部备份" >/dev/null || die "${d}：点了「所有账号的浏览器」没有推进那一页"
		# Claude 墓碑：分组对比（按套餐、按来源），只看 Max 的，点夜景上的一块碑（读屏念的是一整句，照坐标点），已封号的那几行、点「标记来源」的菜单
		for s in 'compare --es scroll compare' 'source --es scroll compare --es axis source' 'max --es group max' 'tombs --es scroll tombs'; do
			# shellcheck disable=SC2086 # 一个词一个参数
			page "$d" cemetery --es tips off ${s#* }
			shot "$d-cemetery-${s%% *}"
		done
		tap_on content-desc "标记来源" || die "${d}：Claude 墓碑的已封号里找不到「标记来源」"
		sleep 1
		shot "$d-cemetery-source-menu"
		page "$d" cemetery --es tips off
		tap_stone "$d"
		shot "$d-cemetery-stone"
		# 滚到最后：已移出或删除的那一个能补标记，点「标记为已封号…」问的那一句
		page "$d" cemetery --es tips off --es scroll end
		shot "$d-cemetery-end"
		tap_on text "标记为已封号" || die "${d}：Claude 墓碑最后找不到「标记为已封号…」"
		sleep 1
		shot "$d-cemetery-mark"
		# 点了第一个模板（没写文件夹、起的时候挑账号的那个）：多出「在哪个项目里启动」「用哪个账号」、开场白
		page "$d" launch
		tap_on text "修 bug" || die "${d}：新建会话那一页上找不到模板"
		sleep 1
		shot "$d-launch-pick"
		# 点进去选一个项目：按名字找出来，点了就退回来、写着它
		tap_on text "选择一个项目" || die "${d}：选了没写文件夹的模板以后找不到「选择一个项目」"
		tap_on text "按名字查找" || die "${d}：「选择项目」那一页上找不到「按名字查找」"
		emu shell input text mig
		sleep 1
		shot "$d-launch-projects-find"
		tap_on text "migrate" || die "${d}：「选择项目」那一页上按名字找不到「migrate」"
		ui_find text "在哪个项目里启动" >/dev/null || die "${d}：选了项目没有退回新建会话那一页"
		ui_find text "migrate" >/dev/null || die "${d}：新建会话那一页上没写着刚选的项目"
		# 往上挪到账号下面：「并行评审」的开关（每次打开这一页都是关着的，点开了再截）和下面那一句、开场白
		drag_by 1150
		tap_on text "并行评审" || die "${d}：新建会话那一页的账号下面找不到「并行评审」的开关"
		sleep 1
		shot "$d-launch-review"
		# 关掉远程会话以后多的那一行在底下的提示后面：往上挪一点再截（提示停 5 秒）
		app --ez demo true --es screen list-manage
		said 'screen ready' 20 >/dev/null || die "${d}：list-manage 那一页没摆好"
		drag_by 400
		shot "$d-list-manage"
		# 电脑名字右边的「⋯」、账号页上改别名的按钮点开的菜单（第一个账号在两个 Team 里都有别名）
		app --ez demo true --es screen sessions
		tap_on content-desc "管理「工作室的 Mac mini」" || die "${d}：会话列表里找不到「⋯」"
		sleep 1
		shot "$d-machine-menu"
		# 「⋯」里的「并行评审」：三种工具的会话各一行（工作室的 Mac mini 上 Claude Code 的会话请着「个人」，Codex 的请着「工作」，Antigravity 的不评审）；
		# 点 Claude Code 的会话：一句说明、不评审、这台手机看得到的 ChatGPT、Gemini 账号，下面是模型、思考强度、快速模式，点「模型」看能选哪些；
		# 三次都点最上面那一行回到上一层
		tap_on text "并行评审" || die "${d}：「⋯」里找不到「并行评审」"
		sleep 1
		shot "$d-machine-reviewer"
		tap_on text "Claude Code 的会话" || die "${d}：「并行评审」那一层找不到「Claude Code 的会话」"
		sleep 1
		shot "$d-machine-reviewer-claude"
		tap_on text "模型" || die "${d}：「Claude Code 的会话」那一层找不到「模型」"
		sleep 1
		shot "$d-machine-reviewer-model"
		tap_on text "模型" || die "${d}：「模型」那一层找不到返回的那一行"
		sleep 1
		tap_on text "Claude Code 的会话" || die "${d}：「Claude Code 的会话」那一层找不到返回的那一行"
		sleep 1
		tap_on text "并行评审" || die "${d}：「并行评审」那一层找不到返回的那一行"
		sleep 1
		# 「⋯」里的「模型检测的阈值」：这台手机看得到账号的那几种工具（工作室的 Mac mini 上是 Claude、ChatGPT）；再点 Claude 的：能选的百分比
		tap_on text "模型检测的阈值" || die "${d}：「⋯」里找不到「模型检测的阈值」"
		sleep 1
		shot "$d-machine-fp"
		tap_on text "Claude 的阈值" || die "${d}：阈值那一页找不到「Claude 的阈值」"
		sleep 1
		shot "$d-machine-fp-claude"
		# 把评审 Codex 的会话的账号换成「备用」：电脑回的是最长的一句提示（对话会发给谁、用谁的额度在后半句），看它显示得全不全。
		# 这么长的停 15 秒（两行以内的 5 秒）：过 8 秒再截，得还在
		app --ez demo true --es screen sessions
		tap_on content-desc "管理「工作室的 Mac mini」" || die "${d}：会话列表里找不到「⋯」"
		for s in "并行评审" "Codex 的会话" "Claude · 备用"; do
			sleep 1
			tap_on text "$s" || die "${d}：换评审账号时，菜单里找不到「${s}」"
		done
		sleep 8
		shot "$d-reviewer-toast"
		ui_find content-desc "「工作室的 Mac mini」：" >/dev/null || die "${d}：换了评审账号以后的那一句长提示停得太短"
		page "$d" account --es tips off
		tap_on content-desc "改别名" || die "${d}：账号页上找不到改别名的按钮"
		sleep 1
		shot "$d-account-rename"
		tap_on text "改别名…" || die "${d}：改别名的菜单里找不到「改别名…」"
		sleep 1
		shot "$d-account-rename-dialog"
		page "$d" account --ei account 1 --es tips off
		shot "$d-account-manage"
		# 书房组不再分配的「备用」（工作室的 Mac mini 让这台手机远程管理）：账号页头下面问删除还是保留（「保留」「删除…」）
		page "$d" account --ei account 2 --es tips off
		shot "$d-account-dropped"
		# 同一页从折合金额点进来（滚到「折合金额」）：头下面多了上面那一块，也要滚到它（AccountDetail.costIndex）
		page "$d" account-cost --ei account 2 --es tips off
		shot "$d-account-dropped-cost"
		# 模型检测（照 iPhone 的 account-fp）：「工作」（Fable 正常、Opus 疑似降智，能请电脑再检测）、MacBook Air 上只看的「账号 2」
		# （Fable 仅供参考、Opus 额度用完了）
		page "$d" account-fp --es tips off
		shot "$d-account-fp"
		# 再往下是「浏览器」那一节：点开「更多」（备份、恢复、自动同步、机型和系统、自动更新内核、所有账号的浏览器）
		drag_up
		tap_on content-desc "更多" || die "${d}：账号页上找不到「浏览器」的「更多」"
		sleep 1
		shot "$d-browser-menu"
		page "$d" account-fp --ei account 4 --es tips off
		shot "$d-account-fp-view"
		# 实际模型（照 iPhone 的 account-actual）：MacBook Air 上的「Gemini」（近 30 天有两种与选的模型不一致），下面是那台电脑上无法识别账号的那一份
		page "$d" account-actual --ei account 6 --es tips off
		shot "$d-account-actual"
		row_shots "$d"
		reorder_drag "$d"
		# 深色（Android 10 起系统才有深色模式）
		emu shell cmd uimode night yes >/dev/null
		app
		shot "$d-dark-welcome"
		app --ez demo true --es screen sessions
		shot "$d-dark-sessions"
		for s in accounts account cost widgets tutorial; do
			page "$d" "$s"
			shot "$d-dark-$s"
		done
		app --ez demo true --es screen settings
		shot "$d-dark-settings"
		emu shell cmd uimode night no >/dev/null
		# App 开着时把系统的字号调到最大（2 倍）：看底下那一排，五个标签的字一样大、「共享与同步」没有少一个字（Root.kt 的 TabLabelSize）。
		# 截完调回来
		page "$d" accounts --es tips off
		emu shell settings put system font_scale 2.0
		sleep 4
		shot "$d-bigtext"
		# 还是 2 倍时再看几页：按钮、套餐徽章、表头、终端上面那一排和按键条的字，下沿都没有被切掉；用量统计、折合金额的名字、金额没有被挤成
		# 省略号，图下面的日期不碰到一起；账号风控、墓碑、新建会话的名字、徽章写全了，开关、按钮换到了下面；小组件的名字没有挤掉；「选择项目」的名字和路径写全了（docs/dev/android.md「App」）
		for s in account account-cost stats cost browsers risk launch launch-projects widgets; do
			page "$d" "$s" --es tips off
			shot "$d-bigtext-$s"
		done
		page "$d" cemetery --es tips off --es scroll tombs
		shot "$d-bigtext-cemetery"
		# 会话列表：每个会话的名字、目录、内容简介都写得下
		app --ez demo true --es screen sessions
		shot "$d-bigtext-sessions"
		# 定时任务：开关、「接入」到了字的下面，运行的结果写全了；七天排成两行
		page "$d" schedule --es tips off
		drag_up
		shot "$d-bigtext-schedule"
		page "$d" schedule-run --es tips off
		shot "$d-bigtext-schedule-run"
		page "$d" schedule-task --es tips off
		drag_up
		shot "$d-bigtext-schedule-task"
		# 账号页往下一屏：额度一块占一行
		page "$d" account --es tips off
		emu shell input swipe 540 1700 540 700 600
		sleep 2
		shot "$d-bigtext-account-usage"
		# 折合金额的最底下：各行的数写在名字下面
		page "$d" cost --es tips off
		for _ in 1 2 3 4 5 6; do emu shell input swipe 540 1900 540 300 100; done
		sleep 2
		shot "$d-bigtext-cost-end"
		app --ez demo true --es screen terminal-review
		said 'terminal ready' 30 >/dev/null || die "${d}：2 倍字号的终端没摆好"
		shot "$d-bigtext-terminal"
		emu shell settings put system font_scale 1.0
		# 系统画的启动器图标（照系统的形状裁过）：设置里这个 App 的「应用信息」页（桌面上滑出全部应用靠手势，截不稳）
		emu shell am start -W -a android.settings.APPLICATION_DETAILS_SETTINGS -d "package:$PKG" >/dev/null
		sleep 2
		shot "$d-icon"
	fi
	drag_check "$d"
	emu_down
}

tablet_shots() { # 平板（tablet）：横着（这台的屏幕本来是横的）的分栏：会话列表、两格终端、全屏，总览、账号页、Claude 墓碑、定时任务，按快捷键（keys_check），进出全屏的动画（motion_check）；
	# 竖着的分栏（两格上下摆）、总览
	local d=tablet s
	emu shell settings put system accelerometer_rotation 0
	emu shell settings put system user_rotation 0
	taskbar_settled
	app --ez demo true --es screen sessions
	shot "$d-sessions"
	# deck-keys：换到能打字的那一格、收起键盘，按键条在几格下面（多一个回车）
	for s in deck deck-full deck-keys; do
		app --ez demo true --es screen "$s"
		said 'terminal ready' 30 >/dev/null || die "${d}：${s} 没摆好"
		shot "$d-$s"
	done
	for s in accounts account cemetery schedule schedule-task; do
		page "$d" "$s"
		shot "$d-$s"
	done
	keys_check
	motion_check tablet 2
	emu shell settings put system user_rotation 1
	sleep 2
	app --ez demo true --es screen deck
	said 'terminal ready' 30 >/dev/null || die "${d}：竖着的分栏没摆好"
	shot "$d-portrait-deck"
	page "$d" accounts --es tips off
	shot "$d-portrait-accounts"
	emu shell settings put system user_rotation 0
}

taskbar_settled() { # 平板截图前：模拟器刚开机的十来秒里，桌面（Launcher3）开着 App 也还当自己露在外面（任务栏的 launcherState 是
	# HOME），任务栏的三个键往上挪去对齐桌面的程序坞（91 像素），给 App 让的地方还是任务栏的高度（112 像素）：截出来三个键压在 App 的下沿上，
	# 哪个 App 都一样，从桌面点开的真机上没有。开着 App 等任务栏换成在 App 里的样子（TaskbarStashController 的 appliedState=FLAG_IN_APP），
	# 每 10 秒重开一次 App，40 秒等不到就停（换了版本的 Launcher3 说法变了的话，照 dumpsys 改这一句）
	local i
	for ((i = 0; i < 40; i++)); do
		[ $((i % 10)) = 0 ] && app --ez demo true --es screen sessions
		emu shell dumpsys activity service TouchInteractionService | grep -q 'appliedState=FLAG_IN_APP' && return 0
		sleep 1
	done
	die "tablet：任务栏一直当桌面露在外面（TouchInteractionService 的 dumpsys 里没有 appliedState=FLAG_IN_APP），截出来三个键会压在 App 上"
}

motion_check() { # motion_check 设备 几格：进出全屏的过渡动画（ui/Motion.kt）。系统的动画照常开着（quiet 关掉的动画时长先放回 1 倍），按两下
	# Ctrl+Alt+Enter（进、出全屏）：每按一下挪过去的动画开始过、挪完了（TestDriver --ez sizes true 的 glide、glide end），挪完了框是最后的大小
	# （没有 glide stuck），每一格的终端只改一次大小（view 宽 高；跟着动画一帧一帧改的话是十几次）。手机上是整页的终端（terminal），
	# 平板上是分栏里的两格（deck）
	local d=$1 n=$2 screen=terminal got
	[ "$n" = 1 ] || screen=deck
	emu shell settings put global animator_duration_scale 1
	app --ez demo true --es screen "$screen" --ez sizes true
	said 'terminal ready' 30 >/dev/null || die "${d}：看过渡动画的终端没摆好"
	# 先单按一下 Shift（不发给会话）、等一会儿：跟着按键出来的（按键条）先摆好，再开始数
	emu shell input keyevent KEYCODE_SHIFT_LEFT
	sleep 2
	emu shell log -t cca-test "motion $RUN"
	emu shell input keycombination KEYCODE_CTRL_LEFT KEYCODE_ALT_LEFT KEYCODE_ENTER
	sleep 2
	emu shell input keycombination KEYCODE_CTRL_LEFT KEYCODE_ALT_LEFT KEYCODE_ENTER
	sleep 2
	emu shell settings put global animator_duration_scale 0
	got=$(emu logcat -d -v raw -s cca-test:I | tr -d '\r' | awk -v m="motion $RUN" '
		$0 == m { on = 1; next }
		!on { next }
		$0 == "key FullScreen" { k++; next }
		k && /^view / { v[k]++ }
		k && $0 == "glide" { g[k]++ }
		k && $0 == "glide end" { e[k]++ }
		k && /^glide stuck/ { s[k]++ }
		END { for (i = 1; i <= k; i++) printf "%d:%d:%d:%d ", v[i], (g[i] > 0 ? 1 : 0), (e[i] > 0 ? 1 : 0), s[i] }')
	[ "$got" = "${n}:1:1:0 ${n}:1:1:0 " ] ||
		die "${d}：进出全屏时（每按一下：终端改了几次大小:动画开始过没有:挪完了没有:框没量成最后大小的几处）是「${got}」，应该是「${n}:1:1:0 ${n}:1:1:0 」"
	say "${d}：进出全屏的过渡动画看过了"
}

keys_check() { # 接着键盘时的快捷键（KeyCommand）：分栏里按 Ctrl+Alt 加一个键（input keycombination，Android 13 起），App 说按了哪一个（key 名字），
	# 之后的页、全屏、正在用的那一格（watch）一样一样对；系统先截走了的 App 不说，就停。Ctrl+Alt+Shift+/ 打开新手教程：先盖在全屏的终端上，
	# 按返回该收起它、全屏不变（返回键交给后登记的，引导的要排在全屏的前面；没收起的话「设置…」用不了）；最后再打开一次（平板上是中间一张
	# 卡片，截一张），Ctrl+Alt+Shift+[ 在没有终端时用不了（新手教程也还盖着），App 不该说
	local one two got want k
	one=$(printf '1%.0s' {1..32})
	two=$(printf '2%.0s' {1..32})
	app --ez demo true --es screen deck --ez watch true
	said 'terminal ready' 30 >/dev/null || die "tablet：按快捷键的分栏没摆好"
	said 'watch ' 10 >/dev/null || die "tablet：App 没说现在在哪一页"
	for k in 'KEYCODE_SHIFT_LEFT KEYCODE_RIGHT_BRACKET' KEYCODE_ENTER 'KEYCODE_SHIFT_LEFT KEYCODE_SLASH' back KEYCODE_ENTER KEYCODE_1 \
		KEYCODE_COMMA KEYCODE_4 KEYCODE_R 'KEYCODE_SHIFT_LEFT KEYCODE_SLASH' 'KEYCODE_SHIFT_LEFT KEYCODE_LEFT_BRACKET'; do
		if [ "$k" = back ]; then
			emu shell input keyevent KEYCODE_BACK
		else
			# shellcheck disable=SC2086 # 两个键的拆开
			emu shell input keycombination KEYCODE_CTRL_LEFT KEYCODE_ALT_LEFT $k
		fi
		sleep 1.5
		[ "$k" != KEYCODE_COMMA ] || shot tablet-key-settings
	done
	shot tablet-key-tutorial
	got=$(emu logcat -d -v raw -s cca-test:I | tr -d '\r' | awk -v m="run $RUN" '$0 == m { on = 1; next } on' | grep -E '^(key|watch) ' | paste -sd '|' -)
	want="watch sessions - $two|key NextTerminal|watch sessions - $one|key FullScreen|watch sessions full $one|key Tutorial|key FullScreen|watch sessions - $one"
	want="$want|key Overview|watch accounts - none|key Settings|key Sessions|watch sessions - none|key Refresh|key Tutorial"
	[ "$got" = "$want" ] || die "tablet：快捷键不对：${got}（应该是 ${want}）"
	say "tablet：快捷键试过了"
}

shots() { # shots [设备…]
	local d s a
	[ -f "$APK" ] || die "还没编过调试版的 APK：先 bash android/box.sh build"
	# 对不上就停在这里：out/shots 里上一次截的还没动
	s=$(src_sum) && a=$(apk_sum) || die "算不出源码、APK 的摘要"
	[ -f "$APK_FROM" ] && [ "$(cat "$APK_FROM")" = "$s $a" ] ||
		die "测试机上的调试版 APK 不是照这份检出现在的源码编的（别的检出编过，或者这份改了还没编）：先 bash android/box.sh build，或者直接跑 bash android/box.sh test"
	[ $# -gt 0 ] || set -- api37 api26 tablet
	rm -rf "$OUT/shots"
	mkdir -p "$OUT/shots"
	trap emu_down EXIT
	for d in "$@"; do shots_on "$d"; done
	say "截好了：$(cd "$OUT/shots" && ls | tr '\n' ' ')"
}

# ---- 发布（release）：编、签、验、开一次

release_sign() { # stdin 是 Mac 送来的签名钥匙（key_tar）：只解进不联网的临时容器的内存盘（容器删掉就没了），签好的放进 out/release/
	local in=$SRC/android/app/build/outputs/apk/release/app-release-unsigned.apk
	[ -f "$in" ] || die "没编出发布版的 APK"
	rm -rf "$OUT/release"
	mkdir -p "$OUT/release"
	# 对齐（-P 16：原生库按 16 KB 的页对齐），v2、v3 签名（最低支持 Android 8.0，不要 v1；v4 是另一个文件，不要）
	docker run --rm -i --network none --tmpfs /keys:rw,noexec,nosuid,size=1m,mode=0700 -v "$in":/in/unsigned.apk:ro \
		-v "$OUT/release":/out "$IMAGE" sh -euc '
			umask 077
			tar -C /keys -xf -
			bt=$(ls -d "$ANDROID_HOME"/build-tools/* | tail -n 1)
			"$bt/zipalign" -P 16 -f 4 /in/unsigned.apk /tmp/aligned.apk
			"$bt/apksigner" sign --key /keys/*.pk8 --cert /keys/*.x509.pem --v1-signing-enabled false --v2-signing-enabled true \
				--v3-signing-enabled true --v4-signing-enabled false --out /out/cca-android.apk /tmp/aligned.apk
		' || die "没签上"
	rm -f "$OUT/release/cca-android.apk.idsig"
}

release_verify() { # 签好的验一遍（另一个不联网的容器，没有钥匙）：签名、证书、对齐、包名、版本号、最低的系统版本、不是调试版、要的权限
	local f=$OUT/release/verify.txt v
	v=$(sed -n 's/^VERSION="\(.*\)"$/\1/p' "$SRC/cca")
	docker run --rm --network none -v "$OUT/release":/out:ro "$IMAGE" sh -euc '
		bt=$(ls -d "$ANDROID_HOME"/build-tools/* | tail -n 1)
		"$bt/apksigner" verify --print-certs --min-sdk-version 26 -v /out/cca-android.apk
		"$bt/zipalign" -c -P 16 4 /out/cca-android.apk && echo "zipalign ok"
		"$bt/aapt2" dump badging /out/cca-android.apk
	' >"$f" 2>&1 </dev/null || {
		tail -n 20 "$f" >&2
		die "签好的安装包没验过（测试机的 ${f}）"
	}
	local w
	local -a want=(
		'Verifies' 'Verified using v2 scheme (APK Signature Scheme v2): true' 'Verified using v3 scheme (APK Signature Scheme v3): true'
		'Number of signers: 1' "Signer #1 certificate SHA-256 digest: $CERT_SHA256" 'zipalign ok' "minSdkVersion:'26'"
	)
	for w in "${want[@]}"; do
		grep -qxF "$w" "$f" || die "签好的安装包不对：没有「${w}」（测试机的 ${f}）"
	done
	grep -q "^package: name='$PKG' versionCode='[1-9][0-9]*' versionName='$v' " "$f" || die "包名、版本号不对（应该是 ${PKG}、${v}；测试机的 ${f}）"
	! grep -q '^application-debuggable' "$f" || die "签好的是调试版"
	local got
	got=$(sed -n "s/^uses-permission: name='\([^']*\)'.*/\1/p" "$f" | LC_ALL=C sort | tr '\n' ' ')
	[ "${got% }" = "$APK_PERMISSIONS" ] ||
		die "签好的安装包要的权限是「${got% }」，和 APK_PERMISSIONS 不一样（依赖带进来的也算：先在 tests/android_kit.rs 的表里写清楚为什么）"
	say "验过了：v2、v3 签名，证书是钉住的那一张，${PKG} ${v}，要的权限和表里的一样"
}

release_smoke() { # 在刚开的 api37 里装上签好的、开一次：欢迎页；再经链接打开配对那一句（App 里认链接、不联网）。进程在、没崩，各截一张
	local link='cca-remote://pair?v=1&u=https%3A%2F%2Fexample.com&p=sha256%2F%2FAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA%3D&c=ABCD-EFGH-JKMN-PQRS&n=box'
	trap emu_down EXIT
	emu_up api37
	quiet
	emu install "$OUT/release/cca-android.apk" >/dev/null || die "签好的安装包装不上"
	emu shell am start -W -n "$PKG/.MainActivity" >/dev/null
	sleep 3
	release_alive welcome
	emu shell "am start -W -a android.intent.action.VIEW -d '$link'" >/dev/null
	sleep 2
	release_alive pair-confirm
	emu_down
	say "api37：签好的装上开过了（截图 api37-welcome.png、api37-pair-confirm.png）"
}

release_alive() { # release_alive 名字：App 的进程在、没崩（logcat 的 crash），截一张 out/release/api37-名字.png
	[ -n "$(emu shell pidof "$PKG" | tr -d '\r')" ] || die "api37：签好的 App 开了就没了（${1}）"
	! emu logcat -d -b crash | grep -q 'FATAL EXCEPTION' || die "api37：签好的 App 崩了（${1}）"
	emu exec-out screencap -p >"$OUT/release/api37-$1.png"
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
	local cmd=$1 rc=0 up
	shift
	mkdir -p "$DIR" "$OUT" "$LOGS"
	exec 9>"$DIR/.lock"
	if ! flock -n 9; then
		say "别的 box.sh 正在用测试机，等它用完（最多 $((LOCK_WAIT / 60)) 分钟）"
		flock -w "$LOCK_WAIT" 9 || die "别的 box.sh $((LOCK_WAIT / 60)) 分钟还没用完测试机（${DIR}/.lock）"
	fi
	tidy
	# 要交回 Mac 的（截图、端到端的结果、签好的安装包、生成的校验和）都在这一次里写到 stdout（先挪到 8 号上，Mac 那头原样存下来），别的字
	# 写到 stderr。写的时候锁还拿着（进程退出才放）：从同步、编、跑到交回去，中间别的 box.sh 进不来。另连一次来拿的话，那时锁已经放了
	case "$cmd" in
	build | gradle | image)
		unpack
		volumes
		image
		case "$cmd" in
		build) build "$@" ;;
		gradle) run_gradle "$@" ;;
		image) say "镜像：${IMAGE}" ;;
		esac
		;;
	deps)
		exec 8>&1 >&2
		unpack
		volumes
		image
		deps
		cat "$SRC/android/gradle/verification-metadata.xml" >&8
		;;
	e2e)
		exec 8>&1 >&2
		rm -rf "$OUT/e2e" && mkdir -p "$OUT/e2e" # 后面哪一步没成，交回去的都是这一次的（空的也是），不是上一次的
		# 没过也把结果交回去：放在子 shell 里跑（里面照旧一出错就停，模拟器照旧关掉），出来以后再打包
		set +e
		(
			set -e
			unpack
			volumes
			image
			e2e
		)
		rc=$?
		set -e
		tar -C "$OUT/e2e" -cf - . >&8
		[ "$rc" -eq 0 ] || exit 1
		;;
	test | shots)
		# shots 送来的源码只解到 in/（对一下 APK 是不是照它编的），不同步、不编
		exec 8>&1 >&2
		if [ "$cmd" = test ]; then unpack; else take; fi
		exec </dev/null
		volumes
		image
		[ "$cmd" != test ] || build
		shots "$@"
		tar -C "$OUT/shots" -cf - . >&8
		;;
	release)
		# 参数是 Mac 那头先送到 up/ 的那份源码的名字（读完就删）；stdin 是签名钥匙：挪到 7 号上，只有签名的容器读它，别的命令的 stdin
		# 都是 /dev/null，谁也读不走。编、签、验、装上开一次都在这一次里：编完到签，中间别的检出换不掉没签名的那一份
		up=${1:-}
		case "${up#src-}" in "$up" | '' | *[!A-Za-z0-9]*) die "release 要 Mac 那头先送上来的那份源码在 up/ 里的名字" ;; esac
		[ -f "$UP/$up" ] || die "送上来的源码不在了（${UP}/${up}）"
		exec 7<&0 8>&1 </dev/null >&2
		rm -rf "$OUT/release" "$SRC/android/app/build/outputs/apk/release"
		unpack <"$UP/$up"
		rm -f "$UP/$up"
		volumes
		image
		build :kit:test :app:testDebugUnitTest :app:assembleRelease
		release_sign <&7
		exec 7<&-
		release_verify
		release_smoke
		sha256sum <"$OUT/release/cca-android.apk" | cut -c1-64 >"$OUT/release/cca-android.apk.sha256" # Mac 那头拿回去以后对一遍
		# 没签名的那一份用完就删：还分两次连的旧 box.sh 编完、排在这一次后面再签的话，签不到这一份
		rm -rf "$SRC/android/app/build/outputs/apk/release"
		tar -C "$OUT/release" -cf - . >&8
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
