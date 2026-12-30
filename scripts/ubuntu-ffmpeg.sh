#!/usr/bin/env bash
# Install an application-local or user-wide media toolchain from the configured, signed
# Ubuntu repositories. Never modify apt sources, /usr, or Nvidia's FFmpeg.
set -euo pipefail
export LC_ALL=C
umask 077
base=${XDG_DATA_HOME:-"$HOME/.local/share"}/neko-pix/media
user=false
if (( $# )); then
    [[ $# == 1 && $1 == --user ]] || { echo "用法  $0 [--user]" >&2; exit 2; }
    user=true
    base=$HOME/.local/opt/ffmpeg-ubuntu
    bin=$HOME/.local/bin
    for name in ffmpeg ffprobe ffplay;do
        file=$bin/$name
        if [[ -e $file || -L $file ]] && [[ $(readlink -- "$file" || true) != "$base/current/bin/$name" ]];then
            echo "保留已有文件 $file，未修改用户环境" >&2
            exit 1
        fi
    done
fi
arch=$(dpkg --print-architecture)
case "$arch" in
    amd64) lib=x86_64-linux-gnu;;
    arm64) lib=aarch64-linux-gnu;;
    *) echo "仅支持 amd64 与 arm64" >&2; exit 1;;
esac
[[ "$base" = /* ]] || { echo "需要绝对数据路径" >&2; exit 1; }
version=$(apt-cache madison ffmpeg |awk -F'|' '$2 ~ /ubuntu/ && $2 !~ /nvidia/ && !found {gsub(/ /,"",$2);print $2;found=1}')
[[ -n "$version" ]] || { echo "Ubuntu 软件索引缺少 ffmpeg，请检查 universe 仓库" >&2; exit 1; }
mkdir -p "$base"
cd "$base"
work=$(mktemp -d "$base/.download.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
# Dependency resolution is a simulation. apt-get download only fetches the
# archives we name, dpkg-deb -x never runs maintainer scripts.
apt-get -s --no-install-recommends install "ffmpeg=$version" >plan
mapfile -t libs < <(awk '/^Inst lib(av(codec|device|filter|format|util)|sw(resample|scale)|postproc)[0-9]+(:[a-z0-9]+)? /{print $2}' plan)
packages=("ffmpeg=$version")
for pkg in "${libs[@]}"; do packages+=("$pkg=$version"); done
apt-get -o Acquire::Retries=1 -o Acquire::https::Timeout=15 -o Acquire::http::Timeout=15 download "${packages[@]}"
for pkg in ./*.deb; do dpkg-deb --extract "$pkg" root; done
export LD_LIBRARY_PATH="$work/root/usr/lib/$lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
"$work/root/usr/bin/ffmpeg" -hide_banner -devices >devices 2>&1
"$work/root/usr/bin/ffmpeg" -hide_banner -encoders >encoders 2>&1
"$work/root/usr/bin/ffprobe" -v error -version >/dev/null
grep -qw x11grab devices && grep -qw pulse devices || { echo "缺少录屏或声音输入" >&2; exit 1; }
for codec in libx264 gif libwebp aac; do grep -qw "$codec" encoders || { echo "缺少 $codec" >&2; exit 1; };done
if $user;then
    "$work/root/usr/bin/ffplay" -v error -version >/dev/null
    mkdir -p root/bin "$bin"
    for name in ffmpeg ffprobe ffplay;do
        # The wrapper itself is stable across shell launches. Scope dynamic
        # library search to this command, not unrelated desktop programs.
        cat >"root/bin/$name" <<'WRAPPER'
#!/bin/bash
set -eu
exe=$(readlink -f -- "$0")
prefix=$(dirname -- "$(dirname -- "$exe")")/usr
case $(uname -m) in
    aarch64) lib=aarch64-linux-gnu;;
    x86_64) lib=x86_64-linux-gnu;;
    *) exit 1;;
esac
export LD_LIBRARY_PATH="$prefix/lib/$lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$prefix/bin/${exe##*/}" "$@"
WRAPPER
        chmod 755 "root/bin/$name"
        "$work/root/bin/$name" -v error -version >/dev/null
    done
fi
# Swap only after both executables have passed their runtime checks. Older
# versions can be in use by an export, so keep those until explicit removal.
dir="ffmpeg-${version//:/-}-$arch-${work##*.}"
mv root "$base/$dir"
ln -s "$dir" current
mv -Tf current "$base/current"
if $user;then
    for name in ffmpeg ffprobe ffplay;do
        if [[ $(readlink -- "$bin/$name" || true) != "$base/current/bin/$name" ]];then
            ln -sT -- "$base/current/bin/$name" "$bin/$name"
        fi
    done
    echo "已为当前用户准备 Ubuntu FFmpeg $version · $arch · $bin"
    case ":$PATH:" in
        *":$bin:"*) ;;
        *) echo '当前终端未包含用户命令目录，可运行 export PATH="$HOME/.local/bin:$PATH" 后使用';;
    esac
else
    echo "NekoPix 已启用 Ubuntu FFmpeg $version · $arch"
fi
