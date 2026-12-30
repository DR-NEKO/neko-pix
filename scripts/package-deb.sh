#!/usr/bin/env bash
# Package a prebuilt native or cross-compiled binary without executing it.
set -euo pipefail
export LC_ALL=C
umask 022

usage() {
    printf 'Usage: %s [BINARY [OUTPUT_DIR]]\n' "$0"
    printf 'Defaults: target/release/neko-pix and dist/ under the project root.\n'
}

fail() {
    printf 'package-deb: %s\n' "$*" >&2
    exit 1
}

if [[ ${1:-} == --help || ${1:-} == -h ]]; then
    usage
    exit 0
fi
if (( $# > 2 )); then
    usage >&2
    exit 2
fi

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
binary=${1:-"$root/target/release/neko-pix"}
output=${2:-"$root/dist"}
[[ -f $binary && -r $binary ]] || fail "No readable binary at $binary"
binary=$(realpath -- "$binary")
version=$(awk -F '"' '
    /^\[/ { package = ($0 == "[package]") }
    package && /^[[:space:]]*version[[:space:]]*=[[:space:]]*"/ { print $2; exit }
' "$root/Cargo.toml")
[[ $version =~ ^[0-9][0-9a-zA-Z.+~-]*$ ]] || fail "Invalid package version in Cargo.toml"
dpkg --validate-version "$version"

# Don't rely on the host's uname or ldd. Reject archives, object files,
# shared libraries, and binaries that would load libraries from build paths.
elf=$(readelf --wide --file-header --program-headers --dynamic "$binary") || fail "Invalid ELF"
[[ $elf == 'ELF Header:'* ]] || fail "Expected one executable ELF"
grep -Eq 'Class:[[:space:]]+ELF64$' <<<"$elf" || fail "Expected ELF64"
grep -Eq 'Data:.*little endian$' <<<"$elf" || fail "Expected little-endian ELF"
grep -Eq 'Type:[[:space:]]+(EXEC|DYN)[[:space:]]' <<<"$elf" || fail "Expected executable or PIE"
if grep -Eq 'Type:[[:space:]]+DYN' <<<"$elf" && ! grep -Eq '\(FLAGS_1\).+ PIE([[:space:]]|$)' <<<"$elf"; then
    fail "Shared objects cannot be installed as an executable"
fi
machine=$(awk -F ':[[:space:]]+' '/^[[:space:]]*Machine:/ { print $2 }' <<<"$elf")
case $machine in
    'Advanced Micro Devices X86-64') arch=amd64; loader=/lib64/ld-linux-x86-64.so.2 ;;
    AArch64) arch=arm64; loader=/lib/ld-linux-aarch64.so.1 ;;
    *) fail "Unsupported machine $machine" ;;
esac
[[ $elf == *"[Requesting program interpreter: $loader]"* ]] || fail "Expected a glibc executable for $arch"
if grep -Eq '\(NEEDED\).+\[[^]]*/|\((RPATH|RUNPATH)\).+(\[|:)/' <<<"$elf"; then
    fail "Remove absolute runtime library paths and rebuild"
fi

# Honour the actual libc floor of each build, including builds on newer
# Ubuntu root filesystems. Vulkan ICD selection stays with the host.
glibc=$(readelf --wide --version-info "$binary" |
    sed -nE 's/.*Name: GLIBC_([0-9.]+)[[:space:]].*/\1/p' | sort -V | tail -n 1)
[[ -n $glibc ]] || fail "Missing glibc version requirements"
depends="libc6 (>= $glibc), libgcc-s1, libvulkan1, libfontconfig1, libfreetype6, libxkbcommon0, libxkbcommon-x11-0, libxcb1, libx11-6, libegl1, libxcursor1, xdg-utils"
# JetPack's repository can win apt priority with an FFmpeg lacking capture
# devices. On ARM a working Ubuntu build may already live in ~/.local/bin.
if [[ $arch == amd64 ]];then depends+=", ffmpeg";fi
depends+=", pulseaudio-utils, tesseract-ocr, tesseract-ocr-eng, tesseract-ocr-chi-sim, fonts-noto-cjk"
if grep -Eq '\(NEEDED\).*\[lib(ssl|crypto)\.so\.3\]' <<<"$elf"; then
    depends+=", libssl3t64 | libssl3"
fi
if grep -Eq '\(NEEDED\).*\[libstdc\+\+\.so\.6\]' <<<"$elf"; then
    depends+=", libstdc++6"
fi

mkdir -p -- "$output"
output=$(realpath -- "$output")
work=$(mktemp -d -- "$output/.neko-pix.XXXXXXXX")
trap 'rm -rf -- "${work:?}"' EXIT
stage="$work/package"
install -d -m 0755 "$stage/DEBIAN"
install -Dm755 "$binary" "$stage/usr/bin/neko-pix"
install -Dm644 "$root/packaging/neko-pix.desktop" "$stage/usr/share/applications/neko-pix.desktop"
install -Dm644 "$root/packaging/neko-pix-pin.desktop" "$stage/usr/share/applications/neko-pix-pin.desktop"
install -Dm644 "$root/packaging/neko-pix.svg" "$stage/usr/share/icons/hicolor/scalable/apps/neko-pix.svg"
if [[ -f $root/packaging/neko-pix.png ]]; then
    install -Dm644 "$root/packaging/neko-pix.png" "$stage/usr/share/icons/hicolor/128x128/apps/neko-pix.png"
fi
for size in 16 22 24 32 48 64 256; do
    install -Dm644 "$root/packaging/icons/neko-pix-$size.png" "$stage/usr/share/icons/hicolor/${size}x${size}/apps/neko-pix.png"
done
for entry in "$root"/packaging/notices/*; do
    [[ -f $entry ]] || continue
    install -Dm644 "$entry" "$stage/usr/share/doc/neko-pix/${entry##*/}"
done
cat > "$stage/DEBIAN/control" <<EOF
Package: neko-pix
Version: $version
Architecture: $arch
Section: graphics
Priority: optional
Maintainer: NekoPix contributors
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Depends: $depends
Recommends: evince
Description: Screenshot and floating reference tool for X11 desktops
 Capture a region, annotate it, pin an image or extract Chinese and English
 text locally with Tesseract. Requires an Xorg session and a compatible Vulkan or OpenGL driver.
EOF
if [[ $arch == amd64 ]]; then
    printf 'Suggests: mesa-vulkan-drivers\n' >> "$stage/DEBIAN/control"
else
    printf 'Suggests: ffmpeg\n' >> "$stage/DEBIAN/control"
fi

name="neko-pix_${version}_${arch}.deb"
dpkg-deb --root-owner-group -Zxz --build "$stage" "$work/$name" >&2
mv -T -- "$work/$name" "$output/$name"
printf '%s\n' "$output/$name"
