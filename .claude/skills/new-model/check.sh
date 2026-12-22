#!/bin/bash
# /new-model 用（.claude/skills/new-model/SKILL.md「先看哪里过时了」）：cca 里跟着模型走的几张表，和外面现在的比。只看，什么都不改：
#   - 价格表（cli/src/cmd/cost.rs、cost/agy.rs）和三家官方的价格页（原文：地址加 .md）逐行比，算到今天该用的价；
#   - 名单（cli/src/core/tool.rs 的 Tool.models）和这台 Mac 上 Codex 的模型表、Antigravity 文档里的模型表比；
#   - 模型检测的参考库（lm-detector）里有没有检测会要的那几个，有没有价格表里还没有的、检测认不出系列的；
#   - 这台 Mac 上的 Claude Code 里有没有 INHERITED_RE 没拦的供应商开关。
#   bash .claude/skills/new-model/check.sh [--from 目录]
# --from：官方的页、参考库从这个目录里读（anthropic.md、openai.md、gemini.md、antigravity.md、bundle.json），不联网（试改过的页用）。
# 要看的行前面是「→」。退出码：0 没有要看的；1 有；2 用法不对、不在 cca 的仓库里。取不到、读不出来的也算要看的：不当成没问题
set -uo pipefail
export LC_ALL=en_US.UTF-8
from=""
case "$#:${1:-}" in
0:) ;;
2:--from) from=$2; [ -d "$from" ] || { echo "没有这个目录：$from" >&2; exit 2; } ;;
*) echo "用法：bash .claude/skills/new-model/check.sh [--from 目录]" >&2; exit 2 ;;
esac
top=$(git rev-parse --show-toplevel 2>/dev/null) && cd "$top" && [ -f cli/src/cmd/cost.rs ] || { echo "不在 cca 的仓库里" >&2; exit 2; }
COST=cli/src/cmd/cost.rs AGY=cli/src/cmd/cost/agy.rs TOOL=cli/src/core/tool.rs REVIEW=cli/src/cmd/review.rs ROUTE=cli/src/cmd/swarm/route.rs VERDICT=cli/src/cmd/fingerprint/verdict.rs
ANT_URL=https://platform.claude.com/docs/en/about-claude/pricing.md
OAI_URL=https://developers.openai.com/api/docs/pricing.md
GEM_URL=https://aistudio.google.com/docs/pricing.md
AGY_URL=https://antigravity.google/docs/models.md
# 官方还列着、价格表故意不收的：三种工具里早就没有的旧型号，不写代码的（语音、图片……）
OLD='^(gpt-4|gpt-5(\.[0-5])?(-|$)|gemini-[23][.-])|live|transcribe|translate|tts|image|audio|embedding|robotics|omni|decision'
# 官方不列了、价格表里留着的（以前的请求还照它算）：确认是下线了的才记进来。页上少了别的行都要看，一下子少一大片多半是那张表换了样子
GONE='^(claude-opus-4-8:fast|gpt-5\.3-codex|gemini-4-argon)$'
T=$(mktemp -d "${TMPDIR:-/tmp}/cca-new-model.XXXXXX") || exit 2
trap 'rm -rf "$T"' EXIT
bad=0 now=$(date +%s)
look() { bad=1; echo "→ $1"; }
join() { awk 'NR > 1 { printf "、" } { printf "%s", $0 } END { print "" }'; }   # 一行一个 → 用顿号连成一行

