window_id '^NekoPix$' >/dev/null
sleep .95
shot 260,85,480,260
press 2
pin=$(window_id '^贴图 · NekoPix$')
sleep .5
xdotool mousemove 513 293
copy_png initial
press r
copy_png turned
[[ $(image_size "$results/turned.png") == 260x480 ]]
press f
press b
press i
press bracketright
copy_png transformed
convert "$results/transformed.png" -format '%[fx:p{29,90}.r==p{29,90}.g&&p{29,90}.r==p{29,90}.b]' info: |grep -qx 1
press 0
copy_png reset
compare -metric AE "$results/initial.png" "$results/reset.png" null: 2>"$results/effect-diff.txt"
xdotool mousemove --window "$pin" 120 85 click 3
menu=$(window_id '^贴图操作 · NekoPix$')
snapshot menu
press Escape
xdotool windowactivate --sync "$pin"
press m
snapshot thumbnail
copy_png tiny
[[ $(image_size "$results/tiny.png") == 480x260 ]]
press m
press ctrl+d .6
n_pins(){ xwininfo -root -tree |grep -c '"贴图 · NekoPix"' || true; }
[[ $(n_pins) -eq 2 ]]
"$app" toggle
sleep .55
xwininfo -id "$pin" |grep -q 'Map State: IsUnMapped'
snapshot hidden
"$app" toggle
sleep .5
xwininfo -id "$pin" |grep -q 'Map State: IsViewable'
snapshot shown
xdotool windowactivate --sync "$pin"
press Escape
[[ $(n_pins) -eq 1 ]]
press ctrl+alt+r .65
[[ $(n_pins) -eq 2 ]]
echo 'OK  pin effects, reset, thumbnail resolution, multi-pin hide/show, close and restore'
