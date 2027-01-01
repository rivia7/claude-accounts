#!/bin/bash
# 测试沙箱：假 HOME、假路由器根目录、假命令、假 GitHub Releases（不联网，不运行任何下载来的二进制）
set -e
T="$1"
rm -rf "$T"; mkdir -p "$T"/{bin,rbin,home/.local/bin,risk}
# 这台 Mac 的时区（CCA_LOCALTIME，辅助程序的 system_local_tz）：和假的出口检测回的一样，打开浏览器、App 前的比对平常都对得上，在哪台机器上跑都一样
ln -s /usr/share/zoneinfo/America/Los_Angeles "$T/localtime"
# 系统的语言（打开前比对读它当浏览器、App 的语言）：英语，出口在哪里都对得上
mkdir -p "$T/home/Library/Preferences"
cat > "$T/home/Library/Preferences/.GlobalPreferences.plist" <<'S'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>AppleLanguages</key><array><string>en-US</string></array></dict></plist>
S
R="$T/router"; mkdir -p "$R"/etc/{openclash/config,openclash/custom,openclash/core,init.d,crontabs,dropbear} "$R"/root/.ssh "$R"/tmp

# --- 假 ~/.claude 与 ~/.claude.json
H="$T/home"; C="$H/.claude"
mkdir -p "$C"/projects/-p1/memory "$C"/skills/s1 "$C"/plugins "$C"/sessions "$C"/statsig "$C"/state
echo "# global instructions" > "$C/CLAUDE.md"
echo '{"model":"opus","theme":"dark"}' > "$C/settings.json"
printf '%s\n' '{"display":"old 1"}' '{"display":"old 2"}' > "$C/history.jsonl"
echo "master memory" > "$C/projects/-p1/memory/MEMORY.md"
echo "skill" > "$C/skills/s1/SKILL.md"
echo '{"pid":1}' > "$C/sessions/1.json"
cat > "$H/.claude.json" <<'J'
{"numStartups": 5, "hasCompletedOnboarding": true,
 "oauthAccount": {"emailAddress": "default@example.com"},
 "projects": {"/p1": {"hasTrustDialogAccepted": true, "allowedTools": ["Bash(ls)"]}},
 "mcpServers": {"m1": {"command": "x"}}, "cachedGrowthBookFeatures": {"f": 1}}
J

# --- 假路由器（节点与真实路由器同名）
cat > "$R/etc/openclash/config/custom.yaml" <<'Y'
port: 7890
socks-port: 7891
redir-port: 7892
mixed-port: 7893
tproxy-port: 7895
allow-lan: true
external-controller: 0.0.0.0:9090
secret: 'test-secret'
authentication:
  - "user:pass"
dns:
  enable: true
  listen: 0.0.0.0:7874
proxies:
  - {name: US-A, type: ss, server: 192.0.2.1, port: 8388, cipher: aes-128-gcm, password: x}
  - {name: US-B, type: ss, server: 192.0.2.2, port: 8388, cipher: aes-128-gcm, password: x}
  - {name: US-C, type: ss, server: 192.0.2.3, port: 8388, cipher: aes-128-gcm, password: x}
  - {name: US-D, type: ss, server: 192.0.2.4, port: 8388, cipher: aes-128-gcm, password: x}
  - {name: HK-A, type: ss, server: 192.0.2.5, port: 8388, cipher: aes-128-gcm, password: x}
proxy-groups:
  - {name: "🚀 节点选择", type: select, proxies: [US-A, US-B]}
rules:
  - MATCH,🚀 节点选择
Y
cp "$R/etc/openclash/config/custom.yaml" "$R/etc/openclash/custom.yaml"
cat > "$R/etc/openclash/custom/openclash_custom_overwrite.sh" <<'O'
#!/bin/sh
. /usr/share/openclash/ruby.sh
. /usr/share/openclash/log.sh

LOG_OUT "Tip: Start Running Custom Overwrite Scripts..."
LOG_FILE="/tmp/openclash.log"
CONFIG_FILE="$1"

exit 0
O
printf '%s' "$(cat "$R/etc/openclash/custom/openclash_custom_overwrite.sh")" > "$R/etc/openclash/custom/ow.tmp" && mv "$R/etc/openclash/custom/ow.tmp" "$R/etc/openclash/custom/openclash_custom_overwrite.sh"
cp "$R/etc/openclash/custom/openclash_custom_overwrite.sh" "$T/pristine_overwrite.sh"
printf '%s\n' '/root/.ssh/' > "$R/etc/sysupgrade.conf"
printf '7890\n7891\n7892\n7893\n7895\n9090\n' > "$R/listening"
printf '#!/bin/sh\necho "cron $1" >> "%s/router.log"\n' "$T" > "$R/etc/init.d/cron"
# 假的 mihomo 内核（只管 -t 校验）：有 router/core_fail 时一律不通过；router/core_reject 里写着一段文字时，
# 要校验的配置里有它就不通过（模拟这台路由器的内核不认参考配置里的某个节点）
fake_core() {
	cat <<C
#!/bin/sh
echo "$1 \$*" >> "$T/router.log"
[ -f "$T/router/core_fail" ] && { echo "level=error msg=parse config error"; exit 1; }
f=""; p=""; for a in "\$@"; do [ "\$p" = -f ] && f="\$a"; p="\$a"; done
[ -f "$T/router/core_reject" ] && [ -n "\$f" ] && grep -qF "\$(cat "$T/router/core_reject")" "\$f" && { echo "level=error msg=proxy 3: unsupport proxy type"; exit 1; }
exit 0
C
}
fake_core 'CORE SAFE_PATHS=$SAFE_PATHS' > "$R/etc/openclash/clash"
chmod +x "$R/etc/init.d/cron" "$R/etc/openclash/clash"

# --- 路由器侧假命令（rbin）
printf '#!/bin/sh\nexec /bin/dash "$@"\n' > "$T/rbin/sh"
# OpenWrt 默认的 busybox 没有 cksum（真实路由器上遇到过）：假路由器上也没有，路由器端脚本用了就测得出来
printf '#!/bin/sh\necho "cksum: not found" >&2\nexit 127\n' > "$T/rbin/cksum"
cat > "$T/rbin/uci" <<'S'
#!/bin/sh
case "$*" in
	*"get openclash.config.config_path"*) echo /etc/openclash/config/custom.yaml ;;
	*"get openclash.config.cn_port"*) echo 9090 ;;
	*"get openclash.config.dashboard_password"*) echo test-secret ;;
esac
S
# 假的 OpenClash 重启：按 OpenClash 自己的配置重新生成运行配置，跑 cca 的钩子（真实路由器上由覆写脚本调用），再让内核加载
cat > "$R/etc/init.d/openclash" <<'S'
#!/bin/sh
[ "$1" = restart ] || exit 0
R="$CCA_T/router"; RCF="$R/etc/openclash/custom.yaml"
cp "$R/etc/openclash/config/custom.yaml" "$RCF"
CCA_ROOT="$R" /bin/dash "$R/etc/cca/cca-router.sh" hook "$RCF"
CCA_FAKE_RESTART=1 "$CCA_T/rbin/curl" -s -X PUT --data "{\"path\":\"$RCF\"}" http://127.0.0.1:9090/configs >/dev/null
S
chmod +x "$R/etc/init.d/openclash"

# --- 假的 ShellCrash（juewuy/ShellCrash 1.9）：模板放在 $T/shellcrash，ShellCrash 那一节测试才拷进路由器根目录
S="$T/shellcrash"; mkdir -p "$S"/etc/ShellCrash/{configs,yamls,task} "$S"/etc/rc.d "$S"/tmp/ShellCrash
printf '%s\n' 'alias crash="ash /etc/ShellCrash/menu.sh"' 'export CRASHDIR="/etc/ShellCrash"' > "$S/etc/profile"
: > "$S/etc/rc.d/S99shellcrash"
printf '%s\n' '#ShellCrash配置文件，不明勿动！' 'crashcore=meta' 'secret=test-secret' 'redir_mod=混合模式' > "$S/etc/ShellCrash/configs/ShellCrash.cfg"
printf '%s\n' 'TMPDIR=/tmp/ShellCrash' 'BINDIR=/etc/ShellCrash' 'COMMAND="$TMPDIR/CrashCore -d $BINDIR -f $TMPDIR/config.yaml"' > "$S/etc/ShellCrash/configs/command.env"
{
	printf '%s\n' 'port: 7890' 'socks-port: 7891' 'allow-lan: true' 'mode: Rule' 'external-controller: :9090' 'proxies:'
	for n in US-A:1 US-B:2 US-C:3 US-D:4 HK-A:5; do
		printf '  - name: %s\n    type: ss\n    server: 192.0.2.%s\n    port: 8388\n    cipher: aes-128-gcm\n    password: x\n' "${n%%:*}" "${n##*:}"
	done
	printf '%s\n' 'proxy-groups:' '  - name: Proxy' '    type: select' '    proxies:' '      - US-A' '      - US-B' 'rules:' '  - MATCH,Proxy'
} > "$S/etc/ShellCrash/yamls/config.yaml"
# ShellCrash 的自定义节点：启动时才接到节点后面（# 后面是要加进的策略组），cca 用不上
echo '- {name: SC-X, type: ss, server: 192.0.2.9, port: 8388, cipher: aes-128-gcm, password: x} #Proxy' > "$S/etc/ShellCrash/yamls/proxies.yaml"
printf '#!/bin/sh\necho "TASK $*" >> "%s/router.log"\n' "$T" > "$S/etc/ShellCrash/task/task.sh"
echo '$CRASHDIR/task/task.sh 201 启动前测试任务' > "$S/etc/ShellCrash/task/bfstart"   # 用户自己的启动前任务
fake_core SCCORE > "$S/tmp/ShellCrash/CrashCore"
# start.sh restart|start 像真的一样：先 source task/bfstart（cca 的钩子在这里把 $core_config 换成插好端口池的副本），
# 再按 ShellCrash 的做法把订阅配置按顶格的键拆成几段、和它自己的设置拼成运行配置：自定义节点接在节点那段后面；
# 有 router/sc_vmess 时像它的 meta_listeners 一样追加一个两格缩进的入站。拼好的读不出来记 SCBAD。最后让（假的）内核加载
cat > "$S/etc/ShellCrash/start.sh" <<'S'
#!/bin/sh
case "$1" in start|restart) ;; *) exit 0 ;; esac
R="$CCA_T/router"; CRASHDIR="$R/etc/ShellCrash"; TMPDIR="$R/tmp/ShellCrash"; BINDIR="$CRASHDIR"
mkdir -p "$TMPDIR"
core_config="$CRASHDIR/yamls/config.yaml"
[ -s "$CRASHDIR/task/bfstart" ] && . "$CRASHDIR/task/bfstart"
echo "$core_config" > "$CCA_T/sc_core_config"
{
	printf 'mixed-port: 7890\nredir-port: 7892\ntproxy-port: 7893\nallow-lan: true\nexternal-controller: :9999\nsecret: test-secret\n'
	for s in proxies proxy-groups rules listeners; do
		sed -n "/^$s:/,/^[a-z]/{ /^[a-z]/d; p; }" "$core_config" > "$TMPDIR/$s.part"
		if [ "$s" = proxies ] && [ -s "$CRASHDIR/yamls/proxies.yaml" ]; then
			sp=$(grep -E '^ *- ' "$TMPDIR/$s.part" | head -n 1 | sed 's/-.*//')
			sed -e '/^#/d' -e "s/^ *- /$sp- /" -e 's/#.*/ #自定义代理/' "$CRASHDIR/yamls/proxies.yaml" >> "$TMPDIR/$s.part"
		fi
		[ "$s" = listeners ] && [ -f "$R/sc_vmess" ] && printf '  - name: "vmess-in"\n    type: vmess\n    port: 7999\n    listen:\n    users:\n      - uuid: 00000000-0000-4000-8000-000000000000\n        alterId: 0\n' >> "$TMPDIR/$s.part"
		[ -s "$TMPDIR/$s.part" ] && { echo "$s:"; cat "$TMPDIR/$s.part"; }
		rm -f "$TMPDIR/$s.part"
	done
} > "$TMPDIR/config.yaml"
ruby -ryaml -e 'c = YAML.load_file(ARGV[0]); exit(c.is_a?(Hash) && (c["listeners"] || []).all? { |l| l.is_a?(Hash) } ? 0 : 1)' "$TMPDIR/config.yaml" 2>/dev/null || echo SCBAD >> "$CCA_T/router.log"
ln -sf "$TMPDIR/config.yaml" "$BINDIR/config.yaml"
CCA_FAKE_RESTART=1 "$CCA_T/rbin/curl" -s -X PUT --data "{\"path\":\"$BINDIR/config.yaml\"}" http://127.0.0.1:9999/configs >/dev/null
S
# 下一版（GitHub 上的 dev 分支）的启动脚本：启动前的任务文件在 $TASKCFGDIR（configs/task/）里，别的一样。测试里"升级"时拿它换掉 start.sh
awk '$0 == "[ -s \"$CRASHDIR/task/bfstart\" ] && . \"$CRASHDIR/task/bfstart\"" { print "TASKCFGDIR=\"$CRASHDIR\"/configs/task"; print "[ -s \"$TASKCFGDIR\"/bfstart ] && . \"$TASKCFGDIR\"/bfstart"; next } { print }' \
	"$S/etc/ShellCrash/start.sh" > "$S/etc/ShellCrash/start.next.sh"
grep -q 'TASKCFGDIR"/bfstart' "$S/etc/ShellCrash/start.next.sh"   # set -e：没换成功就让 setup 失败
chmod +x "$S/etc/ShellCrash/start.sh" "$S/etc/ShellCrash/start.next.sh" "$S/etc/ShellCrash/task/task.sh" "$S/tmp/ShellCrash/CrashCore"
# 在跑的内核进程名写在 router/core 里（默认 OpenClash 的 clash；ShellCrash 的叫 CrashCore）；router/stopped 时都不在跑
cat > "$T/rbin/pidof" <<'S'
#!/bin/sh
[ -f "$CCA_T/router/stopped" ] && exit 1
[ "$1" = "$(cat "$CCA_T/router/core" 2>/dev/null || echo clash)" ] || exit 1
echo 4242
S
cat > "$T/rbin/netstat" <<'S'
#!/bin/sh
echo "Proto Recv-Q Send-Q Local Address Foreign Address State"
while read -r p; do echo "tcp 0 0 0.0.0.0:$p 0.0.0.0:* LISTEN"; done < "$CCA_T/router/listening"
S
cat > "$T/rbin/curl" <<'S'
#!/bin/bash
# 假的 mihomo 控制接口：PUT /configs（重载）、GET/PUT /proxies/<组>（读/切换选中节点），选中状态存在 router/sel/<组>。
# 和真的一样要密钥（运行配置里的 secret，也是 uci 的 dashboard_password）：密钥不对回 401
case "$*" in "-q --parallel "*|"-q -K -") CF_AT=router exec "$CCA_T/cfcurl" "$@" ;; esac   # cca relay speedtest 的测速脚本
method=GET; data=""; url=""; out=""; prev=""; auth=""
for a in "$@"; do
	case "$prev" in -X) method="$a" ;; --data) data="$a" ;; -o) out="$a" ;; -H) case "$a" in "Authorization: Bearer "*) auth="${a#Authorization: Bearer }" ;; esac ;; esac
	case "$a" in http*) url="$a" ;; esac
	prev="$a"
