// 协议核心（docs/dev/android.md「结构」）：纯 JVM 的 Kotlin，不碰 android.*，App 和 guest 都用它。
// 单元测试只在测试机上跑（bash android/box.sh build）
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.kotlin.jvm)
}

java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions { jvmTarget = JvmTarget.JVM_17 }
}

dependencies {
    implementation(libs.bouncycastle)
    testImplementation(libs.junit)
}
