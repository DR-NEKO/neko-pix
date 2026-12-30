# A global binding must not silently steal an existing editor or pin action.
window_id '^NekoPix$' >/dev/null
sleep .65
"$app" quit
wait "$pid"
settings="$XDG_CONFIG_HOME/neko-pix"
mkdir -p "$settings"
printf '%s\n' '{"keys":["ctrl-1","ctrl-alt-p","ctrl-alt-r"]}' >"$settings/settings.json"
printf '%s\n' '{"shortcuts":{"editor.pin":"shift-2"}}' >"$settings/options.json"
cp "$settings/settings.json" "$results/original.json"
"$app" >>"$results/console.log" 2>&1 &
pid=$!
home=$(window_id '^NekoPix$')
sleep .85
for key in Control+C Shift+Ctrl+S F10;do
    xdotool mousemove --window "$home" 348 31 click 1 sleep .4
    xdotool key ctrl+a type "$key"
    press Return .45
    cmp "$settings/settings.json" "$results/original.json"
    press Escape .35
done
echo 'OK  global aliases cannot steal copy, quick save, or the pin menu'
press Escape .5
xdotool key Caps_Lock Num_Lock
press ctrl+1 .5
select_area 260 145 740 405
press 2 .25
window_id '^截图 · NekoPix$' >/dev/null
press shift+2 .7
window_id '^贴图 · NekoPix$' >/dev/null
copy_png pin
[[ $(image_size "$results/pin.png") == 480x260 ]]
xdotool key Caps_Lock Num_Lock
echo 'OK  Shift+2 custom pin shortcut respects Caps Lock and Num Lock'