get() {   # get 文件名 地址：取到 $T/文件名（--from 时从那个目录里拿）
	if [ -n "$from" ]; then cp "$from/$1" "$T/$1" 2>/dev/null; else curl -q -fsSL --retry 2 --max-time 60 -o "$T/$1" "$2"; fi && [ -s "$T/$1" ]
}
value() { sed -n "s/^pub const $1: &str = \"\(.*\)\";/\1/p" "$COST"; }
rows() {   # rows 表名 文件：Rust 里那张表，一行一个「模型 数 数 …」（None 写成 -）
	awk -v head="const $1:" '
		index($0, head) { on = 1 }
		on { sub(/\/\/.*/, ""); all = all " " $0; if (/\];[ \t]*$/) exit }
		END { gsub(/\("/, "\n", all); gsub(/Some|[][()&;"]/, "", all); gsub(/None/, "-", all); gsub(/,/, " ", all); print all }' "$2" |
		sed 1d | awk 'NF { $1 = $1; print }'
}
today() {   # stdin：「P 模型 数 …」是表里的，「F 模型 从什么时候起 数 …」是按时间换的：打出今天用的那一组
	awk -v now="$now" '
		$1 == "P" { k = $2; $1 = $2 = ""; if (!(k in v)) order[++n] = k; v[k] = $0 }
		$1 == "F" && $3 + 0 <= now + 0 { k = $2; $1 = $2 = $3 = ""; v[k] = $0 }
		END { for (i = 1; i <= n; i++) print order[i] v[order[i]] }'
}
# 官方的页 → 一行一个「模型 数 数 …」，数的先后和 Rust 里的那张表一样。列的名字、先后变了就什么都不打（下面说读不出来）
ant_page() {
	awk -F'|' '
		function usd(x) { return match(x, /\$[0-9.]+/) ? substr(x, RSTART + 1, RLENGTH - 1) : "-" }
		function name(x) { if (!match(x, /Claude [A-Za-z]+ [0-9.]+/)) return ""; x = tolower(substr(x, RSTART, RLENGTH)); gsub(/[ .]/, "-", x); return x }
		/^#/ { fast = tolower($0) ~ /fast mode pricing/ }
		/^\| *Model *\| *Base input tokens *\| *5m cache writes *\| *1h cache writes *\| *Cache hits and refreshes *\| *Output tokens *\|/ { on = 1; next }
		/^\| *Model *\| *Input *\| *Output *\|/ && fast { on = 2; next }
		!/^\|/ { on = 0 }
		on && (k = name($2)) != "" {
			if (on == 2) { print k ":fast", usd($3), usd($4); next }
			print k ($2 ~ /prompts over/ ? ":long" : ""), usd($3), usd($4), usd($5), usd($6), usd($7) }' "$1"
}
oai_page() {   # Standard 的照 OPENAI_PRICES 的先后，Ultrafast 的写成是 Standard 的几倍（:ultra，同 OPENAI_ULTRA）
	awk -F'|' '
		function usd(x) { return match(x, /\$[0-9.]+/) ? substr(x, RSTART + 1, RLENGTH - 1) : "-" }
		BEGIN { m = split("Short context input,Short context cached input,Short context 30m write,Short context output,Long context input,Long context cached input,Long context 30m write,Long context output", want, ",") }
		/^### / { sect = $0 ~ /Standard pricing data/ && !seen++ ? 1 : $0 ~ /Ultrafast pricing data/ ? 2 : 0; split("", col); next }
		!sect { next }
		!/^\|/ { split("", col); next }
		/^\| *Model *\|/ { for (i = 2; i < NF; i++) { h = $i; gsub(/^ +| +$/, "", h); col[h] = i } next }
		/^\| *gpt-/ {
			split($2, w, " "); k = w[1]
			if (sect == 2) { x = usd($(col["Short context input"])); print k ":ultra", (std[k] + 0 ? x / std[k] : "-"); next }
			if ("Input" in col) { print k, usd($(col["Input"])), usd($(col["Cached input"])), "-", usd($(col["Output"])); next }
			s = k; for (i = 1; i <= m; i++) { if (!(want[i] in col)) next; s = s " " usd($(col[want[i]])) }
			std[k] = usd($(col[want[1]])); print s }' "$1"
}
gem_page() {
	awk '
		function put() { if (k != "" && a != "" && b != "" && c != "") print k, a, b, c; k = a = b = c = f = ""; std = 0 }
		/^## / { put(); if (match($0, /\{#gemini-[a-z0-9.-]+\}/)) k = substr($0, RSTART + 2, RLENGTH - 3); next }
		/^Standard *$/ { std = 1; next }
		/^(Batch|Flex|Priority) *$/ { std = 0 }
		!std { next }
		/^Input price/ { f = "a"; next }
		/^Output price/ { f = "b"; next }
		/^Context caching price/ { f = "c"; next }
		/^(Grounding|Used to)/ { f = "" }
		f != "" && match($0, /\$[0-9.]+/) {
			x = substr($0, RSTART + 1, RLENGTH - 1)
			if (f == "a" && a == "") a = x
			if (f == "b" && b == "") b = x
			if (f == "c" && c == "") c = x }
		END { put() }' "$1"
}
compare() {   # compare 哪一家 地址：$T/ours（表里的）和 $T/page（官方的）逐行比
	[ -s "$T/ours" ] || { look "$1：表里的读不出来（改了名字、写法？自己看 ${COST}、${AGY}）"; return; }
	[ -s "$T/page" ] || { look "$1：官方的价格页读不出来（换了样子？自己看 $2，再改这个脚本）"; return; }
	awk -v who="$1" -v old="$OLD" -v known="$GONE" '
		function norm(  i, s) { s = ""; for (i = 2; i <= NF; i++) s = s (i > 2 ? " / " : "") ($i == "-" ? "-" : sprintf("%g", $i)); return s }
		function add(list, x) { return list (list == "" ? "" : "、") x }
		NR == FNR { ours[$1] = norm(); order[++n] = $1; next }
		{ page[$1] = norm(); if (!($1 in ours)) { if ($1 ~ old) skip++; else more = add(more, $1 "（" page[$1] "）") } }
		END {
			for (i = 1; i <= n; i++) { k = order[i]
				if (!(k in page)) { if (k ~ known) gone = add(gone, k); else lost = add(lost, k) }
				else if (page[k] == ours[k]) same++
				else print "→ " who "：" k " 表里 " ours[k] "，官方 " page[k] }
			if (more != "") print "→ " who "：官方有、表里没有的：" more
			if (lost != "") print "→ " who "：表里有、官方的页上没有的：" lost "（真下线了的表里那一行留着、记进这个脚本的 GONE；一下子少了一大片的是那张表换了样子）"
			print "  " who "：" same + 0 " 行和官方一样" (gone == "" ? "" : "；已经下线、表里留着的（以前的请求还照它算）：" gone) (skip ? "；故意不收的旧型号 " skip " 个" : "") }' "$T/ours" "$T/page" >"$T/said"
	cat "$T/said"
	if grep -q '^→' "$T/said"; then bad=1; fi
}

