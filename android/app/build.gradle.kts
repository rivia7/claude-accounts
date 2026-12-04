// 界面（docs/dev/android.md）。versionName 就是 cca 的 VERSION（仓库根 cca 里的那一行），versionCode 照它算（「版本号」）
plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

val ccaVersion: String = providers.fileContents(rootProject.layout.projectDirectory.file("../cca")).asText.map { text ->
    Regex("""(?m)^VERSION="([^"]+)"$""").find(text)?.groupValues?.get(1) ?: error("仓库根的 cca 里没有 VERSION=\"…\" 那一行")
}.get()

/**
 * versionCode：先后和 cca 的 ver_gt 一样——主、次、修订号，测试版排在同一版的正式版前面，私有版的编号最后比
 * （主 * 10^8 + 次 * 10^6 + 修订 * 10^4 + 测试版的号（正式版是 999）* 10 + 私有版的编号）。超出范围的不编，免得先后错了
 */
fun versionCodeOf(v: String): Int {
    val m = Regex("""^(\d+)\.(\d+)\.(\d+)(-beta\.(\d+))?(\.(\d+))?$""").matchEntire(v) ?: error("看不懂 cca 的 VERSION：$v")
    val g = m.groupValues
    val (major, minor, patch) = Triple(g[1].toInt(), g[2].toInt(), g[3].toInt())
    val beta = if (g[5].isEmpty()) 999 else g[5].toInt()
    val priv = if (g[7].isEmpty()) 0 else g[7].toInt()
    require(major <= 20 && minor <= 99 && patch <= 99 && priv <= 9 && (g[5].isEmpty() || beta in 1..998)) {
        "VERSION $v 超出了 versionCode 能排的范围（docs/dev/android.md「版本号」）"
    }
    return major * 100_000_000 + minor * 1_000_000 + patch * 10_000 + beta * 10 + priv
}

android {
    namespace = "com.cca.remote"
    compileSdk { version = release(37) { minorApiLevel = 2 } }

    defaultConfig {
        applicationId = "com.cca.remote"
        minSdk = 26
        targetSdk = 37
        versionName = ccaVersion
        versionCode = versionCodeOf(ccaVersion)
    }

    buildTypes {
        // R8：去掉用不到的代码和资源（不压是 16 MB），不改名字（proguard-rules.pro 的 -dontobfuscate：出错时的调用栈照样看得懂）。
        // 调试版也压：截图、端到端在模拟器里开的就是压过的代码，压掉了还要用的东西（发布版才有的毛病）在那里就看得出来
        all {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation(project(":kit"))
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.compose.ui)
    implementation(libs.activity.compose)
    implementation(libs.navigation.compose)
    implementation(libs.lifecycle.runtime.compose)
    implementation(libs.coroutines.android)
    // 扫码：CameraX 取景，ZXing 认二维码（不用 Google 的 ML Kit）
    implementation(libs.camera.camera2)
    implementation(libs.camera.lifecycle)
    implementation(libs.camera.view)
    implementation(libs.zxing.core)
    // 小组件（桌面上的「账号额度」）：Glance 照 Compose 的写法排、交给系统画（RemoteViews），带着 WorkManager、DataStore
    implementation(libs.glance.appwidget)
    testImplementation(libs.junit)
}
