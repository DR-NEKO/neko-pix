home=$(window_id '^NekoPix$')
sleep 1.1
shot
snapshot tools
press a
drag 546 158 398 248
snapshot arrow
press v
drag 472 203 522 214
snapshot selected
press ctrl+d
press Delete
press ctrl+z
press ctrl+z
snapshot undo
press ctrl+y
copy_png objects
[[ $(image_size "$results/objects.png") == 956x383 ]]
shot
press d
snapshot size
xdotool key ctrl+a type '540'
press Tab
xdotool key ctrl+a type '290'
press Return
snapshot resized
copy_png precise
[[ $(image_size "$results/precise.png") == 540x290 ]]
shot
press t
click 516 243
xdotool type 'ABC 123'
press shift+Return
xdotool type 'XYZ'
snapshot input
press Return
snapshot written
copy_png multiline
# A blank input can accept Shift+Enter from the parent even after losing
# focus. Check both lines for the actual red glyphs, not just the panel.
for line in 158 187; do
    convert "$results/multiline.png" -crop "125x26+262+$line" +repage -fx 'r>.85&&g<.55&&b<.55?1:0' -format '%[fx:mean>.015]' info: |grep -qx 1
done
shot
click 829 503
snapshot extra
