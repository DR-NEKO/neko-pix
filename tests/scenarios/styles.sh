# Every action in this test uses the normal visible controls, including
# the icon-only completion action. Compare the exported pixels.
home=$(window_id '^NekoPix$')
sleep 1.05
import -window "$home" "$results/home.png"
press Escape .4
shot
xdotool mousemove 560 345
snapshot icon-row
xdotool mousemove 1186 504 sleep .55
snapshot copy-hint
click 505 501
xdotool mousemove 546 158
snapshot shapes
click 622 553
click 677 553
snapshot fill-ink
xdotool key ctrl+a type '1248D4'
press Return
# Turning off a second ink temporarily must not discard the chosen color.
click 594 553
click 622 553
click 494 553
xdotool mousemove 535 336
snapshot rounded
# The radius and independent fill controls fit on one line when the
# palette slides left. The former second line now shows the dim backdrop.
convert "$results/rounded.png" -format '%[fx:p{975,541}.r>.94&&p{975,584}.r<.88]' info: | grep -qx 1
drag 620 240 896 344
snapshot drawn
click 1186 503
timeout 5 xclip -selection clipboard -t image/png -o > "$results/shape.png"
[[ $(image_size "$results/shape.png") == 956x383 ]]
convert "$results/shape.png" -format '%[fx:p{501,202}.r==18/255&&p{501,202}.g==72/255&&p{501,202}.b==212/255&&p{366,155}.b!=212/255]' info: |grep -qx 1
echo 'OK  toolbar click copies the rounded rectangle with independent fill'
shot
press t
snapshot text
click 608 553
click 637 553
xdotool mousemove 625 335
snapshot outline
click 484 553
snapshot fonts
xdotool type 'Mono'
press Tab
xdotool key ctrl+a type '40'
press Return
xdotool mousemove 645 321
snapshot font-chosen
click 555 249
xdotool type 'Code 4321'
press Return
snapshot caption
copy_png words
convert "$results/words.png" -crop '245x60+298+163' +repage -fx 'r>.85&&g<.55&&b<.55?1:0' -format '%[fx:mean>.06]' info: |grep -qx 1
echo 'OK  font search, size, bold, outline, text and Ctrl+C'
shot
press a
xdotool mousemove 546 158 mousedown 1 sleep .12 mousemove 398 248 sleep .38
snapshot preview
xdotool mouseup 1 sleep .45
snapshot arrow
for step in preview arrow;do
    convert "$results/$step.png" -crop 210x125+370+142 +repage "$results/$step-crop.png"
done
compare -metric AE "$results/preview-crop.png" "$results/arrow-crop.png" null: 2>"$results/difference"
echo 'OK  local draft matches the finished arrow'
press Escape
