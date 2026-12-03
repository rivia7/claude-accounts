//! Android 版（android/）在这台 Mac 上查得了的那一半：不用 Java、不连测试机，回归每次都跑（docs/dev/android.md「测试」）。
//! 编、单元测试、模拟器里截图在测试机的 Docker 里（`bash android/box.sh test`），不在这里。
//! - pinned：编译环境、依赖的版本都钉死。Dockerfile 的基础镜像按摘要钉住、下载的文件核对 SHA-256、SDK 的包写全版本；
//!   gradle/libs.versions.toml 里都是确定的版本，编译脚本不另写版本、只从 Google 和 Maven Central 拿
//! - verified：Gradle 的依赖校验开着（gradle/verification-metadata.xml），每个组件都有 SHA-256，libs.versions.toml 里的库、插件
//!   都在里面（换了版本却没重新生成：bash android/box.sh deps）
//! - no_keys_or_addresses：android/ 下没有签名的钥匙、编出来的包，没有真实的 IP 地址（测试机的地址只放在 .env）；编译脚本里没有签名的配置
//! - manifest：App 不备份、换机不迁移数据、不走明文的 HTTP；要的权限、对外开放的界面和这里的表一样（表里写着为什么）
//! - same_logo：启动器的图标和网页端的 server/web/logo.svg 是同一个字形（路径、渐变、粗细），底色和 macos/tools/make-icon 画的一样
//! - same_xterm：终端那一页用的 xterm.js、xterm.css 和许可证原文是网页端 server/web 里的那一份；页面目录里只有 TermView 给的那几个文件；
//!   页面不挤全角标点（和网页端一样）
//! - released：发布版压代码（R8）、不改名字；签名证书的摘要 box.sh 钉的和 docs/dev/android.md 写的一样；cca 的 ANDROID_APP 是正式版的号、
//!   不比 VERSION 新；下载的固定链接（App 里的、两份 README、cca remote pair --web 说的）是同一个，release.sh 附上 box.sh 签好的那一份；
//!   签好的安装包要的权限（box.sh 的 APK_PERMISSIONS，box.sh release 拿签好的核对）正好是 PERMISSIONS 加上依赖带进来的 LIBRARY_PERMISSIONS
//! - shared_cases：kit::phone 里和 iPhone 共用的用例，tests/ios_kit.rs、这里都登记了、都转给了它（只在一边加的话另一边不跑也不报）
//! - against_the_spec、pair_list_attach_type、wrong_pin_and_used_code、session_ends、a_phone_launches_a_session、a_phone_manages_the_host、
//!   pushes_reach_the_phone、accounts_reach_the_phone：和 iPhone 共用的那几个（kit::phone，说明在那里）：协议核心 android/kit 对照 kit::spec，
//!   和真的服务器、真的 cca 端到端，手机那一头是 android/guest 的 ccaguest（JVM 上跑，和 App 用同一份 :kit）。要 Java：只在测试机的 Docker
//!   里跑（bash android/box.sh e2e 编好 ccaguest、用 CCA_ANDROID_GUEST 指给它），没有时跳过
//! - direct_pushes_reach_the_phone：Android 才有的直推（不经推送服务，手机连着服务器的数据端口收），也是端到端、也只在测试机上跑
//! - in_the_emulator：模拟器里真的 App（调试版，App 里的 TestDriver 照 am start 带的参数走，不点界面）：配对、列出会话；接入会话（照手机排、
//!   敲字、按键条和「快捷键」菜单的传统写法和 kitty 键盘协议、实体键盘的键、鼠标上报时的滚轮，返回就断开）；关掉再开配对还在，密钥库在真的系统上试一遍，
//!   取消配对。只在 bash android/box.sh e2e 里跑（开着模拟器、CCA_ANDROID_APK 指着 APK），没有时跳过

use kit::case;
use kit::fleet::Device;
use kit::fsx::{self, wait_for};
use kit::harness::{self, Ctx, Module, Need};
use kit::json::Value;
use kit::phone::{self, Attached, Guest, Phone};
use kit::proc::{Cmd, Stdio};
use kit::relay::{self, has, secs};
use kit::term::Term;
use kit::{list, obj};
use regex::{Captures, Regex};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub const MODULE: Module = Module {
    name: "android_kit",
    src: include_str!("android_kit.rs"),
    default: true,
    tests: &[
        case!(pinned),
        case!(verified),
        case!(no_keys_or_addresses),
        case!(manifest),
        case!(same_logo),
        case!(same_xterm),
        case!(released),
        case!(shared_cases),
        // JVM 每起一次要半秒上下，比 iPhone 的慢
        case!(against_the_spec).needs(GUEST).timeout(600),
        case!(pair_list_attach_type).needs(GUEST).timeout(600),
        case!(wrong_pin_and_used_code).needs(GUEST).timeout(600),
        case!(session_ends).needs(GUEST).timeout(600),
        case!(a_phone_launches_a_session).needs(GUEST).timeout(600),
        case!(a_phone_manages_the_host).needs(GUEST).timeout(600),
        case!(pushes_reach_the_phone).needs(GUEST).timeout(600),
        case!(accounts_reach_the_phone).needs(GUEST).timeout(600),
        case!(direct_pushes_reach_the_phone).needs(GUEST).timeout(600),
        case!(in_the_emulator).needs(EMULATOR).timeout(600),
    ],
};

/// 端到端的那几个要的：box.sh e2e 编好的 ccaguest（Gradle 的 installDist 出的启动脚本）
const GUEST: &[Need] = &[Need::Env("CCA_ANDROID_GUEST")];

/// App 要的权限，和为什么（AndroidManifest.xml 里的要和这张表一样）。装的时候、系统设置里用户看得到：加一项先想清楚
const PERMISSIONS: &[(&str, &str)] = &[
    ("android.permission.INTERNET", "连配对的电脑所在的服务器（Team 的中转服务器）"),
    ("android.permission.CAMERA", "扫电脑上「和手机配对」的二维码：只在配对那一页、要扫的时候才问；不给也能用「粘贴」配对"),
];

/// 依赖的清单带进来的权限，和为什么（并进签好的安装包，装的时候、系统设置里一样看得到）。签好的安装包要的正好是 PERMISSIONS 加上这些：
/// box.sh 的 APK_PERMISSIONS，`bash android/box.sh release` 拿签好的核对（released 查两边一样）。依赖换了版本多要了一样，先写进来
const LIBRARY_PERMISSIONS: &[(&str, &str)] = &[
    (
        "android.permission.ACCESS_NETWORK_STATE",
        "扫码用的 CameraX 带的（camera-view → camera-video → media3-common）：查网络连没连上，普通权限，装的时候不问；App 自己不用",
    ),
    (
        "com.cca.remote.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION",
        "AndroidX core 给 App 自己定的签名级权限：App 动态注册的广播接收器只收 App 自己发的，别的 App 用不了",
    ),
];

