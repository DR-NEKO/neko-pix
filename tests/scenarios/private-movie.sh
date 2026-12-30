window_id '^NekoPix$' >/dev/null
sleep .85
"$app" record --rect 270,90,700,300 --private --fps 24 --no-cursor --setup
studio=$(window_id '^录屏工作台 · NekoPix$')
sleep .85
xdotool mousemove --window "$studio" 519 128 click 1
select_area 270 80 946 370
snapshot range
press Return
studio=$(window_id '^录屏工作台 · NekoPix$')
sleep .7
import -window "$studio" "$results/reselected.png"
press Return
window_id '^采集 · NekoPix$' >/dev/null
sleep 2.3
press F9
review=$(window_id '^回放与剪辑 · NekoPix$')
sleep 1
import -window "$review" "$results/private.png"
project=("$XDG_RUNTIME_DIR"/take-*)
test -s "${project[0]}/source.mkv"
grep -q '"width":676,"height":290,"fps":24' "${project[0]}/project.json"
[[ $(stat -c %a "${project[0]}/source.mkv") == 600 ]]
[[ ! -d $folder ]]
press Escape
import -window "$review" "$results/confirm.png"
xdotool mousemove --window "$review" 877 607 click 1 sleep .7
test ! -e "${project[0]}"
test -z "$(find "$XDG_DATA_HOME" -name 'project.json')"
test ! -d "$folder"
echo 'OK  custom scope preserved FPS and privacy, confirmation, no draft or automatic MP4'
