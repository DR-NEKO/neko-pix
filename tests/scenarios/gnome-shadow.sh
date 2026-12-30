window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .5
xdotool mousemove 40 60
shot 86,188,278,165
press 2 .95
pin=$(window_id '^贴图 · NekoPix$')
copy_png source
snapshot original
"$app" settings
pref=$(window_id '^偏好设置 · NekoPix$')
sleep .7
pclick(){ xdotool mousemove --window "$pref" "$1" "$2" sleep .1 click 1 sleep .25; }
pclick 72 288
xdotool mousemove --window "$pref" 530 375 click --repeat 18 --delay 70 5 sleep .5
import -window "$pref" "$results/shadow-settings.png"

[[ $(xwininfo -id "$pin" |awk '/Width:/{print $2}') == 310 ]]
pclick 689 338
pclick 689 378
xdotool mousemove --window "$pref" 400 260 sleep .3
import -window "$pref" "$results/shadow-on.png"
press ctrl+s .8
grep -q '"pin_shadow": true' "$XDG_CONFIG_HOME/neko-pix/options.json"
geometry(){
    xwininfo -id "$pin"|awk '/Absolute upper-left X:/{x=$4} /Absolute upper-left Y:/{y=$4} /Width:/{w=$2} /Height:/{print x,y,w,$2}'
}
grep -q '"pin_shadow_size": 17' "$XDG_CONFIG_HOME/neko-pix/options.json"
grep -q '"pin_shadow_opacity": 65' "$XDG_CONFIG_HOME/neko-pix/options.json"
[[ $(geometry) == "69 171 312 199" ]]
xdotool windowmove "$pin" 445 248 mousemove 20 50 sleep .5
snapshot shadow
convert "$results/shadow.png" -crop 278x165+462+265 +repage "$results/content.png"
compare -metric AE "$results/content.png" "$results/source.png" null: 2>"$results/content.diff"
for point in 461,320 740,320 582,264 582,430; do
    convert "$results/shadow.png" -format "%[fx:p{$point}.b-p{$point}.r>.12]" info: |grep -qx 1
done
xdotool mousemove 455 320 sleep .15
[[ $(xdotool getmouselocation --shell|awk -F= '/WINDOW/{print $2}') != "$((pin))" ]]
xdotool mousemove 600 336 sleep .15 click 1 sleep .3
printf reset | xclip -selection clipboard -i >"$results/marker.log" 2>&1
copy_png copied
compare -metric AE "$results/source.png" "$results/copied.png" null: 2>"$results/export.diff"
press ctrl+shift+s .6
wait_for_file png
compare -metric AE "$results/source.png" "$folder"/*.png null: 2>"$results/save.diff"
xdotool click 5 sleep .5
[[ $(geometry|awk '{print $3}') -lt 312 ]]
xdotool click 2 sleep 1.3
[[ $(geometry|awk '{print $3,$4}') == "312 199" ]]
echo 'OK  live shadow settings, four outer edges, input pass-through, exact pixels, copy, save and zoom'