echo "价格表（$(value COST_PRICES_DATE) 核对的，COST_BUILD $(value COST_BUILD)）："
if get anthropic.md "$ANT_URL"; then
	{ rows CLAUDE_PRICES "$COST"; rows CLAUDE_LONG "$COST" | awk '{ $1 = $1 ":long"; $2 = ""; print }'; rows CLAUDE_FAST "$COST" | awk '{ $1 = $1 ":fast"; print }'; } >"$T/ours"
	ant_page "$T/anthropic.md" >"$T/page"
	compare Claude "$ANT_URL"
else look "Claude：官方的价格页取不到（${ANT_URL}）"; fi
if get openai.md "$OAI_URL"; then
	end=$(sed -n 's/^const ULTRA_PROMO_END: f64 = \([0-9]*\).*/\1/p' "$COST")
	{ { rows OPENAI_PRICES "$COST" | sed 's/^/P /'; rows OPENAI_FROM "$COST" | sed 's/^/F /'; } | today
		rows OPENAI_ULTRA "$COST" | awk -v late="$((now >= ${end:-0}))" '{ print $1 ":ultra", late ? $3 : $2 }'; } >"$T/ours"
	oai_page "$T/openai.md" >"$T/page"
	compare ChatGPT "$OAI_URL"
else look "ChatGPT：官方的价格页取不到（${OAI_URL}）"; fi
if get gemini.md "$GEM_URL"; then
	{ rows GEMINI_PRICES "$AGY" | sed 's/^/P /'; rows GEMINI_FROM "$AGY" | sed 's/^/F /'; } | today >"$T/ours"
	gem_page "$T/gemini.md" >"$T/page"
	compare Gemini "$GEM_URL"
else look "Gemini：官方的价格页取不到（${GEM_URL}）"; fi

