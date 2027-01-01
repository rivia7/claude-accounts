#!/bin/bash
# iOS App：编、查、在模拟器里截图。要 Xcode 和 iOS 模拟器的运行时（xcodebuild -downloadPlatform iOS）。见 docs/dev/ios.md「测试」。
#   bash ios/test.sh               编（模拟器、调试版）、查 SwiftTerm 编进去的是去掉了图形协议的那一份、在模拟器里跑 SwiftTerm 的自检、
#                                  演示模式各页浅色 / 深色截图，系统字号最大时的几页（ios/build/shots/）
#   bash ios/test.sh --build       只编（模拟器的调试版 + 真机的正式版，不签名），不开模拟器
#   bash ios/test.sh --check 派生数据目录 cca.app   不编，只查编好的正式版（SwiftTerm、TestDriver、ATS、通知扩展、提示音、小组件那六项）：testflight.sh 拿它查归档
# 端到端（真的服务器、真的 cca、模拟器里的 App 配对、接入、敲键）在 tests/ios_kit.rs 的 in_the_simulator：它先跑这里的编译那一步
# 模拟器开着要占几 GB 内存（里面的系统几百个进程，活动监视器里算在 SimulatorTrampoline 上）：一台一台开，用完就关，中途出错退出也关
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"
OUT="$HERE/build"
DD="$OUT/dd"
DEVICE_NAME="cca-test iPhone"
BUNDLE=com.cca.remote
fail() { echo "✗ $*" >&2; exit 1; }
ok() { echo "✓ $*"; }

