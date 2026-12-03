// 手机那一头的命令行版（docs/dev/android.md「测试」）：tests/android_kit.rs 拿它和真的服务器、真的 cca 对着测，
// 和 ios/tools/ccaguest 同一个约定。只在测试机上编、跑（installDist 出 build/install/ccaguest/bin/ccaguest）
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.kotlin.jvm)
    application
}

java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions { jvmTarget = JvmTarget.JVM_17 }
}

application {
    mainClass = "com.cca.remote.guest.MainKt"
    applicationName = "ccaguest"
}

dependencies {
    implementation(project(":kit"))
}
