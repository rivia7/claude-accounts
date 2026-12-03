# R8 的规则（app/build.gradle.kts 的 buildTypes，docs/dev/android.md「签名和发布」）。
# 只去掉用不到的代码和资源，不改名字：出错时的调用栈照样看得懂（仓库是公开的，改名也藏不住什么）。
# App 和 :kit 里没有反射（找类、找方法都是写死的），依赖的库自己带着要留的规则（kotlinx.coroutines、CameraX 的）：不用另外写
-dontobfuscate