echo "名单（Tool.models）："
awk '/^ *models: &\[/ { on = 1; n++ }
	on { s = $0; sub(/\/\/.*/, "", s); end = s ~ /\],/; while (match(s, /"[^"]+"/)) { print n, substr(s, RSTART + 1, RLENGTH - 2); s = substr(s, RSTART + RLENGTH) } if (end) on = 0 }' "$TOOL" >"$T/models"
list() { awk -v n="$1" '$1 == n { print $2 }' "$T/models"; }   # 第几种工具的：1 Claude Code、2 Codex、3 Antigravity
[ "$(cut -d' ' -f1 "$T/models" | sort -u | join)" = 1、2、3 ] || look "Tool.models 读不出来（改了写法？自己看 ${TOOL}）"
echo "  Claude Code：$(list 1 | join)（别名，出了新版本不用改）；快速模式下换成 $(rows FAST_PIN "$TOOL" | sed 's/ / → /' | join)（最新的那一代有没有快速模式用 claude-lab.sh 看）"
cache=~/.codex/models_cache.json
if [ -s "$cache" ] && jq -r '.models[] | select(.visibility == "list") | .slug' "$cache" >"$T/codex" 2>/dev/null && [ -s "$T/codex" ]; then
	ver=$(jq -r '.client_version // "?"' "$cache")
	if [ "$(list 2)" = "$(cat "$T/codex")" ]; then echo "  Codex：和 Codex ${ver} 的模型表一样（$(list 2 | join)）"
	else look "Codex：名单是 $(list 2 | join)；这台 Mac 上 Codex ${ver} 的模型表是 $(join <"$T/codex")"; fi
else look "Codex：读不到这台 Mac 上 Codex 的模型表（${cache}）"; fi
# Antigravity 的模型是服务器给的（新的不一定写在程序里），照官方文档的表比。那里写的是 Gemini Neon，不带主版本号：两边都去掉再比
if get antigravity.md "$AGY_URL" && awk -F'|' '
	/^\| *Model *\|/ { on = 1; next }
	!/^\|/ { on = 0 }
	on && match($2, /(Gemini|Claude|GPT)[ -][A-Za-z0-9. ]*[A-Za-z0-9]/) {
		x = tolower(substr($2, RSTART, RLENGTH)); if (x ~ /^claude/) gsub(/\./, "-", x); gsub(/ /, "-", x); print x }' "$T/antigravity.md" >"$T/agy" && [ -s "$T/agy" ]; then
	major() { sed -E 's/^gemini-[0-9]+-/gemini-/' | sort -u; }
	major <"$T/agy" >"$T/agy-page"; list 3 | major >"$T/agy-list"
	new=$(comm -13 "$T/agy-list" "$T/agy-page" | grep -vE "$OLD" | join) gone=$(comm -23 "$T/agy-list" "$T/agy-page" | join)
	[ -z "$new" ] || look "Antigravity：官方文档的模型表里有、名单里没有的：${new}"
	[ -z "$gone" ] || look "Antigravity：名单里有、官方文档的模型表里没有的：${gone}"
	[ -n "$new$gone" ] || echo "  Antigravity：和官方文档的模型表一样（$(list 3 | join)）"
else look "Antigravity：官方文档的模型表取不到、读不出来（${AGY_URL}）"; fi
missing() {   # stdin 一行「哪一处 工具 模型」：打出名单里没有的（bash 3.2 解析不了 $(…) 里的 case，放在函数里）
	while read -r what tool m; do
		case "$tool" in claude) n=1 ;; codex) n=2 ;; *) n=3 ;; esac
		list "$n" | grep -qxF -- "$m" || echo "${what}的 ${m}"
	done
}
# 维护者定的默认的：并行评审用哪个（Knobs::usual）、协作的判别器先推荐哪个（DEFAULT）。换不换要先问，名单里没有了的一定要换
{ sed -nE 's/.*Kind::([A-Z][a-z]*) => \("([a-z][^"]*)", "[a-z]*", (true|false)\),.*/评审 \1 \2/p' "$REVIEW" | awk '{ print $1, tolower($2), $3 }'
	sed -n '/^const DEFAULT: /,/;$/p' "$ROUTE" | grep -oE '"(claude|codex|agy):[^"]+"' | tr -d '"' | sed 's/:/ /; s/^/协作 /'; } >"$T/usual"
if [ -s "$T/usual" ]; then
	lost=$(missing <"$T/usual" | join)
	echo "  默认的（维护者定的，要换先问）：$(awk '{ w[$1] = w[$1] (w[$1] == "" ? "" : "、") $3 } END { print "评审 " w["评审"] "；协作先推荐 " w["协作"] }' "$T/usual")"
	[ -z "$lost" ] || look "默认的里有、名单里没有的：${lost}"
else look "默认的读不出来（改了写法？自己看 ${REVIEW}、${ROUTE}）"; fi

