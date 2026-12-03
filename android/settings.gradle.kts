// Android 版（docs/dev/android.md）。只在测试机的 Docker 里编（android/box.sh）：不用 Gradle 的 wrapper，Gradle 是镜像里装的那一个。
// 三个模块：kit 是协议核心（纯 JVM 的 Kotlin，和 ios/CcaRemoteKit 一个文件对一个文件），guest 是命令行的手机那一头（端到端的测试用，
// 和 ios/tools/ccaguest 同一个约定），app 是界面

// 只从 Google 和 Maven Central 拿；Google 的仓库只问它自己的那几个组
pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        mavenCentral()
    }
}

dependencyResolutionManagement {
    repositoriesMode = RepositoriesMode.FAIL_ON_PROJECT_REPOS
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        mavenCentral()
    }
}

rootProject.name = "cca-android"
include(":kit", ":guest", ":app")
