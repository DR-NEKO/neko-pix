# Interleave two distinct pins, right clicks on the inactive owner, and
# escape. A delayed blur handler from the previous menu must not steal focus.
window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .55
xdotool mousemove 24 70
pin_ids(){ xwininfo -root -tree |awk -F'"' '$2=="贴图 · NekoPix"{print $1}' |awk '{print $1}'; }
shot 132,135,382,241
press 2 .85
first=$(window_id '^贴图 · NekoPix$')
copy_png a
shot 731,439,410,213
press 2 .85
second=$(pin_ids |grep -v "^$first$")
copy_png b
[[ $(image_size "$results/a.png") == 382x241 ]]
[[ $(image_size "$results/b.png") == 410x213 ]]
for i in {1..4}; do
    # Anchor the right-hand menu near the bottom-right screen edge.
    xdotool mousemove --window "$second" 368 138 click 3 sleep .29
    menu=$(window_id '^贴图操作 · NekoPix$')
    eval "$(xdotool getwindowgeometry --shell "$menu")"
    (( X>=0 && Y>=0 && X+WIDTH<=1280 && Y+HEIGHT<=800 ))
    xdotool mousemove --window "$first" 87 121 click 3 sleep .38
    [[ $(xwininfo -root -tree |grep -c '"贴图操作 · NekoPix"') == 1 ]]
    printf reset | xclip -selection clipboard -i >"$results/reset$i.log" 2>&1
    press ctrl+c .35
    [[ $(xdotool getwindowfocus -f) == "$((first))" ]]
    timeout 4 xclip -selection clipboard -o -t image/png >"$results/read$i.png"
    compare -metric AE "$results/a.png" "$results/read$i.png" null: 2>"$results/read$i.diff"
done
echo 'OK  two pins, four quick menu hand-offs, correct copy and window focus'
xdotool mousemove --window "$second" 305 120 click 3 sleep .4 key Escape sleep .2
[[ $(xdotool getwindowfocus -f) == "$((second))" ]]
copy_png second
compare -metric AE "$results/b.png" "$results/second.png" null: 2>"$results/second.diff"
echo 'OK  Escape returns Ctrl+C to the second pin'
