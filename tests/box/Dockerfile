# 回归在测试机上跑 suite 的环境（tests/box.sh 建它、在它里面编和跑；docs/dev/rust.md「测试机」）：Rust 照 cli/rust-toolchain.toml，
# 加上 cca 在 Linux 上要的命令（cca install 的 need_deps）和用例要的（ruby：假路由器上跑的 apply.rb；tzdata：时区的名字；
# tzdata-legacy：Asia/Calcutta 这类旧名字，macOS 自带、Debian 13 起挪到了这个包里，单元测试比旧名字要它；
# lsof：隔离检查照它认谁开着账号的资料目录；en_US.UTF-8：用例照 Mac 上一样带着它跑）。镜像的名字跟着这个文件和 rust-toolchain.toml 的摘要变：改了哪个都重建
FROM rust:1.100.0-slim-trixie
COPY rust-toolchain.toml /opt/cca/rust-toolchain.toml
# 进了带 rust-toolchain.toml 的目录，rustup 照它装：现在装好，跑的时候不联网下载
RUN cd /opt/cca && (rustup toolchain install || true) && cargo --version && rustc --version
RUN apt-get update && apt-get install -y --no-install-recommends bash ca-certificates curl findutils git gzip iproute2 locales lsof \
	netcat-openbsd openssh-client openssl perl procps psmisc ruby sqlite3 tar tzdata tzdata-legacy xz-utils \
	&& sed -i 's/^# *en_US.UTF-8 UTF-8/en_US.UTF-8 UTF-8/' /etc/locale.gen && locale-gen \
	&& rm -rf /var/lib/apt/lists/*
# 用例在 Mac 上不是 root 跑的（权限的检查、600 的文件才作数）：这里也用一个普通用户。编出来的、下载的依赖放在卷里，
# 卷第一次挂上时照镜像里这两个目录的主人建
RUN useradd -m -u 1000 cca && mkdir -p /target /cargo && chown cca:cca /target /cargo
ENV CARGO_HOME=/cargo CARGO_TARGET_DIR=/target LANG=en_US.UTF-8
