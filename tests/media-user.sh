#!/usr/bin/env bash
# Explicit opt-in test: downloads from the configured Ubuntu apt source.
# The user's PATH, application tree and original programs stay untouched.
set -euo pipefail
cd "$(dirname "$0")/.."
bin=$(realpath "${1:-target/release/neko-pix}")
mkdir -p build
base=$(mktemp -d "$PWD/build/media-user.XXXXXX")
echo "Test artifacts under $base"
export HOME="$base/home" XDG_DATA_HOME="$base/home/.local/share"
export PULSE_SERVER="unix:$base/no-sound"
mkdir -p "$HOME/.local/bin"
printf 'untouched' >"$HOME/.local/bin/ffmpeg"
if scripts/ubuntu-ffmpeg.sh --user >"$base/conflict.log" 2>&1;then exit 1;fi
grep -qx untouched "$HOME/.local/bin/ffmpeg"
mv "$HOME/.local/bin/ffmpeg" "$base/sentinel"
scripts/ubuntu-ffmpeg.sh --user >"$base/install.log" 2>&1
# The desktop launcher may have inherited a PATH before ~/.local/bin existed.
"$bin" media check |tee "$base/media.log"
grep -q '用户目录 FFmpeg' "$base/media.log"
grep -q 'v4l2  支持' "$base/media.log"
grep -q 'pulse  支持' "$base/media.log"
export PATH="$HOME/.local/bin:$PATH"
for name in ffmpeg ffprobe ffplay;do
    test "$(command -v "$name")" = "$HOME/.local/bin/$name"
    "$name" -v error -version >"$base/$name.txt"
done
ffmpeg -v error -nostdin -f lavfi -i testsrc2=s=320x180:r=15 -frames:v 15 -c:v libx264 -threads 2 "$base/example.mp4"
ffprobe -v error -show_entries stream=codec_name,width,height,nb_frames -of compact "$base/example.mp4" |grep 'h264.*width=320|height=180|nb_frames=15'
echo 'OK  non-destructive user install, CLI and desktop media tools'