# 查正式版的六项，testflight.sh 拿它们（--check）再查一遍归档：
# SwiftTerm 编进去的是 swiftterm-parser.sh 换过那两行的那一份，不是上游原样的（macos/Vendor/SwiftTerm/README.md「不要的功能」）
swiftterm_patched() {   # 派生数据目录
	local lists list
	lists=$(find "$1/Build/Intermediates.noindex" -name SwiftTerm.SwiftFileList)
	[ -n "$lists" ] || fail "找不到 SwiftTerm 的编译清单（${1}）"
	for list in $lists; do
		grep -q "DerivedSources/EscapeSequenceParser.swift" "$list" || fail "SwiftTerm 没编换过的 EscapeSequenceParser.swift（${list}）"
		if grep -q "Vendor/SwiftTerm/Sources/SwiftTerm/EscapeSequenceParser.swift" "$list"; then fail "SwiftTerm 编了上游原样的 EscapeSequenceParser.swift（${list}）"; fi
	done
}
# 正式版里没有测试用的那一段（TestDriver）
no_test_driver() {   # cca.app
	if grep -rqa "cca-test: " "$1"; then fail "正式版里带着测试用的 TestDriver（${1}）"; fi
}
# Info.plist 关了 ATS（NSAllowsArbitraryLoads）：不然钉住的自签证书在 delegate 认了以后还被 ATS 照系统的规则拒掉，公网上的服务器
# 全都连不上（-1200 / -9802，App 说「连不上服务器」）。本机地址 ATS 不管：模拟器里连 127.0.0.1 的端到端测不出来，只能在这里查
ats_lets_us_pin() {   # cca.app
	[ "$(plutil -extract NSAppTransportSecurity.NSAllowsArbitraryLoads raw -o - "$1/Info.plist" 2>/dev/null)" = true ] ||
		fail "Info.plist 里没有 NSAppTransportSecurity.NSAllowsArbitraryLoads：钉住的自签证书会被 ATS 拒掉（${1}）"
}
# 通知扩展（ios/Notify）编进去了：推来的通知靠它解开（没有它时锁屏上只有推送里写的「远程会话里有新的通知」那一句）；版本号、构建号
# 和 App 的一样（App Store Connect 不收不一样的）；两边的 Info.plist 写着同一个共用的钥匙串分组（通知密钥在那里，docs/dev/ios.md「推送」）
notify_embedded() {   # cca.app
	local x="$1/PlugIns/notify.appex" k v
	[ -f "$x/Info.plist" ] || fail "App 里没有通知扩展（${x}）"
	[ "$(plutil -extract NSExtension.NSExtensionPointIdentifier raw -o - "$x/Info.plist" 2>/dev/null)" = com.apple.usernotifications.service ] ||
		fail "通知扩展的 NSExtensionPointIdentifier 不是 com.apple.usernotifications.service（${x}）"
	for k in CFBundleShortVersionString CFBundleVersion CcaKeychainGroup; do
		v=$(plutil -extract "$k" raw -o - "$1/Info.plist" 2>/dev/null) || fail "App 的 Info.plist 里没有 ${k}"
		[ "$(plutil -extract "$k" raw -o - "$x/Info.plist" 2>/dev/null)" = "$v" ] || fail "通知扩展的 ${k} 和 App 的不一样"
	done
	case "$v" in *com.cca.remote.shared) ;; *) fail "CcaKeychainGroup 不是 …com.cca.remote.shared：${v}" ;; esac
}
# 小组件（ios/Widgets）编进去了；版本号、构建号和 App 的一样；Info.plist 写着同一个共用的钥匙串分组（App 写给它的那一份在那里，
# docs/dev/ios.md「小组件」）
widgets_embedded() {   # cca.app
	local x="$1/PlugIns/widgets.appex" k v
	[ -f "$x/Info.plist" ] || fail "App 里没有小组件（${x}）"
	[ "$(plutil -extract NSExtension.NSExtensionPointIdentifier raw -o - "$x/Info.plist" 2>/dev/null)" = com.apple.widgetkit-extension ] ||
		fail "小组件的 NSExtensionPointIdentifier 不是 com.apple.widgetkit-extension（${x}）"
	for k in CFBundleShortVersionString CFBundleVersion CcaKeychainGroup; do
		v=$(plutil -extract "$k" raw -o - "$1/Info.plist" 2>/dev/null) || fail "App 的 Info.plist 里没有 ${k}"
		[ "$(plutil -extract "$k" raw -o - "$x/Info.plist" 2>/dev/null)" = "$v" ] || fail "小组件的 ${k} 和 App 的不一样"
	done
}
# 通知的两声提示音（ios/Sounds/，docs/dev/ios.md「App」的 Sounds/）：App 和通知扩展里各带着一份，和仓库里的一样
sounds_embedded() {   # cca.app
	local s
	for s in done.caf ask.caf; do
		cmp -s "$HERE/Sounds/$s" "$1/$s" || fail "App 里没有提示音 ${s}，或者和 ios/Sounds/ 里的不一样（${1}）"
		cmp -s "$HERE/Sounds/$s" "$1/PlugIns/notify.appex/$s" || fail "通知扩展里没有提示音 ${s}，或者和 ios/Sounds/ 里的不一样（${1}）"
	done
}
if [ "${1:-}" = --check ]; then swiftterm_patched "$2"; no_test_driver "$3"; ats_lets_us_pin "$3"; notify_embedded "$3"; sounds_embedded "$3"; widgets_embedded "$3"; exit 0; fi

command -v xcodebuild >/dev/null && xcodebuild -version >/dev/null 2>&1 || fail "要 Xcode（只有命令行工具编不了 iOS App）"
mkdir -p "$OUT"

build() {   # 配置 SDK 目标 日志。同时编几样问 tests/jobs.sh（macOS 上默认三分之一的核，JOBS=N 另给）
	xcodebuild -project "$HERE/cca.xcodeproj" -scheme cca -configuration "$1" -sdk "$2" -destination "$3" -derivedDataPath "$DD" \
		-jobs "$(bash "$ROOT/tests/jobs.sh")" build "${@:5}" >"$4" 2>&1 || { grep -E "error:" "$4" | sort -u | head -20 >&2; fail "没编过（${1}，${2}；全部输出在 ${4}）"; }
	# cca 自己的代码不许有警告（SwiftTerm 是上游的，照它自己的写法）
	if grep -E "^/.*warning:" "$4" | grep -v "/Vendor/\|/macos/Vendor/" | sort -u | grep .; then fail "有警告（${1}，${2}）"; fi
}

