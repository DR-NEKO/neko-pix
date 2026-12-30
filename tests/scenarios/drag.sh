home=$(window_id '^NekoPix$')
sleep 1
press Escape .6
option(){
    "$app" settings
    prefs=$(window_id '^偏好设置 · NekoPix$')
    sleep 1
    xdotool mousemove --window "$prefs" 687 412 sleep .2 click 1 sleep .45
    import -window "$prefs" "$results/$1.png"
    press ctrl+s .7
}
expect_no_editor(){
    if xwininfo -root -tree|grep -F '"截图 · NekoPix"' >/dev/null;then echo 'Unexpected capture';exit 1;fi
}
# Simulate an unrelated application already owning exactly the same grab.
python3 -u - >"$results/conflict.log" <<'PY' &
import ctypes as c,time
X=c.CDLL('libX11.so.6')
X.XOpenDisplay.restype=c.c_void_p
d=c.c_void_p(X.XOpenDisplay(None))
X.XDefaultRootWindow.restype=c.c_ulong
X.XGrabButton(d,3,5,c.c_ulong(X.XDefaultRootWindow(d)),0,12,1,1,0,0)
X.XSync(d,0)
print('locked')
time.sleep(30)
PY
guard=$!
sleep .5
grep -q locked "$results/conflict.log"
option enabled
import -window "$prefs" "$results/conflict.png"
kill "$guard"
sleep .4
press ctrl+s .7
grep -q '"drag_to_capture": true' "$XDG_CONFIG_HOME/neko-pix/options.json"
echo 'OK  conflicting exact grab rejected, retry applies without restarting'
xdotool mousemove 336 192 keydown ctrl keydown shift click 3 keyup shift keyup ctrl sleep .45
expect_no_editor
xdotool mousemove 800 450 mousedown 3 mousemove 302 315 mouseup 3 sleep .6
expect_no_editor
import -window root "$results/desktop.png"
xdotool key Caps_Lock keydown ctrl keydown shift mousemove 962 375 mousedown 3 sleep .2 mousemove 729 287 sleep .2 mousemove 270 85 sleep .35
import -window root "$results/outline.png"
xdotool mouseup 3 keyup shift keyup ctrl key Caps_Lock sleep .8
window_id '^截图 · NekoPix$' >/dev/null
snapshot selection
copy_png dragged
[[ $(image_size "$results/dragged.png") == 692x290 ]]
convert "$results/desktop.png" -crop 692x290+270+85 +repage "$results/ref.png"
compare -metric AE "$results/ref.png" "$results/dragged.png" null: 2>"$results/diff"
echo 'OK  unmodified right drag and short clicks ignored, reverse drag exact under CapsLock'
option disabled
grep -q '"drag_to_capture": false' "$XDG_CONFIG_HOME/neko-pix/options.json"
xdotool keydown ctrl keydown shift mousemove 962 375 mousedown 3 sleep .2 mousemove 270 85 mouseup 3 keyup shift keyup ctrl sleep .6
expect_no_editor
press ctrl+1 .65
window_id '^截图 · NekoPix$' >/dev/null
press Escape
echo 'OK  disabling the gesture releases its grab and leaves the normal hotkey working'
