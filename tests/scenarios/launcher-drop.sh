home=$(window_id '^NekoPix$')
sleep 1.1
press Escape .35
"$app" bar show
bar=$(window_id '^悬浮条 · NekoPix$')
sleep .9
img="$results/drop 测试.png"
cp packaging/neko-pix.png "$img"
python3 tests/widgets.py gtk "$img" >"$results/source.log" 2>&1 &
widget=$!
id=$(window_id '^Widget-gtk$')
sleep .8
xdotool windowmove "$id" 24 111 sleep .45
xdotool mousemove 124 239 mousedown 1 sleep .25 mousemove 154 239 sleep .32 mousemove 363 276 sleep .2 \
    mousemove 477 366 sleep .2 mousemove 906 683 sleep .2 mousemove --window "$bar" 134 20 sleep .42 \
    mousemove --window "$bar" 127 22 sleep .43 mouseup 1 sleep 1
snapshot dropped
pin=$(window_id '^贴图 · NekoPix$')
kill "$widget" || true
xdotool windowactivate --sync "$pin"
copy_png png
[[ $(image_size "$results/png.png") == 128x128 ]]
echo 'OK  native Gtk drag onto the launcher pins a PNG with spaces and CJK characters in the path'
read -r x y < <(xdotool getwindowgeometry --shell "$pin"|awk -F= '/^X=/{x=$2} /^Y=/{print x,$2}')
xdotool mousemove --window "$pin" 76 69 mousedown 1 sleep .2 mousemove 943 469 sleep .5 mouseup 1 sleep .4
read -r x2 y2 < <(xdotool getwindowgeometry --shell "$pin"|awk -F= '/^X=/{x=$2} /^Y=/{print x,$2}')
echo "Pin moved from $x $y to $x2 $y2"
(( x2>=865 && x2<=870 && y2>=397 && y2<=402 ))
press Escape .55
"$app" bar settings
settings=$(window_id '^偏好设置 · NekoPix$')
sleep .85
xdotool mousemove --window "$settings" 485 382 sleep .2 click 1 sleep .4
import -window "$settings" "$results/custom.png"
press ctrl+s .65
import -window "$bar" "$results/last.png"
# Click a reassigned action to reopen the last selection.
"$app" capture --rect 265,409,926,322
window_id '^截图 · NekoPix$' >/dev/null
sleep .65
press ctrl+c .75
xdotool mousemove --window "$bar" 58 22 click 1 sleep .7
window_id '^截图 · NekoPix$' >/dev/null
snapshot repeat
press l 1.3
strip=$(window_id '^采集 · NekoPix$')
xwininfo -id "$bar"|grep -q 'Map State: IsUnMapped'
snapshot scroll
xdotool mousemove --window "$strip" 490 28 click 1 sleep .4
if xwininfo -id "$strip" >/dev/null 2>&1;then xdotool click 1;fi
sleep .7
xwininfo -id "$bar"|grep -q 'Map State: IsViewable'
echo 'OK  quick move of a pin beyond its bounds, custom action, previous area and scroll hiding'
