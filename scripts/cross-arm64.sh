#!/usr/bin/env bash
# Cross-build on a Linux host using an Ubuntu-style arm64 development sysroot.
set -euo pipefail

if [[ ${1:-} == --help || ${1:-} == -h ]]; then
    echo "Usage: SYSROOT=/path/to/arm64 CROSS_COMPILE=aarch64-linux-gnu- $0 [--check | --offline]"
    exit 0
fi

fail() { printf 'cross-arm64: %s\n' "$*" >&2; exit 1; }
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
target=aarch64-unknown-linux-gnu
sdk=${NEKOPIX_ARM_DIR:-"$root/build/arm-dev"}
sysroot=$(realpath -e -- "${SYSROOT:-$sdk/sysroot}") || fail "Set SYSROOT to the ARM64 development root"
libs="$sysroot/usr/lib/aarch64-linux-gnu"
[[ $sysroot != / && -r $libs/libc.so.6 ]] || fail "Missing target libc under $libs"
header=$(LC_ALL=C readelf -h "$libs/libc.so.6")
grep -Eq 'Machine:[[:space:]]+AArch64' <<<"$header" || fail "SYSROOT is not AArch64"

# The optional local SDK wrappers already set GCC's sysroot and library paths.
if [[ -z ${CROSS_COMPILE:-} && -z ${SYSROOT:-} && -x $sdk/bin/aarch64-linux-gnu-gcc ]]; then
    prefix="$(realpath -e -- "$sdk/bin")/aarch64-linux-gnu-"
else
    prefix=${CROSS_COMPILE:-aarch64-linux-gnu-}
    [[ $sysroot != *[[:space:]]* ]] || fail "Choose a sysroot path without spaces for Cargo linker flags"
    export CFLAGS_aarch64_unknown_linux_gnu="${CFLAGS_aarch64_unknown_linux_gnu:-} --sysroot=$sysroot"
    export CXXFLAGS_aarch64_unknown_linux_gnu="${CXXFLAGS_aarch64_unknown_linux_gnu:-} --sysroot=$sysroot"
    flags="-C link-arg=--sysroot=$sysroot -C link-arg=-B$libs/ -L native=$libs -C link-arg=-Wl,-rpath-link,$libs"
    export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS="${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS:-} $flags"
fi
for tool in gcc g++ ar ranlib; do
    command -v "${prefix}$tool" >/dev/null || fail "Missing ${prefix}$tool"
done
[[ $("${prefix}gcc" -dumpmachine) == aarch64*-linux-gnu* ]] || fail "Expected an AArch64 GNU toolchain"
export CC_aarch64_unknown_linux_gnu="${prefix}gcc"
export CXX_aarch64_unknown_linux_gnu="${prefix}g++"
export AR_aarch64_unknown_linux_gnu="${prefix}ar"
export RANLIB_aarch64_unknown_linux_gnu="${prefix}ranlib"
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER="$CC_aarch64_unknown_linux_gnu"

# Keep host build scripts and proc macros on the host's own tools and libraries.
pcdirs="$libs/pkgconfig:$sysroot/usr/lib/pkgconfig:$sysroot/usr/share/pkgconfig"
export PKG_CONFIG_ALLOW_CROSS_aarch64_unknown_linux_gnu=1
export PKG_CONFIG_SYSROOT_DIR_aarch64_unknown_linux_gnu="$sysroot"
export PKG_CONFIG_LIBDIR_aarch64_unknown_linux_gnu="$pcdirs"
export PKG_CONFIG_PATH_aarch64_unknown_linux_gnu=""
PKG_CONFIG_PATH="" PKG_CONFIG_SYSROOT_DIR="$sysroot" PKG_CONFIG_LIBDIR="$pcdirs" \
    pkg-config --print-errors --exists xkbcommon xkbcommon-x11 fontconfig freetype2 xcb x11

if [[ -n ${NEKOPIX_ARM_RUST_SYSROOT:-} ]]; then
    rustroot=$(realpath -e -- "$NEKOPIX_ARM_RUST_SYSROOT")
    [[ $rustroot != *[[:space:]]* ]] || fail "Choose a Rust sysroot path without spaces"
    export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS="${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS:-} --sysroot=$rustroot"
else
    rustroot=$(rustc --print sysroot)
fi
compgen -G "$rustroot/lib/rustlib/$target/lib/libstd-*.rlib" >/dev/null || fail "Install Rust std for $target matching rustc"
if [[ ${1:-} == --check ]]; then
    rustc --version
    printf 'Target %s\nCompiler %s\nSysroot %s\n' "$target" "$CC_aarch64_unknown_linux_gnu" "$sysroot"
    exit 0
fi

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/arm}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
export CARGO_PROFILE_RELEASE_OPT_LEVEL="${CARGO_PROFILE_RELEASE_OPT_LEVEL:-1}"
exec cargo build --manifest-path "$root/Cargo.toml" --target "$target" --release --locked "$@"
