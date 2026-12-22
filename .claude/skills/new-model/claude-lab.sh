#!/bin/bash
# /new-model 用（.claude/skills/new-model/SKILL.md「离线试真的 Claude Code」）：在临时的 HOME 里起一次这台 Mac 上真的 Claude Code、说一句话，
# 接口是本机上假的，把它要的模型、速度、思考强度打出来：别名现在指的是哪个模型，快速模式有没有真的用上（照请求里的 speed，不照屏幕上写的）。
# 不联网（别的连接都指向一个不通的代理）、不登录（token 是编的）、不碰真的 ~/.claude 和账号，跑完临时目录删掉。只在 macOS 上能用。
#   bash .claude/skills/new-model/claude-lab.sh [--bin 程序] [--saved JSON] [--wait 秒] [--screen] [claude 的参数…]
#     --bin     别的版本的 claude（不写是 PATH 里的；装过的旧版在 ~/.local/share/claude/versions）
#     --saved   用户存着的设置（写进临时 HOME 的 settings.json），比如 '{"model":"opus","fastMode":true}'
#     --wait    最多等几秒（不写是 90：连不上服务器时它自己先等二十来秒）
#     --screen  最后的屏幕也打出来
#   比如 claude-lab.sh --model opus --fast-mode on
# stdout 一个请求一行：模型、速度、思考强度、带着几个工具（主对话的带着工具，一个都没有的是起标题这类顺带的）。
# 退出码：0 看到了主对话的请求；1 没等到（打出屏幕：多半停在一个新的框上，在下面 .claude.json 里把它记成答过了）；2 用法不对、缺东西
set -uo pipefail
export LC_ALL=en_US.UTF-8
usage() { sed -n 's/^#   \(bash .*\)/用法：\1/p' "$0" >&2; exit 2; }
bin="" saved="" wait=90 screen=""
while [ $# -gt 0 ]; do
	case "$1" in
	--bin | --saved | --wait) [ $# -ge 2 ] && [ -n "$2" ] || usage
		case "$1" in --bin) bin=$2 ;; --saved) saved=$2 ;; *) wait=$2 ;; esac
		shift 2 ;;
	--screen) screen=1; shift ;;
	-h | --help) usage ;;
	*) break ;;
	esac
done
case "$wait" in *[!0-9]*) usage ;; esac
[ "$(uname)" = Darwin ] || { echo "只在 macOS 上能用（script 的参数不一样）" >&2; exit 2; }
[ -n "$bin" ] || bin=$(command -v claude) || { echo "这台 Mac 上没有 claude" >&2; exit 2; }
[ -x "$bin" ] || { echo "跑不了：$bin" >&2; exit 2; }
ver=$("$bin" --version 2>/dev/null | head -n 1) || ver="（版本问不出来）"
T=$(mktemp -d "${TMPDIR:-/tmp}/cca-claude-lab.XXXXXX") && T=$(cd "$T" && pwd -P) || exit 2
api="" sp=""
stop() {   # 只停自己起的这三个
	local p i
	p=$(cat "$T/pid" 2>/dev/null)
	if [ -n "$p" ]; then
		kill "$p" 2>/dev/null
		for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do kill -0 "$p" 2>/dev/null || break; sleep 0.1; done
		kill -9 "$p" 2>/dev/null
	fi
	[ -z "$sp" ] || kill "$sp" 2>/dev/null
	[ -z "$api" ] || kill "$api" 2>/dev/null
	rm -rf "$T"
	wait 2>/dev/null   # 给终端留着输入的那个循环看目录没了就结束
}
trap stop EXIT
trap 'exit 130' INT TERM