build Debug iphonesimulator 'generic/platform=iOS Simulator' "$OUT/build-sim.log"
ok "编好了：模拟器的调试版"
build Release iphoneos 'generic/platform=iOS' "$OUT/build-device.log" CODE_SIGNING_ALLOWED=NO
ok "编好了：真机的正式版（没签名）"

swiftterm_patched "$DD"
grep -q "case 0x47: break" "$DD/Build/Intermediates.noindex/cca.build/Debug-iphonesimulator/SwiftTerm.build/DerivedSources/EscapeSequenceParser.swift" ||
	fail "换过的 EscapeSequenceParser.swift 不对"
ok "SwiftTerm 编的是去掉了图形协议的那一份"
# 调试版里得有 TestDriver，不然下一条查不出什么（它在 cca.debug.dylib 里，所以整个 .app 都查）
grep -rqa "cca-test: " "$DD/Build/Products/Debug-iphonesimulator/cca.app" || fail "调试版里没找到 TestDriver：这一条查不出什么了，改一改"
no_test_driver "$DD/Build/Products/Release-iphoneos/cca.app"
ok "正式版里没有测试用的 TestDriver"
ats_lets_us_pin "$DD/Build/Products/Debug-iphonesimulator/cca.app"
ats_lets_us_pin "$DD/Build/Products/Release-iphoneos/cca.app"
ok "两个版本的 Info.plist 都关了 ATS（钉住自签证书要它）"
notify_embedded "$DD/Build/Products/Debug-iphonesimulator/cca.app"
notify_embedded "$DD/Build/Products/Release-iphoneos/cca.app"
ok "两个版本里都有通知扩展，版本号、钥匙串分组和 App 的一样"
widgets_embedded "$DD/Build/Products/Debug-iphonesimulator/cca.app"
widgets_embedded "$DD/Build/Products/Release-iphoneos/cca.app"
ok "两个版本里都有小组件，版本号、钥匙串分组和 App 的一样"
# 提示音就是 ios/tools/make-sounds 合成的那两声（改了声音忘了重新生成、手改了文件都查得出来）
xcrun swiftc -O "$HERE/tools/make-sounds/main.swift" -o "$OUT/make-sounds" >"$OUT/make-sounds.log" 2>&1 ||
	{ cat "$OUT/make-sounds.log" >&2; fail "make-sounds 没编过"; }
"$OUT/make-sounds" --check "$HERE/Sounds" >/dev/null || fail "ios/Sounds/ 里的提示音和 ios/tools/make-sounds 合成的不一样：改了声音以后用它重新生成"
sounds_embedded "$DD/Build/Products/Debug-iphonesimulator/cca.app"
sounds_embedded "$DD/Build/Products/Release-iphoneos/cca.app"
ok "提示音是 make-sounds 合成的那两声，两个版本的 App、通知扩展里都带着"
[ "${1:-}" = "--build" ] && exit 0

# ---- 模拟器 ----
# 不用 python3（仓库里不用 Python）：照 simctl 给人看的那种输出取，先后和 -j 的一样
UDID=$(xcrun simctl list devices available | sed -n "s/^ *${DEVICE_NAME} (\([0-9A-F-]\{36\}\)) .*/\1/p" | sed -n 1p)
if [ -z "$UDID" ]; then
	RT=$(xcrun simctl list runtimes available | sed -n 's/^iOS .* - \(com\.apple\.CoreSimulator\.SimRuntime\.iOS-[^ ]*\) *$/\1/p' | tail -1)
	TYPE=$(xcrun simctl list devicetypes | sed -n -e '/Max/d' -e 's/^iPhone[^(]*Pro[^(]* (\(com\.apple\.CoreSimulator\.SimDeviceType\.[^)]*\)) *$/\1/p' | tail -1)
	[ -n "$RT" ] && [ -n "$TYPE" ] || fail "找不到 iOS 模拟器的运行时或者 iPhone Pro 的机型（xcrun simctl list）"
	UDID=$(xcrun simctl create "$DEVICE_NAME" "$TYPE" "$RT")
