# Compare a WM-managed dialog to the same dialog behind a full-screen
# shaped helper. Use the real WM frame as the reference, not a fixed size.
window_id '^NekoPix$' >/dev/null
sleep .85
press Escape .55
if [[ $suite == gnome-candidate-files ]]; then
    mkdir -p "$HOME/NekoSample"
    GIO_USE_VFS=local nautilus --new-window "$HOME/NekoSample" >"$results/sample.log" 2>&1 &
elif [[ $suite == gnome* ]]; then
    /usr/bin/python3 - >"$results/sample.log" 2>&1 <<'PY' &
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk
window = Gtk.Window(title="NekoSample")
window.set_default_size(328, 174)
window.add(Gtk.Label(label="Small application window"))
window.show_all()
Gtk.main()
PY
else
    xmessage -name NekoSample -title NekoSample -geometry 320x193+442+267 -buttons OK "small managed X11 window" >"$results/sample.log" 2>&1 &
fi
sample_pid=$!
client=$(window_id 'NekoSample')
if [[ $suite == gnome-candidate-files ]];then
    sleep 1
    xdotool windowsize "$client" 760 430 sleep .65
fi
xdotool windowactivate "$client" sleep .5
frame=$client
root=$(xwininfo -root |awk '/Window id:/{print $4}')
while true; do
    parent=$(xwininfo -id "$frame" -tree |awk '/Parent window id:/{print $4}')
    [[ $parent != "$root" ]] || break
    frame=$parent
done
read -r x y w h < <(xwininfo -id "$frame"|awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{y=$4} /Width:/{w=$2} /Height:/{print x,y,w,$2}')
margins=$(xprop -id "$frame" _GTK_FRAME_EXTENTS)
if [[ $margins == *" = "* ]];then
    IFS=, read -r left right top bottom <<<"${margins#* = }"
    x=$((x+left)); y=$((y+top))
    w=$((w-left-right)); h=$((h-top-bottom))
fi
echo "dialog client $client frame $frame at $x,$y ${w}x$h"
mx=$((x+w/2))
my=$((y+h/2))
xdotool mousemove "$mx" "$my"
snapshot baseline
convert "$results/baseline.png" -crop "${w}x${h}+$x+$y" +repage "$results/expected.png"
errors=0
try_capture(){
    local mode=$1
    xdotool mousemove "$mx" "$my"
    if [[ $mode == *move ]];then xdotool mousemove 75 695;fi
    if [[ $mode == quick-move ]];then xdotool key ctrl+1
    else press ctrl+1 .18;fi
    window_id '^截图 · NekoPix$' >/dev/null
    if [[ $mode == *move ]];then
        xdotool mousemove "$mx" "$my" sleep .25
    fi
    snapshot "$mode"
    printf reset | xclip -selection clipboard -i >"$results/marker.log" 2>&1
    copy_png "$mode-copy"
    if [[ $(image_size "$results/$mode-copy.png") != "${w}x$h" ]] ||
        ! compare -metric AE "$results/expected.png" "$results/$mode-copy.png" null: 2>"$results/$mode.diff"; then
        echo "Mismatch $mode: $(image_size "$results/$mode-copy.png")"
        errors=$((errors+1))
    else
        echo "OK  $mode: matched every pixel of the managed dialog"
    fi
    sleep .4
}
try_capture start
try_capture move
xdotool windowmap "$(awk '$1=="Helper"{print $2}' "$results/fixture.log")"
sleep .3
xwininfo -root -tree >"$results/tree.log"
xprop -root _NET_CLIENT_LIST_STACKING >"$results/clients.log"
try_capture helper-start
try_capture helper-move
try_capture quick-move
kill "$sample_pid" || true
(( errors == 0 ))
