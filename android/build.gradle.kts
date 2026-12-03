// 插件的版本在 gradle/libs.versions.toml；这里只声明，用在各个模块里
plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.kotlin.jvm) apply false
    alias(libs.plugins.kotlin.compose) apply false
}