fi
# 这个脚本开的模拟器退出时关掉（中途出错退出也关）：以前开了不关，一开好几天，一直占着几 GB 内存（2026-11-29 维护者）。
# tests/ios_kit.rs 的模拟器测试要用时自己再开
SIMS_UP=""
sims_down() {
	local s
	for s in $SIMS_UP; do
		xcrun simctl ui "$s" content_size large >/dev/null 2>&1 || true   # 截大字号截到一半停了的，调回平常的
		xcrun simctl shutdown "$s" >/dev/null 2>&1 || true
	done
}
trap sims_down EXIT
SIMS_UP="$UDID"
xcrun simctl bootstatus "$UDID" -b >/dev/null
ok "模拟器：${DEVICE_NAME}（${UDID}）"
echo "$UDID" >"$OUT/simulator"

# SwiftTerm 的自检（和 Mac App 同一份 macos/tools/swiftterm-check）：编成模拟器上的命令行程序，链 App 用的那一份 SwiftTerm，在模拟器里跑
SIMSDK=$(xcrun --sdk iphonesimulator --show-sdk-path)
PRODUCTS="$DD/Build/Products/Debug-iphonesimulator"
xcrun --sdk iphonesimulator swiftc -O -swift-version 5 -suppress-warnings -target arm64-apple-ios26.0-simulator -sdk "$SIMSDK" \
	-F "$PRODUCTS" -framework SwiftTerm "$ROOT/macos/tools/swiftterm-check/main.swift" -o "$OUT/swiftterm-check" >"$OUT/check-build.log" 2>&1 ||
	{ cat "$OUT/check-build.log" >&2; fail "SwiftTerm 的自检没编过"; }
xcrun simctl spawn "$UDID" "$OUT/swiftterm-check" >"$OUT/check.log" 2>&1 || { cat "$OUT/check.log" >&2; fail "SwiftTerm 的自检没过：图形协议没关掉"; }
ok "SwiftTerm 的自检（在模拟器里）：图形协议确实不处理"

# 截图：演示模式的几页，浅色、深色
APP="$PRODUCTS/cca.app"
xcrun simctl install "$UDID" "$APP"
# 小组件登记上了（系统认得它，主屏幕加小组件的列表里有它；加到主屏幕上要手动，截不了：下面截的是照小组件的尺寸画的）
for _ in 1 2 3 4 5 6 7 8 9 10; do
	xcrun simctl spawn "$UDID" pluginkit -m -p com.apple.widgetkit-extension 2>/dev/null | grep -q "$BUNDLE\.widgets" && break
	sleep 1
done
xcrun simctl spawn "$UDID" pluginkit -m -p com.apple.widgetkit-extension 2>/dev/null | grep -q "$BUNDLE\.widgets" ||
	fail "模拟器里没登记上小组件（${BUNDLE}.widgets）"
