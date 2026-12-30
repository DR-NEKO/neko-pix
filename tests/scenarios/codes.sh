window_id '^NekoPix$' >/dev/null
sleep 1
value='https://example.invalid/设备?id=2048'
xdotool mousemove 34 46
printf '%s' "$value" |xclip -selection clipboard -i >"$results/clipboard.log" 2>&1
"$app" qr
pin=$(window_id '^贴图 · NekoPix$')
sleep 1.2
import -window "$pin" "$results/generated.png"
xdotool windowactivate --sync "$pin"
press ctrl+k .75
sheet=$(window_id '^二维码与条码 · NekoPix$')
import -window "$sheet" "$results/reader.png"
printf 'pending' |xclip -selection clipboard -i >"$results/clipboard.log" 2>&1
press ctrl+c
[[ $(xclip -o -selection clipboard -t UTF8_STRING) == "$value" ]]
press Escape
shot 448,196,389,408
sleep 1
snapshot detected
printf 'pending' |xclip -selection clipboard -i >"$results/clipboard.log" 2>&1
press ctrl+k .6
snapshot inspect
press ctrl+c
[[ $(xclip -o -selection clipboard -t UTF8_STRING) == "$value" ]]
press Escape
press ctrl+shift+m 1.8
snapshot auto-mask
press Return
press ctrl+k .75
press ctrl+c
[[ $(xclip -o -selection clipboard -t UTF8_STRING) == "$value" ]]
press Escape
copy_tested(){
    press 2 .6
    local pin=$(window_id '^贴图 · NekoPix$')
    xdotool windowactivate --sync "$pin"
    copy_png auto-masked
    "$app" scan "$results/auto-masked.png" --json >"$results/codes.json"
    grep -Fx '[]' "$results/codes.json"
    press Escape
}
copy_tested
shot 448,196,389,408
press x
drag 468 212 820 583
sleep .75
snapshot covered
printf 'do-not-replace' |xclip -selection clipboard -i >"$results/clipboard.log" 2>&1
press ctrl+k .8
snapshot masked
press ctrl+c
[[ $(xclip -o -selection clipboard -t UTF8_STRING) == "do-not-replace" ]]
press Escape
press ctrl+z .8
press ctrl+k .65
press ctrl+c
[[ $(xclip -o -selection clipboard -t UTF8_STRING) == "$value" ]]
echo 'OK  UTF-8 QR, inspect from pin and region, mask invalidates, undo restores'