/// 对外开放（android:exported="true"）的界面，和为什么：别的 App 能直接打开它们
const EXPORTED: &[(&str, &str)] = &[(
    ".MainActivity",
    "桌面上点开的那一页；也接配对链接（cca-remote://pair?…，系统相机扫的、在别处点的）：打开后先问一句再配，不直接配",
)];

fn android() -> PathBuf {
    harness::repo().join("android")
}

/// 相对仓库根的路径（报错时说）
fn rel(path: &Path) -> String {
    path.strip_prefix(harness::repo()).unwrap_or(path).display().to_string()
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|e| panic!("正则写错了：{e}"))
}

/// 目录下的文件（编出来的 build/、Gradle 和 Kotlin 的缓存不算）
fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("读不了 {}：{e}", dir.display()));
    for entry in entries {
        let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if path.is_dir() {
            if !matches!(name.as_str(), "build" | ".gradle" | ".kotlin") {
                files(&path, out);
            }
        } else {
            out.push(path);
        }
    }
}

/// 编译脚本：settings.gradle.kts、各个 build.gradle.kts
fn gradle_scripts() -> Vec<PathBuf> {
    let mut all = Vec::new();
    files(&android(), &mut all);
    all.retain(|p| p.to_string_lossy().ends_with(".gradle.kts"));
    assert!(all.len() >= 5, "编译脚本少了：{all:?}");
    all
}

/// gradle/libs.versions.toml：只认这几种写法——版本一行一个，库、插件的版本都经 version.ref（BOM 管版本的库不写）
struct Catalog {
    versions: Vec<(String, String)>,
    /// (库, "组:名", version.ref)
    libraries: Vec<(String, String, Option<String>)>,
    /// (插件, id, version.ref)
    plugins: Vec<(String, String, String)>,
}

fn line_of<'a>(pattern: &Regex, line: &'a str, section: &str) -> Captures<'a> {
    pattern.captures(line).unwrap_or_else(|| panic!("libs.versions.toml 的 {section} 里看不懂这一行（写法照文件里别的行）：{line}"))
}

