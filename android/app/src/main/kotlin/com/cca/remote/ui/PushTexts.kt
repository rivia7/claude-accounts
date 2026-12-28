// 通知（推送）的字（ios/App/Views/SettingsView.swift 的 pushState、pushFooter）：说法照 iPhone 的。Android 不经推送服务，App 在后台自己连着
// 服务器收（Pusher、PushService）：说它怎么收的那几句、省电优化、通知栏里常驻的那一条是 Android 自己的。写成 Texts 的扩展
package com.cca.remote.ui

import com.cca.remote.model.PushState

/** 设置里「推送」那一行（一个词）：演示模式里不可用；通知关了、还没问过；开着时连上了没有 */
fun Texts.pushState(p: PushState, demo: Boolean): String =
    when {
        demo -> "演示模式不可用"
        p.allowed == false -> "已关闭"
        p.allowed == null -> "尚未授权"
        p.connected.isEmpty() && p.connecting.isNotEmpty() -> "正在连接"
        else -> "已开启"
    }

/** 「通知」那一节底下的说明（一行一句） */
fun Texts.pushFooter(p: PushState, demo: Boolean): String {
    val lines = arrayListOf(
        "锁屏或没打开 App 时，也能收到会话里的通知（做完了、在等你）。App 在后台连着电脑使用的服务器接收（通知栏里常驻一条「" + pushTitle + "」），" +
            "内容加密，只有这台手机能解密。",
    )
    if (demo) return lines[0]
    lines += if (p.closedToo) {
        "已关闭的会话也推送：已配对电脑上的会话都会推送，包括没在 App 中打开的。关闭此项后，只推送 App 中正打开着的会话。"
    } else {
        "只推送 App 中正打开着的会话（锁屏或切到其他 App 也算打开），返回列表、断开后不再推送。"
    }
    if (p.allowed == false) lines += "通知已关闭：请点「在系统设置里打开通知」，打开 cca 的通知。"
    lines += if (p.usageNotes) {
        "额度通知：已配对电脑上的账号 5 小时或本周额度用完时推送一条，到重置时间再推送一条（电脑休眠时也会送达）。" +
            "SafeGuard 通知：Claude 账号触发 SafeGuard、建议停一停时推送一条。"
    } else {
        "额度用完或恢复、账号触发 SafeGuard 时不推送。"
    }
    if (!p.closedToo && p.unfiltered.isNotEmpty()) {
        lines += "服务器" + quoted(p.unfiltered) + "还不支持这个开关（需要管理员更新服务器）：经它配对的电脑，已关闭的会话仍会推送。"
    }
    if (p.usageNotes && p.usageless.isNotEmpty()) lines += "服务器" + quoted(p.usageless) + "还不支持额度和 SafeGuard 通知（需要管理员更新服务器）。"
    if (p.unsupported.isNotEmpty()) {
        lines += "服务器" + quoted(p.unsupported) + "还不支持推送（需要管理员更新服务器）：经它配对的电脑，只有在 App 打开并接入会话时才能收到通知。"
    }
    if (batteryAsk(p)) {
        lines += "这台手机的省电优化可能让 cca 待机久了以后断开连接、晚些才收到通知：点「允许在后台保持连接」，让 cca 不受省电优化限制。"
    }
    return lines.joinToString("\n")
}

/** 设置里要不要有「允许在后台保持连接」那一行：通知开着、连着（或正在连）服务器，省电优化管着 cca */
fun Texts.batteryAsk(p: PushState): Boolean = p.allowed == true && p.batteryLimited && (p.connected.isNotEmpty() || p.connecting.isNotEmpty())

/** 通知栏里常驻的那一条（PushService）的标题：说明里也提它 */
val Texts.pushTitle: String get() = "正在接收通知"

/** 通知栏里常驻的那一条（PushService）的第二行：正在连哪几台、连着哪几台 */
fun Texts.pushLink(p: PushState): String =
    when {
        p.connecting.isNotEmpty() -> "正在连接服务器" + quoted(p.connecting)
        p.connected.isNotEmpty() -> "已连接服务器" + quoted(p.connected)
        else -> "锁屏时也能收到会话里的通知"
    }

/** 「a」「b」 */
private fun quoted(hosts: List<String>): String = hosts.joinToString("") { "「" + it + "」" }
