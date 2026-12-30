window_id '^NekoPix$' >/dev/null
sleep .84
press Escape .5
"$app" settings
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .62
pclick(){ xdotool mousemove --window "$pref" "$1" "$2" sleep .1 click 1 sleep .23; }
pshot(){ import -window "$pref" "$results/$1.png"; }
pdrag(){
    xdotool mousemove --window "$pref" "$1" "$2" sleep .1 mousedown 1 sleep .1 mousemove --window "$pref" "$3" "$4" sleep .25
    pshot "$5"
    xdotool mouseup 1 sleep .3
}
pclick 70 474
pshot menu
pdrag 235 228 245 338 menu-drag
pshot newmenu
pclick 338 338
pshot rename
xdotool key ctrl+a type --delay 30 Snap
press Return .3
pshot named
pclick 70 162
pshot tools
pdrag 288 132 390 132 preview-drag
pshot newtools
pclick 416 240
pclick 330 94
pshot actions
pdrag 243 242 235 351 action-drag
pclick 338 240
xdotool key ctrl+a type --delay 30 Again
press Return .3
pclick 416 278
pshot edited
press ctrl+s .6
python3 - "$XDG_CONFIG_HOME/neko-pix/options.json" <<'PY'
import sys, json
p=json.load(open(sys.argv[1]))
for k in ['labels','pin_menu_items','visible_tools','tool_order','output_tools']: print(k,p[k])
assert p['pin_menu_items'][:4]==['pen','save-as','pin','copy']
assert p['tool_order'][:3]==['ellipse','arrow','move'] and p['visible_tools']==9
assert p['output_tools']==['redo','video','undo','pick-color','ocr','pin','save-as','close','copy']
assert p['labels']=={'pin.copy':'Snap','editor.redo':'Again'}
PY
echo 'OK  menu row, drawing preview, action row, visibility and names'
shot
snapshot updated
press 2 .85
pin=$(window_id '^贴图 · NekoPix$')
xdotool mousemove --window "$pin" 210 120 sleep .1 click 3 sleep .45
snapshot alias