# 假的接口：记下每个 /v1/messages 要的模型、速度、思考强度、几个工具，回一句固定的话；别的都回 {}
cat >"$T/api.pl" <<'PL'
use strict; use warnings; use IO::Socket::INET; use JSON::PP;
my ($portfile, $log) = @ARGV;
my $s = IO::Socket::INET->new(LocalAddr => "127.0.0.1", LocalPort => 0, Listen => 64) or die "listen: $!";
$SIG{CHLD} = "IGNORE"; $SIG{PIPE} = "IGNORE";
open my $f, ">", "$portfile.new" or die $!; print $f $s->sockport; close $f; rename "$portfile.new", $portfile;
while (1) {
	my $c = $s->accept or next;
	my $pid = fork; next if !defined $pid || $pid;
	close $s; serve($c); exit 0;
}
sub serve {
	my $c = shift; $c->autoflush(1); local $/ = "\r\n";
	while (defined(my $line = <$c>)) {
		my ($m, $u) = split / /, $line; my (%h, $body);
		while (defined(my $x = <$c>)) { chomp $x; last if $x eq ""; my ($k, $v) = split /:\s*/, $x, 2; $h{lc $k} = $v }
		$body = "";
		if (($h{"transfer-encoding"} // "") =~ /chunked/i) {
			while (defined(my $n = <$c>)) { $n =~ s/[^0-9A-Fa-f].*//s; $n = hex $n; my $d = ""; read $c, $d, $n if $n; $body .= $d; <$c>; last unless $n }
		} elsif ($h{"content-length"}) { read $c, $body, $h{"content-length"} }
		my ($type, $out) = ("application/json", "{}");
		if ($m eq "POST" && $u =~ m{^/v1/messages(?:\?|$)}) {
			my $b = eval { decode_json($body) } || {};
			open my $l, ">>", $log or die $!;
			print $l join("\t", $b->{model} // "?", $b->{speed} // "standard", ($b->{output_config} || {})->{effort} // "-", scalar @{$b->{tools} || []}), "\n"; close $l;
			my %u = (input_tokens => 10, output_tokens => 1, cache_creation_input_tokens => 0, cache_read_input_tokens => 0, speed => $b->{speed} // "standard");
			my %msg = (id => "msg_lab$$" . time, type => "message", role => "assistant", model => $b->{model}, stop_sequence => undef, usage => \%u);
			if ($b->{stream}) {
				$type = "text/event-stream";
				my $ev = sub { my ($t, %d) = @_; "event: $t\ndata: " . encode_json({ type => $t, %d }) . "\n\n" };
				$out = $ev->("message_start", message => { %msg, content => [], stop_reason => undef })
					. $ev->("content_block_start", index => 0, content_block => { type => "text", text => "" })
					. $ev->("content_block_delta", index => 0, delta => { type => "text_delta", text => "LAB-REPLY" })
					. $ev->("content_block_stop", index => 0)
					. $ev->("message_delta", delta => { stop_reason => "end_turn", stop_sequence => undef }, usage => \%u) . $ev->("message_stop");
			} else { $out = encode_json({ %msg, content => [{ type => "text", text => "LAB-REPLY" }], stop_reason => "end_turn" }) }
		}
		print $c "HTTP/1.1 200 OK\r\ncontent-type: $type\r\ncontent-length: " . length($out) . "\r\n\r\n$out";
	}
}
PL
# 屏幕：终端的输出放进 150×45 的格子里（只认光标移动、擦除），打出最后的样子
cat >"$T/screen.pl" <<'PL'
use strict; use warnings; use utf8; use open qw(:std :encoding(UTF-8));
open my $f, "<", $ARGV[0] or exit; local $/; $_ = <$f>;
my ($W, $H, $r, $c) = (150, 45, 0, 0); my $row = sub { [(" ") x $W] }; my @s = map { $row->() } 1 .. $H;
while (/\G(?:\e\[([0-9;?<>=]*)[ -\/]*([\@-~])|\e\][^\a\e]*(?:\a|\e\\)|\e.|(.))/gs) {
	my ($a, $k, $ch) = ($1, $2, $3);
	if (defined $ch) {
		if ($ch eq "\r") { $c = 0 }
		elsif ($ch eq "\n") { if ($r < $H - 1) { $r++ } else { shift @s; push @s, $row->() } }
		elsif ($ch eq "\b") { $c-- if $c }
		elsif ($ch ge " ") {
			if ($c >= $W) { $c = 0; $r++ if $r < $H - 1 }
			my $w = $ch =~ /\p{East_Asian_Width=W}|\p{East_Asian_Width=F}/ ? 2 : 1;
			$s[$r][$c] = $ch; $s[$r][$c + 1] = "" if $w == 2 && $c + 1 < $W; $c += $w;
		}
		next;
	}
	next if !defined $k || $a =~ /^[?<>=]/;
	my @n = split /;/, $a; my $p = $n[0] || 0; my $n = $p || 1;
	if ($k eq "A") { $r = $r > $n ? $r - $n : 0 } elsif ($k eq "B") { $r += $n } elsif ($k eq "C") { $c += $n } elsif ($k eq "D") { $c = $c > $n ? $c - $n : 0 }
	elsif ($k eq "G") { $c = $n - 1 } elsif ($k eq "H" || $k eq "f") { $r = $n - 1; $c = ($n[1] || 1) - 1 }
	elsif ($k eq "K") { my $from = $p ? 0 : $c; $s[$r][$_] = " " for $from .. $W - 1 }
	elsif ($k eq "J") { if ($p) { @s = map { $row->() } 1 .. $H } else { $s[$r][$_] = " " for $c .. $W - 1; $s[$_] = $row->() for $r + 1 .. $H - 1 } }
	$r = $H - 1 if $r > $H - 1; $c = $W - 1 if $c > $W - 1;
}
my @l = grep { $_ ne "" } map { my $l = join "", @$_; $l =~ s/\s+$//; $l } @s;
print @l ? map { "  | $_\n" } @l : "  （还什么都没有）\n";
PL

mkdir -p "$T/home/.claude" "$T/proj" "$T/tmp"
git init -q "$T/proj"
# 第一次用的向导、信任这个目录都算答过了
printf '{"hasCompletedOnboarding":true,"officialMarketplaceAutoInstallAttempted":true,"officialMarketplaceAutoInstalled":true,"numStartups":5,"projects":{"%s":{"hasTrustDialogAccepted":true,"hasCompletedProjectOnboarding":true}}}\n' "$T/proj" >"$T/home/.claude/.claude.json"
[ -z "$saved" ] || printf '%s\n' "$saved" >"$T/home/.claude/settings.json"
perl "$T/api.pl" "$T/port" "$T/asked" 2>"$T/api.err" & api=$!
i=0
until [ -s "$T/port" ]; do
	i=$((i + 1)); [ "$i" -le 50 ] || { echo "假的接口起不来：$(cat "$T/api.err")" >&2; exit 2; }
	sleep 0.1
done
# _CLAUDE_CODE_ASSUME_FIRST_PARTY_BASE_URL：把假的接口当成官方的（不然别名、快速模式照第三方接口的规矩走）；
# SKIP_FAST_MODE 那两个：不去问服务器这个组织开没开快速模式（问不到就当没开）
# 管道的左边一直开着、什么都不写：script 读到头会先送一个 ^D（它也不认 FIFO）
while [ -d "$T" ]; do sleep 0.5; done | (cd "$T/proj" && exec script -q -t 0 "$T/out" env -i HOME="$T/home" CLAUDE_CONFIG_DIR="$T/home/.claude" TMPDIR="$T/tmp" PATH=/usr/bin:/bin:/usr/sbin:/sbin \
	TERM=xterm-256color LANG=en_US.UTF-8 CLAUDE_CODE_OAUTH_TOKEN=sk-ant-oat01-made-up-for-the-lab ANTHROPIC_BASE_URL="http://127.0.0.1:$(cat "$T/port")" \
	_CLAUDE_CODE_ASSUME_FIRST_PARTY_BASE_URL=1 HTTPS_PROXY=http://127.0.0.1:9 NO_PROXY=127.0.0.1 GIT_SSH_COMMAND=/usr/bin/false DISABLE_AUTOUPDATER=1 \
	CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 CLAUDE_CODE_SKIP_FAST_MODE_NETWORK_ERRORS=1 CLAUDE_CODE_SKIP_FAST_MODE_ORG_CHECK=1 \
	/bin/bash -c 'echo $$ >"$HOME/../pid"; stty cols 150 rows 45; exec "$0" "$@"' "$bin" "$@" "hi") >"$T/err" 2>&1 & sp=$!
main() { awk -F'\t' '$4 > 0 { found = 1 } END { exit !found }' "$T/asked" 2>/dev/null; }
i=0
until main; do
	[ "$i" -lt $((wait * 5)) ] && kill -0 "$sp" 2>/dev/null || break
	i=$((i + 1)); sleep 0.2
done
sleep 2   # 一起发的别的请求（起标题的）、屏幕上的回话
echo "Claude Code ${ver}，参数：${*:-（没有）}${saved:+，存着的设置：${saved}}"
[ ! -s "$T/asked" ] || awk -F'\t' '{ printf "  %-20s %-9s %-7s %s 个工具\n", $1, $2, $3, $4 }' "$T/asked"
rc=0
if ! main; then
	rc=1
	if kill -0 "$sp" 2>/dev/null; then echo "${wait} 秒里没有等到主对话的请求，屏幕上是："; else echo "Claude Code 自己退出了，没有主对话的请求："; fi
fi
[ "$rc" = 0 ] && [ -z "$screen" ] || perl "$T/screen.pl" "$T/out"
exit "$rc"