done
case "$url" in
	*/configs*|*/proxies/*)
		if [ -z "${CCA_FAKE_RESTART:-}" ] && [ "$auth" != test-secret ]; then
			[ -n "$out" ] && printf '{"message":"Unauthorized"}' > "$out"; printf 401; exit 0
		fi ;;
esac
RCF="$CCA_T/router/etc/openclash/custom.yaml"; SELD="$CCA_T/router/sel"; mkdir -p "$SELD" "$CCA_T/router/members"
# 在跑的是 ShellCrash 的内核时：运行配置在 /tmp/ShellCrash；和真的 mihomo 一样只肯重载主目录（-d /etc/ShellCrash）里的文件
SCK=""; [ "$(cat "$CCA_T/router/core" 2>/dev/null)" = CrashCore ] && { SCK=1; RCF="$CCA_T/router/tmp/ShellCrash/config.yaml"; }
CORE="$CCA_T/router/core.yaml"   # 内核加载的那份配置（运行配置文件被删了，内核里的组照样在）
emit() { [ -n "$out" ] && printf '%s' "$2" > "$out"; printf '%s' "$1"; }
case "$url" in
  *"/configs"|*"/configs?force=true")
    # reload_reject：明确拒绝（400，不生效）；reload_noop：断开且不生效；reload_drop：断开但生效（像真实路由器超时）
    # CCA_FAKE_RESTART：假的 OpenClash 重启让内核加载新生成的运行配置（记成 RESTART，不算重载）
    if [ -z "${CCA_FAKE_RESTART:-}" ] && [ -f "$CCA_T/router/reload_reject" ]; then echo "RELOAD rejected" >> "$CCA_T/router.log"; emit 400 '{"message":"bad"}'; exit 22; fi
    if [ -z "${CCA_FAKE_RESTART:-}" ] && [ -f "$CCA_T/router/reload_noop" ]; then echo "RELOAD dropped-noop" >> "$CCA_T/router.log"; printf 000; exit 28; fi
    path=$(printf '%s' "$data" | sed -n 's/^{"path":"\(.*\)"}$/\1/p')
    if [ -n "$SCK" ]; then case "$path" in "$CCA_T/router/etc/ShellCrash/"*) ;; *)
      echo "UNSAFE_PATH $path" >> "$CCA_T/router.log"; emit 400 "{\"message\":\"path is not subpath of home directory or SAFE_PATHS: $path\"}"; exit 0 ;; esac; fi
    cp "$path" "$CORE"
    ruby -ryaml -e '
      c = YAML.load_file(ARGV[0]) || {}
      File.write(ARGV[1], ([c["port"], c["socks-port"], c["redir-port"], c["mixed-port"], c["tproxy-port"], 9090] + (c["listeners"] || []).map { |l| l["port"] }).compact.map { |p| "#{p}\n" }.join)
      Dir.glob(File.join(ARGV[2], "CCA-*")).each { |f| File.delete(f) }
      all = (c["proxies"] || []) + (c["proxy-groups"] || [])
      File.write(File.join(ARGV[3], "known"), (all.map { |x| x["name"] } + %w[DIRECT REJECT]).map { |n| "#{n}\n" }.join)
      (c["proxy-groups"] || []).each do |g|
        next unless g["name"].to_s.start_with?("CCA-")
        File.write(File.join(ARGV[2], g["name"]), g["proxies"][0])
        File.write(File.join(ARGV[3], "members", g["name"]), g["proxies"].map { |m| "\"#{m}\"" }.join(","))
      end' "$path" "$CCA_T/router/listening" "$SELD" "$CCA_T/router"
    if [ -n "${CCA_FAKE_RESTART:-}" ]; then echo "RESTART" >> "$CCA_T/router.log"; emit 204 ""; exit 0; fi
    # reload_conflict_once：模拟真实路由器上旧入站占着 7901——第一次重载时 7901 绑定失败，再重载才绑上
    if [ -f "$CCA_T/router/reload_conflict_once" ]; then rm -f "$CCA_T/router/reload_conflict_once"; grep -vx 7901 "$CCA_T/router/listening" > "$CCA_T/router/l.tmp"; mv "$CCA_T/router/l.tmp" "$CCA_T/router/listening"; echo "RELOAD conflict-7901" >> "$CCA_T/router.log"; emit 204 ""; exit 0; fi
    if [ -f "$CCA_T/router/reload_drop" ]; then echo "RELOAD dropped-but-applied" >> "$CCA_T/router.log"; printf 000; exit 28; fi
    echo "RELOAD" >> "$CCA_T/router.log"
    emit 204 "" ;;
  */proxies/*/delay\?*)   # 测延迟（cca relay test）：router/delay/<名字> 里写着几毫秒（- 是不通），没写是 120；内核加载的配置里没有它是 404
    g="${url##*/proxies/}"; g="${g%%/delay*}"
    grep -qxF "$g" "$CCA_T/router/known" 2>/dev/null || { emit 404 '{"message":"resource not found"}'; exit 0; }
    echo "DELAY $g" >> "$CCA_T/router.log"
    d=$(cat "$CCA_T/router/delay/$g" 2>/dev/null || echo 120)
    if [ "$d" = - ]; then d='{"message":"Timeout"}'; else d="{\"delay\":$d}"; fi
    if [ -n "$out" ]; then emit 200 "$d"; else printf '%s' "$d"; fi ;;   # 没写 -o：像真的 curl 那样打到 stdout
  */proxies/*)
    g="${url##*/proxies/}"; f="$SELD/$g"
    [ -f "$f" ] || { emit 404 '{"message":"resource not found"}'; exit 0; }
    if [ "$method" = PUT ]; then
      name=$(printf '%s' "$data" | sed -n 's/^{"name":"\(.*\)"}$/\1/p')
      # 组成员按运行配置文件判断（文件被删了时按内核加载的那份）。kernel_stale：内核还是按旧配置在跑（文件重新生成过、
      # 内核没重新加载，真实路由器上遇到过），按内核加载的那份判断
      mf="$RCF"; { [ -f "$RCF" ] && [ ! -f "$CCA_T/router/kernel_stale" ]; } || mf="$CORE"
      if ruby -ryaml -e 'c = YAML.load_file(ARGV[0]); g = (c["proxy-groups"] || []).find { |x| x["name"] == ARGV[1] }; exit((g && g["proxies"].include?(ARGV[2])) ? 0 : 1)' "$mf" "$g" "$name"; then
        printf '%s' "$name" > "$f"; echo "SELECT $g $name" >> "$CCA_T/router.log"; emit 204 ""
      else emit 400 '{"message":"Selector update error: proxy not exist"}'; fi
    else
      emit 200 "{\"all\":[$(cat "$CCA_T/router/members/$g" 2>/dev/null)],\"name\":\"$g\",\"type\":\"Selector\",\"now\":\"$(cat "$f")\"}"
    fi ;;
  *) exec /usr/bin/curl "$@" ;;
esac
S

# --- Mac 侧假命令（bin）
cat > "$T/bin/ssh" <<'S'
#!/bin/bash
[ "${1:-}" = -V ] && { echo "OpenSSH_9.9p2, LibreSSL 3.3.6" >&2; exit 0; }   # 安装时查版本（ssh-keygen -Y 要 8.1）
args=("$@"); i=0; n=${#args[@]}
while [ $i -lt $n ]; do
	case "${args[$i]}" in
		-O) echo "ssh -O ${args[$((i+1))]}" >> "$CCA_T/ssh.log"; exit 0 ;;
		-i|-p|-o|-l|-F|-c|-m|-b|-e|-L|-R|-D|-W|-S|-J) i=$((i+2)) ;;
		-*) i=$((i+1)) ;;
		*) break ;;
	esac
done
dest="${args[$i]}"; i=$((i+1)); cmd="${args[*]:$i}"
echo "SSH $dest :: $cmd" >> "$CCA_T/ssh.log"
# Team 的同步服务器的一键部署（11b3d）：hubbox 是 cca-test hub-box 建的假服务器（tests/kit/hubbox.rs；$CCA_T/hubbox：目录当根，假 systemctl
# 起安装脚本放上去的那一份服务端程序：app/cca-core team-server），命令交给它的 enter（stdin 是安装脚本；$CCA_T/hubbox/ssh_denied 时登录不了）。-G 说它在 127.0.0.1。
# $CCA_T/hubbox/password 在时不认这台 Mac 的密钥、只认这个密码：像真的 ssh 一样经 SSH_ASKPASS 取（每次连接一次，ASKPASS 和它在哪个目录记在 ssh.log）。
# 每次的命令行和环境记在 ssh.env（查密码不在里面）。nohub 是解析不了的主机名
case "$dest" in
	hubbox|*@hubbox)
		{ printf 'ARGV'; printf ' %s' "${args[@]}"; printf '\n'; env; } >> "$CCA_T/ssh.env"
		case " ${args[*]} " in *" -G "*) printf 'user root\nhostname 127.0.0.1\nport 22\n'; exit 0 ;; esac
		if [ -f "$CCA_T/hubbox/password" ]; then
			case " ${args[*]} " in
				*" PubkeyAuthentication=no "*)
					if [ "${SSH_ASKPASS_REQUIRE:-}" != force ] || [ -z "${SSH_ASKPASS:-}" ]; then echo "$dest: Permission denied (no askpass)." >&2; exit 255; fi
					pw=$("$SSH_ASKPASS"); echo "ASKPASS rc=$? dir=${SSH_ASKPASS%/*}" >> "$CCA_T/ssh.log"
					[ "$pw" = "$(cat "$CCA_T/hubbox/password")" ] || { echo "$dest: Permission denied (publickey,password)." >&2; exit 255; } ;;
				*) echo "$dest: Permission denied (publickey,password)." >&2; exit 255 ;;
			esac
		fi
		exec "$CCA_T/hubbox/enter" "$cmd" ;;
	# 挂着 iPhone 的控机（10f2.ios）：和真的 sshd 一样把命令交给登录 shell（macOS 是 zsh）的 -c，环境只有非交互 SSH 的那几个；swipt 只在它自己的
	# PATH 里（$CCA_T/swiptmac/bin）。每次的命令行记在 ssh.env。$CCA_T/hub_hold 在时，看手机画面的那一段（ios_remote.rs 的 REMOTE_PERL_BRIDGE）
	# 连不过去、等着：控机应得慢。$CCA_T/ssh_first 在时像第一次连上它：说一声记下了它的主机密钥（只说一次）
	swiptmac|*@swiptmac)
		[ ! -f "$CCA_T/ssh_first" ] || { rm -f "$CCA_T/ssh_first"; echo "Warning: Permanently added '$dest' (ED25519) to the list of known hosts." >&2; }
		case "$cmd" in *"use IO::Socket::INET;"*) while [ -f "$CCA_T/hub_hold" ]; do sleep 0.05; done ;; esac
		{ printf 'ARGV'; printf ' [%s]' "${args[@]}"; printf '\n'; } >> "$CCA_T/ssh.env"
		exec env -i HOME="$CCA_T/swiptmac" LANG=en_US.UTF-8 PATH="$CCA_T/swiptmac/bin:/usr/bin:/bin:/usr/sbin:/sbin" CCA_T="$CCA_T" /bin/zsh -c "$cmd" ;;
	nohub|*@nohub)
		case " ${args[*]} " in *" -G "*) printf 'user root\nhostname nohub\nport 22\n'; exit 0 ;; esac
		echo "ssh: Could not resolve hostname nohub: nodename nor servname provided, or not known" >&2; exit 255 ;;
	# 本机：回归里 Team 的服务器在 127.0.0.1，删除 Team 照部署的默认猜的是 root@127.0.0.1——连不上，绝不能落到下面路由器的假命令里
	# （那里是 /bin/dash 直接运行：卸载用的安装脚本会在这台 Mac 上跑）
	127.0.0.1|*@127.0.0.1|localhost|*@localhost)
		case " ${args[*]} " in *" -G "*) printf 'user root\nhostname 127.0.0.1\nport 22\n'; exit 0 ;; esac
		echo "ssh: connect to host 127.0.0.1 port 22: Connection refused" >&2; exit 255 ;;
esac
# 出门在外（$CCA_T/away）：连不上路由器（$CCA_T/vpn 时经 ZeroTier、VPN 连得上）
[ -f "$CCA_T/away" ] && [ ! -f "$CCA_T/vpn" ] && { echo "ssh: connect to host $dest port 22: Operation timed out" >&2; exit 255; }
# 路由器上还没装公钥（$CCA_T/router_needs_password 里是密码）：密钥登录被拒；提问会话的密码登录像真的 ssh 一样经 SSH_ASKPASS 取密码，
# 对了才算装上公钥（删掉这个文件）。askpass 第二次读不到东西，不会卡住（$CCA_T/askpass_twice 时读两次，模拟 ssh 问了两遍）
if [ -f "$CCA_T/router_needs_password" ]; then
	case " ${args[*]} " in
		*PubkeyAuthentication=no*)
			if [ "${SSH_ASKPASS_REQUIRE:-}" != force ] || [ -z "${SSH_ASKPASS:-}" ]; then echo "$dest: Permission denied (no askpass)." >&2; exit 255; fi
			pw=$("$SSH_ASKPASS"); rc=$?
			echo "ASKPASS rc=$rc" >> "$CCA_T/ssh.log"
			[ ! -f "$CCA_T/askpass_twice" ] || { "$SSH_ASKPASS" >/dev/null; echo "ASKPASS2 rc=$?" >> "$CCA_T/ssh.log"; }
			[ "$pw" = "$(cat "$CCA_T/router_needs_password")" ] || { echo "$dest: Permission denied (publickey,password)." >&2; exit 255; }
			rm -f "$CCA_T/router_needs_password" ;;
		*BatchMode=yes*) echo "$dest: Permission denied (publickey)." >&2; exit 255 ;;
	esac
fi
[ -n "$cmd" ] || exit 0
if [ -f "$CCA_T/ssh_fail_uninstall" ]; then case "$cmd" in *uninstall*) echo "ssh: Connection refused" >&2; exit 255 ;; esac; fi
# 像真的 ssh 一样把 stdin 读走（cca 在 while … <<< 循环里调用 ssh 又没加 </dev/null 时，会吞掉循环后面的输入）。
# 只读普通文件（bash 3.2 的 here-string 就是）：终端、管道不碰，免得测试卡住
case "$cmd" in "sh -s"*|*uninstall*|*authorized_keys*) ;; *) [ -f /dev/stdin ] && cat > /dev/null ;; esac
exec env CCA_ROOT="$CCA_T/router" CCA_WAIT=2 HOME="$CCA_T/router/root" PATH="$CCA_T/rbin:$PATH" /bin/dash -c "$cmd"
S
cat > "$T/bin/nc" <<'S'
#!/bin/bash
# 127.0.0.1：假内置代理内核（core/up 时）、辅助安装的临时内核（core_install/up 时）、实测 Team 节点的临时内核（core_test/up 时）的监听端口；
# 节点的服务器（cca team node test 直连它的端口）：$CCA_T/tcp_open 里有「主机 端口」这一行的连得上；
# 路由器：出门在外（$CCA_T/away）时连不上，平时 SSH 端口 22 连得上。$CCA_T/vpn 时模拟在外面经 ZeroTier、VPN 也连得到家里的路由器：
# 不绑定网卡的照样连得上，绑定物理网卡（-b，cca 认出去路由器的路由走虚拟网卡时）的连不上。探路由器的命令行记在 nc.log
port="${@: -1}"; host="${@: -2:1}"; bound=""
for a in "$@"; do [ "$a" = -b ] && bound=1; done
case "$host" in
	127.0.0.1) { [ -f "$CCA_T/core/up" ] && grep -qx "$port" "$CCA_T/core/listening"; } ||
		{ [ -f "$CCA_T/core_install/up" ] && grep -qx "$port" "$CCA_T/core_install/listening"; } ||
		{ [ -f "$CCA_T/core_test/up" ] && grep -qx "$port" "$CCA_T/core_test/listening"; } ;;
	*) echo "NC $*" >> "$CCA_T/nc.log"
		grep -qxF "$host $port" "$CCA_T/tcp_open" 2>/dev/null && exit 0
		if [ -f "$CCA_T/away" ]; then [ -f "$CCA_T/vpn" ] && [ -z "$bound" ] || exit 1; fi
		[ "$port" = 22 ] && exit 0; grep -qx "$port" "$CCA_T/router/listening" ;;
