# 为 Jetson Orin NX 构建 NekoPix

目标环境为 **JetPack 7.2.x、原生 X11 桌面**。本次交叉构建读取的本地根文件系统为 Ubuntu 24.04.4，`/etc/nv_tegra_release` 标记 **R39.2.1**。已在开发板核对 Ubuntu 24.04.5、JetPack 7.2.2-b56、L4T 39.2.2 和 GNOME 46。上板后用 `head -n 1 /etc/nv_tegra_release`、`dpkg-query -W nvidia-jetpack nvidia-l4t-core` 和 `echo "$XDG_SESSION_TYPE"` 记录实际组合。精简镜像可能没有安装 JetPack 元包。

## 在 amd64 主机交叉编译

在仓库根目录执行。已验证的编译环境使用 Rust 1.101.0 和配套的 ARM64 标准库。Rust 1.97.0 编译 GPUI 0.3.0 时会遇到 `DropGuard` 错误。

1. 主机准备 Cargo、Rust、`pkg-config`、`binutils`、`gcc-aarch64-linux-gnu` 和 `g++-aarch64-linux-gnu`。使用 rustup 时运行 `rustup target add aarch64-unknown-linux-gnu`。
2. 将 **arm64 开发文件** 放进与目标系统匹配的独立 sysroot。需要 glibc 开发文件及 `libxkbcommon-dev`、`libxkbcommon-x11-dev`、`libfontconfig-dev`、`libfreetype-dev`、`libxcb1-dev`、`libx11-dev` 和它们的依赖。保留 `usr/include`、`usr/lib/aarch64-linux-gnu` 和 `.pc` 文件，检查符号链接是否指向目标库。可在单独的开发目录补齐缺包，保留原始板端镜像。
3. 把以下路径替换为实际目录。使用自带工具链时，`CROSS_COMPILE` 也可写成绝对路径前缀，例如 `/opt/cross/bin/aarch64-linux-gnu-`。

```bash
export SYSROOT=/path/to/arm64-sysroot
export CROSS_COMPILE=aarch64-linux-gnu-
scripts/cross-arm64.sh --check
scripts/cross-arm64.sh
bin=target/arm/aarch64-unknown-linux-gnu/release/neko-pix
readelf -h "$bin" | grep Machine
scripts/package-deb.sh "$bin" dist
```

使用本地已准备的 SDK 布局时，可省略上述两个环境变量。脚本默认查找 `build/arm-dev/sysroot` 和已配置相同 sysroot 的 `build/arm-dev/bin/aarch64-linux-gnu-*` 包装器。这些构建目录不随源码分发。若同时准备了独立 Rust 工具链及依赖缓存，可执行以下命令。

```bash
unset SYSROOT CROSS_COMPILE
project="$PWD"
export PATH="$project/build/toolchain/bin:$PATH"
export CARGO_HOME="$project/build/cargo"
scripts/cross-arm64.sh --check
(cd /tmp && "$project/scripts/cross-arm64.sh" --offline)
```

从项目树外启动离线构建可避免上级目录的 Cargo 镜像配置覆盖缓存来源。`--check` 只检查工具、标准库和目标库元数据。另行解压的 Rust 标准库可用 `NEKOPIX_ARM_RUST_SYSROOT` 指向含 `lib/rustlib/aarch64-unknown-linux-gnu/lib` 的目录。脚本默认用 4 个编译任务、release 优化等级 1，可通过 `CARGO_BUILD_JOBS` 和 `CARGO_PROFILE_RELEASE_OPT_LEVEL` 调整。

## 在 Orin NX 上原生构建

使用板上的 Rust 和本机工具链，准备 `build-essential`、`pkg-config` 及上列开发包。在项目根目录执行以下命令，内存紧张时把任务数降到 1。

```bash
CARGO_BUILD_JOBS=2 CARGO_PROFILE_RELEASE_OPT_LEVEL=1 cargo build --locked --release
scripts/package-deb.sh target/release/neko-pix dist
```

本次检查的 arm64 产物引用了 `GLIBC_2.39`。部署前用 `getconf GNU_LIBC_VERSION` 核对板上运行库，旧版 Ubuntu 需按对应 sysroot 重新构建。可用 `qemu-aarch64-static -L "$SYSROOT" "$bin" --version` 做加载检查。已在实际 Orin NX 上运行隔离桌面测试，见 [实机与媒体环境](0.4-录屏与剪辑.md)。验证物理显示器、Vulkan 渲染和推理共载请保留板端 NVIDIA 驱动。
## 在没有板子的机器检验 arm64 界面

`tests/qemu-app.sh` 使用 `ARM_ROOTFS` 指向完整的 arm64 用户态文件系统。通用例程需要 QEMU、Xvfb、Openbox、xclip、xdotool、ImageMagick、dbus-run-session 和 Python 3。图形库、Mesa 软件驱动和字体须可用。在 amd64 主机分别运行两条命令，第二条还需安装 GNOME Shell 及 X11 后端。这里运行的是模拟的 arm64 应用以及主机的 X11 窗口管理器。

```bash
export ARM_ROOTFS=/path/to/ubuntu-arm64-rootfs
tests/smoke-x11.sh tests/qemu-app.sh arm
tests/smoke-x11.sh tests/qemu-app.sh gnomearm
```

设置 `ARM_EXTRA=1` 可继续验证中英提字、二维码和长图。QEMU 用户态只模拟指定的 ELF。如果要让 tesseract 也运行 arm64 版本，准备一个位于 PATH 最前的可执行文件，命名为 `tesseract`。下面使用单独解包到 `ARM_EXTRA_ROOT` 的 Ubuntu arm64 软件包。把 TESSDATA_PREFIX 指到包含 chi_sim 和 eng 的已解包数据目录。只读根文件系统需要包含其余共享库。

```bash
#!/bin/bash
set -eu
lib="$ARM_ROOTFS/usr/lib/aarch64-linux-gnu"
exec qemu-aarch64-static -L "$ARM_ROOTFS" \
  -E "LD_LIBRARY_PATH=$ARM_EXTRA_ROOT/usr/lib/aarch64-linux-gnu:$lib:$lib/pulseaudio:$lib/blas:$lib/lapack" \
  "$ARM_EXTRA_ROOT/usr/bin/tesseract" "$@"
```

测试时检查实际执行的 Tesseract 版本与 ELF 架构。QEMU 初次渲染可能需要数分钟，在模拟结果中不比较性能。
