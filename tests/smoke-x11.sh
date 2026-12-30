#!/usr/bin/env bash
# Start a private desktop, without using the developer's display or clipboard.
set -euo pipefail
cd "$(dirname "$0")/.."
suite=${2:-smoke}
[[ $suite =~ ^[[:alnum:]_-]+$ && -f tests/scenarios/$suite.sh ]] || exit 2
export suite
app=$(realpath "${1:-target/release/neko-pix}")
[[ -x $app ]] || { echo "Build the application first" >&2; exit 1; }
mkdir -p build
export results=$(mktemp -d "$PWD/build/x11.XXXXXX")
export HOME="$results/home" XDG_RUNTIME_DIR="$results/run"
export XDG_CONFIG_HOME="$HOME/.config" XDG_DATA_HOME="$HOME/.local/share" XDG_CACHE_HOME="$HOME/.cache"
mkdir -m700 -p "$HOME/Pictures" "$XDG_RUNTIME_DIR" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
export XDG_SESSION_TYPE=x11 LP_NUM_THREADS=3 VK_ICD_FILENAMES=/dev/null
unset WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS
export PULSE_SERVER="unix:$results/disabled"
echo "Test artifacts under $results"
host=(xvfb-run -a --server-args="-screen 0 ${X11_SIZE:-1280x800}x24 -nolisten tcp")
if [[ $suite == dual* ]];then host=(bash tests/dummy-xorg.sh);fi
exec "${host[@]}" dbus-run-session -- bash -eu -o pipefail -s -- "$app" <<'TEST'
app=$1
prefix=
if [[ $(basename "$app") == qemu-app.sh ]];then
    # A staged BSP may have a regular file under dev/null. Do not let
    # QEMU's path rewriting use or modify anything under the SDK's dev/.
    root=$(realpath "${ARM_ROOTFS:?}")
    prefix=$(mktemp -d /tmp/neko-pix-prefix.XXXXXXXX)
    for path in lib usr etc;do
        ln -s "$root/$path" "$prefix/$path"
    done
    export ARM_ROOTFS="$prefix"
fi
source tests/virtual-sound.sh
if [[ $suite == *print* ]];then
    export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS" CUPS_SERVER="$results/disabled"
    export GSETTINGS_BACKEND=memory GTK_PRINT_BACKENDS=file GIO_USE_VFS=local
    if [[ $suite == print-fallback ]];then
        mkdir -p "$results/empty-preview"
        ln -s /bin/false "$results/empty-preview/evince-previewer"
        export PATH="$results/empty-preview:$PATH"
    fi
    ulimit -c 0
fi
if [[ $suite == gnome* ]];then
    # No access to a real session, display manager, policy service or audio device.
    export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS" PULSE_SERVER="unix:$results/disabled"
    export GSETTINGS_BACKEND=memory XDG_CURRENT_DESKTOP=GNOME XDG_SESSION_DESKTOP=gnome
    ulimit -c 0
    gnome-shell --sm-disable --x11 --mode=user >"$results/wm.log" 2>&1 &
    shell_pid=$!
    for _ in {1..45};do
        kill -0 "$shell_pid" || { head -35 "$results/wm.log";exit 1; }
        if grep -q 'GNOME Shell started' "$results/wm.log"; then break;fi
        sleep .25
    done
    xprop -root _NET_SUPPORTING_WM_CHECK |grep -q 'window id'
    sleep 1
    xdotool key Escape sleep .8
else
    openbox --config-file "${OPENBOX_CONFIG:-/etc/xdg/openbox/rc.xml}" >"$results/wm.log" 2>&1 &
    sleep .4
fi
python3 tests/fixture.py >"$results/fixture.log" 2>&1 &
fixture=$!
sleep .6
kill -0 "$fixture"
if [[ $suite == sound* ]];then
    export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
    trap sound_cleanup EXIT
    sound_setup
    export PULSE_SINK=output
fi
if [[ $suite == ime* || $suite == gnome-ime* ]]; then source tests/ime-start.sh; fi
case "$suite" in
    gnomearm-pair|gnome-pair-upgrade)
        mkdir -p "$XDG_CONFIG_HOME/neko-pix"
        # 0.9.11 saved a separate initial format even when another group was active.
        echo '{"color_format":"Hex","color_pairs":[["Hex","Rgb"],["Hsl","Hsv"]],"active_color_pair":1}' >"$XDG_CONFIG_HOME/neko-pix/options.json"
        ;;
    gnome-pin-upgrade)
        mkdir -p "$XDG_CONFIG_HOME/neko-pix"
        echo '{"pin_menu_compact":false,"pin_shadow":false,"pin_shadow_size":12,"pin_shadow_opacity":45}' >"$XDG_CONFIG_HOME/neko-pix/options.json"
        ;;
    pin-menu|gnome-pin-menu|pin-flow|gnome-pin-flow)
        mkdir -p "$XDG_CONFIG_HOME/neko-pix"
        echo '{"pin_defaults_version":1,"pin_menu_compact":false,"pin_shadow":false}' >"$XDG_CONFIG_HOME/neko-pix/options.json"
        ;;
