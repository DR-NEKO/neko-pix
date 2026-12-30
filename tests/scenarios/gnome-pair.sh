window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .5
field=$(window_id '^Fieldnote')
"$app" settings
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .7
at(){ xdotool mousemove --window "$pref" "$1" "$2" click 1 sleep .25; }
at 72 288
xdotool mousemove --window "$pref" 530 375 click --repeat 24 --delay 70 5 sleep .4 click --repeat 4 --delay 80 4 sleep .35
import -window "$pref" "$results/pairs.png"
# Create a group, set its two slots, swap twice, then switch, add and delete.
at 596 126
at 442 240
at 529 179
at 548 240
at 441 179
at 441 179
at 199 126
at 291 126
at 596 126
at 674 126
import -window "$pref" "$results/custom-pair.png"
press ctrl+s .8
python3 - "$XDG_CONFIG_HOME/neko-pix/options.json" <<'PY'
import json,sys
with open(sys.argv[1]) as f:
    prefs=json.load(f)
assert prefs["active_color_pair"]==1
assert prefs["color_pairs"]==[["Hex","Rgb"],["Hsl","Hsv"]],prefs["color_pairs"]
assert "color_format" not in prefs
PY
sample(){ xdotool mousemove --window "$field" 56 100 sleep .3; }
sample
press ctrl+1 .65
snapshot hsl
press c .45
wait_text hsl 'hsl(166, 66%, 61%)'
shot
click 1015 503
sample
press Shift_L
snapshot hsv
press c .45
wait_text hsv 'hsv(166, 60%, 87%)'
# A new invocation in this same selection starts on slot one again.
press F2
sample
press c .45
wait_text again 'hsl(166, 66%, 61%)'
copy_png retained
[[ $(image_size "$results/retained.png") == 956x383 ]]
# The swap affordance makes the former second item the next default.
"$app" settings
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .7
at 72 288
xdotool mousemove --window "$pref" 530 375 click --repeat 24 --delay 70 5 sleep .4 click --repeat 4 --delay 80 4 sleep .35
at 441 179
press ctrl+s .8
sample
press ctrl+1 .65
press c .45
wait_text swapped 'hsv(166, 60%, 87%)'
echo 'OK  edited Shift pairs, group selection, automatic HSL, toolbar HSV, image copy'