esac
S
# 路由表（cca 认去路由器、去节点的路由走不走虚拟网卡）：假 route 只认 route -n get 地址：$CCA_T/route_if/<地址> 里写着网卡就走它
# （模拟 ZeroTier、VPN 的路由）；$CCA_T/tun 在时（模拟别的程序开着 TUN）去公网地址（文档用的、私有的网段以外）的走 utun9；其余走 en0。
# 假 netstat -rn -f inet：默认路由在 en0（$CCA_T/tun 时再加一条 utun9 的；$CCA_T/netstat.txt 在时照它）。
# 假 ipconfig getpacket 网卡：DHCP 给的 DNS 是 $CCA_T/dhcp_dns 里的（逗号隔开），默认 192.0.2.53
cat > "$T/bin/route" <<'S'
#!/bin/bash
[ "$1" = -n ] && shift
[ "$1" = get ] || exit 1
shift; case "$1" in -inet|-inet6) shift ;; esac
[ -n "$1" ] || exit 1
a="$1"
if [ -f "$CCA_T/route_if/$a" ]; then i=$(cat "$CCA_T/route_if/$a")
elif [ -f "$CCA_T/tun" ]; then
	case "$a" in default|127.*|10.*|192.168.*|192.0.2.*|198.51.100.*|203.0.113.*) i=en0 ;; *) i=utun9 ;; esac
else i=en0; fi
printf '   route to: %s\ndestination: default\n       mask: default\n    gateway: 192.0.2.1\n  interface: %s\n      flags: <UP,GATEWAY,DONE,STATIC,PRCLONING,GLOBAL>\n' "$a" "$i"
S
cat > "$T/bin/netstat" <<'S'
#!/bin/bash
[ "$*" = "-rn -f inet" ] || exit 1
[ -f "$CCA_T/netstat.txt" ] && exec cat "$CCA_T/netstat.txt"
printf 'Routing tables\n\nInternet:\nDestination        Gateway            Flags               Netif Expire\n'
[ -f "$CCA_T/tun" ] && printf 'default            link#30            UCSg                utun9       \n'
printf 'default            192.0.2.1          UGScg                 en0       \n'
printf '127                127.0.0.1          UCS                   lo0       \n'
S
cat > "$T/bin/ipconfig" <<'S'
#!/bin/bash
[ "$1" = getpacket ] && [ -n "$2" ] || exit 1
printf 'op = BOOTREPLY\nyiaddr = 192.0.2.77\ndomain_name_server (ip_mult): {%s}\nend (none):\n' "$(cat "$CCA_T/dhcp_dns" 2>/dev/null || echo 192.0.2.53)"
S
# 系统配的 DNS（cca 只在内置代理要绑定物理网卡时看它，见 PY 的 core_dns；run 带着 CCA_RESOLV_CONF 指向它，不读真的 /etc/resolv.conf）
printf 'nameserver 192.0.2.53\n' > "$T/resolv.conf"
# claude.ai trace：出口 IP = 203.0.113.(端口-7900)，7903 故意与 7901 同出口；iprisk：默认干净，可按 IP 放 risk/<ip>.json 覆盖
cat > "$T/bin/curl" <<'S'
#!/bin/bash
case "$*" in "-q --parallel "*|"-q -K -") CF_AT=local exec "$CCA_T/cfcurl" "$@" ;; esac   # cca relay speedtest 的测速脚本
proxy=""; prev=""; url=""; out=""; sock=""; method=GET; data=""; cfg=""; wfmt=""
for a in "$@"; do
	case "$prev" in -x) proxy="$a" ;; -o) out="$a" ;; -w) wfmt="$a" ;; --unix-socket) sock="$a" ;; -X) method="$a" ;; --data|--data-binary) data="$a" ;; -K|--config) cfg="$a" ;; esac
	case "$a" in http*) url="$a";; esac; prev="$a"
done
printf '%s\n' "$*" >> "$CCA_T/curl.argv"   # 每次的命令行（查凭证从不出现在命令行里：Team 的邀请链接）
# 假的内置代理内核的控制接口（socket 名是 cca-core-*.sock）：状态在 $CCA_T/core（假 mihomo 起来时建 up；cca-test core-load 读配置，
# 写 listening、groups/、sel/，控制接口的 socket 记在 sock）；PUT /configs 只认主目录（home）里的配置文件
if [ -n "$sock" ]; then
	case "$sock" in */cca-core-*.sock)
		CD="$CCA_T/core"; reply() { printf '%s\n%s' "$2" "$1"; }
		[ -f "$CD/up" ] && [ "$sock" = "$(cat "$CD/sock" 2>/dev/null)" ] || { printf '\n000'; exit 7; }
		path="${url#http://localhost}"
		case "$method $path" in
			"GET /version") reply 200 '{"meta":true,"version":"v1.19.33"}' ;;
			"GET /logs?level=warning") cat "$CD/logs" 2>/dev/null; exec -a "$CCA_T/fake_logs" sleep 20 ;;   # 内核的日志（一行一个 JSON）：像真的一样一直开着，等 cca 停掉它（回归按 $CCA_T/fake_logs 找，别的程序的 sleep 不算）
			"PUT /configs?force=true")
				p=$(printf '%s' "$data" | sed -n 's/^{"path":"\(.*\)"}$/\1/p')
				case "$p" in "$(cat "$CD/home")"/*) ;; *) reply 400 '{"message":"path is not subpath of home directory"}'; exit 0 ;; esac
				if err=$("$CCA_T/cca-test" core-load "$p" 2>&1); then echo RELOAD >> "$CD/core.log"; reply 204 ""
				else echo "RELOAD failed: $err" >> "$CD/core.log"; reply 400 "{\"message\":\"$err\"}"; fi ;;
			"GET /proxies/"*/delay\?*)   # 测延迟：core/delay/<名字> 里写着几毫秒（- 是不通），没写是 120；配置里没有它是 404
				g="${path#/proxies/}"; g="${g%%/delay*}"
				grep -qxF "$g" "$CD/known" 2>/dev/null || { reply 404 '{"message":"resource not found"}'; exit 0; }
				echo "DELAY $g" >> "$CD/core.log"
				d=$(cat "$CD/delay/$g" 2>/dev/null || echo 120)
				if [ "$d" = - ]; then reply 504 '{"message":"Timeout"}'; else reply 200 "{\"delay\":$d}"; fi ;;
			"GET /proxies/"*)
				g="${path#/proxies/}"
				[ -f "$CD/groups/$g" ] || { reply 404 '{"message":"resource not found"}'; exit 0; }
				reply 200 "{\"all\":[$(sed 's/.*/"&"/' "$CD/groups/$g" | paste -sd, -)],\"name\":\"$g\",\"type\":\"Selector\",\"now\":\"$(cat "$CD/sel/$g")\"}" ;;
			"PUT /proxies/"*)
				g="${path#/proxies/}"; name=$(printf '%s' "$data" | sed -n 's/^{"name":"\(.*\)"}$/\1/p')
				if [ -f "$CD/groups/$g" ] && grep -qx "$name" "$CD/groups/$g"; then
					printf '%s' "$name" > "$CD/sel/$g"; echo "SELECT $g $name" >> "$CD/core.log"; reply 204 ""
				else reply 400 '{"message":"Selector update error: proxy not exist"}'; fi ;;
			*) reply 404 '{"message":"not found"}' ;;
		esac
		exit 0 ;;
	esac
fi
# 假的 GitHub Releases：$CCA_T/gh/latest 是最新版本号，$CCA_T/gh/v<版本>/ 下是发布文件；其它 GitHub 地址一律失败（不联网）
case "$url" in
	https://github.com/rivia7/claude-accounts/releases/latest/download/*)
		asset="${url##*/}"; v=$(cat "$CCA_T/gh/latest" 2>/dev/null)
		echo "GH latest-get $asset" >> "$CCA_T/gh.log"
		[ -f "$CCA_T/gh/v$v/$asset" ] || exit 22
		cp "$CCA_T/gh/v$v/$asset" "$out"
		exit 0 ;;
	https://github.com/rivia7/claude-accounts/releases/latest)
		echo "GH latest" >> "$CCA_T/gh.log"
		[ -f "$CCA_T/gh/latest" ] || exit 22
		printf 'https://github.com/rivia7/claude-accounts/releases/tag/v%s' "$(cat "$CCA_T/gh/latest")"
		exit 0 ;;
	https://github.com/rivia7/claude-accounts/releases/download/*)
		rel="${url#*/releases/download/}"
		echo "GH get $rel" >> "$CCA_T/gh.log"
		[ -f "$CCA_T/gh/$rel" ] || exit 22
		cp "$CCA_T/gh/$rel" "$out"
		exit 0 ;;
	https://github.com/MetaCubeX/mihomo/releases/download/*)   # 内置代理的内核：假的 mihomo（$CCA_T/mihomo/ 下，setup.sh 打包）
		f="${url##*/}"; echo "GH mihomo $f" >> "$CCA_T/gh.log"
		[ -f "$CCA_T/mihomo/$f" ] || exit 22
		cp "$CCA_T/mihomo/$f" "$out"
		exit 0 ;;
	https://api.github.com/repos/rivia7/claude-accounts/releases*)   # 最近的发布（cca update --check）：按 $CCA_T/gh/v<版本>/ 生成，
		# 测试版是 pre-release；更新说明取 v<版本>/notes（没有就是“cca 版本”）；gh_api_down 模拟连不上、被限流
		echo "GH releases" >> "$CCA_T/gh.log"
		[ ! -f "$CCA_T/gh_api_down" ] || exit 22
		"$CCA_T/cca-test" gh-releases "$CCA_T/gh" > "${out:-/dev/stdout}"
		exit 0 ;;
	https://api.github.com/repos/rivia7/cca|https://api.github.com/repos/rivia7/cca/*)
		# 私有版的仓库（cca update private，辅助程序的 private-release）：要令牌——-K - 从 stdin 读的配置里的 Authorization 头，和
		# $CCA_T/gh_priv/token 一样才认（不一样 401）；gh_priv_noaccess 模拟令牌对、看不到这个仓库（404），gh_priv_down 连不上。
		# 发布按 $CCA_T/gh_priv/v<版本>/ 生成（cca-test gh-releases），文件按编号取（gh-asset）。gh.log 记 GHP 路径 令牌对不对
		P="$CCA_T/gh_priv"; tok=""
		[ "$cfg" != - ] || tok=$(sed -n 's/^header = "Authorization: Bearer \(.*\)"$/\1/p')
		path="${url#https://api.github.com/repos/rivia7/cca}"
		good=bad; [ -n "$tok" ] && [ "$tok" = "$(cat "$P/token" 2>/dev/null)" ] && good=ok
		echo "GHP ${path:-/} $good" >> "$CCA_T/gh.log"
		[ ! -f "$CCA_T/gh_priv_down" ] || exit 7
		reply() { if [ -n "$out" ]; then printf '%s' "$2" > "$out"; else printf '%s' "$2"; fi; printf '\n%s' "$1"; }   # 像 -w '\n%{http_code}'
		[ $good = ok ] || { reply 401 '{"message":"Bad credentials"}'; exit 0; }
		[ ! -f "$CCA_T/gh_priv_noaccess" ] || { reply 404 '{"message":"Not Found"}'; exit 0; }
		case "$path" in
			'') reply 200 '{"full_name":"rivia7/cca","private":true}' ;;
			"/releases?"*) reply 200 "$("$CCA_T/cca-test" gh-releases "$P" --repo rivia7/cca)" ;;
			/releases/tags/*)
				if j=$("$CCA_T/cca-test" gh-releases "$P" --repo rivia7/cca --tag "${path#/releases/tags/}"); then reply 200 "$j"
				else reply 404 '{"message":"Not Found"}'; fi ;;
			/releases/assets/*)
				if f=$("$CCA_T/cca-test" gh-asset "$P" "${path#/releases/assets/}") && [ -n "$out" ]; then cp "$f" "$out"; printf '\n200'
				else reply 404 '{"message":"Not Found"}'; fi ;;
			*) reply 404 '{"message":"Not Found"}' ;;
		esac
		exit 0 ;;
	https://github.com/*|https://*.githubusercontent.com/*|https://api.github.com/*) echo "GH unexpected $url" >> "$CCA_T/gh.log"; exit 22 ;;
	https://claude.ai/install.sh|https://chatgpt.com/codex/install.sh|https://antigravity.google/cli/install.sh)
		# 官方安装脚本（辅助安装）：直连时 install_direct_down 模拟连不上；经代理时只认辅助安装的临时内核（core_install）开着的端口，
		# 记下经哪个节点（install.log 的 INSTALL-GET）。给的是 $CCA_T/fake_installer.sh（@T@、@N@ 换成沙箱和命令名）；
		# install_html 模拟拿到的是出错的网页
		case "$url" in *claude.ai*) n=claude ;; *chatgpt.com*) n=codex ;; *) n=agy ;; esac
		if [ -n "$proxy" ]; then
			p="${proxy##*:}"; ID="$CCA_T/core_install"
			[ -f "$ID/up" ] && grep -qx "$p" "$ID/listening" || { echo "INSTALL-GET $n refused:$p" >> "$CCA_T/install.log"; exit 7; }
			echo "INSTALL-GET $n via $(cat "$ID/sel/CCA-INSTALL")" >> "$CCA_T/install.log"
		else
			[ -f "$CCA_T/install_direct_down" ] && { echo "INSTALL-GET $n direct refused" >> "$CCA_T/install.log"; exit 7; }
			echo "INSTALL-GET $n direct" >> "$CCA_T/install.log"
		fi
		if [ -f "$CCA_T/install_html" ]; then printf '<html>blocked</html>\n' > "${out:-/dev/stdout}"
		else sed "s|@T@|$CCA_T|g; s|@N@|$n|g" "$CCA_T/fake_installer.sh" > "${out:-/dev/stdout}"; fi
		exit 0 ;;
	https://lm.ikale.io/data/*|https://cdn.jsdmirror.com/npm/lmfpd-data@latest/*)
		# 模型检测的参考数据（cca fingerprint）：lm-detector 的网站和它的镜像都从 $CCA_T/fpdata 给（cca-test fp-data 造的 bundle.json、chunks/）；
		# fp_down、fp_mirror_down 模拟连不上。fp.log 记 FP-GET 哪边 文件
		case "$url" in
			https://lm.ikale.io/*) side=main; f="${url#https://lm.ikale.io/data/}"; [ ! -f "$CCA_T/fp_down" ] || exit 7 ;;
			*) side=mirror; f="${url#https://cdn.jsdmirror.com/npm/lmfpd-data@latest/}"; [ ! -f "$CCA_T/fp_mirror_down" ] || exit 7 ;;
		esac
		echo "FP-GET $side $f" >> "$CCA_T/fp.log"
		[ -f "$CCA_T/fpdata/$f" ] || exit 22
		cat "$CCA_T/fpdata/$f" > "${out:-/dev/stdout}"
		exit 0 ;;
esac
if [ -n "$proxy" ]; then
	port="${proxy##*:}"; phost="${proxy#*://}"; phost="${phost%:*}"
	if [ "$phost" = 127.0.0.1 ] && [ -f "$CCA_T/core_test/up" ] && grep -qx "$port" "$CCA_T/core_test/listening"; then
		# 实测 Team 节点的临时内核（cca team node test）：入站直通节点（core_test/listeners/<端口> 记着入站名和节点）。$CCA_T/trace_down/<节点>
		# 在时连不上；$CCA_T/trace/<节点>/<网站> 里写着什么就回什么；默认：账号要用的服务看到 203.0.113.<100+入站的序号>，
		# www.cloudflare.com 看到服务器自己的 198.51.100.250
		IFS=$'\t' read -r lname node < "$CCA_T/core_test/listeners/$port"
		echo "CURL via test:$node $url" >> "$CCA_T/curl.log"
		[ -f "$CCA_T/trace_down/$node" ] && { echo "curl: (56) CONNECT tunnel failed, response 502" >&2; exit 56; }
		h="${url#https://}"; h="${h%%/*}"
		if [ -f "$CCA_T/trace/$node/$h" ]; then cat "$CCA_T/trace/$node/$h"
		elif [ "$h" = www.cloudflare.com ]; then printf 'fl=1\nip=198.51.100.250\nloc=US\ncolo=SJC\n'
		else printf 'fl=1\nip=203.0.113.%s\nloc=US\ncolo=SJC\n' "$((100 + ${lname#cca-test-}))"; fi
		exit 0
	fi
	if [ "$phost" = 127.0.0.1 ]; then   # 本机的端口（内置代理）：出口 IP 换成 198.51.100.x，选中 REJECT 时连接被拒
		if [ -f "$CCA_T/core/up" ] && grep -qx "$port" "$CCA_T/core/listening"; then LD="$CCA_T/core"
		else exit 7; fi
		s=$(cat "$LD/sel/CCA-$((port - 7900))" 2>/dev/null); [ -n "$s" ] && [ "$s" != REJECT ] || exit 56
		echo "CURL via local:$port $url" >> "$CCA_T/curl.log"; net=198.51.100
	else
		[ -f "$CCA_T/away" ] && [ ! -f "$CCA_T/vpn" ] && exit 7   # 在外面经 ZeroTier、VPN（$CCA_T/vpn）照样连得到路由器的端口
		grep -qx "$port" "$CCA_T/router/listening" || exit 7
		echo "CURL via :$port $url" >> "$CCA_T/curl.log"; net=203.0.113
	fi
	f="$CCA_T/trace_fail/$port"; n=$(cat "$f" 2>/dev/null)   # 这个端口的出口检测还要断开几次（每次减一）：1 是断了一下，9 是一直不通
	case "$url" in */cdn-cgi/trace) [ "${n:-0}" -le 0 ] || { echo $((n - 1)) > "$f"; exit 35; } ;; esac
	case "$url" in
		https://claude.ai/cdn-cgi/trace|https://chatgpt.com/cdn-cgi/trace|https://www.cloudflare.com/cdn-cgi/trace)   # 出口地区默认 US，$CCA_T/loc/<端口> 可以改（模拟节点跑到受限地区）
			last=$((port - 7900)); [ "$port" = 7903 ] && last=1
			printf 'fl=1\nip=%s.%s\nloc=%s\n' "$net" "$last" "$(cat "$CCA_T/loc/$port" 2>/dev/null || echo US)" ;;
		https://api*.example.com/*)   # 第三方 API 的接口：不带 key 访问回 401；$CCA_T/api_down 时连不上
			[ -f "$CCA_T/api_down" ] && { printf 000; exit 7; }
			printf 401 ;;
		https://ip.net.coffee/api/iprisk/*)
			ip="${url##*/}"
			if [ -f "$CCA_T/risk/$ip.json" ]; then cat "$CCA_T/risk/$ip.json"
			else printf '{"is_datacenter":false,"isResidential":true,"is_vpn":false,"is_proxy":false,"is_tor":false,"is_abuser":false,"asOrganization":"Example Networks","countryCode":"us","timezone":"America/Los_Angeles","trust_score":97}'; fi ;;
		https://*.d.ip.net.coffee/pixel.gif)   # DNS 泄露检测：一次性的子域名经哪个端口解析，记在 $CCA_T/dnsq/<token>
			tok="${url#https://}"; tok="${tok%%.d.ip.net.coffee/*}"; tok="${tok%-*}"
			mkdir -p "$CCA_T/dnsq"; echo "$port" > "$CCA_T/dnsq/$tok" ;;
		https://ip.net.coffee/api/dns/result/*)   # 来查这个 token 的解析器：$CCA_T/dns/<端口>（一行一个），默认是出口那边的 <网段>.53；dns_down 时连不上
			[ -f "$CCA_T/dns_down" ] && exit 7
			tok="${url##*/}"; p=$(cat "$CCA_T/dnsq/$tok" 2>/dev/null)
			if [ -z "$p" ]; then list=""; elif [ -f "$CCA_T/dns/$p" ]; then list=$(cat "$CCA_T/dns/$p"); else list="$net.53"; fi
			printf '{"token": "%s", "dns_servers": [%s]}' "$tok" "$(printf '%s\n' $list | sed '/^$/d; s/.*/"&"/' | paste -sd, -)" ;;
		https://ip.net.coffee/api/geoip/*)   # 归属地：$CCA_T/geo/<IP>.json，默认美国
			ip="${url##*/}"
			if [ -f "$CCA_T/geo/$ip.json" ]; then cat "$CCA_T/geo/$ip.json"
			else printf '{"country": "United States", "region": "", "city": "", "isp": "Example ISP", "country_code": "us"}'; fi ;;
		*) exit 6 ;;
	esac
	exit 0
