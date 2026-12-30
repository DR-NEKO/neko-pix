# Single-column menu on a pin near the lower-right edge. Exercise actual
# geometry, the owner, and the copied PNG across in-place mode switches.
window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .55
field=$(window_id '^Fieldnote')
xdotool windowsize "$field" 1160 730 mousemove 42 68 sleep .5
shot 705,402,480,260
press 2 .8
pin=$(window_id '^贴图 · NekoPix$')
copy_png reference
popup(){
    xdotool mousemove --window "$pin" 391 203 sleep .12 click 3
    menu=$(window_id '^贴图操作 · NekoPix$')
    sleep .4
}
check_size(){
    local x y w h
    read -r x y w h < <(xwininfo -id "$menu"|awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{y=$4} /Width:/{w=$2} /Height:/{print x,y,w,$2}')
    echo "popup ${w}x$h at $x $y"
    (( w == $1 && h == $2 && x >= 0 && y >= 0 && x+w <= 1280 && y+h <= 800 ))
    [[ $(xdotool getwindowfocus -f) == "$((menu))" ]]
}
choose(){ xdotool mousemove --window "$menu" "$1" "$2" sleep .1 click 1 sleep .45; }
popup
check_size 232 244
snapshot compact
choose 92 220
check_size 414 594
snapshot expanded
choose 285 26
check_size 232 244
press Right .4
check_size 414 594
press Escape .35
[[ $(xdotool getwindowfocus -f) == "$((pin))" ]]
press F10 .5
menu=$(window_id '^贴图操作 · NekoPix$')
check_size 232 244
xdotool key Up sleep .16 key Return sleep .4
check_size 414 594
press Left .4
check_size 232 244
printf reset | xclip -selection clipboard -i >"$results/marker.log" 2>&1
xdotool key Down sleep .16 key Return sleep .5
timeout 4 xclip -selection clipboard -o -t image/png >"$results/from-menu.png"
compare -metric AE "$results/reference.png" "$results/from-menu.png" null: 2>"$results/copy.diff"
echo 'OK  expansion, collapse, F10 and Enter, exact PNG and pin focus'
popup
choose 209 220
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .65
import -window "$pref" "$results/settings.png"

edit(){ xdotool mousemove --window "$pref" "$1" "$2" sleep .08 click 1 sleep .2; }
# Swap copy and edit, remove close, append OCR, then edit again from the
# full menu. Switching mode should not discard this custom order.
edit 384 229
edit 415 409
edit 555 264
press ctrl+s .65
verify_order(){
    python3 - "$XDG_CONFIG_HOME/neko-pix/options.json" "$1" <<'PY'
import json,sys
p=json.load(open(sys.argv[1]))
assert p['pin_menu_compact']==(sys.argv[2]=='short')
assert p['pin_menu_items']==['pen','copy','save-as','pin','lock','ocr'], p['pin_menu_items']
PY
}
verify_order short
popup
printf reset | xclip -selection clipboard -i >"$results/marker2.log" 2>&1
choose 80 54
timeout 4 xclip -selection clipboard -o -t image/png >"$results/second.png"
compare -metric AE "$results/reference.png" "$results/second.png" null: 2>"$results/second.diff"
echo 'OK  gear opens settings, edits saved and reordered selection executes'
"$app" settings
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .55
edit 70 474
edit 565 96
press ctrl+s .65
verify_order full
popup
check_size 414 594
choose 356 27
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .6
edit 664 96
press ctrl+s .6
verify_order short
popup
check_size 232 244
choose 209 220
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .6
# Keep only the first item, including a click on the disabled last remove.
for _ in {1..6};do edit 415 229;done
press ctrl+s .65
popup
check_size 232 84
choose 88 61
check_size 414 594
choose 356 27
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .6
edit 385 182
press ctrl+s .65
popup
check_size 232 244
echo 'OK  mode persistence, single-item footer and reset'
