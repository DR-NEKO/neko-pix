#!/usr/bin/env bash
# User-mode QEMU runs the actual arm64 UI in the private test display.
# All writable paths remain in the isolated test HOME. Use Mesa software
# rendering, never the host GPU libraries or Jetson's hardware interfaces.
set -euo pipefail
: "${ARM_ROOTFS:?Set ARM_ROOTFS to a local Ubuntu arm64 rootfs}"
root=$(realpath "$ARM_ROOTFS")
image="${ARM_APP:-target/arm/aarch64-unknown-linux-gnu/release/neko-pix}"
lib="$root/usr/lib/aarch64-linux-gnu"
ulimit -c 0
exec qemu-aarch64-static -L "$root" \
  -E "LD_LIBRARY_PATH=$lib:$root/lib/aarch64-linux-gnu" \
  -E "LIBGL_DRIVERS_PATH=$lib/dri" \
  -E "__EGL_VENDOR_LIBRARY_FILENAMES=$root/usr/share/glvnd/egl_vendor.d/50_mesa.json" \
  -E "LIBGL_ALWAYS_SOFTWARE=1" \
  -E "VK_ICD_FILENAMES=/dev/null" \
  -E "LP_NUM_THREADS=3" \
  -E "XKB_CONFIG_ROOT=$root/usr/share/X11/xkb" \
  -E "XDG_DATA_DIRS=$root/usr/share:/usr/share" \
  "$image" "$@"
