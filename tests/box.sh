#!/bin/bash
# 回归里不要 macOS 的那一半（suite 的用例）在测试机上编、跑（docs/dev/rust.md「测试机」）。tests/regress.sh 默认经它把这一半交给
# 测试机，自己接着跑各节；连不上测试机、CCA_REGRESS_BOX=off（release.sh 就这样）时都在这台 Mac 上跑。测试机和 Android 的是同一台
#（android/box.sh）：地址、钥匙在环境变量里，或者主检出根目录的 .env（只认这几行，不当脚本执行）：
#   CCA_BOX=root@192.0.2.10           连哪台（要能用 docker）；没写就用 CCA_ANDROID_BOX
#   CCA_BOX_SSH_KEY=~/.ssh/某把钥匙      可以不写：没写用 CCA_ANDROID_SSH_KEY，再没有照 ssh 自己的配置
# 测试机上只动这几样：目录 /srv/cca-regress，名字以 cca-regress 开头的镜像、卷、容器（clean 全删掉）。一份检出一个子目录（检出的
# 路径的摘要）和一个放编出来的卷（编过的接着用）；同一份检出同时只跑一个（锁），下载的依赖各份共用一个卷
#
# 用法：bash tests/box.sh 命令
#   check                   连得上、能用 docker 就退出 0，不然 1（回归开头问它）
#   suite 结果目录 几份       同步源码（git ls-files 列的：跟踪的和没被忽略的），在容器里编辅助程序、cca-test、suite（Linux 的，
#                           --profile kit），把这几份同时跑（CCA_BOX_JOBS 个，默认 32）。几份的文件一行一份：名字<TAB>模块<TAB>用例 用例…
#                          （没写用例是整个模块）。每一份的结果、记录放进 结果目录/名字/（results.tsv、<模块>.log、timing.tsv，
#                           和这台 Mac 上 cca-test regress 跑的一样）。退出码：0 跑完了（过没过看结果），3 编不出来，别的是没跑成
#   cargo 参数…              同步源码，在容器里的 cli/ 下运行 cargo 参数…，输出照原样打出来，退出码是 cargo 的。Linux 那一半的 clippy：
#                           cargo clippy --workspace --all-targets --locked --target x86_64-unknown-linux-musl -- -D warnings
#   image                   照 tests/box/Dockerfile 和 cli/rust-toolchain.toml 建镜像（名字跟着两份的摘要变，有了就不建，以前的删掉）
#   status                  测试机上属于这里的东西
#   clean                   全删掉（下次重新建镜像、下载依赖、从头编）
# 时限：容器里的（suite、cargo）最多跑 CCA_BOX_TIMEOUT 秒（默认 600，0 是不限），到了先 TERM、30 秒后 KILL，退出码 124（KILL 的是 137）。
# 这台 Mac 这一头没了（ssh 断了、box.sh 被停了），那头 5 秒内停掉容器：没人收结果了，别一直占着这份检出的锁
set -euo pipefail

DIR=/srv/cca-regress        # 测试机上的目录
CARGO_VOL=cca-regress-cargo # 下载的依赖（crates.io 的）
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
LIMIT=${CCA_BOX_TIMEOUT:-600} # 容器里的最多跑几秒（0 是不限）：比等锁的一刻钟短，卡住的那一次停了，排着等锁的还等得到

say() { printf '%s\n' "$*" >&2; }
die() {
	say "box.sh：$*"
	exit 4
}
usage() { awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "${BASH_SOURCE[0]}" >&2; }
case "$LIMIT" in *[!0-9]*) die "CCA_BOX_TIMEOUT 要写秒数（整数，0 是不限），现在是 ${LIMIT}" ;; esac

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

ssh_setup() { # ssh_setup [连接的时限]
	local key
	BOX=$(conf CCA_BOX)
	[ -n "$BOX" ] || BOX=$(conf CCA_ANDROID_BOX)
	[ -n "$BOX" ] || die "不知道测试机是哪台：设 CCA_BOX=用户@地址，或者写进主检出根目录的 .env（docs/dev/rust.md「测试机」）"
	SSHO=(-o BatchMode=yes -o ConnectTimeout="${1:-10}" -o ServerAliveInterval=30)
	key=$(conf CCA_BOX_SSH_KEY)
	[ -n "$key" ] || key=$(conf CCA_ANDROID_SSH_KEY)
	case "$key" in "~/"*) key=$HOME/${key#"~/"} ;; esac
	[ -z "$key" ] || SSHO+=(-i "$key" -o IdentitiesOnly=yes)
}

on_box() { ssh "${SSHO[@]}" "$BOX" "$@"; }

