# Check both fresh profiles and upgrades from the previous defaults.
window_id '^NekoPix$' >/dev/null
sleep .8
press Escape .5
shot 242,125,510,300
press 2 .8
pin=$(window_id '^贴图 · NekoPix$')
copy_png original
open_menu(){
    xdotool mousemove --window "$pin" 146 112 sleep .1 click 3
    menu=$(window_id '^贴图操作 · NekoPix$')
    sleep .45
    [[ $(xwininfo -id "$menu" |awk '/Width:/{print $2}') == 232 ]]
}
start(){
    xdotool mousemove --window "$menu" 68 "$1" sleep .1 mousedown 1 sleep .15 mousemove --window "$menu" 68 "$2" sleep .22
}
drop(){ xdotool mouseup 1 sleep .39; }
open_menu
start 22 118
snapshot reorder
drop
config="$XDG_CONFIG_HOME/neko-pix/options.json"
python3 - "$config" <<'PY'
import json,sys
p=json.load(open(sys.argv[1]))
assert p['pin_menu_compact'] and p['pin_shadow']
assert (p['pin_shadow_size'], p['pin_shadow_opacity']) == (16, 60)
assert p['pin_menu_items']==['pen','save-as','pin','copy','lock','close'],p['pin_menu_items']
PY
cp "$config" "$results/first.json"
start 183 85
press Escape .12
drop
start 183 82
xdotool mousemove --window "$menu" 80 183 sleep .2
drop
start 118 39
xdotool mousemove 55 66 sleep .2
drop
cmp "$config" "$results/first.json"
press Escape .4
[[ $(xdotool getwindowfocus -f) == "$((pin))" ]]
open_menu
printf reset | xclip -selection clipboard -i >"$results/marker.log" 2>&1
xdotool mousemove --window "$menu" 72 118 sleep .1 click 1 sleep .45
timeout 4 xclip -selection clipboard -o -t image/png >"$results/copied.png"
compare -metric AE "$results/original.png" "$results/copied.png" null: 2>"$results/copy.diff"
echo 'OK  compact default, popup direct reorder, Escape, return and outside drag, exact PNG'