fi
case "$url" in   # 直连的第三方 API 接口（不能落到下面真的 curl 上：测试不联网）
	https://api*.example.com/*)
		echo "CURL api direct $url" >> "$CCA_T/curl.log"
		[ -f "$CCA_T/api_down" ] && { printf 000; exit 7; }
		printf 401; exit 0 ;;
	https://ip.net.coffee/api/geoip/*)   # WebRTC 暴露的 IP 直连查归属地
		echo "CURL direct $url" >> "$CCA_T/curl.log"
		ip="${url##*/}"
		if [ -f "$CCA_T/geo/$ip.json" ]; then cat "$CCA_T/geo/$ip.json"
		else printf '{"country": "United States", "region": "", "city": "", "isp": "Example ISP", "country_code": "us"}'; fi
		exit 0 ;;
	https://*ip.net.coffee/*) echo "CURL direct $url" >> "$CCA_T/curl.log"; exit 7 ;;   # 别的 ip.net.coffee 接口不该直连
	https://cca.ccax.ai/*) echo "CURL commercial $url" >> "$CCA_T/curl.log"; exit 7 ;;   # 官方的授权网关：测试绝不连它（要用的自己起一个，带 CCA_COMMERCIAL_ENDPOINT）
	https://claude.ai/cdn-cgi/trace|https://chatgpt.com/cdn-cgi/trace|https://www.cloudflare.com/cdn-cgi/trace)
		# 直连的出口（服务器上安装时测能不能直连）：默认美国；direct_down 时连不上，direct_loc 里写地区代码时出口在那里
		echo "CURL direct $url" >> "$CCA_T/curl.log"
		[ -f "$CCA_T/direct_down" ] && exit 7
		printf 'fl=1\nip=192.0.2.200\nloc=%s\n' "$(cat "$CCA_T/direct_loc" 2>/dev/null || echo US)"
		exit 0 ;;
	http://*:9090/version|http://*:9999/version)   # cca 初始化时探局域网里有没有 Clash 路由器：$CCA_T/clash_router 里列着"地址:端口"的回 200+版本，别的连不上
		hp="${url#http://}"; hp="${hp%/version}"
		echo "CURL clash-probe $hp" >> "$CCA_T/curl.log"
		if [ -f "$CCA_T/clash_router" ] && grep -qxF "$hp" "$CCA_T/clash_router"; then printf '{"version":"1.19.0","meta":true}\n200'; exit 0; fi
		exit 7 ;;
esac
exec /usr/bin/curl "$@"
S
# 记下每次 env 的命令行参数（检查 key 从没出现在任何进程的命令行里），再交给真的 env
cat > "$T/bin/env" <<'S'
#!/bin/bash
printf -v line ' [%s]' "$@"; printf 'ENV%s\n' "$line" >> "$CCA_T/env.log"   # 一次写完：几个同时写的时候各行不会交错
exec /usr/bin/env "$@"
S
# 假的 crontab：用户的 crontab 存在 $CCA_T/crontab（没有这个文件就是还没有），绝不碰这台 Mac 上真的。内置代理的内核由 cca 在后台
# 托管时（macOS 26 以下，测试里用 CCA_GUI_OS 模拟）才会读写它
cat > "$T/bin/crontab" <<'S'
#!/bin/sh
case "$1" in
	-l) [ -f "$CCA_T/crontab" ] || { echo "crontab: no crontab for $(id -un)" >&2; exit 1; }; cat "$CCA_T/crontab" ;;
	-) cat > "$CCA_T/crontab" ;;
	*) echo "crontab: 测试里只支持 -l 和 -" >&2; exit 2 ;;
esac
S
chmod 755 "$T/bin/crontab"
# 假的剪贴板（不碰真的）：复制的内容写进 $CCA_T/clipboard，粘贴时从那里读。$CCA_T/pbcopy_linger 在时写完了再停那么多秒才退出
# （假的登录页一看到剪贴板里有了验证码就登录完了：登录总是在交验证码的中途结束）
printf '#!/bin/bash\ncat > "$CCA_T/clipboard"\n[ -f "$CCA_T/pbcopy_linger" ] && sleep "$(cat "$CCA_T/pbcopy_linger")"\nexit 0\n' > "$T/bin/pbcopy"
printf '#!/bin/bash\ncat "$CCA_T/clipboard" 2>/dev/null\n' > "$T/bin/pbpaste"
cat > "$T/bin/open" <<'S'
#!/bin/bash
printf -v line ' [%s]' "$@"; printf 'OPEN%s\n' "$line" >> "$CCA_T/open.log"
# 程序坞整理用的后台小 App（~/.cca/dock/cca-dock.app）：像 LaunchServices 那样在后台运行它，带上 --args 后面的参数
case " $* " in *"/cca-dock.app "*)
	app="" previous="" after=""; args=()
	for a in "$@"; do
		if [ -n "$after" ]; then args+=("$a"); continue; fi
		if [ "$a" = --args ]; then after=1; continue; fi
		[ "$previous" != -a ] || app="$a"
		previous="$a"
	done
	# 跑完（等到了、整理完，或者已经有一个在等这个进程号）记一笔 DOCK-APP-DONE 进程号：用例等它，不用干等。
	# --args 后面是 cca 的路径、进程号、App（原来中间还有一个 python3 的路径）
	( "$app/Contents/MacOS/cca-dock" "${args[@]}" </dev/null >/dev/null 2>&1; echo "DOCK-APP-DONE ${args[1]:-}" >> "$CCA_T/open.log" ) </dev/null >/dev/null 2>&1 &
	exit 0 ;;
esac
# 在后台打开界面 App（--args --core：内置代理要内核）：像 App 那样在后台运行 cca _core run（App 托管内核）；core/app_dead 时 App 起不来内核
case " $* " in *" --core "*) [ -f "$CCA_T/core/app_dead" ] || ( cca _core run >> "$CCA_T/core/app.log" 2>&1 </dev/null & ); exit 0 ;; esac
# 像 Chromium/Electron 一样在 --user-data-dir 里建资料（open_noprofile：模拟 Claude App 不认这个参数）；open 的 --env 是给实例的环境变量
# （记在第 5 行，假的 ps -E 接在命令行后面；Chrome 的不接：真的 Chrome 不让别的进程读它的环境）
app="" profile="" previous="" arguments="" args_started="" envs="" key="" strict=""
for a in "$@"; do
	[ -n "$args_started" ] || [ "$previous" != --env ] || { envs="${envs:+$envs }$a"; [ "${a#CCA_OS_CRYPT_PASSWORD_FILE=}" = "$a" ] || key="${a#*=}"; }
	[ -z "$args_started" ] || arguments="${arguments:+$arguments }$a"
	[ "$a" != --args ] || args_started=1
	[ "$previous" != -a ] || app="$a"
	case "$a" in
		--user-data-dir=*) profile="${a#--user-data-dir=}"; [ -f "$CCA_T/open_noprofile" ] || { mkdir -p "$profile"; : > "$profile/Local State"; } ;;
		--cca-password-file=*) strict="${a#*=}" ;;
	esac
	previous="$a"
done
# 浏览器和桌面 App 的运行证据在启动它的 shell 存活期间保留；lsof 不消费记录。
# app-owner 可在单个用例中延长寿命，验证后显式删除；真实 fakerun 交给系统 pgrep/lsof/ps。
case "$app" in
	"$CCA_T/Claude.app") name=Claude ;;
	"$CCA_T/ChatGPT.app") name=ChatGPT ;;
	"$CCA_T/Codex.app") name=Codex ;;
	"$CCA_T/Antigravity.app") name=Antigravity ;;
	*/CCA\ Chromium.app|*/Chromium.app) name=Chromium ;;
	*/Google\ Chrome.app|Google\ Chrome) name='Google Chrome' ;;
	*) exit 0 ;;
esac
# CCA-Chromium 拿 cca 给的密钥（补丁 012）：资料目录已经在用以后它过一会儿才读，读完自己删（oscrypt.log 记 taken）。那时候文件已经没有了：带着
# --cca-password-file 的不打开、自己退出（refused）；只有环境变量的改用它自己的一把接着开，存着的登录全丢（lost）。$CCA_T/oscrypt_stuck 在时它卡住了，等 cca
# 把文件删了才去读。已经开着的只是接过网址，不碰密钥；$CCA_T/browser_quits 在时，交网址的那一下它刚好退出了，由新起的这个来开
key="${strict:-$key}"
if [ -n "$key" ] && { [ -f "$CCA_T/browser_quits" ] || ! pgrep -f "/Contents/MacOS/$name .*--user-data-dir=$profile( |\$)" >/dev/null; }; then
	( i=0; while [ -f "$CCA_T/oscrypt_stuck" ] && [ -f "$key" ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i + 1)); done
	  sleep 0.3; if [ -f "$key" ]; then said=taken; rm -f "$key"; elif [ -n "$strict" ]; then said=refused; else said=lost; fi
	  echo "$said" >> "$CCA_T/oscrypt.log" ) </dev/null >/dev/null 2>&1 &
