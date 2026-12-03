// 测试用的手机那一头（JVM 上的命令行程序，和 App 用同一份协议核心 :kit）：用法、输出和 ios/tools/ccaguest 一样（见那一份开头），
// tests/android_kit.rs 拿它和真的服务器、真的 cca 对着测。命令从 A1 起一个个加（docs/dev/android.md「阶段」）
package com.cca.remote.guest

import kotlin.system.exitProcess

fun main(args: Array<String>) {
    System.err.println("用法：ccaguest --store 目录 --name 名字 <命令>（还没有命令，见 docs/dev/android.md「阶段」）")
    exitProcess(2)
}
