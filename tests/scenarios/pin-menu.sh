# Exercise the displayed pixels and focus of the pin popup. A successful
# window lookup alone can miss a popup that disappears on button release.
window_id '^NekoPix$' >/dev/null
sleep .95
press Escape .6
field=$(window_id '^Fieldnote')
# Openbox treats an undecorated, exactly screen-sized fixture as a
# fullscreen client and raises it above even an always-on-top pin.
xdotool windowsize "$field" 1170 720 mousemove 64 64 sleep .35
shot 260,145,480,260
press 2 .8
pin=$(window_id '^贴图 · NekoPix$')
capture_pin(){
    sleep .35
    import -window "$pin" "$results/$1.png"
}
capture_pin idle
copy_png reference
edge_error=0
for crop in 480x1+0+0 480x1+0+259 1x260+0+0 1x260+479+0; do
    for img in idle reference; do
        convert "$results/$img.png" -alpha off -crop "$crop" +repage "$results/$img-edge.png"
    done
    if ! compare -metric AE "$results/idle-edge.png" "$results/reference-edge.png" null: 2>"$results/$crop.diff";then
        echo "Unexpected pixels along $crop: $(cat "$results/$crop.diff")"
        edge_error=1
    fi
done
menu_id(){
    xwininfo -root -tree |awk -F'"' '$2=="贴图操作 · NekoPix" {print $1}'|awk '{print $1}'
}
check_menu(){
    sleep .4
    menu=$(menu_id)
    [[ -n $menu ]]
    xwininfo -id "$menu" |grep -q 'Map State: IsViewable'
    [[ $(xdotool getwindowfocus -f) == "$((menu))" ]]
    echo "OK  menu open and focused $1"
}
right_click(){
    xdotool mousemove --window "$pin" 132 152 sleep .08 mousedown 3 sleep "$1" mouseup 3
}
right_click .09
check_menu active
snapshot menu
# An unrelated X11 popup or input method can cause NotifyGrab/NotifyUngrab
# without changing the actual input focus. Keep the menu alive throughout.
python3 - <<'PY'
import ctypes as c, time
x = c.CDLL("libX11.so.6")
x.XOpenDisplay.restype = c.c_void_p
d = c.c_void_p(x.XOpenDisplay(None))
assert d
x.XDefaultRootWindow.restype = c.c_ulong
root = c.c_ulong(x.XDefaultRootWindow(d))
assert x.XGrabKeyboard(d, root, 0, 1, 1, 0) == 0
time.sleep(.18)
x.XUngrabKeyboard(d, 0)
x.XSync(d, 0)
x.XCloseDisplay(d)
PY
check_menu after-grab
press Escape .4
[[ -z $(menu_id) ]]
[[ $(xdotool getwindowfocus -f) == "$((pin))" ]]
timeout 5 xdotool windowactivate --sync "$field" sleep .4
right_click .35
check_menu inactive
xdotool mousemove --window "$menu" 90 85 sleep .3
check_menu hover
xdotool mousemove 62 85 click 1 sleep .4
[[ -z $(menu_id) ]]
echo 'OK  outside click dismisses menu'
for i in {1..3};do
    right_click .05
    check_menu "repeat $i"
    press Escape .22
    [[ -z $(menu_id) ]]
    [[ $(xdotool getwindowfocus -f) == "$((pin))" ]]
done
right_click .08
check_menu copy
printf replacement | xclip -selection clipboard -i >"$results/reset.log" 2>&1
scale=${GPUI_X11_SCALE_FACTOR:-1}
read -r mx my < <(awk -v scale="$scale" 'BEGIN{ print int(300*scale),int(126*scale) }')
xdotool mousemove --window "$menu" "$mx" "$my" sleep .15 click 1 sleep .45
[[ -z $(menu_id) ]]
timeout 4 xclip -selection clipboard -t image/png -o >"$results/from-menu.png"
compare -metric AE "$results/reference.png" "$results/from-menu.png" null: 2>"$results/copied.diff"
echo 'OK  menu command copied exactly the right image'
[[ $edge_error = 0 ]]
compare -metric AE -alpha off "$results/idle.png" "$results/reference.png" null: 2>"$results/pin.diff"
echo 'OK  all four pin edges and interior match source pixels'
