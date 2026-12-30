home=$(window_id '^NekoPix$')
field=$(window_id '^Fieldnote')
sleep 1
snapshot home
xprop -root _NET_WORKAREA _NET_ACTIVE_WINDOW
xwininfo -id "$field" |grep -E 'Absolute|Width|Height'
read -r left top < <(xwininfo -id "$field" |awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x,$4}')
echo "Test surface at $left, $top"
xdotool key ctrl+1
select_area 254 "$((top+85))" 1210 "$((top+468))"
press a
drag 546 "$((158+top))" 398 "$((248+top))"
snapshot selected
press 2 .9
pin=$(window_id '^贴图 · NekoPix$')
xprop -id "$pin" _NET_WM_STATE |grep -q _NET_WM_STATE_ABOVE
xdotool mousemove 60 60
snapshot pinned
copy_png arrow
[[ $(image_size "$results/arrow.png") == 956x383 ]]
convert "$results/arrow.png" -format '%[fx:p{218,119}.r>.9&&p{218,119}.g<.5]' info: |grep -qx 1
timeout 5 xdotool windowactivate --sync "$field" sleep .6
xprop -root _NET_ACTIVE_WINDOW
snapshot above
read -r pin_x pin_y < <(xwininfo -id "$pin" |awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x,$4}')
convert "$results/above.png" -format "%[fx:p{$((pin_x+218)),$((pin_y+119))}.r>.9&&p{$((pin_x+218)),$((pin_y+119))}.g<.5]" info: |grep -qx 1
xdotool mousemove "$((pin_x+500))" "$((pin_y+192))" sleep .3
under_pointer(){ xdotool getmouselocation --shell |sed -n 's/^WINDOW=//p'; }
before=$(under_pointer)
timeout 6 xdotool windowactivate --sync "$pin" sleep .4 key alt+p sleep .35
snapshot through
[[ $(under_pointer) != "$before" ]]
"$app" release
sleep .4
[[ $(under_pointer) == "$before" ]]
timeout 6 xdotool windowactivate --sync "$pin" sleep .4 key Escape sleep .8
shot "270,$((87+top)),400,83"
press ctrl+shift+x
wait_text text "Edge Station 2048"
tr -d ' ' < "$results/text.txt"|grep -q 设备性能概览
echo 'OK  GNOME Shell actual X11 session, capture, draw, pin, above, copy and quick OCR'
# Keep the bar above this crop if the shell panel consumes vertical space.
shot "265,$((409+top)),926,322"
press l 1.1
bar=$(window_id '^采集 · NekoPix$')
xdotool mousemove --window "$bar" 261 28 sleep .12 click 1 sleep .3 mousemove 657 557 sleep 2.1
snapshot scroll
xdotool mousemove 38 44 sleep .5
import -window "$bar" "$results/bar.png"
xdotool mousemove --window "$bar" 451 28 click 1 sleep .85
pin=$(window_id '^贴图 · NekoPix$')
press ctrl+shift+s
wait_for_file png
result=$(image_size "$folder"/*.png)
echo "GNOME auto scroll result $result"
[[ $result = 926x* ]]
(( ${result#*x} > 322 ))
echo 'OK  GNOME auto scroll advanced and stopped'