fi
# 用例放了 $CCA_T/app_real 时起一个真的进程（名字、参数和真的一样，做什么由它定）：cca 在后台等浏览器退出的那些要真的进程号。已经开着的不再起一份，
# 和真的一样只是把网址交给它
if [ -n "$profile" ] && [ -x "$CCA_T/app_real" ]; then
	/usr/bin/pgrep -f -- "/Contents/MacOS/$name .*--user-data-dir=$profile( |\$)" >/dev/null && exit 0
	while [ $# -gt 0 ] && [ "$1" != --args ]; do shift; done
	( shift; exec -a "$app/Contents/MacOS/$name" /bin/bash "$CCA_T/app_real" "$@" </dev/null >/dev/null 2>&1 ) &
	exit 0
fi
if [ -n "$profile" ] && [ ! -f "$CCA_T/open_noprofile" ]; then
	profile=$(cd "$profile" && pwd -P)
	mkdir -p "$CCA_T/app-open"
	owner="$PPID"
	[ ! -f "$CCA_T/app-owner" ] || owner=$(cat "$CCA_T/app-owner")
	pid=$((900000000 + owner))
	started=$(LC_ALL=C /bin/ps -o lstart= -p "$owner")
	printf '%s\n' "$owner" "$app/Contents/MacOS/$name $arguments" "$profile" "$started" "$envs" > "$CCA_T/app-open/$pid"
fi
S
# 程序坞：killall 只记一笔（不碰真的程序坞）；$CCA_T/dock_readd 里写着 App 时，像重启后的程序坞照 LaunchServices 的记录那样把它加回去一次。
# lsappinfo 回 $CCA_T/lsappinfo.txt（模拟 LaunchServices 还留着退出了的 App 的记录），每次调用记在 lsappinfo.log
cat > "$T/bin/killall" <<'S'
#!/bin/bash
echo "KILLALL $*" >> "$CCA_T/killall.log"
if [ -f "$CCA_T/dock_readd" ]; then   # 第二行写着 keep 时每次都加回去
	{ IFS= read -r a; IFS= read -r keep; } < "$CCA_T/dock_readd"
	[ "$keep" = keep ] || rm -f "$CCA_T/dock_readd"
	"$CCA_T/cca-test" dockpl "$CCA_T/dock/dock.plist" add "$a"
fi
exit 0
S
cat > "$T/bin/lsappinfo" <<'S'
#!/bin/bash
echo "LSAPPINFO $*" >> "$CCA_T/lsappinfo.log"
[ ! -f "$CCA_T/lsappinfo.txt" ] || cat "$CCA_T/lsappinfo.txt"
exit 0
S
# 程序坞的设置（测试里是 plist 文件，cca 直接读写它）：cca-test dockpl dock.plist set 最近使用的 [固定的] [show-recents]（JSON 里写 App 名，
# A:nobid 是不带 bundle id 的图标），get 列出最近使用的，add App 加一个
# python3（python 也是它）：cca、辅助程序、这里的假命令都不用 Python 了。沙箱的 PATH 最前面放一个记账的：谁调了就在 $T/python3.log 里
# 记一笔（谁调的、参数）、像没装一样失败（127）；回归最后有一条查这个文件是空的。只有「换代的更新」要真的（内嵌 Python 的旧版本
# 自己要它）：环境里带着 CCA_PY_REAL=1 时交给 PATH 上后面那个真的。记在哪照脚本自己的位置算，不靠环境变量（调它的人不一定带着 CCA_T）
cat > "$T/bin/python3" <<'S'
#!/bin/bash
me=$(cd "$(dirname "$0")" && pwd)
if [ "${CCA_PY_REAL:-}" = 1 ]; then
	IFS=:
	for d in $PATH; do
		[ "$d" = "$me" ] || [ ! -x "$d/python3" ] || exec "$d/python3" "$@"
	done
	exit 127
fi
echo "$(/bin/ps -o command= -p $PPID 2>/dev/null | cut -c1-200) :: python3 $*" >> "$me/../python3.log"
echo "python3: command not found" >&2
exit 127
S
chmod +x "$T/bin/python3"; ln -sf python3 "$T/bin/python"
# 假的 hdiutil：测试 CCA-Chromium 内核安装/热升级时（文件头 FAKE-CCA-CHROMIUM-DMG）直接构造带真实 Ad-hoc 签名与 Mach-O 的假挂载目录，其余透传系统 hdiutil
cat > "$T/bin/hdiutil" <<'S'
#!/bin/bash
if [ "${1:-}" = attach ] && [ "${4:-}" = -mountpoint ] && [ -f "${6:-}" ] && [ "$(head -c 21 "$6" 2>/dev/null)" = FAKE-CCA-CHROMIUM-DMG ]; then
	mnt="$5"; crv=$(awk '{print $2}' "$6")
	mkdir -p "$mnt"; : > "$mnt/.fake_dmg_mnt"
	"$CCA_T/cca-test" chromium-app "$mnt" "${crv:-159.0.8154.108}" >/dev/null || exit 1
	cp "$CCA_T/cca-test" "$mnt/CCA Chromium.app/Contents/MacOS/Chromium" || exit 1
	chmod 755 "$mnt/CCA Chromium.app/Contents/MacOS/Chromium"
	/usr/bin/codesign --force --sign - "$mnt/CCA Chromium.app" >/dev/null 2>&1 || exit 1
	exit 0
fi
if [ "${1:-}" = detach ] && [ -f "${2:-}/.fake_dmg_mnt" ]; then
	rm -rf "$2"
	exit 0
fi
exec /usr/bin/hdiutil "$@"
S
chmod 755 "$T/bin/hdiutil"
# defaults：真的不看 HOME（经系统的设置进程读写这个用户真的 ~/Library/Preferences），cca gui remove、cca restore 里的
# defaults delete local.cca.app 会把这台 Mac 上真的 cca App 的设置删掉。换成只记一笔的（$T/defaults.log），读什么都说没有
cat > "$T/bin/defaults" <<'S'
#!/bin/bash
printf '%s\n' "$*" >> "$CCA_T/defaults.log"
case "${1:-}" in read|read-type|export|find) exit 1 ;; esac
exit 0
S
cat > "$T/bin/pgrep" <<'S'
#!/bin/bash
if [ "$#" -eq 2 ] && [ "$1" = -f ]; then
	for record in "$CCA_T"/app-open/*; do
		[ -f "$record" ] || continue
		{ IFS= read -r owner; IFS= read -r command; } < "$record"
		if ! kill -0 "$owner" 2>/dev/null; then rm -f "$record"; continue; fi
		if printf '%s\n' "$command" | grep -Eq -- "$2"; then
			printf '%s\n' "${record##*/}"
			exit 0
		fi
	done
fi
exec /usr/bin/pgrep "$@"
S
cat > "$T/bin/lsof" <<'S'
#!/bin/bash
pids="" previous=""
for a in "$@"; do
	[ "$previous" != -p ] || pids="$a"
	previous="$a"
done
for record in "$CCA_T"/app-open/*; do
	[ -f "$record" ] || continue
	pid="${record##*/}"
	case ",$pids," in
		*",$pid,"*)
			{ IFS= read -r owner; IFS= read -r command; IFS= read -r profile; } < "$record"
				kill -0 "$owner" 2>/dev/null || { rm -f "$record"; exit 1; }
			printf 'p%s\nn%s/Local State\n' "$pid" "$profile"
			exit 0 ;;
	esac
done
exec /usr/sbin/lsof "$@"
S
cat > "$T/bin/ps" <<'S'
#!/bin/bash
# 开着的界面 App（cca 的 gui_copies 这样问）：只给沙箱里 gui_copies 写着的命令行，不看这台 Mac 上真的开着的
[ "$*" != '-xo command=' ] || { cat "$CCA_T/gui_copies" 2>/dev/null; exit 0; }
pids="" previous="" matched=""
for a in "$@"; do
	[ "$previous" != -p ] || pids="$a"
	previous="$a"
done
/bin/ps "$@" 2>/dev/null
rc=$?
for record in "$CCA_T"/app-open/*; do
	[ -f "$record" ] || continue
	{ IFS= read -r owner; IFS= read -r command; IFS= read -r profile; IFS= read -r started; IFS= read -r envs; } < "$record"
	if ! kill -0 "$owner" 2>/dev/null; then rm -f "$record"; continue; fi
	pid="${record##*/}"
	if [ -n "$pids" ]; then case ",$pids," in *",$pid,"*) ;; *) continue ;; esac; fi
	case "$*" in
		'-axo pid=') printf '%s\n' "$pid" ;;
		'-axo pid=,ppid=') printf '%s %s\n' "$pid" "$owner" ;;
		'-o pid=,lstart= -p '*) printf '%s %s\n' "$pid" "$started" ;;
		'-ww -o pid=,command= -p '*|'-axww -o pid=,command=') printf '%s %s\n' "$pid" "$command" ;;
		'-E -ww -o pid=,command= -p '*)   # ps -E：环境接在命令行后面。真的 Chrome / CCA-Chromium 读不到（ps -E 只给命令行，2026-12-04 实测），App 读得到
			case "$command" in *"/Contents/MacOS/Google Chrome "*|*"/Contents/MacOS/Chromium "*) envs="" ;; esac
			printf '%s %s%s\n' "$pid" "$command" "${envs:+ $envs}" ;;
		*) continue ;;
	esac
	matched=1
done
[ -z "$matched" ] || exit 0
exit "$rc"
S
cat > "$T/bin/osascript" <<'S'
#!/bin/bash
printf -v line ' [%s]' "$@"; [ "${1:-}" != - ] || line="$line"$'\n'"$(cat)"   # 一次写完：两条通知同时弹时各行不会交错
printf 'OSA%s\n' "$line" >> "$CCA_T/osascript.log"
# 画启动器图标（osascript -l JavaScript badge.js 原图标 输出 标识 颜色）：有 fake_icons 时只写一行（见下面的 sips）
[ "${1:-}" = -l ] && [ -f "$CCA_T/fake_icons" ] && [ "${3##*/}" = badge.js ] && { printf 'fake-png %s %s\n' "$6" "$7" > "$5"; exit 0; }
# 打开浏览器、App 前问的那个框（cca 的 ask_dialog：osascript -l JavaScript -e 脚本 cca-ask 标题 说明 按钮…）：不弹真的，按 $CCA_T/dialog 里写的
# 第几个按钮（0 是第一个）；没有这个文件时像弹不出来一样（SSH 里没有图形界面）
[ "${5:-}" = cca-ask ] && { cat "$CCA_T/dialog" 2>/dev/null; exit; }
[ "${1:-}" = -l ] && exec /usr/bin/osascript "$@"   # JavaScript（画启动器图标、切换窗口）交给真的 osascript
# 用管理员权限运行脚本（cca local udp：osascript -e 'on run argv' -e 'do shell script (item 1 of argv) … with administrator privileges'
# -e 'end run' 脚本 说明）：在沙箱里用当前用户照样跑（root 那边的位置 cca 已经换进沙箱，见 PY 的 udp_paths）。osa_cancel 时像在授权框里
# 点了取消；脚本失败时像真的一样报 execution error（stderr 的最后一行和退出码）
if [ "${2:-}" = 'on run argv' ] && [[ "${4:-}" == *'with administrator privileges'* ]]; then
	printf 'OSA-ADMIN %s\n%s\nOSA-END\n' "${8:-}" "$7" >> "$CCA_T/osascript.log"   # 说明和脚本（都是命令行上的：查里面没有密钥）
	[ ! -f "$CCA_T/osa_cancel" ] || { echo "0:180: execution error: User canceled. (-128)" >&2; exit 1; }
	out=$(/bin/sh -c "$7" 2>&1 </dev/null 3>&- 4>&- 5>&- 6>&- 7>&- 8>&- 9>&-); rc=$?
	[ $rc = 0 ] && exit 0
	echo "0:180: execution error: $(printf '%s\n' "$out" | tail -n 1) ($rc)" >&2
	exit 1
fi
exit 0
S
# 假的 launchctl（cca local udp 的系统服务）：bootstrap / bootout / print system/<label>，命令行记在 launchctl.log。装上的 launchd 配置
# 拷进 $CCA_T/launchd/<label>.plist；照 KeepAlive 的 PathState 起停程序（和 launchd 一样）：bootstrap 时在后台起一个看门的，开关文件在、
# 程序没在跑就起它（记 START），launchd 配置没了（bootout）就停掉程序、自己退出。沙箱删掉以后看门的也自己退出。
# 用户的域（gui/<uid>：远程启动的后台进程，docs/dev/launch.md）另走一支，见下面
cat > "$T/bin/launchctl" <<'S'
#!/bin/bash
echo "LAUNCHCTL $*" >> "$CCA_T/launchctl.log"
L="$CCA_T/launchd"; mkdir -p "$L"
# 用户的域：bootstrap gui/<uid> 文件（拷成 $L/gui.<label>.plist，RunAtLoad 的马上起）、kickstart（没在跑就起）、bootout（停掉程序、删掉）、
# print gui/<uid>/<label>。程序照 ProgramArguments 起在后台，环境像 launchd 给的：HOME、TMPDIR（有的话）、配置里的 EnvironmentVariables，
# 再加上让假命令找得到沙箱的 CCA_T、CCA_TEST_TRAP 和 CCA_HELPER；进程号记在 $L/gui.<label>.pid，记一行 START。退出了不再起（KeepAlive 不扮演）
if [[ "${2:-}" == gui/* ]]; then
	ct="$CCA_T/cca-test"
	if [ "$1" = bootstrap ]; then label=$("$ct" plist get "$3" Label) || exit 5; else label=${2#gui/*/}; fi
	f="$L/gui.$label.plist" p="$L/gui.$label.pid"
	alive() { local pid; pid=$(cat "$p" 2>/dev/null); [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; }
	start() {
		local argv=() envs=(HOME="$HOME" CCA_T="$CCA_T" CCA_LOCALTIME="$CCA_T/localtime" CCA_TEST_TRAP="${CCA_TEST_TRAP:-}") l
		[ -z "${TMPDIR:-}" ] || envs+=(TMPDIR="$TMPDIR")
		[ -z "${CCA_HELPER:-}" ] || envs+=(CCA_HELPER="$CCA_HELPER")   # 仓库里的 cca 认它：起来的后台进程用的也是要测的那一份
		while IFS= read -r l; do argv+=("$l"); done < <("$ct" plist-json "$f" | "$ct" val -f d=- '"\n".join(d["ProgramArguments"])')
		while IFS= read -r l; do [ -z "$l" ] || envs+=("$l"); done < <("$ct" plist-json "$f" | "$ct" val -f d=- '"\n".join(k + "=" + v for k, v in d.get("EnvironmentVariables", {}).items())')
		env -i "${envs[@]}" "${argv[@]}" </dev/null >/dev/null 2>&1 3>&- 4>&- 5>&- 6>&- 7>&- 8>&- 9>&- &
		echo $! > "$p"; echo "START $label" >> "$CCA_T/launchctl.log"
	}
	case "$1" in
		bootstrap)
			[ ! -f "$f" ] || { echo "Bootstrap failed: 5: Input/output error" >&2; exit 5; }
			cp "$3" "$f"
			if "$ct" plist-json "$f" | "$ct" check -f d=- 'd.get("RunAtLoad") is True'; then start; fi ;;
		kickstart)
			[ -f "$f" ] || { echo "Could not find service \"$label\" in domain for user gui: ${2#gui/}" >&2; exit 113; }
			alive || start ;;
		bootout)
			[ -f "$f" ] || { echo "Boot-out failed: 3: No such process" >&2; exit 3; }
			rm -f "$f"
			pid=$(cat "$p" 2>/dev/null)
			if [ -n "$pid" ]; then
				kill "$pid" 2>/dev/null
				for i in $(seq 1 50); do kill -0 "$pid" 2>/dev/null || break; /bin/sleep 0.1; done
			fi
			rm -f "$p" ;;
		print)
			[ -f "$f" ] || { echo "Could not find service \"$label\" in domain for user gui: ${2#gui/}" >&2; exit 113; }
			if alive; then printf '%s = {\n\tstate = running\n\tpid = %s\n}\n' "$2" "$(cat "$p")"; else printf '%s = {\n\tstate = not running\n}\n' "$2"; fi ;;
	esac
	exit 0
fi
label=${2#system/}
case "${1:-}" in
	print)
		[ -f "$L/$label.plist" ] || { echo "Could not find service \"$label\" in domain for system" >&2; exit 113; }
		pid=$(cat "$L/$label.pid" 2>/dev/null)
		if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then printf '%s = {\n\tstate = running\n\tpid = %s\n}\n' "$2" "$pid"
		else printf '%s = {\n\tstate = not running\n}\n' "$2"; fi ;;
	bootout)
		[ -f "$L/$label.plist" ] || { echo "Boot-out failed: 3: No such process" >&2; exit 3; }
		rm -f "$L/$label.plist"
		w=$(cat "$L/$label.watch" 2>/dev/null); [ -z "$w" ] || kill "$w" 2>/dev/null
		pid=$(cat "$L/$label.pid" 2>/dev/null)
		if [ -n "$pid" ]; then
			kill "$pid" 2>/dev/null
			for i in $(seq 1 50); do kill -0 "$pid" 2>/dev/null || break; /bin/sleep 0.1; done
		fi
		rm -f "$L/$label.pid" "$L/$label.watch" ;;
	bootstrap)
		IFS=$'\t' read -r label flag prog < <("$CCA_T/cca-test" plist get "$3" Label KeepAlive.PathState.@0 ProgramArguments.0) || exit 5
		[ ! -f "$L/$label.plist" ] || { echo "Bootstrap failed: 5: Input/output error" >&2; exit 5; }
		cp "$3" "$L/$label.plist"
		(
			trap 'exit 0' TERM
			while [ -f "$L/$label.plist" ]; do
				pid=$(cat "$L/$label.pid" 2>/dev/null)
				if [ -e "$flag" ] && { [ -z "$pid" ] || ! kill -0 "$pid" 2>/dev/null; }; then
					"$prog" </dev/null >/dev/null 2>&1 &
					echo $! > "$L/$label.pid"; echo "START $label" >> "$CCA_T/launchctl.log"
				fi
				/bin/sleep 0.2 & wait $!
			done
		) </dev/null >/dev/null 2>&1 3>&- 4>&- 5>&- 6>&- 7>&- 8>&- 9>&- &
		echo $! > "$L/$label.watch" ;;