ok "小组件在模拟器里登记上了"
SHOTS="$OUT/shots"
rm -rf "$SHOTS"
mkdir -p "$SHOTS"
SIM="$UDID"
shot() {   # 文件名 启动参数…（都在演示模式里，在 SIM 那台模拟器上；有终端的等它接上、画出来）
	local wait=3
	# 看板要展开一条的全文：再进一次启动器（同一台手机两次要隔 3.2 秒）
	case "$1" in
	# 会话共享：share-control 停在电脑上的 cca 问的那一句（进两次启动器），share-link 是同意了、链接开好了（进三次）
	terminal | terminal-full | terminal-keys | terminal-review | terminal-review-bigtext | ipad-deck | ipad-deck-full | ipad-deck-keys | swarm-board | share-control) wait=7 ;;
	share-link) wait=12 ;;
	schedule*) wait=6 ;;   # 定时任务：列表查回来以后再进一次启动器要；往下滚的另要一会儿
	cemetery* | ipad-cemetery) wait=5 ;;   # 夜景一打开从左到右长出来，等它画完
	esac
	xcrun simctl terminate "$SIM" "$BUNDLE" >/dev/null 2>&1 || true
	xcrun simctl launch "$SIM" "$BUNDLE" -demo "${@:2}" >/dev/null
	sleep "$wait"
	xcrun simctl io "$SIM" screenshot "$SHOTS/$1-$mode.png" >/dev/null 2>&1
}
# 装好后头一次启动慢（3 秒时还在淡入）：先空跑一次
xcrun simctl launch "$UDID" "$BUNDLE" -demo >/dev/null
sleep 6
for mode in light dark; do
	xcrun simctl ui "$UDID" appearance "$mode"
	for screen in list accounts account stats cost cost-sessions cost-sessions-usd review-map account-cost sharing terminal terminal-full terminal-keys pair settings launch launch-pick launch-project launch-projects sort tutorial whatsnew toast; do
		shot "$screen" -screen "$screen"
	done
	# 总览换到 ChatGPT、只看 Pro 套餐的样子；折合金额按天看
	shot accounts-codex -screen accounts -tool codex
	shot accounts-pro -screen accounts -plan Pro
	# 总览紧凑的样子（一个账号一行）
	shot accounts-compact -screen accounts -layout compact
	shot cost-days -screen cost -days
	# 折合金额只看一台设备（演示数据的编号在 Demo.swift 的 DemoAccounts）：工作室的 Mac mini（studio-mac：它用过的账号和它的「无法识别账号」）；
	# 「工作」那个账号只看 lab-studio 的那一份
	shot cost-device -screen cost -scope d:5e1f0a2b3c4d6e7f
	shot account-cost-device -screen account-cost -scope d:6f2a1b3c4d5e7f80
	# 新手教程的最后一步；账号页不带提示卡片（每周用量、折合金额两张图对齐的样子）
	shot tutorial-last -screen tutorial -step 4
	shot account-notips -screen account -tips off
	# 总览不带提示卡片（卡片上出口的问题、右上角的小标记、电脑报的问题）；出口有问题的账号（MacBook Air 上的「副号」）的那一页：
	# 「下一步」那句话、「网络出口」一节、「远程会话」开关关着时会话那一节的说法
	shot accounts-notips -screen accounts -tips off
	shot account-exit -screen account -account 5 -tips off
	# 总览换到 Antigravity（MacBook Air 一组最上面的「cca 有新版本」、路由器选错了节点的「Gemini」），那个账号的那一页
	shot accounts-agy -screen accounts -tool agy -tips off
	shot account-node -screen account -account 6 -tips off
	# 远程管理（工作室的 Mac mini 让这台手机管理它）：ChatGPT 账号「个人」那一页（改别名的笔、刷新用量、重置额度…）、重置前问的那几句、
	# 调整 Claude 账号的顺序、请它关掉「远程会话」以后的会话列表（底下说做好了，多一行「打开远程会话」）
	shot account-manage -screen account -account 1 -tips off
	# 模型检测：「工作」（Fable 正常、Opus 疑似降智，能请电脑再检测）、MacBook Air 上只看的那个（仅供参考、额度用完了）
	shot account-fp -screen account-fp -tips off
	shot account-fp-view -screen account-fp -account 4 -tips off
	# 实际模型：MacBook Air 上的「Gemini」（近 30 天有两种与选的模型不一致），下面是那台电脑上无法识别账号的那一份
	shot account-actual -screen account-actual -account 6 -tips off
	# 给账号的浏览器选机型和系统的那一页（「浏览器」一节的「更多」里）
	shot browser-pick -screen browser-pick -tips off
	# 所有账号的浏览器那一页（「共享与同步」页上那台电脑、账号页的「更多」里）
	shot browsers -screen browsers -tips off
	# 「账号风控」那一页（总览那台电脑名字下面那一行推进来的）：每种工具一个「检测」开关，默认只有 Claude 开着
	shot risk -screen risk -tips off
	# 那一页切换到「SafeGuard」：每个 Claude 账号触发过几次、建议停到什么时候
	shot safeguard -screen safeguard -tips off
	# 那一页切换到「Claude 墓碑」：两个在用、六个已封号（一个没有使用记录）、一个移出了账号列表的。最上面的夜景；分组对比（按套餐、按来源）；
	# 只看 Max 的；已封号的那几行（标套餐、来源的小胶囊）；最后已移出或删除的
	shot cemetery -screen cemetery -tips off
	shot cemetery-compare -screen cemetery -scroll compare -tips off
	shot cemetery-source -screen cemetery -axis source -scroll compare -tips off
	shot cemetery-max -screen cemetery -group max -tips off
	shot cemetery-tombs -screen cemetery -scroll tombs -tips off
	shot cemetery-end -screen cemetery -scroll end -tips off
	shot manage-ask -screen manage-ask -tips off
	shot alias-teams -screen alias-teams -tips off
	shot alias-ask -screen alias-ask -tips off
	shot reorder -screen reorder
	shot list-manage -screen list-manage
	# 并行评审：Codex 的会话里评审有意见等着定（终端上面那一排「交给 ChatGPT」「不交」）；评审导图顶上的「并行评审怎么用」点开了的样子
	shot terminal-review -screen terminal-review -tips off
	shot review-guide -screen review-guide -tips off
	# 多账号协作：领队那一行的「看板」（展开另存了全文的那一条）、「⋯」里的「判别器…」（在改一类）
	shot swarm-board -screen swarm-board
	shot swarm-route -screen swarm-route
	# 会话共享：给 Team 里的设备（挑了一台；另一台已经共享着）、让它操作前问的那一句、给 Team 外面的人开好的链接；别人共享来的：没配对过电脑
	# 只有它的那一页、点了别人给的链接先问的那一句
	shot share -screen share
	shot share-control -screen share-control
	shot share-link -screen share-link
	shot shared-only -screen shared-only
	shot shared-ask -screen shared-ask
	# 定时任务（「远程会话」页顶上切换过去的）：任务、往下滚到最近的运行和推荐的；改一个任务的那一页，往下滚到什么时候、账号；照推荐的加一个；
	# 改了文件、还没定合不合并的那一次的详情
	shot schedule -screen schedule -tips off
	shot schedule-runs -screen schedule -tips off -down 900
	shot schedule-task -screen schedule-task -tips off
	shot schedule-when -screen schedule-task -tips off -down 700
	shot schedule-new -screen schedule-new -tips off
	shot schedule-run -screen schedule-run -tips off
	# 小组件（照小组件的尺寸画的，GlanceGallery）：Claude 的小、中、大和锁屏上的；ChatGPT、Antigravity 的，还没配对过时的
	shot widgets -screen widgets
	shot widgets-more -screen widgets-more
