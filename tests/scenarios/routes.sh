window_id '^NekoPix$' >/dev/null
sleep 1
"$app" settings
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .6
pclick(){ xdotool mousemove --window "$pref" "$1" "$2" sleep .12 click 1 sleep .35; }
pic(){ import -window "$pref" "$results/$1.png"; }
pclick 70 367
pic routes
pclick 365 140
typing(){ xdotool key ctrl+a type --delay 8 -- "$1"; sleep .2; }
pclick 284 202
typing '~/Pictures/Safe copies'
press Tab
typing 'Copy-{w}x{h}'
pclick 637 315
pclick 515 354
pclick 688 422
pic auto
pclick 244 98
pclick 286 266
typing 'Manual-{w}x{h}'
pclick 643 101
pclick 268 269
typing 'Movie-{w}x{h}'
pclick 590 314
pic movies
press ctrl+s
pic confirm
press Return .6
config="$XDG_CONFIG_HOME/neko-pix/options.json"
python3 - "$config" <<'CHECK'
import json,sys
p=json.load(open(sys.argv[1]))
a=p['routes']['Copy']
print(a,p['routes']['Movie'])
assert p['autosave'] and a['keep']=='Latest20' and a['folder']=='Orientation'
assert p['routes']['Movie']['folder']=='Type'
CHECK
safe="$HOME/Pictures/Safe copies/横版"
mkdir -p "$safe"
echo 'manual file' >"$safe/Copy-221x84.png"
copy_again(){
    "$app" capture --rect 262,86,221,84
    window_id '^截图 · NekoPix$' >/dev/null
    sleep .55
    press ctrl+c .25
    for _ in {1..80};do
        if ! xwininfo -root -tree |grep '截图 · NekoPix' >/dev/null;then return 0;fi
        sleep .15
    done
    return 1
}
copy_again
test -s "$safe/Copy-221x84 (1).png"
# Deliberately edit our first automatic copy. It must never be trashed.
printf 'edited by test' >"$safe/Copy-221x84 (1).png"
for _ in {1..21};do copy_again; done
echo "Remaining $(find "$safe" -type f |wc -l)"
test "$(find "$safe" -type f |wc -l)" -eq 22
grep -q 'manual file' "$safe/Copy-221x84.png"
grep -q 'edited by test' "$safe/Copy-221x84 (1).png"
test -s "$XDG_DATA_HOME/Trash/files/Copy-221x84 (2).png"
python3 - "$XDG_DATA_HOME/neko-pix/outputs/copy.json" <<'CHECK'
import json,sys
assert len(json.load(open(sys.argv[1])))==20
CHECK
echo 'OK  20 unmodified automatic copies retained, original and edited file preserved, excess in Trash'
"$app" capture --rect 262,86,221,84 --private
window_id '^截图 · NekoPix$' >/dev/null
sleep .65
copy_png private
test "$(find "$XDG_DATA_HOME/Trash/files" -type f |wc -l)" -eq 1
test "$(find "$safe" -type f |wc -l)" -eq 22
shot 262,86,221,84
press ctrl+shift+s .6
test -s "$folder/Manual-221x84.png"
"$app" record --rect 270,86,321,161 --no-cursor --fps 12
window_id '^采集 · NekoPix$' >/dev/null
sleep 2.5
press F9
for _ in {1..70};do
    if [[ -s "$folder/mp4/Movie-322x162.mp4" ]];then break;fi
    sleep .2
done
test -s "$folder/mp4/Movie-322x162.mp4"
echo 'OK  private capture, independent screenshot filename and movie folder for padded dimensions'
