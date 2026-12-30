window_id '^NekoPix$' >/dev/null
sleep .78
press Escape .5
shot
config="$XDG_CONFIG_HOME/neko-pix/options.json"
start(){
    xdotool mousemove "$1" 503 sleep .12 mousedown 1 sleep .1 mousemove "$(($1+8))" 503 sleep .1 mousemove "$2" 503 sleep .18
}
drop(){ xdotool mouseup 1 sleep .36; }
snapshot before
start 469 577
snapshot moving
drop
snapshot after
start 1047 1112
drop
snapshot output
python3 - "$config" <<'PY'
import sys,json
p=json.load(open(sys.argv[1]))
assert p['tool_order'][:4]==['rect','ellipse','arrow','move'],p['tool_order']
assert p['output_tools'][4:8]==['pick-color','pin','save-as','ocr'],p['output_tools']
PY
echo 'OK  toolbar tool and action reordered directly'
cp "$config" "$results/initial.json"
start 505 1047
drop
start 577 469
press Escape .15
drop
cmp "$config" "$results/initial.json"
window_id '^截图 · NekoPix$' >/dev/null
copy_png image
[[ $(image_size "$results/image.png") == 956x383 ]]
echo 'OK  cross-group drag and Esc cancelled without closing or changing pixels'