sources() { # 要送过去的打成 tar 写到 stdout：git ls-files 列的（跟踪的、没被忽略的新文件；删掉了还没提交的不要），改动时间照原样（那头 cargo 照它认哪些没变）。
	# 在不在照仓库根看：在 cli/ 下运行（bash ../tests/box.sh cargo …）也一样
	local mac=()
	[ "$(uname)" != Darwin ] || mac=(--no-mac-metadata --no-xattrs)
	(cd "$ROOT" && git ls-files -z -co --exclude-standard | perl -0 -ne 'chomp; print "$_\0" if -e') |
		COPYFILE_DISABLE=1 tar -C "$ROOT" ${mac[@]+"${mac[@]}"} --null -T - -cf -
}

key() { printf '%s' "$ROOT" | shasum -a 256 | cut -c1-12; } # 这份检出在测试机上的名字

synced() { # synced 那头接着运行的命令：一次 ssh，送源码过去、解开、同步到编的目录（源码里就有这个脚本），再运行它。同一份检出一次一个（锁）
	sources | on_box "set -e; d=$DIR/$(key); mkdir -p \$d; exec 9>\$d/.lock; flock -w 900 9 || { echo '别的回归一刻钟还没用完测试机上的这一份' >&2; exit 4; }
		rm -rf \$d/in; mkdir -p \$d/in \$d/src; tar -C \$d/in --no-same-owner -xf -; cat >/dev/null
		[ -f \$d/in/tests/box.sh ] || { echo '送过来的源码不全（没有 tests/box.sh）：测试机上的那一份没动' >&2; exit 4; }
		rsync -a --delete \$d/in/ \$d/src/; export CCA_BOX_TIMEOUT=$LIMIT; $1"
}

suite() { # suite 结果目录 几份
	local out=$1 parts=$2 back rc
	[ -s "$parts" ] || die "没有要跑的（$parts 是空的）"
	ssh_setup
	back=$(mktemp -d "${TMPDIR:-/tmp}/cca-box.XXXXXX")
	# 那头跑它的那一半；stdout 是拿回来的 tar
	synced "exec bash \$d/src/tests/box.sh --on-box suite $(key) ${CCA_BOX_JOBS:-32} $(base64 <"$parts" | tr -d '\n')" >"$back/back.tar" || {
		rc=$?
		rm -rf "$back"
		say "测试机上没跑成（ssh 的退出码 ${rc}）"
		exit 4
	}
	mkdir -p "$out" "$back/x"
	tar -C "$back/x" -xf "$back/back.tar" || {
		rm -rf "$back"
		die "测试机送回来的结果解不开"
	}
	rc=$(cat "$back/x/rc" 2>/dev/null || echo 4)
	[ "$rc" != 3 ] || tail -n 40 "$back/x/build.log" >&2
	[ ! -s "$back/x/run.log" ] || sed 's/^/  （测试机）/' "$back/x/run.log" >&2
	[ ! -d "$back/x/parts" ] || cp -R "$back/x/parts/." "$out/"
	rm -rf "$back"
	return "$rc"
}

cargo_cmd() { # cargo_cmd 参数…：在测试机的容器里运行 cargo 参数…（参数 NUL 隔开再 base64 送过去，带空格、引号的照原样）
	local rc=0
	[ $# -gt 0 ] || {
		usage
		exit 2
	}
	ssh_setup
	synced "exec bash \$d/src/tests/box.sh --on-box cargo $(key) $(printf '%s\0' "$@" | base64 | tr -d '\n')" || rc=$?
	[ "$rc" != 255 ] || say "测试机上没跑成（ssh 的退出码 255）"
	return "$rc"
}

# ---- 测试机这一头（box.sh --on-box 命令 …：Mac 那头经 ssh 调） ----

