# The plain digit belongs to the editor only when a text field is not active.
window_id '^NekoPix$' >/dev/null
sleep .8
press Escape .5
xdotool mousemove 612 388
snapshot desktop
press ctrl+1 .5
window_id '^截图 · NekoPix$' >/dev/null
press 2 .6
window_id '^贴图 · NekoPix$' >/dev/null
copy_png candidate
compare -metric AE "$results/desktop.png" "$results/candidate.png" null: 2>"$results/candidate.diff"
press Escape .6
echo 'OK  Ctrl+1 then 2 pins every pixel of the hovered window'

xdotool key ctrl+1
select_area 254 85 1210 468
press t
click 516 243
xdotool type --delay 85 '222'
sleep .3
if xwininfo -root -tree | grep -F '"贴图 · NekoPix"' >/dev/null; then
    echo 'Typing 2 in a text field unexpectedly pinned the screenshot' >&2
    exit 1
fi
press Return
press 2 .6
window_id '^贴图 · NekoPix$' >/dev/null
printf 'waiting' | xclip -selection clipboard -i >"$results/clipboard.log" 2>&1
copy_png digits
[[ $(image_size "$results/digits.png") = 956x383 ]]
convert "$results/digits.png" -crop 58x26+262+158 +repage -fx 'r>.85&&g<.55&&b<.55?1:0' -format '%[fx:mean>.015]' info: | grep -qx 1
echo 'OK  2 types digits while editing and pins the annotated selection after Enter'
