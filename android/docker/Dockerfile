# Android 版的编译、测试环境（docs/dev/android.md「环境」）：只在测试机上建（android/box.sh），这台 Mac 上什么都不装。
# 版本、校验和都写死在这里：换版本改这里和 docs/dev/android.md 的表，镜像的名字跟着这个文件的摘要变（box.sh 照它认要不要重新建）。

# 基础：Temurin 的 JDK 21（Ubuntu 24.04），按摘要钉住
FROM eclipse-temurin:21-jdk-noble@sha256:a6f73619f3c753f282c0c407c5b9b97ca0885745153883fe9aa3aa1c0ee5b22b

# Android SDK 的命令行工具（sdkmanager、avdmanager）：用 22.0。23.0 起 sdkmanager 换成了「Android CLI」：运行时从 Google 下载它自己的
# 程序（不钉版本），默认把用到的命令上报给 Google；22.0 还是原来的 Java 版。SHA-1 和 Google 的仓库清单对过，SHA-256 是下载下来算的
ARG CMDLINE_ZIP=commandlinetools-linux-15859902_latest.zip
ARG CMDLINE_SHA256=4e4c464f145a7512b57d088ac6c278c03c9eea610886b35a5e0804e74eedf583
# Gradle：不用仓库里的 wrapper（编译只在这个镜像里做）；校验和是 services.gradle.org 发布的
ARG GRADLE_VERSION=9.9.3
ARG GRADLE_SHA256=4f2135b741f272acc88c168a52202a0a63fceee0cd61ee753da79694cd2b1e4b

ENV LANG=C.UTF-8 \
    ANDROID_HOME=/opt/android-sdk \
    ANDROID_SDK_ROOT=/opt/android-sdk \
    GRADLE_USER_HOME=/cache/gradle \
    ANDROID_USER_HOME=/cache/android \
    PATH=/opt/gradle/bin:/opt/android-sdk/cmdline-tools/latest/bin:/opt/android-sdk/platform-tools:/opt/android-sdk/emulator:/opt/java/openjdk/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

# 模拟器（不开窗口）要的系统库，脚本要的几个命令；ssh-keygen（-Y verify）、openssl 给端到端的测试（tests/ 的 kit 用它们）
RUN apt-get update \
 && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      unzip curl git rsync file procps iproute2 xxd jq openssh-client openssl \
      libpulse0 libnss3 libxcomposite1 libxcursor1 libxi6 libxtst6 libasound2t64 libxdamage1 libxrandr2 \
      libgbm1 libdrm2 libxkbfile1 libgl1 libegl1 libx11-6 libx11-xcb1 libxcb1 libbsd0 libfontconfig1 \
      libdbus-1-3 libxkbcommon0 libxkbcommon-x11-0 libxcb-cursor0 \
 && rm -rf /var/lib/apt/lists/*

RUN set -eu; cd /tmp; \
    curl -q -fsSLo cmdline.zip "https://dl.google.com/android/repository/${CMDLINE_ZIP}"; \
    echo "${CMDLINE_SHA256}  cmdline.zip" | sha256sum -c -; \
    mkdir -p "$ANDROID_HOME/cmdline-tools"; unzip -q cmdline.zip -d "$ANDROID_HOME/cmdline-tools"; \
    mv "$ANDROID_HOME/cmdline-tools/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"; rm cmdline.zip

# 模拟器和两个系统镜像：最新的 Android 17（API 37）、最低支持的 Android 8.0（API 26）。都是 AOSP 的、不带 Google 服务（国产手机大多没有）。
# 大、很少换，放在前面（换编译用的包不用重新下）；sdkmanager 照 Google 的清单核对每个包
RUN yes | sdkmanager --licenses > /dev/null \
 && sdkmanager --install "emulator" "system-images;android-37.0;default;x86_64" "system-images;android-26;default;x86_64" > /dev/null

# 编译用的：platform 37.2（Compose 要 compileSdk 37.1 以上），build-tools 36.0.0（AGP 9.5 默认用的那一版；
# 工程里关了自动下载 android.builder.sdkDownload=false，缺了直接报错，不在每次的临时容器里下）
RUN sdkmanager --install "platform-tools" "platforms;android-37.2" "build-tools;36.0.0" > /dev/null

RUN set -eu; cd /tmp; \
    curl -q -fsSLo gradle.zip "https://services.gradle.org/distributions/gradle-${GRADLE_VERSION}-bin.zip"; \
    echo "${GRADLE_SHA256}  gradle.zip" | sha256sum -c -; \
    unzip -q gradle.zip -d /opt; mv "/opt/gradle-${GRADLE_VERSION}" /opt/gradle; rm gradle.zip

# 装了哪些版本记在镜像里（docs/dev/android.md 的表照它写）；/cache 是运行时挂卷的地方，建镜像时留下的清掉
RUN { sdkmanager --list_installed 2>/dev/null; java -version 2>&1; gradle --version 2>/dev/null; } > /opt/android-sdk/installed.txt; rm -rf /cache

# 模拟器只在这几处找 AVD（不看 ANDROID_USER_HOME）：都指到挂卷的 /cache/android
ENV ANDROID_AVD_HOME=/cache/android/avd \
    ANDROID_EMULATOR_HOME=/cache/android

WORKDIR /work
