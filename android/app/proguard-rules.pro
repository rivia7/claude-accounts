# R8 的规则（app/build.gradle.kts 的 buildTypes，docs/dev/android.md「签名和发布」）。
# 只去掉用不到的代码和资源，不改名字：出错时的调用栈照样看得懂（仓库是公开的，改名也藏不住什么）。
# App 和 :kit 里没有反射（找类、找方法都是写死的），依赖的库大多自己带着要留的规则（kotlinx.coroutines、CameraX 的）
-dontobfuscate

# Glance 带进来的 Room 2.2.5、WorkManager 2.7.1 自己的规则是给 R8 的兼容模式写的（-keep class 不带 <init>）：
# AGP 8 默认的完整模式不再顺带留下无参的构造函数，它们照名字反射建的数据库（WorkDatabase_Impl）、
# 合并输入的（OverwritingInputMerger）就建不了，App 一开就崩（新版的 Room 的规则就是这么补的）
-keep class * extends androidx.room.RoomDatabase { <init>(); }
-keep class * extends androidx.work.InputMerger { <init>(); }