done
# 系统的字号调到最大（「辅助功能」里的）：胶囊、套餐徽章、改别名的圆按钮跟着长大，字没有被切掉、没有戳出来（docs/dev/ios.md「App」）。截完调回来。
# 折合金额（合计、账号页上的）看的是金额、「刷新」没有挤成省略号，图下面的日期不碰到一起。用量统计看的是表头（日期不叠在一起）和各行（名字没有挤掉，
# 数写在名字下面），最大一档时落到标签栏下面了，用小三档的。会话列表、账号风控、墓碑、新建会话、「选择项目」看的是名字、路径、徽章写全了，开关、按钮、勾换到了下面，
# 整页不比屏幕宽；小组件看的是名字没有挤掉（放不下时少放几个账号）；终端看的是上面、下面那两排；打开共享链接的那一步看的是标题写全了（放不下时能滚）
mode=light
xcrun simctl ui "$UDID" appearance light
xcrun simctl ui "$UDID" content_size accessibility-extra-extra-extra-large
for screen in list accounts account cost account-cost risk launch launch-projects widgets terminal-review shared-ask schedule-run; do shot "$screen-bigtext" -screen "$screen" -tips off; done
# 定时任务的名字、工具、什么时候写全了，开关换到了下面
shot schedule-bigtext -screen schedule -tips off -down 1400
shot cemetery-bigtext -screen cemetery -scroll tombs -tips off
xcrun simctl ui "$UDID" content_size accessibility-large
shot stats-bigtext -screen stats -tips off
xcrun simctl ui "$UDID" content_size large
xcrun simctl terminate "$UDID" "$BUNDLE" >/dev/null 2>&1 || true
# 关掉 iPhone 这台再开 iPad 那台：同时只开一台
xcrun simctl shutdown "$UDID" >/dev/null 2>&1 || true
SIMS_UP=""
ok "截图：$SHOTS"

