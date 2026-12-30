window_id '^NekoPix$' >/dev/null
sleep .9
shot
press a
drag 546 158 398 248
press ctrl+s
snapshot form
xdotool key ctrl+a type 'neko'
press Tab
xdotool key ctrl+a type 'wrong-location'
press Return
snapshot failed
window_id '^截图 · NekoPix$' >/dev/null
xdotool key ctrl+a type '~/Pictures/NekoPix'
press Tab
xdotool key ctrl+a type '478'
press shift+Return .7
snapshot scaled
press Return .8
[[ -s $folder/neko.png ]]
[[ $(image_size "$folder/neko.png") == 478x192 ]]
shot
press ctrl+s
xdotool key ctrl+a type 'neko'
press Return .75
[[ $(image_size "$folder/neko (1).png") == 956x383 ]]
shot
press ctrl+shift+s .8
[[ $(find "$folder" -name '*.png' |wc -l) -eq 3 ]]
echo 'OK  recover, resize, estimate, collision and quick save'