image() { # 照 src 里的两份定镜像的名字（SHA-256 的前 12 位），没有就建；以前的 cca-regress:* 删掉。设 IMAGE
	local src=$1 ctx log old
	IMAGE=cca-regress:$(cat "$src/tests/box/Dockerfile" "$src/cli/rust-toolchain.toml" | sha256sum | cut -c1-12)
	if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
		ctx=$(mktemp -d /tmp/cca-regress-image.XXXXXX)
		cp "$src/tests/box/Dockerfile" "$src/cli/rust-toolchain.toml" "$ctx/"
		log=$DIR/image-${IMAGE#*:}.log
		say "建镜像 ${IMAGE}（头一次要下载 Rust 的镜像和工具链，几分钟；日志在测试机的 ${log}）"
		docker build --progress=plain -t "$IMAGE" "$ctx" >"$log" 2>&1 </dev/null || {
			rm -rf "$ctx"
			tail -n 30 "$log" >&2
			die "镜像没建成"
		}
		rm -rf "$ctx"
	fi
	for old in $(docker images --format '{{.Repository}}:{{.Tag}}' --filter 'reference=cca-regress:*'); do
		[ "$old" = "$IMAGE" ] || docker rmi "$old" >/dev/null 2>&1 || true
	done
}

cpus() { # 容器最多用几个核
	local n
	n=$(nproc)
	[ "$n" -le 48 ] || n=48
	printf '%s' "$n"
}

container() { # container 名字 挂成 /out 的目录 命令…：在这份检出的容器里（cli/ 下）运行命令。/src 是源码，/target 编出来的、/cargo 下载的依赖（卷）
	local key=$1 out=$2 vol=cca-regress-target-$1 v
	shift 2
	for v in "$vol" "$CARGO_VOL"; do docker volume inspect "$v" >/dev/null 2>&1 || docker volume create "$v" >/dev/null; done
	chown -R 1000:1000 "$DIR/$key/src" "$out" # 容器里用 uid 1000 跑
	docker rm -f "cca-regress-$key" >/dev/null 2>&1 || true # 上一次被打断留下的
	# CARGO_PROFILE_KIT_DEBUG=0：不带调试信息。Linux 上调试信息编在程序里，辅助程序有 87 MB，hub_deploy 把它当服务端程序打进安装脚本，
	# 超过 64 MiB 的解不开；也编得快些。panic 说的文件和行照样有。suite、cargo 两样都带着（一样的设置才接着用编过的）。
	# CC_、AR_…_musl：Linux 那一半的 clippy 照 CLAUDE.md 用 musl 的目标，ring 的 C 代码用这里的 gcc 编（容器里没有 musl-gcc；只查代码、不链接）
	# timeout：到了时限给它那一组进程（cargo、测试程序和它们起的）先 TERM、30 秒后 KILL；0 是不限
	docker run --rm --init --name "cca-regress-$key" --user 1000:1000 --cpus "$(cpus)" --memory 64g \
		--tmpfs /tmp:rw,exec,size=64g -v "$DIR/$key/src":/src -v "$vol":/target -v "$CARGO_VOL":/cargo -v "$out":/out \
		-e HOME=/tmp/home -e CCA_BOX_JOBS="${CCA_BOX_JOBS:-32}" -e CARGO_PROFILE_KIT_DEBUG=0 \
		-e CC_x86_64_unknown_linux_musl=gcc -e AR_x86_64_unknown_linux_musl=ar -w /src/cli "$IMAGE" timeout -k 30 "$LIMIT" "$@" </dev/null
}

guarded() { # guarded 名字 挂成 /out 的目录 命令…：照 container 跑，另外看着两样。这台 Mac 那一头没了（ssh 断了、那头的 box.sh
	# 被停了：本来的父进程，也就是 sshd 的会话没了），5 秒内停掉容器：没人收结果了，别一直占着这份检出的锁（卡住的用例会占到时限）。
	# 看着的那个进程不拿锁、不拿 ssh 的输出（不然 ssh 一直等它），跑完了就停掉它：留着的话下一次同名的容器会被它停掉
	local name=cca-regress-$1 parent=$PPID t0=$SECONDS rc=0 guard
	(while kill -0 "$parent" 2>/dev/null; do sleep 5; done; docker rm -f "$name" >/dev/null 2>&1 || true) </dev/null >/dev/null 2>&1 9>&- &
	guard=$!
	container "$@" || rc=$?
	kill "$guard" 2>/dev/null || true
	case "$rc" in
	124 | 137)
		[ "$LIMIT" -eq 0 ] || [ $((SECONDS - t0)) -lt "$LIMIT" ] ||
			say "box.sh：容器里跑了 ${LIMIT} 秒还没完，停掉了：多半是有用例卡住（cargo test 跑了 60 秒以上的会说出名字）。要更久设 CCA_BOX_TIMEOUT=秒数，0 是不限"
		;;
	esac
	return "$rc"
}

on_box_suite() { # on_box_suite 名字 同时跑几份 几份（base64）
	local key=$1 out=$DIR/$1/out rc=0
	rm -rf "$out"
	mkdir -p "$out/parts"
	printf '%s' "$3" | base64 -d >"$out/parts.txt"
	image "$DIR/$key/src" >"$out/run.log" 2>&1 || {
		echo 4 >"$out/rc"
		tar -C "$out" -cf - .
		return 0
	}
	CCA_BOX_JOBS=$2 guarded "$key" "$out" bash /src/tests/box.sh --in-container >>"$out/run.log" 2>&1 || rc=$?
	echo "$rc" >"$out/rc"
	tar -C "$out" -cf - .
}

