# A short menu can contain disabled and destructive commands. They must
# follow the same guards as the full menu, including confirmation.
window_id '^NekoPix$' >/dev/null
sleep .8
"$app" quit
wait "$pid"
mkdir -p "$XDG_CONFIG_HOME/neko-pix"
printf '{"pin_menu_compact":true,"pin_menu_items":["original","destroy","save"]}\n' >"$XDG_CONFIG_HOME/neko-pix/options.json"
"$app" >>"$results/console.log" 2>&1 &
pid=$!
window_id '^NekoPix$' >/dev/null
sleep .9
press Escape .55
shot 260,164,520,280
press 2 .85
pin=$(window_id '^贴图 · NekoPix$')
copy_png source
press F10 .5
menu=$(window_id '^贴图操作 · NekoPix$')
height(){ xwininfo -id "$menu" |awk '/Height:/{print $2}'; }
[[ $(height) == 148 ]]
xdotool key Down sleep .14 key Return sleep .45
[[ $(height) == 196 ]]
snapshot confirm
press Escape .4
[[ $(height) == 148 ]]
xdotool key Down sleep .14 key Down sleep .14 key Return sleep .6
wait_for_file png
compare -metric AE "$results/source.png" "$folder"/*.png null: 2>"$results/saved.diff"
press F10 .4
printf reset | xclip -selection clipboard -i >"$results/marker.log" 2>&1
copy_png from-shortcut
compare -metric AE "$results/source.png" "$results/from-shortcut.png" null: 2>"$results/shortcut.diff"
[[ $(xdotool getwindowfocus -f) == "$((pin))" ]]
echo 'OK  disabled commands, cancel destroy, custom order, Ctrl+C for hidden command'
