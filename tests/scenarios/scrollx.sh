window_id '^NekoPix$' >/dev/null
sleep .6
shot 265,409,924,322
press shift+l .9
bar=$(window_id '^采集 · NekoPix$')
xdotool mousemove 656 562 click 7 sleep .4 click 7 sleep .4 click 7 sleep .45
import -window "$bar" "$results/manual.png"
xdotool click 6 sleep .66
import -window "$bar" "$results/reverse.png"
xdotool mousemove --window "$bar" 489 28 click 1 sleep .6
xdotool mousemove --window "$bar" 261 28 sleep .12 click 1 sleep .3 mousemove 657 557 sleep .8
for _ in {1..44};do
    if grep -q 'wheel 7 12' "$results/fixture.log";then break;fi
    sleep .25
done
sleep 2
snapshot complete
tail -8 "$results/fixture.log"
grep -q 'wheel 7 12' "$results/fixture.log"
[[ $(grep -c '^wheel 7' "$results/fixture.log") -eq 14 ]]
xdotool mousemove --window "$bar" 451 26 click 1
window_id '^贴图 · NekoPix$' >/dev/null
sleep .9
press ctrl+shift+s
wait_for_file png
echo "Horizontal result $(image_size "$folder"/*.png)"
[[ $(image_size "$folder"/*.png) == 2508x322 ]]
echo 'OK  horizontal scroll, reverse prompt, delayed paint and end detection'
