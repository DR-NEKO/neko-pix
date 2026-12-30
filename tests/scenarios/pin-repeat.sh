# One physical press must perform one discrete action, while arrows repeat.
window_id '^NekoPix$' >/dev/null
sleep .95
press Escape .55
shot 230,149,480,260
press 2 .8
pin=$(window_id '^贴图 · NekoPix$')
copy_png initial
xdotool keydown r sleep 1.25 keyup r sleep .45
copy_png turned
convert "$results/initial.png" -rotate 90 "$results/expected.png"
compare -metric AE "$results/turned.png" "$results/expected.png" null: 2>"$results/held.diff"
echo 'OK  holding R rotates only once'
xdotool key r sleep .18 key r sleep .35
copy_png again
convert "$results/initial.png" -rotate 270 "$results/expected.png"
compare -metric AE "$results/again.png" "$results/expected.png" null: 2>"$results/taps.diff"
echo 'OK  separate R presses are not suppressed'
press Escape .45
snapshot desktop
shot 280,144,270,160
xdotool keydown Right sleep 1.25 keyup Right sleep .35
copy_png shifted
[[ $(image_size "$results/shifted.png") == 270x160 ]]
# A single Right moves only one pixel. Locate the result in the frozen desktop.
convert "$results/desktop.png" -crop 270x160+281+144 +repage "$results/one.png"
if compare -metric AE "$results/one.png" "$results/shifted.png" null: 2>"$results/arrows.diff";then
    echo 'Arrow repeat was suppressed'
    exit 1
fi
echo 'OK  arrow movement still repeats'
