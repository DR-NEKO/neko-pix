home=$(window_id '^NekoPix$')
sleep 1
press Escape
# Occupy only our private test output path to force step 2 to fail.
printf 'user-file' >"$folder"
"$app" run --file packaging/neko-pix.png --do pin,save,copy
pin=$(window_id '^贴图 · NekoPix$')
alert=$(window_id '^组合动作 · NekoPix$')
sleep .75
snap(){ sleep .15; import -window "$alert" "$results/$1.png"; }
snap failed
[[ $(cat "$folder") == user-file ]]
mv "$folder" "$results/kept"
xdotool mousemove --window "$alert" 465 47 sleep .2 click 1 sleep .65
wait_for_file png
[[ $(xwininfo -root -tree|grep -Fc '"贴图 · NekoPix"') == 1 ]]
timeout 5 xclip -selection clipboard -t image/png -o >"$results/from-clip.png"
compare -metric AE "$results/from-clip.png" "$folder"/*.png null: 2>"$results/diff"
# The icon uses 16 bits per channel and the clipboard uses 8.
compare -metric AE -fuzz 0.4% "$results/from-clip.png" packaging/neko-pix.png null: 2>"$results/from16"
[[ $(find "$folder" -name '*.png'|wc -l) == 1 ]]
echo 'OK  save failure at step 2, retry without duplicate pin or export, copied correct pixels'
sleep 1.5
xdotool windowactivate --sync "$pin"
press Escape .45
broken="$results/broken.png"
printf 'not a PNG' >"$broken"
"$app" run --do save --file packaging/neko-pix.png --file "$broken"
alert=$(window_id '^组合动作 · NekoPix$')
sleep .75
snap invalid
[[ $(find "$folder" -name '*.png'|wc -l) == 2 ]]
cp docs/screenshots/v5/soft-out.png "$broken"
xdotool mousemove --window "$alert" 465 47 sleep .2 click 1 sleep 1
[[ $(find "$folder" -name '*.png'|wc -l) == 3 ]]
[[ $(identify -ping -format '%wx%h\n' "$folder"/*.png |grep -cx '738x375') == 1 ]]
echo 'OK  invalid file 2, repair then retry that item, prior items untouched'
if "$app" run --do text,copy --file packaging/neko-pix.png >"$results/badcmd" 2>&1; then exit 1;fi
grep -q '覆盖' "$results/badcmd"
if "$app" run --do save --now >"$results/unbounded" 2>&1; then exit 1;fi
grep -q '范围' "$results/unbounded"
