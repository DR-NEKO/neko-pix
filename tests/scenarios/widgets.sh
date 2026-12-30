home=$(window_id '^NekoPix$')
sleep .98
img="$results/test drop.png"
cp packaging/neko-pix.png "$img"
for kind in gtk qt ${NEKO_WEB_WIDGET:-};do
    args=()
    if [[ $kind == web && -n ${WEBKIT_LOCAL_DIR:-} ]];then
        # WebKitGTK hard-codes its process directory. Expose the SDK only
        # inside the browser fixture's read-only mount namespace.
        host_lib=/usr/lib/x86_64-linux-gnu
        mkdir -p "$results/host" "$results/view"
        python3 - "$results" "$host_lib" <<'PY'
from pathlib import Path
import sys
here, host = map(Path,sys.argv[1:])
for lib in host.iterdir():
    if lib.name != "webkit2gtk-4.0":
        (here/"view"/lib.name).symlink_to(here/"host"/lib.name)
PY
        ln -s "$WEBKIT_LOCAL_DIR" "$results/view/webkit2gtk-4.0"
        args=(bwrap --ro-bind / / --dev /dev --proc /proc --bind "$results" "$results"
            --ro-bind "$host_lib" "$results/host" --ro-bind "$results/view" "$host_lib")
    fi
    "${args[@]}" python3 tests/widgets.py "$kind" "$img" >"$results/$kind.log" 2>&1 &
    widget=$!
    id=$(window_id "^Widget-$kind$")
    sleep .7
    xdotool windowmove "$id" 24 111 sleep .25
    kill -0 "$widget"
    if [[ $kind == gtk ]];then
        xdotool windowmove "$home" 520 110 sleep .35
        xdotool mousemove 124 239 mousedown 1 sleep .22 mousemove 154 239 sleep .3 mousemove 363 276 sleep .2 mousemove 491 269 sleep .3 mousemove 579 348 sleep .4 mouseup 1 sleep .7
        snapshot dropped
        pin=$(window_id '^贴图 · NekoPix$')
        xdotool windowactivate --sync "$pin"
        copy_png dragged
        [[ $(image_size "$results/dragged.png") == 128x128 ]]
        press Escape
    fi
    xdotool mousemove 120 239
    "$app" capture
    window_id '^截图 · NekoPix$' >/dev/null
    sleep .62
    xdotool mousemove 129 242 sleep .28
    snapshot "$kind-window"
    press Tab
    snapshot "$kind-control"
    click 128 241
    copy_png "$kind-target"
    echo "$kind button $(image_size "$results/$kind-target.png")"
    [[ $(image_size "$results/$kind-target.png") == 220x68 ]]
    if [[ $kind != web ]]; then
        [[ $(timeout 8 python3 tests/widgets.py "$kind" --paste) == 220x68 ]]
        echo "OK  $kind received the image via its native clipboard API"
    fi
    kill "$widget" || true
    wait "$widget" || true
done
echo 'OK  external file drop, automatic control detection and output dimensions'