impl Catalog {
    fn read() -> Catalog {
        let text = fsx::read_text(android().join("gradle/libs.versions.toml"));
        let version = re(r#"^([\w-]+) = "([^"]+)"$"#);
        let library = re(r#"^([\w-]+) = \{ module = "([\w.-]+:[\w.-]+)"(?:, version\.ref = "([\w-]+)")? \}$"#);
        let plugin = re(r#"^([\w-]+) = \{ id = "([\w.-]+)", version\.ref = "([\w-]+)" \}$"#);
        let mut cat = Catalog { versions: Vec::new(), libraries: Vec::new(), plugins: Vec::new() };
        let mut section = String::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                section = line.to_string();
                continue;
            }
            match section.as_str() {
                "[versions]" => {
                    let c = line_of(&version, line, &section);
                    cat.versions.push((c[1].to_string(), c[2].to_string()));
                }
                "[libraries]" => {
                    let c = line_of(&library, line, &section);
                    cat.libraries.push((c[1].to_string(), c[2].to_string(), c.get(3).map(|m| m.as_str().to_string())));
                }
                "[plugins]" => {
                    let c = line_of(&plugin, line, &section);
                    cat.plugins.push((c[1].to_string(), c[2].to_string(), c[3].to_string()));
                }
                _ => panic!("libs.versions.toml 里不认识的一节：{section}"),
            }
        }
        cat
    }

    fn version(&self, key: &str) -> &str {
        self.versions
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .unwrap_or_else(|| panic!("libs.versions.toml 的 [versions] 里没有 {key}"))
    }
}

fn pinned(_t: &mut Ctx) {
    let docker = fsx::read_text(android().join("docker/Dockerfile"));
    let from = re(r"^FROM \S+@sha256:[0-9a-f]{64}$");
    let froms: Vec<&str> = docker.lines().filter(|l| l.starts_with("FROM ")).collect();
    assert!(!froms.is_empty() && froms.iter().all(|l| from.is_match(l)), "基础镜像按摘要钉住（FROM 名字@sha256:…）：{froms:?}");
    let (curls, checks) = (docker.matches("curl -q ").count(), docker.matches("sha256sum -c").count());
    assert!(curls > 0 && curls == checks, "下载的每个文件都核对 SHA-256：curl {curls} 次、sha256sum -c {checks} 次");
    let sums: Vec<(String, String)> =
        re(r"(?m)^ARG (\w+_SHA256)=(.*)$").captures_iter(&docker).map(|c| (c[1].to_string(), c[2].to_string())).collect();
    assert_eq!(sums.len(), checks, "每个下载的文件一个写死的 SHA-256：{sums:?}");
    let hex64 = re(r"^[0-9a-f]{64}$");
    for (name, value) in &sums {
        assert!(hex64.is_match(value), "{name} 不是 64 位的十六进制：{value}");
    }
    // 编译用的 SDK 包写全版本；emulator、platform-tools、系统镜像 sdkmanager 只装得了最新的，装了什么记在镜像的 installed.txt
    for want in [r#""platforms;android-\d+\.\d+""#, r#""build-tools;\d+\.\d+\.\d+""#] {
        assert!(re(want).is_match(&docker), "Dockerfile 里 SDK 的包写全版本：{want}");
    }

    let cat = Catalog::read();
    let exact = re(r"^\d+(\.\d+)+(-[0-9A-Za-z.]+)?$");
    for (key, v) in &cat.versions {
        assert!(exact.is_match(v), "libs.versions.toml 的 {key} 要写确定的版本：{v}");
    }
    let used: BTreeSet<&str> =
        cat.libraries.iter().filter_map(|(_, _, r)| r.as_deref()).chain(cat.plugins.iter().map(|(_, _, r)| r.as_str())).collect();
    for (key, _) in &cat.versions {
        assert!(used.contains(key.as_str()), "libs.versions.toml 的 [versions] 里 {key} 没人用：删掉");
    }
    for r in &used {
        cat.version(r);
    }

    let inline = re(r#""[\w.-]+:[\w.-]+:[\w.+-]+""#);
    let repo = re(r"\b(mavenLocal|jcenter|maven|ivy|flatDir)\s*[({]");
    for path in gradle_scripts() {
        let text = fsx::read_text(&path);
        assert!(!inline.is_match(&text), "{}：依赖的版本只写在 libs.versions.toml（这里写成了 \"组:名:版本\"）", rel(&path));
        assert!(!repo.is_match(&text), "{}：只从 google() 和 mavenCentral() 拿", rel(&path));
    }
}

fn verified(_t: &mut Ctx) {
    let path = android().join("gradle/verification-metadata.xml");
    let meta =
        fsx::try_read_text(&path).unwrap_or_else(|| panic!("没有 {}：在测试机上生成（bash android/box.sh deps）", rel(&path)));
    assert!(meta.contains("<verify-metadata>true</verify-metadata>"), "依赖的 POM 也要核对（verify-metadata）");
    let component = re(r#"(?s)<component group="([^"]+)" name="([^"]+)" version="([^"]+)">(.*?)</component>"#);
    let sha = re(r#"<sha256 value="[0-9a-f]{64}""#);
    let mut have = BTreeSet::new();
    for c in component.captures_iter(&meta) {
        let id = format!("{}:{}:{}", &c[1], &c[2], &c[3]);
        assert!(sha.is_match(&c[4]), "{id} 没有 SHA-256");
        have.insert(id);
    }
    assert!(have.len() > 100, "组件太少（{}）：Android 的 Gradle 插件、Kotlin、Compose 加起来有好几百个", have.len());
    let cat = Catalog::read();
    let stale = "换了版本却没重新生成：bash android/box.sh deps";
    for (name, module, r) in &cat.libraries {
        match r {
            Some(r) => {
                let id = format!("{module}:{}", cat.version(r));
                assert!(have.contains(&id), "{name}（{id}）不在依赖的校验和里：{stale}");
            }
            None => {
                let prefix = format!("{module}:");
                assert!(have.iter().any(|id| id.starts_with(&prefix)), "{name}（{module}）不在依赖的校验和里：{stale}");
            }
        }
    }
    for (name, id, r) in &cat.plugins {
        let marker = format!("{id}:{id}.gradle.plugin:{}", cat.version(r));
        assert!(have.contains(&marker), "插件 {name}（{marker}）不在依赖的校验和里：{stale}");
    }
}

fn no_keys_or_addresses(_t: &mut Ctx) {
    let mut all = Vec::new();
    files(&android(), &mut all);
    let ext = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let keys: Vec<String> = all
        .iter()
        .filter(|p| {
            matches!(
                ext(p).as_str(),
                "jks" | "keystore" | "p12" | "pfx" | "pk8" | "p8" | "pem" | "key" | "der" | "apk" | "aab" | "idsig"
            )
        })
        .map(|p| rel(p))
        .collect();
    assert!(
        keys.is_empty(),
        "android/ 下不放签名的钥匙、编出来的包（钥匙只在维护者的 Mac 上，docs/dev/android.md「签名和发布」）：{keys:?}"
    );
    let ip = re(r"\b(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})\b");
    for path in &all {
        // 里面只有组件的版本号（有四段的）和校验和；版本先后的单元测试里只有版本号（私有版 X.Y.Z.N 是四段的）
        if path.ends_with("gradle/verification-metadata.xml")
            || path.ends_with("app/src/test/kotlin/com/cca/remote/AppVersionTest.kt")
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        for c in ip.captures_iter(&text) {
            let o: Vec<u32> = (1..=4).map(|i| c[i].parse().unwrap_or(999)).collect();
            if o.iter().any(|&x| x > 255) {
                continue;
            }
            // 文档用的（RFC 5737）、本机、模拟器里看主机的
            let ok = matches!((o[0], o[1], o[2]), (192, 0, 2) | (198, 51, 100) | (203, 0, 113) | (127, 0, 0) | (10, 0, 2))
                || o == [0, 0, 0, 0];
            assert!(ok, "{}：{} 像是真实的地址（仓库是公开的：例子用 192.0.2.10，测试机的地址只放在 .env）", rel(path), &c[0]);
        }
    }
    for path in gradle_scripts() {
        let text = fsx::read_text(&path);
        for word in ["signingConfig", "storePassword", "keyPassword", "storeFile"] {
            assert!(
                !text.contains(word),
                "{}：编译脚本里不写签名的配置（{word}）。签名在测试机上一个不联网的临时容器里做，钥匙不落盘：docs/dev/android.md「签名和发布」",
                rel(&path)
            );
        }
    }
}

fn manifest(_t: &mut Ctx) {
    let main = android().join("app/src/main");
    let text = fsx::read_text(main.join("AndroidManifest.xml"));
    for need in [
        r#"android:allowBackup="false""#,
        r#"android:dataExtractionRules="@xml/data_extraction_rules""#,
        r#"android:usesCleartextTraffic="false""#,
    ] {
        assert!(text.contains(need), "AndroidManifest.xml 要有 {need}");
    }
    for never in ["android:debuggable", "android:testOnly"] {
        assert!(!text.contains(never), "AndroidManifest.xml 里不写 {never}");
    }
    // Android 12 起 allowBackup="false" 只关了云备份：换机时设备之间的迁移也要一个不留
    let rules = fsx::read_text(main.join("res/xml/data_extraction_rules.xml"));
    for part in ["cloud-backup", "device-transfer"] {
        let body = rules
            .split(&format!("<{part}>"))
            .nth(1)
            .and_then(|s| s.split(&format!("</{part}>")).next())
            .unwrap_or_else(|| panic!("data_extraction_rules.xml 里没有 <{part}>"));
        assert!(!body.contains("<include"), "{part} 里不放 include：一个都不留");
        for domain in [
            "root",
            "file",
            "database",
            "sharedpref",
            "external",
            "device_root",
            "device_file",
            "device_database",
            "device_sharedpref",
        ] {
            assert!(body.contains(&format!(r#"<exclude domain="{domain}" path="." />"#)), "{part} 要去掉 {domain}");
        }
    }
    let have: BTreeSet<String> =
        re(r#"<uses-permission\s+android:name="([^"]+)""#).captures_iter(&text).map(|c| c[1].to_string()).collect();
    let want: BTreeSet<String> = PERMISSIONS.iter().map(|(p, _)| p.to_string()).collect();
    assert_eq!(have, want, "AndroidManifest.xml 的权限要和 tests/android_kit.rs 的 PERMISSIONS 一样（表里写着为什么）");
    let name = re(r#"android:name="([^"]+)""#);
    let exported: BTreeSet<String> = re(r"<(activity|activity-alias|service|receiver|provider)\b([^>]*)>")
        .captures_iter(&text)
        .filter(|c| c[2].contains(r#"android:exported="true""#))
        .map(|c| name.captures(&c[2]).map_or(String::new(), |n| n[1].to_string()))
        .collect();
    let want: BTreeSet<String> = EXPORTED.iter().map(|(n, _)| n.to_string()).collect();
    assert_eq!(exported, want, "对外开放（exported）的界面要和 tests/android_kit.rs 的 EXPORTED 一样（表里写着为什么）");
}

fn same_logo(_t: &mut Ctx) {
    let svg = fsx::read_text(harness::repo().join("server/web/logo.svg"));
    let paths: Vec<String> = re(r#"<path d="([^"]+)""#).captures_iter(&svg).map(|c| c[1].to_string()).collect();
    let stops: Vec<String> = re(r##"<stop offset="([0-9.]+)" stop-color="#([0-9A-F]{6})"/>"##)
        .captures_iter(&svg)
        .map(|c| format!("{} {}", &c[1], &c[2]))
        .collect();
    let ends: Vec<String> = re(r#"<linearGradient [^>]*x1="([0-9.]+)" y1="([0-9.]+)" x2="([0-9.]+)" y2="([0-9.]+)""#)
        .captures_iter(&svg)
        .map(|c| format!("{} {} {} {}", &c[1], &c[2], &c[3], &c[4]))
        .collect();
    assert!(
        paths.len() == 4 && stops.len() == 10 && ends.len() == 3,
        "logo.svg 的样子变了，这里跟着改：{paths:?} {stops:?} {ends:?}"
    );

    let drawable = android().join("app/src/main/res/drawable");
    let path_data = re(r#"android:pathData="([^"]+)""#);
    for name in ["ic_launcher_foreground.xml", "ic_launcher_monochrome.xml"] {
        let xml = fsx::read_text(drawable.join(name));
        let got: Vec<String> = path_data.captures_iter(&xml).map(|c| c[1].to_string()).collect();
        assert_eq!(got, paths, "{name} 的路径要和 server/web/logo.svg 一样（照它原样抄）");
        assert_eq!(xml.matches(r#"android:strokeWidth="15" android:strokeLineCap="round""#).count(), 4, "{name}：线宽 15、圆头");
    }
    let fg = fsx::read_text(drawable.join("ic_launcher_foreground.xml"));
    let got: Vec<String> = re(r##"<item android:offset="([0-9.]+)" android:color="#FF([0-9A-F]{6})" />"##)
        .captures_iter(&fg)
        .map(|c| format!("{} {}", &c[1], &c[2]))
        .collect();
    assert_eq!(got, stops, "前景的渐变要和 logo.svg 一样");
    let got: Vec<String> =
        re(r#"android:startX="([0-9.]+)" android:startY="([0-9.]+)" android:endX="([0-9.]+)" android:endY="([0-9.]+)""#)
            .captures_iter(&fg)
            .map(|c| format!("{} {} {} {}", &c[1], &c[2], &c[3], &c[4]))
            .collect();
    assert_eq!(got, ends, "渐变的起止要和 logo.svg 一样");
    assert!(fg.contains(r##"android:strokeColor="#FF3B7BFF""##), "根上那一段是纯的蓝（和 logo.svg 一样）");
    // 底：白，往下到 EDF0F6（macos/tools/make-icon 画 iPhone、网页端的图标用的同一个）
    let bg = fsx::read_text(drawable.join("ic_launcher_background.xml"));
    let make = fsx::read_text(harness::repo().join("macos/tools/make-icon/main.swift"));
    assert!(make.contains("0xFFFFFF") && make.contains("0xEDF0F6"), "make-icon 的底色换了：ic_launcher_background.xml 跟着换");
    assert!(
        bg.contains(r##"android:color="#FFFFFFFF""##) && bg.contains(r##"android:color="#FFEDF0F6""##),
        "图标的底色和 make-icon 画的一样"
    );
}

/// 终端那一页（android/app/src/main/assets/term/）用的 xterm.js 和网页端的是同一份：换版本时一起换（.claude/rules/android.md）。
/// 页面目录里只有 TermView.serve 给的那几个文件（FILES：别的一律 404）
fn same_xterm(_t: &mut Ctx) {
    let web = harness::repo().join("server/web");
    let term = android().join("app/src/main/assets/term");
    for (mine, theirs) in [
        (term.join("xterm.js"), web.join("xterm.js")),
        (term.join("xterm.css"), web.join("xterm.css")),
        (android().join("app/src/main/res/raw/xterm.txt"), web.join("xterm-LICENSE.txt")),
    ] {
        assert!(fsx::read(&mine) == fsx::read(&theirs), "{} 和 {} 不一样：xterm.js 换版本时一起换", rel(&mine), rel(&theirs));
    }
    let mut files: Vec<String> = std::fs::read_dir(&term)
        .unwrap_or_else(|e| panic!("{}：{e}", rel(&term)))
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    let view = fsx::read_text(android().join("app/src/main/kotlin/com/cca/remote/ui/TermView.kt"));
    let mut served: Vec<String> = re(r#""([a-z]+\.[a-z]+)" to "text/"#).captures_iter(&view).map(|c| c[1].to_string()).collect();
    served.sort();
    assert_eq!(files, served, "页面目录里的文件和 TermView 的 FILES 对不上");
    assert_eq!(files, ["index.html", "term.js", "xterm.css", "xterm.js"]);
    // 不挤全角标点：Chrome 默认把挨着的全角标点挤成半个字宽，xterm.js 一连量 32 个同样的字算字宽，量歪了，画出来一行里中文标点后面的字
    // 往右错开、撑出屏幕。网页端 app.css 同一句，tests/web_page.mjs 在真的 Chrome 里量着
    let page = term.join("index.html");
    assert!(fsx::read_text(&page).contains("text-spacing-trim: space-all"), "{} 里没有 text-spacing-trim: space-all", rel(&page));
}

// ---- 和 iPhone 共用的用例（kit::phone） ----

/// kit::phone 里和 iPhone 共用的用例（`pub fn 名字(t: &mut Ctx, phone: &Phone)`）两边的表里都有、都转给了它。源码编进程序里
/// （测试机的容器里只有 android/ 那几样，没有 tests/）
/// X.Y.Z（正式版的号）
fn formal(v: &str) -> Option<[u64; 3]> {
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || p.len() > 9 || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some([parts[0].parse().ok()?, parts[1].parse().ok()?, parts[2].parse().ok()?])
}

/// 发布用的安装包、有新版本时的提示（docs/dev/android.md「签名和发布」「新版本的提示」）
fn released(_t: &mut Ctx) {
    let repo = harness::repo();
    let gradle = fsx::read_text(android().join("app/build.gradle.kts"));
    for want in ["isMinifyEnabled = true", "isShrinkResources = true", "\"proguard-rules.pro\""] {
        assert!(gradle.contains(want), "app/build.gradle.kts 的 buildTypes 里要有 {want}（R8：发布版、调试版都压）");
    }
    let rules = fsx::read_text(android().join("app/proguard-rules.pro"));
    assert!(
        rules.lines().any(|l| l.trim() == "-dontobfuscate"),
        "proguard-rules.pro 要有 -dontobfuscate（不改名字：出错时的调用栈看得懂）"
    );

    let box_sh = fsx::read_text(android().join("box.sh"));
    let pin = re(r"(?m)^CERT_SHA256=([0-9a-f]{64})$")
        .captures(&box_sh)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| panic!("android/box.sh 里没有 CERT_SHA256=<64 位十六进制>"));
    let doc = fsx::read_text(repo.join("docs/dev/android.md"));
    assert!(
        doc.contains(&format!("`{pin}`")),
        "docs/dev/android.md「签名和发布」写的证书摘要和 box.sh 的 CERT_SHA256（{pin}）不一样：Android 只认同一把钥匙签的更新，钥匙别换"
    );
    let apk = re(r#"(?m)^APK_PERMISSIONS="([^"]*)"$"#)
        .captures(&box_sh)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| panic!("android/box.sh 里没有 APK_PERMISSIONS=\"…\""));
    let listed: Vec<&str> = apk.split(' ').collect();
    let want: BTreeSet<&str> = PERMISSIONS.iter().chain(LIBRARY_PERMISSIONS).map(|(p, _)| *p).collect();
    assert_eq!(
        listed,
        want.iter().copied().collect::<Vec<_>>(),
        "box.sh 的 APK_PERMISSIONS（签好的安装包要的权限，按字节排好）要正好是 PERMISSIONS 加上 LIBRARY_PERMISSIONS"
    );
    assert!(LIBRARY_PERMISSIONS.iter().all(|(_, why)| !why.is_empty()), "LIBRARY_PERMISSIONS 每一项都写清楚为什么");
    assert!(
        box_sh.contains("--out /out/cca-android.apk"),
        "box.sh 签好的安装包叫 cca-android.apk（release.sh 附的、下载的链接都是这个名字）"
    );

    let cca = fsx::read_text(repo.join("cca"));
    let var = |name: &str| {
        re(&format!(r#"(?m)^{name}="([^"]*)""#))
            .captures(&cca)
            .map(|c| c[1].to_string())
            .unwrap_or_else(|| panic!("cca 里没有 {name}=\"…\""))
    };
    let (app, version) = (var("ANDROID_APP"), var("VERSION"));
    let a = formal(&app).unwrap_or_else(|| panic!("cca 的 ANDROID_APP 写正式版的号（X.Y.Z）：{app}"));
    let v =
        formal(version.split("-beta.").next().unwrap_or_default()).unwrap_or_else(|| panic!("cca 的 VERSION 看不懂：{version}"));
    assert!(a <= v, "cca 的 ANDROID_APP（{app}）比 VERSION（{version}）还新：它是已经发了、或者这次要发的那一版");

    let url = format!("{}/releases/latest/download/cca-android.apk", var("UPDATE_REPO"));
    let model = fsx::read_text(android().join("app/src/main/kotlin/com/cca/remote/model/AppModel.kt"));
    assert!(model.contains(&format!("APK_URL = \"{url}\"")), "AppModel.kt 的 APK_URL 要是 {url}");
    for readme in ["README.md", "README.en.md"] {
        assert!(fsx::read_text(repo.join(readme)).contains(&url), "{readme} 里要有 Android 的安装包的链接 {url}");
    }
    assert!(
        cca.contains("${UPDATE_REPO}/releases/latest/download/cca-android.apk"),
        "cca remote pair --web 说的那一句用同一个固定链接"
    );
    let release = fsx::read_text(repo.join("release.sh"));
    assert!(release.contains("assets+=(\"$out/cca-android.apk\")"), "release.sh 要附上 cca-android.apk");
}

fn shared_cases(_t: &mut Ctx) {
    let names: Vec<&str> = re(r"(?m)^pub fn ([a-z_]+)\(t: &mut Ctx, phone: &Phone\)")
        .captures_iter(include_str!("kit/phone.rs"))
        .map(|c| c.get(1).expect("有这一组").as_str())
        .collect();
    assert!(names.len() >= 8, "kit::phone 里认出的共用用例太少（写法变了？）：{names:?}");
    for module in [crate::ios_kit::MODULE, MODULE] {
        let missing: Vec<&str> = names
            .iter()
            .copied()
            .filter(|n| !module.tests.iter().any(|t| t.name == *n) || !module.src.contains(&format!("phone::{n}(t, ")))
            .collect();
        assert!(missing.is_empty(), "{} 的表里没有、没转给 kit::phone 的：{}", module.name, missing.join("、"));
    }
}

/// Android 的 ccaguest：CCA_ANDROID_GUEST 指着的启动脚本；对照 kit::spec 的是它的 kit-tests。设备名和 guest 的 KitTests.kt 里的
/// PHONE_NAME 是同一个（它封的配对消息里写着）
fn guest() -> Phone {
    let guest = PathBuf::from(std::env::var_os("CCA_ANDROID_GUEST").unwrap_or_default());
    let kit_tests = vec![guest.clone().into_os_string(), "kit-tests".into()];
    // 启动脚本靠 JAVA_HOME 或 PATH 找 java；JVM 照 locale 解命令行参数（设备名、别名是中文）
    Phone {
        guest,
        kit_tests,
        env: &["PATH", "JAVA_HOME", "LANG", "LC_ALL"],
        name: "我的 Android 手机",
        other: "Android 平板",
        android: true,
    }
}

fn against_the_spec(t: &mut Ctx) {
    phone::against_the_spec(t, &guest());
}

fn pair_list_attach_type(t: &mut Ctx) {
    phone::pair_list_attach_type(t, &guest());
}

fn wrong_pin_and_used_code(t: &mut Ctx) {
    phone::wrong_pin_and_used_code(t, &guest());
}

fn session_ends(t: &mut Ctx) {
    phone::session_ends(t, &guest());
}

fn a_phone_launches_a_session(t: &mut Ctx) {
    phone::a_phone_launches_a_session(t, &guest());
}

fn a_phone_manages_the_host(t: &mut Ctx) {
    phone::a_phone_manages_the_host(t, &guest());
}

fn pushes_reach_the_phone(t: &mut Ctx) {
    phone::pushes_reach_the_phone(t, &guest());
}

fn accounts_reach_the_phone(t: &mut Ctx) {
    phone::accounts_reach_the_phone(t, &guest());
}

// ---- Android 才有的 ----

/// 直推（docs/dev/push.md「直推」）：手机不经推送服务，登记直推（`push-set direct`）、连着服务器的数据端口收（`ccaguest listen`，和
/// App 同一份 Listen.kt）；服务器没接推送网关也推得了，没登记的换不到收通知的票据。box 上的会话说一条：连着的手机马上收到、拿通知密钥
/// 解开（说话的是哪个会话、卡片上的字），回执过的再连上时不再发。没连着时说的留在服务器上这台手机的信箱里，再连上时先说有几条、再发
/// 过来。拿掉登记（手机上关掉了通知）：服务器断开它收通知的那一条，不再给票据
fn direct_pushes_reach_the_phone(t: &mut Ctx) {
    let phone = guest();
    let (fx, a) = phone::guest_fx(t);
    let url = fx.url();
    let (g, g2) = (Guest::new(&fx, &phone, phone.name), Guest::new(&fx, &phone, phone.other));
    // 还没配对：没有服务器可登记、可连
    assert_eq!(g.ok(&["push-set", "direct"]), "");
    assert_eq!(g.ok(&["listen"]), "");
    let said = phone::pair(&a, &g).0;
    let pid = said.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    phone::pair(&a, &g2);
    let no_direct = format!("listen {url} fail no_direct");
    let r = g.run(&["listen"]);
    assert_eq!((r.code, r.out.trim()), (1, no_direct.as_str()), "{}", r.err);
    // 服务器上记的是 direct，没有令牌
    assert_eq!(g.ok(&["push-set", "direct"]).trim(), format!("push {url} ok"));
    let guests = phone::remote(&fx.d)["guests"].clone();
    let regs: Vec<&Value> = guests.obj().values().filter_map(|x| x.get("push")).collect();
    assert!(regs.len() == 1 && regs[0]["env"].str() == "direct" && regs[0].get("token").is_none(), "{guests}");
    let opened = |l: &Attached, n: usize| has(&l.out(), format!("listen {url} open {n}\n"));
    let mut l = g.spawn(&["listen"]);
    wait_for("手机连上来收通知", secs(30), || opened(&l, 0));
    let mut h = relay::session(&a, Device::KEY, "alice", &[]);
    let s = phone::one_session(&g);
    say(&mut h, &a, "做完了", "第一行回复");
    let n = wait_for("手机收到通知", secs(30), || notes(&l).into_iter().next());
    assert_eq!(
        relay::cols(&n, &["pid", "machine", "title", "subtitle", "body"]),
        list![&pid, "box", "做完了", "alice", "第一行回复"]
    );
    assert_eq!(n["card"], list!["做完了", "来自「box」 · alice", "第一行回复"]);
    assert_eq!(n["sid"], s["sid"], "点开通知接入的就是说话的这个会话");
    assert!((0..=5).contains(&n["age"].i64()), "{n}");
    // 不收了：说 BYE、断开。回执过的那一条，再连上时不再发
    assert_eq!(l.finish(), 0, "{}", String::from_utf8_lossy(&l.err()));
    assert!(has(&l.out(), format!("listen {url} closed closed\n")), "{}", String::from_utf8_lossy(&l.out()));
    let mut l = g.spawn(&["listen"]);
    wait_for("又连上来", secs(30), || opened(&l, 0));
    assert_eq!(l.finish(), 0, "{}", String::from_utf8_lossy(&l.err()));
    assert_eq!(notes(&l), Vec::<Value>::new());
    // 没连着时说的两条：另一台（g2：只推这个会话、也推额度的通知）连着，它收到了后一条，给 g 的前一条服务器就一定已经放进了信箱
    // （宿主给每台手机各发一帧，同一条控制连接上先后到）
    let sid = s["sid"].str().to_string();
    assert_eq!(g2.ok(&["push-set", "direct", "--only", &sid, "--usage"]).trim(), format!("push {url} ok only usage"));
    let mut l2 = g2.spawn(&["listen"]);
    wait_for("另一台连上来", secs(30), || opened(&l2, 0));
    say(&mut h, &a, "第二条", "没连着时说的");
    say(&mut h, &a, "第三条", "也是");
    wait_for("另一台收到两条", secs(30), || notes(&l2).len() == 2);
    let mut l = g.spawn(&["listen"]);
    let got = wait_for("g 连上来收到那两条", secs(30), || Some(notes(&l)).filter(|n| n.len() == 2));
    let titles: Vec<&str> = got.iter().map(|n| n["title"].str()).collect();
    assert_eq!(titles, ["第二条", "第三条"]);
    // 先说信箱里有几条：后一条给 g 的那一帧可能比给 g2 的晚一点到，那就是连上以后才来的
    assert!(opened(&l, 1) || opened(&l, 2), "{}", String::from_utf8_lossy(&l.out()));
    // 拿掉登记：服务器断开它收通知的那一条（ccaguest 自己退出），不再给票据
    assert_eq!(g.ok(&["push-set", "", "sandbox"]).trim(), format!("push {url} ok"));
    assert_eq!(l.wait(), 1, "{}", String::from_utf8_lossy(&l.err()));
    assert!(has(&l.out(), format!("listen {url} closed lost\n")), "{}", String::from_utf8_lossy(&l.out()));
    let r = g.run(&["listen"]);
    assert_eq!((r.code, r.out.trim()), (1, no_direct.as_str()), "{}", r.err);
    assert_eq!(l2.finish(), 0, "{}", String::from_utf8_lossy(&l2.err()));
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
}

/// box 上的会话里说一条通知
fn say(h: &mut Term, a: &Device, title: &str, body: &str) {
    h.send(format!("run {} remote-notify --title {title} --subtitle alice {body}\n", relay::helper(a).display()));
}

/// listen 说的通知（note 开头的那几行）
fn notes(l: &Attached) -> Vec<Value> {
    String::from_utf8_lossy(&l.out()).lines().filter_map(|line| line.strip_prefix("note ")).map(relay::parsed).collect()
}

// ---- 模拟器里真的 App ----

const PKG: &str = "com.cca.remote";

/// 模拟器里的端到端要的：bash android/box.sh e2e 开着模拟器（suite 的容器和它共用网络，adb 连得上）、编好调试版的 APK 指给这里
const EMULATOR: &[Need] = &[Need::Env("CCA_ANDROID_APK")];

/// adb 的一条命令（模拟器只开着一台）：回 (成没成, 输出)
fn adb(args: &[&str]) -> (bool, String) {
    let mut cmd = Cmd::new("adb");
    cmd.args(args).env_inherit().stdin(Stdio::Null).stderr(Stdio::Piped).timeout(secs(120));
    cmd.output().map_or((false, String::new()), |r| (r.status.success(), r.out() + &r.err()))
}

/// 单引号括起来：adb shell 把参数拼成一行交给设备上的 sh
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// App 说的话：调试版的 TestDriver（app/src/debug/kotlin/com/cca/remote/TestDriver.kt）打到 logcat 的那几行（标签 cca-test）。
/// 每次打开带一个记号，App 先说 run 记号，只认那一句往后的（不靠清掉 logcat：logcat -c 时不时清不掉）
struct AppSays {
    token: String,
    read: usize,
    seen: Vec<String>,
    /// 先到的、还没问到的几句（接入的几句谁先谁后不一定）
    unread: Vec<String>,
}

impl AppSays {
    /// 停掉 App，带着这些参数（am start 的 --es、--ez）从头打开
    fn open(extras: &[&str]) -> AppSays {
        adb(&["shell", "am", "force-stop", PKG]);
        AppSays::start(extras)
    }

    /// 不停掉 App 再开一次（singleTask：交给开着的那一个，onNewIntent），App 里的状态（接着的终端）还在
    fn again(extras: &[&str]) -> AppSays {
        AppSays::start(extras)
    }

    fn start(extras: &[&str]) -> AppSays {
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        let token = format!("{}-{}", std::process::id(), RUNS.fetch_add(1, Ordering::SeqCst));
        let extras: Vec<String> = ["--es", "run", &token].iter().chain(extras).map(|a| sh_quote(a)).collect();
        let (ok, out) = adb(&["shell", &format!("am start -W -n {PKG}/.MainActivity {}", extras.join(" "))]);
        assert!(ok && !out.contains("Error"), "打不开 App：{out}");
        AppSays { token, read: 0, seen: Vec::new(), unread: Vec::new() }
    }

    /// 像别的 App（系统相机、浏览器）那样打开配对链接：不指名，系统照清单里的 intent-filter 交给谁就是谁。说配对那一页在哪一步
    fn view(link: &str) -> AppSays {
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        let token = format!("view-{}-{}", std::process::id(), RUNS.fetch_add(1, Ordering::SeqCst));
        adb(&["shell", "am", "force-stop", PKG]);
        let line = format!(
            "am start -W -a android.intent.action.VIEW -d {} --es run {} --ez phase true",
            sh_quote(link),
            sh_quote(&token)
        );
        let (ok, out) = adb(&["shell", &line]);
        assert!(ok && out.contains(&format!("{PKG}/.MainActivity")), "配对链接没交给 App：{out}");
        AppSays { token, read: 0, seen: Vec::new(), unread: Vec::new() }
    }

    /// 等 App 说以 word 开头的一句（最多 limit 秒）：先到的、还没问到的几句留着，后面问到时从它们里找
    fn wait(&mut self, word: &str, limit: u64) -> String {
        let end = Instant::now() + secs(limit);
        loop {
            self.pull();
            if let Some(i) = self.unread.iter().position(|l| l.starts_with(word)) {
                return self.unread.remove(i);
            }
            assert!(Instant::now() < end, "App {limit} 秒没说「{word}」：{:?}", self.seen);
            std::thread::sleep(Duration::from_millis(300));
        }
    }

    /// 已经说了的、以 word 开头的几句不算了：后面等的是这以后才说的（终端照多大排的 shown：一接上先照 box 上的终端排过）
    fn forget(&mut self, word: &str) {
        self.pull();
        self.unread.retain(|l| !l.starts_with(word));
    }

    /// logcat 里这一次打开以后又说了的几句，收进 unread。说了没成的（… fail …、终端的连接关了）就停
    fn pull(&mut self) {
        let out = adb(&["logcat", "-d", "-v", "raw", "-s", "cca-test:I"]).1;
        let lines: Vec<String> =
            out.lines().map(|l| l.trim_end().to_string()).filter(|l| !l.is_empty() && !l.starts_with("--------- ")).collect();
        let mine = format!("run {}", self.token);
        let from = lines.iter().rposition(|l| *l == mine).map_or(lines.len(), |i| i + 1);
        for line in lines.into_iter().skip(from + self.read) {
            self.read += 1;
            self.seen.push(line.clone());
            assert!(
                !format!(" {line} ").contains(" fail ") && !line.starts_with("state closed"),
                "App 说没成：{line}（说过的：{:?}）",
                self.seen
            );
            self.unread.push(line);
        }
    }
}

/// 模拟器的屏幕截一张，存成 dir/名字.png
fn screenshot(dir: &Path, name: &str) {
    let on_device = "/data/local/tmp/cca-test-shot.png";
    assert!(adb(&["shell", "screencap", "-p", on_device]).0, "截不了图");
    let _ = std::fs::create_dir_all(dir);
    let to = dir.join(format!("{name}.png"));
    assert!(adb(&["pull", on_device, &phone::text(&to)]).0, "拿不回截图");
}

/// 链接里的一个参数（照百分号解码）
fn link_param(link: &str, key: &str) -> String {
    let query = link.split_once('?').map_or("", |(_, q)| q);
    let raw = query.split('&').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('=')).unwrap_or_default();
    let mut out = Vec::new();
    let mut b = raw.bytes();
    while let Some(c) = b.next() {
        if c == b'%' {
            let hex: String = b.by_ref().take(2).map(char::from).collect();
            out.push(u8::from_str_radix(&hex, 16).unwrap_or(b'?'));
        } else {
            out.push(c);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 模拟器里真的 App（调试版；box.sh e2e 开着 api37 的模拟器）：配对链接像别的 App 那样打开，交给了 App、先问一句；
/// 拿 cca remote pair --web 给的链接配对（am start 带的参数代替点界面）、
/// 电脑上记着的名字是 App 的默认名字（不是系统里的设备名）、列出 box 上的会话；关掉 App 再开（新的进程）配对还在、服务器还认
/// （配对的密钥封着存，封的钥匙在 Android 的密钥库里）；密钥库、封好的密钥文件在真的系统上试一遍；取消配对以后服务器上也没了。
/// 列着会话的那一页截一张（CCA_ANDROID_SHOTS 指的目录：box.sh 拿回 android/build/e2e/shots/）
fn in_the_emulator(t: &mut Ctx) {
    let apk = std::env::var("CCA_ANDROID_APK").unwrap_or_default();
    let (fx, a) = phone::guest_fx(t);
    // 每次重新装：上一次的配对表、密钥库里的钥匙都不留（卸载时系统一起删掉）
    adb(&["uninstall", PKG]);
    let (ok, out) = adb(&["install", &apk]);
    assert!(ok, "装不上 {apk}：{out}");
    t.defer(|| {
        adb(&["shell", "am", "force-stop", PKG]);
        adb(&["reverse", "--remove-all"]);
    });
    // 链接里的服务器在 127.0.0.1 上：模拟器里的 127.0.0.1 是它自己，经 adb 转到这边（suite 和模拟器共用网络）。
    // 接入会话连的是数据端口：服务器让设备连转发器的那一个（fx.sniff）
    for port in [fx.srv.port, fx.sniff.port] {
        let tcp = format!("tcp:{port}");
        assert!(adb(&["reverse", &tcp, &tcp]).0, "adb reverse {tcp} 没成");
    }
    let mut h = relay::session(&a, Device::KEY, "alice", &[]);
    let (mut p, link) = phone::show(&a);
    // 经链接打开：先问一句（和链接里写的那台电脑配对？），不直接配。名字是 box 上的主机名（容器里是容器的编号）
    let machine = link_param(&link, "n");
    assert!(!machine.is_empty(), "{link}");
    assert_eq!(AppSays::view(&link).wait("phase ", 60), format!("phase confirm {machine}"));
    let mut app = AppSays::open(&["--es", "pair", &link]);
    let pid = app.wait("pair ok ", 90).trim_start_matches("pair ok ").to_string();
    assert_eq!(p.wait(secs(60)), 0);
    let rows: Vec<Value> = relay::peers(&a).obj().values().map(|r| relay::cols(r, &["name", "web"])).collect();
    assert_eq!(rows, [list!["我的 Android 手机", true]]);
    // box 把会话的说明封给新配的这台手机要一会儿：重开 App 查，查到为止（和 phone.rs 的 one_session 一样最多等 30 秒）。
    // 每次重开都是新的进程：配对表、封好的密钥是从存着的读回来的
    let want = re(&format!("^list {pid} 1 [0-9a-f]{{32}}:on$"));
    let end = Instant::now() + secs(30);
    let listed = loop {
        let l = AppSays::open(&["--ez", "list", "true"]).wait(&format!("list {pid} "), 60);
        if want.is_match(&l) {
            break l;
        }
        assert!(Instant::now() < end, "30 秒内 App 没列出 box 上的会话：{l}");
    };
    let shots = std::env::var_os("CCA_ANDROID_SHOTS").map(PathBuf::from);
    if let Some(dir) = &shots {
        screenshot(dir, "e2e-sessions");
    }
    // 接入 box 上的会话（照 iPhone 的 in_the_simulator）：App 说自己能缩放，一接上会话就照手机排（列数是手机的；行数是两边都画得下的），
    // App 的终端也照它排；敲的字到了 box 上的会话
    let mark = h.mark();
    let mut extras = vec!["--es", "type", "say from-the-android"];
    extras.extend("--ez attach true --ez keys true --ez wheel true --ez sizes true".split(' '));
    let mut app = AppSays::open(&extras);
    app.wait("session ", 90);
    app.wait("state open", 90);
    let end = h.expect_since(r"<size \d+ (\d|[0-7]\d)>", mark);
    let got = String::from_utf8_lossy(&h.out()[mark..end]).into_owned();
    let sizes = re(r"<size (\d+) (\d+)>");
    let last = sizes.captures_iter(&got).last().map(|c| (c[1].to_string(), c[2].to_string())).expect("会话改了大小");
    app.wait(&format!("shown {} {}", last.1, last.0), 30);
    app.wait("typed", 30);
    h.expect("<from-the-android>");
    // 按键条、「快捷键」菜单（--ez keys true）：会话没开 kitty 键盘协议时是传统的写法，box 上的会话的终端把收到的回显出来（ESC 回显成 ^[）：
    // Esc、Shift+Tab（CSI Z）、/、上（CSI A）、选模型（Claude Code 的 Alt+P：ESC p），换行（Ctrl+J：LF）把这一行交出去
    // App 敲完那一行接着就按，不等会话回话（真的终端里也一样）：会话回的「<from-the-android>」那一行可能夹在这几个键的回显中间，先去掉它再认
    let e = r"(?:\^\[|\x1b)";
    app.wait("keys legacy", 30);
    h.expect_apart(&format!(r"{e}{e}\[Z/{e}\[A{e}p\r?\n"), mark, r"<from-the-android>\r*\n");
    // 手机上敲 kitty：会话开了 kitty 键盘协议（像 Claude Code、Codex 那样），同样的键照协议写，换行是 Ctrl+J 的 CSI u
    h.expect("<kitty>");
    app.wait("keys kitty", 60);
    h.expect(&format!(r"{e}\[27u{e}\[9;2u{e}\[106;5u"));
    // 接着实体键盘（adb 按的键和真的键盘一样先经输入法、再到终端）：F5、Ctrl+Shift+A 照协议写（kitty 的 1：CSI 15~、CSI 97;6u），
    // 单按下去的 Ctrl、Shift 不发什么；回车把这一行交出去（假客户端按行读，不交出去后面敲的 mouse 就对不上了）
    let mark = h.mark();
    for keys in ["KEYCODE_F5", "KEYCODE_CTRL_LEFT KEYCODE_SHIFT_LEFT KEYCODE_A", "KEYCODE_ENTER"] {
        let how = if keys.contains(' ') { "keycombination" } else { "keyevent" };
        let mut args = vec!["shell", "input", how];
        args.extend(keys.split(' '));
        assert!(adb(&args).0, "adb shell input {how} {keys} 没成");
    }
    h.expect_since(&format!(r"{e}\[15~{e}\[97;6u\r?\n"), mark);
    // 会话开了鼠标上报（像 Claude Code 的全屏界面）：手指往下拖三行是三格往上的滚轮（SGR 64），box 上的终端把它回显出来。
    // 这边打了字（box 上的终端）：会话又照 box 上的终端排，App 缩小了画；滚轮不算打字，会话的大小没跟着手机变
    let mark = h.mark();
    app.forget("shown ");
    h.send(b"mouse\n");
    h.expect_since("<size 24 80>", mark);
    app.wait("shown 80 24", 30);
    assert_eq!(app.wait("wheel", 60), "wheel");
    let wheel_at = h.expect_since(r"(\^\[|\x1b)\[<64;\d+;\d+M(\^\[|\x1b)\[<64;\d+;\d+M(\^\[|\x1b)\[<64;\d+;\d+M", mark);
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!has(&h.out()[wheel_at..], "<size"), "{:?}", String::from_utf8_lossy(&h.out()[wheel_at..]));
    if let Some(dir) = &shots {
        screenshot(dir, "e2e-terminal");
    }
    // 返回会话列表（--ez leave true：像按了返回）就断开，App 不再留着接着的终端：接着时服务器数的接入里算着这台手机，返回以后没有了
    // （App 等服务器看到了才再查列表，不把自己算成「另有 1 处接入」）。会话在 box 上照常运行
    let mut app = AppSays::again(&["--ez", "leave", "true"]);
    assert_eq!(app.wait("attached viewers ", 60), "attached viewers 1");
    app.wait("left ok", 30);
    assert_eq!(app.wait("left viewers ", 60), "left viewers 0");
    // 前面滚轮的那几下还在这一行里（没有换行，假客户端按行读）：先换一行
    h.send(b"\nsay still-here\n");
    h.expect("<still-here>");
    // 关掉再开：配对表、封好的密钥都读得回来，服务器还认这台手机
    let mut app = AppSays::open(&["--ez", "list", "true"]);
    assert_eq!(app.wait(&format!("list {pid} "), 60), listed);
    let mut app = AppSays::open(&["--es", "selftest", "store"]);
    assert_eq!(app.wait("selftest ", 60), "selftest store ok");
    // 取消配对：服务器上的记录没了
    let mut app = AppSays::open(&["--ez", "unpair", "true"]);
    assert_eq!(app.wait("unpaired ", 60), format!("unpaired {pid}"));
    let doc = phone::remote(&fx.d);
    assert_eq!((&doc["edges"], &doc["guests"]), (&obj! {}, &obj! {}));
}