# iPad（另一台模拟器，13 英寸）：横着、竖着都够宽，是分栏的样子——那几页可以放进侧栏，「远程会话」左边是会话列表、右边同时显示几个终端
# （deck：接入两个，竖着时上下排；模拟器没有转屏的命令，横过来左右并排的样子截不了）。截完关掉它
IPAD_NAME="cca-test iPad"
IPAD=$(xcrun simctl list devices available | sed -n "s/^ *${IPAD_NAME} (\([0-9A-F-]\{36\}\)) .*/\1/p" | sed -n 1p)
if [ -z "$IPAD" ]; then
	RT=$(xcrun simctl list runtimes available | sed -n 's/^iOS .* - \(com\.apple\.CoreSimulator\.SimRuntime\.iOS-[^ ]*\) *$/\1/p' | tail -1)
	TYPE=$(xcrun simctl list devicetypes | sed -n 's/^iPad Pro 13-inch.* (\(com\.apple\.CoreSimulator\.SimDeviceType\.[^)]*\)) *$/\1/p' | sed -n 1p)
	[ -n "$RT" ] && [ -n "$TYPE" ] || fail "找不到 iOS 模拟器的运行时或者 13 英寸 iPad Pro 的机型（xcrun simctl list）"
	IPAD=$(xcrun simctl create "$IPAD_NAME" "$TYPE" "$RT")
fi
SIMS_UP="$IPAD"
xcrun simctl bootstatus "$IPAD" -b >/dev/null
xcrun simctl install "$IPAD" "$APP"
SIM="$IPAD"
xcrun simctl launch "$SIM" "$BUNDLE" -demo >/dev/null
sleep 6
for mode in light dark; do
	xcrun simctl ui "$SIM" appearance "$mode"
	shot ipad-list -screen list
	shot ipad-deck -screen deck
	# 全屏显示：会话列表、上面那一排、导航栏收起来（状态栏留着），两格铺满屏幕，右上角那一格的标题栏里是「退出全屏」
	shot ipad-deck-full -screen deck-full
	# 换到能打字的那一格：按键条在几格下面（没接实体键盘：不弹键盘，多一个回车）
	shot ipad-deck-keys -screen deck-keys
	shot ipad-accounts -screen accounts -tips off
	# Claude 墓碑：宽的夜景；分组对比按来源（两张一排）
	shot ipad-cemetery -screen cemetery -axis source -tips off
done
xcrun simctl terminate "$SIM" "$BUNDLE" >/dev/null 2>&1 || true
xcrun simctl shutdown "$SIM" >/dev/null 2>&1 || true
SIMS_UP=""
ok "截图（iPad）：${SHOTS} 里 ipad- 开头的"
