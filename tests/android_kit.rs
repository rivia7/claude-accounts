//! Android 版（android/）在这台 Mac 上查得了的那一半：不用 Java、不连测试机，回归每次都跑（docs/dev/android.md「测试」）。
//! 编、单元测试、模拟器里截图在测试机的 Docker 里（`bash android/box.sh test`），不在这里。
//! - pinned：编译环境、依赖的版本都钉死。Dockerfile 的基础镜像按摘要钉住、下载的文件核对 SHA-256、SDK 的包写全版本；
//!   gradle/libs.versions.toml 里都是确定的版本，编译脚本不另写版本、只从 Google 和 Maven Central 拿
//! - verified：Gradle 的依赖校验开着（gradle/verification-metadata.xml），每个组件都有 SHA-256，libs.versions.toml 里的库、插件
//!   都在里面（换了版本却没重新生成：bash android/box.sh deps）
//! - no_keys_or_addresses：android/ 下没有签名的钥匙、编出来的包，没有真实的 IP 地址（测试机的地址只放在 .env）；编译脚本里没有签名的配置
//! - manifest：App 不备份、换机不迁移数据、不走明文的 HTTP；要的权限、对外开放的界面和这里的表一样（表里写着为什么）
//! - same_logo：启动器的图标和网页端的 server/web/logo.svg 是同一个字形（路径、渐变、粗细），底色和 macos/tools/make-icon 画的一样
//! - shared_cases：kit::phone 里和 iPhone 共用的用例，tests/ios_kit.rs、这里都登记了、都转给了它（只在一边加的话另一边不跑也不报）
//! - against_the_spec、pair_list_attach_type、wrong_pin_and_used_code、session_ends、a_phone_launches_a_session、a_phone_manages_the_host、
//!   pushes_reach_the_phone、accounts_reach_the_phone：和 iPhone 共用的那几个（kit::phone，说明在那里）：协议核心 android/kit 对照 kit::spec，
//!   和真的服务器、真的 cca 端到端，手机那一头是 android/guest 的 ccaguest（JVM 上跑，和 App 用同一份 :kit）。要 Java：只在测试机的 Docker
//!   里跑（bash android/box.sh e2e 编好 ccaguest、用 CCA_ANDROID_GUEST 指给它），没有时跳过

use kit::case;
use kit::fsx;
use kit::harness::{self, Ctx, Module, Need};
use kit::phone::{self, Phone};
use regex::{Captures, Regex};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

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
    ],
};

/// 端到端的那几个要的：box.sh e2e 编好的 ccaguest（Gradle 的 installDist 出的启动脚本）
const GUEST: &[Need] = &[Need::Env("CCA_ANDROID_GUEST")];

/// App 要的权限，和为什么（AndroidManifest.xml 里的要和这张表一样）。装的时候、系统设置里用户看得到：加一项先想清楚
const PERMISSIONS: &[(&str, &str)] = &[];

/// 对外开放（android:exported="true"）的界面，和为什么：别的 App 能直接打开它们
const EXPORTED: &[(&str, &str)] = &[(".MainActivity", "桌面上点开的那一页")];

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
        "android/ 下不放签名的钥匙、编出来的包（钥匙只在维护者的 Mac 上，docs/dev/android.md「签名」）：{keys:?}"
    );
    let ip = re(r"\b(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})\b");
    for path in &all {
        // 里面只有组件的版本号（有四段的）和校验和
        if path.ends_with("gradle/verification-metadata.xml") {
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
                "{}：编译脚本里不写签名的配置（{word}）。签名在测试机上一个不联网的临时容器里做，钥匙不落盘：docs/dev/android.md「签名」",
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

// ---- 和 iPhone 共用的用例（kit::phone） ----

/// kit::phone 里和 iPhone 共用的用例（`pub fn 名字(t: &mut Ctx, phone: &Phone)`）两边的表里都有、都转给了它。源码编进程序里
/// （测试机的容器里只有 android/ 那几样，没有 tests/）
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
        guest, kit_tests, env: &["PATH", "JAVA_HOME", "LANG", "LC_ALL"], name: "我的 Android 手机", other: "Android 平板"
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
