# Run each action through the real GPUI mouse target, inside the isolated
# X11 desktop. These images also serve as compact visual regression samples.
window_id '^NekoPix$' >/dev/null
sleep .8
hover_tool(){
    xdotool mousemove --window "$1" "$2" "$3" sleep .54
}
click_tool(){
    xdotool mousemove --window "$1" "$2" "$3" sleep .12 click 1 sleep .38
}
grab_tool(){
    import -window "$1" "$results/$2.png"
}
# A private image keeps the top strip at the same location throughout
# the timing assertion, without requesting any background recognition.
"$app" capture --rect 262,74,498,216 --private
window_id '^截图 · NekoPix$' >/dev/null
press 2 .6
pin=$(window_id '^贴图 · NekoPix$')
xdotool mousemove --window "$pin" 137 111 sleep .25
grab_tool "$pin" pin
xdotool mousemove --window "$pin" 445 22 sleep .08
grab_tool "$pin" pin-early
sleep .45
grab_tool "$pin" pin-tip
for name in pin pin-early pin-tip; do
    convert "$results/$name.png" -crop 180x38+2+176 +repage "$results/$name-status.png"
done
compare -metric AE "$results/pin-status.png" "$results/pin-early-status.png" null: 2>"$results/early-diff"
for name in pin-early pin-tip; do
    convert "$results/$name.png" -crop 340x45+158+0 +repage "$results/$name-buttons.png"
done
compare -metric AE "$results/pin-early-buttons.png" "$results/pin-tip-buttons.png" null: 2>"$results/buttons-diff"
if compare -metric AE "$results/pin-status.png" "$results/pin-tip-status.png" null: 2>"$results/tip-diff"; then
    echo 'No delayed hint on the copy button' >&2
    exit 1
fi
printf 'clipboard marker' |xclip -selection clipboard -i >"$results/marker.log" 2>&1
click_tool "$pin" 445 22
timeout 3 xclip -o -selection clipboard -t image/png >"$results/export.png"
[[ $(image_size "$results/export.png") == 498x216 ]]
click_tool "$pin" 475 22
if xwininfo -id "$pin" >/dev/null 2>&1; then exit 1; fi
echo 'OK  pin delayed hint, copy and close icons'

shot 265,409,926,322
press l .9
bar=$(window_id '^采集 · NekoPix$')
xdotool mousemove 565 548 click 5 sleep .45 click 5 sleep .6
grab_tool "$bar" scroll
hover_tool "$bar" 413 28
grab_tool "$bar" scroll-tip
click_tool "$bar" 413 28
review=$(window_id '^裁剪长图 · NekoPix$')
sleep .4
grab_tool "$review" scroll-review
read -r width height < <(xwininfo -id "$review" |awk '/Width:/{w=$2} /Height:/{print w,$2}')
hover_tool "$review" "$((width-33))" "$((height-32))"
grab_tool "$review" scroll-done-tip
click_tool "$review" "$((width-33))" "$((height-32))"
window_id '^贴图 · NekoPix$' >/dev/null
sleep .7
press Escape .52
echo 'OK  scroll strip, crop review and done icons'

"$app" record --rect 270,385,691,289 --no-cursor --fps 12
bar=$(window_id '^采集 · NekoPix$')
xdotool sleep 1.65 mousemove 644 538 click 5 sleep .32 click 5 sleep .35
grab_tool "$bar" record
hover_tool "$bar" 276 28
grab_tool "$bar" record-tip
click_tool "$bar" 276 28
sleep .8
xdotool mousemove 644 538 sleep .12
grab_tool "$bar" paused
click_tool "$bar" 276 28
xdotool sleep 1.4 mousemove 644 538 click 5 sleep .4 click 5 sleep .5
click_tool "$bar" 432 28
wait_for_file mp4
xdotool mousemove 644 538 sleep .24
grab_tool "$bar" saved
click_tool "$bar" 276 28
timeout 3 xclip -o -selection clipboard -t text/uri-list |grep -q '\.mp4'
hover_tool "$bar" 315 28
grab_tool "$bar" gif-tip
click_tool "$bar" 315 28
wait_for_file gif
hover_tool "$bar" 354 28
grab_tool "$bar" webp-tip
click_tool "$bar" 354 28
wait_for_file webp
click_tool "$bar" 432 28
if xwininfo -id "$bar" >/dev/null 2>&1; then exit 1; fi
for ext in gif webp; do
    frames=$(identify -ping -format '%s\n' "$folder"/*."$ext" |wc -l)
    ((frames >= 2))
done
echo 'OK  pause, resume, stop, copy file, GIF and WebP exports by icon'