on_box_cargo() { # on_box_cargo 名字 参数（NUL 隔开再 base64）
	local key=$1 out=$DIR/$1/out-cargo
	image "$DIR/$key/src"
	rm -rf "$out"
	mkdir -p "$out"
	guarded "$key" "$out" bash /src/tests/box.sh --in-container-cargo "$2"
}

status() {
	echo "== 目录"
	ls -la "$DIR" 2>/dev/null || echo "（没有 $DIR）"
	echo "== 镜像"
	docker images --format '{{.Repository}}:{{.Tag}} {{.Size}}' --filter 'reference=cca-regress:*'
	echo "== 卷"
	docker volume ls --format '{{.Name}}' | grep '^cca-regress' || true
	echo "== 容器"
	docker ps -a --format '{{.Names}} {{.Status}}' | grep '^cca-regress' || true
}

clean() {
	local c
	for c in $(docker ps -aq --filter 'name=^cca-regress'); do docker rm -f "$c" >/dev/null 2>&1 || true; done
	for c in $(docker images -q --filter 'reference=cca-regress:*'); do docker rmi -f "$c" >/dev/null 2>&1 || true; done
	for c in $(docker volume ls -q | grep '^cca-regress' || true); do docker volume rm "$c" >/dev/null 2>&1 || true; done
	rm -rf "$DIR"
	say "测试机上属于这里的都删掉了"
}

# ---- 容器里（box.sh --in-container：上面的 docker run 起的） ----

in_container() {
	local ks
	mkdir -p /tmp/home /tmp/suite
	cargo build --profile kit --locked -p cca-core -p cca-tests --bin cca-core --bin cca-test --test suite \
		--message-format=json-render-diagnostics >/tmp/build.json 2>/out/build.log || {
		echo "编不出来（Linux 的那一份；最后几行在 build.log）"
		exit 3
	}
	ks=$(sed -n 's/.*"kind":\["test"\][^}]*"name":"suite".*"executable":"\([^"]*\)".*/\1/p' /tmp/build.json | tail -n 1)
	[ -n "$ks" ] && [ -x "$ks" ] || {
		echo "找不到编出来的 suite" >>/out/build.log
		exit 3
	}
	export KS=$ks CCA_HELPER=/target/kit/cca-core CCA_TEST_BIN=/target/kit/cca-test CCA_REPO=/src CCA_SUITE_TMP=/tmp/suite
	tr '\n' '\0' </out/parts.txt | xargs -0 -r -P "${CCA_BOX_JOBS:-32}" -n 1 bash /src/tests/box.sh --part
}

in_container_cargo() { # in_container_cargo 参数（NUL 隔开再 base64）
	local args=() a
	mkdir -p /tmp/home
	while IFS= read -r -d '' a; do args+=("$a"); done < <(printf '%s' "$1" | base64 -d)
	exec cargo "${args[@]}"
}

part() { # part 一行（名字<TAB>模块<TAB>用例 用例…）：跑这一份，和这台 Mac 上 cca-test regress 跑一份的写法一样
	local name module cases d c sel=()
	IFS=$'\t' read -r name module cases <<<"$1"
	d=/out/parts/$name
	mkdir -p "$d"
	for c in $cases; do sel+=("$module::$c\$"); done
	"$KS" --setsid --jobs 1 --module "$module" ${sel[@]+"${sel[@]}"} --results "$d/results.tsv" --logs "$d" >"$d/suite.out" 2>&1 || true
}

case "${1:-}" in
check)
	ssh_setup 5
	on_box 'docker info >/dev/null 2>&1 && command -v rsync >/dev/null && command -v flock >/dev/null' </dev/null
	;;
suite)
	[ $# -eq 3 ] || {
		usage
		exit 2
	}
	suite "$2" "$3"
	;;
cargo)
	shift
	cargo_cmd "$@"
	;;
image | status | clean)
	ssh_setup
	on_box "mkdir -p $DIR && cat > $DIR/box.sh.new && mv $DIR/box.sh.new $DIR/box.sh" <"${BASH_SOURCE[0]}"
	if [ "$1" = image ]; then
		synced "bash $DIR/box.sh --on-box image $(key)"
	else
		on_box "bash $DIR/box.sh --on-box $1" </dev/null
	fi
	;;
--on-box)
	shift
	case "$1" in
	suite) on_box_suite "$2" "$3" "$4" ;;
	cargo) on_box_cargo "$2" "$3" ;;
	image) image "$DIR/$2/src" ;;
	status) status ;;
	clean) clean ;;
	*) exit 2 ;;
	esac
	;;
--in-container) in_container ;;
--in-container-cargo) in_container_cargo "$2" ;;
--part) part "$2" ;;
*)
	usage
	exit 2
	;;
esac
