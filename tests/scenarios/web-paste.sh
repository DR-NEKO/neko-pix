# Real WebKit default paste, observed through layout and actual screen pixels.
window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .6
shot 248,174,648,144
press a
drag 550 227 440 277
copy_png source
[[ $(image_size "$results/source.png") == 648x144 ]]
convert "$results/source.png" -format '%[fx:p{300,54}.r>.9&&p{300,54}.g<.5]' info: |grep -qx 1

export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS" GSETTINGS_BACKEND=memory
export GIO_USE_VFS=local GDK_SCALE=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1
args=()
if [[ -n ${WEBKIT_LOCAL_DIR:-} ]];then
    # The unpacked Ubuntu SDK hardcodes the path of WebKit's child processes.
    # Bind its binaries in a private, offline namespace, leaving the OS intact.
    host_lib=/usr/lib/x86_64-linux-gnu
    mkdir -p "$results/host" "$results/view" "$results/tmp"
    export TMPDIR="$results/tmp"
    python3 - "$results" "$host_lib" <<'PY'
from pathlib import Path
import sys
here, host = map(Path, sys.argv[1:])
for lib in host.iterdir():
    if lib.name != "webkit2gtk-4.0":
        (here / "view" / lib.name).symlink_to(here / "host" / lib.name)
PY
    ln -s "$WEBKIT_LOCAL_DIR" "$results/view/webkit2gtk-4.0"
    # WSL can expose only the abstract X11 socket. In this case the fixture
    # must share its network namespace with Xvfb. The page's strict CSP
    # still forbids all network resources and no browser URL is opened.
    net=()
    if [[ -S /tmp/.X11-unix/X${DISPLAY#:} ]];then net=(--unshare-net);fi
    args=(bwrap "${net[@]}" --ro-bind / / --dev /dev --proc /proc --bind "$results" "$results"
        --ro-bind "$host_lib" "$results/host" --ro-bind "$results/view" "$host_lib")
fi
"${args[@]}" python3 tests/web-paste.py >"$results/web.log" 2>&1 &
client=$!
web_wait(){
    for _ in {1..140};do
        if [[ -e "$results/$1" ]];then return;fi
        kill -0 "$client" 2>/dev/null || break
        sleep .1
    done
    cat "$results/web.log"
    return 1
}
web_wait web-ready
target=$(window_id '^WebKit image paste$')
timeout 5 xdotool windowactivate --sync "$target" sleep .35 mousemove --window "$target" 125 213 click 1 sleep .25
press ctrl+v .55
web_wait web-image
read -r x y w h <"$results/web-image"
[[ "$w" == 648 && "$h" == 144 ]]
grep -q '"trusted": true' "$results/web.log"
xdotool mousemove 32 46
snapshot web
import -window "$target" "$results/web-window.png"
convert "$results/web-window.png" -crop "${w}x${h}+$x+$y" +repage "$results/web-pasted.png"
# WebKit displays the clipboard's RGBA pixels on the white editing surface.
convert "$results/source.png" -background white -alpha remove -alpha off -depth 8 "$results/on-white.png"
compare -metric AE "$results/on-white.png" "$results/web-pasted.png" null: 2>"$results/ae"
cat "$results/web.log"
echo "OK  ordinary Ctrl+V in WebKitGTK, rendered ${w}x${h} image, pixel differences $(cat "$results/ae")"
press alt+F4
wait "$client"
