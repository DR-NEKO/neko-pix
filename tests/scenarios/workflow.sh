window_id '^NekoPix$' >/dev/null
sleep 1.05
"$app" actions
settings=$(window_id '^偏好设置 · NekoPix$')
sleep .7
snap(){ sleep .28; import -window "$settings" "$results/$1.png"; }
hit(){ xdotool mousemove --window "$settings" "$1" "$2" sleep .15 click 1 sleep .24; }
snap actions
hit 552 158
type_key(){
    printf '%s' "$1"|xclip -selection clipboard -i >"$results/test.log" 2>&1
    xdotool key ctrl+a ctrl+v sleep .4
}
type_key Ctrl+1
press ctrl+s .5
snap conflict
xwininfo -id "$settings" >/dev/null
type_key Ctrl+Alt+F
snap customized
press ctrl+s .7
grep -q '"key": "ctrl-alt-f"' "$XDG_CONFIG_HOME/neko-pix/options.json"
press ctrl+alt+f .7
select_area 270 85 962 375
press b
drag 612 103 771 178
snapshot workflow
press Return .9
pin=$(window_id '^贴图 · NekoPix$')
wait_for_file png
snapshot success
timeout 5 xclip -selection clipboard -t image/png -o >"$results/copied.png"
saved=("$folder"/*.png)
compare -metric AE "$results/copied.png" "${saved[0]}" null: 2>"$results/diff"
[[ $(image_size "$results/copied.png") == 692x290 ]]
convert "$results/copied.png" -format '%[fx:p{342,40}.r>.80&&p{342,40}.g<.55]' info:|grep -qx 1
press Escape .5
echo 'OK  conflict guard, customized global key, edit followed by copy, save and pin'
"$app" run --profile 3 --now --private --rect 270,85,415,84
wait_text read 'Edge Station 2048'
pin=$(window_id '^贴图 · NekoPix$')
snapshot ocr
press Escape .6
echo 'OK  immediate OCR and private pin'
"$app" run --do save,collage --file packaging/neko-pix.png --file docs/screenshots/v5/soft-out.png
studio=$(window_id '^拼图 · NekoPix$')
for _ in {1..50};do
    [[ $(find "$folder" -name '*.png' |wc -l) == 3 ]] && break
    sleep .2
done
sleep .85
xdotool windowactivate --sync "$studio"
press 2
import -window "$studio" "$results/batch.png"
copy_png layered
[[ $(image_size "$results/layered.png") == 910x407 ]]
press ctrl+d 1
press Escape .5
echo 'OK  batch of two files, export in order and add to a single collage'