esac
exit 0
S
chmod 755 "$T/bin/launchctl"
# 启动器图标的另外两步（sips 缩成各个尺寸、iconutil 打包）。真画一个启动器的图标要将近 1 秒，各节都在建启动器，加一批账号时很慢：
# 有 $CCA_T/fake_icons 时换成只把参数和输入拼起来的假的（标识、颜色变了图标照样变）。平时都有；检查图标的用例（regress.sh 3c）拿走它，真画
touch "$T/fake_icons"
# 假的 open 往 open.log 里记：先建一个空的。各节各在自己的一份沙箱里，前面不一定有人打开过什么；「没打开 X」的检查
#（! grep -q X open.log）查的是一个在的文件，不报 No such file
: > "$T/open.log"
cat > "$T/bin/sips" <<'S'
#!/bin/dash
[ -f "$CCA_T/fake_icons" ] && [ "$1" = -z ] && [ "$5" = --out ] && { { printf '%s %s ' "$2" "$3"; cat "$4"; } > "$6"; exit 0; }
exec /usr/bin/sips "$@"
S
cat > "$T/bin/iconutil" <<'S'
#!/bin/dash
[ -f "$CCA_T/fake_icons" ] && [ "$1" = -c ] && [ "$4" = -o ] && { cat "$3"/* > "$5"; exit 0; }
exec /usr/bin/iconutil "$@"
S
chmod 755 "$T/bin/sips" "$T/bin/iconutil"
# 假的 Claude App：图标、程序身份与可执行文件供启动核验；open 本身由上面的夹具模拟。
mkdir -p "$T/Claude.app/Contents/Resources" "$T/Claude.app/Contents/MacOS"
plutil -create xml1 "$T/Claude.app/Contents/Info.plist" && plutil -insert CFBundleIconFile -string electron "$T/Claude.app/Contents/Info.plist" &&
	plutil -insert CFBundleExecutable -string Claude "$T/Claude.app/Contents/Info.plist"
printf '#!/bin/sh\nexit 0\n' > "$T/Claude.app/Contents/MacOS/Claude"
chmod 755 "$T/Claude.app/Contents/MacOS/Claude"
cp /System/Library/CoreServices/CoreTypes.bundle/Contents/Resources/GenericApplicationIcon.icns "$T/Claude.app/Contents/Resources/electron.icns" 2>/dev/null ||
	printf 'fake-icns' > "$T/Claude.app/Contents/Resources/electron.icns"
# 假的钥匙串：条目存在 $CCA_T/keychain/<服务名>/<账户名>（文件内容就是密码；cca 的账户名是接口的域名）。
# 命令行参数记在 security.log；-i 模式从 stdin 读命令（cca 存 key 用它，key 不进命令行），读到的命令记在 security.stdin
cat > "$T/bin/security" <<'S'
#!/bin/bash
echo "SECURITY $*" >> "$CCA_T/security.log"
KC="$CCA_T/keychain"; mkdir -p "$KC"
one() {
	local cmd="$1" svc="" acct="" hex="" pw="" w=0 prev="" a f
	shift
	for a in "$@"; do
		case "$prev" in -s) svc="$a" ;; -a) acct="$a" ;; -X) hex="$a" ;; -w) pw="$a" ;; esac
		[ "$a" = -w ] && w=1
		prev="$a"
	done
	[ -n "$svc" ] || return 1
	if [ -n "$acct" ]; then f="$KC/$svc/$acct"; else f=$(ls "$KC/$svc/"* 2>/dev/null | head -n 1); fi   # 不给 -a：第一条
	case "$cmd" in
		add-generic-password)
			[ -f "$CCA_T/keychain_locked" ] && return 36
			mkdir -p "$KC/$svc"; f="$KC/$svc/${acct:-_}"
			if [ -n "$hex" ]; then printf '%s' "$hex" | xxd -r -p > "$f"; else printf '%s' "$pw" > "$f"; fi ;;
		find-generic-password)
			[ -f "$CCA_T/keychain_unreadable" ] && return 51   # 钥匙串锁着、读不了
			[ -n "$f" ] && [ -f "$f" ] || return 44
			[ $w = 1 ] && { cat "$f"; echo; } ;;
		delete-generic-password)
			[ -n "$f" ] && [ -f "$f" ] || return 44
			rm -f "$f"; rmdir "$KC/$svc" 2>/dev/null; return 0 ;;
	esac
}
if [ "${1:-}" = -i ]; then
	while IFS= read -r line; do
		echo "$line" >> "$CCA_T/security.stdin"
		read -r -a words <<< "$line"
		one "${words[@]}"
	done
	exit 0   # 和真的一样：-i 里的命令失败了也返回 0
fi
one "$@"
S
# 假的 scutil --proxy（邮箱助手照系统代理连 Gmail）：系统代理的设置取 $CCA_T/scutil.txt，没有这个文件就是没开代理
cat > "$T/bin/scutil" <<'S'
#!/bin/bash
[ "${1:-}" = --proxy ] || exit 1
if [ -f "$CCA_T/scutil.txt" ]; then cat "$CCA_T/scutil.txt"; else printf '<dictionary> {\n  HTTPEnable : 0\n  HTTPSEnable : 0\n  ProxyAutoConfigEnable : 0\n  SOCKSEnable : 0\n}\n'; fi
S
# 假的 get_usage（cca-test fake-usage，用 exec -a 起：回归按 $CCA_T/fake_usage 找进程）：按账号目录里登录的邮箱回 $CCA_T/usage/<邮箱>.json
# （没有这个文件就当没有订阅用量）；usage/unsupported：回"不支持"；usage/hang：卡住不回。
# 模型检测（cca fingerprint）的一道题（--safe-mode … --session-id …）：交给 cca-test fp-claude（tests/tool/fake/fp.rs，用 exec -a 起：
# 回归按 $CCA_T/fake_fp 找进程），照 $CCA_T/fp_map 写会话记录、等 Ctrl+C
cat > "$T/bin/claude" <<'S'
#!/bin/bash
# 并行评审（cca reviewer）：cca 启动前核对这一版加载得了它的 mod（辅助程序的 review-open，docs/dev/review.md）。那时的环境里只有 HOME、PATH 这几个
# （没有 CCA_T）：记在旁边的 claude-validate.log；旁边有 claude_nomod 时像不支持 mod 的版本（认不出 mod 挂的钩子）
if [ "$1 $2" = "plugin validate" ] && [ -f "$3/hooks/register.tsx" ]; then
	t=${0%/bin/claude}
	echo "VALIDATE $3 HOME=$HOME CCA_T=${CCA_T-unset} ANTHROPIC_API_KEY=${ANTHROPIC_API_KEY-unset}" >> "$t/claude-validate.log"
	case "$3" in *.rmod) echo "  ❯ ./register.tsx hooks: session.start, tool.call{tool=WebFetch}, tool.call, turn.complete"; exit 0 ;; esac   # 它当评审时自己的那个 mod
	[ -f "$t/claude_nomod" ] || echo "  ❯ ./register.tsx hooks: session.start, command.run{command=reviewer}, prompt.submit, session.compact, turn.complete, session.end, ui.render{component=AbovePrompt}"
	exit 0
fi
LOG="$CCA_T/claude.log"
echo "ARGS: $*" >> "$LOG"
echo "ENV: CLAUDE_CONFIG_DIR=$CLAUDE_CONFIG_DIR https_proxy=${https_proxy-unset} BROWSER=${BROWSER-unset} CCA_ACCOUNT=${CCA_ACCOUNT-unset} ANTHROPIC_API_KEY=${ANTHROPIC_API_KEY-unset} ALL_PROXY=${ALL_PROXY-unset} fd3=$( { true <&3; } 2>/dev/null && echo open || echo closed) CCA_PROXY=${CCA_PROXY-unset} CCA_REMOTE_HOSTED=${CCA_REMOTE_HOSTED-unset} ANTHROPIC_BASE_URL=${ANTHROPIC_BASE_URL-unset} ANTHROPIC_AUTH_TOKEN=${ANTHROPIC_AUTH_TOKEN-unset} ANTHROPIC_MODEL=${ANTHROPIC_MODEL-unset} CLAUDE_CODE_USE_BEDROCK=${CLAUDE_CODE_USE_BEDROCK-unset} HTTPS_PROXY=${HTTPS_PROXY-unset} CLAUDECODE=${CLAUDECODE-unset} CLAUDE_CODE_USE_MANTLE=${CLAUDE_CODE_USE_MANTLE-unset} CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST=${CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST-unset} CLAUDE_CODE_FORCE_SYNC_OUTPUT=${CLAUDE_CODE_FORCE_SYNC_OUTPUT-unset} CCA_IN_SCHEDULE=${CCA_IN_SCHEDULE-unset} CLAUDE_CODE_REMOTE_MEMORY_DIR=${CLAUDE_CODE_REMOTE_MEMORY_DIR-unset}" >> "$LOG"
# 第三方 API 账号：cca 经 --settings 传地址、模型和 apiKeyHelper。记下 env；像 Claude Code 一样执行 apiKeyHelper 取 key
# （取到的 key 写进 claude.key，不进日志）。-p（开始一次会话）时像 Claude Code 一样跑 SessionStart 的 hook（cca 带的记下会话的那个）：
# stdin 是 hook 的输入，记下退出码、打印了多少、会话 id
# 它来当评审（CCA_REVIEW_JOB；登录的那几条命令不算）：交给 cca-test fake-review-claude（tests/tool/fake/reviewer.rs）
[ -z "${CCA_REVIEW_JOB:-}" ] || [ "$1" = auth ] || exec "$CCA_T/cca-test" fake-review-claude "$@"
prev=""; settings=""; session=0
for a in "$@"; do [ "$prev" = --settings ] && settings="$a"; [ "$a" = -p ] && session=1; prev="$a"; done
if [ -n "$settings" ]; then
	"$CCA_T/cca-test" claude-settings "$settings" "$CCA_T" "$session" >> "$LOG"
fi
# 多账号协作的领队：$CCA_T/claude_swarm 在时像领队那样经 --mcp-config 里协作的 MCP 服务调工具（文件里一行一个 JSON-RPC 请求，回的一行一个
# 写进 claude_swarm.out）。是从领队下面起的（cca swarm 的进程在它上面），MCP 服务认它是领队
if [ -f "$CCA_T/claude_swarm" ]; then
	mc=""; for a in "$@"; do case "$a" in --mcp-config=*) mc="${a#--mcp-config=}" ;; esac; done
	if [ -n "$mc" ]; then
		mcmd=$(printf '%s' "$mc" | "$CCA_T/cca-test" val -f d=- -- 'd["mcpServers"]["cca_swarm"]["args"][1]')
		/bin/sh -c "$mcmd" < "$CCA_T/claude_swarm" > "$CCA_T/claude_swarm.out" 2>&1
	fi
fi
case " $* " in *" --input-format stream-json "*) exec -a "$CCA_T/fake_usage" "$CCA_T/cca-test" fake-usage ;; esac
case " $* " in *" --safe-mode "*" --session-id "*) exec -a "$CCA_T/fake_fp" "$CCA_T/cca-test" fp-claude "$CLAUDE_CONFIG_DIR" "$@" ;; esac
# 带着并行评审的 mod 启动时（CCA_REVIEW_SOCK）记一行 REVIEW:；$CCA_T/review_post 在时像 mod 一样把它的每一行交给接收进程（cca-test review-mod，
# 回的记进日志），都回来了会话才往下走
if [ -n "${CCA_REVIEW_SOCK+x}" ]; then
	echo "REVIEW: $CCA_REVIEW_SOCK CCA_REVIEWER=${CCA_REVIEWER-unset}" >> "$LOG"
	[ ! -f "$CCA_T/review_post" ] || "$CCA_T/cca-test" review-mod "$CCA_REVIEW_SOCK" < "$CCA_T/review_post" >> "$LOG"
fi
P="$CLAUDE_CONFIG_DIR/.claude.json"
if [ "$1" = auth ]; then
	case "$2" in
		login)
			"$CCA_T/cca-test" claude-login-device "$P" >> "$LOG"
			email=""; prev=""; for a in "$@"; do [ "$prev" = --email ] && email="$a"; prev="$a"; done
			if [ -f "$CCA_T/login_as" ]; then email=$(cat "$CCA_T/login_as"); rm -f "$CCA_T/login_as"; fi   # 一次性：模拟登错号
			[ -n "$email" ] || email="someone@example.com"
			# $CCA_T/oauth_flow（内容是这次的 state）：像真的 Claude Code 一样在本机开回调、经 BROWSER 打开登录页，等浏览器跳回来再换 token
			[ -f "$CCA_T/oauth_flow" ] && exec -a "$CCA_T/fake_oauth" "$CCA_T/cca-test" fake-oauth "$P" "$email"
			# $CCA_T/mail_send 在时（邮箱助手）：像在登录页上点了用邮箱登录——跑它（往假 Gmail 里放一封登录邮件），等 cca 在账号的
			# 浏览器里打开邮件里的链接（open.log 里出现 $CCA_T/mail_login 里的链接），最多 20 秒，才算登录好
			if [ -x "$CCA_T/mail_send" ]; then
				"$CCA_T/mail_send"
				want=$(cat "$CCA_T/mail_login"); i=0
				until grep -qF -- "$want" "$CCA_T/open.log" 2>/dev/null; do
					i=$((i + 1)); [ $i -le 200 ] || { echo "MAIL-LOGIN timeout" >> "$LOG"; exit 1; }
					sleep 0.1
				done
				echo "MAIL-LOGIN opened" >> "$LOG"
			fi
			"$CCA_T/cca-test" claude-login "$P" "$email"
			echo "LOGIN $email @ $CLAUDE_CONFIG_DIR" >> "$LOG" ;;
		logout)
			[ -f "$P" ] && "$CCA_T/cca-test" claude-logout "$P"
			echo "LOGOUT $CLAUDE_CONFIG_DIR" >> "$LOG" ;;
		status)
			"$CCA_T/cca-test" claude-status "$P" ;;
	esac
	exit 0
fi
# $CCA_T/claude_turn 在时像 Claude Code 干了一轮（定时任务）：跑回归里写的这一段（$settings 是 --settings 的内容，$@ 是全部参数）
[ ! -f "$CCA_T/claude_turn" ] || . "$CCA_T/claude_turn"
while [ -e "$CCA_T/hold" ]; do sleep 0.1; done   # 会话一直开着：回归里 touch $CCA_T/hold，删掉它会话才往下走、退出
"$CCA_T/cca-test" claude-session "$CLAUDE_CONFIG_DIR" "$CCA_ACCOUNT"
exit 3
S
# 假的 codex：记下参数和环境；features list / --help / --version 给 cca 探测参数；app-server 交给 cca-test fake-codex-server
# （登录、查用量）；logout 删掉 auth.json；login 是 cca 退回 codex login 时的登录（直接写 auth.json）；其余当作一次会话：
# 像真的 codex 那样写 CODEX_HOME 里的文件和会话库，退出码 3。codex_noflags：这个版本不认识 cca 要关的两个开关；codex_nocfg：
# 不认识 -c tui.notification_method 的值（像以前的版本：配置读不了，报错退出）；codex_notify：会话结束时像一轮做完了，起
# -c notify=[…]（最后一个算，像 codex）的命令，最后一个参数是这个文件里的 JSON（cca-test codex-notify 起、等它结束，codex.log 里记 NOTIFY rc=…；
# 起完以后 hold_after 在时会话一直开着）；codex_version：--version 报的版本（没有这个文件是 0.161.0）；codex_line：features list 里有
# 自定义底栏那个实验功能（像 0.172.0）；
# codex_alt：--help 里有 --no-alt-screen（像 0.173：认普通屏幕，cca 照它加不加）；
# codex_osc：会话里像 tui.notifications 设成 osc9 时在等你，往终端里写一条通知（OSC 9，字是这个文件的内容）；codex_perm：这个版本
# 认权限配置（像 0.172.0）：-c default_permissions 选的不是内置的（: 开头）、又没有 -c permissions.<名字>.… 定义它时报错退出（codex.log 里记
# PERM-REJECT 名字；没有这个文件时像旧版本，不认、照常运行）；带着 -c default_permissions 的 features list 在 codex.log 里记成 FEATURES-PERM（和问别的分开数）。
# 模型检测（cca codex fingerprint）的一道题（-c model_instructions_file=…）：交给 cca-test fp-codex（fp.rs，exec -a "$CCA_T/fake_fp"）；
# codex_nosession：当作一次会话时记下参数就退出（退出码 3，不写会话：只查启动参数的用例用，不影响后面数会话的）；
# review_codex：带着评审（CCA_REVIEW_SOCK）的会话里用户说这里面的一句话，做完了等评审的结果（cca-test review-codex，codex.log 里记 REVIEWED）
cat > "$T/bin/codex" <<'S'
#!/bin/bash
LOG="$CCA_T/codex.log"
echo "ARGS: $*" >> "$LOG"
echo "ENV: CODEX_HOME=${CODEX_HOME-unset} CODEX_SQLITE_HOME=${CODEX_SQLITE_HOME-unset} https_proxy=${https_proxy-unset} HTTPS_PROXY=${HTTPS_PROXY-unset} NO_PROXY=${NO_PROXY-unset} CCA_ACCOUNT=${CCA_ACCOUNT-unset} OPENAI_API_KEY=${OPENAI_API_KEY-unset} OPENAI_BASE_URL=${OPENAI_BASE_URL-unset} CODEX_ACCESS_TOKEN=${CODEX_ACCESS_TOKEN-unset} CODEX_API_KEY=${CODEX_API_KEY-unset} CODEX_CA_CERTIFICATE=${CODEX_CA_CERTIFICATE-unset} ALL_PROXY=${ALL_PROXY-unset} BROWSER=${BROWSER-unset} TMPDIR=${TMPDIR-unset} CCA_IN_SCHEDULE=${CCA_IN_SCHEDULE-unset} fd3=$( { true <&3; } 2>/dev/null && echo open || echo closed)" >> "$LOG"
args=("$@"); i=0; perm=""; perms=" "
while [ $i -lt ${#args[@]} ]; do   # 跳过 cca 加在前面的全局参数
	case "${args[$i]}" in
		--no-daemon|--no-alt-screen) i=$((i + 1)) ;;
		--disable|--enable|-c)
			if [ "${args[$i]}" = --disable ] && [ -f "$CCA_T/codex_noflags" ]; then echo "Error: Unknown feature flag: ${args[$((i + 1))]}" >&2; exit 1; fi
			if [ "${args[$i]}" = -c ] && [ -f "$CCA_T/codex_nocfg" ]; then case "${args[$((i + 1))]}" in tui.notification_method=*) echo "Error: failed to load bootstrap configuration" >&2; exit 1 ;; esac; fi
			if [ "${args[$i]}" = -c ]; then
				case "${args[$((i + 1))]}" in
					default_permissions=*) perm="${args[$((i + 1))]#default_permissions=}"; perm="${perm//\"/}" ;;
					permissions.*) p="${args[$((i + 1))]#permissions.}"; perms="$perms${p%%.*} " ;;
				esac
			fi
			i=$((i + 2)) ;;
		*) break ;;
	esac
done
if [ -n "$perm" ] && [ -f "$CCA_T/codex_perm" ]; then
	case "$perm" in :*) ;; *) case "$perms" in *" $perm "*) ;; *) echo "PERM-REJECT $perm" >> "$LOG"; echo "Error: failed to load configuration" >&2; exit 1 ;; esac ;; esac
fi
sub="${args[$i]:-}"
[ $i -gt 0 ] && case "$sub" in --version|--help) sub=session ;; esac   # 前面带着 cca 的参数：是启动会话（参数原样交给 codex），不是 cca 在探测
case "$sub" in
	--version) echo "codex-cli $(cat "$CCA_T/codex_version" 2>/dev/null || echo 0.161.0)"; exit 0 ;;
	--help)
		echo "      --no-daemon"; echo "          Run without the shared background server"
		[ ! -f "$CCA_T/codex_alt" ] || { echo "      --no-alt-screen"; echo "          Disable alternate screen mode"; }
		exit 0 ;;
	features)
		echo "FEATURES${perm:+-PERM} ${args[*]:$((i + 1))} @ $CODEX_HOME" >> "$LOG"
		case "${args[$((i + 1))]:-}" in
			list)
				echo "daemon_auto_start                        stable             true"
				[ ! -f "$CCA_T/codex_line" ] || echo "tui_extensions_statusline                under development  false"
				[ -f "$CCA_T/codex_noflags" ] || printf '%s\n' "respect_system_proxy                     under development  false" "system_proxy_fallback                    stable             true" ;;
			disable)   # 像真的 codex：顺着链接写回原文件（临时文件 + 改名，放在原文件旁边）
				"$CCA_T/cca-test" codex-features "$CODEX_HOME/config.toml" "${args[$((i + 2))]}"
				;;
		esac
		exit 0 ;;
	app-server) exec -a "$CCA_T/fake_codex_server" "$CCA_T/cca-test" fake-codex-server ;;
	logout) echo "LOGOUT $CODEX_HOME" >> "$LOG"; rm -f "$CODEX_HOME/auth.json"; exit 0 ;;
	login) echo "LOGIN-CLI $CODEX_HOME" >> "$LOG"; "$CCA_T/cca-test" fake-codex-server --write-auth; exit 0 ;;
esac
# 第三方 API 账号：像 codex 一样执行 -c model_providers.cca={…} 里 auth 的 command + args 取 key（写进 codex.key，不进日志）
prov=""; prev=""
for a in "$@"; do [ "$prev" = -c ] && case "$a" in model_providers.cca=*) prov="${a#model_providers.cca=}" ;; esac; prev="$a"; done
if [ -n "$prov" ]; then
	"$CCA_T/cca-test" codex-provider "$prov" "$CCA_T" >> "$LOG"
fi
case " $* " in *" model_instructions_file="*) exec -a "$CCA_T/fake_fp" "$CCA_T/cca-test" fp-codex "$CODEX_HOME" "$@" ;; esac
[ ! -f "$CCA_T/codex_nosession" ] || exit 3
[ ! -f "$CCA_T/review_codex" ] || [ -z "${CCA_REVIEW_SOCK:-}" ] || exec "$CCA_T/cca-test" review-codex
# 当作一次会话
while [ -e "$CCA_T/hold" ]; do sleep 0.1; done   # 会话一直开着：回归里 touch $CCA_T/hold，删掉它会话才往下走、退出
[ ! -f "$CCA_T/codex_osc" ] || printf '\033]9;%s\007' "$(cat "$CCA_T/codex_osc")"
"$CCA_T/cca-test" codex-session "$CODEX_HOME" "${CODEX_SQLITE_HOME:-$CODEX_HOME}" "${CCA_ACCOUNT:-x}"
if [ -f "$CCA_T/codex_notify" ]; then   # 一轮做完了：起 notify 的命令
	nv=""; prev=""
	for a in "$@"; do [ "$prev" = -c ] && case "$a" in notify=*) nv="${a#notify=}" ;; esac; prev="$a"; done
	[ -z "$nv" ] || "$CCA_T/cca-test" codex-notify "$nv" "$(cat "$CCA_T/codex_notify")" >> "$LOG"
fi
while [ -e "$CCA_T/hold_after" ]; do sleep 0.1; done   # 一轮做完了以后会话还开着：回归里 touch $CCA_T/hold_after，删掉它才退出
exit 3
S
# 假的 agy（照 1.5.16 的行为）：--gemini_dir=目录 换数据目录（写在子命令前面）。acp --login 在 antigravity-cli/log/acp-login-*.log 里
# 说登录存成了文件：设了 AGY_CLI_FORCE_FILE_TOKEN_STORAGE（1 或 true）时说“…because AGY_CLI_FORCE_FILE_TOKEN_STORAGE is set”
# （$CCA_T/agy_noswitch：模拟不认这个开关的旧版本），不然设了 SSH_CONNECTION 时说“…because SSH session detected”（1.5.5 的做法；
# $CCA_T/agy_keychain：模拟 1.5.16 在钥匙串没锁时不再这样），打印 Google 的登录网址（state 取 $CCA_T/agy_state）和问授权码的那一句（没有换行），从 stdin 读一行：
# 读到头说 login cancelled、退出码 1；授权码（或整个网址里的 code）以 good 开头算成功（不是就报错再问），token 写进
# antigravity-cli/antigravity-oauth-token（id_token_email 取 CCA_ACCOUNT 里的邮箱，一次性的 $CCA_T/agy_login_as 模拟登错号，
# $CCA_T/agy_noemail 时不写邮箱，档位取 $CCA_T/agy_tier），说 Logged in as 邮箱.；换 token 时的代理记进 agy.log。
# 另一种登录 unified（1.5.28 起，照 1.6.0）：登录文件旁边有记号 …-unified-session 时只认 …-unified 那一份，没有时只认原来的；有它时 acp --login 不登、
# 退出码 1，登好了把它和记号删掉。一次性的 $CCA_T/agy_relogin（内容是邮箱，空的用 CCA_ACCOUNT 里的）：这次会话里退出再登录成 unified 的。
# 不带 --gemini_dir 的 --version 打印 $CCA_T/agy_version（没有是 1.5.26）；--log-file=文件 换掉日志的位置。
# usage --output-format json 照 1.5.26 回额度（一行 JSON，和打印模式的 /usage 一样，额度在 command.data；按 token 里的邮箱取 $CCA_T/agy_usage/<邮箱>.json，
# 没有就用一份默认的，重置时间按现在算），agy.log 里记 AGY-USAGE（有没有控制终端、自动更新关没关、工作目录、日志在哪）；出错时只在 stderr 上说一行
# Error: …：没有 token 或者 $CCA_T/agy_usage_auth 时马上说要登录（Please sign in…），$CCA_T/agy_usage_net 也这样说、另在日志里写刷新 token 时网络出错，
# $CCA_T/agy_usage_error 的内容当原因；agy_version 比 1.5.22 旧时像没有这个子命令（unexpected argument）；$CCA_T/agy_usage_url 打出登录网址、
# 等 60 秒；$CCA_T/agy_usage_hang 一直不回
# 其余（包括 cca 带着 --gemini_dir 传进来的 --version）当作一次会话：装机标识不是正好 36 个字符就重新生成（像真的），写共享的会话、历史、技能，设置用临时文件 + 改名保存；
# 交互的会话（不是 --version、打印模式、子命令）像 agy 画一次状态栏：--settings 或 settings.json 里的 statusLine.command 用 sh -c 跑（stdin 是状态栏的 JSON，
# plan_tier 取 $CCA_T/agy_plan_tier；$CCA_T/agy_states 一行画一次，可以带 conv=会话 id、usd=花费、reply（先往会话库里加一次回复）、ctx=、quota=、model=：
# 见 tests/tool/fake/agy.rs 的 statusline），agy.log 里记 AGY-STATUSLINE-CMD 和
# AGY-STATUSLINE rc=… out=…；画完以后 $CCA_T/hold_after 在时会话一直开着；退出码 3。--prompt-interactive=题目是模型检测（cca agy fingerprint）的
# 一道题：交给 fp.rs（照 $CCA_T/fp_map 写对话记录、等 Ctrl+C）。$CCA_T/agy_acp 在时 acp 真的说 ACP（并行评审的那一头，fake/reviewer.rs）；
# $CCA_T/ios_helper 在时是在 iPhone 上接着做登录的那一头，照里面写的一步一步做（fake/ios.rs）
cat > "$T/bin/agy" <<'S'
#!/bin/bash
LOG="$CCA_T/agy.log"
echo "ARGS: $*" >> "$LOG"
echo "ENV: SSH_CONNECTION=${SSH_CONNECTION-unset} https_proxy=${https_proxy-unset} HTTPS_PROXY=${HTTPS_PROXY-unset} NO_PROXY=${NO_PROXY-unset} no_proxy=${no_proxy-unset} CCA_ACCOUNT=${CCA_ACCOUNT-unset} CCA_PROXY=${CCA_PROXY-unset} GEMINI_API_KEY=${GEMINI_API_KEY-unset} GOOGLE_API_KEY=${GOOGLE_API_KEY-unset} GOOGLE_CLOUD_PROJECT=${GOOGLE_CLOUD_PROJECT-unset} ANTIGRAVITY_GEMINI_DIR=${ANTIGRAVITY_GEMINI_DIR-unset} AGY_ACCOUNT=${AGY_ACCOUNT-unset} AGY_CA_CERT=${AGY_CA_CERT-unset} AGY_CLI_THEME=${AGY_CLI_THEME-unset} ALL_PROXY=${ALL_PROXY-unset} CLOUD_CODE_URL=${CLOUD_CODE_URL-unset} BROWSER=${BROWSER-unset} CLAUDE_CONFIG_DIR=${CLAUDE_CONFIG_DIR-unset} AGY_CLI_FORCE_FILE_TOKEN_STORAGE=${AGY_CLI_FORCE_FILE_TOKEN_STORAGE-unset} AGY_CLI_DISABLE_AUTO_UPDATE=${AGY_CLI_DISABLE_AUTO_UPDATE-unset} AGY_CLI_AUTO_COMPACT_OVERRIDE=${AGY_CLI_AUTO_COMPACT_OVERRIDE-unset} AGY_CLI_OSC7501=${AGY_CLI_OSC7501-unset} TMPDIR=${TMPDIR-unset} CCA_IN_SCHEDULE=${CCA_IN_SCHEDULE-unset} fd3=$( { true <&3; } 2>/dev/null && echo open || echo closed)" >> "$LOG"
exec -a "$CCA_T/fake_agy" "$CCA_T/cca-test" fake-agy "$@"   # 回归按 $CCA_T/fake_agy 找进程
S
# 假 claude 的 auth login 在 $CCA_T/oauth_flow 存在时（内容是这次的 state）照真的 Claude Code 2.1.322 走（cca-test fake-oauth，用 exec -a 起：
# 回归按 $CCA_T/fake_oauth 找进程）：本机 127.0.0.1 随机端口开回调（redirect_uri 写 localhost），打印手动登录的网址和“Paste code here”，
# 经 $BROWSER 打开自动的那个登录网址；回调的 state 不对回 400、整个登录失败，对的回 302 到成功页，再“换 token”：code 以 good 开头算成功
# （写 oauthAccount），否则失败。换 token 时的代理记进 claude.log

# 扮演 Mac 上账号的 Chrome（cca login-page 的用例）：cca-test browser state code。等 open.log 里出现这个 state 的登录网址
#（cca 在账号的浏览器里打开了它），再像登录完的浏览器一样跳回网址里 redirect_uri 的回调：先来个 favicon、一个 state 不对的
#（都不该算数），再带着 code 跳回来。打印每次的 HTTP 状态和最后那一页

# 假的 codex app-server（cca-test fake-codex-server，用 exec -a 起：回归按 $CCA_T/fake_codex_server 找进程；JSON-RPC，一行一个 JSON）：
# initialize；account/login/start 回登录网址，等 cca 在账号的浏览器里打开它（出现在 open.log 里）就当用户登录完了，写 auth.json
# （假的 id_token，邮箱默认取 CCA_ACCOUNT 里的，一次性的 codex_login_as 模拟登错号；oauth_flow 在时照真的 codex 开本机回调）；
# account/rateLimits/read 按登录的邮箱回 codex_usage/<邮箱>.json，account/rateLimitResetCredit/consume 用掉一次重置机会；thread/list 回
# codex_threads.json 里的会话（每项的 by 是谁建的，像 0.168 以后那样能只要当前账号的），codex_threads_error 里的话当出错说明回；
# model/list、thread/start、thread/resume、turn/start、thread/archive 是并行评审的那一头（fake/reviewer.rs，记在 review.log）。
# codex_rpc_off：不支持 app-server；codex_usage/unsupported、hang：不支持查用量、卡住；rpc_error：里面的话当出错说明回
# 假的 ChatGPT App（Codex 桌面版），同样提供可核验的程序身份和文件。
mkdir -p "$T/ChatGPT.app/Contents/Resources" "$T/ChatGPT.app/Contents/MacOS"
plutil -create xml1 "$T/ChatGPT.app/Contents/Info.plist" && plutil -insert CFBundleIconFile -string app "$T/ChatGPT.app/Contents/Info.plist" &&
	plutil -insert CFBundleIdentifier -string com.openai.codex "$T/ChatGPT.app/Contents/Info.plist" &&
	plutil -insert CFBundleExecutable -string ChatGPT "$T/ChatGPT.app/Contents/Info.plist"
printf '#!/bin/sh\nexit 0\n' > "$T/ChatGPT.app/Contents/MacOS/ChatGPT"
chmod 755 "$T/ChatGPT.app/Contents/MacOS/ChatGPT"
cp /System/Library/CoreServices/CoreTypes.bundle/Contents/Resources/GenericApplicationIcon.icns "$T/ChatGPT.app/Contents/Resources/app.icns" 2>/dev/null ||
	printf 'fake-icns' > "$T/ChatGPT.app/Contents/Resources/app.icns"
# 假的 Antigravity App（cca agy app，docs/dev/desktop.md「Antigravity App」）：认 bundle id；后台服务的程序文件里有 cca 要找的那几段字
# （这一版认 cca 给的登录文件，unified 的也认），用例换掉它测「不认」的那两路
mkdir -p "$T/Antigravity.app/Contents/Resources/bin" "$T/Antigravity.app/Contents/MacOS"
plutil -create xml1 "$T/Antigravity.app/Contents/Info.plist" && plutil -insert CFBundleIconFile -string app "$T/Antigravity.app/Contents/Info.plist" &&
	plutil -insert CFBundleIdentifier -string com.google.antigravity "$T/Antigravity.app/Contents/Info.plist" &&
	plutil -insert CFBundleExecutable -string Antigravity "$T/Antigravity.app/Contents/Info.plist"
printf '#!/bin/sh\nexit 0\n' > "$T/Antigravity.app/Contents/MacOS/Antigravity"
chmod 755 "$T/Antigravity.app/Contents/MacOS/Antigravity"
printf 'fake language server: AGY_CLI_FORCE_FILE_TOKEN_STORAGE .gemini/jetski-standalone-oauth-token -unified-session\n' > "$T/Antigravity.app/Contents/Resources/bin/language_server"
cp /System/Library/CoreServices/CoreTypes.bundle/Contents/Resources/GenericApplicationIcon.icns "$T/Antigravity.app/Contents/Resources/app.icns" 2>/dev/null ||
	printf 'fake-icns' > "$T/Antigravity.app/Contents/Resources/app.icns"
# 假 ~/.codex：共享的配置、会话、技能；还有不该被链接进账号目录的（登录、installation_id、桌面 App 的运行状态）
X="$H/.codex"; mkdir -p "$X"/{sessions,skills/s1,rules,automations,browser}
printf 'model = "gpt-5"\nnotify = ["notify-send"]\n\n[mcp_servers.m1]\ncommand = "x"\n' > "$X/config.toml"
echo "# codex global instructions" > "$X/AGENTS.md"
printf '%s\n' '{"text":"old codex 1"}' > "$X/history.jsonl"
echo "skill" > "$X/skills/s1/SKILL.md"
echo "allow" > "$X/rules/default.rules"
echo '{"tokens":{"id_token":"master"}}' > "$X/auth.json"; echo master-install > "$X/installation_id"
echo '{}' > "$X/.codex-global-state.json"
# 假的 STUN 服务器（cca-test stun 沙箱，只在 127.0.0.1 上，泄露检测那一节才开）：回答 Binding 请求，说对方的公网 IP 是 $T/stun_ip
# 里写的（IPv4），端口写进 $T/stun.port；每次回答记在 $T/stun.log。
# Cloudflare 优选 IP 的测速（cca relay speedtest，cca 的 cf_speed_sh）用的假 curl：要连的都写在 stdin 的配置里（-K -），两边（Mac、路由器）的假
# curl 都转到这里，CF_AT 是哪一边。最后一段小于 100 的地址连得上，越小越近，下载越快（每秒 100 减它 MB）；机房 Mac 上是 HKG、路由器上是 NRT。
# $CCA_T/cf/ 下的文件改它的样子：rewritten（连接都被接管，写文档用的地址也连得上）、none（都连不上）、notcf（域名没走 Cloudflare：响应头里
# 没有 CF-RAY）、noca（核实不了证书）、old（7.66 以前的 curl，不认 --parallel）。cf.log 记：哪一边 哪一步 几个地址（下载那一步是地址）
cat > "$T/cfcurl" <<'S'
#!/bin/bash
CF="$CCA_T/cf"
case "$*" in *--parallel*) [ ! -f "$CF/old" ] || exit 2 ;; esac
case "$*" in *--version*) echo "curl 8.7.1 (fake)"; exit 0 ;; esac
c=$(cat)
say() { echo "CF ${CF_AT:-?} $*" >> "$CCA_T/cf.log"; }
case "$c" in
*//192.0.2.1:*)   # 网络会不会把连接转到别处
	say probe
	if [ -f "$CF/rewritten" ]; then printf 0.004321; else printf 0.000000; exit 28; fi ;;
