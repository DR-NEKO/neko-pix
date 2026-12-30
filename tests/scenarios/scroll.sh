window_id '^NekoPix$' >/dev/null
sleep .6
shot 265,409,926,322
press l .9
bar=$(window_id '^采集 · NekoPix$')
import -window "$bar" "$results/manual.png"
xdotool getwindowfocus getwindowname || true
xprop -root _NET_ACTIVE_WINDOW || true
xdotool mousemove --window "$bar" 261 27 sleep .1 click 1 sleep .3 mousemove 657 557 sleep 1
import -window "$bar" "$results/auto.png"
for _ in {1..52}; do
    if grep -q 'wheel 5 56' "$results/fixture.log";then break;fi
    sleep .25
done
sleep 2.2
snapshot complete
tail -4 "$results/fixture.log"
grep -q 'wheel 5 56' "$results/fixture.log"
xdotool mousemove --window "$bar" 413 28 click 1 sleep .6
review=$(window_id '^裁剪长图 · NekoPix$')
import -window "$review" "$results/review.png"
press ctrl+s 1.3
wait_for_file png
set -- "$folder"/*.png
[[ $# == 2 && $(image_size "$1") == 926x2048 && $(image_size "$2") == 926x850 ]]
convert "$1" "$2" -append "$results/whole.png"
xdotool mousemove --window "$review" 437 197 sleep .12 mousedown 1 sleep .12 mousemove --window "$review" 437 286 sleep .12 mouseup 1 sleep .5
import -window "$review" "$results/selection.png"
press Delete
import -window "$review" "$results/edited.png"
press ctrl+z
press ctrl+shift+z
press ctrl+s 1.6
set -- "$folder"/*.png
[[ $# == 4 && $(image_size "$3") == 926x2048 && $(image_size "$4") == 926x255 ]]
convert "$3" "$4" -append "$results/trimmed.png"
convert "$results/whole.png" -chop 0x595+0+861 "$results/expected.png"
compare -metric AE "$results/trimmed.png" "$results/expected.png" null:
press ctrl+z
press space
press End
import -window "$review" "$results/zoom.png"
press Return .7
window_id '^贴图 · NekoPix$' >/dev/null
sleep .5
xdotool getwindowfocus getwindowname || true
press ctrl+c
for i in {1..30};do
    if timeout 1 xclip -selection clipboard -o -t TARGETS 2>/dev/null |grep -q image/png ;then break;fi
    sleep .15
done
timeout 8 xclip -selection clipboard -o -t image/png >"$results/stitched.png"
[[ $(image_size "$results/stitched.png") == 926x2898 ]]
compare -metric AE "$results/stitched.png" "$results/whole.png" null:
echo 'OK  vertical automatic scroll and PNG parts identical to whole image'
