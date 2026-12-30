home=$(window_id '^NekoPix$')
sleep 1
press ctrl+w 1.6
settings=$(window_id '^偏好设置 · NekoPix$')
hit(){ xdotool mousemove --window "$settings" "$1" "$2" sleep .14 click 1 sleep .58; }
snap(){ import -window "$settings" "$results/$1.png"; }
snap actions
hit 678 164
snap record
press ctrl+alt+i .8
snap captured
hit 381 205
snap scope
hit 411 241
snap immediate
hit 348 345
snap prepared
press ctrl+s .65
file="$XDG_CONFIG_HOME/neko-pix/options.json"
python3 - "$file" <<'PY'
import json,sys
p=json.load(open(sys.argv[1]))['profiles'][0]
print(p)
assert p['key']=='ctrl-alt-i' and p['pick']=='Screen' and p['now'] is True and p['steps']==['Save','Copy','Pin']
PY
press ctrl+alt+i .9
wait_for_file png
pin=$(window_id '^贴图 · NekoPix$')
timeout 6 xclip -selection clipboard -t image/png -o >"$results/copied.png"
[[ $(image_size "$results/copied.png") == 1280x800 ]]
compare -metric AE "$results/copied.png" "$folder"/*.png null: 2>"$results/diff"
if xwininfo -root -tree|grep -F '"截图 · NekoPix"' >/dev/null;then exit 1;fi
press Escape .5
echo 'OK  shortcut recording, action swap, explicit immediate screen profile and pixel equality'
"$app" bar settings
settings=$(window_id '^偏好设置 · NekoPix$')
sleep .75
hit 683 135
hit 309 455
snap quick
press ctrl+s .7
bar=$(window_id '^悬浮条 · NekoPix$')
sleep .7
import -window "$bar" "$results/launcher.png"
xdotool mousemove --window "$bar" 54 26 click 1
pin=$(window_id '^贴图 · NekoPix$')
sleep .85
[[ $(find "$folder" -name '*.png'|wc -l) == 2 ]]
mapfile -t copies < <(find "$folder" -name '*.png' |sort)
# The feedback from the last action and the launcher must not appear, even on repeated captures.
compare -metric AE "${copies[0]}" "${copies[1]}" null: 2>"$results/repeat"
echo 'OK  same profile executed via launcher with no controls visible in export'
