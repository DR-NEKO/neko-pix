# Real global passive grab, toolbar clicks, pinning, Ctrl+C and X11 selection.
home=$(window_id '^NekoPix$')
sleep 1.2
import -window "$home" "$results/home.png"
xdotool key ctrl+1
select_area 254 85 1210 468
xdotool mousemove 577 503 click 1 sleep .3 mousemove 546 158 mousedown 1 sleep .1 mousemove 398 248 sleep .15 mouseup 1 sleep .6
import -window root "$results/selection.png"
xdotool key 2
pin=$(window_id '^贴图 · NekoPix$')
sleep .6
xprop -id "$pin" _NET_WM_STATE | grep -q _NET_WM_STATE_ABOVE
xdotool mousemove 780 348 sleep .3
import -window "$pin" "$results/pin.png"
under_pointer(){ xdotool getmouselocation --shell |sed -n 's/^WINDOW=//p'; }
before=$(under_pointer)
xdotool key alt+p sleep .35
after=$(under_pointer)
[[ -n $before && -n $after && $before != "$after" ]]
"$app" release
sleep .35
[[ $(under_pointer) == "$before" ]]
echo 'OK  pointer passes through and is restored'
copy_png marked
[[ $(image_size "$results/marked.png") == 956x383 ]]
# The red channel and the green channel distinguish the arrow from the gray background.
convert "$results/marked.png" -format '%[fx:p{218,119}.r>.9&&p{218,119}.g<.5]' info: |grep -qx 1
xdotool key Escape sleep .4 key ctrl+alt+r
window_id '^贴图 · NekoPix$' >/dev/null
sleep .6
copy_png restored
compare -metric AE "$results/marked.png" "$results/restored.png" null: 2>"$results/pixel-difference.txt"
xdotool key space
window_id '^截图 · NekoPix$' >/dev/null
xdotool sleep .6 key ctrl+z sleep .4 key Return sleep .6
copy_png unmarked
convert "$results/unmarked.png" -format '%[fx:p{218,119}.g>.8]' info: |grep -qx 1
xdotool key Escape sleep .4
echo 'OK  global capture, markup, above, restore, re-edit, copy'
# The two-line OCR result must be obtainable from the app's clipboard.
"$app" capture
select_area 270 87 670 170
xdotool key shift+c
ocr=$(window_id '^文字识别 · NekoPix$')
for i in {1..25}; do
    xdotool sleep .4 key ctrl+c sleep .12
    if timeout 2 xclip -o -selection clipboard -t UTF8_STRING >"$results/ocr.txt" 2>/dev/null; then break; fi
done
import -window "$ocr" "$results/ocr.png"
grep -q 'Edge Station 2048' "$results/ocr.txt"
tr -d ' ' <"$results/ocr.txt" |grep -q '设备性能概览'
xdotool key Escape sleep .4
echo 'OK  offline OCR, English and Chinese'
xdotool key ctrl+alt+p
window_id '^贴图 · NekoPix$' >/dev/null
sleep .7
copy_png text-card
[[ $(identify -ping -format %h "$results/text-card.png") == 96 ]]
xdotool key Escape sleep .4
printf '#06796c' | xclip -selection clipboard -i >"$results/clipboard.log" 2>&1
xdotool key ctrl+alt+p
window_id '^贴图 · NekoPix$' >/dev/null
sleep .6
copy_png color-card
convert "$results/color-card.png" -format '%[fx:p{40,40}.r<.05&&p{40,40}.g>.45&&p{40,40}.g<.5]' info: |grep -qx 1
xdotool key Escape sleep .4
echo 'OK  clipboard text and color cards'
# Changing the crop must not move an opaque mask off its source pixels.
"$app" capture
select_area 254 85 1210 468
xdotool mousemove 793 503 click 1 sleep .3 mousemove 275 92 mousedown 1 sleep .1 mousemove 592 128 sleep .15 mouseup 1 sleep .4 key ctrl+a sleep .5
xdotool key ctrl+c
for _ in {1..40};do
    if ! xwininfo -root -tree |grep -F '截图 · NekoPix' >/dev/null;then break;fi
    sleep .12
done
timeout 5 xclip -o -selection clipboard -t image/png >"$results/redacted.png"
[[ $(image_size "$results/redacted.png") == 1280x800 ]]
convert "$results/redacted.png" -format '%[fx:round(255*p{340,109}.r)==25&&round(255*p{340,109}.g)==33&&round(255*p{340,109}.b)==44&&p{340,109}.a==1]' info: |grep -qx 1
echo 'OK  mask stayed on the title after Ctrl+A'
# The whole synthetic list traverses 28 steps of 92 px each.
"$app" capture
select_area 265 409 1191 731
xdotool key l
window_id '^采集 · NekoPix$' >/dev/null
xdotool sleep 1 mousemove 748 550
for i in {1..28}; do xdotool click 5 sleep .33; done
sleep .6
import -window root "$results/scroll.png"
xdotool mousemove 1126 764 click 1
window_id '^贴图 · NekoPix$' >/dev/null
xdotool sleep .9 key ctrl+shift+s sleep 1 key Escape sleep .5
folder="$HOME/Pictures/NekoPix"
png=("$folder"/*.png)
echo "Stitched PNG $(image_size "${png[0]}")"
[[ $(image_size "${png[0]}") == 926x2898 ]]
# Record a deliberately odd width and height. Verify padding and duration.
"$app" capture
select_area 270 385 961 674
xdotool key g
window_id '^采集 · NekoPix$' >/dev/null
xdotool sleep 1.2 mousemove 748 550 click 4 sleep .2 click 4 sleep .2 mousemove 340 451 click 4 sleep .5 mousemove 816 436 sleep .5
import -window root "$results/recording.png"
xdotool mousemove 933 710 click 1
wait_for_file mp4
ffprobe -v error -show_entries stream=codec_name,width,height,duration,nb_frames -of compact "$folder"/*.mp4 | tee "$results/ffprobe.txt"
grep -q 'codec_name=h264|width=692|height=290' "$results/ffprobe.txt"
awk -F'duration=' '{if($2+0<2 || $2+0>7)exit 1}' "$results/ffprobe.txt"
xdotool mousemove 816 710 click 1
wait_for_file gif
xdotool mousemove 855 710 click 1
wait_for_file webp
for ext in gif webp; do
    frames=$(identify -ping -format '%s\n' "$folder"/*."$ext" |wc -l)
    echo "$ext frames $frames"
    (( frames >= 2 ))
done
import -window root "$results/export.png"
kill -0 "$pid"
echo 'OK  scroll, record and export'
xdotool mousemove 932 710 click 1 sleep .4
"$app" show
home=$(window_id '^NekoPix$')
xdotool sleep .6 mousemove --window "$home" 365 32 click 1 sleep .4
import -window "$home" "$results/settings.png"
xdotool mousemove --window "$home" 378 98 click 1 sleep .3 key Return sleep .4
grep -q 'ctrl-1' "$XDG_CONFIG_HOME/neko-pix/settings.json"
xdotool key ctrl+1
window_id '^截图 · NekoPix$' >/dev/null
xdotool sleep .5 key Escape sleep .5
echo 'OK  saved PixPin preset and invoked Ctrl+1'