*/cdn-cgi/trace*)   # 经这些地址连中转的域名
	[ ! -f "$CF/noca" ] || exit 60
	say "tls $(printf '%s\n' "$c" | grep -c '^connect-to') $(printf '%s\n' "$c" | sed -n 's/^url = "\([a-z]*:\/\/[^\/]*\).*/\1/p' | sort -u)"
	colo=HKG; [ "${CF_AT:-}" != router ] || colo=NRT
	printf '%s\n' "$c" | awk -v not="$([ ! -f "$CF/notcf" ] || echo 1)" -v colo="$colo" '
		/^connect-to = / { split($0, a, ":"); ip = a[3]; split(ip, o, ".") }
		/^dump-header = / {
			f = $0; sub(/^[^"]*"/, "", f); sub(/"$/, "", f)
			printf "HTTP/2 200\r\nserver: %s\r\n%s\r\n", (not ? "nginx" : "cloudflare"), (not ? "" : "cf-ray: 8f00aa11bb22cc33-" colo "\r\n") > f
			close(f)
		}
		/^write-out = / { printf "%s %.6f %.6f\n", ip, (o[4] + 1) / 1000, (o[4] + 1) / 500 }' ;;
*speed.cloudflare.com/__down*)
	ip=$(printf '%s\n' "$c" | sed -n 's/^connect-to = "speed.cloudflare.com:443:\([0-9.]*\):443"$/\1/p')
	say "down $ip"
	printf '200 %d' $(((100 - ${ip##*.}) * 1000000)) ;;
*)   # 一：哪些地址连得上
	say "tcp $(printf '%s\n' "$c" | grep -c '^url')"
	[ ! -f "$CF/none" ] || exit 28
	printf '%s\n' "$c" | awk '/^url = / { u = $0; sub(/^[^"]*"/, "", u); sub(/"$/, "", u); split(u, a, "/"); sub(/:.*/, "", a[3]); split(a[3], o, "."); printf "%.6f %s\n", (o[4] < 100 ? (o[4] + 1) / 1000 : 0), u }' ;;
esac
S
cat > "$T/edit.sh" <<'S'
#!/bin/bash
# 假的编辑器（cca edit 用）：按环境变量 CCA_TEST_EDIT 里的一句语句改账号表（表在变量 j 里；语句交给 cca-test 的求值器），写回去时缩进 2 格、中文原样
exec "$CCA_T/cca-test" edit --indent 2 --unicode "j=$1" "$CCA_TEST_EDIT"
S
# --- 内置代理：假的 mihomo 内核，打包成官方 Release 的文件名（假 curl 从 $T/mihomo/ 给），SHA256 写进 $T/mihomo/sha256
# （regress.sh 的 mkver 把测试版 cca 里写死的校验值换成它）。状态在 $T/core：起来后建 up、记下主目录 home 和 pid，
# cca-test core-load 照配置写 listening、groups/、sel/；收到 SIGTERM 时清掉 up 和 listening 再退出。core/start_fail 时起不来
mkdir -p "$T/core/groups" "$T/core/sel" "$T/mihomo"
cat > "$T/mihomo/mihomo" <<'S'
#!/bin/bash
case "${1:-}" in -v) echo "Mihomo Meta v1.19.33 darwin arm64 with go1.26 (fake)"; exit 0 ;; esac
d="" f="" test=""
while [ $# -gt 0 ]; do case "$1" in -d) d="$2"; shift ;; -f) f="$2"; shift ;; -t) test=1 ;; esac; shift; done
CD="$CCA_T/core"
grep -q '"cca-install"' "$f" 2>/dev/null && CD="$CCA_T/core_install"   # 辅助安装的临时内核（入站叫 cca-install）：状态另放
grep -q '"tun"' "$f" 2>/dev/null && CD="$CCA_T/core_udp"   # 本机 UDP 走节点的 TUN 内核（cca local udp，root 的系统服务）：状态另放
grep -q '"cca-test-1"' "$f" 2>/dev/null && CD="$CCA_T/core_test"   # 实测 Team 节点的临时内核（入站叫 cca-test-N）：状态另放
mkdir -p "$CD/groups" "$CD/sel"
if [ -n "$test" ]; then   # -t 只校验配置、不起内核（cca node add 用它校验自定义节点；core/reject_text 命中就不过）。core-load 的状态写进
	# 一个临时目录：真的 mihomo -t 不碰在跑的内核，假的也不能把在跑的那个的 sock、listening、groups 换成被校验的配置的
	td="$CCA_T/core-t.$$"; mkdir -p "$td/groups" "$td/sel"; [ -f "$CD/reject_text" ] && cp "$CD/reject_text" "$td/"
	if FAKE_CORE_DIR="$td" "$CCA_T/cca-test" core-load "$f" >/dev/null 2>&1; then rm -rf "$td"; echo "configuration file $f test is successful"; exit 0; fi
	rm -rf "$td"; echo "level=error msg=\"configuration file test failed\"" >&2; exit 1
fi
mkdir -p "$CD/groups" "$CD/sel"
[ -f "$CD/start_fail" ] && { echo 'level=fatal msg="Parse config error: fake"' >&2; exit 1; }
FAKE_CORE_DIR="$CD" "$CCA_T/cca-test" core-load "$f" || exit 1
printf '%s' "$d" > "$CD/home"; echo $$ > "$CD/pid"; echo START >> "$CD/core.log"
trap 'rm -f "$CD/up"; : > "$CD/listening"; echo STOP >> "$CD/core.log"; exit 0' TERM INT
touch "$CD/up"
while :; do sleep 1 & wait $!; done
S
chmod 755 "$T/mihomo/mihomo"
gzip -c "$T/mihomo/mihomo" > "$T/mihomo/mihomo-darwin-arm64-v1.19.33.gz"
cp "$T/mihomo/mihomo-darwin-arm64-v1.19.33.gz" "$T/mihomo/mihomo-darwin-amd64-compatible-v1.19.33.gz"
shasum -a 256 "$T/mihomo/mihomo-darwin-arm64-v1.19.33.gz" | cut -d' ' -f1 > "$T/mihomo/sha256"
# 假内核读配置（cca-test core-load，cca 生成的内置代理配置是 JSON 写的）：组成员、dialer-proxy、入站指向的都要有，入站只能在 127.0.0.1 上；
# core/reject_text 里的文字出现在配置里就不收（模拟内核不认某个节点）。收下的：listening、groups/、sel/（选组里第一个，
# 像 store-selected: false），控制接口的 socket 记在 sock，配置留一份 last_config.json
# --- 辅助安装：假的官方安装脚本（假 curl 给出去时把 @T@ 换成沙箱、@N@ 换成命令名）。照真的那样装进 ~/.local/bin（链接到
# 沙箱里挪开的假命令 @T@/<命令>.off）；在空环境里运行（拿不到 CCA_T），记下运行它的 shell 和环境（install.log 的 INSTALL-RUN）。
# 它自己下载时：有代理就要连得上辅助安装的临时内核，直连时 install_dl_down 模拟下载不到；install_fail 模拟安装失败，
# install_noop 模拟跑完了（退出码 0）却什么都没装
cat > "$T/fake_installer.sh" <<'S'
#!/bin/bash
T='@T@'; n='@N@'
leak=$(/usr/bin/env | /usr/bin/grep -E '^(CCA_|ANTHROPIC_|OPENAI_|CODEX_HOME=|CLAUDE_CODE_|GEMINI_|GOOGLE_|AGY_|SSH_)' | /usr/bin/cut -d= -f1 | /usr/bin/tr '\n' ' ')
printf 'INSTALL-RUN %s shell=%s proxy=%s tmp=%s cfg=%s nonint=%s path0=%s leak=[%s]\n' "$n" "$(/bin/ps -o comm= -p $$)" "${HTTPS_PROXY:-}" \
	"${TMPDIR:-}" "${CLAUDE_CONFIG_DIR:-}" "${CODEX_NON_INTERACTIVE:-}" "${PATH%%:*}" "$leak" >> "$T/install.log"
if [ -n "${HTTPS_PROXY:-}" ]; then
	p=${HTTPS_PROXY##*:}
	{ [ -f "$T/core_install/up" ] && /usr/bin/grep -qx "$p" "$T/core_install/listening"; } || { echo "Download failed (proxy)" >&2; exit 1; }
	via=$(cat "$T/core_install/sel/CCA-INSTALL")
else
	[ ! -f "$T/install_dl_down" ] || { echo "Download failed" >&2; exit 1; }
	via=direct
fi
[ ! -f "$T/install_fail" ] || { echo "Installation failed (fake)" >&2; exit 1; }
[ ! -f "$T/install_noop" ] || { echo "Notice: nothing to do (fake)"; exit 0; }
mkdir -p "$HOME/.local/bin" && ln -sf "$T/$n.off" "$HOME/.local/bin/$n" || exit 1
echo "INSTALL-DONE $n via=$via" >> "$T/install.log"
echo "Installation complete (fake $n)"
S
# 假的 swipt（iOS 远程设备登录；tests/tool/fake/ios.rs）：swipt repl run -d <设备> -，从 stdin 读头一行的 const CFG = {...};，每次的参数、步骤记在 swipt.log
# （密码、登录网址只记有没有）。开关：swipt_fail、swipt_hold、swipt_need_human、swipt_code、swipt_stuck（脚本没走完）、swipt_steps（一步一步做时每一步的结果）
cat > "$T/bin/swipt" <<'S'
#!/bin/bash
exec "$CCA_T/cca-test" fake-swipt "$@"
S
# 控机（假 ssh 的 swiptmac）上的 swipt：还是上面那个假的，另记一行它是在控机上跑的
mkdir -p "$T/swiptmac/bin"
cat > "$T/swiptmac/bin/swipt" <<'S'
#!/bin/bash
echo "SWIPT-MAC: HOME=$HOME" >> "$CCA_T/swipt.log"
exec "$CCA_T/bin/swipt" "$@"
S
chmod +x "$T"/bin/* "$T"/rbin/* "$T"/swiptmac/bin/* "$T/edit.sh" "$T/cfcurl"
echo "sandbox ready: $T"