asked() {   # stdin 一行「工具 系列」：打出检测会要的型号，没有的是「? 系列」。Claude Code 给的是别名，指的是最新的那一代（价格表里排在最前面的）；
	# Codex、Antigravity 是名单里这个系列排在最前面的（verdict.rs 的 request_model）
	while read -r tool s; do
		case "$tool" in
		Claude) m=$(rows CLAUDE_PRICES "$COST" | cut -d' ' -f1 | grep -m1 -- "-${s}-") ;;
		Codex) m=$(list 2 | grep -m1 -- "$s") ;;
		*) m=$(list 3 | grep -m1 -- "$s") ;;
		esac
		echo "${m:-? $s}"
	done
}
libs=$(sed -n 's/^FP_SOURCES="\([^"]*\)".*/\1/p' cca)   # lm-detector 的网站和镜像，依次试
got=""
for src in $libs; do if get bundle.json "${src}bundle.json"; then got=1; break; fi; done
if [ -n "$got" ] && jq -r '.models[] | select(.family == "claude" or .family == "gpt" or .family == "gemini") | .id' "$T/bundle.json" >"$T/lib" 2>/dev/null && [ -s "$T/lib" ]; then
	sed -E '/^claude-/s/\./-/g' "$T/lib" | sort -u >"$T/lib-names"
	echo "参考库（lm-detector，$(jq -r .built_at "$T/bundle.json")）："
	# 检测查哪两个系列：verdict.rs 的 targets，一行「工具 系列」
	sed -nE 's/.*Kind::([A-Z][a-z]*) => \[t\("([a-z]+)", [^)]*\), t\("([a-z]+)", [^)]*\)\],.*/\1 \2 \1 \3/p' "$VERDICT" | xargs -n 2 >"$T/series"
	[ "$(cut -d' ' -f1 "$T/series" | join)" = Claude、Claude、Codex、Codex、Agy、Agy ] || look "检测查哪两个系列读不出来（改了写法？自己看 ${VERDICT}）"
	asked <"$T/series" >"$T/asked"
	none=$(sed -n 's/^? //p' "$T/asked" | join) miss=$(grep -v '^?' "$T/asked" | sort -u | comm -23 - "$T/lib-names" | join)
	[ -z "$none" ] || look "检测要查的系列，名单里一个型号都没有：${none}"
	if [ -n "$miss" ]; then look "检测会要的、库里还没有的：${miss}（cca 会说「参考数据里还没有」、不给结论，等它收了自己就好）"
	else echo "  检测会要的都收了：$(grep -v '^?' "$T/asked" | join)"; fi
	# 检测认得的系列（verdict.rs 的 family）：不在里面的，回复像它时混在旧型号里算
	ranks=$(sed -nE 's/.*Kind::[A-Z][a-z]* => \("[a-z]+", &\[("[a-z", ]+)\]\),.*/\1/p' "$VERDICT" | tr -d '" ' | tr ',\n' '||' | sed 's/|$//')
	odd=$(grep -vE "$OLD" "$T/lib-names" | grep -vE -- "-(${ranks:-没有})(-|\$)" | join)
	if [ -z "$ranks" ]; then look "检测认得哪些系列读不出来（改了写法？自己看 ${VERDICT}）"
	elif [ -n "$odd" ]; then look "库里有、检测认不出系列的：${odd}（verdict.rs 的 family）"; fi
	{ rows CLAUDE_PRICES "$COST"; rows OPENAI_PRICES "$COST"; rows GEMINI_PRICES "$AGY"; } | cut -d' ' -f1 | sort -u >"$T/priced"
	more=$(comm -13 "$T/priced" "$T/lib-names" | grep -vE "$OLD" | join)
	[ -z "$more" ] || look "库里有、价格表里没有的：${more}"
else look "参考库取不到、读不出来（${libs:-cca 的 FP_SOURCES 读不出来}）"; fi

claude=$(command -v claude || true)
re=$(sed -n "s/^INHERITED_RE='\(.*\)'\$/\1/p" cca)
if [ -n "$claude" ] && [ -n "$re" ]; then
	# 字符串挨着放：一段里可能连着好几个名字，按开头切开、去掉后面粘着的别的 CLAUDE_…。不换服务商的几个开关不用拦
	LC_ALL=C grep -aoE 'CLAUDE_CODE_USE_[A-Z0-9_]+' "$claude" | awk '{ n = split($0, w, "CLAUDE_CODE_USE_"); for (i = 2; i <= n; i++) { s = w[i]; sub(/CLAUDE_.*/, "", s); print "CLAUDE_CODE_USE_" s } }' |
		sort -u >"$T/switches"
	grep -vE "$re" "$T/switches" | grep -vE '_(CCR_V2|COWORK_PLUGINS|NATIVE_FILE_SEARCH|POWERSHELL_TOOL)$' >"$T/use"
	ver=$("$claude" --version 2>/dev/null | awk '{ print $1; exit }')
	if ! grep -qx CLAUDE_CODE_USE_BEDROCK "$T/switches"; then look "供应商开关没查：${claude} 里一个都找不到（是个壳，不是那个程序？）"
	elif [ -s "$T/use" ]; then look "Claude Code ${ver}：没拦的 CLAUDE_CODE_USE_ 开关：$(join <"$T/use")（换服务商的补进 INHERITED_RE 和 CRED_ENV）"
	else echo "Claude Code ${ver}：换服务商的开关（CLAUDE_CODE_USE_…）都拦着"; fi
else look "供应商开关没查：这台 Mac 上没有 claude，或者 cca 的 INHERITED_RE 读不出来"; fi
exit "$bad"