esac
# Image coordinates exclude the compositor shadow. Openbox has no compositor.
pin_margin=0
case "$suite" in
    gnome-pin-menu|gnome-pin-flow) ;;
    gnome*) pin_margin=$(awk -v scale="${GPUI_X11_SCALE_FACTOR:-1}" 'BEGIN{print int(16*scale+.5)}') ;;
esac
launch=()
if [[ $suite == background-latency ]];then launch=(background);fi
"$app" "${launch[@]}" >"$results/console.log" 2>&1 &
pid=$!
cleanup(){
    timeout 6 "$app" quit || true
    for _ in {1..50}; do if ! kill -0 "$pid" 2>/dev/null; then break; fi; sleep .2; done
    if kill -0 "$pid" 2>/dev/null; then kill "$pid" 2>/dev/null || true; fi
    wait "$pid" || true
    if declare -F ime_cleanup >/dev/null; then ime_cleanup; fi
    sound_cleanup
    if [[ ${prefix:-} == /tmp/neko-pix-prefix.* ]];then
        for name in usr lib etc;do
            [[ ! -L $prefix/$name ]] || unlink "$prefix/$name"
        done
        rmdir "$prefix"
    fi
}
trap cleanup EXIT
window_id(){
    for _ in {1..60}; do
        id=$(xwininfo -root -tree 2>/dev/null |awk -F'"' -v pattern="$1" '$2 ~ pattern {print $1}' |awk 'NR==1{print $1}' || true)
        if [[ -n $id ]]; then echo "$id"; return; fi
        sleep .15
    done
    xwininfo -root -tree |grep NekoPix >&2 || true
    echo "Cannot find $1" >&2
    exit 1
}
select_area(){
    window_id '^截图 · NekoPix$' >/dev/null
    sleep .5
    xdotool mousemove "$1" "$2" mousedown 1 sleep .12 mousemove "$3" "$4" sleep .15 mouseup 1 sleep .35
}
image_size(){ identify -ping -format '%wx%h' "$1"; }
copy_png(){
    xdotool key ctrl+c sleep .4
    for _ in {1..40};do
        if timeout 5 xclip -o -selection clipboard -t image/png >"$results/$1.png" 2>/dev/null &&
            [[ $(head -c 8 "$results/$1.png" | od -An -tx1 | tr -d ' \n') == 89504e470d0a1a0a ]];then return;fi
        sleep .15
    done
    echo "Timed out waiting for image/png" >&2
    return 1
}
on_error() {
    echo "Failed in $suite at $1" >&2
    import -window root "$results/failure.png" || true
    tail -12 "$results/console.log" | cut -c1-200 >&2
}
set -E
trap 'on_error $LINENO' ERR
snapshot(){
    sleep .32
    import -window root "$results/$1.png"
}
shot(){
    "$app" capture --rect "${1:-254,85,956,383}"
    window_id '^截图 · NekoPix$' >/dev/null
    sleep .65
}
drag(){
    xdotool mousemove "$1" "$2" mousedown 1 sleep .10 mousemove "$3" "$4" sleep .12 mouseup 1 sleep .26
}
press(){
    xdotool key "$1" sleep "${2:-.28}"
}
click(){
    xdotool mousemove "$1" "$2" sleep .12 click 1 sleep .25
}
wait_text(){
    for _ in {1..65};do
        if timeout 1 xclip -o -selection clipboard -t UTF8_STRING >"$results/$1.txt" 2>/dev/null &&
            grep -Fq "$2" "$results/$1.txt";then
            return 0
        fi
        sleep .2
    done
    echo "Timed out waiting for the expected clipboard text" >&2
    return 1
}
wait_for_file(){
    for i in {1..120}; do
        if compgen -G "$folder/*.$1" >/dev/null; then sleep .4; return; fi
        sleep .25
    done
    echo "No $1 file" >&2
    exit 1
}
folder="$HOME/Pictures/NekoPix"
source "tests/scenarios/$suite.sh"
kill -0 "$pid"
if grep -q 'panicked at' "$results/console.log"; then exit 1; fi
TEST
