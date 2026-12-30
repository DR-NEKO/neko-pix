# Releasing a dragged window keeps the pointer at the same local position,
# so an immediate click can be mislabeled as a double click by the backend.
window_id '^NekoPix$' >/dev/null
sleep 1
press Escape .55
shot 260,145,480,260
press 2 .8
pin=$(window_id '^贴图 · NekoPix$')
origin(){
    xwininfo -id "$pin" |awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{print x,$4}'
}
read -r x y < <(origin)
# The outer strip belongs to the window even on text-heavy screenshots.
xdotool mousemove --window "$pin" "$((pin_margin+3))" "$((pin_margin+130))" sleep .15 mousedown 1 sleep .04 \
    mousemove_relative -- 84 47 sleep .09 mouseup 1 sleep .03 click 1 sleep .35
read -r nx ny < <(origin)
(( nx == x+84 && ny == y+47 ))
echo 'OK  click immediately after moving a pin does not close it'
# Another drag can start from the second press of a double-click sequence.
sleep .6
xdotool mousemove --window "$pin" "$((pin_margin+3))" "$((pin_margin+130))" click 1 mousedown 1 sleep .04 \
    mousemove_relative -- 62 32 mouseup 1 sleep .5
read -r x y < <(origin)
(( x == nx+62 && y == ny+32 ))
echo 'OK  rapid second press can start a drag; release commits the full motion'
# Lock the pin mid-drag. Later motion must not keep pulling the window.
xdotool mousemove --window "$pin" "$((pin_margin+3))" "$((pin_margin+130))" mousedown 1 sleep .12 key l sleep .2 \
    mousemove_relative -- 48 30 mouseup 1 sleep .35
[[ $(origin) == "$x $y" ]]
xdotool mousemove --window "$pin" "$((pin_margin+3))" "$((pin_margin+130))" click --repeat 2 --delay 90 1 sleep .35
[[ $(origin) == "$x $y" ]]
echo 'OK  locking mid-drag cancels motion and blocks double-click close'
press l .6
xdotool mousemove --window "$pin" "$((pin_margin+3))" "$((pin_margin+130))" click --repeat 2 --delay 90 1 sleep .4
if xwininfo -id "$pin" >/dev/null 2>&1;then echo 'Double click did not close the pin';exit 1;fi
echo 'OK  unlocked stationary double click still closes the pin'
