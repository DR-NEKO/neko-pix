#!/usr/bin/env bash
# Run each scenario in a fresh HOME, X11 display, session bus and clipboard.
set -euo pipefail
cd "$(dirname "$0")/.."
binary=${1:-target/release/neko-pix}
if (($#));then shift;fi
if (($#==0)); then set -- smoke home-quick editor precision auto-lens pick-color editor-fast candidate-edge candidate-window handles size-tag hover-quick styles styles-small pin-key key-conflict keys-local tool-icons save save-options countdown pins pin-menu pin-compact pin-compact-custom pin-reorder order drag-tools pin-flow pin-mouse pin-repeat pin-switch pin-smooth pin-confidence pin-zoom auto-ocr auto-ocr-guard clipboard-formats clipboard-out library privacy cards watermark prefs tray small hidpi retina codes ocr inline scroll scrollx scroll-preview guard redact studio media full movie recover private-movie cancel-export cutout windows frame frame-adjust routes collage collage-edit collage-small formula motion motion-demo launcher launcher-drop workflow workflow-retry workflow-settings live hints drag paste desktop print-fallback;fi
failed=()
for name in "$@";do
    echo "=== $name ==="
    case "$name" in
        styles-small) X11_SIZE=640x480 tests/smoke-x11.sh "$binary" styles-small || failed+=("$name");;
        collage-small) X11_SIZE=800x600 tests/smoke-x11.sh "$binary" collage-small || failed+=("$name");;
        small) X11_SIZE=800x600 tests/smoke-x11.sh "$binary" geometry || failed+=("$name");;
        hidpi) X11_SIZE=1920x1080 GPUI_X11_SCALE_FACTOR=1.5 tests/smoke-x11.sh "$binary" geometry || failed+=("$name");;
        retina) X11_SIZE=2560x1440 GPUI_X11_SCALE_FACTOR=2 tests/smoke-x11.sh "$binary" geometry || failed+=("$name");;
        *) tests/smoke-x11.sh "$binary" "$name" || failed+=("$name");;
    esac
done
if ((${#failed[@]})); then echo "FAILED ${failed[*]}" >&2; exit 1;fi
echo 'X11 tests passed.'
