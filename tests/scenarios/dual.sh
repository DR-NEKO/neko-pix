window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .65
field=$(window_id '^Fieldnote')
xdotool windowsize "$field" 1280 800 windowmove "$field" 0 0 windowactivate "$field"
sleep .6
xrandr --listactivemonitors |tee "$results/monitors"
grep -q '^Monitors: 2' "$results/monitors"
snapshot desktop
xdotool mousemove 862 157
"$app" capture --screen
window_id '^截图 · NekoPix$' >/dev/null
sleep .8
snapshot right-screen
copy_png right
[[ $(image_size "$results/right.png") == 640x800 ]]
convert "$results/desktop.png" -crop 640x800+640+0 +repage "$results/expected.png"
compare -metric AE "$results/right.png" "$results/expected.png" null:
sleep .5
shot 265,409,926,322
copy_png seam
convert "$results/desktop.png" -crop 926x322+265+409 +repage "$results/original.png"
compare -metric AE "$results/seam.png" "$results/original.png" null:
sleep .5
shot 265,409,926,322
press l 1.05
bar=$(window_id '^采集 · NekoPix$')
import -window "$bar" "$results/manual.png"
xdotool getwindowgeometry "$bar"
snapshot start
[[ $(image_size "$results/manual.png") == 516x56 ]]
xdotool mousemove --window "$bar" 261 27 sleep .1 click 1 sleep .3
if [[ $suite == dual-change ]];then
    # Keep the pointer outside the capture until the unplug completes.
    # Otherwise a valid wheel before removal races the no-wheel assertion.
    xrandr --output DUMMY1 --off --fb 640x800
    xdotool mousemove 556 557
    sleep 2
    snapshot unplugged
    xdotool getwindowgeometry "$bar"
    if grep -q 'wheel 5' "$results/fixture.log";then exit 1;fi
else
    xdotool mousemove 657 557 sleep .1
    for _ in {1..72};do
        if grep -q 'wheel 5 56' "$results/fixture.log";then break;fi
        sleep .25
    done
    sleep 2.2
    snapshot complete
    tail -4 "$results/fixture.log"
    grep -q 'wheel 5 56' "$results/fixture.log"
fi
xdotool mousemove --window "$bar" 451 28 click 1 sleep .8
window_id '^贴图 · NekoPix$' >/dev/null
sleep .5
# Force a new clipboard owner so a previous, smaller selection cannot pass.
printf 'clipboard marker' | xclip -selection clipboard -i
sleep .12
pin=$(window_id '^贴图 · NekoPix$')
xdotool getwindowgeometry "$pin"
eval "$(xdotool getwindowgeometry --shell "$pin")"
if [[ $suite == dual-change ]];then
    (( X >= 0 && X + WIDTH <= 640 ))
else
    (( X >= 640 && X + WIDTH <= 1280 ))
fi
copy_png whole
if [[ $suite == dual-change ]];then
    compare -metric AE "$results/whole.png" "$results/seam.png" null:
    echo 'OK  display disconnected, captured image retained and automatic wheel stopped'
else
    [[ $(image_size "$results/whole.png") == 926x2898 ]]
    convert "$results/whole.png" -crop 926x322+0+0 +repage "$results/top.png"
    compare -metric AE "$results/top.png" "$results/seam.png" null:
    echo 'OK  active monitor, cross-display crop and automatic scroll capture'
fi
