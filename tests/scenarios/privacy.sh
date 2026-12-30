window_id '^NekoPix$' >/dev/null
sleep .7
restart(){
    "$app" quit
    wait "$pid"
    "$app" "$1" >>"$results/console.log" 2>&1 &
    pid=$!
    sleep 1.25
}
pins_count(){ xwininfo -root -tree |grep -c '"贴图 · NekoPix"' || true; }
history_dir="$XDG_DATA_HOME/neko-pix/recent-v1"
session="$XDG_DATA_HOME/neko-pix/pins-v1"
mkdir -p "$XDG_CONFIG_HOME/neko-pix"
printf '%s\n' '{"persist_history":true,"restore_pins":true,"autosave":true}' >"$XDG_CONFIG_HOME/neko-pix/options.json"
restart show
window_id '^NekoPix$' >/dev/null
shot 280,85,390,128
press 2 1
pin=$(window_id '^贴图 · NekoPix$')
sleep .45
[[ $(find "$folder" -name '*.png' |wc -l) == 1 ]]
[[ $(find "$history_dir" -name '*.json'|wc -l) == 2 ]]
"$app" capture --private --rect 640,223,251,101
window_id '^截图 · NekoPix$' >/dev/null
sleep .55
press 2 .92
[[ $(pins_count) == 2 ]]
[[ $(find "$folder" -name '*.png' |wc -l) == 1 ]]
[[ $(find "$history_dir" -name '*.json'|wc -l) == 2 ]]
snapshot private-and-visible
restart history
window_id '^贴图与历史 · NekoPix$' >/dev/null
sleep .65
snapshot returned
[[ $(pins_count) == 1 ]]
copy=$(window_id '^贴图 · NekoPix$')
[[ $(xwininfo -id "$copy" |sed -n 's/.*Width: //p') == 390 ]]
[[ ! -e "$session/layout.json" ]]
[[ $(find "$history_dir" -name '*.json'|wc -l) == 2 ]]
xdotool windowactivate --sync "$copy"
press Escape .75
[[ $(find "$history_dir" -name '*.png'|wc -l) == 2 ]]
lib=$(window_id '^贴图与历史 · NekoPix$')
xdotool windowactivate --sync "$lib" mousemove --window "$lib" 697 93 click 1 sleep .45
snapshot confirm
press Return .45
[[ -z $(find "$history_dir" -type f -print -quit) ]]
restart history
window_id '^贴图与历史 · NekoPix$' >/dev/null
[[ $(pins_count) == 0 ]]
[[ $(find "$folder" -name '*.png' |wc -l) == 1 ]]
echo 'OK  opt-in storage, restart, private exclusion, permanent cleanup without touching exports'
